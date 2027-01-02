use std::collections::HashSet;
use std::fs;
use std::path::Path;

use serde_json::{Map, Value, json};

use crate::create::{UNTITLED, make_board, remove_board};
use crate::edit::number;
use crate::title::clean_title;
use crate::transfer::{Carry, Names, join_ends, line_id};
use crate::trash::{ENDS, board_dir};
use crate::{
    CarriedCard, Column, Error, LAYOUT_FILE, Layout, Parcel, Where, card_names, end_name,
    entry_name, normalized, set, write_color,
};

const KEPT_ABOVE: f64 = 180.0;

#[derive(Clone, Debug)]
pub struct Converted {
    pub id: String,
    pub name: String,
    pub icon: String,
    pub color: u32,
    pub cards: Vec<CarriedCard>,
    pub left: Vec<Where>,
    before: Layout,
    after: Layout,
    inside: Layout,
}

#[derive(Clone, Debug)]
pub struct Reverted {
    pub cards: Vec<CarriedCard>,
    pub left: Vec<Where>,
    pub keeps_board: bool,
}

pub fn convert_column(
    root: &Path,
    path: &[String],
    id: &str,
    look: impl FnOnce(&str) -> (String, u32),
) -> Result<Converted, Error> {
    let dir = &board_dir(root, path);
    let names = card_names(dir)?;
    let mut columns = Layout::read(dir)?.columns(&names).into_iter();
    let column = columns.find(|column| column.id == id);
    let column = column.ok_or(Error::ColumnMoved)?;
    let title = clean_title(&column.title).unwrap_or_else(|| UNTITLED.into());
    let (name, board_id) = make_board(dir, &title)?;
    let (icon, color) = look(&title);
    let color = column.color.unwrap_or(color);
    let mut entry = Map::new();
    entry.insert("name".into(), name.clone().into());
    entry.insert("id".into(), board_id.into());
    entry.insert("x".into(), number(column.x.round()));
    entry.insert("y".into(), number(column.y.round()));
    entry.insert("color".into(), write_color(color).into());
    entry.insert("icon".into(), icon.clone().into());

    let to = [path, std::slice::from_ref(&name)].concat();
    let cards = column.cards.iter();
    let parcel = Parcel {
        path: path.to_vec(),
        cards: cards.map(|name| (name.clone(), None)).collect(),
        lines: Vec::new(),
    };
    let cards = column.cards.iter();
    let trip = Carry {
        root,
        from: path,
        to: &to,
        cards: cards.map(|name| (name.clone(), name.clone())).collect(),
        lines: Vec::new(),
        known: None,
    };
    let carried = trip.run(|there, left_behind, layout, made| {
        for ((name, _), new) in parcel.cards.iter().zip(made) {
            layout.receive(new, there.card_entry(name).cloned(), None);
        }
        left_behind.join_to_board(there, &column, &name);
        left_behind.put_board(&column.id, entry, &names);
        let made = parcel.names(made);
        layout.bring_lines(parcel.lines_in(there, &made), &made)
    });
    let carried = carried.inspect_err(|_| {
        let _ = remove_board(&dir.join(&name));
    })?;
    Ok(Converted {
        name,
        icon,
        color,
        cards: carried.cards,
        left: carried.left,
        id: column.id,
        before: carried.there.with,
        after: carried.there.without,
        inside: carried.here.with,
    })
}

pub fn revert_column(
    root: &Path,
    path: &[String],
    converted: &Converted,
) -> Result<Reverted, Error> {
    let Converted { name, id, .. } = converted;
    let from = [path, std::slice::from_ref(name)].concat();
    let (dir, folder) = (board_dir(root, path), board_dir(root, &from));
    if !folder.is_dir() {
        return Err(Error::Gone(name.clone()));
    }
    if Layout::read(&dir)?.column_entry(id).is_some() {
        return Err(Error::ColumnMoved);
    }
    let is_here = |card: &&CarriedCard| fs::symlink_metadata(folder.join(&card.name)).is_ok();
    let cards: Vec<_> = converted.cards.iter().filter(is_here).collect();
    let returns: Vec<_> = cards
        .iter()
        .map(|card| (card.name.clone(), card.was.clone()))
        .collect();
    let keeps_board = has_more(&folder, &returns)?;
    let trip = Carry {
        root,
        from: &from,
        to: path,
        cards: returns,
        lines: Vec::new(),
        known: None,
    };
    let carried = trip.run(|there, _, layout, made| {
        let mut same = cards.iter().zip(made);
        let is_untouched = cards.len() == converted.cards.len()
            && same.all(|(card, new)| normalized(&card.was) == *new)
            && *layout == converted.after
            && *there == converted.inside;
        if is_untouched && !keeps_board {
            *layout = converted.before.clone();
            return Vec::new();
        }
        converted.merge(there, layout, &cards, made, keeps_board)
    })?;
    if !keeps_board {
        let _ = remove_board(&folder);
    }
    Ok(Reverted {
        cards: carried.cards,
        left: carried.left,
        keeps_board,
    })
}

fn has_more(folder: &Path, cards: &[(String, String)]) -> Result<bool, Error> {
    let known: HashSet<_> = cards.iter().map(|(name, _)| normalized(name)).collect();
    for file in fs::read_dir(folder)? {
        let name = normalized(&file?.file_name().to_string_lossy());
        if name != LAYOUT_FILE && !known.contains(&name) {
            return Ok(true);
        }
    }
    let mut layout = Layout::read(folder)?;
    layout.lift(cards, &[]);
    let is_empty = |value: &Value| value.as_array().is_some_and(Vec::is_empty);
    let mut rest = layout.root.iter();
    Ok(rest
        .any(|(key, value)| !["cards", "title", "id"].contains(&key.as_str()) && !is_empty(value)))
}

fn is_column(value: &Value, id: &str) -> bool {
    value.get("id").and_then(Value::as_str) == Some(id)
}

fn end_column<'a>(line: &'a Value, end: &str) -> Option<&'a str> {
    line.get(end)?.get("column")?.as_str()
}

fn ends_at(line: &Value, end: &str) -> Option<String> {
    end_name(&mut line.clone(), end)
}

impl Converted {
    pub fn rename(&mut self, from: &str, to: &str) {
        if self.name == from {
            self.name = to.into();
        }
        for card in self.cards.iter_mut().filter(|card| card.was == from) {
            card.was = to.into();
        }
        for layout in [&mut self.before, &mut self.after] {
            layout.rename(&normalized(from), &normalized(to));
        }
    }

    fn merge(
        &self,
        there: &Layout,
        layout: &mut Layout,
        cards: &[&CarriedCard],
        made: &[String],
        keeps_board: bool,
    ) -> Vec<String> {
        let own: HashSet<_> = { self.cards.iter() }
            .map(|card| normalized(&card.was))
            .collect();
        let pairs = || cards.iter().zip(made);
        let names: Names = pairs()
            .map(|(card, new)| (normalized(&card.was), new.clone()))
            .collect();
        let Some((index, mut column)) = self.before.column_entry(&self.id) else {
            return Vec::new();
        };

        for (card, new) in pairs() {
            layout.receive(new, there.card_entry(&card.name).cloned(), None);
            let was = self.before.card_entry(&card.was);
            let mut all = layout.list("cards");
            let entry = all.find(|entry| entry_name(entry).as_ref() == Some(new));
            if let Some(entry) = entry.and_then(Value::as_object_mut) {
                for key in ["x", "y"] {
                    set(entry, key, was.and_then(|was| was.get(key)).cloned());
                }
            }
        }
        for mut line in self.before.outer_lines(&self.id, &own) {
            for end in ENDS {
                let name = ends_at(&line, end);
                if name.is_some_and(|name| own.contains(&name) && !names.contains_key(&name)) {
                    line[end] = json!({ "column": self.id });
                }
            }
            join_ends(&mut line, &names);
            let mut lines = layout.list("lines");
            match lines.find(|other| line_id(other) == line_id(&line)) {
                Some(other) => *other = line,
                None => {
                    drop(lines);
                    layout.push_line(line);
                }
            }
        }
        if keeps_board {
            let place = |key| column.get(key).and_then(Value::as_f64).unwrap_or_default();
            let (x, y) = (place("x").round(), place("y").round() - KEPT_ABOVE);
            let mut all = layout.list("cards");
            let board = all.find(|card| entry_name(card).as_ref() == Some(&self.name));
            if let Some(board) = board {
                (board["x"], board["y"]) = (number(x), number(y));
            }
        } else {
            for line in layout.list("lines") {
                for end in ENDS {
                    if ends_at(line, end).as_ref() == Some(&self.name) {
                        line[end] = json!({ "column": self.id });
                    }
                }
            }
            layout.take(&self.name, &mut Map::new());
        }

        let listed = column.get_mut("cards").and_then(Value::as_array_mut);
        if let Some(listed) = listed {
            listed.retain_mut(|card| {
                let name = card.as_str().map(normalized).unwrap_or_default();
                if let Some(new) = names.get(&name) {
                    *card = new.clone().into();
                }
                names.contains_key(&name) || !own.contains(&name)
            });
        }
        let columns = layout.root.entry("columns").or_insert_with(|| json!([]));
        if let Some(columns) = columns.as_array_mut() {
            columns.insert(index.min(columns.len()), column);
        }

        let back: Names = pairs()
            .map(|(card, new)| (normalized(&card.name), new.clone()))
            .collect();
        let returns = |line: &&Value| {
            let mut ends = ENDS.iter().map(|end| ends_at(line, end));
            ends.all(|name| name.is_some_and(|name| back.contains_key(&name)))
        };
        let between = there.line_entries().filter(returns).cloned().collect();
        layout.bring_lines(between, &back)
    }
}

impl Layout {
    fn line_entries(&self) -> impl Iterator<Item = &Value> {
        let lines = self.root.get("lines").and_then(Value::as_array);
        lines.into_iter().flatten()
    }

    fn column_entry(&self, id: &str) -> Option<(usize, Value)> {
        let columns = self.root.get("columns")?.as_array()?;
        let index = columns.iter().position(|column| is_column(column, id))?;
        Some((index, columns[index].clone()))
    }

    fn outer_lines(&self, id: &str, cards: &HashSet<String>) -> Vec<Value> {
        let is_inside =
            |line: &Value, end| ends_at(line, end).is_some_and(|name| cards.contains(&name));
        let is_outer = |line: &&Value| {
            let ends = ENDS.map(|end| is_inside(line, end));
            let joins_column = ENDS.iter().any(|end| end_column(line, end) == Some(id));
            joins_column || ends[0] != ends[1]
        };
        self.line_entries().filter(is_outer).cloned().collect()
    }

    fn join_to_board(&mut self, there: &Layout, column: &Column, board: &str) {
        if !self.root.get("lines").is_some_and(Value::is_array) {
            return;
        }
        let cards: HashSet<_> = column.cards.iter().map(|name| normalized(name)).collect();
        let joined = there.line_entries().filter_map(|line| {
            let mut line = line.clone();
            let mut joins = 0;
            for end in ENDS {
                let is_card = ends_at(&line, end).is_some_and(|name| cards.contains(&name));
                if is_card || end_column(&line, end) == Some(&column.id) {
                    line[end] = board.into();
                    joins += 1;
                }
            }
            (joins < 2).then_some(line)
        });
        let joined: Vec<_> = joined.collect();
        if joined.is_empty() {
            self.root.shift_remove("lines");
        } else {
            self.root.insert("lines".into(), joined.into());
        }
    }

    fn put_board(&mut self, id: &str, mut board: Map<String, Value>, names: &Names) {
        let Some((index, column)) = self.column_entry(id) else {
            return;
        };
        for key in ["tags", "comment", "locked"] {
            if let Some(value) = column.get(key) {
                board.insert(key.into(), value.clone());
            }
        }
        let below = |column: &Value| {
            let above = column.get("above").and_then(Value::as_str).map(normalized);
            above.filter(|above| names.contains_key(above))
        };
        let under = below(&column);
        if let Some(columns) = self.array("columns") {
            columns.remove(index);
            for column in columns[index..].iter_mut().filter(|it| below(it) == under) {
                column["above"] = board["name"].clone();
            }
            if columns.is_empty() {
                self.root.shift_remove("columns");
            }
        }
        let name = entry_name(&Value::Object(board.clone()));
        let cards = self.root.entry("cards").or_insert_with(|| json!([]));
        if let Some(cards) = cards.as_array_mut() {
            cards.retain(|card| entry_name(card) != name);
            let at = under.map_or(0, |under| {
                let at = cards
                    .iter()
                    .position(|card| entry_name(card).as_ref() == Some(&under));
                at.map_or(cards.len(), |at| at + 1)
            });
            cards.insert(at, board.into());
        }
    }
}

use std::collections::{HashMap, HashSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

use crate::create::names_in;
use crate::identity::renew_ids;
use crate::line::new_id;
use crate::references::{find_copies, follow, follow_copy};
use crate::synced::{free_copy, is_synced, note_of, noted, pointer, take_look};
use crate::temporary_beside;
use crate::title::{free_folder, keep_title, read_title};
use crate::trash::{ENDS, board_dir};
use crate::{Error, Layout, Line, Where, end_card, end_name, entry_name, normalized, replace, set};

#[derive(Clone, Debug, Default)]
pub struct Parcel {
    pub path: Vec<String>,
    pub cards: Vec<(String, Option<(i64, i64)>)>,
    pub lines: Vec<Line>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Copied {
    pub cards: Vec<String>,
    pub lines: Vec<String>,
    pub left: Vec<Where>,
}

#[derive(Clone, Debug)]
pub struct CarriedCard {
    pub name: String,
    pub was: String,
    pub is_board: bool,
    saved: Value,
}

#[derive(Clone, Debug)]
pub struct Carried {
    pub path: Vec<String>,
    pub from: Vec<String>,
    pub cards: Vec<CarriedCard>,
    pub lines: Vec<String>,
    pub left: Vec<Where>,
    taken: Vec<Value>,
    pub(crate) here: Sides,
    pub(crate) there: Sides,
}

#[derive(Clone, Debug)]
pub(crate) struct Sides {
    pub(crate) with: Layout,
    pub(crate) without: Layout,
}

pub(crate) type Names = HashMap<String, String>;

pub fn copy_cards(root: &Path, parcel: &Parcel, to: &[String]) -> Result<Copied, Error> {
    let (source, target) = (board_dir(root, &parcel.path), board_dir(root, to));
    parcel.check(&source, &target)?;
    let saved = Layout::read(&source)?;
    let mut layout = Layout::read(&target)?;
    let shared = parcel.shared_notes(root);
    let mut made = Vec::new();
    let copied = parcel.cards.iter().try_for_each(|(name, _)| {
        made.push(match shared.get(name) {
            Some(note) => {
                let free = free_copy(&target, note)?;
                make_one(&target, &free, |to| fs::write(to, pointer(note)))?
            }
            None => copy_one(&source.join(name), &target, name)?,
        });
        Ok::<_, Error>(())
    });
    let names = parcel.names(&made);
    let written = copied.and_then(|()| {
        for ((name, spot), new) in parcel.cards.iter().zip(&made) {
            let mut entry = saved.card_entry(name).cloned();
            if let Some(Value::Object(entry)) = entry.as_mut().filter(|_| shared.contains_key(name))
            {
                take_look(entry);
            }
            layout.receive(new, entry, *spot);
            layout.forget_id(new);
            if let Some(id) = renew_ids(&target.join(new)) {
                layout.note_id(new, &id);
            }
        }
        let lines = layout.bring_lines(parcel.lines_in(&saved, &names), &names);
        layout.write(&target).map(|()| lines)
    });
    let lines = written.inspect_err(|_| {
        for name in &made {
            let _ = remove(&target.join(name));
        }
    })?;
    let pairs = parcel.cards.iter().zip(&made);
    let pairs = pairs.filter(|((name, _), _)| !shared.contains_key(name));
    let left =
        pairs.flat_map(|((name, _), new)| follow_copy(root, (at(&parcel.path, name), at(to, new))));
    Ok(Copied {
        left: left.collect(),
        cards: made,
        lines,
    })
}

pub fn carry_cards(root: &Path, parcel: &Parcel, to: &[String]) -> Result<Carried, Error> {
    parcel.check(&board_dir(root, &parcel.path), &board_dir(root, to))?;
    let cards = parcel.cards.iter();
    let trip = Carry {
        root,
        from: &parcel.path,
        to,
        cards: cards
            .map(|(name, _)| (name.clone(), name.clone()))
            .collect(),
        lines: parcel.lines.iter().map(|line| line.id.clone()).collect(),
        known: None,
    };
    trip.run(|there, _, layout, made| {
        for ((name, spot), new) in parcel.cards.iter().zip(made) {
            layout.receive(new, there.card_entry(name).cloned(), *spot);
        }
        let names = parcel.names(made);
        layout.bring_lines(parcel.lines_in(there, &names), &names)
    })
}

pub fn carry_back(root: &Path, carried: &Carried) -> Result<Carried, Error> {
    let cards = carried.cards.iter();
    let trip = Carry {
        root,
        from: &carried.path,
        to: &carried.from,
        cards: cards.map(|it| (it.name.clone(), it.was.clone())).collect(),
        lines: carried.lines.clone(),
        known: Some(&carried.here),
    };
    trip.run(|_, _, layout, made| {
        let cards = || carried.cards.iter().zip(made);
        let keeps_names = { cards() }.all(|(card, new)| normalized(&card.was) == *new);
        if keeps_names && *layout == carried.there.without {
            *layout = carried.there.with.clone();
        } else {
            for (card, new) in cards().rev() {
                layout.take(new, &mut Map::new());
                layout.put_card(new, &card.saved, true);
            }
            let names = cards().map(|(card, new)| (normalized(&card.was), new.clone()));
            layout.return_lines(&carried.taken, &names.collect());
        }
        let ids = carried.taken.iter().filter_map(line_id);
        ids.map(String::from).collect()
    })
}

pub(crate) struct Carry<'a> {
    pub(crate) root: &'a Path,
    pub(crate) from: &'a [String],
    pub(crate) to: &'a [String],
    pub(crate) cards: Vec<(String, String)>,
    pub(crate) lines: Vec<String>,
    pub(crate) known: Option<&'a Sides>,
}

impl Carry<'_> {
    pub(crate) fn run(
        self,
        arrange: impl FnOnce(&Layout, &mut Layout, &mut Layout, &[String]) -> Vec<String>,
    ) -> Result<Carried, Error> {
        let (source, target) = (
            board_dir(self.root, self.from),
            board_dir(self.root, self.to),
        );
        let (there, here) = (Layout::read(&source)?, Layout::read(&target)?);
        let mut made = Vec::new();
        let moved = self.cards.iter().try_for_each(|(name, wanted)| {
            let file = source.join(name);
            let is_board = match fs::symlink_metadata(&file) {
                Ok(file) => file.is_dir(),
                Err(_) => return Err(Error::Gone(name.clone())),
            };
            made.push((put(&file, &target, wanted)?, is_board));
            Ok(())
        });
        let names: Vec<_> = made.iter().map(|(name, _)| name.clone()).collect();
        let arranged = moved.and_then(|()| {
            let mut left_behind = there.clone();
            let (saved, taken) = left_behind.lift(&self.cards, &self.lines);
            if let Some(known) = self.known.filter(|known| known.with == there) {
                left_behind = known.without.clone();
            }
            let mut layout = here.clone();
            let lines = arrange(&there, &mut left_behind, &mut layout, &names);
            layout.write(&target)?;
            left_behind.write(&source).inspect_err(|_| {
                let _ = here.write(&target);
            })?;
            Ok((saved, taken, lines, left_behind, layout))
        });
        let arranged = arranged.inspect_err(|_| {
            for ((was, _), name) in self.cards.iter().zip(&names) {
                let _ = replace(&target.join(name), &source.join(was));
            }
        })?;
        let (saved, taken, lines, left_behind, layout) = arranged;
        let trips = self.cards.iter().zip(&names);
        let trips: Vec<_> = trips
            .map(|((was, _), name)| (at(self.from, was), at(self.to, name)))
            .collect();
        let cards = self.cards.into_iter().zip(made).zip(saved);
        let cards = cards.map(|(((was, _), (name, is_board)), saved)| CarriedCard {
            name,
            was,
            is_board,
            saved,
        });
        Ok(Carried {
            path: self.to.to_vec(),
            from: self.from.to_vec(),
            cards: cards.collect(),
            lines,
            left: follow(self.root, &trips, true),
            taken,
            here: Sides {
                with: layout,
                without: here,
            },
            there: Sides {
                with: there,
                without: left_behind,
            },
        })
    }
}

impl Carried {
    pub fn rename(&mut self, board: &[String], from: &str, to: &str) {
        if self.path == board {
            for card in self.cards.iter_mut().filter(|card| card.name == from) {
                card.name = to.into();
            }
        }
        for path in [&mut self.path, &mut self.from] {
            if path.starts_with(board)
                && let Some(name) = path.get_mut(board.len()).filter(|name| *name == from)
            {
                *name = to.into();
            }
        }
    }
}

fn at(path: &[String], name: &str) -> Vec<String> {
    let names = path.iter().map(String::as_str).chain([name]);
    names.map(normalized).collect()
}

pub(crate) fn line_id(line: &Value) -> Option<&str> {
    line.get("id")?.as_str()
}

impl Parcel {
    fn check(&self, source: &Path, target: &Path) -> Result<(), Error> {
        let there = fs::canonicalize(target)?;
        for (name, _) in &self.cards {
            let file = source.join(name);
            let gone = |_| Error::Gone(name.clone());
            if fs::symlink_metadata(&file).map_err(gone)?.is_dir()
                && there.starts_with(fs::canonicalize(&file)?)
            {
                return Err(Error::InsideItself);
            }
        }
        if self.cards.is_empty() {
            let saved = Layout::read(source)?;
            let mut lines = self.lines.iter();
            if !lines.any(|line| saved.line_entry(&line.id).is_some()) {
                return Err(Error::LineMoved);
            }
        }
        Ok(())
    }

    fn shared_notes(&self, root: &Path) -> HashMap<String, Vec<String>> {
        let note = |(name, _): &(String, _)| {
            let is_copy = is_synced(name);
            let note = note_of(root, &self.path, name).filter(|_| !is_copy)?;
            Some((name.clone(), note))
        };
        let mut notes: HashMap<_, _> = self.cards.iter().filter_map(note).collect();
        if !notes.is_empty() {
            let copies = find_copies(root).into_iter();
            let targets = copies.filter_map(|copy| noted(root, &copy.target));
            let targets: HashSet<_> = targets.collect();
            notes.retain(|_, note| targets.contains(note));
        }
        notes
    }

    pub(crate) fn names(&self, new: &[String]) -> Names {
        let old = self.cards.iter().map(|(name, _)| normalized(name));
        old.zip(new.iter().cloned()).collect()
    }

    pub(crate) fn lines_in(&self, saved: &Layout, names: &Names) -> Vec<Value> {
        let comes = |line: &&Value| {
            ENDS.iter().all(|end| {
                let name = end_name(&mut (*line).clone(), end);
                name.is_some_and(|name| names.contains_key(&name))
            })
        };
        let ids: Vec<_> = self.lines.iter().map(|line| line.id.as_str()).collect();
        let is_picked = |line: &&Value| line_id(line).is_some_and(|id| ids.contains(&id));
        let picked = self.lines.iter().filter_map(|line| {
            let mut entry = saved.line_entry(&line.id)?.as_object()?.clone();
            let mut shape = line.entry();
            for key in ["from", "to", "bend"] {
                set(&mut entry, key, shape.shift_remove(key));
            }
            entry.shift_remove("locked");
            Some(Value::Object(entry))
        });
        let all = saved.root.get("lines").and_then(Value::as_array);
        let between = { all.into_iter().flatten() }.filter(comes);
        let between = between.filter(|line| !is_picked(line));
        between.cloned().chain(picked).collect()
    }
}

impl Layout {
    pub(crate) fn card_entry(&self, name: &str) -> Option<&Value> {
        let name = Some(normalized(name));
        self.cards().iter().find(|card| entry_name(card) == name)
    }

    fn line_entry(&self, id: &str) -> Option<&Value> {
        let lines = self.root.get("lines")?.as_array()?;
        lines.iter().find(|line| line_id(line) == Some(id))
    }

    pub(crate) fn lift(
        &mut self,
        cards: &[(String, String)],
        lines: &[String],
    ) -> (Vec<Value>, Vec<Value>) {
        let (mut saved, mut taken) = (Vec::new(), Vec::new());
        for (name, _) in cards {
            let mut entry = Map::new();
            self.take(&normalized(name), &mut entry);
            if let Some(Value::Array(lines)) = entry.shift_remove("lines") {
                taken.extend(lines);
            }
            saved.push(entry.into());
        }
        if let Some(all) = self.array("lines") {
            let is_it =
                |line: &mut Value| line_id(line).is_some_and(|id| lines.iter().any(|it| it == id));
            taken.extend(all.extract_if(.., is_it));
        }
        (saved, taken)
    }

    fn return_lines(&mut self, lines: &[Value], names: &Names) {
        for line in lines {
            if line_id(line).is_some_and(|id| self.line_entry(id).is_some()) {
                continue;
            }
            let mut line = line.clone();
            join_ends(&mut line, names);
            self.push_line(line);
        }
    }

    pub(crate) fn push_line(&mut self, line: Value) {
        let all = self.root.entry("lines").or_insert_with(|| json!([]));
        if let Some(all) = all.as_array_mut() {
            all.push(line);
        }
    }

    pub(crate) fn receive(&mut self, name: &str, entry: Option<Value>, spot: Option<(i64, i64)>) {
        self.take(name, &mut Map::new());
        let mut entry = match entry {
            Some(Value::Object(entry)) => entry,
            _ => Map::new(),
        };
        entry.insert("name".into(), name.into());
        set(&mut entry, "x", spot.map(|(x, _)| x.into()));
        set(&mut entry, "y", spot.map(|(_, y)| y.into()));
        self.add(entry.into());
    }

    fn forget_id(&mut self, name: &str) {
        let mut cards = self.list("cards");
        let card = cards.find(|card| entry_name(card).as_deref() == Some(name));
        if let Some(card) = card.and_then(Value::as_object_mut) {
            card.shift_remove("id");
        }
    }

    pub(crate) fn bring_lines(&mut self, lines: Vec<Value>, names: &Names) -> Vec<String> {
        let mut ids = Vec::new();
        for mut line in lines {
            let id = new_id();
            line["id"] = id.clone().into();
            join_ends(&mut line, names);
            ids.push(id);
            self.push_line(line);
        }
        ids
    }
}

pub(crate) fn join_ends(line: &mut Value, names: &Names) {
    for end in ENDS {
        if let Some(name) = end_name(line, end)
            && let Some(new) = names.get(&name)
            && let Some(card) = end_card(line, end)
        {
            *card = new.clone().into();
        }
    }
}

fn copy_one(from: &Path, dir: &Path, name: &str) -> Result<String, Error> {
    make_one(dir, name, |to| copy_all(from, to))
}

fn make_one(
    dir: &Path,
    name: &str,
    fill: impl FnOnce(&Path) -> io::Result<()>,
) -> Result<String, Error> {
    let temporary = temporary_beside(&dir.join(name));
    let copied = fill(&temporary).map_err(Error::from);
    copied
        .and_then(|()| put(&temporary, dir, name))
        .inspect_err(|_| {
            let _ = remove(&temporary);
        })
}

fn copy_all(from: &Path, to: &Path) -> io::Result<()> {
    if !fs::symlink_metadata(from)?.is_dir() {
        return fs::copy(from, to).map(|_| ());
    }
    fs::create_dir(to)?;
    for file in fs::read_dir(from)? {
        let file = file?;
        copy_all(&file.path(), &to.join(file.file_name()))?;
    }
    Ok(())
}

pub(crate) fn remove(path: &Path) -> io::Result<()> {
    if fs::symlink_metadata(path)?.is_dir() {
        fs::remove_dir_all(path)
    } else {
        fs::remove_file(path)
    }
}

pub(crate) fn put(from: &Path, dir: &Path, wanted: &str) -> Result<String, Error> {
    let is_dir = fs::symlink_metadata(from)?.is_dir();
    loop {
        let is_taken =
            || Ok::<_, io::Error>(names_in(dir)?.contains(&normalized(wanted).to_lowercase()));
        let name = if is_dir && is_taken()? {
            let title = read_title(from).unwrap_or_else(|| wanted.into());
            free_folder(dir, &title, None)?
        } else {
            next_name(dir, wanted)?
        };
        let to: PathBuf = dir.join(&name);
        let claimed = if is_dir {
            fs::create_dir(&to)
        } else {
            fs::File::create_new(&to).map(|_| ())
        };
        match claimed {
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            claimed => claimed?,
        }
        if is_dir {
            fs::remove_dir(&to)?;
        }
        replace(from, &to).inspect_err(|_| {
            if !is_dir {
                let _ = fs::remove_file(&to);
            }
        })?;
        if is_dir && name != normalized(wanted) {
            keep_title(&to, wanted);
        }
        return Ok(name);
    }
}

pub(crate) fn split_number(base: &str) -> Option<(&str, u32)> {
    let (base, number) = base.rsplit_once(' ')?;
    let is_number = number.bytes().all(|byte| byte.is_ascii_digit());
    let number = number.parse().ok().filter(|_| is_number)?;
    (!base.is_empty()).then_some((base, number))
}

fn next_name(dir: &Path, name: &str) -> io::Result<String> {
    let taken = names_in(dir)?;
    let name = normalized(name);
    if !taken.contains(&name.to_lowercase()) {
        return Ok(name);
    }
    let (base, extension) = name.split_at(name.rfind('.').unwrap_or(name.len()));
    let (base, number) = split_number(base).unwrap_or((base, 1));
    let names = (u64::from(number) + 1..).map(|number| format!("{base} {number}{extension}"));
    let is_free = |name: &String| !taken.contains(&name.to_lowercase());
    Ok({ names }.find(is_free).unwrap_or_default())
}

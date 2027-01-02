use std::path::Path;

use board::{Card, Column, Content, Contents, End, Line, Style, Weight, write_color};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::project::{Opened, find_card, is_inside};

#[derive(Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ReadBoard {
    /// Folders from the project to the board, such as "characters/villains". Without it, Home.
    pub board: Option<String>,
    /// The exact name of one card, to read only that card with its whole text.
    pub card: Option<String>,
}

pub fn read_board(started: &Path, asked: &ReadBoard) -> Result<String, String> {
    let opened = Opened::find(started, asked.board.as_deref())?;
    let contents = opened.read()?;
    let told = match &asked.card {
        Some(name) => describe(&opened, find_card(&contents, name)?, true),
        None => describe_all(&opened, &contents),
    };
    Ok(told.to_string())
}

fn describe_all(opened: &Opened, contents: &Contents) -> Value {
    let cards = contents.cards.iter();
    let cards: Vec<_> = cards.map(|card| describe(opened, card, false)).collect();
    let columns: Vec<_> = contents.columns.iter().map(describe_column).collect();
    let lines: Vec<_> = contents.lines.iter().map(describe_line).collect();
    json!({
        "board": opened.path.join("/"),
        "title": contents.titles.last(),
        "cards": cards,
        "columns": columns,
        "lines": lines,
    })
}

fn describe(opened: &Opened, card: &Card, is_whole: bool) -> Value {
    let mut told = Told::new("name", &card.name);
    let is_hidden = !is_inside(&opened.root, &opened.folder.join(&card.name));
    let text = |told: &mut Told, text: &str| {
        if card.style == Some(Style::Document) && !is_whole {
            told.add("words", Some(text.split_whitespace().count()));
        } else {
            told.add("text", Some(text));
        }
    };
    match &card.content {
        _ if is_hidden => told.add("kind", Some("outside the project")),
        Content::Note(written) => {
            told.add("kind", Some(kind_of_note(card.style)));
            text(&mut told, written);
        }
        Content::Board(board) => {
            told.add("kind", Some("board"));
            let path = [&opened.path[..], std::slice::from_ref(&card.name)].concat();
            told.add("board", Some(path.join("/")));
            told.add("title", board.title.as_ref());
            told.add("icon", board.icon.as_ref());
            told.add("cards", Some(board.cards));
            told.add("boards", Some(board.boards));
        }
        Content::Shortcut(shortcut) => {
            told.add("kind", Some("shortcut"));
            told.add("title", Some(&shortcut.name));
            let original = shortcut.original.as_ref();
            told.add("board", original.map(|original| original.path.join("/")));
        }
        Content::Synced(source) => {
            told.add("kind", Some("synced copy"));
            let source = source.as_ref();
            let note = source.map(|source| (source.folder.join(&source.name), source));
            if let Some((file, source)) = note.filter(|(file, _)| is_inside(&opened.root, file)) {
                let inside = file.strip_prefix(&opened.root).unwrap_or(&file);
                told.add("note", Some(inside.to_string_lossy().replace('\\', "/")));
                text(&mut told, &source.text);
            }
        }
        Content::Image(image) => {
            told.add("kind", Some("image"));
            told.add("caption", image.title.as_ref());
            let (width, height) = image.seen_size();
            told.add("pixels", Some([width, height]));
        }
        Content::Link(link) => {
            told.add("kind", Some("link"));
            told.add("url", link.url.as_ref());
            told.add("title", link.title.as_ref());
            told.add("description", link.description.as_ref());
        }
        Content::File(_) => told.add("kind", Some("file")),
    }
    let (x, y) = card.position.unzip();
    told.add_number("x", x);
    told.add_number("y", y);
    told.add_number("w", card.width);
    told.add_number("h", card.height);
    told.add("color", card.color.map(write_color));
    told.add("tags", Some(&card.tags).filter(|tags| !tags.is_empty()));
    told.add("comment", card.comment.as_ref());
    told.add("locked", card.is_locked.then_some(true));
    told.value()
}

fn kind_of_note(style: Option<Style>) -> &'static str {
    match style {
        Some(Style::Heading) => "heading",
        Some(Style::Document) => "document",
        Some(Style::Swatch) => "swatch",
        Some(Style::Unknown) | None => "note",
    }
}

fn describe_column(column: &Column) -> Value {
    let mut told = Told::new("id", &column.id);
    told.add("title", Some(&column.title));
    told.add_number("x", Some(column.x));
    told.add_number("y", Some(column.y));
    told.add_number("w", column.width);
    told.add("cards", Some(&column.cards));
    told.add("collapsed", column.is_collapsed.then_some(true));
    told.add("color", column.color.map(write_color));
    told.add("tags", Some(&column.tags).filter(|tags| !tags.is_empty()));
    told.add("comment", column.comment.as_ref());
    told.add("locked", column.is_locked.then_some(true));
    told.value()
}

fn describe_line(line: &Line) -> Value {
    let mut told = Told::new("id", &line.id);
    told.add("from", Some(describe_end(&line.from)));
    told.add("to", Some(describe_end(&line.to)));
    let arrow = match (line.arrow.has_start(), line.arrow.has_end()) {
        (false, false) => "none",
        (true, false) => "start",
        (false, true) => "end",
        (true, true) => "both",
    };
    told.add("arrow", Some(arrow));
    told.add("label", line.label.as_ref());
    told.add("color", line.color.map(write_color));
    let weight = match line.weight {
        Weight::Thin => Some("thin"),
        Weight::Medium => None,
        Weight::Thick => Some("thick"),
    };
    told.add("weight", weight);
    told.add("dashed", line.is_dashed.then_some(true));
    told.add("locked", line.is_locked.then_some(true));
    told.value()
}

fn describe_end(end: &End) -> Value {
    match end {
        End::Card(card) => json!(card),
        End::Pin { card, x, y } => json!({ "card": card, "x": x, "y": y }),
        End::Column(column) => json!({ "column": column }),
        End::ColumnPin { column, x, y } => json!({ "column": column, "x": x, "y": y }),
        End::Loose { x, y } => json!({ "x": x, "y": y }),
    }
}

struct Told(Map<String, Value>);

impl Told {
    fn new(key: &str, value: &str) -> Self {
        Self(Map::from_iter([(key.into(), value.into())]))
    }

    fn add(&mut self, key: &str, value: Option<impl serde::Serialize>) {
        if let Some(value) = value {
            self.0.insert(key.into(), json!(value));
        }
    }

    fn add_number(&mut self, key: &str, number: Option<f64>) {
        self.add(key, number.map(|number| number.round() as i64));
    }

    fn value(self) -> Value {
        Value::Object(self.0)
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    fn read(started: &Path, board: &str, card: Option<&str>) -> Result<Value, String> {
        let asked = ReadBoard {
            board: Some(board.into()),
            card: card.map(String::from),
        };
        read_board(started, &asked).map(|text| serde_json::from_str(&text).unwrap())
    }

    #[test]
    fn a_board_is_read_with_its_cards_columns_and_lines() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::create_dir(root.join(".mosa")).unwrap();
        fs::create_dir(root.join("menu")).unwrap();
        fs::write(root.join("menu/board.json"), r#"{ "title": "Menu" }"#).unwrap();
        fs::write(root.join("A.md"), "One").unwrap();
        fs::write(root.join("Long.md"), "Many words here").unwrap();
        let layout = json!({
            "cards": [
                { "name": "A.md", "x": 10, "y": 20, "locked": true },
                { "name": "Long.md", "x": 0, "y": 0, "style": "document" },
                { "name": "menu", "x": 5, "y": 5, "icon": "star", "color": "#a9cdf0" },
            ],
            "columns": [{ "id": "c", "title": "C", "x": 0, "y": 0, "cards": [] }],
            "lines": [{ "id": "l", "from": "A.md", "to": { "column": "c" } }],
        });
        fs::write(root.join("board.json"), layout.to_string()).unwrap();

        let home = read(root, "", None).unwrap();
        let note = json!({ "name": "A.md", "kind": "note", "text": "One", "x": 10, "y": 20, "locked": true });
        assert_eq!(home["cards"][0], note);
        assert_eq!(home["cards"][1]["words"], 3);
        assert_eq!(home["cards"][1].get("text"), None);
        assert_eq!(home["cards"][2]["title"], "Menu");
        assert_eq!(home["cards"][2]["board"], "menu");
        assert_eq!(home["columns"][0]["id"], "c");
        assert_eq!(home["lines"][0]["to"], json!({ "column": "c" }));

        let whole = read(root, "", Some("Long.md")).unwrap();
        assert_eq!(whole["text"], "Many words here");
        assert_eq!(
            read(&root.join("menu"), "menu", None).unwrap()["title"],
            "Menu"
        );
    }

    #[test]
    fn nothing_outside_the_project_is_read() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("Project");
        fs::create_dir_all(root.join(".mosa/trash")).unwrap();
        fs::create_dir(dir.path().join("Other")).unwrap();
        assert!(read(&root, "", None).is_ok());
        let outside = dir.path().join("Other").to_string_lossy().into_owned();
        for board in [
            "../Other",
            "..",
            ".",
            ".mosa",
            ".mosa/trash",
            "a//b",
            "..\\Other",
            &outside,
        ] {
            assert!(read(&root, board, None).is_err(), "{board}");
        }
        assert!(read(&root, "", Some("../Other")).is_err());
        assert!(read(&dir.path().join("Other"), "", None).is_err());
    }
}

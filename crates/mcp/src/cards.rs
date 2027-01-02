use std::collections::HashSet;
use std::path::Path;

use board::{Card, Content, Contents, Error, Place, Shift, Style};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::json;

use crate::project::{Opened, explain, find_card};

const NOTE_WIDTH: i64 = 300;
const HEADING_WIDTH: i64 = 400;
const LEAST_WIDTH: i64 = 160;
const LEAST_IMAGE_WIDTH: i64 = 80;

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AddCards {
    /// Folders from the project to the board, such as "characters/villains". Without it, Home.
    pub board: Option<String>,
    pub cards: Vec<NewCard>,
}

#[derive(Clone, Copy, Debug, Deserialize, JsonSchema, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Note,
    Heading,
    Document,
    Board,
    Link,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NewCard {
    /// "note": a short text. "heading": large text that names an area. "document": a long text that
    /// opens in its own sheet. "board": a board inside this one. "link": a web page.
    pub kind: Kind,
    pub x: i64,
    pub y: i64,
    /// Width of a note, a heading or a link. Without it, 300, and 400 for a heading.
    pub w: Option<i64>,
    /// Markdown of a note, a heading or a document.
    pub text: Option<String>,
    /// Title of a board or a document, which need one. In a note it names its file, which the card
    /// does not show.
    pub name: Option<String>,
    /// Address of a link, with http or https.
    pub url: Option<String>,
    /// Background, as #rrggbb. Not for a heading.
    pub color: Option<String>,
    /// Icon of a board: a name from Phosphor Icons, such as "map-trifold", or "text:" with up to
    /// four capital letters or digits.
    pub icon: Option<String>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MoveCards {
    /// Folders from the project to the board, such as "characters/villains". Without it, Home.
    pub board: Option<String>,
    pub moves: Vec<MoveCard>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MoveCard {
    /// The exact name of the card, as read_board gives it.
    pub name: String,
    pub x: i64,
    pub y: i64,
    /// A new width. Without it, the card keeps the one it has.
    pub w: Option<i64>,
}

pub fn add_cards(started: &Path, asked: &AddCards) -> Result<String, String> {
    let opened = Opened::find(started, asked.board.as_deref())?;
    if asked.cards.is_empty() {
        return Err("Give at least one card.".into());
    }
    for (at, card) in asked.cards.iter().enumerate() {
        check_new(card)
            .map_err(|problem| format!("Card {}: {problem} Nothing was added.", at + 1))?;
    }
    let _lock = board::lock(&opened.root).map_err(explain)?;
    opened.read()?;
    let mut names = Vec::new();
    for card in &asked.cards {
        match add(&opened, card) {
            Ok(name) => names.push(name),
            Err(error) => {
                let (at, problem) = (names.len() + 1, explain(error));
                return Err(format!(
                    "Card {at} could not be added: {problem} Added before it: {}.",
                    json!(names)
                ));
            }
        }
    }
    Ok(json!({ "added": names }).to_string())
}

fn check_new(card: &NewCard) -> Result<(), String> {
    let kind = card.kind;
    let is_text = matches!(kind, Kind::Note | Kind::Heading | Kind::Document);
    let is_named = matches!(kind, Kind::Board | Kind::Document);
    let fields = [
        ("text", card.text.is_some(), is_text, is_text),
        ("name", card.name.is_some(), is_text || is_named, is_named),
        (
            "url",
            card.url.is_some(),
            kind == Kind::Link,
            kind == Kind::Link,
        ),
        ("icon", card.icon.is_some(), kind == Kind::Board, false),
        ("color", card.color.is_some(), kind != Kind::Heading, false),
        ("w", card.w.is_some(), !is_named, false),
    ];
    for (field, is_given, is_allowed, is_needed) in fields {
        if is_given && !is_allowed {
            return Err(format!("this kind of card does not use `{field}`."));
        }
        if is_needed && !is_given {
            return Err(format!("this kind of card needs `{field}`."));
        }
    }
    if card
        .text
        .as_ref()
        .is_some_and(|text| text.trim().is_empty())
        && kind != Kind::Document
    {
        return Err("its text is empty.".into());
    }
    if let Some(name) = &card.name {
        check_name(name, kind == Kind::Board)?;
    }
    if let Some(url) = &card.url {
        board::web_address(url).ok_or("its address must start with http:// or https://.")?;
    }
    if let Some(color) = &card.color {
        parse_color(color)?;
    }
    card.w.map_or(Ok(()), |w| check_width(w, LEAST_WIDTH))
}

fn check_name(name: &str, is_title: bool) -> Result<(), String> {
    let is_good = if is_title {
        !name.trim().is_empty()
    } else {
        board::clean_name(name).is_some()
    };
    is_good
        .then_some(())
        .ok_or_else(|| format!("\"{name}\" can't be used as a name."))
}

pub fn parse_color(color: &str) -> Result<u32, String> {
    board::parse_color(color).ok_or_else(|| format!("\"{color}\" is not a color such as #a9cdf0."))
}

fn check_width(width: i64, least: i64) -> Result<(), String> {
    (width >= least)
        .then_some(())
        .ok_or_else(|| format!("the least width is {least}."))
}

fn add(opened: &Opened, new: &NewCard) -> Result<String, Error> {
    let (dir, x, y) = (&opened.folder, new.x, new.y);
    let text = || {
        new.text
            .as_deref()
            .unwrap_or_default()
            .replace("\r\n", "\n")
    };
    let name = |default: &str| {
        let name = new.name.as_deref().and_then(board::clean_name);
        let name = name.unwrap_or_else(|| default.into());
        name.strip_suffix(".md").map(String::from).unwrap_or(name)
    };
    let styled = |default: &str, width, style| {
        board::create_text(dir, &name(default), text(), width, style, x, y)
    };
    let card = match new.kind {
        Kind::Note => styled("Note", Some(new.w.unwrap_or(NOTE_WIDTH)), None)?,
        Kind::Heading => {
            let width = new.w.unwrap_or(HEADING_WIDTH);
            styled("Heading", Some(width), Some(Style::Heading))?
        }
        Kind::Document => styled("Document", None, Some(Style::Document))?,
        Kind::Board => {
            let title = new.name.as_deref().unwrap_or_default();
            board::create_titled_board(dir, title, x, y)?
        }
        Kind::Link => {
            let url = new.url.as_deref().and_then(board::web_address);
            board::create_link(dir, &url.unwrap_or_default(), x, y)?
        }
    };
    let from = Place::of(&card);
    let to = Place {
        color: new.color.as_deref().and_then(board::parse_color),
        icon: new.icon.clone(),
        width: new.w.map(|w| w as f64).or(from.width),
        ..from.clone()
    };
    if to != from {
        let name = card.name.clone();
        let shift = Shift { name, from, to };
        board::change_board(&opened.root, &opened.path, &[shift], &[], &[])?;
    }
    Ok(card.name)
}

pub fn move_cards(started: &Path, asked: &MoveCards) -> Result<String, String> {
    let opened = Opened::find(started, asked.board.as_deref())?;
    let _lock = board::lock(&opened.root).map_err(explain)?;
    let contents = opened.read()?;
    let mut seen = HashSet::new();
    let mut shifts = Vec::new();
    for moved in &asked.moves {
        let shift = plan_move(&contents, moved)
            .and_then(|shift| {
                let is_new = seen.insert(&moved.name);
                is_new
                    .then_some(shift)
                    .ok_or("It is twice in the list.".into())
            })
            .map_err(|problem| format!("\"{}\": {problem} Nothing was moved.", moved.name))?;
        shifts.push(shift);
    }
    if shifts.is_empty() {
        return Err("Give at least one card to move.".into());
    }
    board::change_board(&opened.root, &opened.path, &shifts, &[], &[]).map_err(explain)?;
    Ok(format!("Moved {}.", shifts.len()))
}

fn plan_move(contents: &Contents, moved: &MoveCard) -> Result<Shift, String> {
    let card = find_card(contents, &moved.name)?;
    if card.is_locked {
        return Err("The user locked this card, so it can't be moved.".into());
    }
    let mut columns = contents.columns.iter();
    if let Some(column) = columns.find(|column| column.cards.contains(&card.name)) {
        let title = &column.title;
        return Err(format!("It is in the column \"{title}\", which places it."));
    }
    if let Some(width) = moved.w {
        check_width(width, least_width(card)?)?;
    }
    let from = Place::of(card);
    let to = Place {
        position: Some((moved.x as f64, moved.y as f64)),
        width: moved.w.map(|w| w as f64).or(from.width),
        ..from.clone()
    };
    let name = card.name.clone();
    Ok(Shift { name, from, to })
}

fn least_width(card: &Card) -> Result<i64, String> {
    match card.content {
        Content::Image(_) => Ok(LEAST_IMAGE_WIDTH),
        Content::Note(_) if matches!(card.style, Some(Style::Document | Style::Swatch)) => {
            Err("Its size is always the same: leave `w` out.".into())
        }
        Content::Note(_) | Content::Link(_) | Content::File(_) => Ok(LEAST_WIDTH),
        Content::Synced(_) => Err("It has the width of its note: change it there.".into()),
        Content::Board(_) | Content::Shortcut(_) => {
            Err("Its size is always the same: leave `w` out.".into())
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use serde_json::Value;
    use tempfile::TempDir;

    use super::*;

    fn project() -> TempDir {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir(dir.path().join(".mosa")).unwrap();
        dir
    }

    fn add_all(root: &Path, cards: Value) -> Result<String, String> {
        let asked = serde_json::from_value(json!({ "cards": cards })).unwrap();
        add_cards(root, &asked)
    }

    fn move_all(root: &Path, moves: Value) -> Result<String, String> {
        let asked = serde_json::from_value(json!({ "moves": moves })).unwrap();
        move_cards(root, &asked)
    }

    #[test]
    fn each_kind_of_card_is_added_as_asked() {
        let dir = project();
        let added = add_all(
            dir.path(),
            json!([
                { "kind": "note", "text": "One", "x": 1, "y": 2, "color": "#a9cdf0" },
                { "kind": "note", "text": "Two", "x": 0, "y": 0, "w": 200 },
                { "kind": "heading", "text": "Area", "x": 0, "y": 0 },
                { "kind": "document", "name": "Scene 1", "text": "Long", "x": 0, "y": 0 },
                { "kind": "board", "name": "¿Quién?", "icon": "star", "color": "#99d98c", "x": 3, "y": 4 },
                { "kind": "link", "url": "https://example.com/a", "x": 0, "y": 0, "w": 320 },
            ]),
        );
        let added: Value = serde_json::from_str(&added.unwrap()).unwrap();
        let names = [
            "Note.md",
            "Note 2.md",
            "Heading.md",
            "Scene 1.md",
            "quien",
            "example.com.link",
        ];
        assert_eq!(added["added"], json!(names));
        let cards = board::read(dir.path()).unwrap();
        assert_eq!(cards.len(), names.len());
        let find = |name: &str| cards.iter().find(|card| card.name == name).unwrap();
        assert_eq!(find("Note.md").content, Content::Note("One".into()));
        assert_eq!(find("Note.md").position, Some((1.0, 2.0)));
        assert_eq!(find("Note.md").color, Some(0xa9cdf0));
        assert_eq!(find("Note 2.md").width, Some(200.0));
        assert_eq!(find("Heading.md").style, Some(Style::Heading));
        assert_eq!(find("Scene 1.md").style, Some(Style::Document));
        assert_eq!(find("example.com.link").width, Some(320.0));
        let Content::Board(inside) = &find("quien").content else {
            panic!("not a board");
        };
        assert_eq!(inside.title.as_deref(), Some("¿Quién?"));
        assert_eq!(inside.icon.as_deref(), Some("star"));
    }

    #[test]
    fn a_wrong_card_adds_nothing() {
        let dir = project();
        for wrong in [
            json!({ "kind": "note", "x": 0, "y": 0 }),
            json!({ "kind": "note", "text": " ", "x": 0, "y": 0 }),
            json!({ "kind": "note", "text": "A", "x": 0, "y": 0, "color": "red" }),
            json!({ "kind": "note", "text": "A", "x": 0, "y": 0, "w": 20 }),
            json!({ "kind": "note", "text": "A", "x": 0, "y": 0, "name": "../A" }),
            json!({ "kind": "board", "x": 0, "y": 0 }),
            json!({ "kind": "board", "name": "A", "text": "A", "x": 0, "y": 0 }),
            json!({ "kind": "link", "url": "file:///C:/a", "x": 0, "y": 0 }),
        ] {
            let good = json!({ "kind": "note", "text": "Good", "x": 0, "y": 0 });
            let result = add_all(dir.path(), json!([good, wrong]));
            assert!(result.unwrap_err().starts_with("Card 2: "), "{wrong}");
        }
        assert!(board::read(dir.path()).unwrap().is_empty());
    }

    #[test]
    fn a_move_keeps_the_rest_and_a_wrong_one_changes_nothing() {
        let dir = project();
        let root = dir.path();
        for name in ["A.md", "B.md", "Locked.md", "Held.md"] {
            fs::write(root.join(name), "Text").unwrap();
        }
        let layout = json!({
            "cards": [
                { "name": "A.md", "x": 0, "y": 0, "w": 300, "mine": 1 },
                { "name": "Locked.md", "x": 0, "y": 0, "locked": true },
            ],
            "columns": [{ "id": "c", "title": "C", "x": 0, "y": 0, "cards": ["Held.md"] }],
        });
        fs::write(root.join("board.json"), layout.to_string()).unwrap();
        let before = fs::read(root.join("board.json")).unwrap();
        let good = json!({ "name": "A.md", "x": 5, "y": 5 });
        for wrong in [
            json!({ "name": "None.md", "x": 0, "y": 0 }),
            json!({ "name": "Locked.md", "x": 9, "y": 9 }),
            json!({ "name": "Held.md", "x": 9, "y": 9 }),
            json!({ "name": "B.md", "x": 9, "y": 9, "w": 10 }),
            good.clone(),
        ] {
            assert!(move_all(root, json!([good, wrong])).is_err(), "{wrong}");
        }
        assert!(move_all(root, json!([])).is_err());
        assert_eq!(fs::read(root.join("board.json")).unwrap(), before);

        let unsorted = json!({ "name": "B.md", "x": -7, "y": 8 });
        move_all(root, json!([good, unsorted])).unwrap();
        let text = fs::read_to_string(root.join("board.json")).unwrap();
        let saved: Value = serde_json::from_str(&text).unwrap();
        let moved = json!({ "name": "A.md", "x": 5, "y": 5, "w": 300, "mine": 1 });
        assert_eq!(saved["cards"][0], moved);
        assert_eq!(
            saved["cards"][2],
            json!({ "name": "B.md", "x": -7, "y": 8 })
        );
    }
}

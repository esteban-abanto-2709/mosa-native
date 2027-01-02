use std::path::Path;

use board::{Card, Content, Place, Shift, Style, Titled};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::json;

use crate::cards::parse_color;
use crate::project::{Opened, explain, find_card, is_inside};

#[derive(Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EditCard {
    /// Folders from the project to the board, such as "characters/villains". Without it, Home.
    pub board: Option<String>,
    /// The exact name of the card, as read_board gives it.
    pub name: String,
    /// A part of the text of a note, a heading or a document, exactly as it is now. It must appear
    /// only once. Leave it empty to write in a card without text.
    pub find: Option<String>,
    /// What to write in place of `find`.
    pub replace: Option<String>,
    /// Background, as #rrggbb, or "none" to take it out.
    pub color: Option<String>,
    /// New title of a board.
    pub title: Option<String>,
    /// New icon of a board: a name from Phosphor Icons, such as "map-trifold", or "text:" with up
    /// to four capital letters or digits.
    pub icon: Option<String>,
}

pub fn edit_card(started: &Path, asked: &EditCard) -> Result<String, String> {
    let opened = Opened::find(started, asked.board.as_deref())?;
    let _lock = board::lock(&opened.root).map_err(explain)?;
    let contents = opened.read()?;
    let card = find_card(&contents, &asked.name)?;
    let text = plan_text(&opened, card, asked)?;
    let look = plan_look(card, asked)?;
    if text.is_none() && look.is_none() && asked.title.is_none() {
        return Err(
            "Nothing to change: give `find` and `replace`, `color`, `title` or `icon`.".into(),
        );
    }
    if let Some((before, after)) = text {
        board::change_note(&opened.folder, &card.name, &before, &after).map_err(explain)?;
    }
    let (root, path) = (&opened.root, &opened.path);
    let mut name = card.name.clone();
    if let Some(title) = &asked.title {
        let to = Titled {
            title: Some(title.clone()),
            folder: None,
        };
        let retitled = board::retitle_board(root, path, &name, &to, look.as_ref());
        name = retitled.map_err(explain)?.folder;
    } else if let Some(look) = look {
        board::change_board(root, path, &[look], &[], &[]).map_err(explain)?;
    }
    Ok(json!({ "name": name }).to_string())
}

fn plan_text(
    opened: &Opened,
    card: &Card,
    asked: &EditCard,
) -> Result<Option<(String, String)>, String> {
    let (find, replace) = match (&asked.find, &asked.replace) {
        (None, None) => return Ok(None),
        (Some(find), Some(replace)) => (find, replace),
        _ => return Err("`find` and `replace` go together.".into()),
    };
    match &card.content {
        Content::Note(_) => {}
        Content::Synced(_) => {
            return Err("This is a copy of a note: edit the note that read_board gives.".into());
        }
        _ => return Err("This card has no text to edit.".into()),
    }
    if !is_inside(&opened.root, &opened.folder.join(&card.name)) {
        return Err("This note is outside the project.".into());
    }
    let note = board::read_note(&opened.folder, &card.name).map_err(explain)?;
    let before = note.text();
    let (find, replace) = (find.replace("\r\n", "\n"), replace.replace("\r\n", "\n"));
    let after = if find.is_empty() {
        if !before.trim().is_empty() {
            return Err("The card already has text: say in `find` which part changes.".into());
        }
        replace
    } else {
        let count = before.matches(&find).count();
        if count != 1 {
            return Err(format!(
                "`find` appears {count} times in the text, and it must appear once. Nothing was \
                 changed. This is the text now:\n{before}"
            ));
        }
        before.replacen(&find, &replace, 1)
    };
    if card.style == Some(Style::Swatch) {
        parse_color(after.trim())?;
    }
    Ok(Some((before.into(), after)))
}

fn plan_look(card: &Card, asked: &EditCard) -> Result<Option<Shift>, String> {
    let is_board = matches!(card.content, Content::Board(_));
    if !is_board && (asked.title.is_some() || asked.icon.is_some()) {
        return Err("Only a board has a title and an icon.".into());
    }
    if asked
        .title
        .as_ref()
        .is_some_and(|title| title.trim().is_empty())
    {
        return Err("The title is empty.".into());
    }
    if asked
        .icon
        .as_ref()
        .is_some_and(|icon| icon.trim().is_empty())
    {
        return Err("The icon is empty.".into());
    }
    let from = Place::of(card);
    let mut to = from.clone();
    if let Some(color) = &asked.color {
        match card.content {
            Content::Synced(_) => {
                return Err("It has the color of its note: change it there.".into());
            }
            Content::Shortcut(_) => {
                return Err("It has the color of its board: change it there.".into());
            }
            _ if matches!(card.style, Some(Style::Heading | Style::Swatch)) => {
                return Err("This kind of card does not use `color`.".into());
            }
            _ => {}
        }
        to.color = match color.as_str() {
            "none" => None,
            color => Some(parse_color(color)?),
        };
    }
    if let Some(icon) = &asked.icon {
        to.icon = Some(icon.trim().into());
    }
    let name = card.name.clone();
    let is_asked = asked.color.is_some() || asked.icon.is_some();
    Ok(is_asked.then_some(Shift { name, from, to }))
}

#[cfg(test)]
mod tests {
    use std::fs;

    use serde_json::Value;
    use tempfile::TempDir;

    use super::*;

    fn project() -> TempDir {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::create_dir(root.join(".mosa")).unwrap();
        fs::create_dir(root.join("menu")).unwrap();
        fs::write(root.join("menu/board.json"), r#"{ "title": "Menu" }"#).unwrap();
        fs::write(root.join("A.md"), "One\r\ntwo two\r\n").unwrap();
        fs::write(root.join("Empty.md"), "").unwrap();
        fs::write(root.join("Title.md"), "Title").unwrap();
        let layout = json!({
            "cards": [
                { "name": "A.md", "x": 1, "y": 2, "locked": true, "mine": 1 },
                { "name": "menu", "x": 3, "y": 4, "color": "#a9cdf0" },
                { "name": "Title.md", "x": 0, "y": 0, "style": "heading" },
            ],
            "lines": [{ "id": "l", "from": "A.md", "to": "menu" }],
        });
        fs::write(root.join("board.json"), layout.to_string()).unwrap();
        dir
    }

    fn edit(root: &Path, asked: Value) -> Result<String, String> {
        edit_card(root, &serde_json::from_value(asked).unwrap())
    }

    fn saved(root: &Path) -> Value {
        serde_json::from_slice(&fs::read(root.join("board.json")).unwrap()).unwrap()
    }

    #[test]
    fn a_part_of_the_text_and_the_color_change() {
        let dir = project();
        let root = dir.path();
        let asked =
            json!({ "name": "A.md", "find": "One\n", "replace": "1\n", "color": "#99d98c" });
        edit(root, asked).unwrap();
        assert_eq!(
            fs::read_to_string(root.join("A.md")).unwrap(),
            "1\r\ntwo two\r\n"
        );
        let card = json!({ "name": "A.md", "x": 1, "y": 2, "locked": true, "mine": 1, "color": "#99d98c" });
        assert_eq!(saved(root)["cards"][0], card);
        edit(root, json!({ "name": "A.md", "color": "none" })).unwrap();
        assert_eq!(saved(root)["cards"][0].get("color"), None);
        edit(
            root,
            json!({ "name": "Empty.md", "find": "", "replace": "New" }),
        )
        .unwrap();
        assert_eq!(fs::read_to_string(root.join("Empty.md")).unwrap(), "New");
    }

    #[test]
    fn a_board_gets_a_title_and_its_lines_follow() {
        let dir = project();
        let asked = json!({ "name": "menu", "title": "Food & drinks", "icon": "star" });
        let told = edit(dir.path(), asked).unwrap();
        assert_eq!(told, r#"{"name":"food-drinks"}"#);
        let saved = saved(dir.path());
        assert_eq!(saved["cards"][1]["name"], "food-drinks");
        assert_eq!(saved["cards"][1]["icon"], "star");
        assert_eq!(saved["cards"][1]["color"], "#a9cdf0");
        assert_eq!(saved["lines"][0]["to"], "food-drinks");
    }

    #[test]
    fn a_wrong_edit_changes_nothing() {
        let dir = project();
        let root = dir.path();
        let before = (saved(root), fs::read(root.join("A.md")).unwrap());
        for wrong in [
            json!({ "name": "A.md" }),
            json!({ "name": "None.md", "color": "#99d98c" }),
            json!({ "name": "A.md", "find": "One" }),
            json!({ "name": "A.md", "find": "two", "replace": "2" }),
            json!({ "name": "A.md", "find": "three", "replace": "3" }),
            json!({ "name": "A.md", "find": "", "replace": "3" }),
            json!({ "name": "A.md", "find": "One", "replace": "1", "color": "red" }),
            json!({ "name": "A.md", "title": "A" }),
            json!({ "name": "menu", "title": " " }),
            json!({ "name": "menu", "find": "a", "replace": "b" }),
            json!({ "name": "Title.md", "color": "#99d98c" }),
        ] {
            assert!(edit(root, wrong.clone()).is_err(), "{wrong}");
        }
        assert_eq!((saved(root), fs::read(root.join("A.md")).unwrap()), before);
    }
}

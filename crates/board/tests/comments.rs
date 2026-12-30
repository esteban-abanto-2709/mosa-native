use std::fs;
use std::path::Path;

use board::{ColumnChange, Place, Shift, change, open};
use serde_json::{Value, json};

const LAYOUT: &str = r#"{
  "cards": [
    { "name": "a.md", "x": 0, "y": 0, "comment": "  Who has\nthe key? " },
    { "name": "b.md", "x": 0, "y": 0, "comment": " \n " },
    { "name": "copy.synced", "x": 0, "y": 0, "comment": "Mine" }
  ],
  "columns": [{ "id": "c", "title": "One", "x": 9, "y": 9, "cards": [], "comment": "Too long" }]
}"#;

fn comment_of(root: &Path, name: &str) -> Option<String> {
    let mut cards = open(root, &[]).unwrap().cards.into_iter();
    cards.find(|card| card.name == name).unwrap().comment
}

#[test]
fn the_comment_of_a_card_and_a_column_is_read_saved_and_undone() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::write(root.join("board.json"), LAYOUT).unwrap();
    for name in ["a.md", "b.md", "new.md", "copy.synced"] {
        fs::write(root.join(name), "Note=a.md").unwrap();
    }
    let layout = || -> Value {
        serde_json::from_slice(&fs::read(root.join("board.json")).unwrap()).unwrap()
    };
    assert_eq!(comment_of(root, "a.md").unwrap(), "Who has\nthe key?");
    assert_eq!(comment_of(root, "b.md"), None);
    assert_eq!(comment_of(root, "copy.synced").unwrap(), "Mine");

    let shift = |name: &str, comment: Option<&str>| {
        let cards = open(root, &[]).unwrap().cards.into_iter();
        let from = Place::of(&{ cards }.find(|card| card.name == name).unwrap());
        let to = Place {
            comment: comment.map(String::from),
            ..from.clone()
        };
        let name = name.into();
        Shift { name, from, to }
    };
    let shifts = [shift("a.md", None), shift("new.md", Some("Ask"))];
    let from = open(root, &[]).unwrap().columns.remove(0);
    assert_eq!(from.comment.as_deref(), Some("Too long"));
    let mut to = from.clone();
    to.comment = None;
    let column = ColumnChange {
        from: Some(from),
        to: Some(to),
    };
    change(root, &shifts, std::slice::from_ref(&column), &[]).unwrap();
    let saved = layout();
    assert!(saved["cards"][0].get("comment").is_none());
    assert_eq!(
        saved["cards"][3],
        json!({ "name": "new.md", "comment": "Ask" })
    );
    assert!(saved["columns"][0].get("comment").is_none());

    let back = shifts.map(|Shift { name, from, to }| Shift {
        name,
        from: to,
        to: from,
    });
    change(root, &back, &[column.back()], &[]).unwrap();
    assert_eq!(comment_of(root, "a.md").unwrap(), "Who has\nthe key?");
    assert_eq!(layout()["cards"].as_array().unwrap().len(), 3);
    assert_eq!(layout()["columns"][0]["comment"], "Too long");

    let stale = shift("a.md", Some("Mine"));
    fs::write(
        root.join("board.json"),
        LAYOUT.replace("Who has", "Where is"),
    )
    .unwrap();
    assert!(change(root, &[stale], &[], &[]).is_err());
}

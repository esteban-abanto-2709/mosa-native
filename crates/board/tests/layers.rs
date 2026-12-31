use std::fs;
use std::path::Path;

use board::{Column, ColumnChange, Layers, Restack, open, restack};
use serde_json::Value;
use tempfile::TempDir;

const LAYOUT: &str = r#"{
  "mine": 1,
  "cards": [
    { "name": "a.md", "x": 0, "y": 0, "mine": 2 },
    { "name": "Gone.md", "x": 0, "y": 0 },
    { "name": "Inside.md" },
    { "name": "Café.md", "x": 0, "y": 0 },
    { "name": "c.md", "x": 0, "y": 0 }
  ],
  "columns": [
    { "id": "1", "title": "", "x": 0, "y": 0, "above": "a.md", "mine": 3, "cards": ["Inside.md"] },
    { "id": "2", "title": "", "x": 0, "y": 0, "above": "a.md", "cards": [] }
  ]
}
"#;

fn board() -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("board.json"), LAYOUT).unwrap();
    for name in ["a.md", "Inside.md", "Café.md", "c.md"] {
        fs::write(dir.path().join(name), "").unwrap();
    }
    dir
}

fn layout(root: &Path) -> String {
    fs::read_to_string(root.join("board.json")).unwrap()
}

fn layers(cards: [&str; 3], columns: [&str; 2]) -> Layers {
    Layers {
        cards: cards.map(String::from).into(),
        columns: columns.map(String::from).into(),
    }
}

fn first_to_the_front(root: &Path) -> (Restack, Vec<ColumnChange>) {
    let order = Restack {
        from: layers(["a.md", "Café.md", "c.md"], ["1", "2"]),
        to: layers(["Café.md", "c.md", "a.md"], ["2", "1"]),
    };
    let sink = |column: Column| {
        let mut to = column.clone();
        to.above = None;
        ColumnChange {
            from: Some(column),
            to: Some(to),
        }
    };
    let columns = open(root, &[]).unwrap().columns.into_iter().map(sink);
    (order, columns.collect())
}

#[test]
fn a_new_order_is_saved_and_undone_exactly() {
    let dir = board();
    let root = dir.path();
    let (order, columns) = first_to_the_front(root);
    restack(root, &order, &columns).unwrap();

    let saved: Value = serde_json::from_str(&layout(root)).unwrap();
    let list = |list: &str, key: &str| {
        let entries = saved[list].as_array().unwrap().iter();
        let values = entries.map(|entry| entry[key].as_str().unwrap().to_string());
        values.collect::<Vec<_>>()
    };
    let expected = ["Café.md", "Gone.md", "Inside.md", "c.md", "a.md"];
    assert_eq!(list("cards", "name"), expected);
    assert_eq!(list("columns", "id"), ["2", "1"]);
    assert_eq!(saved["mine"], 1);
    assert_eq!(saved["cards"][4]["mine"], 2);
    assert_eq!(saved["columns"][1]["mine"], 3);
    assert!(saved["columns"][1].get("above").is_none());

    let back: Vec<_> = columns.into_iter().map(ColumnChange::back).collect();
    restack(root, &order.back(), &back).unwrap();
    let before: Value = serde_json::from_str(LAYOUT).unwrap();
    let after: Value = serde_json::from_str(&layout(root)).unwrap();
    assert_eq!(after, before);
}

#[test]
fn an_order_changed_outside_is_left_alone() {
    let dir = board();
    let root = dir.path();
    let (order, columns) = first_to_the_front(root);
    let before = layout(root);
    assert!(restack(root, &order.clone().back(), &columns).is_err());
    assert_eq!(layout(root), before);

    restack(root, &order, &[]).unwrap();
    let after = layout(root);
    assert!(restack(root, &order, &[]).is_err());
    assert_eq!(layout(root), after);
}

#[test]
fn a_deleted_card_does_not_stop_the_others() {
    let dir = board();
    let root = dir.path();
    let (order, _) = first_to_the_front(root);
    let lost = LAYOUT.replace("    { \"name\": \"c.md\", \"x\": 0, \"y\": 0 }\n", "");
    let lost = lost.replace("\"y\": 0 },\n  ],", "\"y\": 0 }\n  ],");
    fs::write(root.join("board.json"), lost).unwrap();
    restack(root, &order, &[]).unwrap();
    let cards = open(root, &[]).unwrap().cards.into_iter();
    let names: Vec<_> = cards.map(|card| card.name).collect();
    assert_eq!(names, ["Café.md", "Inside.md", "a.md", "c.md"]);
}

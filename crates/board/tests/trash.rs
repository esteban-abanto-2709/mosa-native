use std::fs;
use std::path::Path;

use board::{
    Content, Error, delete_forever, empty_trash, read_trash, restore, restore_at, trash,
    undo_restore_at, undo_trash,
};
use serde_json::{Value, json};
use tempfile::TempDir;

fn copy(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for file in fs::read_dir(from).unwrap() {
        let file = file.unwrap();
        let target = to.join(file.file_name());
        if file.path().is_dir() {
            copy(&file.path(), &target);
        } else {
            fs::copy(file.path(), target).unwrap();
        }
    }
}

fn example_copy() -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    let example = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/Garden Party");
    copy(&example, dir.path());
    dir
}

fn json_in(file: &Path) -> Value {
    serde_json::from_slice(&fs::read(file).unwrap()).unwrap()
}

fn layout(dir: &TempDir) -> Value {
    json_in(&dir.path().join("board.json"))
}

fn index(dir: &TempDir) -> Value {
    json_in(&dir.path().join(".mosa/trash/index.json"))
}

fn sorted(mut layout: Value) -> Value {
    for key in ["cards", "lines"] {
        let list = layout[key].as_array_mut().unwrap();
        list.sort_by_key(|value| value.to_string());
    }
    layout
}

#[test]
fn a_board_comes_back_with_everything() {
    let dir = example_copy();
    let before = layout(&dir);
    let id = trash(dir.path(), &[], "Menu", &[]).unwrap().id;

    assert!(!dir.path().join("Menu").exists());
    let held = dir
        .path()
        .join(".mosa/trash")
        .join(&id)
        .join("Menu/Drinks.md");
    assert!(held.exists());
    let entry = &index(&dir)[0];
    assert_eq!(
        (&entry["id"], &entry["type"]),
        (&json!(id), &json!("board"))
    );
    assert_eq!(
        (&entry["name"], &entry["path"]),
        (&json!("Menu"), &json!([]))
    );
    assert_eq!(entry["layout"], before["cards"][4]);
    assert_eq!(entry["lines"], json!([before["lines"][1]]));
    let time = entry["deletedAt"].as_str().unwrap();
    assert!(time.len() == 24 && time.ends_with('Z'), "{time}");
    assert_eq!(layout(&dir)["lines"], json!([before["lines"][0]]));

    let listed = read_trash(dir.path()).unwrap();
    let Content::Board(menu) = &listed[0].card.content else {
        panic!("{:?}", listed[0]);
    };
    assert_eq!((menu.cards, listed[0].card.color), (1, Some(0x7fc8a9)));
    assert_eq!(menu.icon.as_deref(), Some("cooking-pot"));
    assert!(listed[0].deleted_at.is_some());

    let restored = restore(dir.path(), &id).unwrap();
    assert_eq!((restored.path.len(), restored.name.as_str()), (0, "Menu"));
    assert!(dir.path().join("Menu/Drinks.md").exists() && !held.exists());
    assert_eq!(sorted(layout(&dir)), sorted(before));
    assert_eq!(index(&dir), json!([]));
}

#[test]
fn a_line_waits_for_both_of_its_cards() {
    let dir = example_copy();
    let before = layout(&dir);
    let menu = trash(dir.path(), &[], "Menu", &[]).unwrap().id;
    let cafe = trash(dir.path(), &[], "Café corner.md", &[]).unwrap().id;
    restore(dir.path(), &menu).unwrap();
    assert_eq!(layout(&dir)["lines"], json!([before["lines"][0]]));
    restore(dir.path(), &cafe).unwrap();
    assert_eq!(sorted(layout(&dir)), sorted(before));
}

#[test]
fn restoring_never_overwrites_or_loses_a_card() {
    let dir = example_copy();
    let menu = vec!["Menu".to_string()];
    let drinks = trash(dir.path(), &menu, "Drinks.md", &[]).unwrap().id;
    let menu = trash(dir.path(), &[], "Menu", &[]).unwrap().id;
    fs::write(dir.path().join("DRINKS.md"), "other").unwrap();

    let restored = restore(dir.path(), &drinks).unwrap();
    assert!(restored.path.is_empty());
    assert_eq!(restored.name, "Drinks (restored).md");
    assert_eq!(fs::read(dir.path().join("DRINKS.md")).unwrap(), b"other");

    fs::create_dir(dir.path().join("Menu")).unwrap();
    assert_eq!(restore(dir.path(), &menu).unwrap().name, "menu-2");
    let lines = layout(&dir)["lines"].clone();
    assert_eq!(lines[1]["to"], "menu-2");
}

#[test]
fn a_card_returns_to_its_column() {
    let dir = tempfile::tempdir().unwrap();
    for name in ["A.md", "B.md", "C.md"] {
        fs::write(dir.path().join(name), name).unwrap();
    }
    let cards = json!([{ "name": "A.md" }, { "name": "B.md" }, { "name": "C.md" }]);
    let column = json!({ "id": "c", "above": "B.md", "cards": ["A.md", "B.md", "C.md"] });
    let before = json!({ "cards": cards, "columns": [column] });
    fs::write(dir.path().join("board.json"), before.to_string()).unwrap();

    let id = trash(dir.path(), &[], "B.md", &[]).unwrap().id;
    let column = layout(&dir)["columns"][0].clone();
    assert_eq!(
        (&column["above"], &column["cards"]),
        (&json!("A.md"), &json!(["A.md", "C.md"]))
    );
    restore(dir.path(), &id).unwrap();
    let cards = layout(&dir)["columns"][0]["cards"].clone();
    assert_eq!(cards, json!(["A.md", "B.md", "C.md"]));
}

#[test]
fn deleting_forever_takes_only_what_was_asked() {
    let dir = example_copy();
    let menu = trash(dir.path(), &[], "Menu", &[]).unwrap().id;
    let plan = trash(dir.path(), &[], "Rain plan.md", &[]).unwrap().id;
    delete_forever(dir.path(), &menu).unwrap();
    let listed = read_trash(dir.path()).unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].id, plan);
    assert!(!dir.path().join(".mosa/trash").join(menu).exists());

    empty_trash(dir.path()).unwrap();
    empty_trash(dir.path()).unwrap();
    assert!(read_trash(dir.path()).unwrap().is_empty());
    assert!(dir.path().join("Welcome.md").exists());
}

#[test]
fn a_damaged_index_or_layout_touches_nothing() {
    let dir = example_copy();
    let id = trash(dir.path(), &[], "Menu", &[]).unwrap().id;
    let file = dir.path().join(".mosa/trash/index.json");
    let good = fs::read(&file).unwrap();
    fs::write(&file, "[{").unwrap();
    assert!(matches!(
        trash(dir.path(), &[], "Welcome.md", &[]),
        Err(Error::DamagedTrash(_))
    ));
    assert!(read_trash(dir.path()).is_err() && restore(dir.path(), &id).is_err());
    assert!(empty_trash(dir.path()).is_err() && delete_forever(dir.path(), &id).is_err());
    assert_eq!(fs::read(&file).unwrap(), b"[{");
    assert!(dir.path().join("Welcome.md").exists());

    fs::write(&file, &good).unwrap();
    fs::write(dir.path().join("board.json"), "{").unwrap();
    assert!(
        trash(dir.path(), &[], "Welcome.md", &[]).is_err() && restore(dir.path(), &id).is_err()
    );
    assert!(dir.path().join("Welcome.md").exists());
    assert_eq!(fs::read(&file).unwrap(), good);
    assert_eq!(read_trash(dir.path()).unwrap().len(), 1);
}

#[test]
fn an_index_never_reaches_outside_the_trash() {
    let dir = example_copy();
    let root = dir.path().join("Menu");
    fs::create_dir_all(root.join(".mosa/trash")).unwrap();
    let bad = json!([
        { "id": "../..", "name": "Welcome.md", "path": [] },
        { "id": "..", "name": "Drinks.md", "path": [] },
        { "id": "a", "name": "../../Drinks.md", "path": [] },
        { "id": "b", "name": "x.md", "path": ["..", ".."] },
        { "id": "", "name": "index.json", "path": [] },
        { "id": ".", "name": "index.json", "path": [] },
    ]);
    fs::write(root.join(".mosa/trash/index.json"), bad.to_string()).unwrap();
    assert!(read_trash(&root).unwrap().is_empty());
    for id in ["../..", "..", "a", "b", "", "."] {
        assert!(restore(&root, id).is_err() && delete_forever(&root, id).is_err());
    }
    assert!(dir.path().join("Welcome.md").exists() && root.join("Drinks.md").exists());
}

fn bytes(dir: &TempDir) -> Vec<u8> {
    fs::read(dir.path().join("board.json")).unwrap()
}

#[test]
fn undoing_puts_every_card_exactly_where_it_was() {
    let dir = example_copy();
    let mut before = layout(&dir);
    before["columns"] = json!([{ "id": "c", "above": "Menu", "cards": ["Rain plan.md"] }]);
    let mut text = serde_json::to_vec_pretty(&before).unwrap();
    text.push(b'\n');
    fs::write(dir.path().join("board.json"), &text).unwrap();
    let names = ["Welcome.md", "Menu", "Rain plan.md"];
    let removed = names.map(|name| trash(dir.path(), &[], name, &[]).unwrap());
    for removed in removed.iter().rev() {
        undo_trash(dir.path(), removed).unwrap();
    }
    assert_eq!(bytes(&dir), text);
    assert_eq!(index(&dir), json!([]));
    assert!(dir.path().join("Menu/Drinks.md").exists());
}

#[test]
fn undoing_keeps_what_changed_since() {
    let dir = example_copy();
    let removed = trash(dir.path(), &[], "Welcome.md", &[]).unwrap();
    let mut theirs = layout(&dir);
    theirs["cards"][0]["x"] = json!(7);
    fs::write(dir.path().join("board.json"), theirs.to_string()).unwrap();
    fs::write(dir.path().join("Welcome.md"), "theirs").unwrap();
    let restored = undo_trash(dir.path(), &removed).unwrap();

    assert_eq!(restored.name, "Welcome (restored).md");
    assert_eq!(layout(&dir)["cards"][0]["x"], 7);
    assert_eq!(layout(&dir)["cards"][6]["color"], "#ffe08a");
    let text = fs::read(dir.path().join("Welcome.md")).unwrap();
    assert_eq!(text, b"theirs");
    assert!(undo_trash(dir.path(), &removed).is_err());
}

#[test]
fn a_card_whose_column_is_gone_comes_back_where_the_column_was() {
    let root = tempfile::tempdir().unwrap();
    let layout = r#"{ "cards": [{ "name": "b.md", "x": 1, "y": 1 }],
      "columns": [{ "id": "c", "title": "", "x": 40, "y": 10, "cards": ["a.md", "b.md"] }] }"#;
    fs::write(root.path().join("board.json"), layout).unwrap();
    for name in ["a.md", "b.md"] {
        fs::write(root.path().join(name), "text").unwrap();
    }
    let id = board::trash(root.path(), &[], "b.md", &[]).unwrap().id;
    fs::write(root.path().join("board.json"), "{}").unwrap();
    board::restore(root.path(), &id).unwrap();
    let cards = board::read(root.path()).unwrap();
    let card = cards.iter().find(|card| card.name == "b.md").unwrap();
    assert_eq!(card.position, Some((40.0, 130.0)));
}

fn menu() -> Vec<String> {
    vec!["Menu".into()]
}

fn text(dir: &TempDir, file: &str) -> String {
    fs::read_to_string(dir.path().join(file)).unwrap()
}

#[test]
fn a_card_is_dropped_on_another_board_with_its_look_and_goes_back() {
    let dir = example_copy();
    let id = trash(dir.path(), &[], "Guest list.md", &[]).unwrap().id;
    let before = index(&dir);
    let there = json_in(&dir.path().join("Menu/board.json"));

    let dropped = restore_at(dir.path(), &id, &menu(), (300, -20)).unwrap();
    assert_eq!(dropped.name, "Guest list.md");
    let cards = json_in(&dir.path().join("Menu/board.json"))["cards"].clone();
    let expected = json!({
        "name": "Guest list.md", "x": 300, "y": -20, "w": 300, "tags": ["People"]
    });
    assert_eq!(cards[1], expected);
    assert!(
        json_in(&dir.path().join("Menu/board.json"))
            .get("lines")
            .is_none()
    );
    assert_eq!(index(&dir), json!([]));

    let returned = undo_restore_at(dir.path(), &menu(), &dropped).unwrap();
    assert!(returned.left.is_empty() && !dir.path().join("Menu/Guest list.md").exists());
    assert_eq!(json_in(&dir.path().join("Menu/board.json")), there);
    let mut after = index(&dir);
    after[0]["id"] = before[0]["id"].clone();
    assert_eq!(after, before);

    let restored = restore(dir.path(), &returned.id).unwrap();
    assert!(restored.path.is_empty());
    assert_eq!(layout(&dir)["lines"].as_array().unwrap().len(), 2);
}

#[test]
fn a_card_dropped_on_its_own_board_keeps_its_lines_and_leaves_its_column() {
    let dir = example_copy();
    let mut before = layout(&dir);
    before["columns"] = json!([{ "id": "c", "x": 0, "y": 0, "cards": ["Menu"] }]);
    fs::write(dir.path().join("board.json"), before.to_string()).unwrap();
    let id = trash(dir.path(), &[], "Menu", &[]).unwrap().id;
    let saved = index(&dir);

    let dropped = restore_at(dir.path(), &id, &[], (900, 700)).unwrap();
    let now = layout(&dir);
    let card = now["cards"].as_array().unwrap().last().unwrap();
    assert_eq!(
        (&card["x"], &card["icon"]),
        (&json!(900), &json!("cooking-pot"))
    );
    assert_eq!(now["columns"][0]["cards"], json!([]));
    assert_eq!(now["lines"].as_array().unwrap().len(), 2);
    assert!(dir.path().join("Menu/Drinks.md").exists());

    undo_restore_at(dir.path(), &[], &dropped).unwrap();
    let mut after = index(&dir);
    after[0]["id"] = saved[0]["id"].clone();
    assert_eq!(after, saved);
}

#[test]
fn a_dropped_card_never_overwrites_and_gets_its_name_back() {
    let dir = example_copy();
    let id = trash(dir.path(), &[], "Welcome.md", &[]).unwrap().id;
    fs::write(dir.path().join("Menu/welcome.md"), "theirs").unwrap();
    let dropped = restore_at(dir.path(), &id, &menu(), (0, 0)).unwrap();
    assert_eq!(dropped.name, "Welcome (restored).md");
    assert_eq!(text(&dir, "Menu/welcome.md"), "theirs");

    let id = undo_restore_at(dir.path(), &menu(), &dropped).unwrap().id;
    assert_eq!(restore(dir.path(), &id).unwrap().name, "Welcome.md");
    let lines = layout(&dir)["lines"].clone();
    assert!(
        lines
            .as_array()
            .unwrap()
            .iter()
            .any(|line| line["from"] == "Welcome.md")
    );
}

#[test]
fn links_follow_a_dropped_card_there_and_back() {
    let dir = example_copy();
    fs::create_dir(dir.path().join("Plans")).unwrap();
    fs::write(dir.path().join("Plans/To Menu.md"), "[Menu](../Menu)").unwrap();
    fs::write(dir.path().join("Rain plan.md"), "[Menu](Menu)").unwrap();
    let plans = vec!["Plans".to_string()];

    let id = trash(dir.path(), &[], "Rain plan.md", &[]).unwrap().id;
    let note = restore_at(dir.path(), &id, &plans, (0, 0)).unwrap();
    assert_eq!(text(&dir, "Plans/Rain plan.md"), "[Menu](../Menu)");
    let id = trash(dir.path(), &[], "Menu", &[]).unwrap().id;
    let board = restore_at(dir.path(), &id, &plans, (0, 0)).unwrap();
    assert_eq!(text(&dir, "Plans/To Menu.md"), "[Menu](./Menu)");
    assert_eq!(text(&dir, "Plans/Rain plan.md"), "[Menu](./Menu)");

    let menu = undo_restore_at(dir.path(), &plans, &board).unwrap().id;
    assert_eq!(text(&dir, "Plans/To Menu.md"), "[Menu](../Menu)");
    let id = undo_restore_at(dir.path(), &plans, &note).unwrap().id;
    let held = format!(".mosa/trash/{id}/Rain plan.md");
    assert_eq!(text(&dir, &held), "[Menu](./Menu)");
    restore(dir.path(), &menu).unwrap();
    restore(dir.path(), &id).unwrap();
    assert_eq!(text(&dir, "Rain plan.md"), "[Menu](./Menu)");
}

#[test]
fn a_card_that_cannot_be_dropped_stays_in_the_trash() {
    let dir = example_copy();
    let id = trash(dir.path(), &[], "Welcome.md", &[]).unwrap().id;
    let before = index(&dir);
    let gone = vec!["Gone".to_string()];
    assert!(restore_at(dir.path(), &id, &gone, (0, 0)).is_err());
    fs::write(dir.path().join("Menu/board.json"), "{").unwrap();
    assert!(restore_at(dir.path(), &id, &menu(), (0, 0)).is_err());
    assert_eq!(index(&dir), before);
    assert_eq!(read_trash(dir.path()).unwrap().len(), 1);
    assert!(!dir.path().join("Menu/Welcome.md").exists());
}

#[test]
fn a_synced_note_dropped_elsewhere_goes_back_to_its_copy() {
    let dir = example_copy();
    fs::write(dir.path().join("Copy.synced"), "Note=Menu/Drinks.md\n").unwrap();
    let original = text(&dir, "Menu/Drinks.md");
    let id = trash(dir.path(), &menu(), "Drinks.md", &[]).unwrap().id;
    let saved = index(&dir);
    let dropped = restore_at(dir.path(), &id, &[], (0, 0)).unwrap();
    assert_eq!(text(&dir, &dropped.name), original);
    undo_restore_at(dir.path(), &[], &dropped).unwrap();
    let after = index(&dir);
    assert_eq!(after[0]["path"], saved[0]["path"]);
    let cards = board::read(dir.path()).unwrap();
    let notes = cards
        .iter()
        .filter(|card| card.content == Content::Note(original.clone()));
    assert_eq!(notes.count(), 1);
    let id = after[0]["id"].as_str().unwrap();
    let back = restore(dir.path(), id).unwrap();
    assert_eq!(back.path, menu());
    assert_eq!(text(&dir, &format!("Menu/{}", back.name)), original);
}

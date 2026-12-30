use std::fs;

use board::{
    Content, Error, Shift, clean_name, create_board, create_note, name_board, read,
    rename_and_shift, rename_board,
};
use serde_json::{Value, json};

fn layout(dir: &tempfile::TempDir) -> Value {
    serde_json::from_slice(&fs::read(dir.path().join("board.json")).unwrap()).unwrap()
}

#[test]
fn new_cards_never_take_a_name_in_use() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("note.MD"), "mine").unwrap();
    fs::write(dir.path().join("Untitled"), "a file").unwrap();
    let old = json!({ "cards": [{ "name": "Note 2.md", "color": "#fff" }], "extra": [1.50] });
    fs::write(dir.path().join("board.json"), old.to_string()).unwrap();

    assert_eq!(
        create_note(dir.path(), "", 5, -6).unwrap().name,
        "Note 2.md"
    );
    let written = create_note(dir.path(), "one\n\ntwo", 1, 2).unwrap();
    assert_eq!(written.name, "Note 3.md");
    assert_eq!(
        fs::read(dir.path().join("Note 3.md")).unwrap(),
        b"one\n\ntwo"
    );
    let board = create_board(dir.path(), 3, 4).unwrap();
    assert_eq!(board.name, "Untitled 2");
    let color = layout(&dir)["cards"][2]["color"].clone();

    let expected = json!({
        "cards": [
            { "name": "Note 2.md", "x": 5, "y": -6, "w": 300 },
            { "name": "Note 3.md", "x": 1, "y": 2, "w": 300 },
            { "name": "Untitled 2", "x": 3, "y": 4, "color": color },
        ],
        "extra": [1.50],
    });
    assert_eq!(layout(&dir), expected);
    assert_eq!(fs::read(dir.path().join("note.MD")).unwrap(), b"mine");
    let cards = read(dir.path()).unwrap();
    assert!(matches!(cards[2].content, Content::Board(_)) && cards[2].color.is_some());
    assert_eq!(cards[2], board);
    assert_eq!(cards[1], written);
}

#[test]
fn a_damaged_layout_creates_and_renames_nothing() {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("Menu")).unwrap();
    fs::write(dir.path().join("board.json"), "{").unwrap();
    assert!(matches!(
        create_note(dir.path(), "", 0, 0),
        Err(Error::Damaged(_))
    ));
    assert!(create_board(dir.path(), 0, 0).is_err());
    assert!(rename_board(dir.path(), &[], "Menu", "Food").is_err());
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 2);
    assert!(dir.path().join("Menu").exists());
}

#[test]
fn renaming_a_board_follows_it_everywhere_in_its_layout() {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("Menu")).unwrap();
    fs::write(dir.path().join("Menu/Drinks.md"), "tea").unwrap();
    let with = |name: &str| {
        json!({
            "cards": [{ "name": name, "x": 1, "icon": "cooking-pot" }, { "name": "Menu.md" }],
            "columns": [{ "id": "c", "above": name, "cards": ["Other.md", name] }],
            "lines": [
                { "id": "a", "from": name, "to": { "card": name, "x": 1, "y": 0.187 } },
                { "id": "b", "from": { "x": 4, "y": 5 }, "to": { "column": "c" } },
            ],
        })
    };
    fs::write(dir.path().join("board.json"), with("Menu").to_string()).unwrap();

    let name = rename_board(dir.path(), &[], "Menu", " Música y luces ")
        .unwrap()
        .name;
    assert_eq!(name, "Música y luces");
    assert_eq!(layout(&dir), with("Música y luces"));
    let drinks = dir.path().join("Música y luces/Drinks.md");
    assert_eq!(fs::read(drinks).unwrap(), b"tea");

    rename_board(dir.path(), &[], &name, "música Y LUCES").unwrap();
    assert_eq!(layout(&dir), with("música Y LUCES"));
}

#[test]
fn a_bad_or_taken_name_changes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("Menu")).unwrap();
    fs::write(dir.path().join("Plan"), "").unwrap();
    for bad in [
        "",
        " ",
        "a/b",
        "a\\b",
        "a:b",
        "what?",
        ".a",
        "a.",
        "CLAUDE.md",
    ] {
        assert_eq!(clean_name(bad), None, "{bad}");
    }
    for bad in ["nul", "COM1", "aux.txt", &"a".repeat(121)] {
        assert_eq!(clean_name(bad), None, "{bad}");
    }
    for good in ["Año 1", "Console", "COM10", "v1.2"] {
        assert_eq!(clean_name(good).as_deref(), Some(good));
    }
    assert!(matches!(
        rename_board(dir.path(), &[], "Menu", "a?"),
        Err(Error::BadName)
    ));
    assert!(matches!(
        rename_board(dir.path(), &[], "Menu", "PLAN"),
        Err(Error::Taken)
    ));
    assert!(dir.path().join("Menu").exists() && !dir.path().join("board.json").exists());
}

#[test]
fn my_version_is_kept_beside_the_file() {
    let dir = tempfile::tempdir().unwrap();
    let read = |name: &str| fs::read_to_string(dir.path().join(name)).unwrap();
    fs::write(dir.path().join("Plan.md"), "theirs").unwrap();
    let keep = |text| board::keep_my_version(dir.path(), "Plan.md", text).unwrap();

    assert_eq!(keep("mine").as_deref(), Some("Plan (my version).md"));
    assert_eq!(keep("later").as_deref(), Some("Plan (my version) 2.md"));
    assert_eq!(keep("theirs"), None);
    assert_eq!(read("Plan.md"), "theirs");
    assert_eq!(read("Plan (my version).md"), "mine");
    assert_eq!(read("Plan (my version) 2.md"), "later");
}

fn back(shift: &Shift, name: &str) -> Shift {
    Shift {
        name: name.into(),
        from: shift.to.clone(),
        to: shift.from.clone(),
    }
}

#[test]
fn a_name_and_a_look_are_saved_and_undone_together() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("Untitled")).unwrap();
    let plain = json!({ "cards": [{ "name": "Untitled", "x": 1, "y": 2 }] });
    fs::write(root.join("board.json"), plain.to_string()).unwrap();
    let dressed = |name: &str| {
        let card = json!({ "name": name, "x": 1, "y": 2, "color": "#99d98c", "icon": "star" });
        json!({ "cards": [card] })
    };

    for name in ["Música", "Untitled"] {
        let (renamed, look) = name_board(root, &[], "Untitled", name, "star", 0x99d98c).unwrap();
        assert_eq!(renamed.name, name);
        assert_eq!(layout(&dir), dressed(name));

        let undo = back(&look, name);
        rename_and_shift(root, &[], &undo, "Untitled").unwrap();
        assert_eq!(layout(&dir), plain);
        assert!(root.join("Untitled").is_dir());

        rename_and_shift(root, &[], &back(&undo, "Untitled"), name).unwrap();
        assert_eq!(layout(&dir), dressed(name));
        rename_and_shift(root, &[], &undo, "Untitled").unwrap();
    }
}

#[test]
fn a_look_never_replaces_another_one() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("Untitled")).unwrap();
    let card = json!({ "name": "Untitled", "icon": "text:REC" });
    fs::write(
        root.join("board.json"),
        json!({ "cards": [card] }).to_string(),
    )
    .unwrap();

    let (_, look) = name_board(root, &[], "Untitled", "Food", "star", 0x99d98c).unwrap();
    let card = json!({ "name": "Food", "icon": "text:REC", "color": "#99d98c" });
    assert_eq!(layout(&dir), json!({ "cards": [card] }));

    let theirs = json!({ "cards": [{ "name": "Food", "color": "#000000" }] });
    fs::write(root.join("board.json"), theirs.to_string()).unwrap();
    let undone = rename_and_shift(root, &[], &back(&look, "Food"), "Untitled");
    assert!(matches!(undone, Err(Error::Moved(_))));
    assert!(root.join("Food").is_dir());
    assert_eq!(layout(&dir), theirs);
}

#[test]
fn a_refused_name_gives_no_look() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("Untitled")).unwrap();
    fs::create_dir(root.join("Menu")).unwrap();
    for name in ["menu", "a?"] {
        assert!(name_board(root, &[], "Untitled", name, "star", 0).is_err());
    }
    assert!(root.join("Untitled").is_dir() && !root.join("board.json").exists());
}

use std::fs;

use board::{Content, Error, convert_column, open, revert_column, trash};
use serde_json::{Value, json};
use tempfile::TempDir;

fn write(dir: &TempDir, name: &str, text: &str) {
    let file = dir.path().join(name);
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(file, text).unwrap();
}

fn text(dir: &TempDir, name: &str) -> String {
    fs::read_to_string(dir.path().join(name)).unwrap_or_else(|error| panic!("{name}: {error}"))
}

fn layout(dir: &TempDir, name: &str) -> Value {
    serde_json::from_str(&text(dir, name)).unwrap()
}

fn has(dir: &TempDir, name: &str) -> bool {
    dir.path().join(name).exists()
}

fn look(_: &str) -> (String, u32) {
    ("rocket".into(), 0x123456)
}

fn names(cards: &Value) -> Vec<&str> {
    let cards = cards.as_array().unwrap().iter();
    cards.map(|card| card["name"].as_str().unwrap()).collect()
}

fn story() -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    for (name, text) in [
        ("Out.md", "[one](One.md)"),
        ("One.md", "[out](Out.md)"),
        ("Two.md", "two"),
        ("Top.md", ""),
        ("Sub/In.md", ""),
        ("go.shortcut", "Board=Sub\n"),
        ("copy.synced", "Note=Two.md\n"),
    ] {
        write(&dir, name, text);
    }
    let saved = json!({
        "cards": [
            { "name": "Out.md", "x": 0, "y": 0 },
            { "name": "Two.md", "x": 1, "y": 2, "w": 340 },
            { "name": "One.md", "color": "#a9cdf0", "later": 1 },
            { "name": "Top.md", "x": 9, "y": 9 }
        ],
        "columns": [
            { "id": "first", "title": "", "x": 0, "y": 0, "above": "Out.md", "cards": [] },
            {
                "id": "act", "title": " Act 1: \"who?\" ", "x": 40, "y": 50, "w": 400, "above": "Out.md",
                "color": "#ffe08a", "comment": "Check", "tags": ["Idea"], "locked": true, "later": 2,
                "cards": ["Two.md", "Lost.md", "Sub", "One.md"]
            },
            { "id": "last", "title": "", "x": 0, "y": 0, "above": "Out.md", "cards": [] }
        ],
        "lines": [
            { "id": "own", "from": "Out.md", "to": { "column": "act", "x": 0, "y": 1 }, "arrow": "end" },
            { "id": "outer", "from": "Out.md", "to": { "card": "One.md", "x": 0, "y": 0 }, "arrow": "end" },
            { "id": "inner", "from": "One.md", "to": "Two.md", "arrow": "end", "label": "in" },
            { "id": "both", "from": "One.md", "to": { "column": "act" }, "arrow": "end" },
            { "id": "loose", "from": { "x": 1, "y": 1 }, "to": "Top.md", "arrow": "end" }
        ]
    });
    write(&dir, "board.json", &saved.to_string());
    dir
}

#[test]
fn a_column_becomes_a_board_and_comes_back_as_it_was() {
    let dir = story();
    let before = layout(&dir, "board.json");
    let done = convert_column(dir.path(), &[], "act", look).unwrap();
    assert_eq!((done.name.as_str(), done.color), ("Act 1 who", 0xffe08a));

    let home = layout(&dir, "board.json");
    assert_eq!(names(&home["cards"]), ["Out.md", "Act 1 who", "Top.md"]);
    assert_eq!(
        home["cards"][1],
        json!({
            "name": "Act 1 who", "x": 40, "y": 50, "color": "#ffe08a", "icon": "rocket",
            "tags": ["Idea"], "comment": "Check", "locked": true
        })
    );
    assert_eq!(home["columns"][0]["above"], "Out.md");
    assert_eq!(home["columns"][1]["id"], "last");
    assert_eq!(home["columns"][1]["above"], "Act 1 who");
    let lines = home["lines"].as_array().unwrap();
    let ends: Vec<_> = lines.iter().map(|it| (&it["id"], &it["to"])).collect();
    assert_eq!(
        ends,
        [
            (&json!("own"), &json!("Act 1 who")),
            (&json!("outer"), &json!("Act 1 who")),
            (&json!("loose"), &json!("Top.md"))
        ]
    );
    let inside = open(&dir.path().join("Act 1 who"), &[]).unwrap();
    let cards: Vec<_> = { inside.cards.iter() }
        .map(|card| (card.name.as_str(), card.position, card.color))
        .collect();
    assert_eq!(
        cards,
        [
            ("Two.md", None, None),
            ("Sub", None, None),
            ("One.md", None, Some(0xa9cdf0))
        ]
    );
    assert_eq!(inside.lines.len(), 1);
    assert_eq!(inside.lines[0].label.as_deref(), Some("in"));
    assert_eq!(text(&dir, "go.shortcut"), "Board=Act 1 who/Sub\n");
    assert_eq!(text(&dir, "copy.synced"), "Note=Act 1 who/Two.md\n");
    assert_eq!(text(&dir, "Out.md"), "[one](./Act%201%20who/One.md)");
    assert_eq!(text(&dir, "Act 1 who/One.md"), "[out](../Out.md)");

    let back = revert_column(dir.path(), &[], &done).unwrap();
    assert!(!back.keeps_board && !has(&dir, "Act 1 who"));
    assert_eq!(layout(&dir, "board.json"), before);
    assert_eq!(text(&dir, "go.shortcut"), "Board=Sub\n");
    assert_eq!(text(&dir, "copy.synced"), "Note=Two.md\n");
    assert_eq!(text(&dir, "Out.md"), "[one](./One.md)");
    assert_eq!(text(&dir, "One.md"), "[out](./Out.md)");
}

#[test]
fn undo_keeps_a_board_that_got_something_new() {
    let dir = story();
    let done = convert_column(dir.path(), &[], "act", look).unwrap();
    write(&dir, "Act 1 who/New.md", "new");
    write(&dir, "One.md", "taken");
    let mut inside = layout(&dir, "Act 1 who/board.json");
    inside["cards"][0]["color"] = json!("#7fc8a9");
    write(&dir, "Act 1 who/board.json", &inside.to_string());

    let back = revert_column(dir.path(), &[], &done).unwrap();
    assert!(back.keeps_board);
    assert_eq!(back.cards[2].name, "One 2.md");
    assert_eq!(text(&dir, "Act 1 who/New.md"), "new");
    assert_eq!(text(&dir, "One.md"), "taken");
    let home = open(dir.path(), &[]).unwrap();
    let column = home.columns.iter().find(|it| it.id == "act").unwrap();
    assert_eq!(column.cards, ["Two.md", "Sub", "One 2.md"]);
    let card = |name: &str| home.cards.iter().find(|card| card.name == name).unwrap();
    assert_eq!(card("Act 1 who").position, Some((40.0, -130.0)));
    assert_eq!(card("Two.md").color, Some(0x7fc8a9));
    assert_eq!(card("Two.md").position, Some((1.0, 2.0)));
    let line = |id: &str| home.lines.iter().find(|line| line.id == id);
    assert_eq!(line("own").unwrap().to.column(), Some("act"));
    assert_eq!(line("outer").unwrap().to.card(), Some("One 2.md"));
    assert_eq!(line("both").unwrap().from.card(), Some("One 2.md"));
    assert_eq!(home.lines.len(), 5);
}

#[test]
fn undo_brings_back_what_is_left_and_what_was_drawn() {
    let dir = story();
    let done = convert_column(dir.path(), &[], "act", look).unwrap();
    trash(dir.path(), &["Act 1 who".into()], "One.md", &[]).unwrap();
    let mut inside = layout(&dir, "Act 1 who/board.json");
    inside["lines"] = json!([{ "id": "new", "from": "Sub", "to": "Two.md", "arrow": "none" }]);
    write(&dir, "Act 1 who/board.json", &inside.to_string());
    let mut home = layout(&dir, "board.json");
    let lines = home["lines"].as_array_mut().unwrap();
    lines.push(json!({ "id": "later", "from": "Top.md", "to": "Act 1 who", "arrow": "end" }));
    write(&dir, "board.json", &home.to_string());

    let back = revert_column(dir.path(), &[], &done).unwrap();
    assert!(!back.keeps_board && !has(&dir, "Act 1 who"));
    let home = open(dir.path(), &[]).unwrap();
    let column = home.columns.iter().find(|it| it.id == "act").unwrap();
    assert_eq!(column.cards, ["Two.md", "Sub"]);
    let last = home.columns.iter().find(|it| it.id == "last").unwrap();
    assert_eq!(last.above.as_deref(), Some("Out.md"));
    let line = |id: &str| home.lines.iter().find(|line| line.id == id).unwrap();
    assert_eq!(line("outer").to.column(), Some("act"));
    assert_eq!(line("later").to.column(), Some("act"));
    let is_new = |line: &&board::Line| line.from.card() == Some("Sub");
    assert_eq!(home.lines.iter().filter(is_new).count(), 1);
}

#[test]
fn a_cover_or_a_column_also_keeps_the_board() {
    for (file, text) in [
        (".portada.png", ""),
        (
            "board.json",
            r#"{ "columns": [{ "id": "a", "title": "", "x": 0, "y": 0, "cards": [] }] }"#,
        ),
    ] {
        let dir = story();
        let done = convert_column(dir.path(), &[], "act", look).unwrap();
        write(&dir, &format!("Act 1 who/{file}"), text);
        assert!(revert_column(dir.path(), &[], &done).unwrap().keeps_board);
        assert!(has(&dir, &format!("Act 1 who/{file}")));
    }
}

#[test]
fn the_name_of_the_board_is_free_and_fits_a_folder() {
    let long = "a".repeat(150);
    for (title, name) in [
        ("", "Untitled 2"),
        ("???", "Untitled 2"),
        ("con", "Untitled 2"),
        ("CLAUDE.md", "Untitled 2"),
        ("food", "food 2"),
        (" ..a/b\n c. ", "a b c"),
        (&long, &long[..120]),
    ] {
        let dir = tempfile::tempdir().unwrap();
        write(&dir, "In/Untitled/Note.md", "");
        write(&dir, "In/Food/Note.md", "");
        let saved = json!({
            "columns": [{ "id": "c", "title": title, "x": 1.4, "y": 2, "collapsed": true, "cards": [] }],
            "later": 1
        });
        write(&dir, "In/board.json", &saved.to_string());
        let path = ["In".to_string()];
        let done = convert_column(dir.path(), &path, "c", look).unwrap();
        assert_eq!(done.name, name);
        let home = open(&dir.path().join("In"), &[]).unwrap();
        assert!(home.columns.is_empty());
        let board = &home.cards[0];
        assert_eq!((board.name.as_str(), board.color), (name, Some(0x123456)));
        assert_eq!(board.position, Some((1.0, 2.0)));
        assert!(
            matches!(&board.content, Content::Board(it) if it.icon.as_deref() == Some("rocket"))
        );
        revert_column(dir.path(), &path, &done).unwrap();
        assert_eq!(layout(&dir, "In/board.json"), saved);
        assert!(!has(&dir, &format!("In/{name}")));
    }
}

#[test]
fn a_conversion_that_fails_changes_nothing() {
    let dir = story();
    let before = layout(&dir, "board.json");
    let refused = convert_column(dir.path(), &[], "nope", look);
    assert!(matches!(refused, Err(Error::ColumnMoved)));
    assert_eq!(layout(&dir, "board.json"), before);

    let done = convert_column(dir.path(), &[], "act", look).unwrap();
    let after = layout(&dir, "board.json");
    write(&dir, "Act 1 who/board.json", "{");
    assert!(revert_column(dir.path(), &[], &done).is_err());
    assert_eq!(layout(&dir, "board.json"), after);
    assert!(has(&dir, "Act 1 who/Two.md") && !has(&dir, "Two.md"));

    fs::remove_dir_all(dir.path().join("Act 1 who")).unwrap();
    let refused = revert_column(dir.path(), &[], &done);
    assert!(matches!(refused, Err(Error::Gone(_))));
    assert_eq!(layout(&dir, "board.json"), after);
}

#[cfg(windows)]
#[test]
fn a_card_that_cannot_move_leaves_the_column_whole() {
    use std::os::windows::fs::OpenOptionsExt;

    let dir = story();
    let before = layout(&dir, "board.json");
    let mut options = fs::OpenOptions::new();
    let held = options
        .read(true)
        .share_mode(0)
        .open(dir.path().join("One.md"));
    assert!(convert_column(dir.path(), &[], "act", look).is_err());
    drop(held);
    assert_eq!(layout(&dir, "board.json"), before);
    assert!(has(&dir, "Two.md") && has(&dir, "Sub/In.md"));
    assert!(!has(&dir, "Act 1 who"));
}

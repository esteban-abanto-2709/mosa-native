use std::fs;
use std::path::Path;

use board::search::Texts;
use board::{
    Content, Error, Retitled, Titled, open, read_titles, read_trash, retitle_board, title_board,
    trash,
};
use serde_json::{Value, json};
use tempfile::TempDir;

const TITLE: &str = "¿Quién mató a Ana?";

fn write(root: &Path, file: &str, text: &str) {
    let file = root.join(file);
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(file, text).unwrap();
}

fn project() -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    let layout = format!("{{ \"title\": \" {TITLE} \" }}");
    write(dir.path(), "ana/board.json", &layout);
    write(dir.path(), "ana/Clues/A key.md", "wet");
    write(dir.path(), "Way.shortcut", "Board=ana\n");
    dir
}

fn path(text: &str) -> Vec<String> {
    text.split_terminator('/').map(String::from).collect()
}

#[test]
fn a_board_shows_its_title_wherever_it_is_read() {
    let dir = project();
    let root = dir.path();
    let cards = open(root, &[]).unwrap().cards;
    let titles: Vec<_> = cards.iter().map(|card| card.title()).collect();
    assert_eq!(titles, ["Way.shortcut", TITLE]);
    assert!(matches!(&cards[0].content, Content::Shortcut(way) if way.name == TITLE));
    assert_eq!(
        open(root, &path("ana/Clues")).unwrap().titles,
        [TITLE, "Clues"]
    );

    let texts = Texts::read(root);
    assert_eq!(texts.named("quien mato", "Home")[0].path, path("ana"));
    assert!(
        texts
            .named("ana", "Home")
            .iter()
            .all(|about| about.path == ["ana"])
    );
    let hits = &texts.search("quien")[0].hits;
    let labels: Vec<_> = hits.iter().map(|hit| hit.label.text.as_str()).collect();
    assert_eq!(labels, [TITLE, TITLE]);
    let key = &texts.search("wet")[0].about;
    assert_eq!(key.titles, [TITLE, "Clues"]);
}

#[test]
fn the_trash_says_the_titles_of_deleted_boards_too() {
    let dir = project();
    let root = dir.path();
    trash(root, &path("ana/Clues"), "A key.md", &[]).unwrap();
    trash(root, &[], "ana", &[]).unwrap();
    let trashed = read_trash(root).unwrap();
    let board = trashed.iter().find(|it| it.card.name == "ana").unwrap();
    assert_eq!(board.card.title(), TITLE);
    let key = trashed
        .iter()
        .find(|it| it.card.name == "A key.md")
        .unwrap();
    assert_eq!(key.titles, [TITLE, "Clues"]);
}

#[test]
fn a_title_that_cannot_be_read_is_the_name_of_the_folder() {
    let dir = tempfile::tempdir().unwrap();
    for layout in ["{ \"title\": 7 }", "{ \"title\": \"  \" }", "{"] {
        write(dir.path(), "Menu/board.json", layout);
        assert_eq!(open(dir.path(), &[]).unwrap().cards[0].title(), "Menu");
    }
    for outside in ["../Menu", "C:/Menu"] {
        assert_eq!(read_titles(dir.path(), &path(outside)), path(outside));
    }
}

fn layout(root: &Path, file: &str) -> Value {
    serde_json::from_slice(&fs::read(root.join(file)).unwrap()).unwrap()
}

fn text(root: &Path, file: &str) -> String {
    fs::read_to_string(root.join(file)).unwrap()
}

fn retitle(root: &Path, folder: &str, title: &str) -> Retitled {
    let to = Titled {
        title: Some(title.into()),
        folder: None,
    };
    retitle_board(root, &[], folder, &to, None).unwrap()
}

#[test]
fn the_folder_of_a_board_is_a_standard_name_made_from_its_title() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("Menu")).unwrap();
    let mut folder = "Menu".to_string();
    let long = format!("{} end", "word ".repeat(12).trim());
    for (title, expected) in [
        (TITLE, "quien-mato-a-ana"),
        ("  Act 1:   \"who?\" ", "act-1-who"),
        ("Привет", "privet"),
        ("???", "board"),
        ("con", "con-2"),
        ("../up", "up"),
        (
            &long,
            "word-word-word-word-word-word-word-word-word-word-word-word",
        ),
        (&"a".repeat(200), &"a".repeat(60)),
    ] {
        let done = retitle(root, &folder, title);
        assert_eq!(done.folder, expected, "{title}");
        assert!(root.join(expected).is_dir());
        folder = done.folder;
    }
    assert_eq!(fs::read_dir(root).unwrap().count(), 2);
}

#[test]
fn boards_can_share_a_title_but_never_a_folder() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(root, "QUIEN-MATO-A-ANA", "a file");
    for (folder, expected) in [("One", "quien-mato-a-ana-2"), ("Two", "quien-mato-a-ana-3")] {
        fs::create_dir(root.join(folder)).unwrap();
        let done = retitle(root, folder, TITLE);
        assert_eq!((&*done.folder, &*done.title), (expected, TITLE));
    }
    assert_eq!(
        retitle(root, "quien-mato-a-ana-3", "Quien mato a Ana").folder,
        "quien-mato-a-ana-3"
    );
}

#[test]
fn a_title_is_undone_with_its_exact_folder() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(root, "Año 1/board.json", r#"{ "later": 1, "cards": [] }"#);
    write(root, "Way.shortcut", "Board=Año 1\n");
    write(root, "Note.md", "[year](./A%C3%B1o%201)");
    let home = json!({ "cards": [{ "name": "Año 1", "x": 1, "y": 2 }, { "name": "Note.md" }],
        "lines": [{ "id": "a", "from": "Año 1", "to": "Note.md" }] });
    write(root, "board.json", &home.to_string());

    let done = retitle(root, "Año 1", "Year: one");
    assert!(done.left.is_empty());
    assert_eq!(done.folder, "year-one");
    let inside = layout(root, "year-one/board.json");
    assert_eq!(
        inside,
        json!({ "title": "Year: one", "later": 1, "cards": [] })
    );
    assert_eq!(layout(root, "board.json")["lines"][0]["from"], "year-one");
    assert_eq!(text(root, "Way.shortcut"), "Board=year-one\n");
    assert_eq!(text(root, "Note.md"), "[year](./year-one)");

    let back = retitle_board(root, &[], "year-one", &done.before, None).unwrap();
    assert_eq!((&*back.folder, &*back.title), ("Año 1", "Año 1"));
    assert_eq!(layout(root, "board.json"), home);
    assert_eq!(
        layout(root, "Año 1/board.json"),
        json!({ "later": 1, "cards": [] })
    );
    assert_eq!(text(root, "Way.shortcut"), "Board=Año 1\n");

    let again = retitle_board(root, &[], "Año 1", &back.before, None).unwrap();
    assert_eq!((&*again.folder, &*again.title), ("year-one", "Year: one"));
}

#[test]
fn a_first_title_gives_only_the_look_that_is_missing() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("untitled")).unwrap();
    let card = json!({ "name": "untitled", "x": 1, "y": 2, "color": "#000000" });
    write(root, "board.json", &json!({ "cards": [card] }).to_string());
    let (done, look) = title_board(root, &[], "untitled", TITLE, "star", 0x99d98c).unwrap();
    let card = &layout(root, "board.json")["cards"][0];
    assert_eq!(
        (&card["icon"], &card["color"]),
        (&json!("star"), &json!("#000000"))
    );

    let look = board::Shift {
        name: done.folder.clone(),
        from: look.to,
        to: look.from,
    };
    retitle_board(root, &[], &done.folder, &done.before, Some(&look)).unwrap();
    assert!(layout(root, "board.json")["cards"][0].get("icon").is_none());
    assert!(root.join("untitled").is_dir());
}

#[test]
fn what_cannot_be_read_is_not_titled() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(root, "Menu/board.json", "{");
    let to = Titled::default();
    let damaged = retitle_board(root, &[], "Menu", &to, None);
    assert!(matches!(damaged, Err(Error::Damaged(_))));
    assert!(matches!(
        retitle_board(root, &[], "Gone", &to, None),
        Err(Error::Gone(_))
    ));
    assert_eq!(text(root, "Menu/board.json"), "{");
}

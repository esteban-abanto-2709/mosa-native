use std::fs;
use std::path::Path;

use board::search::Texts;
use board::{Content, open, read_titles, read_trash, trash};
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
    assert_eq!(texts.named("quien mato")[0].path, path("ana"));
    assert!(texts.named("ana").iter().all(|about| about.path == ["ana"]));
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

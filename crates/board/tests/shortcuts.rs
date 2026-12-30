use std::fs;
use std::path::Path;

use board::{Content, Original, Shortcut, open, read_trash, trash};
use tempfile::TempDir;

const HOME: &str =
    r##"{ "cards": [{ "name": "Menu", "x": 0, "y": 0, "icon": "pot", "color": "#112233" }] }"##;

fn project(shortcut: &str) -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    for folder in ["Menu/Hot", "Crew"] {
        fs::create_dir_all(dir.path().join(folder)).unwrap();
    }
    fs::write(dir.path().join("board.json"), HOME).unwrap();
    fs::write(dir.path().join("Menu/Tea.md"), "Tea").unwrap();
    fs::write(dir.path().join("Crew/Way.shortcut"), shortcut).unwrap();
    dir
}

fn crew(root: &Path) -> Shortcut {
    let card = open(root, &["Crew".into()]).unwrap().cards.remove(0);
    match card.content {
        Content::Shortcut(shortcut) => shortcut,
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_shortcut_looks_like_the_board_it_opens() {
    let dir = project("Board=Menu\n");
    fs::write(dir.path().join("Menu/.portada.png"), "x").unwrap();
    let Shortcut { name, original } = crew(dir.path());
    let Original {
        path,
        folder,
        color,
        board,
    } = original.unwrap();
    assert_eq!((&*name, &path[..]), ("Menu", &["Menu".to_string()][..]));
    assert_eq!(folder, dir.path().join("Menu"));
    assert_eq!(
        (color, board.icon.as_deref()),
        (Some(0x112233), Some("pot"))
    );
    assert_eq!((board.boards, board.cards), (1, 1));
    assert_eq!(board.cover.unwrap().file, ".portada.png");

    let home = open(dir.path(), &[]).unwrap().cards;
    let crew = home.iter().find(|card| card.name == "Crew").unwrap();
    let Content::Board(crew) = &crew.content else {
        panic!("{crew:?}");
    };
    assert_eq!((crew.boards, crew.cards), (1, 0));
}

#[test]
fn a_shortcut_that_leads_nowhere_keeps_the_name_of_the_board() {
    for (written, name) in [
        ("Board=Menu/Gone", "Gone"),
        ("Board=Menu/Tea.md", "Tea.md"),
        ("Board=", "Way"),
        ("Board=..", ".."),
        ("Board=.trash", ".trash"),
        ("", "Way"),
    ] {
        let shortcut = crew(project(written).path());
        assert_eq!(
            (&*shortcut.name, shortcut.original),
            (name, None),
            "{written}"
        );
    }
}

#[test]
fn a_shortcut_in_the_trash_still_shows_its_board() {
    let dir = project("Board=Menu/Hot\n");
    trash(dir.path(), &["Crew".into()], "Way.shortcut", &[]).unwrap();
    let trashed = read_trash(dir.path()).unwrap().remove(0);
    let Content::Shortcut(shortcut) = trashed.card.content else {
        panic!("{:?}", trashed.card);
    };
    assert_eq!(shortcut.name, "Hot");
    assert_eq!(shortcut.original.unwrap().path, ["Menu", "Hot"]);
}

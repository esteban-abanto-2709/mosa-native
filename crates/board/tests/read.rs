use std::fs;
use std::path::Path;

use board::{Board, Content, Error, read};

#[test]
fn reads_the_example_board() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/Garden Party");
    let cards = read(&dir).unwrap();

    let names: Vec<_> = cards.iter().map(|card| card.name.as_str()).collect();
    assert_eq!(
        names,
        [
            "Welcome.md",
            "Guest list.md",
            "Piñata.md",
            "Café corner.md",
            "Menu",
            "Lantern.svg",
            "Rain plan.md",
        ]
    );
    assert_eq!(cards[0].position, Some((80.0, 60.0)));
    assert_eq!((cards[0].width, cards[0].height), (Some(340.0), None));
    assert_eq!(
        (cards[3].width, cards[3].height),
        (Some(300.0), Some(200.0))
    );
    assert!(matches!(&cards[0].content, Content::Note(text) if text.contains("garden")));
    let menu = Board {
        title: None,
        boards: 0,
        cards: 1,
        icon: Some("cooking-pot".into()),
        cover: None,
    };
    assert_eq!(cards[4].content, Content::Board(menu));
    assert_eq!(cards[4].color, Some(0x7fc8a9));
    assert_eq!(cards[0].color, Some(0xffe08a));
    let Content::Image(lantern) = &cards[5].content else {
        panic!("{:?}", cards[5].content);
    };
    assert_eq!((lantern.width, lantern.height), (240.0, 200.0));
    assert_eq!(lantern.title.as_deref(), Some("Paper lantern"));
    assert!(lantern.is_vector);
}

#[test]
fn a_missing_layout_is_empty() {
    let dir = tempfile::tempdir().unwrap();
    for name in ["b.md", "a.MD", ".hidden", "CLAUDE.md", "CLAUDE.local.md"] {
        fs::write(dir.path().join(name), "text").unwrap();
    }

    let cards = read(dir.path()).unwrap();

    let names: Vec<_> = cards.iter().map(|card| card.name.as_str()).collect();
    assert_eq!(names, ["a.MD", "b.md"]);
    assert!(cards.iter().all(|card| card.position.is_none()));
}

#[test]
fn a_folder_is_a_board_that_counts_only_its_cards() {
    let dir = tempfile::tempdir().unwrap();
    let board = dir.path().join("Música y luces.md");
    fs::create_dir_all(board.join("Nested/Deeper")).unwrap();
    fs::create_dir(board.join(".trash")).unwrap();
    for name in [
        "a.md",
        "b.png",
        ".hidden",
        "board.json",
        "CLAUDE.md",
        "CLAUDE.local.md",
    ] {
        fs::write(board.join(name), "{}").unwrap();
    }
    fs::create_dir(dir.path().join("Empty")).unwrap();

    let layout = r##"{ "cards": [{ "name": "Empty", "color": "red", "icon": 7 }] }"##;
    fs::write(dir.path().join("board.json"), layout).unwrap();

    let cards = read(dir.path()).unwrap();

    assert_eq!(cards[0].content, Content::Board(Board::default()));
    assert_eq!(cards[1].name, "Música y luces.md");
    let expected = Board {
        boards: 1,
        cards: 2,
        ..Default::default()
    };
    assert_eq!(cards[1].content, Content::Board(expected));
    assert_eq!(read(&board).unwrap().len(), 3);
}

#[test]
fn a_damaged_layout_is_an_error() {
    let dir = tempfile::tempdir().unwrap();
    for text in ["", "{ \"cards\": [", "[]", "{ \"cards\": {} }"] {
        fs::write(dir.path().join("board.json"), text).unwrap();
        assert!(matches!(read(dir.path()), Err(Error::Damaged(_))), "{text}");
    }
}

#[test]
fn matches_accents_written_in_another_form() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("Cafe\u{301} n\u{303}.md"), "").unwrap();
    fs::write(
        dir.path().join("board.json"),
        "{ \"cards\": [{ \"name\": \"Caf\u{e9} \u{f1}.md\", \"x\": 1, \"y\": 2 }] }",
    )
    .unwrap();

    assert_eq!(read(dir.path()).unwrap()[0].position, Some((1.0, 2.0)));
}

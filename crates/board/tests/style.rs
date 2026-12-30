use std::fs;
use std::path::Path;

use board::{
    Card, Content, Place, Shift, Style, change_note, create_heading, create_swatch, create_table,
    create_todo, read, read_trash, shift, trash,
};
use tempfile::TempDir;

const LAYOUT: &str = r##"{
  "cards": [
    { "name": "a.md", "x": 1, "y": 2, "h": 90, "color": "#FFE08A" },
    { "name": "b.md", "x": 1, "y": 2, "style": "document", "tags": ["x"] },
    { "name": "c.md", "x": 1, "y": 2, "color": "red", "style": 7 },
    { "name": "d.md", "x": 1, "y": 2, "style": "swatch" }
  ]
}
"##;

fn open() -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("board.json"), LAYOUT).unwrap();
    for name in ["a.md", "b.md", "c.md", "d.md"] {
        fs::write(dir.path().join(name), "# One\r\ntwo").unwrap();
    }
    dir
}

fn card(dir: &Path, name: &str) -> Card {
    let mut cards = read(dir).unwrap().into_iter();
    cards.find(|card| card.name == name).unwrap()
}

fn change(dir: &Path, name: &str, change: impl Fn(&mut Place)) -> Shift {
    let from = Place::of(&card(dir, name));
    let mut to = from.clone();
    change(&mut to);
    let shift = Shift {
        name: name.into(),
        from,
        to,
    };
    board::shift(dir, std::slice::from_ref(&shift)).unwrap();
    shift
}

type Create = fn(&std::path::Path, i64, i64) -> Result<Card, board::Error>;

#[test]
fn colors_and_styles_are_read() {
    let dir = open();
    let looks = read(dir.path()).unwrap();
    let looks: Vec<_> = looks.iter().map(|card| (card.color, card.style)).collect();
    let expected = [
        (Some(0xffe08a), None),
        (None, Some(Style::Unknown)),
        (None, Some(Style::Unknown)),
        (None, Some(Style::Swatch)),
    ];
    assert_eq!(looks, expected);
}

#[test]
fn a_color_changes_nothing_else_and_is_undone() {
    let dir = open();
    let layout = || fs::read_to_string(dir.path().join("board.json")).unwrap();
    let done = change(dir.path(), "b.md", |place| place.color = Some(0x00ff0a));
    let written = layout();
    assert!(written.contains(r##""color": "#00ff0a""##), "{written}");
    assert!(written.contains(r#""style": "document""#), "{written}");
    assert!(written.contains("tags"), "{written}");

    let theirs = written.replace("#00ff0a", "#123456");
    fs::write(dir.path().join("board.json"), &theirs).unwrap();
    let back = Shift {
        name: done.name,
        from: done.to,
        to: done.from,
    };
    assert!(shift(dir.path(), std::slice::from_ref(&back)).is_err());
    assert_eq!(layout(), theirs);

    fs::write(dir.path().join("board.json"), &written).unwrap();
    shift(dir.path(), &[back]).unwrap();
    assert_eq!(card(dir.path(), "b.md").color, None);
    assert_eq!(card(dir.path(), "b.md").style, Some(Style::Unknown));
    assert!(layout().contains(r##""color": "red""##));
}

#[test]
fn a_note_becomes_a_heading_and_back_with_the_same_file() {
    let dir = open();
    let before = card(dir.path(), "a.md");
    change(dir.path(), "a.md", |place| {
        place.style = Some(Style::Heading)
    });
    let heading = card(dir.path(), "a.md");
    assert_eq!(heading.style, Some(Style::Heading));
    change(dir.path(), "a.md", |place| place.style = None);
    assert_eq!(card(dir.path(), "a.md"), before);
    assert_eq!(fs::read(dir.path().join("a.md")).unwrap(), b"# One\r\ntwo");
}

#[test]
fn a_text_is_changed_only_if_it_is_the_one_expected() {
    let dir = open();
    let file = dir.path().join("d.md");
    fs::write(&file, "#A9CDF0\r\n").unwrap();
    change_note(dir.path(), "d.md", "#A9CDF0\n", "#000000\n").unwrap();
    assert_eq!(fs::read(&file).unwrap(), b"#000000\r\n");
    assert!(change_note(dir.path(), "d.md", "#A9CDF0\n", "#111111\n").is_err());
    assert_eq!(fs::read(&file).unwrap(), b"#000000\r\n");
    assert!(change_note(dir.path(), "gone.md", "", "#111111\n").is_err());
}

#[test]
fn headings_and_swatches_are_created_and_keep_their_look_in_the_trash() {
    let dir = tempfile::tempdir().unwrap();
    for (create, name, text) in [
        (create_todo as Create, "To-do.md", board::TODO),
        (create_table, "Table.md", board::TABLE),
    ] {
        let card = create(dir.path(), 1, 2).unwrap();
        assert_eq!((card.name.as_str(), card.width), (name, Some(300.0)));
        assert_eq!(
            std::fs::read_to_string(dir.path().join(name)).unwrap(),
            text
        );
        std::fs::remove_file(dir.path().join(name)).unwrap();
    }
    let heading = create_heading(dir.path(), 1, 2).unwrap();
    let swatch = create_swatch(dir.path(), 3, 4).unwrap();
    assert_eq!((&*heading.name, &*swatch.name), ("Heading.md", "Color.md"));
    assert_eq!(heading.content, Content::Note("Heading".into()));
    assert_eq!(swatch.content, Content::Note("#A9CDF0\n".into()));
    assert_eq!(read(dir.path()).unwrap(), [heading, swatch]);

    trash(dir.path(), &[], "Color.md", &[]).unwrap();
    assert_eq!(
        read_trash(dir.path()).unwrap()[0].card.style,
        Some(Style::Swatch)
    );
}

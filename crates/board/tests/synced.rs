use std::fs;
use std::path::Path;

use board::{Card, Content, Error, Place, Shift, Source, Style, change_board, open};
use serde_json::{Value, json};
use tempfile::TempDir;

const CAST: &str = r##"{ "cards": [{ "name": "Ana.md", "x": 1, "y": 2, "w": 340, "h": 90,
    "color": "#112233", "style": "heading", "tags": ["Idea"], "comment": "Hers", "locked": true }] }"##;
const HOME: &str = r##"{ "cards": [{ "name": "Ana.synced", "x": 5, "y": 6, "w": 999,
    "color": "#ffffff", "tags": ["Other"], "comment": "Mine" }] }"##;

fn project(files: &[(&str, &str)]) -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("Cast")).unwrap();
    for (name, text) in files {
        fs::write(dir.path().join(name), text).unwrap();
    }
    dir
}

fn card(root: &Path, name: &str) -> Card {
    let cards = open(root, &[]).unwrap().cards.into_iter();
    { cards }.find(|card| card.name == name).unwrap()
}

#[test]
fn a_copy_has_the_text_and_the_look_of_its_note_and_its_own_place() {
    let dir = project(&[
        ("Cast/Ana.md", "Ana"),
        ("Cast/board.json", CAST),
        ("Ana.synced", "Note=Cast/Ana.md\n"),
        ("board.json", HOME),
    ]);
    let copy = card(dir.path(), "Ana.synced");
    assert_eq!(
        copy,
        Card {
            name: "Ana.synced".into(),
            content: Content::Synced(Some(Source {
                folder: dir.path().join("Cast"),
                name: "Ana.md".into(),
                text: "Ana".into(),
            })),
            position: Some((5.0, 6.0)),
            width: Some(340.0),
            height: Some(90.0),
            color: Some(0x112233),
            style: Some(Style::Heading),
            tags: vec!["Idea".into()],
            comment: Some("Mine".into()),
            is_locked: false,
        }
    );
}

#[test]
fn a_copy_without_its_note_has_no_look() {
    for written in [
        "",
        "Note=Cast/Gone.md",
        "Note=Cast",
        "Note=../Ana.md",
        "Note=board.json",
    ] {
        let dir = project(&[("Ana.synced", written), ("board.json", HOME)]);
        let copy = card(dir.path(), "Ana.synced");
        assert_eq!(copy.content, Content::Synced(None), "{written}");
        assert_eq!((copy.width, copy.color, copy.tags.len()), (None, None, 0));
        assert_eq!(copy.comment.as_deref(), Some("Mine"));
    }
}

fn layout(dir: &TempDir, name: &str) -> Value {
    serde_json::from_slice(&fs::read(dir.path().join(name)).unwrap()).unwrap()
}

fn shift(root: &Path, name: &str, change: impl Fn(&mut Place)) -> Shift {
    let from = Place::of(&card(root, name));
    let mut to = from.clone();
    change(&mut to);
    let name = name.into();
    Shift { name, from, to }
}

fn back(Shift { name, from, to }: Shift) -> Shift {
    let (from, to) = (to, from);
    Shift { name, from, to }
}

#[test]
fn the_look_goes_to_the_note_and_the_place_stays_with_the_copy() {
    let home = r#"{ "cards": [{ "name": "Ana.synced", "x": 5, "y": 6 }] }"#;
    let dir = project(&[
        ("Cast/Ana.md", "Ana"),
        ("Cast/board.json", CAST),
        ("Ana.synced", "Note=Cast/Ana.md\n"),
        ("board.json", home),
    ]);
    let (cast, own) = (layout(&dir, "Cast/board.json"), layout(&dir, "board.json"));
    let shift = shift(dir.path(), "Ana.synced", |place| {
        place.position = Some((50.0, 60.0));
        place.comment = Some("New".into());
        place.color = Some(0xffffff);
        place.style = None;
        place.width = Some(200.0);
        place.height = None;
        place.tags.push("Two".into());
    });
    change_board(dir.path(), &[], std::slice::from_ref(&shift), &[], &[]).unwrap();
    assert_eq!(
        layout(&dir, "board.json")["cards"],
        json!([{ "name": "Ana.synced", "x": 50, "y": 60, "comment": "New" }])
    );
    assert_eq!(
        layout(&dir, "Cast/board.json")["cards"],
        json!([{ "name": "Ana.md", "x": 1, "y": 2, "w": 200, "color": "#ffffff",
            "tags": ["Idea", "Two"], "comment": "Hers", "locked": true }])
    );
    change_board(dir.path(), &[], &[back(shift)], &[], &[]).unwrap();
    assert_eq!(layout(&dir, "Cast/board.json"), cast);
    assert_eq!(layout(&dir, "board.json"), own);
}

#[test]
fn a_note_and_its_copies_change_together_once() {
    let dir = project(&[
        ("Ana.md", "Ana"),
        ("Ana 2.synced", "Note=Ana.md\n"),
        ("Ana 3.synced", "Note=Ana.md\n"),
    ]);
    let names = ["Ana.md", "Ana 2.synced", "Ana 3.synced"];
    let shifts = names.map(|name| {
        shift(dir.path(), name, |place| {
            place.color = Some(0x112233);
        })
    });
    change_board(dir.path(), &[], &shifts, &[], &[]).unwrap();
    let entry = json!([{ "name": "Ana.md", "color": "#112233" }]);
    assert_eq!(layout(&dir, "board.json")["cards"], entry);
    change_board(dir.path(), &[], &shifts.map(back), &[], &[]).unwrap();
    assert_eq!(layout(&dir, "board.json")["cards"], json!([]));
}

#[test]
fn a_look_that_changed_outside_leaves_both_boards_alone() {
    let dir = project(&[
        ("Cast/Ana.md", "Ana"),
        ("Cast/board.json", CAST),
        ("Ana.synced", "Note=Cast/Ana.md\n"),
        ("board.json", HOME),
    ]);
    let shift = shift(dir.path(), "Ana.synced", |place| {
        place.position = Some((50.0, 60.0));
        place.color = None;
    });
    let theirs = CAST.replace("#112233", "#445566");
    fs::write(dir.path().join("Cast/board.json"), &theirs).unwrap();
    let result = change_board(dir.path(), &[], std::slice::from_ref(&shift), &[], &[]);
    assert!(matches!(result, Err(Error::Moved(name)) if name == "Ana.md"));
    let read = |name: &str| fs::read_to_string(dir.path().join(name)).unwrap();
    assert_eq!(
        (read("Cast/board.json"), read("board.json")),
        (theirs, HOME.into())
    );

    fs::remove_file(dir.path().join("Cast/Ana.md")).unwrap();
    let result = change_board(dir.path(), &[], &[shift], &[], &[]);
    assert!(matches!(result, Err(Error::Moved(name)) if name == "Ana.synced"));
    assert_eq!(read("board.json"), HOME);
}

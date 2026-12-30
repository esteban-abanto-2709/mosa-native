use std::fs;
use std::path::Path;

use board::{Card, Content, Source, Style, open};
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

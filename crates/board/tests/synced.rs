use std::fs;
use std::path::Path;

use board::search::{Kind, Place, Texts};
use board::{
    Card, Content, Error, Parcel, Place as Look, Shift, Source, Style, change_board, copy_cards,
    create_synced, list_copies, open,
};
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

fn shift(root: &Path, name: &str, change: impl Fn(&mut Look)) -> Shift {
    let from = Look::of(&card(root, name));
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

#[test]
fn a_copy_of_a_copy_leads_to_the_note() {
    let dir = project(&[("Cast/Ana.md", "Ana"), ("Cast/board.json", CAST)]);
    let cast = ["Cast".to_string()];
    let copy = create_synced(dir.path(), &cast, "Ana.md", 21, 22).unwrap();
    assert_eq!((&*copy.name, copy.color), ("Ana 2.synced", Some(0x112233)));
    assert_eq!((copy.position, copy.comment), (Some((21.0, 22.0)), None));
    let other = create_synced(dir.path(), &cast, &copy.name, 41, 42).unwrap();
    assert_eq!(other.name, "Ana 3.synced");
    let text = fs::read_to_string(dir.path().join("Cast/Ana 3.synced")).unwrap();
    assert_eq!(text, "Note=Cast/Ana.md\n");
    assert_eq!(
        layout(&dir, "Cast/board.json")["cards"][2],
        json!({ "name": "Ana 3.synced", "x": 41, "y": 42 })
    );
    for name in ["Gone.md", "board.json"] {
        let result = create_synced(dir.path(), &cast, name, 0, 0);
        assert!(matches!(result, Err(Error::Gone(gone)) if gone == name));
    }
}

#[test]
fn only_a_note_that_has_copies_is_duplicated_as_another() {
    let dir = project(&[
        ("Cast/Ana.md", "Ana"),
        ("Cast/board.json", CAST),
        ("Bo.md", "Bo"),
    ]);
    let copy = |path: &str, name: &str| {
        let path: Vec<_> = path.split_terminator('/').map(String::from).collect();
        let cards = vec![(name.to_string(), Some((7, 8)))];
        let parcel = Parcel {
            path,
            cards,
            lines: Vec::new(),
        };
        copy_cards(dir.path(), &parcel, &[])
            .unwrap()
            .cards
            .remove(0)
    };
    assert_eq!(copy("Cast", "Ana.md"), "Ana.md");
    create_synced(dir.path(), &[], "Bo.md", 0, 0).unwrap();
    assert_eq!(copy("", "Bo.md"), "Bo 3.synced");
    assert_eq!(copy("", "Bo 2.synced"), "Bo 4.synced");
    for name in ["Bo 3.synced", "Bo 4.synced"] {
        let text = fs::read_to_string(dir.path().join(name)).unwrap();
        assert_eq!(text, "Note=Bo.md\n", "{name}");
    }

    create_synced(dir.path(), &["Cast".into()], "Ana.md", 0, 0).unwrap();
    let name = copy("Cast", "Ana.md");
    let cards = layout(&dir, "board.json")["cards"].clone();
    let entry = cards
        .as_array()
        .unwrap()
        .iter()
        .find(|it| it["name"] == *name);
    let expected = json!({ "name": name, "x": 7, "y": 8, "comment": "Hers", "locked": true });
    assert_eq!(entry, Some(&expected));

    assert_eq!(copy("", "Cast"), "cast-2");
    assert!(dir.path().join("cast-2/Ana.md").exists());
}

#[test]
fn the_copies_of_each_note_are_listed_with_their_boards() {
    let dir = project(&[
        ("Cast/Ana.md", "Ana"),
        ("Ana.synced", "Note=Cast/Ana.md\n"),
        ("Two.synced", "Note=Cast/Ana.md\n"),
        ("Lost.synced", "Note=Gone.md\n"),
        ("Bo.md", "Bo"),
    ]);
    let all = list_copies(dir.path());
    assert_eq!(all.len(), 1);
    assert_eq!(
        (&*all[0].path, &*all[0].name),
        (&["Cast".to_string()][..], "Ana.md")
    );
    let cards = all[0].cards.iter();
    let cards: Vec<_> = cards
        .map(|(about, name)| (about.path.join("/"), &**name))
        .collect();
    let expected = [("Cast", "Ana.md"), ("", "Ana.synced"), ("", "Two.synced")];
    assert_eq!(cards, expected.map(|(path, name)| (path.to_string(), name)));
}

#[test]
fn a_text_is_found_once_and_the_comment_of_a_copy_stays() {
    let dir = project(&[
        ("Cast/Ana.md", "She brings the lamp"),
        ("Cast/board.json", CAST),
        ("Ana.synced", "Note=Cast/Ana.md\n"),
        ("board.json", HOME),
    ]);
    let texts = Texts::read(dir.path());
    for typed in ["lamp", "Ana", "Idea", "Other"] {
        let groups = texts.search(typed).into_iter();
        let places: Vec<_> = groups.flat_map(|it| it.hits).map(|hit| hit.place).collect();
        let found = (typed != "Other").then(|| Place::Card("Ana.md".into()));
        assert_eq!(places, Vec::from_iter(found), "{typed}");
    }
    let comments = texts.commented("Mine");
    let hit = &comments[0].hits[0];
    assert_eq!(
        (hit.kind, &hit.place),
        (Kind::Note, &Place::Card("Ana.synced".into()))
    );
}

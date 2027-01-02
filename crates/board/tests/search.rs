use std::fs;
use std::path::Path;

use board::search::{Group, Kind, Marked, Place, Texts};
use tempfile::TempDir;

const HOME: &str = r##"{
  "cards": [{ "name": "Capítulo 1", "color": "#f4d1d1" }, { "name": "photo.png", "title": "The old piñata" }],
  "columns": [{ "id": "c1", "title": "Act Ñandú", "cards": [] }, { "id": "c2", "cards": [] }],
  "lines": [
    { "id": "l1", "from": { "x": 0, "y": 0 }, "to": { "x": 9, "y": 9 }, "label": "Same\ntáble?" },
    { "id": "l2", "from": "gone.md", "to": { "x": 9, "y": 9 }, "label": "Same ghost" }
  ]
}"##;

fn project() -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    let write = |file: &str, text: &str| {
        let file = dir.path().join(file);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, text).unwrap();
    };
    write("board.json", HOME);
    write("photo.png", "");
    write("Plan.PDF", "zumbido");
    write("site.link", "URL=https://example.com/a\nTitle=Café Zoo\n");
    write(
        "Capítulo 1/escena.md",
        "# Escena\n\nEl **zumbido** de las luces.",
    );
    write("Capítulo 1/board.json", "{ damaged");
    write(".trash/1/capitulo.md", "zumbido");
    write("CLAUDE.md", "zumbido");
    dir
}

fn find(dir: &Path, typed: &str) -> Vec<Group> {
    Texts::read(dir).search(typed)
}

fn shown(Marked { text, marks }: &Marked) -> String {
    let mut shown = text.clone();
    for mark in marks.iter().rev() {
        shown.insert(mark.end, '}');
        shown.insert(mark.start, '{');
    }
    shown
}

fn hits(dir: &TempDir, typed: &str) -> Vec<(Kind, String, Option<String>)> {
    let groups = find(dir.path(), typed);
    let hits = groups.iter().flat_map(|group| &group.hits);
    hits.map(|hit| (hit.kind, shown(&hit.label), hit.around.as_ref().map(shown)))
        .collect()
}

fn note(text: &str) -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("note.md"), text).unwrap();
    dir
}

fn around(text: &str, typed: &str) -> Option<String> {
    hits(&note(text), typed).pop()?.2
}

#[test]
fn everything_written_on_a_board_is_found() {
    let dir = project();
    let some = |text: &str| Some(text.to_string());
    let expected = [
        ("CAPITULO", Kind::Board, "{Capítulo} 1", None),
        (
            "zumbido",
            Kind::Note,
            "escena",
            some("Escena El {zumbido} de las luces."),
        ),
        ("pinata", Kind::Image, "photo", some("The old {piñata}")),
        ("plan", Kind::File, "{Plan}", None),
        (
            "cafe",
            Kind::Link,
            "site",
            some("{Café} Zoo · https://example.com/a"),
        ),
        ("nandu", Kind::Column, "Act {Ñandú}", None),
        ("same table", Kind::Line, "{Same táble}?", None),
    ];
    for (typed, kind, label, around) in expected {
        assert_eq!(hits(&dir, typed), [(kind, label.into(), around)], "{typed}");
    }
    for typed in ["z", " z ", "", "ghost", "nothing"] {
        assert!(hits(&dir, typed).is_empty(), "{typed}");
    }
}

#[test]
fn results_say_where_they_are() {
    let dir = project();
    let [home] = &find(dir.path(), "capitulo")[..] else {
        panic!()
    };
    assert_eq!((home.about.boards, home.about.cards), (1, 3));
    assert!(home.about.path.is_empty() && home.about.modified.is_some());
    assert_eq!(home.hits[0].place, Place::Card("Capítulo 1".into()));

    let [chapter] = &find(dir.path(), "zumbido")[..] else {
        panic!()
    };
    assert_eq!(chapter.about.path, ["Capítulo 1"]);
    assert_eq!(chapter.about.color, Some(0xf4d1d1));

    let place = |typed| find(dir.path(), typed)[0].hits[0].place.clone();
    assert_eq!(place("act"), Place::Column("c1".into()));
    assert_eq!(place("same"), Place::Line("l1".into()));
}

#[test]
fn a_note_is_found_without_its_symbols() {
    let styled = r##"<span style="color:#F52929">Decisive **lead**</span>er; <mark style="background:#FFCE26">now</mark>"##;
    let shown = around(styled, "decisive leader");
    assert_eq!(shown.as_deref(), Some("{Decisive leader}; now"));
    assert_eq!(around(styled, "span"), None);
    assert_eq!(around(styled, "ffce26"), None);
    let shown = around("- [x] Use `snake_case`", "snake_case");
    assert_eq!(shown.as_deref(), Some("Use {snakecase}"));
    assert_eq!(around("some text", "**"), None);
}

#[test]
fn the_text_around_is_cut_by_letters() {
    let text = format!("{}wanted{}", "ñ".repeat(60), "é".repeat(100));
    let expected = format!("…{}{{wanted}}{}…", "ñ".repeat(40), "é".repeat(84));
    assert_eq!(around(&text, "wanted"), Some(expected));
}

#[test]
fn marks_cover_whole_letters() {
    let shown = around("Cafe\u{301} CAFÉ İstanbul", "cafe");
    assert_eq!(shown.as_deref(), Some("{Cafe\u{301}} {CAFÉ} İstanbul"));
    let shown = around("İstanbul", "istanbul");
    assert_eq!(shown.as_deref(), Some("{İstanbul}"));
    let shown = around("각각", "\u{1100}\u{1161}");
    assert_eq!(shown.as_deref(), Some("{각}{각}"));
}

#[test]
fn cards_and_columns_are_found_by_their_tags() {
    let dir = note(&"long ".repeat(40));
    let layout = r#"{
      "cards": [{ "name": "note.md", "x": 0, "y": 0, "tags": ["Por aprobár", "Idea"] }],
      "columns": [{ "id": "c", "cards": [], "tags": ["idéa"] }, { "id": "d", "cards": [] }]
    }"#;
    fs::write(dir.path().join("board.json"), layout).unwrap();
    let found = |groups: Vec<Group>| {
        let hits = groups.into_iter().flat_map(|group| group.hits);
        hits.map(|hit| (hit.label.text, hit.tags.join(",")))
            .collect::<Vec<_>>()
    };
    let hit = |label: &str, tags: &str| (label.to_string(), tags.to_string());
    let expected = [hit("note", "Idea"), hit("", "idéa")];
    assert_eq!(found(find(dir.path(), "idea")), expected);
    let approve = [hit("note", "Por aprobár")];
    assert_eq!(found(find(dir.path(), "aprobar")), approve);
    assert!(find(dir.path(), "untitled").is_empty());

    let tagged = Texts::read(dir.path()).tagged("IDEA");
    let around = tagged[0].hits[0].around.clone().unwrap();
    assert_eq!(around.text.chars().count(), 91);
    assert_eq!(found(tagged), [hit("note", ""), hit("", "")]);
    assert!(Texts::read(dir.path()).tagged("Ide").is_empty());
}

#[test]
fn comments_are_listed_whole_and_filtered_by_their_text_or_card() {
    let dir = tempfile::tempdir().unwrap();
    let layout = r#"{
      "cards": [{ "name": "note.md", "comment": " ¿Más té?\nAsk " }, { "name": "other.md" }],
      "columns": [{ "id": "c", "title": "Drinks", "cards": [], "comment": "Too long" }]
    }"#;
    fs::write(dir.path().join("board.json"), layout).unwrap();
    for name in ["note.md", "other.md"] {
        fs::write(dir.path().join(name), "text").unwrap();
    }
    let texts = Texts::read_names(dir.path());
    let found = |typed: &str| -> Vec<(String, String, usize)> {
        let hits = texts.commented(typed).into_iter().flat_map(|it| it.hits);
        hits.map(|hit| {
            let comment = hit.comment.unwrap();
            (hit.label.text, comment.text, comment.marks.len())
        })
        .collect()
    };
    let hit = |label: &str, text: &str, marks| (label.to_string(), text.to_string(), marks);
    let note = |marks| hit("note", "¿Más té?\nAsk", marks);
    assert_eq!(found(""), [note(0), hit("Drinks", "Too long", 0)]);
    assert_eq!(found(" MAS te "), [note(1)]);
    assert_eq!(found("drínks"), [hit("Drinks", "Too long", 0)]);
    assert!(found("text").is_empty());
}

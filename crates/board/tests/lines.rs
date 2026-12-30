use std::fs;

use board::{Arrow, Bend, End, Line, LineChange, Weight, change, open};
use serde_json::{Value, json};
use tempfile::TempDir;

const LAYOUT: &str = r##"{
  "cards": [{ "name": "a.md", "x": 1, "y": 2 }, { "name": "Café.md", "x": 300, "y": 2 }],
  "lines": [
    { "id": "1", "from": "a.md", "to": "Café.md", "arrow": "both", "note": "mine" },
    { "id": "2", "from": { "card": "a.md", "x": 2, "y": 0.5 }, "to": { "x": 9, "y": -4 },
      "arrow": "odd", "bend": { "along": 0.5, "off": -24.5 }, "weight": "thin", "dashed": true,
      "label": " Hi ", "labelHidden": true, "color": "#FF0000", "locked": true, "note": "mine" },
    { "id": "3", "from": "gone.md", "to": "a.md", "arrow": "end" },
    { "id": "4", "from": "a.md", "to": { "column": "c" }, "arrow": "end" },
    { "id": "5", "from": "a.md", "to": { "card": "a.md", "x": 0, "y": 0 } },
    { "id": "1", "from": "a.md", "to": { "x": 0, "y": 0 } },
    7
  ]
}
"##;

fn folder(layout: &str) -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("board.json"), layout).unwrap();
    for name in ["a.md", "Cafe\u{301}.md"] {
        fs::write(dir.path().join(name), "text").unwrap();
    }
    dir
}

fn layout(dir: &TempDir) -> Value {
    serde_json::from_str(&fs::read_to_string(dir.path().join("board.json")).unwrap()).unwrap()
}

fn lines(dir: &TempDir) -> Vec<Line> {
    open(dir.path(), &[]).unwrap().lines
}

fn edit(line: &Line, edit: impl Fn(&mut Line)) -> LineChange {
    let mut to = line.clone();
    edit(&mut to);
    LineChange {
        from: Some(line.clone()),
        to: Some(to),
    }
}

#[test]
fn only_the_lines_that_can_be_drawn_are_read() {
    let lines = lines(&folder(LAYOUT));
    let ids: Vec<_> = lines.iter().map(|line| line.id.as_str()).collect();
    assert_eq!(ids, ["1", "2"]);
    assert_eq!(lines[0].arrow, Arrow::Both);
    assert_eq!(lines[0].to, End::Card("Cafe\u{301}.md".into()));
    let line = &lines[1];
    let (x, y) = (1.0, 0.5);
    let card = "a.md".into();
    assert_eq!(line.from, End::Pin { card, x, y });
    assert_eq!(line.to, End::Loose { x: 9.0, y: -4.0 });
    let (along, off) = (0.5, -24.5);
    assert_eq!(line.bend, Some(Bend { along, off }));
    assert_eq!((line.arrow, line.weight), (Arrow::End, Weight::Thin));
    assert_eq!(line.label.as_deref(), Some("Hi"));
    assert_eq!(line.color, Some(0xff0000));
    assert!(line.is_dashed && line.hides_label && line.is_locked);
}

#[test]
fn a_change_touches_only_what_changed_and_is_undone() {
    let dir = folder(LAYOUT);
    let before = layout(&dir);
    let mut expected = before.clone();
    expected["lines"][0]["label"] = "Then".into();
    expected["lines"][0]["to"] = json!({ "card": "Café.md", "x": 0.3333, "y": 1 });
    let done = edit(&lines(&dir)[0], |line| {
        line.label = Some("Then".into());
        let card = "Cafe\u{301}.md".into();
        let (x, y) = (1.0 / 3.0, 1.0);
        line.to = End::Pin { card, x, y };
    });
    change(dir.path(), &[], &[], std::slice::from_ref(&done)).unwrap();
    assert_eq!(layout(&dir), expected);
    change(dir.path(), &[], &[], &[done.back()]).unwrap();
    assert_eq!(layout(&dir), before);
}

#[test]
fn a_change_from_outside_is_never_discarded() {
    let dir = folder(LAYOUT);
    let line = lines(&dir).remove(0);
    let (from, theirs) = (Some(line.clone()), LAYOUT.replace("both", "none"));
    fs::write(dir.path().join("board.json"), &theirs).unwrap();
    let before = layout(&dir);
    let pointed = edit(&line, |line| line.arrow = Arrow::Start);
    for refused in [pointed, LineChange { from, to: None }] {
        assert!(change(dir.path(), &[], &[], &[refused]).is_err());
    }
    assert_eq!(layout(&dir), before);
    let dashed = edit(&line, |line| line.is_dashed = true);
    change(dir.path(), &[], &[], &[dashed]).unwrap();
    assert_eq!(layout(&dir)["lines"][0]["arrow"], "none");
}

#[test]
fn lines_are_created_and_deleted() {
    let dir = folder("{}\n");
    let loose = End::Loose { x: 4.4, y: -3.6 };
    let line = |card: &str| Line::new(End::Card(card.into()), loose.clone());
    let create = |line: Line| LineChange {
        from: None,
        to: Some(line),
    };
    assert!(change(dir.path(), &[], &[], &[create(line("gone.md"))]).is_err());
    let created = create(line("a.md"));
    change(dir.path(), &[], &[], std::slice::from_ref(&created)).unwrap();
    let expected = json!([
        { "id": created.id(), "from": "a.md", "to": { "x": 4, "y": -4 }, "arrow": "end" }
    ]);
    assert_eq!(layout(&dir)["lines"], expected);
    assert!(change(dir.path(), &[], &[], std::slice::from_ref(&created)).is_err());
    change(dir.path(), &[], &[], &[created.back()]).unwrap();
    assert_eq!(layout(&dir).get("lines"), None);
}

#[test]
fn a_deleted_line_comes_back_with_what_the_app_does_not_know() {
    let dir = folder(LAYOUT);
    let from = lines(&dir).pop();
    let gone = LineChange { from, to: None };
    change(dir.path(), &[], &[], std::slice::from_ref(&gone)).unwrap();
    change(dir.path(), &[], &[], &[gone.back()]).unwrap();
    let lines = layout(&dir)["lines"].as_array().unwrap().clone();
    assert_eq!(lines.last().unwrap()["note"], "mine");
}

#[test]
fn a_change_without_anything_to_do_does_not_touch_the_board() {
    let dir = tempfile::tempdir().unwrap();
    board::change(dir.path(), &[], &[], &[]).unwrap();
    assert!(!dir.path().join("board.json").exists());
}

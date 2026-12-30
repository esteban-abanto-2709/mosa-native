use std::fs;

use board::{Column, ColumnChange, End, Line, LineChange, change, open};
use serde_json::{Value, json};
use tempfile::TempDir;

const LAYOUT: &str = r##"{
  "cards": [{ "name": "a.md", "x": 1, "y": 2 }, { "name": "b.md", "x": 300, "y": 2 }],
  "columns": [
    { "id": "1", "title": "First", "x": 10, "y": 20, "w": 307, "collapsed": true, "above": "a.md",
      "color": "#FF0000", "comment": "mine", "locked": true, "tags": ["t"],
      "cards": ["gone.md", "a.md", "gone 2.md", "Café.md", "a.md", 7] },
    { "id": "2", "title": "Second", "x": 400, "y": 20, "above": "gone.md", "cards": ["a.md", "b.md"] },
    { "id": "1", "title": "Again", "x": 0, "y": 0, "cards": ["c.md"] },
    { "title": "No id" },
    { "id": "3" }
  ]
}
"##;
const CAFE: &str = "Cafe\u{301}.md";

fn folder(layout: &str) -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("board.json"), layout).unwrap();
    for name in ["a.md", "b.md", "c.md", CAFE] {
        fs::write(dir.path().join(name), "text").unwrap();
    }
    dir
}

fn layout(dir: &TempDir) -> Value {
    serde_json::from_str(&fs::read_to_string(dir.path().join("board.json")).unwrap()).unwrap()
}

fn columns(dir: &TempDir) -> Vec<Column> {
    open(dir.path(), &[]).unwrap().columns
}

fn edit(column: &Column, edit: impl Fn(&mut Column)) -> ColumnChange {
    let mut to = column.clone();
    edit(&mut to);
    ColumnChange {
        from: Some(column.clone()),
        to: Some(to),
    }
}

fn save(dir: &TempDir, changes: &[ColumnChange]) -> Result<(), board::Error> {
    change(dir.path(), &[], changes, &[])
}

#[test]
fn a_column_shows_only_the_cards_that_exist_and_each_one_once() {
    let columns = columns(&folder(LAYOUT));
    let ids: Vec<_> = columns.iter().map(|column| column.id.as_str()).collect();
    assert_eq!(ids, ["1", "2", "3"]);
    let first = &columns[0];
    assert_eq!(first.cards, ["a.md", CAFE]);
    assert_eq!((first.x, first.y, first.width), (10.0, 20.0, Some(307.0)));
    assert_eq!(first.above.as_deref(), Some("a.md"));
    assert_eq!(first.color, Some(0xff0000));
    assert!(first.is_collapsed && first.is_locked);
    assert_eq!(columns[1].cards, ["b.md"]);
    assert_eq!(columns[1].above, None);
    assert!(columns[2].title.is_empty() && columns[2].cards.is_empty());
}

#[test]
fn a_change_touches_only_what_changed_and_is_undone() {
    let dir = folder(LAYOUT);
    let before = layout(&dir);
    let mut expected = before.clone();
    expected["columns"][0]["title"] = "New".into();
    expected["columns"][0]["x"] = (-5).into();
    let column = &mut expected["columns"][0];
    column.as_object_mut().unwrap().shift_remove("collapsed");
    let done = edit(&columns(&dir)[0], |column| {
        column.title = "New".into();
        column.x = -5.2;
        column.is_collapsed = false;
    });
    save(&dir, std::slice::from_ref(&done)).unwrap();
    assert_eq!(layout(&dir), expected);
    save(&dir, &[done.back()]).unwrap();
    assert_eq!(layout(&dir), before);
}

#[test]
fn moving_cards_keeps_the_names_of_missing_files_in_place() {
    let dir = folder(LAYOUT);
    let shown = columns(&dir);
    let changes = [
        edit(&shown[1], |column| column.cards.insert(0, CAFE.into())),
        edit(&shown[0], |column| {
            column.cards = vec!["c.md".into(), "a.md".into()]
        }),
    ];
    save(&dir, &changes).unwrap();
    let saved = layout(&dir);
    let first = json!(["gone.md", "c.md", "a.md", 7, "gone 2.md"]);
    assert_eq!(saved["columns"][0]["cards"], first);
    assert_eq!(saved["columns"][1]["cards"], json!(["Café.md", "b.md"]));
    assert_eq!(saved["columns"][0]["comment"], "mine");
    save(&dir, &changes.map(ColumnChange::back)).unwrap();
    assert_eq!(columns(&dir)[0].cards, shown[0].cards);
    assert_eq!(columns(&dir)[1].cards, shown[1].cards);
}

#[test]
fn a_change_from_outside_is_never_discarded() {
    let dir = folder(LAYOUT);
    let column = columns(&dir).remove(1);
    let theirs = LAYOUT.replace(r#""a.md", "b.md""#, r#""b.md", "c.md""#);
    fs::write(dir.path().join("board.json"), &theirs).unwrap();
    let before = layout(&dir);
    let emptied = edit(&column, |column| column.cards.clear());
    let gone = ColumnChange {
        from: Some(column.clone()),
        to: None,
    };
    for refused in [emptied, gone] {
        assert!(save(&dir, &[refused]).is_err());
    }
    assert_eq!(layout(&dir), before);
    save(&dir, &[edit(&column, |column| column.x = 0.0)]).unwrap();
    assert_eq!(columns(&dir)[1].cards, ["b.md", "c.md"]);
}

#[test]
fn columns_are_created_and_deleted() {
    let dir = folder("{}\n");
    let create = ColumnChange {
        from: None,
        to: Some(Column::new(4.4, -3.6, Some(CAFE.into()))),
    };
    save(&dir, std::slice::from_ref(&create)).unwrap();
    let expected = json!([
        { "id": create.id(), "title": "", "x": 4, "y": -4, "above": "Café.md", "cards": [] }
    ]);
    assert_eq!(layout(&dir)["columns"], expected);
    assert!(save(&dir, std::slice::from_ref(&create)).is_err());
    save(&dir, &[create.back()]).unwrap();
    assert_eq!(layout(&dir), json!({}));
}

#[test]
fn a_deleted_column_comes_back_to_its_place_with_everything_it_had() {
    let dir = folder(&LAYOUT.replace(
        r#""id": "1", "title": "Again""#,
        r#""id": "4", "title": "Again""#,
    ));
    let before = layout(&dir);
    let gone = ColumnChange {
        from: Some(columns(&dir).remove(0)),
        to: None,
    };
    save(&dir, std::slice::from_ref(&gone)).unwrap();
    save(&dir, &[gone.back()]).unwrap();
    let after = layout(&dir);
    let (first, was) = (&after["columns"][0], &before["columns"][0]);
    let cards = json!(["gone.md", "a.md", 7, "gone 2.md", "Café.md"]);
    assert_eq!(first["cards"], cards);
    for key in ["id", "title", "w", "collapsed", "above", "comment", "tags"] {
        assert_eq!(first[key], was[key], "{key}");
    }
}

#[test]
fn a_line_joins_a_column_or_a_point_of_it() {
    let lines = r##""lines": [
      { "id": "a", "from": "a.md", "to": { "column": "2" }, "arrow": "end" },
      { "id": "b", "from": { "column": "1", "x": 1.5, "y": 0.25 }, "to": { "column": "2" } },
      { "id": "c", "from": { "column": "1" }, "to": { "column": "1", "x": 0, "y": 0 } },
      { "id": "d", "from": "a.md", "to": { "column": "gone" } }
    ], "cards"##;
    let dir = folder(&LAYOUT.replacen(r#""cards"#, lines, 1));
    let before = layout(&dir);
    let shown = open(dir.path(), &[]).unwrap().lines;
    let ids: Vec<_> = shown.iter().map(|line| line.id.as_str()).collect();
    assert_eq!(ids, ["a", "b"]);
    assert_eq!(shown[0].to, End::Column("2".into()));
    let (column, x, y) = ("1".into(), 1.0, 0.25);
    assert_eq!(shown[1].from, End::ColumnPin { column, x, y });
    let mut to = shown[0].clone();
    to.from = End::ColumnPin {
        column: "3".into(),
        x: 0.5,
        y: 1.0,
    };
    let done = LineChange {
        from: Some(shown[0].clone()),
        to: Some(to),
    };
    change(dir.path(), &[], &[], std::slice::from_ref(&done)).unwrap();
    let from = json!({ "column": "3", "x": 0.5, "y": 1 });
    assert_eq!(layout(&dir)["lines"][0]["from"], from);
    change(dir.path(), &[], &[], &[done.back()]).unwrap();
    assert_eq!(layout(&dir), before);
    let gone = Line::new(End::Card("a.md".into()), End::Column("gone".into()));
    let gone = LineChange {
        from: None,
        to: Some(gone),
    };
    assert!(change(dir.path(), &[], &[], &[gone]).is_err());
}

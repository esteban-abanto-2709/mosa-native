use std::fs;
use std::path::Path;

use board::{
    ColumnChange, Error, Place, Shift, Where, change, clean_tag, find_tag, list_tags, open, read,
    recolor_tag, remove_tag, rename_tag, restore_tag, tag_key, trash, undo_trash,
};
use serde_json::{Value, json};
use tempfile::TempDir;

const LAYOUT: &str = r#"{
  "cards": [
    { "name": "a.md", "x": 0, "y": 0, "tags": [" Idea ", "idéa", 7, "", "Por  aprobar"] },
    { "name": "b.md", "x": 0, "y": 0, "tags": "Idea" },
    { "name": "copy.synced", "x": 0, "y": 0, "tags": ["Lost"] }
  ],
  "columns": [{ "id": "c", "title": "One", "x": 9, "y": 9, "cards": ["b.md"], "tags": ["Idea"] }]
}"#;

fn write(root: &Path, file: &str, text: &str) {
    let file = root.join(file);
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(file, text).unwrap();
}

fn folder(layout: &str) -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "board.json", layout);
    for name in ["a.md", "b.md"] {
        write(dir.path(), name, "text");
    }
    write(dir.path(), "copy.synced", "Note=a.md");
    dir
}

fn layout(root: &Path, board: &str) -> Value {
    let bytes = fs::read(root.join(board).join("board.json")).unwrap();
    serde_json::from_slice(&bytes).unwrap()
}

fn tags_of(root: &Path, name: &str) -> Vec<String> {
    let mut cards = read(root).unwrap().into_iter();
    cards.find(|card| card.name == name).unwrap().tags
}

fn retag(root: &Path, name: &str, tags: &[&str]) -> Shift {
    let mut cards = read(root).unwrap().into_iter();
    let from = Place::of(&cards.find(|card| card.name == name).unwrap());
    let to = Place {
        tags: tags.iter().map(|tag| tag.to_string()).collect(),
        ..from.clone()
    };
    let name = name.into();
    Shift { name, from, to }
}

#[test]
fn a_tag_is_the_same_without_accents_capital_letters_or_extra_spaces() {
    assert_eq!(clean_tag("  Por \n aprobar "), "Por aprobar");
    assert_eq!(tag_key("POR APROBÁR"), tag_key("por  aprobar"));
    assert_eq!(clean_tag(&"ñ".repeat(90)).chars().count(), 60);
    let dir = folder(LAYOUT);
    assert_eq!(tags_of(dir.path(), "a.md"), ["Idea", "Por aprobar"]);
    assert!(tags_of(dir.path(), "b.md").is_empty());
    assert_eq!(
        tags_of(dir.path(), "copy.synced"),
        tags_of(dir.path(), "a.md")
    );
    assert_eq!(open(dir.path(), &[]).unwrap().columns[0].tags, ["Idea"]);
}

#[test]
fn the_tags_of_a_card_and_a_column_are_saved_and_undone() {
    let dir = folder(LAYOUT);
    let shift = retag(dir.path(), "a.md", &["Idea", "New"]);
    let from = open(dir.path(), &[]).unwrap().columns.remove(0);
    let mut to = from.clone();
    to.tags.clear();
    let (from, to) = (Some(from), Some(to));
    let columns = [ColumnChange { from, to }];
    change(dir.path(), std::slice::from_ref(&shift), &columns, &[]).unwrap();
    let saved = layout(dir.path(), "");
    assert_eq!(saved["cards"][0]["tags"], json!(["Idea", "New"]));
    assert!(saved["columns"][0].get("tags").is_none());

    assert!(board::shift(dir.path(), std::slice::from_ref(&shift)).is_err());
    let back = Shift {
        name: shift.name,
        from: shift.to,
        to: shift.from,
    };
    let columns = columns.map(ColumnChange::back);
    change(dir.path(), &[back], &columns, &[]).unwrap();
    assert_eq!(tags_of(dir.path(), "a.md"), ["Idea", "Por aprobar"]);
    assert_eq!(open(dir.path(), &[]).unwrap().columns[0].tags, ["Idea"]);
}

fn project() -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    for file in ["A/one.md", "A/B/two.md"] {
        write(root, file, "text");
    }
    let cards = json!({
        "cards": [
            { "name": "one.md", "x": 0, "y": 0, "tags": ["Draft", "Idea"], "mine": 1 },
            { "name": "gone.txt", "x": 0, "y": 0, "tags": ["Lost"] }
        ],
        "columns": [{ "id": "c", "title": "", "x": 0, "y": 0, "cards": [], "tags": ["Idea"] }]
    });
    write(root, "A/board.json", &cards.to_string());
    let cards = json!({ "cards": [{ "name": "two.md", "x": 0, "y": 0, "tags": ["draft"] }] });
    write(root, "A/B/board.json", &cards.to_string());
    dir
}

fn names(root: &Path) -> Vec<String> {
    let tags = list_tags(root).list.into_iter();
    tags.map(|tag| format!("{} {}", tag.name, tag.count))
        .collect()
}

fn color(root: &Path, name: &str) -> Option<u32> {
    find_tag(&list_tags(root).list, name).map(|tag| tag.color)
}

fn path(text: &str) -> Vec<String> {
    text.split_terminator('/').map(String::from).collect()
}

#[test]
fn the_tags_of_every_board_are_listed_once_with_a_color_that_lasts() {
    let dir = project();
    let root = dir.path();
    let file = r##"{ "more": 1, "tags": [{ "name": "Old", "color": "#8074EE", "x": 2 }] }"##;
    write(root, ".mosa/tags.json", file);
    assert_eq!(names(root), ["Draft 2", "Idea 2", "Old 0"]);
    assert_eq!(color(root, "IDÉA"), Some(0xfa1e88));
    assert_eq!(color(root, "draft"), Some(0xffd14d));
    recolor_tag(root, "DRAFT", 0x112233).unwrap();
    assert_eq!(color(root, "Draft"), Some(0x112233));
    assert!(recolor_tag(root, "Nope", 0).is_err());
    let saved: Value =
        serde_json::from_slice(&fs::read(root.join(".mosa/tags.json")).unwrap()).unwrap();
    assert_eq!(saved["more"], 1);
    let old = json!({ "name": "Old", "color": "#8074EE", "x": 2 });
    assert_eq!(saved["tags"][0], old);
}

#[test]
fn a_rename_reaches_every_board_and_the_trash_but_never_another_tag() {
    let dir = project();
    let root = dir.path();
    let note = trash(root, &path("A"), "one.md", &[]).unwrap();
    let board = trash(root, &path("A"), "B", &[]).unwrap();
    let left = rename_tag(root, "Draft", "Final").unwrap_err();
    assert!(matches!(left, Error::NoTag(_)));

    list_tags(root);
    let mut file: Value =
        serde_json::from_slice(&fs::read(root.join(".mosa/tags.json")).unwrap()).unwrap();
    let draft = json!({ "name": "Draft", "color": "#112233" });
    file["tags"].as_array_mut().unwrap().push(draft);
    write(root, ".mosa/tags.json", &file.to_string());
    assert!(rename_tag(root, "draft", "Final").unwrap().is_empty());
    undo_trash(root, &board).unwrap();
    undo_trash(root, &note).unwrap();
    assert_eq!(tags_of(&root.join("A"), "one.md"), ["Final", "Idea"]);
    assert_eq!(tags_of(&root.join("A/B"), "two.md"), ["Final"]);
    assert_eq!(color(root, "Final"), Some(0x112233));

    let taken = rename_tag(root, "Final", "idéa");
    assert!(matches!(taken, Err(Error::TagTaken(_))));
    rename_tag(root, "Final", "FINAL").unwrap();
    assert_eq!(names(root), ["FINAL 2", "Idea 2"]);
}

#[test]
fn a_card_that_comes_back_from_the_trash_has_the_new_name_of_its_tag() {
    let dir = project();
    let root = dir.path();
    write(root, "A/B/board.json", "{}");
    list_tags(root);
    let removed = trash(root, &path("A"), "one.md", &[]).unwrap();
    rename_tag(root, "Draft", "Final").unwrap();
    undo_trash(root, &removed).unwrap();
    assert_eq!(tags_of(&root.join("A"), "one.md"), ["Final", "Idea"]);
    assert_eq!(layout(root, "A")["cards"][0]["mine"], 1);
}

#[test]
fn a_removed_tag_comes_back_where_it_was_with_its_color() {
    let dir = project();
    let root = dir.path();
    let (before, was) = (layout(root, "A"), color(root, "Idea"));
    let removed = remove_tag(root, "idea").unwrap();
    assert!(removed.left.is_empty());
    assert_eq!(names(root), ["Draft 2"]);
    assert!(layout(root, "A")["columns"][0].get("tags").is_none());
    let removed_draft = remove_tag(root, "Draft").unwrap();
    assert!(layout(root, "A/B")["cards"][0].get("tags").is_none());
    restore_tag(root, &removed_draft).unwrap();
    restore_tag(root, &removed).unwrap();
    assert_eq!(layout(root, "A"), before);
    assert_eq!(color(root, "Idea"), was);
}

#[test]
fn nothing_changes_when_a_file_is_damaged() {
    let dir = project();
    let root = dir.path();
    list_tags(root);
    let before = fs::read(root.join(".mosa/tags.json")).unwrap();
    write(root, "A/B/board.json", "{ broken");
    for error in [
        rename_tag(root, "Idea", "Plan").unwrap_err(),
        remove_tag(root, "Idea").unwrap_err(),
    ] {
        assert!(
            matches!(&error, Error::Unreadable(left) if left.contains(&Where::Inside("A/B".into()))),
            "{error:?}"
        );
    }
    assert_eq!(fs::read(root.join(".mosa/tags.json")).unwrap(), before);
    assert_eq!(tags_of(&root.join("A"), "one.md"), ["Draft", "Idea"]);

    for broken in ["{ broken", r#"{ "tags": 1 }"#] {
        write(root, ".mosa/tags.json", broken);
        let tags = list_tags(root);
        assert_eq!(tags.list.len(), 2);
        assert!(matches!(*tags.problem.unwrap(), Error::DamagedTags(_)));
        assert!(rename_tag(root, "Idea", "Plan").is_err());
        assert!(recolor_tag(root, "Idea", 0).is_err());
        assert!(remove_tag(root, "Idea").is_err());
        assert_eq!(
            fs::read(root.join(".mosa/tags.json")).unwrap(),
            broken.as_bytes()
        );
    }
}

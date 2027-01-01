use std::fs;
use std::path::{Path, PathBuf};

use board::{find_project, list_tags, prepare_project, read_trash};

fn write(root: &Path, file: &str, text: &str) {
    let file = root.join(file);
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(file, text).unwrap();
}

fn path(text: &str) -> Vec<String> {
    text.split_terminator('/').map(String::from).collect()
}

fn lists(name: &str) -> String {
    format!(r#"{{ "cards": [{{ "name": "{name}", "x": 0, "y": 0 }}] }}"#)
}

fn at(root: &Path, inside: &str) -> Option<(PathBuf, Vec<String>)> {
    Some((root.to_path_buf(), path(inside)))
}

#[test]
fn the_closest_project_is_found_from_any_of_its_boards() {
    let dir = tempfile::tempdir().unwrap();
    let root = &dir.path().join("Ideas");
    fs::create_dir_all(root.join("Año 1/Menu")).unwrap();
    assert_eq!(find_project(&root.join("Año 1")), None);

    write(root, ".mosa/tags.json", "{}");
    for inside in ["", "Año 1", "Año 1/Menu"] {
        assert_eq!(find_project(&root.join(inside)), at(root, inside));
    }
    assert_eq!(
        find_project(&root.join("Año 1/../Año 1")),
        at(root, "Año 1")
    );
    assert_eq!(find_project(&root.join(".mosa")), at(root, ""));
    assert_eq!(find_project(&root.join("Gone")), None);
    if cfg!(windows) {
        assert_eq!(
            find_project(&root.join("AÑO 1/menu")),
            at(root, "Año 1/Menu")
        );
    }

    fs::create_dir(root.join("Año 1/.mosa")).unwrap();
    let inner = &root.join("Año 1");
    assert_eq!(find_project(&inner.join("Menu")), at(inner, "Menu"));
}

#[test]
fn a_board_opened_on_its_own_belongs_to_the_project_that_lists_it() {
    for mark in [
        ".mosa/tags.json",
        ".tags.json",
        ".claude/rules/mosa-native.md",
    ] {
        let dir = tempfile::tempdir().unwrap();
        let root = &dir.path().join("Ideas");
        write(root, mark, "{}");
        write(root, "A/B/.trash/index.json", "[]");
        let inner = &root.join("A/B");
        assert_eq!(find_project(inner), at(inner, ""), "{mark}");
        write(root, "A/board.json", &lists("B"));
        assert_eq!(find_project(inner), at(inner, ""), "{mark}");
        write(root, "board.json", &lists("A"));
        assert_eq!(find_project(inner), at(root, "A/B"), "{mark}");
    }
}

const PROJECT: &str = r##"{
  "cards": [
    { "name": "One.md", "x": 0, "y": 0, "tags": ["Blue"] },
    { "name": "Two.md", "x": 400, "y": 0 }
  ]
}"##;
const TAGS: &str = r##"{ "tags": [{ "name": "Blue", "color": "#0000FF" }, { "name": "Free", "color": "#112233" }] }"##;

fn old_project(root: &Path) {
    write(root, "board.json", PROJECT);
    for name in ["One", "Two"] {
        write(root, &format!("{name}.md"), name);
        board::trash(root, &[], &format!("{name}.md"), &[]).unwrap();
    }
    fs::rename(root.join(".mosa/trash"), root.join(".trash")).unwrap();
    fs::remove_dir(root.join(".mosa")).unwrap();
    write(root, ".tags.json", TAGS);
    write(root, ".previews/1.jpg", "picture");
}

fn check_moved(root: &Path, step: &str) {
    prepare_project(root).unwrap();
    for old in [".trash", ".tags.json", ".previews"] {
        assert!(!root.join(old).exists(), "{step}: {old}");
    }
    let picture = fs::read_to_string(root.join(".mosa/previews/1.jpg"));
    assert_eq!(picture.unwrap(), "picture", "{step}");
    let tags = list_tags(root).list;
    let colors: Vec<_> = tags.iter().map(|tag| (&*tag.name, tag.color)).collect();
    assert_eq!(colors, [("Blue", 0x0000ff), ("Free", 0x112233)], "{step}");
    let deleted = read_trash(root).unwrap();
    assert_eq!(deleted.len(), 2, "{step}");
    for card in &deleted {
        board::restore(root, &card.id).unwrap();
    }
    assert_eq!(fs::read_to_string(root.join("One.md")).unwrap(), "One");
    let cards = board::read(root).unwrap();
    let mut places: Vec<_> = cards.iter().filter_map(|card| card.position).collect();
    places.sort_by(|a, b| a.0.total_cmp(&b.0));
    assert_eq!(places, [(0.0, 0.0), (400.0, 0.0)], "{step}");
}

#[test]
fn an_older_project_keeps_its_trash_tags_and_pictures() {
    let dir = tempfile::tempdir().unwrap();
    old_project(dir.path());
    check_moved(dir.path(), "whole");
    let before = fs::read(dir.path().join(".mosa/tags.json")).unwrap();
    prepare_project(dir.path()).unwrap();
    let after = fs::read(dir.path().join(".mosa/tags.json")).unwrap();
    assert_eq!(after, before);
}

#[test]
fn a_change_that_was_interrupted_goes_on_where_it_was() {
    let first = |root: &Path| {
        let folders = fs::read_dir(root.join(".trash")).unwrap().flatten();
        let mut folders = folders.filter(|file| file.path().is_dir());
        folders.next().unwrap().file_name()
    };
    type Step = (&'static str, fn(&Path, &std::ffi::OsStr));
    let steps: [Step; 7] = [
        ("only the folder", |_, _| {}),
        ("an empty trash", |root, _| {
            fs::create_dir(root.join(".mosa/trash")).unwrap();
        }),
        ("the index", |root, _| {
            fs::create_dir(root.join(".mosa/trash")).unwrap();
            let index = [".trash", ".mosa/trash"].map(|dir| root.join(dir).join("index.json"));
            fs::copy(&index[0], &index[1]).unwrap();
        }),
        ("the index and a card", |root, id| {
            fs::create_dir(root.join(".mosa/trash")).unwrap();
            let [old, new] = [".trash", ".mosa/trash"].map(|dir| root.join(dir));
            fs::copy(old.join("index.json"), new.join("index.json")).unwrap();
            fs::rename(old.join(id), new.join(id)).unwrap();
        }),
        ("the whole trash", |root, _| {
            fs::rename(root.join(".trash"), root.join(".mosa/trash")).unwrap();
        }),
        ("the tags twice", |root, _| {
            fs::copy(root.join(".tags.json"), root.join(".mosa/tags.json")).unwrap();
        }),
        ("the tags could not be moved and were listed", |root, _| {
            list_tags(root);
        }),
    ];
    for (name, step) in steps {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        old_project(root);
        fs::create_dir(root.join(".mosa")).unwrap();
        step(root, &first(root));
        check_moved(root, name);
    }
}

#[test]
fn what_another_app_leaves_later_joins_what_is_there() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    old_project(root);
    prepare_project(root).unwrap();
    write(root, "Three.md", "Three");
    board::trash(root, &[], "Three.md", &[]).unwrap();
    let later = tempfile::tempdir().unwrap();
    write(later.path(), "Later.md", "Later");
    board::trash(later.path(), &[], "Later.md", &[]).unwrap();
    fs::rename(later.path().join(".mosa/trash"), root.join(".trash")).unwrap();
    let theirs = r##"{ "tags": [{ "name": "BLUE", "color": "#FF0000" }, { "name": "New", "color": "#00FF00" }] }"##;
    write(root, ".tags.json", theirs);
    prepare_project(root).unwrap();
    assert_eq!(read_trash(root).unwrap().len(), 4);
    let tags = list_tags(root).list;
    let colors: Vec<_> = tags.iter().map(|tag| (&*tag.name, tag.color)).collect();
    let expected = [("Blue", 0x0000ff), ("Free", 0x112233), ("New", 0x00ff00)];
    assert_eq!(colors, expected);
}

#[test]
fn a_damaged_file_is_kept_and_told() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    old_project(root);
    prepare_project(root).unwrap();
    write(root, ".tags.json", "{ broken");
    write(root, ".trash/index.json", "{ broken");
    write(root, ".trash/1/Note.md", "text");
    assert!(prepare_project(root).is_err());
    assert_eq!(
        fs::read_to_string(root.join(".tags.json")).unwrap(),
        "{ broken"
    );
    assert!(root.join(".trash/1/Note.md").exists());
    assert_eq!(read_trash(root).unwrap().len(), 2);
    assert!(prepare_project(&root.join("gone")).is_err());
    assert!(!root.join("gone").exists());
}

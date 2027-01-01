use std::fs;
use std::path::{Path, PathBuf};

use board::find_project;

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

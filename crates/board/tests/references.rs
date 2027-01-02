use std::fs;

use board::{Restored, Where, rename_card, restore, trash, undo_trash};
use serde_json::{Value, json};
use tempfile::TempDir;

fn project(files: &[(&str, &str)]) -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    for (name, text) in files {
        write(&dir, name, text);
    }
    dir
}

fn write(dir: &TempDir, name: &str, text: &str) {
    let file = dir.path().join(name);
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(file, text).unwrap();
}

fn text(dir: &TempDir, name: &str) -> String {
    fs::read_to_string(dir.path().join(name)).unwrap_or_else(|error| panic!("{name}: {error}"))
}

fn path(text: &str) -> Vec<String> {
    text.split_terminator('/').map(String::from).collect()
}

fn throw(dir: &TempDir, board: &str, name: &str) -> String {
    trash(dir.path(), &path(board), name, &[]).unwrap().id
}

fn rename(dir: &TempDir, board: &str, from: &str, to: &str) {
    let renamed = rename_card(dir.path(), &path(board), from, to).unwrap();
    assert_eq!((renamed.name.as_str(), renamed.left.len()), (to, 0));
}

fn index(dir: &TempDir) -> Value {
    serde_json::from_str(&text(dir, ".mosa/trash/index.json")).unwrap()
}

#[test]
fn links_follow_a_board_that_is_renamed() {
    let dir = project(&[
        ("T/Deep/Low.md", "[a](../../A) [t](..) [self](Low.md)"),
        (
            "A/Note.md",
            "[t](../T) [in](In) [low](<../T/Deep/Low.md>#x) [gone](../Gone) [web](a.com)",
        ),
        ("A/In/Note.md", "[t](../../T) [a](..)"),
        ("Castle.md", "[no](Tower) [ghost](T/Ghost) `[t](T)`"),
        ("Tower/Note.md", ""),
    ]);
    let id = throw(&dir, "A/In", "Note.md");
    rename(&dir, "", "T", "T (2)");

    assert_eq!(
        text(&dir, "A/Note.md"),
        "[t](../T%20%282%29) [in](In) [low](../T%20%282%29/Deep/Low.md#x) [gone](../Gone) [web](a.com)"
    );
    let trashed = text(&dir, &format!(".mosa/trash/{id}/Note.md"));
    assert_eq!(trashed, "[t](../../T%20%282%29) [a](..)");
    let inside = text(&dir, "T (2)/Deep/Low.md");
    assert_eq!(inside, "[a](../../A) [t](..) [self](Low.md)");
    let same = "[no](Tower) [ghost](T/Ghost) `[t](T)`";
    assert_eq!(text(&dir, "Castle.md"), same);

    rename(&dir, "", "T (2)", "T");
    assert_eq!(
        text(&dir, "A/Note.md"),
        "[t](../T) [in](In) [low](../T/Deep/Low.md#x) [gone](../Gone) [web](a.com)"
    );
}

#[test]
fn shortcuts_and_copies_follow_a_board_that_is_renamed() {
    let dir = project(&[
        ("Cast/Ana/Bio.md", "bio"),
        ("Castle/Note.md", ""),
        ("Story/cast.shortcut", "Board=Cast\n"),
        ("Story/ana.shortcut", "Board=Cast/Ana\n"),
        ("Story/castle.shortcut", "Board=Castle\n"),
        ("Story/ghost.shortcut", "Board=Cast/Ghost\n"),
        ("Story/bio.synced", "Note=Cast/Ana/Bio.md\n"),
        ("Story/old.shortcut", "Board=Cast/Ana\n"),
    ]);
    let id = throw(&dir, "Story", "old.shortcut");
    rename(&dir, "", "Cast", "People");
    rename(&dir, "People", "Ana", "Zoé");
    for (name, target) in [
        ("Story/cast.shortcut", "Board=People\n"),
        ("Story/ana.shortcut", "Board=People/Zoé\n"),
        ("Story/castle.shortcut", "Board=Castle\n"),
        ("Story/ghost.shortcut", "Board=Cast/Ghost\n"),
        ("Story/bio.synced", "Note=People/Zoé/Bio.md\n"),
        (
            &format!(".mosa/trash/{id}/old.shortcut"),
            "Board=People/Zoé\n",
        ),
    ] {
        assert_eq!(text(&dir, name), target, "{name}");
    }
}

#[test]
fn what_is_in_the_trash_follows_its_board() {
    let dir = project(&[
        ("Menu/Drinks.md", "[plan](../Plan.md)"),
        ("Plan.md", "[drinks](Menu/Drinks.md)"),
    ]);
    let id = throw(&dir, "Menu", "Drinks.md");
    rename(&dir, "", "Menu", "Food");
    assert_eq!(index(&dir)[0]["path"], json!(["Food"]));
    assert_eq!(text(&dir, "Plan.md"), "[drinks](./Food/Drinks.md)");
    let restored = restore(dir.path(), &id).unwrap();
    assert_eq!(restored.path, ["Food"]);
    assert_eq!(text(&dir, "Food/Drinks.md"), "[plan](../Plan.md)");
}

fn modified(dir: &TempDir, name: &str) -> std::time::SystemTime {
    let file = fs::metadata(dir.path().join(name)).unwrap();
    file.modified().unwrap()
}

#[test]
fn only_what_has_something_to_correct_is_written() {
    let dir = project(&[
        ("Menu/Drinks.md", "x"),
        ("Yes.md", "\u{feff}[m](Menu)\r\n"),
        ("No.md", "[w](https://a.b) [y](./Yes.md)"),
        ("No.shortcut", "Board=Other"),
        ("CLAUDE.md", "[m](Menu)"),
        (".claude/rules/x.md", "[m](../../Menu)"),
    ]);
    fs::write(dir.path().join("Latin.md"), b"[m](Menu) \xf1").unwrap();
    let names = [
        "No.md",
        "No.shortcut",
        "Latin.md",
        "CLAUDE.md",
        ".claude/rules/x.md",
    ];
    let before = names.map(|name| modified(&dir, name));
    rename(&dir, "", "Menu", "Food");
    assert_eq!(names.map(|name| modified(&dir, name)), before);
    assert_eq!(text(&dir, "Yes.md"), "\u{feff}[m](./Food)\r\n");
}

#[test]
fn a_damaged_trash_does_not_stop_the_rest() {
    let dir = project(&[
        ("Menu/Drinks.md", ""),
        ("Plan.md", "[m](Menu)"),
        (".mosa/trash/index.json", "[{"),
    ]);
    let renamed = rename_card(dir.path(), &[], "Menu", "Food").unwrap();
    assert_eq!(renamed.left, [Where::Trash]);
    assert_eq!(text(&dir, "Plan.md"), "[m](./Food)");
    assert_eq!(text(&dir, ".mosa/trash/index.json"), "[{");
}

#[test]
fn references_follow_what_is_restored_somewhere_else() {
    let dir = project(&[
        (
            "Old/Cast/Bio.md",
            "[t](../../T) [me](../Cast) [note](../Note.md)",
        ),
        ("Old/Note.md", "[bio](Cast/Bio.md)"),
        ("T/Note.md", "[cast](../Old/Cast) [note](../Old/Note.md)"),
        ("T/cast.shortcut", "Board=Old/Cast\n"),
        ("T/bio.synced", "Note=Old/Cast/Bio.md\n"),
    ]);
    let note = throw(&dir, "Old", "Note.md");
    let cast = throw(&dir, "Old", "Cast");
    fs::remove_dir_all(dir.path().join("Old")).unwrap();
    let Restored { path, name, left } = restore(dir.path(), &cast).unwrap();
    assert_eq!((path.len(), &*name, left.len()), (0, "Cast", 0));
    assert_eq!(
        text(&dir, "Cast/Bio.md"),
        "[t](../T) [me](../Cast) [note](../Old/Note.md)"
    );
    let trashed = text(&dir, &format!(".mosa/trash/{note}/Note.md"));
    assert_eq!(trashed, "[bio](../Cast/Bio.md)");
    assert_eq!(
        text(&dir, "T/Note.md"),
        "[cast](../Cast) [note](../Old/Note.md)"
    );
    assert_eq!(text(&dir, "T/cast.shortcut"), "Board=Cast\n");
    assert_eq!(text(&dir, "T/bio.synced"), "Note=Cast/Bio.md\n");

    restore(dir.path(), &note).unwrap();
    assert_eq!(text(&dir, "Note.md"), "[bio](./Cast/Bio.md)");
    assert_eq!(
        text(&dir, "T/Note.md"),
        "[cast](../Cast) [note](../Note.md)"
    );
    assert_eq!(
        text(&dir, "Cast/Bio.md"),
        "[t](../T) [me](../Cast) [note](../Note.md)"
    );
}

#[test]
fn what_took_the_place_keeps_its_references() {
    let dir = project(&[
        ("Menu/Drinks.md", "[self](../Menu) [plan](../Plan.md)"),
        ("Menu/Me.shortcut", "Board=Menu\n"),
        ("Plan.md", "[m](Menu)"),
    ]);
    let menu = trash(dir.path(), &[], "Menu", &[]).unwrap();
    write(&dir, "Menu/Other.md", "[self](../Menu)");
    let restored = undo_trash(dir.path(), &menu).unwrap();
    assert_eq!(restored.name, "menu-2");
    assert_eq!(text(&dir, "Plan.md"), "[m](Menu)");
    assert_eq!(text(&dir, "Menu/Other.md"), "[self](../Menu)");
    let inside = "[self](.) [plan](../Plan.md)";
    assert_eq!(text(&dir, "menu-2/Drinks.md"), inside);
    let pointer = text(&dir, "menu-2/Me.shortcut");
    assert_eq!(pointer, "Board=menu-2\n");
}

fn synced() -> TempDir {
    let layout = r##"{ "cards": [
        { "name": "Note.md", "x": 0, "y": 0, "w": 444, "color": "#112233", "tags": ["Draft"] },
        { "name": "Note 2.synced", "x": 90, "y": 90, "locked": true }
      ], "lines": [{ "id": "l", "from": "Note.md", "to": "Note 2.synced", "arrow": "end" }] }"##;
    project(&[
        ("Novel/board.json", layout),
        ("Novel/Note.md", "one [b](../Other)"),
        ("Novel/Note 2.synced", "Note=Novel/Note.md\n"),
        ("Other/Note.synced", "Note=Novel/Note.md\n"),
        ("Other/Links.md", "[n](../Novel/Note.md)"),
    ])
}

fn layout(dir: &TempDir, board: &str) -> Value {
    serde_json::from_str(&text(dir, &format!("{board}/board.json"))).unwrap()
}

fn names(dir: &TempDir, board: &str) -> Vec<String> {
    let files = fs::read_dir(dir.path().join(board)).unwrap();
    let name = |file: std::io::Result<fs::DirEntry>| file.unwrap().file_name();
    let mut names: Vec<_> = files
        .map(|file| name(file).into_string().unwrap())
        .collect();
    names.retain(|name| name != "board.json");
    names.sort();
    names
}

#[test]
fn deleting_the_original_hands_it_to_a_copy_and_restoring_gives_it_back() {
    for is_undo in [true, false] {
        let dir = synced();
        let before = layout(&dir, "Novel");
        let removed = trash(dir.path(), &path("Novel"), "Note.md", &[]).unwrap();
        assert_eq!(names(&dir, "Novel"), ["Note 2.md"]);
        assert_eq!(text(&dir, "Novel/Note 2.md"), "one [b](../Other)");
        assert_eq!(text(&dir, "Other/Note.synced"), "Note=Novel/Note 2.md\n");
        assert_eq!(text(&dir, "Other/Links.md"), "[n](../Novel/Note%202.md)");
        let heir = json!({ "name": "Note 2.md", "x": 90, "y": 90, "locked": true,
            "color": "#112233", "tags": ["Draft"], "w": 444 });
        assert_eq!(layout(&dir, "Novel")["cards"], json!([heir]));
        let entry = index(&dir)[0].clone();
        assert_eq!(entry["name"], "Note.synced");
        assert_eq!(
            (&entry["type"], &entry["handed"]),
            (&json!("note"), &json!([["Note.synced"]]))
        );
        assert_eq!(
            entry["layout"],
            json!({ "name": "Note.synced", "x": 0, "y": 0 })
        );

        write(&dir, "Novel/Note 2.md", "changed");
        let restored = if is_undo {
            undo_trash(dir.path(), &removed).unwrap()
        } else {
            restore(dir.path(), &removed.id).unwrap()
        };
        assert_eq!(
            (restored.name.as_str(), restored.left.len()),
            ("Note.md", 0)
        );
        assert_eq!(names(&dir, "Novel"), ["Note 2.synced", "Note.md"]);
        assert_eq!(text(&dir, "Novel/Note.md"), "changed");
        assert_eq!(text(&dir, "Novel/Note 2.synced"), "Note=Novel/Note.md\n");
        assert_eq!(text(&dir, "Other/Note.synced"), "Note=Novel/Note.md\n");
        assert_eq!(text(&dir, "Other/Links.md"), "[n](../Novel/Note.md)");
        let after = layout(&dir, "Novel");
        assert_eq!(after["lines"], before["lines"]);
        for card in before["cards"].as_array().unwrap() {
            assert!(after["cards"].as_array().unwrap().contains(card), "{card}");
        }
    }
}

#[test]
fn deleting_a_board_hands_its_notes_to_the_copies_outside_it() {
    let dir = synced();
    let id = throw(&dir, "", "Novel");
    assert_eq!(text(&dir, "Other/Note.md"), "one [b](../Other)");
    assert_eq!(index(&dir)[0]["handed"], json!([["Novel", "Note.synced"]]));
    let inside = text(&dir, &format!(".mosa/trash/{id}/Novel/Note 2.synced"));
    assert_eq!(inside, "Note=Other/Note.md\n");

    restore(dir.path(), &id).unwrap();
    assert_eq!(names(&dir, "Novel"), ["Note 2.synced", "Note.md"]);
    assert_eq!(names(&dir, "Other"), ["Links.md", "Note.synced"]);
    assert_eq!(text(&dir, "Novel/Note.md"), "one [b](../Other)");
    assert_eq!(text(&dir, "Novel/Note 2.synced"), "Note=Novel/Note.md\n");
    assert_eq!(layout(&dir, "Novel")["cards"][0]["tags"], json!(["Draft"]));
}

fn throw_both(dir: &TempDir) -> [board::Removed; 2] {
    fs::remove_file(dir.path().join("Other/Note.synced")).unwrap();
    let both = ["Note.md", "Note 2.synced"].map(String::from);
    let throw = |name: &String| trash(dir.path(), &path("Novel"), name, &both).unwrap();
    [throw(&both[0]), throw(&both[1])]
}

#[test]
fn a_note_deleted_with_all_its_copies_comes_back_from_any_of_them() {
    let dir = synced();
    let [note, copy] = throw_both(&dir);
    assert_eq!(restore(dir.path(), &copy.id).unwrap().name, "Note 2.md");
    assert_eq!(text(&dir, "Novel/Note 2.md"), "one [b](../Other)");
    let restored = undo_trash(dir.path(), &note).unwrap();
    assert_eq!(restored.name, "Note.synced");
    assert_eq!(text(&dir, "Novel/Note.synced"), "Note=Novel/Note 2.md\n");
    let cards = layout(&dir, "Novel")["cards"].clone();
    let looks = cards
        .as_array()
        .unwrap()
        .iter()
        .filter(|card| card["w"] == 444);
    assert_eq!(looks.count(), 1);
}

#[test]
fn undoing_leaves_a_note_and_its_copy_as_they_were() {
    let dir = synced();
    let before = text(&dir, "Novel/board.json").parse::<Value>().unwrap();
    let [note, copy] = throw_both(&dir);
    undo_trash(dir.path(), &copy).unwrap();
    assert_eq!(undo_trash(dir.path(), &note).unwrap().name, "Note.md");
    assert_eq!(names(&dir, "Novel"), ["Note 2.synced", "Note.md"]);
    assert_eq!(layout(&dir, "Novel"), before);
}

#[test]
fn a_copy_that_leads_nowhere_is_left_alone() {
    let dir = project(&[("A/Note.md", "x"), ("Ghost.synced", "Note=A/Gone.md\n")]);
    let id = throw(&dir, "", "Ghost.synced");
    throw(&dir, "", "A");
    assert_eq!(restore(dir.path(), &id).unwrap().name, "Ghost.synced");
    assert_eq!(text(&dir, "Ghost.synced"), "Note=A/Gone.md\n");
    assert!(index(&dir)[0].get("handed").is_none());
}

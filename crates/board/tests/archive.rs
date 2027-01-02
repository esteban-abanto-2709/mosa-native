use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use board::{Export, Outside, export_zip, find_outside};
use serde_json::{Value, json};
use tempfile::TempDir;
use zip::ZipArchive;

fn project(files: &[(&str, &str)]) -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    for (name, text) in files {
        write(dir.path(), name, text);
    }
    dir
}

fn write(root: &Path, name: &str, text: &str) {
    let file = root.join(name);
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(file, text).unwrap();
}

fn path(text: &str) -> Vec<String> {
    text.split_terminator('/').map(String::from).collect()
}

fn files(dir: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut found = BTreeMap::new();
    for file in fs::read_dir(dir).unwrap() {
        let file = file.unwrap();
        let name = file.file_name().to_string_lossy().into_owned();
        if file.path().is_dir() {
            let inside = files(&file.path()).into_iter();
            found.extend(inside.map(|(inner, bytes)| (format!("{name}/{inner}"), bytes)));
        } else {
            found.insert(name, fs::read(file.path()).unwrap());
        }
    }
    found
}

fn everything(board: &str) -> Export {
    Export {
        path: path(board),
        has_tags: true,
        has_comments: true,
    }
}

fn pack(root: &Path, export: &Export) -> TempDir {
    let before = files(root);
    let out = tempfile::tempdir().unwrap();
    let file = out.path().join("out.zip");
    export_zip(root, export, &file).unwrap();
    assert_eq!(files(root), before);
    assert_eq!(fs::read_dir(out.path()).unwrap().count(), 1);
    out
}

fn packed(root: &Path, export: &Export) -> BTreeMap<String, String> {
    let out = pack(root, export);
    let to = out.path().join("inside");
    let zip = fs::File::open(out.path().join("out.zip")).unwrap();
    ZipArchive::new(zip).unwrap().extract(&to).unwrap();
    let files = files(&to).into_iter();
    files
        .map(|(name, bytes)| (name, String::from_utf8(bytes).unwrap()))
        .collect()
}

fn parsed(text: &str) -> Value {
    serde_json::from_str(text).unwrap()
}

const TAGS: &str = r##"{ "tags": [{ "name": "Idea", "color": "#111111" }, { "name": "Secret", "color": "#222222" }] }"##;

#[test]
fn a_project_goes_whole_without_what_is_not_shown() {
    let image = board::preview_name("https://a.b/c.png");
    let preview = format!(".mosa/previews/{image}");
    let dir = project(&[
        ("board.json", r#"{ "cards": [], "later": 1 }"#),
        ("Act 1/Note.md", "[up](..)"),
        ("Act 1/.portada.png", "cover"),
        ("Act 1/Way.shortcut", "Board=Empty\nId=1\n"),
        (
            "Site.link",
            "URL=https://a.b\r\nImage=https://a.b/c.png\r\n",
        ),
        (".mosa/tags.json", TAGS),
        (".mosa/trash/1/Gone.md", "gone"),
        (&preview, "preview"),
        (".mosa/previews/other.jpg", "other"),
        (".claude/CLAUDE.md", "rules"),
        ("CLAUDE.md", "rules"),
        (".hidden", "hidden"),
    ]);
    fs::create_dir(dir.path().join("Empty")).unwrap();
    let files = packed(dir.path(), &everything(""));
    let names: Vec<_> = files.keys().map(String::as_str).collect();
    assert_eq!(
        names,
        [
            &preview,
            ".mosa/tags.json",
            "Act 1/.portada.png",
            "Act 1/Note.md",
            "Act 1/Way.shortcut",
            "Act 1/board.json",
            "Empty/board.json",
            "Site.link",
            "board.json",
        ]
    );
    assert_eq!(files["Act 1/Note.md"], "[up](..)");
    assert_eq!(files["Act 1/Way.shortcut"], "Board=Empty\nId=1\n");
    assert_eq!(parsed(&files["board.json"])["later"], 1);
    assert_eq!(
        parsed(&files[".mosa/tags.json"])["tags"][1]["name"],
        "Secret"
    );
}

#[test]
fn a_board_goes_with_its_look_and_only_its_tags() {
    let dir = project(&[
        (
            "board.json",
            r##"{ "cards": [{ "name": "Crew", "x": 5, "y": 6, "icon": "users", "color": "#ffaa00", "comment": "why", "tags": ["IDEA"] }] }"##,
        ),
        (
            "Crew/board.json",
            r#"{ "cards": [{ "name": "Ana.md", "x": 1, "y": 2, "tags": ["Idea"], "comment": "hm" }],
                "columns": [{ "id": "c", "title": "C", "x": 0, "y": 0, "cards": [], "tags": ["Idea"], "comment": "col" }] }"#,
        ),
        ("Crew/Ana.md", "text"),
        ("Crew/Deep/Bea.md", "[Ana](../../Crew)"),
        ("Secret.md", "secret"),
        (".mosa/tags.json", TAGS),
    ]);
    let files = packed(dir.path(), &everything("Crew"));
    assert!(
        !files
            .values()
            .any(|text| text.to_lowercase().contains("secret"))
    );
    let look = parsed(&files[".mosa/card.json"]);
    assert_eq!(
        look,
        json!({ "icon": "users", "color": "#ffaa00", "comment": "why", "tags": ["IDEA"] })
    );
    let layout = parsed(&files["board.json"]);
    assert_eq!(layout["title"], "Crew");
    assert_eq!(layout["cards"][0]["comment"], "hm");
    assert_eq!(
        parsed(&files[".mosa/tags.json"])["tags"],
        json!([{ "name": "Idea", "color": "#111111" }])
    );
    assert_eq!(files["Deep/Bea.md"], "[Ana](..)");

    let bare = Export {
        path: path("Crew"),
        ..Export::default()
    };
    let files = packed(dir.path(), &bare);
    let all = files.values().cloned().collect::<String>();
    for word in ["Idea", "IDEA", "comment", "why", "hm"] {
        assert!(!all.contains(word), "{word}");
    }
    assert_eq!(parsed(&files[".mosa/tags.json"]), json!({ "tags": [] }));
}

#[test]
fn what_leads_outside_a_board_becomes_a_note() {
    let dir = project(&[
        (
            "Rules/board.json",
            r##"{ "title": "The rules", "cards": [{ "name": "Law.md", "x": 9, "y": 9, "w": 400, "color": "#00ff00", "comment": "theirs" }] }"##,
        ),
        ("Rules/Law.md", "Law of [Ana](../Crew) and [all](..)"),
        (
            "Crew/board.json",
            r#"{ "cards": [{ "name": "Law.synced", "x": 1, "y": 2, "comment": "mine" }, { "name": "Rules.shortcut", "x": 3, "y": 4 }, { "name": "In.shortcut", "x": 5, "y": 5 }],
                "columns": [{ "id": "c", "title": "C", "x": 0, "y": 0, "cards": ["Gone.synced"] }],
                "lines": [{ "id": "l", "from": "Law.synced", "to": { "card": "Rules.shortcut", "x": 0, "y": 0 }, "arrow": "end" }] }"#,
        ),
        ("Crew/Law.synced", "Note=Rules/Law.md\n"),
        ("Crew/Gone.synced", "Note=Rules/Lost.md\n"),
        ("Crew/Rules.shortcut", "Board=Rules\nId=7\n"),
        ("Crew/Rules.md", "other"),
        ("Crew/Self.shortcut", "Board=Crew\n"),
        ("Crew/In.shortcut", "Board=Crew/Deep\nId=8\n"),
        ("Crew/Deep/Ana.md", "ana"),
        ("Crew/Deep/Copy.synced", "Note=Crew/Rules.md\n"),
    ]);
    let found = find_outside(dir.path(), &path("Crew"));
    assert_eq!(
        found,
        Outside {
            shortcuts: 2,
            copies: 2
        }
    );
    assert_eq!(find_outside(dir.path(), &[]), Outside::default());

    let files = packed(dir.path(), &everything("Crew"));
    assert!(
        !files
            .keys()
            .any(|name| name == "Law.synced" || name == "Rules.shortcut")
    );
    assert_eq!(files["Law.md"], "Law of [Ana](.) and all");
    assert_eq!(files["Rules 2.md"], "The rules");
    assert_eq!(files["Self.md"], "Crew");
    assert_eq!(files["Gone.md"], "Lost");
    assert_eq!(files["In.shortcut"], "Board=Deep\nId=8\n");
    assert_eq!(files["Deep/Copy.synced"], "Note=Rules.md\n");
    let layout = parsed(&files["board.json"]);
    assert_eq!(
        layout["cards"][0],
        json!({ "name": "Law.md", "x": 1, "y": 2, "comment": "mine", "color": "#00ff00", "w": 400 })
    );
    assert_eq!(
        layout["cards"][1],
        json!({ "name": "Rules 2.md", "x": 3, "y": 4, "w": 160 })
    );
    assert_eq!(layout["columns"][0]["cards"], json!(["Gone.md"]));
    assert_eq!(layout["lines"][0]["from"], "Law.md");
    assert_eq!(layout["lines"][0]["to"]["card"], "Rules 2.md");
}

#[test]
fn a_failed_export_leaves_the_file_that_was_there() {
    let dir = project(&[("Crew/board.json", "{"), ("Note.md", "text")]);
    let out = tempfile::tempdir().unwrap();
    let file = out.path().join("out.zip");
    fs::write(&file, "older").unwrap();
    let error = export_zip(dir.path(), &everything(""), &file).unwrap_err();
    assert!(error.to_string().contains("Crew"));
    assert_eq!(fs::read(&file).unwrap(), b"older");
    assert_eq!(fs::read_dir(out.path()).unwrap().count(), 1);
}

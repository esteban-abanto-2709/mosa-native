use std::collections::BTreeMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use board::{
    Content, Error, Export, Outside, export_zip, find_outside, import_zip, is_exported, list_tags,
    open, open_zip, prepare_project, settle, trash,
};
use serde_json::{Value, json};
use tempfile::TempDir;
use zip::write::SimpleFileOptions;
use zip::{ZipArchive, ZipWriter};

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
    assert!(format!("{error:?}").contains("Crew"));
    assert_eq!(fs::read(&file).unwrap(), b"older");
    assert_eq!(fs::read_dir(out.path()).unwrap().count(), 1);
}

fn zipped(dir: &Path, files: &[(&str, &[u8])]) -> PathBuf {
    let path = dir.join("made.zip");
    let mut zip = ZipWriter::new(fs::File::create(&path).unwrap());
    for (name, bytes) in files {
        zip.start_file(*name, SimpleFileOptions::default()).unwrap();
        zip.write_all(bytes).unwrap();
    }
    zip.finish().unwrap();
    path
}

fn example(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples")
        .join(name)
}

fn copy(from: &Path) -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    for (name, bytes) in files(from) {
        let file = dir.path().join(name);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, bytes).unwrap();
    }
    dir
}

#[test]
fn a_project_opens_as_it_was() {
    let root = example("Lantern Trail");
    let out = pack(&root, &everything(""));
    let (zip, to) = (out.path().join("out.zip"), out.path().join("New"));
    fs::create_dir(&to).unwrap();
    assert!(is_exported(&zip));
    open_zip(&zip, &to).unwrap();
    assert_eq!(fs::read_dir(out.path()).unwrap().count(), 2);
    prepare_project(&to).unwrap();
    for board in ["", "Characters", "World", "Art"] {
        let [before, after] = [&root, &to].map(|root| open(root, &path(board)).unwrap());
        assert_eq!(after.lines, before.lines);
        assert_eq!(after.columns, before.columns);
        assert_eq!(after.cards.len(), before.cards.len());
        for (after, before) in after.cards.iter().zip(&before.cards) {
            let look = |card: &board::Card| (card.name.clone(), board::Place::of(card));
            assert_eq!(look(after), look(before));
        }
    }
    let kept = |root: &Path| {
        let mut files = files(root);
        files.retain(|name, _| !name.ends_with(".json") && name != ".mosa/lock");
        files
    };
    assert_eq!(kept(&to), kept(&root));
    assert_eq!(list_tags(&to).list, list_tags(copy(&root).path()).list);
}

#[test]
fn a_board_is_imported_twice_without_touching_anything() {
    let out = pack(&example("Lantern Trail"), &everything("Characters"));
    let zip = out.path().join("out.zip");
    let dir = copy(&example("Garden Party"));
    write(
        dir.path(),
        ".mosa/tags.json",
        r##"{ "tags": [{ "name": "to review", "color": "#123456" }] }"##,
    );
    let root = dir.path();
    settle(root).unwrap();
    let before = files(root);
    let first = import_zip(root, &[], &zip, 10, 20).unwrap();
    let second = import_zip(root, &path("Menu"), &zip, 30, 40).unwrap();
    let third = import_zip(root, &[], &zip, 50, 60).unwrap();
    assert_eq!(first.position, Some((10.0, 20.0)));
    assert!(first.color.is_some());
    let Content::Board(board) = &first.content else {
        panic!("not a board");
    };
    assert_eq!(board.title.as_deref(), Some("Characters"));
    assert_eq!(board.icon.as_deref(), Some("users"));
    assert!(board.cover.is_some());
    assert_eq!(
        (&*first.name, &*second.name, &*third.name),
        ("characters", "characters", "characters-2")
    );

    let after = files(root);
    for (name, bytes) in &before {
        if !name.ends_with(".json") {
            assert_eq!(after.get(name), Some(bytes), "{name}");
        }
    }
    let cards = |files: &BTreeMap<String, Vec<u8>>| {
        let layout: Value = serde_json::from_slice(&files["board.json"]).unwrap();
        layout["cards"].as_array().unwrap().clone()
    };
    assert!(cards(&after).starts_with(&cards(&before)));
    let inside = open(root, &path("characters")).unwrap();
    assert_eq!((inside.columns.len(), inside.lines.len()), (3, 2));
    let review = list_tags(root).list;
    let review = review.iter().find(|tag| tag.name == "to review").unwrap();
    assert_eq!(review.color, 0x123456);

    let id = |name: &str| {
        let text = fs::read(root.join(name).join("board.json")).unwrap();
        serde_json::from_slice::<Value>(&text).unwrap()["id"].clone()
    };
    assert_ne!(id("characters"), id("characters-2"));
    assert_ne!(id("characters"), id("Menu/characters"));
    assert!(settle(root).unwrap().moved.is_empty());
    trash(root, &[], "characters", &[]).unwrap();
    assert_eq!(
        open(root, &path("characters-2")).unwrap().cards.len(),
        inside.cards.len()
    );
}

#[test]
fn what_points_inside_an_imported_board_stays_inside() {
    let dir = project(&[
        ("Crew/Ana.md", "ana"),
        ("Crew/Deep/Bea.md", "[Ana](../Ana.md)"),
        ("Crew/Deep/Ana.synced", "Note=Crew/Ana.md\n"),
        ("Crew/Way.shortcut", "Board=Crew/Deep\n"),
        ("Crew/Lost.shortcut", "Board=Crew/Gone\n"),
        ("Deep/Other.md", "other"),
        ("Gone/Other.md", "other"),
        (
            "Crew/board.json",
            r#"{ "cards": [{ "name": "Deep", "x": 0, "y": 0 }] }"#,
        ),
    ]);
    settle(dir.path()).unwrap();
    let out = pack(dir.path(), &everything("Crew"));
    let card = import_zip(dir.path(), &path("Gone"), &out.path().join("out.zip"), 0, 0).unwrap();
    settle(dir.path()).unwrap();
    let text = |name: &str| {
        fs::read_to_string(dir.path().join("Gone").join(&card.name).join(name)).unwrap()
    };
    assert_eq!(card.name, "crew");
    assert!(text("Way.shortcut").starts_with("Board=Gone/crew/Deep\nId="));
    assert_eq!(text("Lost.shortcut"), "Board=Gone/crew/Gone\n");
    assert_eq!(text("Deep/Ana.synced"), "Note=Gone/crew/Ana.md\n");
    assert_eq!(text("Deep/Bea.md"), "[Ana](../Ana.md)");
}

#[test]
fn a_zip_that_is_not_safe_leaves_nothing() {
    let dir = copy(&example("Garden Party"));
    let (root, out) = (dir.path(), tempfile::tempdir().unwrap());
    let before = files(root);
    let tags: (&str, &[u8]) = (".mosa/tags.json", b"{ \"tags\": [] }");
    let bomb = vec![0; 130 << 20];
    let refused = |zip: &Path| {
        let folder = out.path().join("New");
        fs::create_dir(&folder).unwrap();
        let errors = [
            import_zip(root, &[], zip, 0, 0).map(|_| ()),
            open_zip(zip, &folder),
        ];
        for error in errors {
            assert!(matches!(error, Err(Error::BadZip(_))), "{error:?}");
        }
        assert_eq!(files(root), before);
        assert_eq!(fs::read_dir(out.path()).unwrap().count(), 2);
        fs::remove_dir(folder).unwrap();
    };
    for (name, bytes) in [
        ("../out.md", &b"x"[..]),
        ("a/../../out.md", b"x"),
        ("/out.md", b"x"),
        ("C:/out.md", b"x"),
        ("..\\out.md", b"x"),
        ("Note.md:hidden", b"x"),
        ("a./b.md", b"x"),
        ("NUL.md", b"x"),
        ("Deep/board.json", b"{"),
        ("zeros.bin", &bomb),
    ] {
        refused(&zipped(out.path(), &[tags, (name, bytes)]));
    }
    refused(&zipped(out.path(), &[("Note.md", b"x")]));
    assert!(!is_exported(&out.path().join("made.zip")));
    refused(&zipped(out.path(), &[(".mosa/tags.json", b"[]")]));

    let good = zipped(out.path(), &[tags, ("Note.md", &[b'x'; 5000])]);
    let mut bytes = fs::read(&good).unwrap();
    fs::write(&good, &bytes[..bytes.len() / 2]).unwrap();
    refused(&good);
    let at = bytes.windows(7).position(|it| it == b"Note.md").unwrap() + 9;
    bytes[at] ^= 0xff;
    fs::write(&good, &bytes).unwrap();
    refused(&good);
}

#[test]
fn a_zip_brings_no_orders_for_an_ai() {
    let dir = copy(&example("Garden Party"));
    let out = tempfile::tempdir().unwrap();
    let zip = zipped(
        out.path(),
        &[
            (".mosa/tags.json", b"{ \"tags\": [] }"),
            (".mosa/card.json", br#"{ "icon": "sword", "locked": true }"#),
            (".mosa/trash/index.json", b"[]"),
            (".claude/settings.json", b"{}"),
            ("CLAUDE.md", b"orders"),
            ("Deep/claude.md", b"orders"),
            ("Deep/.mosa/tags.json", b"{}"),
            ("Deep/Note.md", b"text"),
        ],
    );
    let card = import_zip(dir.path(), &[], &zip, 0, 0).unwrap();
    assert!(!card.is_locked);
    assert_eq!(card.title(), "made");
    let names: Vec<_> = files(&dir.path().join(&card.name)).into_keys().collect();
    assert_eq!(names, ["Deep/Note.md", "board.json"]);
}

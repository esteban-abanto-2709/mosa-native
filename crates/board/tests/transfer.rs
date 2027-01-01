use std::fs;

use board::{
    Carried, Error, Parcel, Restored, carry_back, carry_cards, copy_cards, open, restore, trash,
};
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

fn layout(dir: &TempDir, name: &str) -> Value {
    serde_json::from_str(&text(dir, name)).unwrap()
}

fn path(text: &str) -> Vec<String> {
    text.split_terminator('/').map(String::from).collect()
}

fn files(dir: &TempDir, board: &str) -> Vec<String> {
    let files = fs::read_dir(dir.path().join(board)).unwrap();
    let names = files.map(|file| file.unwrap().file_name().to_string_lossy().into_owned());
    let mut names: Vec<_> = names.collect();
    names.sort();
    names
}

fn parcel(board: &str, cards: &[(&str, i64, i64)]) -> Parcel {
    let card = |(name, x, y): &(&str, i64, i64)| (name.to_string(), Some((*x, *y)));
    Parcel {
        path: path(board),
        cards: cards.iter().map(card).collect(),
        lines: Vec::new(),
    }
}

#[test]
fn a_copy_keeps_its_entry_and_the_lines_between() {
    let saved = json!({
        "cards": [
            { "name": "Note.md", "x": 0, "y": 0, "w": 340, "color": "#ffe08a", "tags": ["A"], "later": 1 },
            { "name": "Note 2.md", "x": 400, "y": 0, "locked": true },
            { "name": "Other.md", "x": 0, "y": 400 }
        ],
        "lines": [
            { "id": "in", "from": "Note.md", "to": { "card": "Note 2.md", "x": 1, "y": 0.5 }, "arrow": "end", "later": 2 },
            { "id": "out", "from": "Note.md", "to": "Other.md", "arrow": "end" }
        ]
    });
    let dir = project(&[
        ("Note.md", "one"),
        ("Note 2.md", "two"),
        ("Other.md", ""),
        ("board.json", &saved.to_string()),
    ]);
    let chosen = parcel("", &[("Note.md", 30, 30), ("Note 2.md", 430, 30)]);
    let copied = copy_cards(dir.path(), &chosen, &[]).unwrap();

    assert_eq!(copied.cards, ["Note 3.md", "Note 4.md"]);
    assert_eq!(text(&dir, "Note 3.md"), "one");
    assert_eq!(text(&dir, "Note 4.md"), "two");
    assert_eq!(text(&dir, "Note 2.md"), "two");
    let now = layout(&dir, "board.json");
    assert_eq!(
        now["cards"][3],
        json!({ "name": "Note 3.md", "x": 30, "y": 30, "w": 340, "color": "#ffe08a", "tags": ["A"], "later": 1 })
    );
    assert_eq!(
        now["cards"][4],
        json!({ "name": "Note 4.md", "x": 430, "y": 30, "locked": true })
    );
    assert_eq!(now["lines"].as_array().unwrap().len(), 3);
    assert_eq!(copied.lines.len(), 1);
    assert_eq!(
        now["lines"][2],
        json!({
            "id": copied.lines[0], "from": "Note 3.md", "to": { "card": "Note 4.md", "x": 1, "y": 0.5 },
            "arrow": "end", "later": 2
        })
    );
}

#[test]
fn names_never_overwrite_a_file() {
    let dir = project(&[
        ("A/Note 2.md", "new"),
        ("A/Plan v1.5", "new"),
        ("A/Menu/Drinks.md", "new"),
        ("A/Photo.PNG", "new"),
        ("B/note 2.MD", "old"),
        ("B/Note 3.md", "old"),
        ("B/Menu", "old"),
    ]);
    let cards = ["Note 2.md", "Plan v1.5", "Menu", "Photo.PNG"].map(|name| (name, 0, 0));
    let copied = copy_cards(dir.path(), &parcel("A", &cards), &path("B")).unwrap();
    assert_eq!(
        copied.cards,
        ["Note 4.md", "Plan v1.5", "menu-2", "Photo.PNG"]
    );
    assert_eq!(text(&dir, "B/menu-2/Drinks.md"), "new");
    for name in ["note 2.MD", "Note 3.md", "Menu"] {
        assert_eq!(text(&dir, &format!("B/{name}")), "old");
    }
}

#[test]
fn a_board_never_goes_inside_itself_and_what_is_gone_is_not_copied() {
    let dir = project(&[("A/In/Note.md", ""), ("Note.md", "")]);
    let before = files(&dir, "A/In");
    for to in ["A", "A/In"] {
        let chosen = parcel("", &[("Note.md", 0, 0), ("A", 0, 0)]);
        let refused = copy_cards(dir.path(), &chosen, &path(to));
        assert!(matches!(refused, Err(Error::InsideItself)));
    }
    let chosen = parcel("", &[("Note.md", 0, 0), ("Gone.md", 0, 0)]);
    let refused = copy_cards(dir.path(), &chosen, &path("A/In"));
    assert!(matches!(refused, Err(Error::Gone(name)) if name == "Gone.md"));
    assert_eq!(files(&dir, "A/In"), before);
    assert_eq!(files(&dir, "A"), ["In"]);

    write(&dir, "A/In/board.json", "{");
    let chosen = parcel("", &[("Note.md", 0, 0)]);
    assert!(copy_cards(dir.path(), &chosen, &path("A/In")).is_err());
    assert_eq!(files(&dir, "A/In"), ["Note.md", "board.json"]);
}

#[test]
fn links_in_a_copy_lead_to_the_same_place_or_inside_the_copied_board() {
    let dir = project(&[
        ("A/Note.md", "[t](../T) [in](In) [other](Other.md)"),
        ("A/Other.md", ""),
        ("A/In/Low.md", "[t](../../T) [up](..) [me](../In)"),
        ("A/In/to.shortcut", "Board=A/In\n"),
        ("A/In/out.shortcut", "Board=T\n"),
        ("A/In/low.synced", "Note=A/In/Low.md\n"),
        ("T/Note.md", "[in](../A/In)"),
    ]);
    let chosen = parcel("A", &[("Note.md", 0, 0), ("Other.md", 0, 0), ("In", 0, 0)]);
    let copied = copy_cards(dir.path(), &chosen, &path("T")).unwrap();
    assert_eq!(copied.cards, ["Note 2.md", "Other.md", "In"]);
    assert!(copied.left.is_empty());
    assert_eq!(
        text(&dir, "T/Note 2.md"),
        "[t](../T) [in](../A/In) [other](../A/Other.md)"
    );
    assert_eq!(
        text(&dir, "T/In/Low.md"),
        "[t](../../T) [up](../../A) [me](../In)"
    );
    assert_eq!(text(&dir, "T/In/to.shortcut"), "Board=T/In\n");
    assert_eq!(text(&dir, "T/In/out.shortcut"), "Board=T\n");
    assert_eq!(text(&dir, "T/In/low.synced"), "Note=T/In/Low.md\n");
    assert_eq!(text(&dir, "T/Note.md"), "[in](../A/In)");
    assert_eq!(text(&dir, "A/In/to.shortcut"), "Board=A/In\n");
}

#[test]
fn a_chosen_line_is_joined_to_the_copies_and_unlocked() {
    let saved = json!({ "lines": [
        { "id": "a", "from": "Note.md", "to": "Other.md", "arrow": "end", "locked": true, "later": 1 }
    ] });
    let dir = project(&[
        ("Note.md", ""),
        ("Other.md", ""),
        ("board.json", &saved.to_string()),
    ]);
    let chosen = Parcel {
        lines: open(dir.path(), &[]).unwrap().lines,
        ..parcel("", &[("Note.md", 0, 0)])
    };
    let copied = copy_cards(dir.path(), &chosen, &[]).unwrap();
    let lines = &layout(&dir, "board.json")["lines"];
    assert_eq!(
        lines[1],
        json!({ "id": copied.lines[0], "from": "Note 2.md", "to": "Other.md", "arrow": "end", "later": 1 })
    );

    let alone = Parcel {
        cards: Vec::new(),
        ..chosen
    };
    let copied = copy_cards(dir.path(), &alone, &[]).unwrap();
    assert_eq!((copied.cards.len(), copied.lines.len()), (0, 1));
    write(&dir, "board.json", "{}");
    let refused = copy_cards(dir.path(), &alone, &[]);
    assert!(matches!(refused, Err(Error::LineMoved)));
}

fn garden() -> TempDir {
    let home = json!({
        "cards": [
            { "name": "A.md", "x": 0, "y": 0, "later": 1 },
            { "name": "B.md", "color": "#ffe08a" },
            { "name": "C.md", "x": 5, "y": 5 },
            { "name": "Menu", "x": 400, "y": 0 }
        ],
        "columns": [{ "id": "col", "title": "", "x": 0, "y": 300, "above": "A.md", "cards": ["C.md", "B.md"] }],
        "lines": [
            { "id": "both", "from": "A.md", "to": "B.md", "arrow": "end", "label": "x" },
            { "id": "stays", "from": "C.md", "to": "Menu", "arrow": "end" },
            { "id": "cut", "from": "A.md", "to": "Menu", "arrow": "end" }
        ]
    });
    project(&[
        ("A.md", "[b](B.md) [menu](Menu)"),
        ("B.md", "[a](A.md)"),
        ("C.md", "[b](B.md)"),
        ("Menu/B.md", "[old](../C.md)"),
        ("b.synced", "Note=B.md\n"),
        ("board.json", &home.to_string()),
        (
            "Menu/board.json",
            r#"{"cards":[{"name":"B.md","x":9,"y":9}]}"#,
        ),
    ])
}

fn carry(dir: &TempDir) -> Carried {
    let chosen = parcel("", &[("A.md", 10, 10), ("B.md", 20, 20)]);
    carry_cards(dir.path(), &chosen, &path("Menu")).unwrap()
}

fn names(carried: &Carried) -> Vec<&str> {
    let cards = carried.cards.iter();
    cards.map(|card| card.name.as_str()).collect()
}

#[test]
fn carried_cards_take_their_lines_and_what_leads_to_them_follows() {
    let dir = garden();
    let before = layout(&dir, "board.json");
    let there = layout(&dir, "Menu/board.json");
    let carried = carry(&dir);
    assert_eq!(names(&carried), ["A.md", "B 2.md"]);
    assert!(carried.left.is_empty());
    assert_eq!(files(&dir, ""), ["C.md", "Menu", "b.synced", "board.json"]);
    assert_eq!(text(&dir, "Menu/A.md"), "[b](./B%202.md) [menu](.)");
    assert_eq!(text(&dir, "Menu/B 2.md"), "[a](A.md)");
    assert_eq!(text(&dir, "Menu/B.md"), "[old](../C.md)");
    assert_eq!(text(&dir, "C.md"), "[b](./Menu/B%202.md)");
    assert_eq!(text(&dir, "b.synced"), "Note=Menu/B 2.md\n");
    let home = layout(&dir, "board.json");
    assert_eq!(home["cards"].as_array().unwrap().len(), 2);
    assert_eq!(home["columns"][0]["cards"], json!(["C.md"]));
    assert_eq!(home["lines"], json!([before["lines"][1]]));
    let menu = layout(&dir, "Menu/board.json");
    assert_eq!(
        menu["cards"],
        json!([
            { "name": "B.md", "x": 9, "y": 9 },
            { "name": "A.md", "x": 10, "y": 10, "later": 1 },
            { "name": "B 2.md", "x": 20, "y": 20, "color": "#ffe08a" }
        ])
    );
    let line = &menu["lines"][0];
    assert_eq!(
        (&line["from"], &line["to"], &line["label"]),
        (&json!("A.md"), &json!("B 2.md"), &json!("x"))
    );

    let back = carry_back(dir.path(), &carried).unwrap();
    assert_eq!(names(&back), ["A.md", "B.md"]);
    assert_eq!(layout(&dir, "board.json"), before);
    assert_eq!(layout(&dir, "Menu/board.json"), there);
    assert_eq!(files(&dir, "Menu"), ["B.md", "board.json"]);
    assert_eq!(text(&dir, "b.synced"), "Note=B.md\n");
    assert_eq!(text(&dir, "B.md"), "[a](A.md)");

    let again = carry_back(dir.path(), &back).unwrap();
    assert_eq!(names(&again), ["A.md", "B 2.md"]);
    assert_eq!(layout(&dir, "board.json"), home);
    assert_eq!(layout(&dir, "Menu/board.json"), menu);
}

#[test]
fn cards_without_a_spot_arrive_unsorted_in_their_order() {
    let dir = garden();
    let before = layout(&dir, "board.json");
    let mut chosen = parcel("", &[("B.md", 0, 0), ("C.md", 0, 0), ("A.md", 0, 0)]);
    for (_, spot) in &mut chosen.cards {
        *spot = None;
    }
    let carried = carry_cards(dir.path(), &chosen, &path("Menu")).unwrap();
    assert_eq!(names(&carried), ["B 2.md", "C.md", "A.md"]);
    let menu = layout(&dir, "Menu/board.json");
    assert_eq!(
        menu["cards"],
        json!([
            { "name": "B.md", "x": 9, "y": 9 },
            { "name": "B 2.md", "color": "#ffe08a" },
            { "name": "C.md" },
            { "name": "A.md", "later": 1 }
        ])
    );
    assert_eq!(menu["lines"].as_array().unwrap().len(), 1);
    carry_back(dir.path(), &carried).unwrap();
    assert_eq!(layout(&dir, "board.json"), before);
}

#[test]
fn a_new_name_is_followed_only_in_its_board() {
    let dir = garden();
    let mut carried = carry(&dir);
    carried.rename(&[], "A.md", "Other.md");
    assert_eq!(names(&carried), ["A.md", "B 2.md"]);
    carried.rename(&path("Menu"), "A.md", "A 2.md");
    assert_eq!(names(&carried), ["A 2.md", "B 2.md"]);
    carried.rename(&[], "Menu", "menu-2");
    assert_eq!((carried.path, carried.from), (path("menu-2"), path("")));
}

#[test]
fn cards_come_back_among_the_changes_made_meanwhile() {
    let dir = garden();
    let carried = carry(&dir);
    write(&dir, "A.md", "new");
    let mut home = layout(&dir, "board.json");
    home["cards"][0]["x"] = json!(77);
    write(&dir, "board.json", &home.to_string());
    let mut menu = layout(&dir, "Menu/board.json");
    menu["cards"][0]["x"] = json!(88);
    write(&dir, "Menu/board.json", &menu.to_string());

    let back = carry_back(dir.path(), &carried).unwrap();
    assert_eq!(names(&back), ["A 2.md", "B.md"]);
    assert_eq!(text(&dir, "A.md"), "new");
    let home = layout(&dir, "board.json");
    assert_eq!(home["cards"][0]["x"], 77);
    assert_eq!(home["columns"][0]["cards"], json!(["C.md", "B.md"]));
    let lines = home["lines"].as_array().unwrap();
    let ends: Vec<_> = lines.iter().map(|it| (&it["id"], &it["from"])).collect();
    assert_eq!(
        ends,
        [
            (&json!("stays"), &json!("C.md")),
            (&json!("both"), &json!("A 2.md")),
            (&json!("cut"), &json!("A 2.md"))
        ]
    );
    let menu = layout(&dir, "Menu/board.json");
    assert_eq!(menu["cards"], json!([{ "name": "B.md", "x": 88, "y": 9 }]));
    assert_eq!(menu["lines"], json!([]));
}

#[test]
fn a_carried_board_keeps_its_links_and_its_trash() {
    let dir = project(&[
        ("A/In/Low.md", "[t](../../T) [note](../Note.md)"),
        ("A/In/Old.md", "[t](../../T)"),
        ("A/Note.md", "[in](In)"),
        ("T/Note.md", ""),
    ]);
    let id = trash(dir.path(), &path("A/In"), "Old.md", &[]).unwrap().id;
    let same = trash(dir.path(), &path("T"), "Note.md", &[]).unwrap().id;
    write(&dir, &format!(".mosa/trash/{same}/Note.md"), "[a](../A)");
    let chosen = parcel("A", &[("In", 0, 0), ("Note.md", 0, 0)]);
    let carried = carry_cards(dir.path(), &chosen, &path("T")).unwrap();
    assert!(carried.cards[0].is_board && !carried.cards[1].is_board);
    assert_eq!(text(&dir, "T/In/Low.md"), "[t](../../T) [note](../Note.md)");
    assert_eq!(
        text(&dir, &format!(".mosa/trash/{same}/Note.md")),
        "[a](../A)"
    );
    let Restored { path: at, .. } = restore(dir.path(), &id).unwrap();
    assert_eq!(at, path("T/In"));

    let refused = carry_cards(dir.path(), &parcel("", &[("T", 0, 0)]), &path("T/In"));
    assert!(matches!(refused, Err(Error::InsideItself)));
}

#[test]
fn a_carry_that_fails_changes_nothing() {
    let dir = garden();
    let before = layout(&dir, "board.json");
    let chosen = parcel("", &[("A.md", 0, 0), ("Gone.md", 0, 0)]);
    let refused = carry_cards(dir.path(), &chosen, &path("Menu"));
    assert!(matches!(refused, Err(Error::Gone(_))));
    write(&dir, "Menu/board.json", "{");
    let chosen = parcel("", &[("A.md", 0, 0)]);
    assert!(carry_cards(dir.path(), &chosen, &path("Menu")).is_err());
    assert_eq!(layout(&dir, "board.json"), before);
    assert_eq!(text(&dir, "A.md"), "[b](B.md) [menu](Menu)");
    assert_eq!(files(&dir, "Menu"), ["B.md", "board.json"]);
}

use std::collections::HashSet;
use std::fs;
use std::path::Path;

use board::{
    Parcel, carry_cards, copy_cards, create_board, create_shortcut, is_settled, open, settle,
};
use serde_json::{Value, json};
use tempfile::TempDir;

fn write(root: &Path, file: &str, text: &str) {
    let file = root.join(file);
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(file, text).unwrap();
}

fn text(root: &Path, file: &str) -> String {
    fs::read_to_string(root.join(file)).unwrap_or_else(|error| panic!("{file}: {error}"))
}

fn layout(root: &Path, board: &str) -> Value {
    let file = format!("{board}/board.json");
    serde_json::from_str(&text(root, file.trim_start_matches('/'))).unwrap()
}

fn id(root: &Path, board: &str) -> String {
    layout(root, board)["id"].as_str().unwrap().into()
}

fn card(root: &Path, board: &str, name: &str) -> Value {
    let layout = layout(root, board);
    let mut cards = layout["cards"].as_array().unwrap().iter();
    let card = cards.find(|card| card["name"] == name);
    card.unwrap_or_else(|| panic!("{name} in {layout}")).clone()
}

fn path(text: &str) -> Vec<String> {
    text.split_terminator('/').map(String::from).collect()
}

fn rename(root: &Path, from: &str, to: &str) {
    fs::rename(root.join(from), root.join(to)).unwrap();
}

fn copy(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for file in fs::read_dir(from).unwrap().flatten() {
        let to = to.join(file.file_name());
        if file.path().is_dir() {
            copy(&file.path(), &to);
        } else {
            fs::copy(file.path(), to).unwrap();
        }
    }
}

fn settled(root: &Path) -> Vec<(String, String)> {
    let done = settle(root).unwrap();
    assert!(done.left.is_empty());
    assert!(is_settled(root));
    let moved = done.moved.into_iter();
    moved
        .map(|(from, to)| (from.join("/"), to.join("/")))
        .collect()
}

fn ids(root: &Path) -> Vec<String> {
    let mut found = Vec::new();
    for file in fs::read_dir(root).unwrap().flatten() {
        if file.path().is_dir() {
            let saved = fs::read(file.path().join("board.json")).unwrap_or(b"{}".to_vec());
            let saved: Value = serde_json::from_slice(&saved).unwrap();
            found.extend(saved["id"].as_str().map(String::from));
            found.extend(ids(&file.path()));
        }
    }
    found
}

fn all_different(root: &Path) {
    let ids = ids(root);
    let unique: HashSet<_> = ids.iter().collect();
    assert_eq!(unique.len(), ids.len(), "{ids:?}");
}

fn project() -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let home = json!({
        "cards": [
            { "name": "Cast", "x": 1, "y": 2, "color": "#112233", "icon": "users", "later": 1 },
            { "name": "Plot.md", "x": 5, "y": 6 },
            { "name": "Places", "x": 9, "y": 9 }
        ],
        "columns": [{ "id": "c", "title": "", "x": 0, "y": 0, "above": "Cast", "cards": ["Acts"] }],
        "lines": [{ "id": "l", "from": "Cast", "to": "Plot.md", "arrow": "end" }]
    });
    write(root, "board.json", &home.to_string());
    write(
        root,
        "Plot.md",
        "[cast](Cast) [ana](Cast/Ana) [bio](./Cast/Ana/Bio.md)",
    );
    let cast = json!({ "title": "¿Who?", "cards": [{ "name": "Ana", "x": 3, "y": 4 }] });
    write(root, "Cast/board.json", &cast.to_string());
    write(
        root,
        "Cast/Ana/Bio.md",
        "[plot](../../Plot.md) [places](../../Places)",
    );
    write(root, "Places/Tower/Note.md", "tower");
    write(root, "Acts/One.md", "one");
    write(root, "Loose/Way.shortcut", "Board=Cast/Ana\n");
    write(
        root,
        "Loose/Tower.shortcut",
        "Board=Places/Tower\r\nOther=1",
    );
    write(root, "Loose/Bio.synced", "Note=Cast/Ana/Bio.md\n");
    dir
}

#[test]
fn only_boards_that_have_something_to_keep_get_an_id() {
    let dir = project();
    let root = dir.path();
    let before = open(root, &[]).unwrap();
    assert!(!is_settled(root));
    assert!(settled(root).is_empty());
    for (board, above, name) in [
        ("Cast", "", "Cast"),
        ("Cast/Ana", "Cast", "Ana"),
        ("Places", "", "Places"),
        ("Places/Tower", "Places", "Tower"),
        ("Acts", "", "Acts"),
    ] {
        assert_eq!(card(root, above, name)["id"], id(root, board).as_str());
    }
    assert!(!root.join("Loose/board.json").exists());
    assert!(layout(root, "").get("id").is_none());
    all_different(root);
    assert_eq!(open(root, &[]).unwrap(), before);
    let ana = id(root, "Cast/Ana");
    assert_eq!(
        text(root, "Loose/Way.shortcut"),
        format!("Board=Cast/Ana\nId={ana}\n")
    );
    let tower = id(root, "Places/Tower");
    let expected = format!("Board=Places/Tower\nId={tower}\r\nOther=1");
    assert_eq!(text(root, "Loose/Tower.shortcut"), expected);
}

#[test]
fn a_renamed_folder_is_still_the_same_board() {
    let dir = project();
    let root = dir.path();
    settle(root).unwrap();
    let (cast, ana) = (id(root, "Cast"), id(root, "Cast/Ana"));
    let saved = layout(root, "");
    rename(root, "Cast", "People");
    rename(root, "People/Ana", "People/Ana B");

    let home = open(root, &[]).unwrap();
    let shown = home
        .cards
        .iter()
        .find(|card| card.name == "People")
        .unwrap();
    assert_eq!((shown.position, shown.title()), (Some((1.0, 2.0)), "¿Who?"));
    assert_eq!(home.lines.len(), 1);

    let moved = settled(root);
    assert_eq!(moved.len(), 2);
    assert!(moved.contains(&("Cast".into(), "People".into())));
    assert!(moved.contains(&("Cast/Ana".into(), "People/Ana B".into())));
    let expected = saved.to_string().replace("\"Cast\"", "\"People\"");
    assert_eq!(layout(root, "").to_string(), expected);
    assert_eq!(
        (id(root, "People"), id(root, "People/Ana B")),
        (cast, ana.clone())
    );
    assert_eq!(
        text(root, "Plot.md"),
        "[cast](./People) [ana](./People/Ana%20B) [bio](./People/Ana%20B/Bio.md)"
    );
    let way = format!("Board=People/Ana B\nId={ana}\n");
    assert_eq!(text(root, "Loose/Way.shortcut"), way);
    assert_eq!(text(root, "Loose/Bio.synced"), "Note=People/Ana B/Bio.md\n");
    let bio = "[plot](../../Plot.md) [places](../../Places)";
    assert_eq!(text(root, "People/Ana B/Bio.md"), bio);
}

#[test]
fn a_folder_moved_to_another_board_keeps_its_look_and_what_leads_to_it() {
    let dir = project();
    let root = dir.path();
    settle(root).unwrap();
    rename(root, "Cast", "Places/Tower/People");
    settled(root);
    let card = card(root, "Places/Tower", "People");
    assert_eq!(
        (&card["color"], &card["later"]),
        (&json!("#112233"), &json!(1))
    );
    assert!(card.get("x").is_none() && card.get("y").is_none());
    let home = layout(root, "");
    assert!(!home.to_string().contains("\"Cast\""));
    assert!(text(root, "Loose/Way.shortcut").starts_with("Board=Places/Tower/People/Ana\n"));
    assert_eq!(
        text(root, "Places/Tower/People/Ana/Bio.md"),
        "[plot](../../../../Plot.md) [places](../../..)"
    );
}

#[test]
fn boards_that_swap_their_names_are_not_confused() {
    let dir = project();
    let root = dir.path();
    settle(root).unwrap();
    let (cast, places) = (id(root, "Cast"), id(root, "Places"));
    rename(root, "Cast", "swap");
    rename(root, "Places", "Cast");
    rename(root, "swap", "Places");
    settled(root);
    assert_eq!((id(root, "Places"), id(root, "Cast")), (cast, places));
    assert_eq!(card(root, "", "Places")["color"], "#112233");
    assert_eq!(card(root, "", "Cast")["x"], 9);
    assert_eq!(layout(root, "")["lines"][0]["from"], "Places");
    assert!(text(root, "Loose/Way.shortcut").starts_with("Board=Places/Ana\n"));
    assert!(text(root, "Loose/Tower.shortcut").starts_with("Board=Cast/Tower\n"));
}

#[test]
fn a_board_and_the_one_around_it_can_trade_places() {
    let dir = project();
    let root = dir.path();
    settle(root).unwrap();
    rename(root, "Cast/Ana", "Ana");
    rename(root, "Cast", "Ana/Cast");
    settled(root);
    assert_eq!(card(root, "Ana", "Cast")["color"], "#112233");
    assert!(text(root, "Loose/Way.shortcut").starts_with("Board=Ana\n"));
    assert_eq!(
        text(root, "Plot.md"),
        "[cast](./Ana/Cast) [ana](./Ana) [bio](./Ana/Bio.md)"
    );
}

#[test]
fn a_new_folder_with_the_old_name_is_another_board() {
    let dir = project();
    let root = dir.path();
    settle(root).unwrap();
    let cast = id(root, "Cast");
    rename(root, "Cast", "People");
    write(root, "Cast/New.md", "new");
    settled(root);
    assert_eq!(id(root, "People"), cast);
    assert_eq!(card(root, "", "People")["x"], 1);
    assert!(!root.join("Cast/board.json").exists());
    assert!(text(root, "Loose/Way.shortcut").starts_with("Board=People/Ana\n"));
}

#[test]
fn a_copied_folder_gets_ids_of_its_own() {
    let dir = project();
    let root = dir.path();
    settle(root).unwrap();
    let (cast, ana) = (id(root, "Cast"), id(root, "Cast/Ana"));
    copy(&root.join("Cast"), &root.join("A copy"));
    copy(&root.join("Cast/Ana"), &root.join("Acts/Ana"));
    settled(root);
    all_different(root);
    assert_eq!(
        (id(root, "Cast"), id(root, "Cast/Ana")),
        (cast, ana.clone())
    );
    assert_eq!(
        card(root, "A copy", "Ana")["id"],
        id(root, "A copy/Ana").as_str()
    );
    assert!(text(root, "Loose/Way.shortcut").ends_with(&format!("Id={ana}\n")));

    copy(&root.join("Cast"), &root.join("B copy"));
    rename(root, "Cast", "Crew");
    settled(root);
    all_different(root);
}

#[test]
fn what_the_app_creates_and_copies_has_its_own_id() {
    let dir = project();
    let root = dir.path();
    settle(root).unwrap();
    let made = create_board(root, 1, 1).unwrap();
    assert_eq!(
        card(root, "", &made.name)["id"],
        id(root, &made.name).as_str()
    );
    create_shortcut(root, &[], &path("Cast/Ana"), 0, 0).unwrap();
    assert!(text(root, "Ana.shortcut").ends_with(&format!("Id={}\n", id(root, "Cast/Ana"))));
    assert!(is_settled(root));

    let parcel = |name: &str| Parcel {
        cards: vec![(name.into(), Some((0, 0)))],
        ..Parcel::default()
    };
    let copied = copy_cards(root, &parcel("Cast"), &path("Places")).unwrap();
    assert_eq!(copied.cards, ["Cast"]);
    all_different(root);
    assert!(!root.join("Places/Cast/Ana/Ana").exists());
    assert_eq!(
        card(root, "Places", "Cast")["id"],
        id(root, "Places/Cast").as_str()
    );
    assert!(is_settled(root));

    let cast = id(root, "Cast");
    let carried = carry_cards(root, &parcel("Cast"), &path("Places")).unwrap();
    assert_eq!(id(root, &format!("Places/{}", carried.cards[0].name)), cast);
    assert!(settled(root).is_empty());
}

#[test]
fn a_shortcut_finds_its_board_by_the_id_or_takes_the_one_it_was_given() {
    let dir = project();
    let root = dir.path();
    settle(root).unwrap();
    let (ana, places) = (id(root, "Cast/Ana"), id(root, "Places"));
    write(
        root,
        "Loose/Way.shortcut",
        &format!("Board=Lost\nId={ana}\n"),
    );
    write(
        root,
        "Loose/Tower.shortcut",
        &format!("Board=Places\nId={ana}\n"),
    );
    write(root, "Loose/Gone.shortcut", "Board=Lost\nId=what\n");
    settled(root);
    let way = format!("Board=Cast/Ana\nId={ana}\n");
    assert_eq!(text(root, "Loose/Way.shortcut"), way);
    let changed = format!("Board=Places\nId={places}\n");
    assert_eq!(text(root, "Loose/Tower.shortcut"), changed);
    assert_eq!(text(root, "Loose/Gone.shortcut"), "Board=Lost\nId=what\n");
}

#[test]
fn a_damaged_board_loses_nothing() {
    let dir = project();
    let root = dir.path();
    settle(root).unwrap();
    let home = text(root, "board.json");
    let ana = text(root, "Cast/Ana/board.json");
    write(root, "Cast/board.json", "{");
    copy(&root.join("Cast/Ana"), &root.join("Places/Ana"));
    settled(root);
    assert_eq!(text(root, "Cast/board.json"), "{");
    assert_eq!(text(root, "board.json"), home);
    assert_eq!(text(root, "Cast/Ana/board.json"), ana);
}

#[test]
fn a_card_placed_again_after_the_rename_keeps_the_newer_place() {
    let dir = project();
    let root = dir.path();
    settle(root).unwrap();
    rename(root, "Cast", "People");
    let mut home = layout(root, "");
    let cards = home["cards"].as_array_mut().unwrap();
    cards.push(json!({ "name": "People", "x": 70, "y": 80 }));
    write(root, "board.json", &home.to_string());
    settled(root);
    let card = card(root, "", "People");
    assert_eq!(
        (&card["x"], &card["color"]),
        (&json!(70), &json!("#112233"))
    );
    assert_eq!(layout(root, "")["cards"].as_array().unwrap().len(), 4);
    assert_eq!(layout(root, "")["lines"][0]["from"], "People");
}

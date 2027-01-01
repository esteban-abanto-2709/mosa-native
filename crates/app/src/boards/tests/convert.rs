use std::prelude::v1::test;

use serde_json::{Value, json};

use super::*;

pub(super) const COLUMN: (f64, f64) = (840.0, 60.0);

fn page(boards: &Entity<Boards>, cx: &mut VisualTestContext) -> Entity<Canvas> {
    boards.read_with(cx, |boards, _| match &boards.page {
        Page::Board(canvas) => canvas.clone(),
        Page::Problem(problem) => panic!("{problem}"),
    })
}

fn saved(dir: &TempDir) -> Value {
    serde_json::from_str(&layout(dir)).unwrap()
}

pub(super) fn party(
    change: impl FnOnce(&mut Value),
    cx: &mut TestAppContext,
) -> (TempDir, Entity<Boards>, &mut VisualTestContext) {
    let (dir, boards, cx) = open(cx);
    let mut home = saved(&dir);
    home["columns"] = json!([{
        "id": "c", "title": "Before the party", "x": COLUMN.0, "y": COLUMN.1, "color": "#a9cdf0",
        "comment": "Soon", "above": "Lantern.svg", "cards": ["Piñata.md", "Rain plan.md"]
    }]);
    let lines = home["lines"].as_array_mut().unwrap();
    lines.push(json!({ "id": "in", "from": "Welcome.md", "to": "Piñata.md", "arrow": "end" }));
    lines.push(json!({ "id": "whole", "from": "Menu", "to": { "column": "c" }, "arrow": "end" }));
    lines.push(json!({ "id": "pair", "from": "Piñata.md", "to": "Rain plan.md", "arrow": "end" }));
    change(&mut home);
    fs::write(dir.path().join("board.json"), home.to_string()).unwrap();
    look(&boards, cx);
    wait(cx);
    (dir, boards, cx)
}

fn choose_column(boards: &Entity<Boards>, cx: &mut VisualTestContext) {
    keys("escape", cx);
    let (view, _) = shown(boards, cx);
    let origin = page(boards, cx).read_with(cx, |canvas, _| canvas.corner());
    let at = view.to_screen(Spot {
        x: COLUMN.0 + 100.0,
        y: COLUMN.1 + 20.0,
    });
    let at = origin + point(px(at.x as f32), px(at.y as f32));
    cx.simulate_click(at, Modifiers::default());
    settle(cx);
    assert_eq!(
        selected(boards, cx),
        [vec![], vec!["c".to_string()], vec![]]
    );
}

fn convert(boards: &Entity<Boards>, cx: &mut VisualTestContext) {
    choose_column(boards, cx);
    use_tool("More options", cx);
    press("Convert to Board", cx);
}

fn line_ids(boards: &Entity<Boards>, cx: &mut VisualTestContext) -> Vec<String> {
    let mut ids = page(boards, cx).read_with(cx, |canvas, _| canvas.line_ids());
    ids.sort();
    ids
}

fn shows_what_is_saved(dir: &TempDir, boards: &Entity<Boards>, cx: &mut VisualTestContext) {
    let contents = board::open(dir.path(), &[]).unwrap();
    let mut on_disk: Vec<_> = contents.lines.iter().map(|line| line.id.clone()).collect();
    on_disk.sort();
    assert_eq!(line_ids(boards, cx), on_disk);
    let cards: Vec<_> = contents
        .cards
        .iter()
        .map(|card| card.name.clone())
        .collect();
    assert_eq!(names(boards, cx), cards);
}

#[gpui_kit::test]
fn a_column_becomes_a_board_in_one_step(cx: &mut TestAppContext) {
    let (dir, boards, cx) = party(|_| {}, cx);
    let before = saved(&dir);
    convert(&boards, cx);

    let name = "before-the-party".to_string();
    assert_eq!(selected(&boards, cx), [vec![name.clone()], vec![], vec![]]);
    let card = |dir: &TempDir| {
        let mut cards = board::read(dir.path()).unwrap().into_iter();
        cards.find(|card| card.name == name).unwrap()
    };
    let made = card(&dir);
    assert_eq!((made.position, made.color), (Some(COLUMN), Some(0xa9cdf0)));
    assert_eq!(made.comment.as_deref(), Some("Soon"));
    let count = page(&boards, cx).read_with(cx, |canvas, _| canvas.board_count(&name));
    assert_eq!(count, "2 cards");
    assert_eq!(line_ids(&boards, cx), ["in", "line-1", "line-2", "whole"]);
    shows_what_is_saved(&dir, &boards, cx);

    keys("secondary-z", cx);
    assert_eq!(saved(&dir), before);
    assert!(!dir.path().join(&name).exists());
    shows_what_is_saved(&dir, &boards, cx);
    choose_column(&boards, cx);
    keys("secondary-y", cx);
    assert_eq!(card(&dir), made);
    keys("secondary-z", cx);
    assert_eq!(saved(&dir), before);

    keys("secondary-y", cx);
    enter(&boards, &name, cx);
    assert_eq!(names(&boards, cx), ["Piñata.md", "Rain plan.md"]);
    assert_eq!(notice(&boards, cx), None);
}

#[gpui_kit::test]
fn a_collapsed_empty_column_without_a_look_gets_one(cx: &mut TestAppContext) {
    let change = |home: &mut Value| {
        let column = home["columns"][0].as_object_mut().unwrap();
        column.shift_remove("color");
        column.insert("title".into(), "Música".into());
        column.insert("collapsed".into(), true.into());
        column.insert("cards".into(), json!([]));
    };
    let (dir, boards, cx) = party(change, cx);
    let before = saved(&dir);
    convert(&boards, cx);
    let entry = |dir: &TempDir| {
        let home = saved(dir);
        let mut cards = home["cards"].as_array().unwrap().iter();
        let mut card = cards.find(|card| card["name"] == "musica").unwrap().clone();
        card.as_object_mut().unwrap().shift_remove("id");
        card
    };
    let made = entry(&dir);
    assert_eq!(made["icon"], "music-notes");
    assert!(made["color"].is_string());
    keys("secondary-z", cx);
    assert_eq!(saved(&dir), before);
    keys("secondary-y", cx);
    assert_eq!(entry(&dir), made);
}

#[gpui_kit::test]
fn undo_keeps_the_board_with_what_was_added(cx: &mut TestAppContext) {
    let (dir, boards, cx) = party(|_| {}, cx);
    convert(&boards, cx);
    fs::write(dir.path().join("before-the-party/Cake.md"), "cake").unwrap();
    keys("secondary-z", cx);
    assert!(dir.path().join("before-the-party/Cake.md").exists());
    assert!(notice(&boards, cx).unwrap().contains("stays"));
    let count = page(&boards, cx).read_with(cx, |it, _| it.board_count("before-the-party"));
    assert_eq!(count, "1 card");
    assert_eq!(
        saved(&dir)["columns"][0]["cards"],
        json!(["Piñata.md", "Rain plan.md"])
    );
    let ids = line_ids(&boards, cx);
    assert!(
        ["in", "whole"]
            .iter()
            .all(|id| ids.iter().any(|it| it == id))
    );
    assert_eq!(ids.len(), 5);
}

#[gpui_kit::test]
fn a_column_that_cannot_be_converted_stays(cx: &mut TestAppContext) {
    let (dir, boards, cx) = party(|_| {}, cx);
    choose_column(&boards, cx);
    use_tool("More options", cx);
    let mut home = saved(&dir);
    home.as_object_mut().unwrap().shift_remove("columns");
    fs::write(dir.path().join("board.json"), home.to_string()).unwrap();
    press("Convert to Board", cx);
    assert!(notice(&boards, cx).unwrap().contains("Couldn't convert"));
    assert_eq!(line_ids(&boards, cx).len(), 5);
    assert!(names(&boards, cx).contains(&"Piñata.md".to_string()));
    assert!(!dir.path().join("before-the-party").exists());
    assert_eq!(saved(&dir), home);
}

#[gpui_kit::test]
fn only_a_column_on_its_own_can_be_converted(cx: &mut TestAppContext) {
    let (_dir, boards, cx) = party(|_| {}, cx);
    choose_column(&boards, cx);
    let at = grip(&boards, "Welcome.md", cx);
    let modifiers = Modifiers {
        shift: true,
        ..Modifiers::default()
    };
    cx.simulate_click(at, modifiers);
    use_tool("More options", cx);
    assert!(has_tool("Lock Position", cx) && !has_tool("Convert to Board", cx));
}

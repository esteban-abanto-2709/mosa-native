use std::prelude::v1::test;

use super::*;

#[gpui_kit::test]
fn the_selected_card_goes_to_the_trash_with_its_last_changes(cx: &mut TestAppContext) {
    let (dir, boards, cx) = open(cx);
    let before = spot(&boards, "Welcome.md", cx);
    enter(&boards, "Welcome.md", cx);
    cx.simulate_input("last ");
    cx.simulate_keystrokes("backspace escape");
    drag(&boards, "Welcome.md", (40., 0.), cx);
    cx.simulate_keystrokes("delete");
    assert!(!names(&boards, cx).contains(&"Welcome.md".into()));
    go_home(cx);
    settle(cx);

    assert!(!names(&boards, cx).contains(&"Welcome.md".into()));
    assert!(!dir.path().join("Welcome.md").exists());
    let trashed = board::read_trash(dir.path()).unwrap();
    assert!(
        matches!(&trashed[0].card.content, board::Content::Note(text) if text.contains("last"))
    );
    board::restore(dir.path(), &trashed[0].id).unwrap();
    let cards = board::read(dir.path()).unwrap();
    let card = cards.iter().find(|card| card.name == "Welcome.md").unwrap();
    assert_eq!(card.position, Some((before.0 + 40., before.1)));
}

#[gpui_kit::test]
fn deleting_needs_a_selected_card(cx: &mut TestAppContext) {
    let (dir, boards, cx) = open(cx);
    let before = names(&boards, cx);
    cx.simulate_keystrokes("delete");
    click_board_name(&boards, "Menu", cx);
    cx.simulate_keystrokes("escape delete");
    click_board_name(&boards, "Menu", cx);
    cx.simulate_click(point(px(1000.), px(690.)), Modifiers::default());
    cx.simulate_keystrokes("backspace");
    settle(cx);
    assert_eq!(names(&boards, cx), before);

    fs::write(dir.path().join(".mosa/trash"), "in the way").unwrap();
    click_board_name(&boards, "Menu", cx);
    cx.simulate_keystrokes("delete");
    settle(cx);
    assert!(names(&boards, cx).contains(&"Menu".into()));
    assert!(dir.path().join("Menu/Drinks.md").exists());
}

#[gpui_kit::test]
fn a_deleted_board_is_not_confused_with_a_new_one(cx: &mut TestAppContext) {
    let (dir, boards, cx) = open(cx);
    enter(&boards, "Menu", cx);
    click_card(&boards, "Drinks.md", cx);
    cx.simulate_keystrokes("delete");
    settle(cx);
    let path = board::read_trash(dir.path()).unwrap()[0].path.clone();
    assert_eq!(path, ["Menu"]);
    go_home(cx);
    settle(cx);
    click_board_name(&boards, "Menu", cx);
    cx.simulate_keystrokes("delete");
    settle(cx);
    boards.read_with(cx, |boards, _| assert_eq!(boards.visited.len(), 1));
}

#[gpui_kit::test]
fn the_trash_gives_a_board_back_to_its_place(cx: &mut TestAppContext) {
    let (dir, boards, cx) = open(cx);
    let menu = spot(&boards, "Menu", cx);
    delete(&boards, "Menu", cx);
    click("Trash", cx);
    click(("restore", 0usize), cx);
    assert_eq!(spot(&boards, "Menu", cx), menu);
    assert!(dir.path().join("Menu/Drinks.md").exists());
    assert!(boards.read_with(cx, |boards, _| boards.trash.is_some()));

    cx.simulate_click(point(px(1000.), px(690.)), Modifiers::default());
    assert!(boards.read_with(cx, |boards, _| boards.trash.is_none()));
    enter(&boards, "Menu", cx);
    assert_eq!(names(&boards, cx), ["Drinks.md"]);
}

#[gpui_kit::test]
fn deleting_forever_asks_first(cx: &mut TestAppContext) {
    let (dir, boards, cx) = open(cx);
    for name in ["Rain plan.md", "Welcome.md", "Menu"] {
        delete(&boards, name, cx);
    }
    let count = || board::read_trash(dir.path()).unwrap().len();
    click("Trash", cx);
    click(("delete-forever", 0usize), cx);
    assert_eq!(count(), 3);
    click("cancel", cx);
    assert_eq!(count(), 3);
    click(("delete-forever", 0usize), cx);
    click("ok", cx);
    let left = board::read_trash(dir.path()).unwrap();
    assert!(left.iter().all(|it| it.card.name != "Menu") && left.len() == 2);
    cx.executor()
        .advance_clock(std::time::Duration::from_secs(1));
    settle(cx);
    click("empty-trash", cx);
    assert_eq!(count(), 2);
    click("ok", cx);
    assert_eq!(count(), 0);
    assert!(boards.read_with(cx, |boards, _| boards.trash.is_some()));
}

#[gpui_kit::test]
fn the_trash_closes_with_its_button_and_escape(cx: &mut TestAppContext) {
    let (_dir, boards, cx) = open(cx);
    let is_open =
        |cx: &mut VisualTestContext| boards.read_with(cx, |boards, _| boards.trash.is_some());
    click("Trash", cx);
    assert!(is_open(cx));
    click("Trash", cx);
    assert!(!is_open(cx));
    click("Trash", cx);
    cx.simulate_keystrokes("escape");
    assert!(!is_open(cx));
    enter(&boards, "Menu", cx);
    click("Trash", cx);
    go_home(cx);
    assert!(!is_open(cx));
}

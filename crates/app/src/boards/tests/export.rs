use std::prelude::v1::test;

use super::card_menu::at_spot;
use super::*;

fn is_ready(cx: &mut VisualTestContext) -> bool {
    cx.update(|window, _| window.try_find("save-board").is_none())
}

#[gpui_kit::test]
fn a_board_is_never_exported_into_its_project(cx: &mut TestAppContext) {
    let (dir, boards, cx) = open(cx);
    let image = dir.path().join("board.png");
    let before = fs::read(dir.path().join("board.json")).unwrap();
    for (chosen, problem) in [(None, None), (Some(image.clone()), Some("outside"))] {
        click("export", cx);
        click("save-board", cx);
        assert!(is_ready(cx));
        assert!(boards.read_with(cx, |boards, _| boards.exporting.is_busy()));
        cx.simulate_new_path_selection(|_| chosen);
        settle(cx);
        assert!(!boards.read_with(cx, |boards, _| boards.exporting.is_busy()));
        let notice = notice(&boards, cx);
        assert_eq!(notice.is_some(), problem.is_some());
        assert!(problem.is_none_or(|problem| notice.unwrap().contains(problem)));
    }
    assert!(!image.exists());
    assert_eq!(fs::read(dir.path().join("board.json")).unwrap(), before);
}

#[gpui_kit::test]
fn the_background_is_chosen_without_closing_the_menu(cx: &mut TestAppContext) {
    let (_dir, boards, cx) = open(cx);
    let is_clear =
        |cx: &mut VisualTestContext| boards.read_with(cx, |boards, _| boards.exporting.is_clear());
    click("export", cx);
    for expected in [true, false] {
        click("clear-background", cx);
        assert_eq!(is_clear(cx), expected);
        assert!(!is_ready(cx));
    }
}

#[gpui_kit::test]
fn an_image_is_named_after_its_board(cx: &mut TestAppContext) {
    let (dir, boards, cx) = open(cx);
    let name =
        |cx: &mut VisualTestContext| boards.read_with(cx, |boards, cx| boards.image_name(cx));
    let folder = dir.path().file_name().unwrap().to_string_lossy();
    assert_eq!(name(cx), folder);
    enter(&boards, "Menu", cx);
    assert_eq!(name(cx), "Menu");
}

#[gpui_kit::test]
fn a_marked_part_is_exported_and_nothing_on_the_board_changes(cx: &mut TestAppContext) {
    let (dir, boards, cx) = open(cx);
    select(&boards, &["Welcome.md"], cx);
    let (before, cards) = (
        fs::read(dir.path().join("board.json")).unwrap(),
        shown(&boards, cx),
    );
    let from = grip(&boards, "Welcome.md", cx);
    let to = from + point(px(150.), px(120.));
    click("export", cx);
    click("save-part", cx);
    assert!(!cx.did_prompt_for_new_path());
    cx.update(|window, cx| window.drag(from, to, cx));
    settle(cx);
    assert!(cx.did_prompt_for_new_path());
    cx.simulate_new_path_selection(|_| None);
    settle(cx);

    assert_eq!(selected(&boards, cx)[0], ["Welcome.md"]);
    assert_eq!(shown(&boards, cx), cards);
    assert_eq!(fs::read(dir.path().join("board.json")).unwrap(), before);
    drag(&boards, "Welcome.md", (40., 40.), cx);
    settle(cx);
    assert_ne!(shown(&boards, cx), cards);
}

#[gpui_kit::test]
fn marking_can_be_cancelled(cx: &mut TestAppContext) {
    let (_dir, boards, cx) = open(cx);
    let is_marking = |cx: &mut VisualTestContext| {
        boards.read_with(cx, |boards, _| boards.exporting.is_marking())
    };
    let on_card = grip(&boards, "Welcome.md", cx);
    let empty = at_spot(&boards, (450.0, 260.0), cx);
    let start = |cx: &mut VisualTestContext| {
        click("export", cx);
        click("save-part", cx);
        assert!(is_marking(cx));
    };
    start(cx);
    cx.simulate_keystrokes("escape");
    settle(cx);
    assert!(!is_marking(cx));

    start(cx);
    start(cx);
    cx.simulate_click(on_card, Modifiers::default());
    settle(cx);
    assert!(!is_marking(cx));

    start(cx);
    let end = empty + point(px(8.), px(8.));
    cx.update(|window, cx| window.drag(empty, end, cx));
    settle(cx);
    assert!(!is_marking(cx) && !cx.did_prompt_for_new_path());
    let note = boards.read_with(cx, |boards, _| boards.exporting.note());
    assert!(note.unwrap().contains("nothing"));
}

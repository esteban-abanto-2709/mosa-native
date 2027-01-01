use std::prelude::v1::test;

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

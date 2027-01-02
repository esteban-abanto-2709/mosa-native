use std::prelude::v1::test;

use super::*;

fn saved_comment(folder: &Path, name: &str) -> Option<String> {
    let mut cards = board::read(folder).unwrap().into_iter();
    cards.find(|card| card.name == name).unwrap().comment
}

fn is_commenting(boards: &Entity<Boards>, cx: &mut VisualTestContext) -> bool {
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.try_find("comment-field").is_some()
    }) && boards.read_with(cx, |boards, _| boards.open.is_none())
}

#[gpui_kit::test]
fn a_comment_is_written_from_the_toolbar_and_undone(cx: &mut TestAppContext) {
    let (dir, boards, cx) = open(cx);
    let saved = |name: &str| saved_comment(dir.path(), name);
    select(&boards, &["Guest list.md"], cx);
    click("Comment", cx);
    cx.simulate_input("Ask");
    keys("enter", cx);
    cx.simulate_input("Olive ");
    assert!(is_commenting(&boards, cx));
    keys("ctrl-enter", cx);
    assert!(!is_commenting(&boards, cx));
    assert_eq!(saved("Guest list.md").unwrap(), "Ask\nOlive");

    click("Comment", cx);
    cx.simulate_input(" and Bruno");
    keys("escape", cx);
    assert!(!is_commenting(&boards, cx));
    assert_eq!(saved("Guest list.md").unwrap(), "Ask\nOlive");
    click("Comment", cx);
    keys("secondary-a backspace", cx);
    click("Comment", cx);
    assert!(!is_commenting(&boards, cx));
    assert_eq!(saved("Guest list.md"), None);
    keys("secondary-z", cx);
    assert_eq!(saved("Guest list.md").unwrap(), "Ask\nOlive");
    keys("secondary-z", cx);
    assert_eq!(saved("Guest list.md"), None);
    keys("secondary-y", cx);
    assert_eq!(saved("Guest list.md").unwrap(), "Ask\nOlive");

    select(&boards, &["Guest list.md", "Menu"], cx);
    assert!(!has_tool("Comment", cx) && has_tool("Tags", cx));
}

#[gpui_kit::test]
fn a_click_on_the_bubble_edits_the_comment_and_leaving_saves_it(cx: &mut TestAppContext) {
    let (dir, boards, cx) = open(cx);
    let saved = |name: &str| saved_comment(dir.path(), name).unwrap();
    select(&boards, &["Menu"], cx);
    let is_read = |cx: &mut VisualTestContext| {
        settle(cx);
        cx.update(|window, _| window.try_find("comment-text").is_some())
    };
    let bubble = tool("comment", cx);
    cx.simulate_mouse_move(bubble, None, Modifiers::default());
    assert!(is_read(cx));
    let text = tool("comment-text", cx);
    assert!(text.y < bubble.y);
    cx.simulate_mouse_move(text, None, Modifiers::default());
    cx.executor().advance_clock(Duration::from_secs(1));
    assert!(is_read(cx));
    cx.simulate_mouse_move(point(px(700.), px(700.)), None, Modifiers::default());
    cx.executor().advance_clock(Duration::from_secs(1));
    assert!(!is_read(cx));
    click("comment", cx);
    assert!(is_commenting(&boards, cx));
    assert_eq!(selected(&boards, cx)[0], ["Rain plan.md"]);
    click("comment", cx);
    assert!(!is_commenting(&boards, cx));
    assert_eq!(saved("Rain plan.md"), "Ask who has the key");

    click("comment", cx);
    cx.simulate_input(" today");
    cx.simulate_click(point(px(700.), px(700.)), Modifiers::default());
    settle(cx);
    assert!(!is_commenting(&boards, cx));
    assert_eq!(saved("Rain plan.md"), "Ask who has the key today");

    select(&boards, &["Menu"], cx);
    click("Comment", cx);
    cx.simulate_input("Too short");
    enter(&boards, "Menu", cx);
    assert_eq!(saved("Menu"), "Too short");
    go_home(cx);
    settle(cx);
    select(&boards, &["Menu"], cx);
    click("Comment", cx);
    cx.simulate_input("!");
    boards.update_in(cx, |boards, window, cx| boards.close(window, cx));
    cx.run_until_parked();
    assert_eq!(saved("Menu"), "Too short!");
}

#[gpui_kit::test]
fn the_panel_lists_and_filters_the_comments_of_every_board(cx: &mut TestAppContext) {
    let (dir, boards, cx) = open(cx);
    cx.executor().allow_parking();
    boards.update_in(cx, |boards, window, cx| boards.watch(window, cx));
    let rain = ":Rain plan: Ask who has the key";
    click("browse-tags", cx);
    click("browse-comments", cx);
    until("the comments are read", cx, |cx| {
        panel(&boards, cx) == [rain]
    });
    let layout = r#"{ "cards": [{ "name": "Drinks.md", "x": 0, "y": 0, "comment": "¿Más té?" }],
        "columns": [{ "id": "c", "x": 900, "y": 0, "cards": [], "comment": "Too\nlong" }] }"#;
    fs::write(dir.path().join("Menu/board.json"), layout).unwrap();
    let all = [rain, "Menu:Drinks: ¿Más té?", "Menu:Untitled: Too\nlong"];
    until("the new comments", cx, |cx| panel(&boards, cx) == all);

    let filter = |text: &str, cx: &mut VisualTestContext| {
        boards.update_in(cx, |boards, window, cx| match &boards.side_panel {
            Some(SidePanel::Comments(panel)) => {
                panel.update(cx, |panel, cx| panel.type_text(text, window, cx));
            }
            _ => panic!("the panel is closed"),
        });
        settle(cx);
        panel(&boards, cx)
    };
    assert_eq!(filter(" MAS te", cx), all[1..2]);
    assert_eq!(filter("rain", cx), all[..1]);
    assert!(filter("nothing", cx).is_empty());
    assert_eq!(filter("", cx), all);

    click("card Menu/Drinks.md", cx);
    assert_eq!(path(&boards, cx), "Menu");
    assert_eq!(selected(&boards, cx)[0], ["Drinks.md"]);
    click("column Menu/c", cx);
    assert_eq!(selected(&boards, cx)[1], ["c"]);
    click("close-comments", cx);
    assert!(boards.read_with(cx, |boards, _| boards.side_panel.is_none()));
}

#[gpui_kit::test]
fn the_panel_follows_what_is_written_and_undone_here(cx: &mut TestAppContext) {
    let (_dir, boards, cx) = open(cx);
    click("browse-comments", cx);
    assert_eq!(panel(&boards, cx).len(), 1);
    select(&boards, &["Menu"], cx);
    click("Comment", cx);
    cx.simulate_input("Too short");
    keys("ctrl-enter", cx);
    settle(cx);
    assert_eq!(panel(&boards, cx)[0], ":Menu: Too short");
    keys("secondary-z", cx);
    settle(cx);
    assert_eq!(panel(&boards, cx).len(), 1);
}

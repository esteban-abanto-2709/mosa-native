use std::prelude::v1::test;

use super::*;

const SPOT: (f32, f32) = (900., 500.);

fn trashed(cx: &mut VisualTestContext) -> Point<Pixels> {
    settle(cx);
    cx.update(|window, _| window.find(("trashed", 0usize)).bounds().center())
}

fn hold(to: Point<Pixels>, cx: &mut VisualTestContext) {
    let at = trashed(cx);
    cx.simulate_event(MouseDownEvent {
        position: at,
        button: MouseButton::Left,
        click_count: 1,
        ..Default::default()
    });
    cx.simulate_event(MouseMoveEvent {
        position: to,
        pressed_button: Some(MouseButton::Left),
        ..Default::default()
    });
    settle(cx);
}

fn let_go(at: Point<Pixels>, cx: &mut VisualTestContext) {
    cx.simulate_event(MouseUpEvent {
        position: at,
        button: MouseButton::Left,
        click_count: 1,
        ..Default::default()
    });
    settle(cx);
}

fn guest(cx: &mut VisualTestContext) -> Option<Bounds<Pixels>> {
    settle(cx);
    cx.update(|window, _| window.try_find("guest").map(|guest| guest.bounds()))
}

fn drop_at(to: (f32, f32), cx: &mut VisualTestContext) {
    let to = point(px(to.0), px(to.1));
    hold(to, cx);
    let_go(to, cx);
}

fn in_trash(dir: &TempDir) -> Vec<board::Trashed> {
    board::read_trash(dir.path()).unwrap()
}

fn has_panel(boards: &Entity<Boards>, cx: &mut VisualTestContext) -> bool {
    boards.read_with(cx, |boards, _| boards.trash.is_some())
}

#[gpui_kit::test]
fn a_card_is_dropped_on_another_board_undone_and_redone(cx: &mut TestAppContext) {
    let (dir, boards, cx) = open(cx);
    delete(&boards, "Guest list.md", cx);
    let deleted = in_trash(&dir);
    enter(&boards, "Menu", cx);
    scroll(point(px(600.), px(400.)), -40., true, cx);
    let zoom = shown(&boards, cx).0.zoom;
    assert_ne!(zoom, 1.0);
    click("Trash", cx);
    let to = point(px(SPOT.0), px(SPOT.1));
    hold(to, cx);
    let held = guest(cx).unwrap();
    let width = f64::from(held.size.width);
    assert!((width - 300.0 * zoom).abs() < 1.0, "{width} {zoom}");
    let_go(to, cx);

    let canvas = boards.read_with(cx, |boards, _| match &boards.page {
        Page::Board(canvas) => canvas.clone(),
        Page::Problem(problem) => panic!("{problem}"),
    });
    let corner = canvas.read_with(cx, |canvas, _| canvas.corner());
    let (view, _) = shown(&boards, cx);
    let (x, y) = spot(&boards, "Guest list.md", cx);
    let at = view.to_screen(Spot { x, y });
    let at = corner + point(px(at.x as f32), px(at.y as f32));
    assert!((at - held.origin).magnitude() < 1.0, "{at:?} {held:?}");

    let there = || board::read(&dir.path().join("Menu")).unwrap();
    let find = || {
        there()
            .into_iter()
            .find(|card| card.name == "Guest list.md")
    };
    let card = find().unwrap();
    assert_eq!(
        (card.tags, card.width),
        (vec!["People".into()], Some(300.0))
    );
    assert_eq!(card.position, Some((x, y)));
    assert!(guest(cx).is_none() && has_panel(&boards, cx) && in_trash(&dir).is_empty());
    assert_eq!(
        canvas.read_with(cx, |it, _| it.chosen()[0].clone()),
        ["Guest list.md"]
    );

    cx.simulate_keystrokes("secondary-z");
    settle(cx);
    assert!(find().is_none());
    assert_eq!(names(&boards, cx), ["Drinks.md"]);
    let returned = in_trash(&dir);
    assert_eq!(returned[0].path, deleted[0].path);
    assert_eq!(returned[0].card, deleted[0].card);
    cx.simulate_keystrokes("secondary-y");
    settle(cx);
    assert_eq!(find().unwrap().position, Some((x, y)));
    assert!(in_trash(&dir).is_empty());
}

#[gpui_kit::test]
fn a_board_is_dropped_on_its_own_board_with_what_is_inside(cx: &mut TestAppContext) {
    let (dir, boards, cx) = open(cx);
    let before = spot(&boards, "Menu", cx);
    delete(&boards, "Menu", cx);
    click("Trash", cx);
    drop_at(SPOT, cx);
    assert_ne!(spot(&boards, "Menu", cx), before);
    assert!(dir.path().join("Menu/Drinks.md").exists());
    enter(&boards, "Menu", cx);
    assert_eq!(names(&boards, cx), ["Drinks.md"]);
}

#[gpui_kit::test]
fn a_card_dropped_outside_or_let_go_with_escape_stays(cx: &mut TestAppContext) {
    let (dir, boards, cx) = open(cx);
    delete(&boards, "Guest list.md", cx);
    click("Trash", cx);
    let before = fs::read(dir.path().join(".mosa/trash/index.json")).unwrap();
    let panel = trashed(cx);
    let on_panel = (f32::from(panel.x), f32::from(panel.y) + 200.);
    for outside in [(20., 300.), (600., 10.), (600., 60.), on_panel] {
        drop_at(outside, cx);
        assert!(guest(cx).is_none() && has_panel(&boards, cx), "{outside:?}");
    }
    let to = point(px(SPOT.0), px(SPOT.1));
    hold(to, cx);
    assert!(guest(cx).is_some());
    cx.simulate_keystrokes("escape");
    assert!(guest(cx).is_none() && has_panel(&boards, cx));
    let_go(to, cx);
    assert_eq!(names(&boards, cx).len(), 6);
    assert_eq!(
        fs::read(dir.path().join(".mosa/trash/index.json")).unwrap(),
        before
    );
    cx.simulate_keystrokes("escape");
    assert!(!has_panel(&boards, cx));
}

#[gpui_kit::test]
fn a_card_that_cannot_come_back_stays_and_the_panel_says_why(cx: &mut TestAppContext) {
    let (dir, boards, cx) = open(cx);
    delete(&boards, "Guest list.md", cx);
    click("Trash", cx);
    fs::write(dir.path().join("board.json"), "{").unwrap();
    drop_at(SPOT, cx);
    assert_eq!(in_trash(&dir).len(), 1);
    assert_eq!(names(&boards, cx).len(), 6);
    let trash = boards.read_with(cx, |boards, _| boards.trash.clone().unwrap());
    let problem = trash.read_with(cx, |trash, _| trash.problem()).unwrap();
    assert!(
        problem.starts_with("Couldn't restore Guest list.md"),
        "{problem}"
    );
    trashed(cx);
}

#[gpui_kit::test]
fn a_taken_name_changes_and_nothing_is_overwritten(cx: &mut TestAppContext) {
    let (dir, boards, cx) = open(cx);
    delete(&boards, "Guest list.md", cx);
    fs::write(dir.path().join("Menu/Guest list.md"), "theirs").unwrap();
    enter(&boards, "Menu", cx);
    click("Trash", cx);
    drop_at(SPOT, cx);
    let kept = fs::read_to_string(dir.path().join("Menu/Guest list.md")).unwrap();
    assert_eq!(kept, "theirs");
    let name = "Guest list (restored).md";
    assert!(names(&boards, cx).contains(&name.to_string()));
    cx.simulate_keystrokes("secondary-z");
    settle(cx);
    assert_eq!(in_trash(&dir)[0].card.name, "Guest list.md");
}

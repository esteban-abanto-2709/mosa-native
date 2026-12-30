use std::prelude::v1::test;

use super::card_menu::{at_spot, is_open, on_column, on_line, page};
use super::convert::party;
use super::*;

const BUTTONS: [MouseButton; 2] = [MouseButton::Middle, MouseButton::Right];
const EMPTY: (f64, f64) = (450.0, 260.0);

fn pull(from: Point<Pixels>, by: (f32, f32), button: MouseButton, cx: &mut VisualTestContext) {
    let to = from + point(px(by.0), px(by.1));
    cx.simulate_mouse_down(from, button, Modifiers::default());
    settle(cx);
    for share in [0.4, 1.0] {
        let at = from + (to - from) * share;
        cx.simulate_mouse_move(at, button, Modifiers::default());
        settle(cx);
    }
    cx.simulate_mouse_up(to, button, Modifiers::default());
    settle(cx);
}

fn view(boards: &Entity<Boards>, cx: &mut VisualTestContext) -> View {
    shown(boards, cx).0
}

fn is_close(a: Spot, b: Spot) -> bool {
    a.distance(b) < 0.01
}

fn moved(before: View, by: (f32, f32)) -> Spot {
    Spot {
        x: before.corner.x - f64::from(by.0) / before.zoom,
        y: before.corner.y - f64::from(by.1) / before.zoom,
    }
}

#[gpui_kit::test]
fn the_board_follows_the_mouse_from_anywhere_and_nothing_else_changes(cx: &mut TestAppContext) {
    let (dir, boards, cx) = party(|home| home["cards"][1]["locked"] = true.into(), cx);
    cx.simulate_resize(size(px(2600.), px(1600.)));
    settle(cx);
    select(&boards, &["Welcome.md", "Guest list.md", "Menu"], cx);
    let (chosen, (_, cards)) = (selected(&boards, cx), shown(&boards, cx));
    let before = layout(&dir);
    for button in BUTTONS {
        for zoom in [0.7, 1.8, 1.0] {
            let corner = Spot { x: 0.0, y: 0.0 };
            let start = View { corner, zoom };
            page(&boards, cx).update(cx, |canvas, cx| canvas.look_from(start, cx));
            let places = [
                at_spot(&boards, EMPTY, cx),
                grip(&boards, "Welcome.md", cx),
                grip(&boards, "Guest list.md", cx),
                grip(&boards, "Menu", cx),
                on_column(&boards, cx),
                on_line(&boards, cx),
            ];
            for from in places {
                for by in [(60., 35.), (-90., -50.)] {
                    let before = view(&boards, cx);
                    pull(from, by, button, cx);
                    let after = view(&boards, cx);
                    assert!(
                        is_close(after.corner, moved(before, by)),
                        "{button:?} {zoom} {from:?} {by:?}"
                    );
                    assert!(!is_open(cx));
                }
                page(&boards, cx).update(cx, |canvas, cx| canvas.look_from(start, cx));
                settle(cx);
            }
        }
    }
    assert_eq!(selected(&boards, cx), chosen);
    assert_eq!(shown(&boards, cx).1, cards);
    let seen = view(&boards, cx);
    keys("secondary-z", cx);
    wait(cx);
    assert_eq!(layout(&dir), before);
    assert_eq!(shown(&boards, cx), (seen, cards));
}

#[gpui_kit::test]
fn a_lost_release_does_not_leave_the_board_stuck_to_the_mouse(cx: &mut TestAppContext) {
    let (_dir, boards, cx) = open(cx);
    for button in BUTTONS {
        let from = grip(&boards, "Welcome.md", cx);
        cx.simulate_mouse_down(from, button, Modifiers::default());
        let at = from + point(px(50.), px(20.));
        cx.simulate_mouse_move(at, button, Modifiers::default());
        settle(cx);
        let before = view(&boards, cx);
        for step in [30., 60.] {
            let at = at + point(px(step), px(step));
            cx.simulate_mouse_move(at, None, Modifiers::default());
            settle(cx);
        }
        assert_eq!(view(&boards, cx), before);
    }
}

#[gpui_kit::test]
fn a_middle_click_does_nothing(cx: &mut TestAppContext) {
    let (dir, boards, cx) = open(cx);
    select(&boards, &["Welcome.md"], cx);
    let before = (shown(&boards, cx), selected(&boards, cx), layout(&dir));
    for from in [
        at_spot(&boards, EMPTY, cx),
        grip(&boards, "Guest list.md", cx),
        on_line(&boards, cx),
    ] {
        pull(from, (2., 1.), MouseButton::Middle, cx);
        assert!(!is_open(cx));
        let after = (shown(&boards, cx), selected(&boards, cx), layout(&dir));
        assert_eq!(after, before);
    }
}

#[gpui_kit::test]
fn the_wheel_works_while_the_board_is_dragged(cx: &mut TestAppContext) {
    let (_dir, boards, cx) = open(cx);
    for button in BUTTONS {
        let from = at_spot(&boards, EMPTY, cx);
        cx.simulate_mouse_down(from, button, Modifiers::default());
        let at = from + point(px(40.), px(0.));
        cx.simulate_mouse_move(at, button, Modifiers::default());
        scroll(at, -100., true, cx);
        let to = at + point(px(70.), px(-30.));
        cx.simulate_mouse_move(to, button, Modifiers::default());
        cx.simulate_mouse_up(to, button, Modifiers::default());
        let under = at_spot(&boards, EMPTY, cx);
        assert!((under - to).magnitude() < 0.01);
    }
}

#[gpui_kit::test]
fn text_being_edited_is_not_a_place_to_drag_from(cx: &mut TestAppContext) {
    let (_dir, boards, cx) = open(cx);
    double_click(&boards, "Welcome.md", cx);
    settle(cx);
    let is_editing = |cx: &mut VisualTestContext| {
        page(&boards, cx).read_with(cx, |canvas, _| canvas.is_editing_note())
    };
    assert!(is_editing(cx));
    for button in BUTTONS {
        let before = view(&boards, cx);
        let from = grip(&boards, "Welcome.md", cx) + point(px(20.), px(10.));
        pull(from, (60., 40.), button, cx);
        assert_eq!(view(&boards, cx), before);

        let from = at_spot(&boards, EMPTY, cx);
        pull(from, (60., 40.), button, cx);
        assert!(is_close(
            view(&boards, cx).corner,
            moved(before, (60., 40.))
        ));
        assert!(is_editing(cx));
    }
}

#[gpui_kit::test]
fn the_menu_opens_when_the_right_button_is_released_in_its_place(cx: &mut TestAppContext) {
    let (_dir, boards, cx) = party(|_| {}, cx);
    let places = [
        grip(&boards, "Guest list.md", cx),
        on_column(&boards, cx),
        on_line(&boards, cx),
    ];
    for from in places {
        let before = view(&boards, cx);
        cx.simulate_mouse_down(from, MouseButton::Right, Modifiers::default());
        assert!(!is_open(cx));
        let to = from + point(px(2.), px(1.));
        cx.simulate_mouse_move(to, MouseButton::Right, Modifiers::default());
        cx.simulate_mouse_up(to, MouseButton::Right, Modifiers::default());
        assert!(is_open(cx));
        assert_eq!(view(&boards, cx), before);
        keys("escape", cx);
        assert!(!is_open(cx));
    }
}

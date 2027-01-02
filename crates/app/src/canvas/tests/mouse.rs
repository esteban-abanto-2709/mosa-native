use std::prelude::v1::test;

use super::*;

#[gpui_kit::test]
fn a_dragged_card_stays_under_the_cursor_while_the_others_change(cx: &mut TestAppContext) {
    let (canvas, cx) = open(cx);
    let press = |at| MouseDownEvent {
        position: at,
        button: MouseButton::Left,
        click_count: 1,
        ..Default::default()
    };
    let follow = |x, cx: &mut VisualTestContext| {
        cx.simulate_event(MouseMoveEvent {
            position: point(px(x), px(100.)),
            pressed_button: Some(MouseButton::Left),
            ..Default::default()
        });
    };
    let at = canvas.read_with(cx, |canvas, _| canvas.grip("Above.md"));
    cx.simulate_event(press(at));
    follow(500., cx);
    let held = canvas.read_with(cx, |canvas, _| canvas.shown().1[1].clone());
    assert_eq!(held.0, "Above.md");

    refresh(
        &canvas,
        vec![
            card("Above.md", 1.0, 1.0),
            card("New.md", 600.0, 0.0),
            card("Below.md", 7.0, 8.0),
        ],
        cx,
    );
    let shown = canvas.read_with(cx, |canvas, _| canvas.shown().1);
    assert_eq!(shown[0], held);
    assert_eq!(shown[2].1, Spot { x: 7.0, y: 8.0 });

    refresh(&canvas, vec![card("Below.md", 9.0, 9.0)], cx);
    follow(530., cx);
    let shown = canvas.read_with(cx, |canvas, _| canvas.shown().1);
    assert_eq!(shown[0].1, held.1.moved(30.0, 0.0));
    assert_eq!(shown[1].1, Spot { x: 9.0, y: 9.0 });
}

#[gpui_kit::test]
fn dragging_five_times_follows_the_cursor(cx: &mut TestAppContext) {
    let (canvas, cx) = open(cx);
    let mut from = point(px(150.), px(70.));
    for step in 1..=5 {
        let to = from + point(px(31.), px(22.));
        cx.update(|window, cx| window.drag(from, to, cx));
        let moved = f64::from(step);
        assert_eq!(
            spot(&canvas, 1, cx),
            (100.0 + 30.0 * moved, 20.0 + 20.0 * moved)
        );
        from = to;
    }
    assert_eq!(spot(&canvas, 0, cx), (0.0, 0.0));
}

#[gpui_kit::test]
fn a_dropped_card_ignores_the_mouse(cx: &mut TestAppContext) {
    let (canvas, cx) = open(cx);
    cx.update(|window, cx| window.drag(point(px(150.), px(70.)), point(px(250.), px(90.)), cx));
    cx.simulate_mouse_move(point(px(400.), px(400.)), None, Modifiers::default());
    assert_eq!(spot(&canvas, 1, cx), (200.0, 40.0));
}

#[gpui_kit::test]
fn dragging_keeps_up_with_zoom_and_pan(cx: &mut TestAppContext) {
    let (canvas, cx) = open(cx);
    let start = point(px(150.), px(70.));
    scroll(cx, start, 200.0, true);
    let zoom = canvas.read_with(cx, |canvas, _| canvas.view.zoom);
    assert!(zoom > 1.5);

    cx.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
    let to = start + point(px(90.), px(60.));
    cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::default());
    scroll(cx, to, -120.0, false);
    let expected = (100.0 + 90.0 / zoom, 20.0 + (60.0 + 120.0) / zoom);
    assert_eq!(
        spot(&canvas, 1, cx),
        (expected.0.round(), expected.1.round())
    );
    cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
    assert_eq!(spot(&canvas, 1, cx), (150.0, 120.0));
}

#[gpui_kit::test]
fn the_sides_change_the_size(cx: &mut TestAppContext) {
    let text = "word ".repeat(30);
    let (dir, canvas, cx) = open_file(text.trim(), None, cx);
    let shown = |cx: &mut VisualTestContext| {
        cx.update(|window, cx| window.render_frame(cx));
        cx.run_until_parked();
        canvas.read_with(cx, |canvas, _| canvas.cards[0].drawn_area())
    };
    let drag = |x: f64, y: f64, dx: f32, dy: f32, cx: &mut VisualTestContext| {
        let from = point(px(x as f32 + 40.), px(y as f32 + 40.));
        cx.update(|window, cx| window.drag(from, from + point(px(dx), px(dy)), cx));
    };
    let start = shown(cx);
    drag(start.w, 20.0, 0.0, 30.0, cx);
    shown(cx);
    assert_eq!(size_on_disk(&dir), (None, None));

    drag(start.w, 20.0, -100.0, 30.0, cx);
    let narrow = shown(cx);
    assert_eq!(narrow.w, 200.0);
    assert_eq!(size_on_disk(&dir), (Some(200.0), None));

    drag(50.0, narrow.h, 40.0, 25.0, cx);
    let tall = shown(cx);
    assert_eq!((tall.w, tall.h), (200.0, narrow.h + 25.0));
    assert_eq!(size_on_disk(&dir), (Some(200.0), Some(tall.h)));

    drag(tall.w - 4.0, tall.h - 4.0, -500.0, -900.0, cx);
    let least = shown(cx);
    assert_eq!((least.w, least.h), (MIN_WIDTH, MIN_HEIGHT));
    assert_eq!(size_on_disk(&dir), (Some(MIN_WIDTH), Some(MIN_HEIGHT)));
    assert_eq!(spot(&canvas, 0, cx), (0.0, 0.0));
}

#[gpui_kit::test]
fn selected_cards_move_together(cx: &mut TestAppContext) {
    let (dir, canvas, cx) = open_three(cx);
    let spots = |cx: &mut VisualTestContext| {
        cx.run_until_parked();
        let cards = board::read(dir.path()).unwrap();
        let saved: Vec<_> = cards.iter().map(|card| card.position.unwrap()).collect();
        let shown: Vec<_> = (0..3).map(|index| spot(&canvas, index, cx)).collect();
        assert_eq!(saved, shown);
        shown
    };
    let (a, b) = (point(px(60.), px(60.)), point(px(60.), px(160.)));
    cx.simulate_click(a, Modifiers::default());
    cx.simulate_click(b, Modifiers::shift());
    cx.simulate_modifiers_change(Modifiers::default());
    cx.update(|window, cx| window.drag(b, b + point(px(33.), px(-7.)), cx));
    assert_eq!(spots(cx), [(30.0, -10.0), (30.0, 90.0), (0.0, 200.0)]);

    cx.simulate_keystrokes("right down shift-left shift-up");
    assert_eq!(spots(cx), [(15.0, -25.0), (15.0, 75.0), (0.0, 200.0)]);

    cx.simulate_click(point(px(80.), px(140.)), Modifiers::default());
    assert_eq!(selected(&canvas, cx), ["B.md"]);
    cx.simulate_keystrokes("escape right");
    assert_eq!(spots(cx), [(15.0, -25.0), (15.0, 75.0), (0.0, 200.0)]);
}

#[gpui_kit::test]
fn a_drag_that_ends_in_the_same_place_changes_nothing(cx: &mut TestAppContext) {
    let (dir, canvas, cx) = open_three(cx);
    let before = layout(&dir);
    let (a, b) = (point(px(60.), px(60.)), point(px(60.), px(160.)));
    cx.simulate_click(a, Modifiers::default());
    cx.simulate_click(b, Modifiers::shift());
    cx.simulate_modifiers_change(Modifiers::default());
    cx.update(|window, cx| window.drag(b, b + point(px(4.), px(-4.)), cx));
    cx.run_until_parked();
    assert_eq!(spot(&canvas, 0, cx), (0.0, 0.0));
    assert_eq!(selected(&canvas, cx), ["A.md", "B.md"]);
    assert_eq!(layout(&dir), before);
}

#[gpui_kit::test]
fn clicks_and_keys_choose_the_cards(cx: &mut TestAppContext) {
    let (canvas, cx) = open(cx);
    let (above, below) = (point(px(150.), px(70.)), point(px(50.), px(50.)));
    let shift = Modifiers {
        shift: true,
        ..Default::default()
    };
    cx.simulate_click(above, Modifiers::default());
    cx.simulate_click(below, shift);
    assert_eq!(selected(&canvas, cx), ["Above.md", "Below.md"]);
    cx.simulate_click(above, shift);
    assert_eq!(selected(&canvas, cx), ["Below.md"]);
    cx.simulate_keystrokes("escape");
    assert!(selected(&canvas, cx).is_empty());
    cx.simulate_keystrokes("secondary-a");
    assert_eq!(selected(&canvas, cx), ["Above.md", "Below.md"]);
    cx.simulate_click(point(px(700.), px(500.)), Modifiers::default());
    assert!(selected(&canvas, cx).is_empty());
    assert_eq!(spot(&canvas, 0, cx), (0.0, 0.0));
}

#[gpui_kit::test]
fn a_box_selects_what_it_touches(cx: &mut TestAppContext) {
    let (canvas, cx) = open(cx);
    for zoom in [0.0, 200.0, -500.0] {
        scroll(cx, point(px(0.), px(0.)), zoom, true);
        cx.simulate_modifiers_change(Modifiers::default());
        cx.update(|window, cx| window.render_frame(cx));
        let view = canvas.read_with(cx, |canvas, _| canvas.view);
        let at = |x, y| {
            let spot = view.to_screen(Spot { x, y });
            point(px(spot.x as f32), px(spot.y as f32))
        };
        let mut select = |from, to| {
            cx.update(|window, cx| window.drag(from, to, cx));
            selected(&canvas, cx)
        };
        assert_eq!(select(at(-30.0, 90.0), at(30.0, 40.0)), ["Below.md"]);
        assert!(select(at(-30.0, 90.0), at(30.0, 46.0)).is_empty());
        assert_eq!(
            select(at(-30.0, 90.0), at(120.0, 30.0)),
            ["Above.md", "Below.md"]
        );
        assert_eq!(select(at(420.0, 90.0), at(390.0, 30.0)), ["Above.md"]);
    }
    assert!(canvas.read_with(cx, |canvas, _| canvas.drag.is_none()));
}

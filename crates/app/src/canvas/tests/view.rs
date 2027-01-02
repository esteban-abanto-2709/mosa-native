use std::prelude::v1::test;

use super::*;

#[gpui_kit::test]
fn the_same_cards_are_not_drawn_again(cx: &mut TestAppContext) {
    let (canvas, cx) = open(cx);
    let drawn = std::rc::Rc::new(std::cell::Cell::new(0));
    let count = drawn.clone();
    cx.update(|_, cx| {
        cx.observe(&canvas, move |_, _| count.set(count.get() + 1))
            .detach();
    });
    let same = || vec![card("Below.md", 0.0, 0.0), card("Above.md", 100.0, 20.0)];
    refresh(&canvas, same(), cx);
    assert_eq!(drawn.get(), 0);
    refresh(&canvas, vec![card("Below.md", 0.0, 0.0)], cx);
    assert_eq!(drawn.get(), 1);
}

#[gpui_kit::test]
fn cards_out_of_view_come_back(cx: &mut TestAppContext) {
    let (canvas, cx) = open(cx);
    let at = point(px(500.), px(400.));
    let in_view = |cx: &mut VisualTestContext| {
        cx.update(|window, cx| window.render_frame(cx));
        canvas.read_with(cx, |canvas, _| [0, 1].map(|index| canvas.is_in_view(index)))
    };
    assert_eq!(in_view(cx), [true, true]);
    scroll(cx, at, -5000.0, false);
    assert_eq!(in_view(cx), [false, false]);
    scroll(cx, at, 5000.0, false);
    assert_eq!(in_view(cx), [true, true]);
    cx.simulate_click(point(px(150.), px(70.)), Modifiers::default());
    assert_eq!(selected(&canvas, cx), ["Above.md"]);
}

#[gpui_kit::test]
fn the_keys_go_back_to_full_size_and_fit_the_board(cx: &mut TestAppContext) {
    let (dir, canvas, cx) = open_three(cx);
    let before = layout(&dir);
    cx.simulate_click(point(px(700.), px(500.)), Modifiers::default());
    let size = canvas.read_with(cx, |canvas, _| canvas.bounds.size);
    let middle = Spot {
        x: f64::from(size.width) / 2.0,
        y: f64::from(size.height) / 2.0,
    };
    for wheel in [-200., 150.] {
        scroll(cx, point(px(30.), px(500.)), wheel, true);
        cx.simulate_modifiers_change(Modifiers::default());
        let old = view(&canvas, cx);
        assert_ne!(old.zoom, 1.0);
        keys("secondary-0", cx);
        let new = view(&canvas, cx);
        assert!((new.zoom - 1.0).abs() < 1e-9);
        assert!(old.to_canvas(middle).distance(new.to_canvas(middle)) < 1e-6);
    }

    for key in ["shift-1", "!"] {
        let away = View {
            corner: Spot { x: 9e4, y: -9e4 },
            zoom: 2.0,
        };
        canvas.update(cx, |canvas, cx| canvas.look_from(away, cx));
        keys(key, cx);
        let view = view(&canvas, cx);
        for area in canvas.read_with(cx, |canvas, _| canvas.areas()) {
            let start = view.to_screen(Spot {
                x: area.x,
                y: area.y,
            });
            let end = view.to_screen(Spot {
                x: area.x + area.w,
                y: area.y + area.h,
            });
            assert!(start.x >= FIT - 1e-6 && start.y >= FIT - 1e-6);
            assert!(end.x <= middle.x * 2.0 - FIT + 1e-6);
            assert!(end.y <= middle.y * 2.0 - FIT + 1e-6);
        }
    }
    assert_eq!(layout(&dir), before);
    assert!(!canvas.read_with(cx, |canvas, _| canvas.can_travel(Way::Undo)));

    keys("secondary-a delete", cx);
    let empty = view(&canvas, cx);
    keys("shift-1", cx);
    assert_eq!(view(&canvas, cx), empty);
}

#[gpui_kit::test]
fn the_zoom_keys_write_in_a_note_that_is_edited(cx: &mut TestAppContext) {
    let (_dir, canvas, cx) = open_three(cx);
    scroll(cx, point(px(0.), px(0.)), -100., true);
    cx.simulate_modifiers_change(Modifiers::default());
    settle(cx);
    let at = canvas.read_with(cx, |canvas, _| canvas.grip("A.md"));
    double_click(at, cx);
    settle(cx);
    let before = view(&canvas, cx);
    cx.simulate_input("!");
    keys("secondary-0 shift-1 !", cx);
    assert_eq!(view(&canvas, cx), before);
    assert!(canvas.read_with(cx, |canvas, _| canvas.is_occupied()));
}

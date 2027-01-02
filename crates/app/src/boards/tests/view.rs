use std::prelude::v1::test;

use super::*;

#[gpui_kit::test]
fn the_view_menu_chooses_the_theme(cx: &mut TestAppContext) {
    let (_dir, boards, cx) = open(cx);
    cx.update(|_, cx| theme::init(None, cx));
    let before = shown(&boards, cx);
    click("view", cx);
    for (id, choice) in [
        ("dark", Choice::Dark),
        ("light", Choice::Light),
        ("system", Choice::System),
    ] {
        click(id, cx);
        assert_eq!(cx.update(|_, cx| theme::choice(cx)), choice);
        let is_dark = cx.update(|_, cx| cx.theme().is_dark());
        assert_eq!(is_dark, choice == Choice::Dark);
    }
    cx.simulate_keystrokes("escape");
    settle(cx);
    assert!(cx.update(|window, _| window.try_find("dark").is_none()));
    assert_eq!(shown(&boards, cx), before);
}

#[gpui_kit::test]
fn the_view_menu_zooms_the_board(cx: &mut TestAppContext) {
    let (dir, boards, cx) = open(cx);
    let layout = || fs::read(dir.path().join("board.json")).ok();
    let before = layout();
    let zoom = |cx: &mut VisualTestContext| (shown(&boards, cx).0.zoom * 100.0).round();
    click("view", cx);
    click("zoom-in", cx);
    assert_eq!(zoom(cx), 120.0);
    click("zoom-out", cx);
    click("zoom-out", cx);
    assert_eq!(zoom(cx), 83.0);
    click("full-size", cx);
    assert_eq!(zoom(cx), 100.0);

    let track = |cx: &mut VisualTestContext| {
        cx.update(|window, cx| {
            window.render_frame(cx);
            let less = window.find("zoom-out").bounds();
            let more = window.find("zoom-in").bounds();
            let label = window.find("full-size").bounds();
            let y = label.bottom() + px(12.);
            (
                point(less.right() + px(4.), y),
                point(more.left() - px(4.), y),
            )
        })
    };
    let (from, to) = track(cx);
    let at = |share: f32| from + (to - from) * share;
    cx.simulate_mouse_down(at(0.5), MouseButton::Left, Modifiers::default());
    settle(cx);
    assert!((110.0..=115.0).contains(&zoom(cx)), "{}", zoom(cx));
    cx.simulate_mouse_move(at(0.45), MouseButton::Left, Modifiers::default());
    for (share, percent) in [(0.02, 30.0), (0.98, 195.0), (1.5, 200.0), (-0.5, 25.0)] {
        cx.simulate_mouse_move(at(share), MouseButton::Left, Modifiers::default());
        settle(cx);
        assert!((zoom(cx) - percent).abs() <= 5.0, "{share} {}", zoom(cx));
    }
    cx.simulate_mouse_up(at(-0.5), MouseButton::Left, Modifiers::default());
    settle(cx);
    assert_eq!(zoom(cx), 25.0);
    cx.simulate_keystrokes("right right");
    settle(cx);
    assert_eq!(zoom(cx), 35.0);

    cx.simulate_event(ScrollEvent {
        position: point(px(300.), px(600.)),
        delta: ScrollDelta::Pixels(point(px(0.), px(300.))),
        modifiers: Modifiers::control(),
        ..Default::default()
    });
    cx.simulate_modifiers_change(Modifiers::default());
    settle(cx);
    assert_eq!(zoom(cx), 86.0);
    cx.simulate_keystrokes("right");
    settle(cx);
    assert_eq!(zoom(cx), 90.0);

    click("scale-to-fit", cx);
    let fitted = shown(&boards, cx).0;
    assert_ne!(fitted.zoom, 0.9);
    assert!(cx.update(|window, _| window.try_find("zoom-in").is_some()));
    assert_eq!(layout(), before);
    assert!(!boards.read_with(cx, |boards, cx| match &boards.page {
        Page::Board(canvas) => canvas.read(cx).can_travel(Way::Undo),
        Page::Problem(_) => true,
    }));
    cx.simulate_keystrokes("escape");
    settle(cx);
    assert!(cx.update(|window, _| window.try_find("zoom-in").is_none()));
}

#[gpui_kit::test]
fn switching_the_theme_keeps_what_is_being_written(cx: &mut TestAppContext) {
    let (dir, boards, cx) = open(cx);
    cx.update(|_, cx| theme::init(None, cx));
    double_click(&boards, "Guest list.md", cx);
    settle(cx);
    cx.simulate_input("one ");
    cx.simulate_keystrokes("ctrl-shift-d");
    settle(cx);
    assert!(cx.update(|_, cx| cx.theme().is_dark()));
    cx.simulate_input("two ");
    cx.simulate_click(point(px(1000.), px(690.)), Modifiers::default());
    settle(cx);
    let text = fs::read_to_string(dir.path().join("Guest list.md")).unwrap();
    assert!(text.contains("one two "));
}

#[gpui_kit::test]
fn a_zoomed_board_places_and_names_at_its_own_size(cx: &mut TestAppContext) {
    let (_dir, boards, cx) = open(cx);
    cx.simulate_event(ScrollEvent {
        position: point(px(300.), px(300.)),
        delta: ScrollDelta::Pixels(point(px(0.), px(-150.))),
        modifiers: Modifiers {
            control: true,
            ..Default::default()
        },
        ..Default::default()
    });
    let (view, _) = shown(&boards, cx);
    assert!(view.zoom < 0.8);
    drag_tool("Board", point(px(700.), px(620.)), cx);
    let expected = view.to_canvas(Spot {
        x: 700. - 73.,
        y: 620. - 80.,
    });
    let expected = ((expected.x - 72.).round(), (expected.y - 40.).round());
    assert_eq!(spot(&boards, "untitled", cx), expected);

    let height = cx.update(|window, _| window.find("board-name").bounds().size.height);
    let line = 20. * view.zoom as f32;
    assert!((f32::from(height) - line).abs() < 1., "{height:?} {line}");
}

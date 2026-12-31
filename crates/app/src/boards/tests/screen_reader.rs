use std::prelude::v1::test;

use super::*;

fn watch_the_slide(cx: &mut VisualTestContext) {
    settle(cx);
    let mut has_both = false;
    for _ in 0..8 {
        cx.executor().advance_clock(Duration::from_millis(50));
        settle(cx);
        has_both |= cx.update(|window, _| {
            window.try_find("Back").is_some() && window.try_find("Upload").is_some()
        });
    }
    assert!(has_both);
}

#[gpui_kit::test]
fn the_bars_share_no_button_while_they_slide(cx: &mut TestAppContext) {
    let (_dir, boards, cx) = open(cx);
    cx.simulate_accessibility_activation();
    settle(cx);
    assert!(cx.update(|window, _| window.is_a11y_active()));
    for name in ["Café corner.md", "Guest list.md"] {
        for _ in 0..2 {
            double_click(&boards, name, cx);
            watch_the_slide(cx);
            cx.simulate_keystrokes("escape escape");
            watch_the_slide(cx);
        }
    }
    for name in ["Lantern.svg", "Menu"] {
        let at = grip(&boards, name, cx);
        cx.simulate_click(at, Modifiers::default());
        watch_the_slide(cx);
        cx.simulate_keystrokes("escape");
        watch_the_slide(cx);
    }
}

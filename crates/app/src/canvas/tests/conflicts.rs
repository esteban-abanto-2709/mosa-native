use std::prelude::v1::test;

use super::*;

#[gpui_kit::test]
fn a_note_opens_after_the_changes_that_wait(cx: &mut TestAppContext) {
    let (dir, canvas, cx) = open_file("one", None, cx);
    let file = dir.path().join("Note.md");
    canvas.update_in(cx, |canvas, window, cx| {
        canvas.saver.update(cx, |saver, cx| {
            let work = move || std::fs::write(file, "corrected").unwrap();
            saver.run(work, |(), _, _| {}, window, cx);
        });
        canvas.open_note(0, None, window, cx);
        assert!(canvas.editing.is_none());
    });
    cx.run_until_parked();
    assert!(canvas.read_with(cx, |canvas, _| canvas.is_editing(0)));
    cx.simulate_keystrokes("end");
    cx.simulate_input("!");
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert!(canvas.read_with(cx, |canvas, cx| canvas.saver.read(cx).conflict().is_none()));
    assert_eq!(on_disk(&dir), "corrected!");
}

fn conflict(
    cx: &mut TestAppContext,
) -> (tempfile::TempDir, Entity<Canvas>, &mut VisualTestContext) {
    let (dir, canvas, cx) = open_file("one", None, cx);
    double_click(point(px(300.), px(60.)), cx);
    std::fs::write(dir.path().join("Note.md"), "theirs").unwrap();
    cx.simulate_input(" two");
    cx.executor()
        .advance_clock(std::time::Duration::from_secs(1));
    cx.run_until_parked();
    cx.simulate_input(" three");
    assert_eq!(on_disk(&dir), "theirs");
    (dir, canvas, cx)
}

fn after_conflict(dir: &tempfile::TempDir, canvas: &Entity<Canvas>, cx: &mut VisualTestContext) {
    cx.run_until_parked();
    let shown = canvas.read_with(cx, |canvas, cx| {
        assert!(canvas.saver.read(cx).conflict().is_none());
        canvas.cards[0].text.clone()
    });
    assert_eq!(on_disk(dir), shown);
    double_click(point(px(300.), px(60.)), cx);
    cx.simulate_input("!");
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert_eq!(on_disk(dir), format!("{shown}!"));
}

#[gpui_kit::test]
fn a_conflict_can_keep_what_was_typed(cx: &mut TestAppContext) {
    let (dir, canvas, cx) = conflict(cx);
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("keep-mine", cx);
    });
    cx.run_until_parked();
    assert_eq!(on_disk(&dir), "one two three");
    after_conflict(&dir, &canvas, cx);
}

#[gpui_kit::test]
fn a_conflict_can_use_the_file(cx: &mut TestAppContext) {
    let (dir, canvas, cx) = conflict(cx);
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("use-file", cx);
    });
    cx.run_until_parked();
    assert_eq!(on_disk(&dir), "theirs");
    after_conflict(&dir, &canvas, cx);
}

#[gpui_kit::test]
fn a_conflict_with_a_deleted_note_can_let_it_go(cx: &mut TestAppContext) {
    let (dir, canvas, cx) = conflict(cx);
    std::fs::remove_file(dir.path().join("Note.md")).unwrap();
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click("use-file", cx);
    });
    cx.run_until_parked();
    assert!(canvas.read_with(cx, |canvas, cx| canvas.saver.read(cx).conflict().is_none()));
    refresh(&canvas, Vec::new(), cx);
    assert!(canvas.read_with(cx, |canvas, _| canvas.cards.is_empty()));
}

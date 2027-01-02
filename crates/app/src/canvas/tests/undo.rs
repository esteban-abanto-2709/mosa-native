use std::prelude::v1::test;

use super::*;

#[gpui_kit::test]
fn all_the_selected_cards_go_to_the_trash(cx: &mut TestAppContext) {
    let (dir, canvas, cx) = open_three(cx);
    let before = std::fs::read(dir.path().join("board.json")).unwrap();
    cx.update(|window, cx| window.drag(point(px(20.), px(20.)), point(px(60.), px(150.)), cx));
    cx.run_until_parked();
    assert_eq!(selected(&canvas, cx), ["A.md", "B.md"]);
    assert_eq!(
        std::fs::read(dir.path().join("board.json")).unwrap(),
        before
    );

    cx.simulate_keystrokes("delete");
    cx.run_until_parked();
    let left = board::read(dir.path()).unwrap();
    assert_eq!(left.len(), 1);
    assert_eq!(left[0].name, "C.md");
    assert_eq!(board::read_trash(dir.path()).unwrap().len(), 2);
    assert!(selected(&canvas, cx).is_empty());
}

fn all_spots(canvas: &Entity<Canvas>, cx: &mut VisualTestContext) -> Vec<(f64, f64)> {
    (0..3).map(|index| spot(canvas, index, cx)).collect()
}

#[gpui_kit::test]
fn moves_and_sizes_are_undone_and_repeated(cx: &mut TestAppContext) {
    let (dir, canvas, cx) = open_three(cx);
    let mut seen = vec![(layout(&dir), all_spots(&canvas, cx))];
    let a = point(px(60.), px(60.));
    let corner = canvas.read_with(cx, |canvas, _| {
        let area = canvas.cards[2].drawn_area();
        let at = canvas.view.to_screen(Spot {
            x: area.x + area.w - 4.0,
            y: area.y + area.h - 4.0,
        });
        point(px(at.x as f32), px(at.y as f32))
    });
    cx.update(|window, cx| window.drag(corner, corner + point(px(-60.), px(30.)), cx));
    cx.run_until_parked();
    seen.push((layout(&dir), all_spots(&canvas, cx)));
    cx.simulate_click(a, Modifiers::default());
    cx.simulate_click(point(px(60.), px(160.)), Modifiers::shift());
    cx.simulate_modifiers_change(Modifiers::default());
    cx.update(|window, cx| window.drag(a, a + point(px(33.), px(-7.)), cx));
    cx.run_until_parked();
    seen.push((layout(&dir), all_spots(&canvas, cx)));
    keys("right", cx);
    seen.push((layout(&dir), all_spots(&canvas, cx)));

    for redo in ["secondary-shift-z", "secondary-y"] {
        for state in seen.iter().rev().skip(1) {
            keys("secondary-z", cx);
            assert_eq!(&(layout(&dir), all_spots(&canvas, cx)), state);
        }
        keys("secondary-z", cx);
        for state in seen.iter().skip(1) {
            keys(redo, cx);
            assert_eq!(&(layout(&dir), all_spots(&canvas, cx)), state);
        }
    }
    keys("secondary-z secondary-z secondary-z", cx);
    assert_eq!((layout(&dir), all_spots(&canvas, cx)), seen[0]);
    let size = canvas.read_with(cx, |canvas, _| {
        (canvas.cards[2].width, canvas.cards[2].height)
    });
    assert_eq!(size, (CARD_WIDTH, None));
    assert!(canvas.read_with(cx, |canvas, _| canvas.notice.is_none()));
}

#[gpui_kit::test]
fn a_new_change_after_undoing_wins(cx: &mut TestAppContext) {
    let (dir, canvas, cx) = open_three(cx);
    cx.simulate_click(point(px(60.), px(60.)), Modifiers::default());
    cx.simulate_keystrokes("right right secondary-z down");
    cx.run_until_parked();
    assert_eq!(spot(&canvas, 0, cx), (5.0, 5.0));
    assert_eq!(
        board::read(dir.path()).unwrap()[0].position,
        Some((5.0, 5.0))
    );
    keys("secondary-shift-z", cx);
    assert_eq!(spot(&canvas, 0, cx), (5.0, 5.0));
    keys("secondary-z secondary-z", cx);
    assert_eq!(spot(&canvas, 0, cx), (0.0, 0.0));
    assert!(canvas.read_with(cx, |canvas, _| canvas.notice.is_none()));
}

#[gpui_kit::test]
fn undoing_never_discards_a_change_from_outside(cx: &mut TestAppContext) {
    let (dir, canvas, cx) = open_three(cx);
    cx.simulate_click(point(px(60.), px(160.)), Modifiers::default());
    keys("right secondary-a right", cx);
    let moved = |name: &str, x| Move {
        name: name.into(),
        x,
        ..Default::default()
    };
    board::save_moves(dir.path(), &[moved("C.md", 900)]).unwrap();
    let theirs = layout(&dir);
    keys("secondary-z", cx);
    assert_eq!(layout(&dir), theirs);
    assert_eq!(
        all_spots(&canvas, cx),
        [(5.0, 0.0), (10.0, 100.0), (5.0, 200.0)]
    );
    let notice = canvas.read_with(cx, |canvas, _| canvas.notice()).unwrap();
    assert!(
        notice.contains("Couldn't undo: C.md was changed"),
        "{notice}"
    );
    keys("secondary-shift-z", cx);
    assert_eq!(layout(&dir), theirs);
}

#[gpui_kit::test]
fn the_text_of_a_note_has_its_own_history(cx: &mut TestAppContext) {
    let (dir, canvas, cx) = open_file("one", None, cx);
    cx.simulate_click(point(px(60.), px(60.)), Modifiers::default());
    keys("right", cx);
    double_click(point(px(300.), px(60.)), cx);
    cx.simulate_input("!");
    keys("secondary-z secondary-z escape", cx);
    assert_eq!(on_disk(&dir), "one");
    assert_eq!(spot(&canvas, 0, cx), (5.0, 0.0));
    keys("secondary-z", cx);
    assert_eq!(spot(&canvas, 0, cx), (0.0, 0.0));
}

#[gpui_kit::test]
fn a_note_that_grew_goes_back_to_its_height(cx: &mut TestAppContext) {
    let (dir, canvas, cx) = open_file("one", Some(100.0), cx);
    let resized = Move {
        name: "Note.md".into(),
        height: Some(Height::Fixed(100)),
        ..Default::default()
    };
    board::save_moves(dir.path(), &[resized]).unwrap();
    double_click(point(px(300.), px(60.)), cx);
    cx.simulate_input(&"\n".repeat(9));
    settle(cx);
    settle(cx);
    keys("escape", cx);
    assert_eq!(size_on_disk(&dir).1, None);
    keys("secondary-z", cx);
    assert_eq!(size_on_disk(&dir).1, Some(100.0));
    let height = canvas.read_with(cx, |canvas, _| canvas.cards[0].height);
    assert_eq!(height, Some(100.0));
}

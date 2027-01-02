use std::prelude::v1::test;

use super::*;

#[gpui_kit::test]
fn undoing_leaves_the_board_as_it_was(cx: &mut TestAppContext) {
    let (dir, boards, cx) = open(cx);
    let mut seen = vec![(layout(&dir), shown(&boards, cx))];
    let after = |cx: &mut VisualTestContext| {
        settle(cx);
        (layout(&dir), shown(&boards, cx))
    };
    drag(&boards, "Welcome.md", (40., 15.), cx);
    seen.push(after(cx));
    let corner = grip(&boards, "Guest list.md", cx) + point(px(289.), px(40.));
    cx.update(|window, cx| window.drag(corner, corner + point(px(-50.), px(0.)), cx));
    seen.push(after(cx));
    delete(&boards, "Menu", cx);
    seen.push(after(cx));
    assert!(seen.windows(2).all(|pair| pair[0].0 != pair[1].0));

    for one_by_one in [true, false] {
        if one_by_one {
            for state in seen.iter().rev().skip(1) {
                keys("secondary-z", cx);
                assert_eq!(&after(cx), state);
            }
            for state in seen.iter().skip(1) {
                keys("secondary-shift-z", cx);
                assert_eq!(&after(cx), state);
            }
        } else {
            keys("secondary-z secondary-z secondary-z", cx);
            assert_eq!(after(cx), seen[0]);
        }
    }
    assert!(dir.path().join("Menu/Drinks.md").exists());
    assert!(board::read_trash(dir.path()).unwrap().is_empty());
    assert_eq!(notice(&boards, cx), None);
}

#[gpui_kit::test]
fn several_deleted_cards_come_back_together(cx: &mut TestAppContext) {
    let (dir, boards, cx) = open(cx);
    let before = (layout(&dir), shown(&boards, cx));
    click_card(&boards, "Rain plan.md", cx);
    keys("secondary-a delete", cx);
    assert!(names(&boards, cx).is_empty());
    keys("secondary-z", cx);
    assert_eq!((layout(&dir), shown(&boards, cx)), before);
    keys("secondary-y", cx);
    assert!(names(&boards, cx).is_empty());
    assert_eq!(board::read_trash(dir.path()).unwrap().len(), 7);
}

#[gpui_kit::test]
fn a_copy_keeps_the_text_of_a_deleted_note_until_it_is_undone(cx: &mut TestAppContext) {
    let (dir, boards, cx) = open(cx);
    fs::write(dir.path().join("Twin.synced"), "Note=Welcome.md\n").unwrap();
    let look_again = |cx: &mut VisualTestContext| {
        enter(&boards, "Menu", cx);
        go_home(cx);
        settle(cx);
    };
    let read = |name: &str| fs::read_to_string(dir.path().join(name)).unwrap();
    let text = read("Welcome.md");
    look_again(cx);
    let before = names(&boards, cx);
    click_card(&boards, "Welcome.md", cx);
    for key in ["delete", "secondary-shift-z"] {
        keys(key, cx);
        assert_eq!(read("Twin.md"), text);
        assert!(!dir.path().join("Welcome.md").exists());

        keys("secondary-z", cx);
        assert_eq!(read("Welcome.md"), text);
        assert_eq!(read("Twin.synced"), "Note=Welcome.md\n");
        assert_eq!(notice(&boards, cx), None);
    }
    look_again(cx);
    assert_eq!(names(&boards, cx), before);

    click_card(&boards, "Welcome.md", cx);
    keys("delete", cx);
    look_again(cx);
    assert!(names(&boards, cx).contains(&"Twin.md".into()));
}

#[gpui_kit::test]
fn the_text_of_an_undone_note_is_in_the_trash(cx: &mut TestAppContext) {
    let (dir, boards, cx) = open(cx);
    let before = layout(&dir);
    drag_tool("Note", point(px(700.), px(620.)), cx);
    cx.simulate_input("Do not lose me");
    keys("escape", cx);
    let created = layout(&dir);
    keys("secondary-z", cx);
    assert_eq!(layout(&dir), before);
    assert!(!names(&boards, cx).contains(&"Note.md".into()));
    let trashed = board::read_trash(dir.path()).unwrap();
    assert_eq!(
        trashed[0].card.content,
        board::Content::Note("Do not lose me".into())
    );
    keys("secondary-shift-z", cx);
    assert_eq!(layout(&dir), created);
    let text = fs::read_to_string(dir.path().join("Note.md")).unwrap();
    assert_eq!(text, "Do not lose me");
    assert!(names(&boards, cx).contains(&"Note.md".into()));
}

#[gpui_kit::test]
fn a_new_board_and_its_name_are_undone_in_order(cx: &mut TestAppContext) {
    let (dir, boards, cx) = open(cx);
    let before = layout(&dir);
    drag_tool("Board", point(px(700.), px(620.)), cx);
    cx.simulate_input("Food");
    keys("enter", cx);
    drag(&boards, "food", (30., 0.), cx);
    settle(cx);
    let after = layout(&dir);
    cx.simulate_keystrokes("secondary-z secondary-z");
    settle(cx);
    assert!(dir.path().join("untitled").is_dir() && !dir.path().join("food").exists());
    keys("secondary-z", cx);
    assert_eq!(layout(&dir), before);
    assert!(!dir.path().join("untitled").exists());
    keys("secondary-y secondary-y secondary-y", cx);
    assert_eq!(layout(&dir), after);
    assert!(names(&boards, cx).contains(&"food".into()));
    enter(&boards, "food", cx);
    assert_eq!(path(&boards, cx), "food");
}

#[gpui_kit::test]
fn what_cannot_be_undone_is_told_and_the_rest_still_can(cx: &mut TestAppContext) {
    let (dir, boards, cx) = open(cx);
    let start = spot(&boards, "Menu", cx);
    drag(&boards, "Menu", (30., 0.), cx);
    click_board_name(&boards, "Menu", cx);
    click_board_name(&boards, "Menu", cx);
    wait_for_double_click(cx);
    cx.simulate_input("Food");
    keys("enter", cx);
    fs::write(dir.path().join("food/board.json"), "{").unwrap();
    keys("secondary-z", cx);
    assert!(notice(&boards, cx).unwrap().contains("damaged"));
    assert!(dir.path().join("food/Drinks.md").exists());
    keys("secondary-z", cx);
    assert_eq!(spot(&boards, "food", cx), start);
    assert_eq!(notice(&boards, cx), None);
}

#[gpui_kit::test]
fn a_card_whose_name_is_taken_comes_back_with_another(cx: &mut TestAppContext) {
    let (dir, boards, cx) = open(cx);
    let start = spot(&boards, "Welcome.md", cx);
    drag(&boards, "Welcome.md", (30., 0.), cx);
    delete(&boards, "Welcome.md", cx);
    fs::write(dir.path().join("Welcome.md"), "theirs").unwrap();
    keys("secondary-z", cx);
    let name = "Welcome (restored).md";
    assert!(notice(&boards, cx).unwrap().contains(name));
    keys("secondary-z", cx);
    assert_eq!(spot(&boards, name, cx), start);
    let text = fs::read_to_string(dir.path().join("Welcome.md")).unwrap();
    assert_eq!(text, "theirs");
}

#[gpui_kit::test]
fn a_card_restored_from_the_trash_is_not_restored_twice(cx: &mut TestAppContext) {
    let (dir, boards, cx) = open(cx);
    delete(&boards, "Menu", cx);
    click("Trash", cx);
    click(("restore", 0usize), cx);
    let restored = board::open(dir.path(), &[]).unwrap();
    assert!(!restored.lines.iter().any(|line| line.touches("Menu")));
    cx.simulate_click(point(px(1000.), px(690.)), Modifiers::default());
    keys("secondary-z", cx);
    assert!(
        notice(&boards, cx)
            .unwrap()
            .contains("no longer in the trash")
    );
    let undone = board::open(dir.path(), &[]).unwrap();
    assert_eq!(undone.cards, restored.cards);
    assert!(undone.lines.iter().any(|line| line.touches("Menu")));
    let menus = names(&boards, cx);
    assert_eq!(menus.iter().filter(|name| *name == "Menu").count(), 1);
}

#[gpui_kit::test]
fn the_history_ends_when_the_board_is_left(cx: &mut TestAppContext) {
    let (dir, boards, cx) = open(cx);
    drag(&boards, "Welcome.md", (30., 0.), cx);
    settle(cx);
    let moved = layout(&dir);
    enter(&boards, "Menu", cx);
    drag(&boards, "Drinks.md", (30., 0.), cx);
    go_home(cx);
    settle(cx);
    click_card(&boards, "Rain plan.md", cx);
    keys("secondary-z", cx);
    assert_eq!(layout(&dir), moved);
}

#[gpui_kit::test]
fn the_buttons_undo_and_redo(cx: &mut TestAppContext) {
    let (dir, boards, cx) = open(cx);
    let before = layout(&dir);
    click("undo", cx);
    assert_eq!(layout(&dir), before);
    click_board_name(&boards, "Menu", cx);
    click_board_name(&boards, "Menu", cx);
    wait_for_double_click(cx);
    cx.simulate_input("Food");
    keys("enter", cx);
    click("undo", cx);
    assert_eq!(layout(&dir), before);
    assert!(dir.path().join("Menu/Drinks.md").exists());
    click("redo", cx);
    assert!(dir.path().join("Food/Drinks.md").exists());
    click("redo", cx);
    keys("secondary-z", cx);
    assert_eq!(layout(&dir), before);
}

#[gpui_kit::test]
fn the_shortcuts_work_after_closing_the_trash(cx: &mut TestAppContext) {
    let (dir, boards, cx) = open(cx);
    let before = layout(&dir);
    for close in ["escape", "button"] {
        delete(&boards, "Menu", cx);
        click("Trash", cx);
        if close == "escape" {
            keys("escape", cx);
        } else {
            click("Trash", cx);
        }
        keys("secondary-z", cx);
        assert_eq!(layout(&dir), before, "{close}");
    }
}

#[gpui_kit::test]
fn both_redo_shortcuts_work_in_a_note(cx: &mut TestAppContext) {
    let (dir, boards, cx) = open(cx);
    cx.update(|_, cx| windows::init(None, cx));
    let read = || fs::read_to_string(dir.path().join("Welcome.md")).unwrap();
    for redo in ["secondary-shift-z", "secondary-y"] {
        enter(&boards, "Welcome.md", cx);
        let before = read();
        cx.simulate_input("#");
        keys("secondary-z escape", cx);
        assert_eq!(read(), before);
        enter(&boards, "Welcome.md", cx);
        cx.simulate_input("#");
        keys("secondary-z", cx);
        keys(redo, cx);
        keys("escape", cx);
        assert_eq!(read().matches('#').count(), before.matches('#').count() + 1);
    }
}

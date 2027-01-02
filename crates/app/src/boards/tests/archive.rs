use std::prelude::v1::test;

use super::*;

fn outside(cx: &mut VisualTestContext, file: PathBuf) {
    cx.simulate_new_path_selection(|_| Some(file));
    settle(cx);
}

fn note(boards: &Entity<Boards>, cx: &mut VisualTestContext) -> Option<SharedString> {
    boards.read_with(cx, |boards, _| boards.exporting.note())
}

fn wait(cx: &mut VisualTestContext) {
    cx.executor().advance_clock(Duration::from_millis(100));
    settle(cx);
}

#[gpui_kit::test]
fn a_board_is_exported_with_what_was_chosen(cx: &mut TestAppContext) {
    let (dir, boards, cx) = open(cx);
    let out = tempfile::tempdir().unwrap();
    enter(&boards, "Menu", cx);
    click("export", cx);
    click("export-zip", cx);
    click("zip-comments", cx);
    click("ok", cx);
    let inside = dir.path().join("menu.zip");
    outside(cx, inside.clone());
    assert!(notice(&boards, cx).unwrap().contains("outside"));
    assert!(!inside.exists());

    for (name, board, is_whole) in [("one", "Menu", false), ("two", "", true)] {
        click("export", cx);
        click("export-zip", cx);
        if is_whole {
            click("zip-project", cx);
        }
        click("ok", cx);
        outside(cx, out.path().join(name));
        wait(cx);
        assert_eq!(note(&boards, cx).unwrap(), "ZIP saved");
        let (zip, folder) = (
            out.path().join(name.to_owned() + ".zip"),
            out.path().join(name),
        );
        fs::create_dir(&folder).unwrap();
        board::open_zip(&zip, &folder).unwrap();
        let drinks = folder.join("Menu/Drinks.md");
        assert_eq!(drinks.is_file(), is_whole, "{board}");
        assert!(is_whole || folder.join("Drinks.md").is_file());
    }
}

#[gpui_kit::test]
fn cancelling_exports_nothing(cx: &mut TestAppContext) {
    let (_dir, boards, cx) = open(cx);
    click("export", cx);
    click("export-zip", cx);
    assert!(cx.update(|window, _| window.try_find("zip-board").is_none()));
    click("cancel", cx);
    assert!(!cx.did_prompt_for_new_path());
    click("export", cx);
    click("export-zip", cx);
    click("ok", cx);
    cx.simulate_new_path_selection(|_| None);
    settle(cx);
    assert_eq!(note(&boards, cx), None);
    assert!(!boards.read_with(cx, |boards, _| boards.exporting.is_busy()));
}

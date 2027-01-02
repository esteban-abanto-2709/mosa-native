use std::prelude::v1::test;

use gpui_kit::{KeyUpEvent, Keystroke};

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

fn zipped(board: &[String], out: &TempDir) -> PathBuf {
    let example = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/Lantern Trail");
    let export = board::Export {
        path: board.to_vec(),
        has_tags: true,
        has_comments: true,
    };
    let zip = out.path().join("shared.zip");
    board::export_zip(&example, &export, &zip).unwrap();
    zip
}

#[gpui_kit::test]
fn a_zip_is_imported_from_the_menu_and_undone_at_once(cx: &mut TestAppContext) {
    let (dir, boards, cx) = open(cx);
    let out = tempfile::tempdir().unwrap();
    let zip = zipped(&["Characters".into()], &out);
    let before = shown(&boards, cx);
    for (chosen, folder) in [(&zip, "characters"), (&zip, "characters-2")] {
        click("export", cx);
        click("import-zip", cx);
        let chosen = chosen.clone();
        cx.simulate_path_prompt_response(|_| Some(vec![chosen]));
        settle(cx);
        assert_eq!(selected(&boards, cx)[0], [folder]);
        assert!(dir.path().join(folder).join("Heroes.md").is_file());
        assert!(!boards.read_with(cx, |boards, _| boards.exporting.is_busy()));
    }
    cx.simulate_keystrokes("secondary-z secondary-z");
    settle(cx);
    assert_eq!(shown(&boards, cx), before);
    assert!(!dir.path().join("characters").exists());
    cx.simulate_keystrokes("secondary-y");
    settle(cx);
    assert!(dir.path().join("characters/Heroes.md").is_file());

    fs::write(&zip, "damaged").unwrap();
    click("export", cx);
    click("import-zip", cx);
    cx.simulate_path_prompt_response(|_| Some(vec![zip]));
    settle(cx);
    assert!(
        notice(&boards, cx)
            .unwrap()
            .contains("could not be imported")
    );
}

#[gpui_kit::test]
fn a_dropped_zip_asks_what_to_do(cx: &mut TestAppContext) {
    let (dir, boards, cx) = open(cx);
    let out = tempfile::tempdir().unwrap();
    let zip = zipped(&["Characters".into()], &out);
    let other = out.path().join("other.zip");
    fs::write(&other, "not from here").unwrap();
    let drop = |files: Vec<PathBuf>, cx: &mut VisualTestContext| {
        boards.update_in(cx, |boards, window, cx| {
            let Page::Board(canvas) = &boards.page else {
                panic!("no board");
            };
            canvas.update(cx, |canvas, cx| {
                canvas.add_files(files, canvas.center(), window, cx)
            });
        });
        settle(cx);
    };
    drop(vec![other], cx);
    assert!(dir.path().join("other.zip").is_file());
    assert!(cx.update(|window, cx| !window.has_active_dialog(cx)));
    for (button, file, folder) in [
        ("cancel", false, false),
        ("keep-zip", true, false),
        ("import-board", true, true),
    ] {
        drop(vec![zip.clone()], cx);
        click(button, cx);
        assert!(cx.update(|window, cx| !window.has_active_dialog(cx)));
        assert_eq!(dir.path().join("shared.zip").is_file(), file);
        assert_eq!(dir.path().join("characters").is_dir(), folder);
    }
    drop(vec![zip], cx);
    cx.simulate_keystrokes("enter");
    cx.simulate_event(KeyUpEvent {
        keystroke: Keystroke::parse("enter").unwrap(),
    });
    settle(cx);
    assert!(dir.path().join("characters-2").is_dir());
}

use std::prelude::v1::test;

use super::*;

fn arrive_late(
    dir: &TempDir,
    boards: &Entity<Boards>,
    between: impl FnOnce(&mut VisualTestContext),
    cx: &mut VisualTestContext,
) {
    let visit = boards.read_with(cx, |boards, cx| Visit {
        level: Level::home(),
        folder: dir.path().into(),
        settled: boards.saver.read(cx).settled(dir.path()),
    });
    let contents = board::open(dir.path(), &[]);
    between(cx);
    boards.update_in(cx, |boards, window, cx| {
        boards.arrive(visit, contents, window, cx);
    });
}

#[gpui_kit::test]
fn an_older_read_never_moves_a_card_back(cx: &mut TestAppContext) {
    let (dir, boards, cx) = open(cx);
    let before = spot(&boards, "Welcome.md", cx);
    let moved = |times: f64| (before.0 + 30.0 * times, before.1);
    let move_card = |cx: &mut VisualTestContext| {
        drag(&boards, "Welcome.md", (30., 0.), cx);
    };

    arrive_late(&dir, &boards, move_card, cx);
    assert_eq!(spot(&boards, "Welcome.md", cx), moved(1.0));

    let move_and_save = |cx: &mut VisualTestContext| {
        move_card(cx);
        settle(cx);
    };
    settle(cx);
    arrive_late(&dir, &boards, move_and_save, cx);
    assert_eq!(spot(&boards, "Welcome.md", cx), moved(2.0));

    move_card(cx);
    arrive_late(&dir, &boards, settle, cx);
    assert_eq!(spot(&boards, "Welcome.md", cx), moved(3.0));
}

#[gpui_kit::test]
fn coming_back_shows_what_changed_on_disk(cx: &mut TestAppContext) {
    let (dir, boards, cx) = open(cx);
    fs::write(dir.path().join("Loose.md"), "").unwrap();
    enter(&boards, "Menu", cx);
    write_position(dir.path(), "Welcome.md", 700);
    fs::remove_file(dir.path().join("Rain plan.md")).unwrap();
    go_home(cx);
    let view = shown(&boards, cx).0;
    settle(cx);

    assert_eq!(spot(&boards, "Welcome.md", cx), (700.0, 0.0));
    let names = names(&boards, cx);
    assert!(names.contains(&"Loose.md".into()) && !names.contains(&"Rain plan.md".into()));
    assert_eq!(shown(&boards, cx).0, view);

    let loose = spot(&boards, "Loose.md", cx);
    cx.simulate_event(ScrollEvent {
        position: point(px(300.), px(300.)),
        delta: ScrollDelta::Pixels(point(px(-90.), px(-30.))),
        ..Default::default()
    });
    enter(&boards, "Menu", cx);
    go_home(cx);
    settle(cx);
    assert_eq!(spot(&boards, "Loose.md", cx), loose);
}

fn is_looking(boards: &Entity<Boards>, cx: &mut VisualTestContext) -> bool {
    boards.read_with(cx, |boards, _| boards.is_looking)
}

#[gpui_kit::test]
fn a_layout_caught_half_written_is_read_again(cx: &mut TestAppContext) {
    let (dir, boards, cx) = open(cx);
    let layout = dir.path().join("board.json");
    write_position(dir.path(), "Welcome.md", 700);
    let whole = fs::read_to_string(&layout).unwrap();
    fs::write(&layout, &whole[..whole.len() / 2]).unwrap();
    look(&boards, cx);
    cx.executor().advance_clock(PAUSE + READ_AGAIN);
    cx.run_until_parked();
    assert_eq!(trouble(&boards, cx), None);

    fs::write(&layout, whole).unwrap();
    cx.executor().advance_clock(READ_AGAIN);
    cx.run_until_parked();
    assert_eq!(spot(&boards, "Welcome.md", cx), (700.0, 0.0));
    assert_eq!(trouble(&boards, cx), None);
    assert!(!is_looking(&boards, cx));
}

#[gpui_kit::test]
fn a_board_damaged_from_the_start_opens_when_it_is_fixed(cx: &mut TestAppContext) {
    let (dir, boards, cx) = open(cx);
    let layout = dir.path().join("Menu/board.json");
    fs::write(&layout, "{").unwrap();
    enter(&boards, "Menu", cx);
    wait(cx);
    assert!(problem(&boards, cx).unwrap().contains("damaged"));
    fs::write(&layout, "{}").unwrap();
    wait(cx);
    assert_eq!(names(&boards, cx), ["Drinks.md"]);
    assert!(!is_looking(&boards, cx));
}

#[gpui_kit::test]
fn what_changed_while_editing_is_shown_on_leaving(cx: &mut TestAppContext) {
    let (dir, boards, cx) = open(cx);
    enter(&boards, "Rain plan.md", cx);
    write_position(dir.path(), "Rain plan.md", 900);
    write_position(dir.path(), "Welcome.md", 700);
    let before = spot(&boards, "Rain plan.md", cx);
    look(&boards, cx);
    wait(cx);
    assert_eq!(spot(&boards, "Rain plan.md", cx), before);
    assert_eq!(spot(&boards, "Welcome.md", cx), (700.0, 0.0));

    cx.simulate_keystrokes("escape");
    wait(cx);
    assert_eq!(spot(&boards, "Rain plan.md", cx), (900.0, 0.0));
    assert!(!is_looking(&boards, cx));
}

#[gpui_kit::test]
fn a_change_that_arrives_during_a_save_is_not_lost(cx: &mut TestAppContext) {
    let (dir, boards, cx) = open(cx);
    settle(cx);
    let before = spot(&boards, "Rain plan.md", cx);
    write_position(dir.path(), "Welcome.md", 700);
    let move_card = |cx: &mut VisualTestContext| {
        drag(&boards, "Rain plan.md", (30., 0.), cx);
    };
    arrive_late(&dir, &boards, move_card, cx);
    wait(cx);
    assert_eq!(spot(&boards, "Welcome.md", cx), (700.0, 0.0));
    assert_eq!(
        spot(&boards, "Rain plan.md", cx),
        (before.0 + 30.0, before.1)
    );
}

#[gpui_kit::test]
fn a_change_made_while_a_board_opens_is_not_lost(cx: &mut TestAppContext) {
    let (dir, boards, cx) = open(cx);
    enter(&boards, "Menu", cx);
    fs::write(dir.path().join("Menu/New.md"), "").unwrap();
    assert_eq!(names(&boards, cx).len(), 1);
    wait(cx);
    assert_eq!(names(&boards, cx).len(), 2);
}

#[gpui_kit::test]
fn an_open_board_that_disappears_is_told_and_comes_back(cx: &mut TestAppContext) {
    let (dir, boards, cx) = open(cx);
    enter(&boards, "Menu", cx);
    let (from, to) = (dir.path().join("Menu"), dir.path().join("Food"));
    fs::rename(&from, &to).unwrap();
    look(&boards, cx);
    wait(cx);
    assert!(problem(&boards, cx).unwrap().contains("is gone"));
    assert!(!is_looking(&boards, cx));
    fs::rename(&to, &from).unwrap();
    look(&boards, cx);
    wait(cx);
    assert_eq!(names(&boards, cx), ["Drinks.md"]);
}

#[gpui_kit::test]
fn what_another_program_does_shows_up_on_its_own(cx: &mut TestAppContext) {
    let (dir, boards, cx) = open(cx);
    cx.executor().allow_parking();
    let root = dir.path().join("Menu");
    boards.update_in(cx, |boards, window, cx| {
        boards.root = root.clone();
        boards.go(Vec::new(), window, cx);
        boards.watch(window, cx);
    });
    until("the board opens", cx, |cx| {
        names(&boards, cx) == ["Drinks.md"]
    });

    fs::write(root.join("New.md"), "").unwrap();
    until("a new note", cx, |cx| names(&boards, cx).len() == 2);
    write_position(&root, "New.md", 700);
    until("a move", cx, |cx| {
        spot(&boards, "New.md", cx) == (700.0, 0.0)
    });

    let away = dir.path().join("Food");
    for _ in 0..2 {
        fs::rename(&root, &away).unwrap();
        until("the project is gone", cx, |cx| {
            problem(&boards, cx).is_some()
        });
        fs::rename(&away, &root).unwrap();
        until("the project is back", cx, |cx| {
            problem(&boards, cx).is_none()
        });
        fs::write(root.join("Last.md"), "").unwrap();
        until("a later note", cx, |cx| names(&boards, cx).len() == 3);
        fs::remove_file(root.join("Last.md")).unwrap();
        until("it is deleted", cx, |cx| names(&boards, cx).len() == 2);
    }
}

#[gpui_kit::test]
fn quitting_saves_what_was_just_typed_in_every_window(cx: &mut TestAppContext) {
    let (one, boards, cx) = open(cx);
    enter(&boards, "Welcome.md", cx);
    cx.simulate_input("last words");
    let (two, boards, cx) = open(cx);
    enter(&boards, "Rain plan.md", cx);
    cx.simulate_input("more words");
    let read = |dir: &TempDir, name| fs::read_to_string(dir.path().join(name)).unwrap();
    assert!(!read(&one, "Welcome.md").contains("last words"));
    assert!(!read(&two, "Rain plan.md").contains("more words"));

    cx.quit();
    assert!(read(&one, "Welcome.md").contains("last words"));
    assert!(read(&two, "Rain plan.md").contains("more words"));
}

#[gpui_kit::test]
fn quitting_saves_nothing_after_closing_without_saving(cx: &mut TestAppContext) {
    let (dir, boards, cx) = open(cx);
    enter(&boards, "Welcome.md", cx);
    fs::write(dir.path().join("Welcome.md"), "theirs").unwrap();
    cx.simulate_input("mine");
    assert!(!cx.simulate_close());
    cx.run_until_parked();
    cx.simulate_prompt_answer("Close without saving");
    cx.run_until_parked();
    assert!(cx.windows().is_empty());
    let count = || fs::read_dir(dir.path()).unwrap().count();
    let before = count();

    cx.quit();
    let text = fs::read_to_string(dir.path().join("Welcome.md")).unwrap();
    assert_eq!((&*text, count()), ("theirs", before));
}

use std::prelude::v1::test;

use super::*;

fn found(boards: &Entity<Boards>, cx: &mut VisualTestContext) -> Vec<String> {
    settle(cx);
    boards.read_with(cx, |boards, cx| {
        let search = boards.search.as_ref().unwrap().read(cx);
        search.labels()
    })
}

#[gpui_kit::test]
fn a_search_opens_the_board_of_the_result(cx: &mut TestAppContext) {
    let (_dir, boards, cx) = open(cx);
    keys("secondary-k", cx);
    assert!(is_searching(&boards, cx));
    cx.simulate_input("PINATA");
    assert_eq!(found(&boards, cx), ["Piñata"]);
    keys("escape", cx);
    assert!(!is_searching(&boards, cx));

    keys("secondary-k", cx);
    cx.simulate_input("lemonade");
    assert_eq!(found(&boards, cx), ["Drinks"]);
    keys("enter", cx);
    assert_eq!(path(&boards, cx), "Menu");
    assert!(!is_searching(&boards, cx));

    keys("secondary-k", cx);
    cx.simulate_input("nothing like this");
    assert!(found(&boards, cx).is_empty());
    keys("enter", cx);
    assert!(is_searching(&boards, cx));
}

#[gpui_kit::test]
fn results_are_chosen_with_the_arrows(cx: &mut TestAppContext) {
    let (dir, boards, cx) = open(cx);
    for name in 1..=9 {
        fs::create_dir(dir.path().join(format!("Zebra {name}"))).unwrap();
    }
    keys("secondary-k", cx);
    cx.simulate_input("zebra");
    assert_eq!(found(&boards, cx).len(), 5);
    keys("up down down down down down enter", cx);
    assert_eq!(found(&boards, cx).len(), 9);
    keys("down down down down down up enter", cx);
    assert_eq!(path(&boards, cx), "Zebra 8");
}

#[gpui_kit::test]
fn enter_waits_for_the_results(cx: &mut TestAppContext) {
    let (_dir, boards, cx) = open(cx);
    boards.update_in(cx, |boards, window, cx| boards.open_search(window, cx));
    let search = boards.read_with(cx, |boards, _| boards.search.clone().unwrap());
    cx.update(|window, cx| {
        search.update(cx, |search, cx| {
            search.type_and_enter("lemonade", window, cx)
        });
    });
    settle(cx);
    assert_eq!(path(&boards, cx), "Menu");
}

#[gpui_kit::test]
fn the_search_button_opens_and_closes(cx: &mut TestAppContext) {
    let (_dir, boards, cx) = open(cx);
    click("search", cx);
    assert!(is_searching(&boards, cx));
    click("search", cx);
    assert!(!is_searching(&boards, cx));
    click("search", cx);
    cx.simulate_click(point(px(400.), px(500.)), Modifiers::default());
    assert!(!is_searching(&boards, cx));
}

#[gpui_kit::test]
fn searching_while_writing_saves_the_note(cx: &mut TestAppContext) {
    let (dir, boards, cx) = open(cx);
    double_click(&boards, "Rain plan.md", cx);
    cx.simulate_input("umbrellas");
    keys("secondary-k", cx);
    assert!(!is_editing(&boards, cx) && is_searching(&boards, cx));
    let saved = fs::read_to_string(dir.path().join("Rain plan.md")).unwrap();
    assert!(saved.contains("umbrellas"));
}

#[gpui_kit::test]
fn what_was_just_written_on_disk_is_found(cx: &mut TestAppContext) {
    let (dir, boards, cx) = open(cx);
    cx.executor().allow_parking();
    boards.update_in(cx, |boards, window, cx| boards.watch(window, cx));
    settle(cx);
    keys("secondary-k", cx);
    cx.simulate_input("accordion");
    assert!(found(&boards, cx).is_empty());
    until("the search sees the new note", cx, |cx| {
        fs::write(dir.path().join("Menu/Music.md"), "An accordion").unwrap();
        found(&boards, cx) == ["Music"]
    });
}

fn off_center(boards: &Entity<Boards>, cx: &mut VisualTestContext) -> f64 {
    boards.read_with(cx, |boards, cx| match &boards.page {
        Page::Board(canvas) => canvas.read(cx).off_center(),
        Page::Problem(problem) => panic!("{problem}"),
    })
}

#[gpui_kit::test]
fn the_chosen_result_is_selected_and_in_view(cx: &mut TestAppContext) {
    let (_dir, boards, cx) = open(cx);
    search_and_enter("lemonade", cx);
    assert_eq!(path(&boards, cx), "Menu");
    assert_eq!(selected(&boards, cx), only("Drinks.md"));
    assert!(off_center(&boards, cx) < 1.0);

    for (typed, card) in [
        ("pinata", "Piñata.md"),
        ("number 12", "Guest list.md"),
        ("paper lantern", "Lantern.svg"),
    ] {
        scroll(point(px(300.), px(300.)), -4000., false, cx);
        search_and_enter(typed, cx);
        assert_eq!(path(&boards, cx), "");
        assert_eq!(selected(&boards, cx), only(card));
        assert!(off_center(&boards, cx) < 1.0, "{card}");
    }
    let before = spot(&boards, "Lantern.svg", cx);
    keys("right", cx);
    assert_ne!(spot(&boards, "Lantern.svg", cx), before);

    search_and_enter("same table", cx);
    assert_eq!(
        selected(&boards, cx),
        [vec![], vec![], vec!["line-2".to_string()]]
    );
    assert!(off_center(&boards, cx) < 1.0);
}

#[gpui_kit::test]
fn a_folded_column_opens_for_the_result_and_folds_on_undo(cx: &mut TestAppContext) {
    let (dir, boards, cx) = open(cx);
    let menu = dir.path().join("Menu");
    let column = r#"{"columns": [{"id": "c", "title": "Cold ones", "x": 4000, "y": 3000,
        "collapsed": true, "cards": ["Long.md", "Drinks.md"]}]}"#;
    fs::write(menu.join("board.json"), column).unwrap();
    fs::write(menu.join("Long.md"), "Line\n".repeat(40)).unwrap();
    let is_folded = || board::open(&menu, &[]).unwrap().columns[0].is_collapsed;

    search_and_enter("cold ones", cx);
    assert_eq!(
        selected(&boards, cx),
        [vec![], vec!["c".to_string()], vec![]]
    );
    assert!(off_center(&boards, cx) < 1.0 && is_folded());

    search_and_enter("lemonade", cx);
    assert_eq!(selected(&boards, cx), only("Drinks.md"));
    assert!(off_center(&boards, cx) < 1.0);
    assert!(!is_folded());
    keys("secondary-z", cx);
    assert!(is_folded());
}

#[gpui_kit::test]
fn an_unsorted_card_is_reached_in_the_tray(cx: &mut TestAppContext) {
    let (dir, boards, cx) = open(cx);
    for index in 10..40 {
        fs::write(dir.path().join(format!("New {index}.md")), "Text").unwrap();
    }
    fs::write(dir.path().join("New 39.md"), "An accordion").unwrap();
    let (view, _) = shown(&boards, cx);
    search_and_enter("accordion", cx);
    assert_eq!(selected(&boards, cx), only("New 39.md"));
    assert_eq!(shown(&boards, cx).0, view);
    let is_seen = cx.update(|window, _| {
        let panel = window.find("unsorted-panel").bounds();
        let card = window.find("unsorted-New 39.md").bounds();
        panel.top() <= card.top() && card.bottom() <= panel.bottom()
    });
    assert!(is_seen);
}

#[gpui_kit::test]
fn a_card_written_after_the_board_was_open_is_reached(cx: &mut TestAppContext) {
    let (dir, boards, cx) = open(cx);
    fs::write(dir.path().join("Music.md"), "An accordion").unwrap();
    write_position(dir.path(), "Music.md", 2000);
    search_and_enter("accordion", cx);
    assert_eq!(selected(&boards, cx), only("Music.md"));
    assert!(off_center(&boards, cx) < 1.0);

    keys("secondary-k", cx);
    cx.simulate_input("accordion");
    settle(cx);
    fs::remove_file(dir.path().join("Music.md")).unwrap();
    look(&boards, cx);
    wait(cx);
    keys("enter", cx);
    assert!(notice(&boards, cx).unwrap().contains("no longer"));
}

fn places(boards: &Entity<Boards>, cx: &mut VisualTestContext) -> Vec<String> {
    settle(cx);
    boards.read_with(cx, |boards, cx| {
        boards.search.as_ref().unwrap().read(cx).places()
    })
}

#[gpui_kit::test]
fn recent_boards_are_listed_and_remembered(cx: &mut TestAppContext) {
    let (dir, boards, cx) = open(cx);
    let data = tempfile::tempdir().unwrap();
    let file = data.path().join(viewed::FILE);
    fs::create_dir(dir.path().join("Music")).unwrap();
    boards.update(cx, |boards, cx| boards.remember(file.clone(), cx));
    look(&boards, cx);
    wait(cx);
    keys("secondary-k", cx);
    assert!(places(&boards, cx).is_empty());
    keys("escape", cx);

    search_and_enter("music", cx);
    go_home(cx);
    enter(&boards, "Menu", cx);
    keys("secondary-k", cx);
    assert_eq!(places(&boards, cx), ["Menu", "Music"]);
    keys("down enter", cx);
    assert_eq!(path(&boards, cx), "Music");
    let music = vec!["Music".to_string()];
    assert_eq!(viewed::read(&file, dir.path())[0], music);

    go_home(cx);
    fs::remove_dir(dir.path().join("Music")).unwrap();
    keys("secondary-k", cx);
    assert_eq!(places(&boards, cx), ["Menu"]);
}

#[gpui_kit::test]
fn results_are_sorted_as_asked(cx: &mut TestAppContext) {
    let (dir, boards, cx) = open(cx);
    let hour = Duration::from_secs(3600);
    for (index, (board, count)) in [("Old", 2), ("Many", 3), ("New", 1)].iter().enumerate() {
        let folder = dir.path().join(board);
        fs::create_dir(&folder).unwrap();
        for number in 0..*count {
            let path = folder.join(format!("{number}.md"));
            fs::write(&path, "zebra").unwrap();
            let file = fs::File::options().write(true).open(path).unwrap();
            let time = std::time::SystemTime::now() + hour * index as u32;
            file.set_modified(time).unwrap();
        }
    }
    let order = |boards: &Entity<Boards>, cx: &mut VisualTestContext| {
        let mut places = places(boards, cx);
        places.dedup();
        places
    };
    boards.update_in(cx, |boards, window, cx| {
        boards.go(vec!["Old".into()], window, cx)
    });
    settle(cx);
    keys("secondary-k", cx);
    cx.simulate_input("zebra");
    assert_eq!(order(&boards, cx), ["Old", "Many", "New"]);
    for (label, expected) in [
        ("Last modified", ["New", "Many", "Old"]),
        ("Relevance", ["Many", "Old", "New"]),
        ("Last viewed", ["Old", "Many", "New"]),
    ] {
        click("order", cx);
        click(label, cx);
        assert_eq!(order(&boards, cx), expected, "{label}");
    }
    click("order", cx);
    keys("escape", cx);
    assert!(is_searching(&boards, cx));
    keys("escape", cx);
    assert!(!is_searching(&boards, cx));
}

#[gpui_kit::test]
fn a_renamed_board_is_still_recent(cx: &mut TestAppContext) {
    let (dir, boards, cx) = open(cx);
    fs::create_dir(dir.path().join("Menu/Wine")).unwrap();
    for path in [vec!["Menu"], vec!["Menu", "Wine"], vec![]] {
        let path = path.into_iter().map(String::from).collect();
        boards.update_in(cx, |boards, window, cx| boards.go(path, window, cx));
        settle(cx);
    }
    fs::rename(dir.path().join("Menu"), dir.path().join("Food")).unwrap();
    let [before, after] = ["Menu", "Food"].map(|name| dir.path().join(name));
    let renamed = RenamedBoard { before, after };
    boards.update(cx, |boards, cx| boards.follow(&renamed, cx));
    keys("secondary-k", cx);
    assert_eq!(places(&boards, cx), ["Food/Wine", "Food"]);
}

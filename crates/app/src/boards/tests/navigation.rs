use std::prelude::v1::test;

use super::*;

#[gpui_kit::test]
fn a_board_opens_and_home_is_as_it_was_left(cx: &mut TestAppContext) {
    let (_dir, boards, cx) = open(cx);
    let at = point(px(300.), px(300.));
    for control in [true, false] {
        cx.simulate_event(ScrollEvent {
            position: at,
            delta: ScrollDelta::Pixels(point(px(15.), px(-40.))),
            modifiers: Modifiers {
                control,
                ..Default::default()
            },
            ..Default::default()
        });
    }
    let left = shown(&boards, cx);
    assert_ne!(left.0.zoom, 1.0);

    enter(&boards, "Menu", cx);
    assert_eq!(path(&boards, cx), "Menu");
    assert_eq!(names(&boards, cx), ["Drinks.md"]);

    go_home(cx);
    assert_eq!(path(&boards, cx), "");
    assert_eq!(shown(&boards, cx), left);
    settle(cx);
    assert_eq!(shown(&boards, cx), left);
}

#[gpui_kit::test]
fn a_move_survives_leaving_at_once(cx: &mut TestAppContext) {
    let (dir, boards, cx) = open(cx);
    let before = spot(&boards, "Welcome.md", cx);
    let moved = (before.0 + 50.0, before.1 + 50.0);
    for _ in 0..5 {
        drag(&boards, "Welcome.md", (12., 8.), cx);
    }
    double_click(&boards, "Menu", cx);
    for _ in 0..3 {
        settle(cx);
        go_home(cx);
        assert_eq!(spot(&boards, "Welcome.md", cx), moved);
        settle(cx);
        assert_eq!(spot(&boards, "Welcome.md", cx), moved);
        double_click(&boards, "Menu", cx);
    }
    assert_eq!(board::read(dir.path()).unwrap()[0].position, Some(moved));
}

#[gpui_kit::test]
fn typing_is_saved_in_its_own_board(cx: &mut TestAppContext) {
    let (dir, boards, cx) = open(cx);
    let menu = dir.path().join("Menu");
    fs::write(menu.join("Welcome.md"), "inner").unwrap();
    write_position(&menu, "Welcome.md", 400);
    let outer = fs::read_to_string(dir.path().join("Welcome.md")).unwrap();
    enter(&boards, "Menu", cx);
    enter(&boards, "Welcome.md", cx);
    cx.simulate_input("new ");
    go_home(cx);
    enter(&boards, "Welcome.md", cx);
    cx.simulate_input("more ");
    assert!(!cx.simulate_close());
    cx.run_until_parked();

    let read = |folder: &Path| fs::read_to_string(folder.join("Welcome.md")).unwrap();
    let (typed_inside, typed_outside) = (read(&menu), read(dir.path()));
    assert!(typed_inside.contains("new ") && !typed_inside.contains("more "));
    assert!(typed_outside.contains("more ") && !typed_outside.contains("new "));
    assert_eq!(typed_inside.replace("new ", ""), "inner");
    assert_eq!(
        typed_outside.replace("more ", ""),
        outer.replace("\r\n", "\n")
    );
    assert!(cx.windows().is_empty());
}

#[gpui_kit::test]
fn the_path_goes_back_to_any_level(cx: &mut TestAppContext) {
    let (dir, boards, cx) = open(cx);
    let deep = dir.path().join("Menu/Música y luces/Año 1");
    fs::create_dir_all(&deep).unwrap();
    fs::write(deep.join("Last.md"), "").unwrap();
    write_position(&dir.path().join("Menu"), "Música y luces", 400);
    write_position(&dir.path().join("Menu/Música y luces"), "Año 1", 0);
    enter(&boards, "Menu", cx);
    enter(&boards, "Música y luces", cx);
    enter(&boards, "Año 1", cx);
    assert_eq!(path(&boards, cx), "Menu/Música y luces/Año 1");
    assert_eq!(names(&boards, cx), ["Last.md"]);

    click_path(120., cx);
    assert_eq!(path(&boards, cx), "Menu");
    go_home(cx);
    assert_eq!(path(&boards, cx), "");
}

#[gpui_kit::test]
fn a_missing_board_offers_the_way_back(cx: &mut TestAppContext) {
    let (dir, boards, cx) = open(cx);
    fs::remove_dir_all(dir.path().join("Menu")).unwrap();
    enter(&boards, "Menu", cx);
    assert_eq!(path(&boards, cx), "Menu");
    assert!(problem(&boards, cx).unwrap().contains("is gone"));

    cx.update(|window, cx| window.click("go-back", cx));
    settle(cx);
    assert_eq!(path(&boards, cx), "");
    assert!(!names(&boards, cx).contains(&"Menu".into()));
}

#[gpui_kit::test]
fn a_visited_board_can_disappear_or_be_damaged(cx: &mut TestAppContext) {
    let (dir, boards, cx) = open(cx);
    let layout = dir.path().join("Menu/board.json");
    enter(&boards, "Menu", cx);
    go_home(cx);
    fs::write(&layout, "{").unwrap();
    enter(&boards, "Menu", cx);
    assert_eq!(trouble(&boards, cx), None);
    wait(cx);
    assert!(trouble(&boards, cx).unwrap().contains("damaged"));
    assert_eq!(names(&boards, cx), ["Drinks.md"]);

    fs::write(&layout, "{}").unwrap();
    wait(cx);
    assert_eq!(trouble(&boards, cx), None);

    go_home(cx);
    fs::remove_dir_all(dir.path().join("Menu")).unwrap();
    double_click(&boards, "Menu", cx);
    settle(cx);
    assert!(problem(&boards, cx).unwrap().contains("is gone"));
}

#[gpui_kit::test]
fn opening_another_project_loses_nothing(cx: &mut TestAppContext) {
    let (dir, boards, cx) = open(cx);
    cx.update(|_, cx| windows::init(None, cx));
    let before = spot(&boards, "Rain plan.md", cx);
    drag(&boards, "Rain plan.md", (40., 0.), cx);
    enter(&boards, "Welcome.md", cx);
    cx.simulate_input("new ");
    cx.simulate_keystrokes(windows::OPEN_ANOTHER_KEY);
    settle(cx);
    assert_eq!(cx.windows().len(), 2);
    cx.simulate_input("more ");
    assert!(!cx.simulate_close());
    cx.run_until_parked();

    assert_eq!(cx.windows().len(), 1);
    let text = fs::read_to_string(dir.path().join("Welcome.md")).unwrap();
    assert!(text.contains("new more "));
    let cards = board::read(dir.path()).unwrap();
    let moved = cards.iter().find(|card| card.name == "Rain plan.md");
    assert_eq!(moved.unwrap().position, Some((before.0 + 40., before.1)));
}

#[gpui_kit::test]
fn the_folder_button_opens_another_project(cx: &mut TestAppContext) {
    let (_dir, _, cx) = open(cx);
    cx.update(|_, cx| windows::init(None, cx));
    cx.update(|window, cx| window.click("open-another", cx));
    settle(cx);
    assert_eq!(cx.windows().len(), 2);
}

#[gpui_kit::test]
fn a_link_to_a_board_opens_it(cx: &mut TestAppContext) {
    let (_dir, boards, cx) = open(cx);
    let shown = |boards: &Entity<Boards>, cx: &mut VisualTestContext| {
        boards.read_with(cx, |boards, _| match &boards.page {
            Page::Board(canvas) => canvas.clone(),
            Page::Problem(_) => panic!("no board"),
        })
    };
    let follow = |href: &str, cx: &mut VisualTestContext| {
        let path = board::linked_board(&[], href).unwrap();
        shown(&boards, cx).update(cx, |_, cx| cx.emit(FollowLink(path)));
        settle(cx);
    };
    follow("./Gone", cx);
    assert_eq!(path(&boards, cx), "");
    let notice = shown(&boards, cx).read_with(cx, |canvas, _| canvas.notice());
    assert!(notice.is_some());
    follow("./Menu", cx);
    assert_eq!(path(&boards, cx), "Menu");
}

#[gpui_kit::test]
fn a_renamed_board_keeps_what_was_open_inside(cx: &mut TestAppContext) {
    let (dir, boards, cx) = open(cx);
    enter(&boards, "Menu", cx);
    let drinks = spot(&boards, "Drinks.md", cx);
    go_home(cx);
    settle(cx);

    click_board_name(&boards, "Menu", cx);
    wait_for_double_click(cx);
    cx.simulate_input("ignored");
    settle(cx);
    assert!(dir.path().join("Menu").exists());

    click_board_name(&boards, "Menu", cx);
    wait_for_double_click(cx);
    cx.simulate_input("Food");
    cx.simulate_click(point(px(1000.), px(690.)), Modifiers::default());
    settle(cx);
    drag(&boards, "food", (20., 0.), cx);
    settle(cx);
    assert!(names(&boards, cx).contains(&"food".into()));
    assert!(dir.path().join("food/Drinks.md").exists());

    enter(&boards, "food", cx);
    drag(&boards, "Drinks.md", (30., 10.), cx);
    enter(&boards, "Drinks.md", cx);
    cx.simulate_input("cold ");
    go_home(cx);
    settle(cx);
    let inside = dir.path().join("food");
    assert_eq!(
        board::read(&inside).unwrap()[0].position,
        Some((drinks.0 + 30., drinks.1 + 10.))
    );
    let text = fs::read_to_string(inside.join("Drinks.md")).unwrap();
    assert!(text.contains("cold "));
    assert!(!dir.path().join("Menu").exists());
}

#[gpui_kit::test]
fn the_keys_reach_the_first_board_without_a_click(cx: &mut TestAppContext) {
    let (_dir, boards, cx) = open(cx);
    cx.simulate_event(ScrollEvent {
        position: point(px(300.), px(300.)),
        delta: ScrollDelta::Pixels(point(px(0.), px(-150.))),
        modifiers: Modifiers::control(),
        ..Default::default()
    });
    cx.simulate_modifiers_change(Modifiers::default());
    assert!(shown(&boards, cx).0.zoom < 0.8);
    keys("secondary-0", cx);
    assert!((shown(&boards, cx).0.zoom - 1.0).abs() < 1e-9);
}

#[gpui_kit::test]
fn the_keys_reach_a_board_that_was_just_opened(cx: &mut TestAppContext) {
    let (_dir, boards, cx) = open(cx);
    enter(&boards, "Menu", cx);
    keys("secondary-a", cx);
    assert_eq!(selected(&boards, cx)[0], ["Drinks.md"]);
}

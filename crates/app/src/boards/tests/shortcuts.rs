use std::prelude::v1::test;

use super::*;

const TO_MENU: &str = "Menu.shortcut";

fn crew(cx: &mut TestAppContext) -> (TempDir, Entity<Boards>, &mut VisualTestContext) {
    let (dir, boards, cx) = open(cx);
    let characters = dir.path().join("Characters");
    fs::create_dir(&characters).unwrap();
    fs::write(characters.join(TO_MENU), "Board=Menu\n").unwrap();
    fs::write(characters.join("Lost.shortcut"), "Board=Gone\n").unwrap();
    let cards = r#"{"cards": [{"name": "Menu.shortcut", "x": 200, "y": 200},
        {"name": "Lost.shortcut", "x": 500, "y": 200}]}"#;
    fs::write(characters.join("board.json"), cards).unwrap();
    (dir, boards, cx)
}

fn visit(boards: &Entity<Boards>, path: &[&str], cx: &mut VisualTestContext) {
    let path = path.iter().map(|name| name.to_string()).collect();
    boards.update_in(cx, |boards, window, cx| boards.go(path, window, cx));
    settle(cx);
}

fn count(boards: &Entity<Boards>, name: &str, cx: &mut VisualTestContext) -> String {
    boards.read_with(cx, |boards, cx| match &boards.page {
        Page::Board(canvas) => canvas.read(cx).board_count(name),
        Page::Problem(problem) => panic!("{problem}"),
    })
}

#[gpui_kit::test]
fn the_look_of_a_shortcut_is_only_changed_on_the_original(cx: &mut TestAppContext) {
    let (_dir, boards, cx) = crew(cx);
    visit(&boards, &["Characters"], cx);
    assert_eq!(count(&boards, TO_MENU, cx), "1 card");
    assert_eq!(count(&boards, "Lost.shortcut", cx), "Board not found");
    select(&boards, &[TO_MENU], cx);
    assert!(has_tool("Tags", cx) && has_tool("Comment", cx));
    assert!(!has_tool("Color", cx) && !has_tool("Icon", cx));
}

fn trail(boards: &Entity<Boards>, cx: &mut VisualTestContext) -> Vec<String> {
    boards.read_with(cx, |boards, _| {
        let levels = boards.level().trail().into_iter();
        levels.map(|level| level.path.join("/")).collect()
    })
}

fn notice(boards: &Entity<Boards>, cx: &mut VisualTestContext) -> Option<SharedString> {
    boards.read_with(cx, |boards, cx| match &boards.page {
        Page::Board(canvas) => canvas.read(cx).notice(),
        Page::Problem(problem) => Some(problem.clone()),
    })
}

fn drag_onto(boards: &Entity<Boards>, name: &str, to: &str, cx: &mut VisualTestContext) {
    let (from, to) = (grip(boards, name, cx), grip(boards, to, cx));
    cx.update(|window, cx| window.drag(from, to, cx));
    settle(cx);
}

#[gpui_kit::test]
fn the_path_shows_the_way_in(cx: &mut TestAppContext) {
    let (dir, boards, cx) = crew(cx);
    fs::create_dir(dir.path().join("Menu/Hot")).unwrap();
    let back = dir.path().join("Menu/Hot/Characters.shortcut");
    fs::write(back, "Board=Characters\n").unwrap();
    let cards = r#"{"cards": [{"name": "Characters.shortcut", "x": 200, "y": 200}]}"#;
    fs::write(dir.path().join("Menu/Hot/board.json"), cards).unwrap();
    let cards = r#"{"cards": [{"name": "Hot", "x": 200, "y": 200}]}"#;
    fs::write(dir.path().join("Menu/board.json"), cards).unwrap();

    visit(&boards, &["Characters"], cx);
    enter(&boards, TO_MENU, cx);
    assert_eq!(path(&boards, cx), "Menu");
    assert_eq!(trail(&boards, cx), ["Characters", "Menu"]);
    enter(&boards, "Hot", cx);
    assert_eq!(trail(&boards, cx), ["Characters", "Menu", "Menu/Hot"]);
    let colors = boards.read_with(cx, |boards, cx| {
        let crumbs = boards.crumbs(1.0, cx).into_iter();
        crumbs
            .map(|crumb| crumb.map(|it| it.color))
            .collect::<Vec<_>>()
    });
    assert_eq!(colors[1], Some(0x7fc8a9));

    enter(&boards, "Characters.shortcut", cx);
    assert_eq!(trail(&boards, cx), ["Characters"]);
    visit(&boards, &["Menu"], cx);
    assert_eq!(trail(&boards, cx), ["Menu"]);
}

#[gpui_kit::test]
fn a_shortcut_that_leads_nowhere_says_so(cx: &mut TestAppContext) {
    let (dir, boards, cx) = crew(cx);
    visit(&boards, &["Characters"], cx);
    enter(&boards, "Lost.shortcut", cx);
    assert_eq!(path(&boards, cx), "Characters");
    let gone = "This board no longer exists.";
    assert_eq!(notice(&boards, cx).as_deref(), Some(gone));

    fs::remove_dir_all(dir.path().join("Menu")).unwrap();
    enter(&boards, TO_MENU, cx);
    assert!(problem(&boards, cx).is_some());
    let above = boards.read_with(cx, |boards, _| boards.level().above());
    assert_eq!(above.unwrap().path, ["Characters"]);
}

#[gpui_kit::test]
fn cards_dropped_on_a_shortcut_go_into_the_original(cx: &mut TestAppContext) {
    let (dir, boards, cx) = crew(cx);
    let characters = dir.path().join("Characters");
    fs::write(characters.join("Ana.md"), "Ana").unwrap();
    fs::write(characters.join("Here.shortcut"), "Board=Characters\n").unwrap();
    let cards = r#"{"cards": [{"name": "Menu.shortcut", "x": 200, "y": 200},
        {"name": "Here.shortcut", "x": 500, "y": 200}, {"name": "Ana.md", "x": 200, "y": 500}]}"#;
    fs::write(characters.join("board.json"), cards).unwrap();
    visit(&boards, &["Characters"], cx);

    drag_onto(&boards, "Ana.md", "Here.shortcut", cx);
    assert!(characters.join("Ana.md").exists());
    drag_onto(&boards, "Ana.md", TO_MENU, cx);
    assert!(dir.path().join("Menu/Ana.md").exists() && !characters.join("Ana.md").exists());
    assert_eq!(count(&boards, TO_MENU, cx), "2 cards");
    cx.simulate_keystrokes("secondary-z");
    settle(cx);
    assert!(characters.join("Ana.md").exists());
    assert_eq!(count(&boards, TO_MENU, cx), "1 card");
}

#[gpui_kit::test]
fn a_board_never_goes_inside_itself_through_a_shortcut(cx: &mut TestAppContext) {
    let (dir, boards, cx) = open(cx);
    fs::create_dir(dir.path().join("Menu/Hot")).unwrap();
    fs::write(dir.path().join("Hot.shortcut"), "Board=Menu/Hot\n").unwrap();
    fs::write(dir.path().join("Same.shortcut"), "Board=Menu\n").unwrap();
    let cards = r#"{"cards": [{"name": "Hot.shortcut", "x": 200, "y": 200},
        {"name": "Same.shortcut", "x": 500, "y": 200}, {"name": "Menu", "x": 200, "y": 500}]}"#;
    fs::write(dir.path().join("board.json"), cards).unwrap();
    visit(&boards, &[], cx);
    for shortcut in ["Hot.shortcut", "Same.shortcut"] {
        drag_onto(&boards, "Menu", shortcut, cx);
        assert_eq!(notice(&boards, cx), None);
        assert!(dir.path().join("Menu/Hot").exists());
        cx.simulate_keystrokes("secondary-z");
        settle(cx);
    }
}

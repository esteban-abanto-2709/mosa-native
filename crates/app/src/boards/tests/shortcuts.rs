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

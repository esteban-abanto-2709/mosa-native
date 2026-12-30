use std::prelude::v1::test;

use super::*;

const NOTE: &str = "Guest list.md";
const COPY: &str = "Guest list.synced";

fn project(cx: &mut TestAppContext) -> (TempDir, Entity<Boards>, &mut VisualTestContext) {
    let (dir, boards, cx) = open(cx);
    write(&dir, "Menu/Guest list.synced", "Note=Guest list.md\n");
    write(&dir, "Menu/Lost.synced", "Note=Gone.md\n");
    let cards = r##"{"cards": [
        {"name": "Guest list.synced", "x": 200, "y": 200, "comment": "Mine"},
        {"name": "Lost.synced", "x": 600, "y": 200, "color": "#112233", "w": 500}]}"##;
    write(&dir, "Menu/board.json", cards);
    (dir, boards, cx)
}

fn write(dir: &TempDir, name: &str, text: &str) {
    fs::write(dir.path().join(name), text).unwrap();
}

fn read(dir: &TempDir, name: &str) -> String {
    fs::read_to_string(dir.path().join(name)).unwrap()
}

fn note(boards: &Entity<Boards>, name: &str, cx: &mut VisualTestContext) -> (String, board::Place) {
    boards.read_with(cx, |boards, cx| match &boards.page {
        Page::Board(canvas) => canvas.read(cx).note(name),
        Page::Problem(problem) => panic!("{problem}"),
    })
}

#[gpui_kit::test]
fn a_copy_shows_its_note_as_it_is_now(cx: &mut TestAppContext) {
    let (dir, boards, cx) = project(cx);
    enter(&boards, "Menu", cx);
    let (text, place) = note(&boards, COPY, cx);
    assert_eq!(text, read(&dir, NOTE));
    assert_eq!(
        (place.width, &*place.tags),
        (Some(300.0), &["People".to_string()][..])
    );
    assert_eq!(place.position, Some((200.0, 200.0)));
    assert_eq!(place.comment.as_deref(), Some("Mine"));

    let (text, place) = note(&boards, "Lost.synced", cx);
    assert_eq!(text, "Note not found");
    assert_eq!((place.width, place.color), (None, None));
    select(&boards, &["Lost.synced"], cx);
    assert!(has_tool("Comment", cx) && !has_tool("Color", cx) && !has_tool("Tags", cx));

    write(&dir, NOTE, "Ana");
    look(&boards, cx);
    wait(cx);
    assert_eq!(note(&boards, COPY, cx).0, "Ana");
}

fn beside(dir: &TempDir) {
    write(dir, COPY, "Note=Guest list.md\n");
    let layout = read(dir, "board.json");
    let entry = r#""cards": [{"name": "Guest list.synced", "x": 80, "y": 640},"#;
    write(
        dir,
        "board.json",
        &layout.replacen(r#""cards": ["#, entry, 1),
    );
}

fn beside_shown(cx: &mut TestAppContext) -> (TempDir, Entity<Boards>, &mut VisualTestContext) {
    let (dir, boards, cx) = project(cx);
    beside(&dir);
    look(&boards, cx);
    wait(cx);
    (dir, boards, cx)
}

#[gpui_kit::test]
fn what_is_typed_in_a_card_shows_in_the_other_at_once(cx: &mut TestAppContext) {
    let (dir, boards, cx) = beside_shown(cx);
    for (name, other, typed) in [(COPY, NOTE, "one "), (NOTE, COPY, "two ")] {
        enter(&boards, name, cx);
        cx.simulate_input(typed);
        assert!(note(&boards, other, cx).0.contains(typed), "{name}");
        keys("escape", cx);
        assert!(read(&dir, NOTE).contains(typed), "{name}");
        assert_eq!(note(&boards, name, cx).0, note(&boards, other, cx).0);
    }
    assert_eq!(read(&dir, COPY), "Note=Guest list.md\n");
}

#[gpui_kit::test]
fn two_boards_never_overwrite_the_text_of_a_note(cx: &mut TestAppContext) {
    let (dir, boards, cx) = project(cx);
    enter(&boards, "Menu", cx);
    enter(&boards, COPY, cx);
    cx.simulate_input("inside ");
    go_home(cx);
    enter(&boards, NOTE, cx);
    cx.simulate_input("outside ");
    keys("escape", cx);
    let text = read(&dir, NOTE);
    assert!(
        text.contains("inside ") && text.contains("outside "),
        "{text}"
    );
    assert_eq!(read(&dir, "Menu/Guest list.synced"), "Note=Guest list.md\n");
    enter(&boards, "Menu", cx);
    assert_eq!(note(&boards, COPY, cx).0, text);
}

#[gpui_kit::test]
fn a_change_from_outside_asks_which_text_stays(cx: &mut TestAppContext) {
    let (dir, boards, cx) = project(cx);
    enter(&boards, "Menu", cx);
    enter(&boards, COPY, cx);
    write(&dir, NOTE, "Theirs");
    cx.simulate_input("Mine ");
    keys("escape", cx);
    assert_eq!(read(&dir, NOTE), "Theirs");
    cx.update(|window, cx| window.click("use-file", cx));
    wait(cx);
    assert_eq!(note(&boards, COPY, cx).0, "Theirs");
}

#[gpui_kit::test]
fn a_link_in_a_copy_starts_from_the_board_of_its_note(cx: &mut TestAppContext) {
    let (dir, boards, cx) = project(cx);
    fs::create_dir(dir.path().join("Menu/Hot")).unwrap();
    write(&dir, NOTE, "[Go there now](Menu/Hot)");
    enter(&boards, "Menu", cx);
    click_card(&boards, COPY, cx);
    assert_eq!(path(&boards, cx), "Menu/Hot");
}

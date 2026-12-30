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

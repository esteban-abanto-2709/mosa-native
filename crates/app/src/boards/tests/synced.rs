use std::prelude::v1::test;

use gpui_kit::base::test_support::snapshots;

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
    let mut layout: serde_json::Value = serde_json::from_str(&read(dir, "board.json")).unwrap();
    let entry = serde_json::json!({"name": COPY, "x": 80, "y": 640});
    layout["cards"].as_array_mut().unwrap().insert(0, entry);
    let text = serde_json::to_string_pretty(&layout).unwrap();
    write(dir, "board.json", &(text + "\n"));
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

fn entry(dir: &TempDir, board: &str, name: &str) -> serde_json::Value {
    let layout: serde_json::Value = serde_json::from_str(&read(dir, board)).unwrap();
    let cards = layout["cards"].as_array().unwrap().iter();
    { cards }.find(|card| card["name"] == name).unwrap().clone()
}

fn recolor(boards: &Entity<Boards>, color: u32, cx: &mut VisualTestContext) {
    let canvas = boards.read_with(cx, |boards, _| match &boards.page {
        Page::Board(canvas) => canvas.clone(),
        Page::Problem(problem) => panic!("{problem}"),
    });
    canvas.update_in(cx, |canvas, window, cx| {
        canvas.recolor(Some(color), window, cx)
    });
    settle(cx);
}

#[gpui_kit::test]
fn the_color_and_the_size_are_shared_and_undone_in_one_step(cx: &mut TestAppContext) {
    let (dir, boards, cx) = beside_shown(cx);
    let before = layout(&dir);
    for names in [&[COPY][..], &[NOTE], &[NOTE, COPY]] {
        select(&boards, names, cx);
        recolor(&boards, 0x112233, cx);
        for name in [NOTE, COPY] {
            assert_eq!(note(&boards, name, cx).1.color, Some(0x112233));
        }
        assert_eq!(entry(&dir, "board.json", NOTE)["color"], "#112233");
        assert!(entry(&dir, "board.json", COPY).get("color").is_none());
        keys("secondary-z", cx);
        assert_eq!(layout(&dir), before);
        assert_eq!(note(&boards, COPY, cx).1.color, None);
    }
    for name in [COPY, NOTE] {
        select(&boards, &[name], cx);
        let from = grip(&boards, name, cx) + point(px(290.), px(12.));
        cx.update(|window, cx| window.drag(from, from + point(px(60.), px(0.)), cx));
        settle(cx);
        for name in [NOTE, COPY] {
            assert_eq!(note(&boards, name, cx).1.width, Some(360.0));
        }
        assert_eq!(entry(&dir, "board.json", NOTE)["w"], 360);
        assert!(entry(&dir, "board.json", COPY).get("w").is_none());
        keys("secondary-z", cx);
        assert_eq!(note(&boards, COPY, cx).1.width, Some(300.0));
        assert_eq!(entry(&dir, "board.json", NOTE)["w"], 300);
    }
}

#[gpui_kit::test]
fn a_copy_moves_alone_and_colors_its_note_in_another_board(cx: &mut TestAppContext) {
    let (dir, boards, cx) = project(cx);
    let (home, was) = (entry(&dir, "board.json", NOTE), layout(&dir));
    enter(&boards, "Menu", cx);
    drag(&boards, COPY, (40., 20.), cx);
    recolor(&boards, 0x112233, cx);
    let note = entry(&dir, "board.json", NOTE);
    assert_eq!(
        (&note["x"], &note["color"]),
        (&home["x"], &"#112233".into())
    );
    let copy = entry(&dir, "Menu/board.json", COPY);
    assert!(copy["x"] != 200 && copy.get("color").is_none());
    keys("secondary-z", cx);
    assert_eq!(layout(&dir), was);
}

fn chosen(boards: &Entity<Boards>, cx: &mut VisualTestContext) -> Vec<String> {
    settle(cx);
    let [cards, ..] = selected(boards, cx);
    cards
}

#[gpui_kit::test]
fn a_copy_is_created_from_both_menus_and_undone_at_once(cx: &mut TestAppContext) {
    let (dir, boards, cx) = open(cx);
    let (before, at) = (layout(&dir), spot(&boards, NOTE, cx));
    let twin = "Guest list 2.synced";
    select(&boards, &[NOTE], cx);
    use_tool("More options", cx);
    press("Create Synced Copy", cx);
    assert_eq!(chosen(&boards, cx), [twin]);
    assert_eq!(spot(&boards, twin, cx), (at.0 + 20.0, at.1 + 20.0));
    assert_eq!(read(&dir, twin), "Note=Guest list.md\n");
    let ((text, place), (copy, other)) = (note(&boards, NOTE, cx), note(&boards, twin, cx));
    assert_eq!((text, place.tags), (copy, other.tags));
    keys("secondary-z", cx);
    assert!(!dir.path().join(twin).exists());
    assert_eq!(layout(&dir), before);
    keys("secondary-y", cx);
    assert_eq!(read(&dir, twin), "Note=Guest list.md\n");

    select(&boards, &[NOTE], cx);
    keys("secondary-d", cx);
    assert_eq!(chosen(&boards, cx), ["Guest list 3.synced"]);
    keys("secondary-z", cx);
    assert!(!dir.path().join("Guest list 3.synced").exists());

    select(&boards, &[NOTE, twin], cx);
    use_tool("More options", cx);
    assert!(!has_tool("Create Synced Copy", cx));
    cx.simulate_keystrokes("escape");
    select(&boards, &["Lantern.svg"], cx);
    use_tool("More options", cx);
    assert!(!has_tool("Create Synced Copy", cx));
}

#[gpui_kit::test]
fn a_deleted_note_stays_in_its_copy_and_is_synced_again_when_undone(cx: &mut TestAppContext) {
    let (dir, boards, cx) = open(cx);
    let (text, before) = (read(&dir, NOTE), names(&boards, cx));
    select(&boards, &[NOTE], cx);
    use_tool("More options", cx);
    press("Create Synced Copy", cx);
    let twin = "Guest list 2.synced";
    select(&boards, &[NOTE], cx);
    keys("delete", cx);
    wait(cx);
    let own = "Guest list 2.md";
    let left = names(&boards, cx);
    assert_eq!(left.len(), before.len(), "{left:?}");
    assert!(left.contains(&own.into()));
    enter(&boards, own, cx);
    cx.simulate_input("still ");
    keys("escape", cx);
    let typed = read(&dir, own);
    assert!(typed.contains("still ") && typed.len() == text.len() + 6);
    keys("secondary-z", cx);
    wait(cx);
    assert_eq!(
        (read(&dir, NOTE), read(&dir, twin)),
        (typed, "Note=Guest list.md\n".into())
    );
    assert_eq!(note(&boards, NOTE, cx).0, note(&boards, twin, cx).0);
    keys("secondary-z", cx);
    wait(cx);
    assert_eq!(names(&boards, cx), before);
}

fn frame(id: &'static str, cx: &mut VisualTestContext) -> Bounds<Pixels> {
    settle(cx);
    cx.update(|window, _| window.find(id).bounds())
}

fn read_copies(boards: &Entity<Boards>, cx: &mut VisualTestContext) {
    boards.update(cx, |boards, cx| boards.read_copies(cx));
    wait(cx);
}

#[gpui_kit::test]
fn the_icon_opens_the_other_board_with_the_copy_selected(cx: &mut TestAppContext) {
    let (dir, boards, cx) = project(cx);
    assert!(!has_tool("copies", cx));
    read_copies(&boards, cx);
    let (icon, tags) = (frame("copies", cx), frame("tags", cx));
    assert!(icon.right() <= tags.left(), "{icon:?} {tags:?}");
    press("copies", cx);
    assert!(has_tool("copies-list", cx));
    press("copies", cx);
    assert!(!has_tool("copies-list", cx));
    press("copies", cx);
    keys("escape", cx);
    assert!(!has_tool("copies-list", cx));
    press("copies", cx);
    press("Home / Menu", cx);
    assert_eq!(path(&boards, cx), "Menu");
    assert_eq!(chosen(&boards, cx), [COPY]);
    press("copies", cx);
    press("Home", cx);
    assert_eq!(path(&boards, cx), "");
    assert_eq!(chosen(&boards, cx), [NOTE]);

    fs::remove_file(dir.path().join("Menu").join(COPY)).unwrap();
    read_copies(&boards, cx);
    assert!(!has_tool("copies", cx));
}

fn icons(cx: &mut VisualTestContext) -> usize {
    settle(cx);
    let all = cx.update(|window, _| snapshots(window));
    let icons = all.iter().filter(|it| it.label() == Some("Synced copies"));
    icons.count()
}

#[gpui_kit::test]
fn the_icon_comes_and_goes_with_the_copy(cx: &mut TestAppContext) {
    let (_dir, boards, cx) = open(cx);
    select(&boards, &[NOTE], cx);
    use_tool("More options", cx);
    press("Create Synced Copy", cx);
    wait(cx);
    assert_eq!(icons(cx), 2);
    keys("secondary-z", cx);
    wait(cx);
    assert_eq!(icons(cx), 0);
}

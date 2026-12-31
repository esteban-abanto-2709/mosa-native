use std::prelude::v1::test;

use super::*;

const NAME: &str = "Welcome.md";

fn write(dir: &TempDir, name: &str, text: &str) {
    fs::write(dir.path().join(name), text).unwrap();
}

fn read(dir: &TempDir, name: &str) -> String {
    fs::read_to_string(dir.path().join(name)).unwrap()
}

fn mark(dir: &TempDir) {
    let layout = read(dir, "board.json");
    let name = r#""name": "Welcome.md","#;
    let marked = format!("{name}\n      \"style\": \"document\",");
    write(dir, "board.json", &layout.replace(name, &marked));
}

fn project<'a>(
    text: &str,
    cx: &'a mut TestAppContext,
) -> (TempDir, Entity<Boards>, &'a mut VisualTestContext) {
    let (dir, boards, cx) = open(cx);
    mark(&dir);
    write(&dir, NAME, text);
    look(&boards, cx);
    wait(cx);
    (dir, boards, cx)
}

fn has_sheet(boards: &Entity<Boards>, cx: &mut VisualTestContext) -> bool {
    cx.update(|window, cx| window.render_frame(cx));
    boards.read_with(cx, |boards, cx| match &boards.page {
        Page::Board(canvas) => canvas.read(cx).has_sheet(),
        Page::Problem(problem) => panic!("{problem}"),
    })
}

fn next_frames(cx: &mut VisualTestContext) {
    for _ in 0..3 {
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.simulate_next_frame(cx);
        });
    }
}

fn bounds(id: &'static str, cx: &mut VisualTestContext) -> Bounds<Pixels> {
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.find(id).bounds()
    })
}

#[gpui_kit::test]
fn a_document_is_written_in_its_sheet_and_every_way_out_saves_it(cx: &mut TestAppContext) {
    let (dir, boards, cx) = project("end", cx);
    for (at, way) in ["close-sheet", "escape", "outside"].into_iter().enumerate() {
        enter(&boards, NAME, cx);
        assert!(has_sheet(&boards, cx), "{way}");
        cx.simulate_input(&format!("{at} "));
        match way {
            "escape" => keys("escape", cx),
            "outside" => cx.simulate_click(point(px(4.), px(300.)), Modifiers::none()),
            _ => click(way, cx),
        }
        settle(cx);
        assert!(!has_sheet(&boards, cx), "{way}");
    }
    assert_eq!(read(&dir, NAME), "2 1 0 end");

    enter(&boards, NAME, cx);
    cx.simulate_input("3 ");
    keys("secondary-k", cx);
    assert!(!has_sheet(&boards, cx) && is_searching(&boards, cx));
    keys("escape", cx);
    assert_eq!(read(&dir, NAME), "3 2 1 0 end");

    enter(&boards, NAME, cx);
    cx.simulate_input("4 ");
    assert!(!cx.simulate_close());
    cx.run_until_parked();
    assert_eq!(read(&dir, NAME), "4 3 2 1 0 end");
}

#[gpui_kit::test]
fn selecting_past_the_edge_of_the_sheet_keeps_it_open(cx: &mut TestAppContext) {
    let (_dir, boards, cx) = project("one two three", cx);
    enter(&boards, NAME, cx);
    let sheet = bounds("sheet", cx);
    let text = bounds("note", cx);
    let outside = point(sheet.left() - px(10.), text.top() + px(45.));
    let inside = point(text.left() + px(60.), text.top() + px(45.));
    let none = Modifiers::none();
    for (from, to) in [(inside, outside), (outside, inside)] {
        cx.simulate_mouse_down(from, MouseButton::Left, none);
        cx.simulate_mouse_move(to, MouseButton::Left, none);
        cx.simulate_mouse_up(to, MouseButton::Left, none);
        settle(cx);
        assert!(has_sheet(&boards, cx));
    }
}

#[gpui_kit::test]
fn the_tools_of_the_sheet_change_its_text(cx: &mut TestAppContext) {
    let (dir, boards, cx) = project("one", cx);
    enter(&boards, NAME, cx);
    let sheet = bounds("sheet", cx);
    let bold = tool("Bold", cx);
    assert!(sheet.contains(&bold), "{bold:?}");
    keys("secondary-a", cx);
    use_tool("Bold", cx);
    use_tool("Text style", cx);
    use_tool("Text style", cx);
    assert!(boards.read_with(cx, |boards, _| boards.open.is_none()));
    use_tool("Text style", cx);
    keys("escape", cx);
    assert!(has_sheet(&boards, cx));
    use_tool("Text style", cx);
    press("Large heading", cx);
    keys("escape", cx);
    assert!(!has_sheet(&boards, cx));
    assert_eq!(read(&dir, NAME), "# **one**");
}

#[gpui_kit::test]
fn a_long_document_scrolls_to_what_is_written(cx: &mut TestAppContext) {
    let (dir, boards, cx) = project(&"A line of a long scene.\n\n".repeat(200), cx);
    enter(&boards, NAME, cx);
    let caret = |boards: &Entity<Boards>, cx: &mut VisualTestContext| {
        wait(cx);
        next_frames(cx);
        let sheet = bounds("note", cx);
        let caret = boards.read_with(cx, |boards, cx| match &boards.page {
            Page::Board(canvas) => canvas.read(cx).sheet_caret(cx).unwrap(),
            Page::Problem(problem) => panic!("{problem}"),
        });
        (sheet, caret)
    };
    let (sheet, start) = caret(&boards, cx);
    assert!(sheet.contains(&start.center()));
    keys("secondary-end", cx);
    cx.simulate_input("The end");
    let (sheet, end) = caret(&boards, cx);
    assert!(sheet.contains(&end.center()), "{sheet:?} {end:?}");
    keys("escape", cx);
    assert!(read(&dir, NAME).contains("The end"));
}

#[gpui_kit::test]
fn a_link_in_a_document_opens_with_a_click(cx: &mut TestAppContext) {
    let (dir, boards, cx) = project("[The menu of the night](Menu)", cx);
    enter(&boards, NAME, cx);
    cx.simulate_input("See ");
    let text = bounds("note", cx);
    let at = point(text.left() + px(80.), text.top() + px(45.));
    cx.simulate_click(at, Modifiers::none());
    settle(cx);
    assert_eq!(path(&boards, cx), "Menu");
    assert!(!has_sheet(&boards, cx));
    assert!(read(&dir, NAME).starts_with("See "));
}

fn sheet_text(boards: &Entity<Boards>, cx: &mut VisualTestContext) -> String {
    boards.read_with(cx, |boards, cx| match &boards.page {
        Page::Board(canvas) => canvas.read(cx).sheet_text(cx).unwrap(),
        Page::Problem(problem) => panic!("{problem}"),
    })
}

#[gpui_kit::test]
fn what_another_program_writes_shows_in_the_open_sheet(cx: &mut TestAppContext) {
    let (dir, boards, cx) = project("one two", cx);
    enter(&boards, NAME, cx);
    keys("secondary-end", cx);
    write(&dir, NAME, "one");
    look(&boards, cx);
    wait(cx);
    assert_eq!(sheet_text(&boards, cx), "one");
    cx.simulate_input("!");
    write(&dir, "Rain plan.md", "Other");
    keys("escape", cx);
    assert_eq!(read(&dir, NAME), "one!");
}

#[gpui_kit::test]
fn what_is_being_typed_is_never_replaced(cx: &mut TestAppContext) {
    let (dir, boards, cx) = project("one", cx);
    for (button, typed, stays) in [
        ("keep-mine", "Mine ", "again Mine one"),
        ("use-file", "Lost ", "again Theirs"),
    ] {
        enter(&boards, NAME, cx);
        cx.simulate_input(typed);
        write(&dir, NAME, "Theirs");
        look(&boards, cx);
        wait(cx);
        assert!(sheet_text(&boards, cx).starts_with(typed));
        assert_eq!(read(&dir, NAME), "Theirs");
        click(button, cx);
        wait(cx);
        assert!(has_sheet(&boards, cx));
        keys("secondary-home", cx);
        cx.simulate_input("again ");
        keys("escape", cx);
        wait(cx);
        assert_eq!(read(&dir, NAME), stays);
    }
}

#[gpui_kit::test]
fn a_document_deleted_by_another_program_closes_only_if_it_is_let_go(cx: &mut TestAppContext) {
    let (dir, boards, cx) = project("one", cx);
    enter(&boards, NAME, cx);
    fs::remove_file(dir.path().join(NAME)).unwrap();
    look(&boards, cx);
    wait(cx);
    assert!(has_sheet(&boards, cx));
    cx.simulate_input("still ");
    wait(cx);
    click("use-file", cx);
    wait(cx);
    assert!(!has_sheet(&boards, cx));
    assert!(!dir.path().join(NAME).exists());
    assert!(!names(&boards, cx).contains(&NAME.to_string()));
}

fn retitle(typed: &str, key: &str, cx: &mut VisualTestContext) {
    let field = bounds("sheet", cx);
    cx.simulate_click(
        point(field.center().x, field.top() + px(28.)),
        Modifiers::none(),
    );
    keys("secondary-a", cx);
    cx.simulate_input(typed);
    if !key.is_empty() {
        keys(key, cx);
        next_frames(cx);
        settle(cx);
    }
}

#[gpui_kit::test]
fn a_document_is_renamed_in_its_header_and_comes_back(cx: &mut TestAppContext) {
    let (dir, boards, cx) = project("one", cx);
    write(&dir, "Menu/Welcome.synced", "Note=Welcome.md\n");
    let before = layout(&dir);
    enter(&boards, NAME, cx);
    cx.simulate_input("first ");
    retitle("The storm", "enter", cx);
    cx.simulate_input("then ");
    keys("escape", cx);
    assert!(!has_sheet(&boards, cx));
    assert_eq!(read(&dir, "The storm.md"), "first then one");
    assert!(!dir.path().join(NAME).exists());
    assert_eq!(layout(&dir), before.replace(NAME, "The storm.md"));
    assert_eq!(read(&dir, "Menu/Welcome.synced"), "Note=The storm.md\n");

    keys("secondary-z", cx);
    assert_eq!(layout(&dir), before);
    assert_eq!(read(&dir, NAME), "first then one");
    keys("secondary-y", cx);
    assert!(dir.path().join("The storm.md").exists());
    assert_eq!(notice(&boards, cx), None);
}

#[gpui_kit::test]
fn a_name_that_cannot_be_used_leaves_the_document_as_it_was(cx: &mut TestAppContext) {
    let (dir, boards, cx) = project("one", cx);
    for typed in ["Rain plan", "a/b", ".hidden"] {
        enter(&boards, NAME, cx);
        retitle(typed, "enter", cx);
        let told = notice(&boards, cx).unwrap_or_default();
        assert!(told.contains(typed), "{typed}: {told}");
        assert_eq!(sheet_title(&boards, cx), "Welcome");
        cx.simulate_input("x");
        keys("escape", cx);
        assert!(!has_sheet(&boards, cx));
    }
    enter(&boards, NAME, cx);
    retitle("Nothing", "escape", cx);
    assert!(has_sheet(&boards, cx));
    assert_eq!(sheet_title(&boards, cx), "Welcome");
    retitle("", "enter", cx);
    assert_eq!(sheet_title(&boards, cx), "Welcome");
    cx.update(|window, _| window.activate_window());
    next_frames(cx);
    retitle("Left", "", cx);
    next_frames(cx);
    let text = bounds("note", cx);
    cx.simulate_click(text.center(), Modifiers::none());
    next_frames(cx);
    settle(cx);
    assert!(dir.path().join("Left.md").exists());
    retitle("Kept", "", cx);
    click("close-sheet", cx);
    settle(cx);
    assert_eq!(read(&dir, "Kept.md"), "xxxone");
}

#[gpui_kit::test]
fn renaming_a_copy_renames_its_document(cx: &mut TestAppContext) {
    let (dir, boards, cx) = project("one", cx);
    write(&dir, "Menu/Copy.synced", "Note=Welcome.md\n");
    let cards = r#"{"cards":[{"name":"Copy.synced","x":200,"y":200}]}"#;
    write(&dir, "Menu/board.json", cards);
    enter(&boards, "Menu", cx);
    enter(&boards, "Copy.synced", cx);
    assert_eq!(sheet_title(&boards, cx), "Welcome");
    retitle("The storm", "enter", cx);
    cx.simulate_input("new ");
    keys("escape", cx);
    assert_eq!(read(&dir, "The storm.md"), "new one");
    assert_eq!(read(&dir, "Menu/Copy.synced"), "Note=The storm.md\n");
    keys("secondary-z", cx);
    assert_eq!(read(&dir, NAME), "new one");
    enter(&boards, "Copy.synced", cx);
    assert_eq!(sheet_title(&boards, cx), "Welcome");
}

fn sheet_title(boards: &Entity<Boards>, cx: &mut VisualTestContext) -> String {
    boards.read_with(cx, |boards, cx| match &boards.page {
        Page::Board(canvas) => canvas.read(cx).sheet_title(cx).unwrap(),
        Page::Problem(problem) => panic!("{problem}"),
    })
}

fn compact(
    boards: &Entity<Boards>,
    name: &str,
    cx: &mut VisualTestContext,
) -> Option<(String, String, f64, f64)> {
    settle(cx);
    boards.read_with(cx, |boards, cx| match &boards.page {
        Page::Board(canvas) => canvas
            .read(cx)
            .compact(name)
            .map(|(title, detail, w, h)| (title, detail.to_string(), w, h)),
        Page::Problem(problem) => panic!("{problem}"),
    })
}

#[gpui_kit::test]
fn a_document_shows_only_its_name_and_its_words(cx: &mut TestAppContext) {
    let (dir, boards, cx) = project("- [ ] one [two](Menu)", cx);
    let shown = |detail: &str, h| Some(("Welcome".to_string(), detail.to_string(), 144.0, h));
    assert_eq!(compact(&boards, NAME, cx), shown("2 words", 124.0));
    let at = grip(&boards, NAME, cx);
    cx.simulate_click(at, Modifiers::none());
    settle(cx);
    assert_eq!(path(&boards, cx), "");
    assert_eq!(read(&dir, NAME), "- [ ] one [two](Menu)");

    enter(&boards, NAME, cx);
    keys("secondary-a", cx);
    cx.simulate_input("word");
    keys("escape", cx);
    assert_eq!(compact(&boards, NAME, cx), shown("1 word", 124.0));
}

#[gpui_kit::test]
fn a_document_is_renamed_on_its_card(cx: &mut TestAppContext) {
    let (dir, boards, cx) = project("one", cx);
    let corner = grip(&boards, NAME, cx);
    for at in [point(px(62.), px(20.)), point(px(62.), px(84.))] {
        cx.simulate_click(corner + at, Modifiers::none());
        settle(cx);
    }
    cx.executor().advance_clock(Duration::from_secs(1));
    settle(cx);
    cx.simulate_input("The storm");
    keys("enter", cx);
    assert_eq!(read(&dir, "The storm.md"), "one");
    assert!(layout(&dir).contains("The storm.md"));
    keys("secondary-z", cx);
    assert_eq!(read(&dir, NAME), "one");
}

#[gpui_kit::test]
fn a_document_in_a_column_is_a_row(cx: &mut TestAppContext) {
    let change = |home: &mut serde_json::Value| {
        let cards = home["cards"].as_array_mut().unwrap();
        let card = cards.iter_mut().find(|card| card["name"] == "Rain plan.md");
        card.unwrap()["style"] = "document".into();
    };
    let (_dir, boards, cx) = convert::party(change, cx);
    let (name, _, _, height) = compact(&boards, "Rain plan.md", cx).unwrap();
    assert_eq!((name.as_str(), height), ("Rain plan", 92.0));
    let count = boards.read_with(cx, |boards, cx| match &boards.page {
        Page::Board(canvas) => canvas.read(cx).column_count("c"),
        Page::Problem(problem) => panic!("{problem}"),
    });
    assert_eq!(count, "1 card, 1 document");
}

#[gpui_kit::test]
fn a_new_document_opens_ready_to_write(cx: &mut TestAppContext) {
    let (dir, boards, cx) = open(cx);
    for (name, text) in [("Document.md", "Once"), ("Document 2.md", "Twice")] {
        use_tool("More", cx);
        use_tool("Document", cx);
        settle(cx);
        assert!(has_sheet(&boards, cx), "{name}");
        cx.simulate_input(text);
        keys("escape", cx);
        assert_eq!(read(&dir, name), text);
        assert_eq!(compact(&boards, name, cx).unwrap().1, "1 word");
        keys("escape", cx);
    }
    keys("secondary-z", cx);
    assert!(!dir.path().join("Document 2.md").exists());
}

#[gpui_kit::test]
fn a_note_becomes_a_document_and_comes_back_the_same(cx: &mut TestAppContext) {
    let (dir, boards, cx) = open(cx);
    let (before, text) = (layout(&dir), read(&dir, NAME));
    select(&boards, &[NAME, "Guest list.md"], cx);
    use_tool("More options", cx);
    press("Convert to Document", cx);
    let written = r#""style": "document""#;
    assert_eq!(layout(&dir).matches(written).count(), 2);
    assert!(compact(&boards, NAME, cx).is_some());
    keys("secondary-z", cx);
    assert_eq!(layout(&dir), before);
    assert!(compact(&boards, NAME, cx).is_none());
    keys("secondary-y", cx);
    use_tool("More options", cx);
    assert!(!has_tool("Convert to Heading", cx));
    press("Convert to Note", cx);
    assert_eq!((layout(&dir), read(&dir, NAME)), (before, text));
}

#[gpui_kit::test]
fn a_copy_of_a_document_is_a_document_too(cx: &mut TestAppContext) {
    let (dir, boards, cx) = open(cx);
    select(&boards, &[NAME], cx);
    use_tool("More options", cx);
    press("Create Synced Copy", cx);
    settle(cx);
    let copy = names(&boards, cx)
        .into_iter()
        .find(|it| it.ends_with(".synced"));
    let copy = copy.unwrap();
    select(&boards, &[NAME], cx);
    use_tool("More options", cx);
    press("Convert to Document", cx);
    assert_eq!(compact(&boards, &copy, cx), compact(&boards, NAME, cx));
    assert!(compact(&boards, &copy, cx).is_some());
    enter(&boards, &copy, cx);
    keys("secondary-a", cx);
    cx.simulate_input("Shared");
    keys("escape", cx);
    assert_eq!(read(&dir, NAME), "# Shared\n");
    assert_eq!(compact(&boards, NAME, cx).unwrap().1, "1 word");
    look(&boards, cx);
    wait(cx);
    assert!(compact(&boards, &copy, cx).is_some());
}

#[gpui_kit::test]
fn looking_at_a_file_that_did_not_change_keeps_what_can_be_undone(cx: &mut TestAppContext) {
    let (dir, boards, cx) = project("\u{feff}one\r\ntwo\r\n", cx);
    enter(&boards, NAME, cx);
    cx.simulate_input("new ");
    wait(cx);
    look(&boards, cx);
    wait(cx);
    keys("secondary-z secondary-z secondary-z secondary-z", cx);
    assert_eq!(sheet_text(&boards, cx), "one\ntwo\n");
    keys("escape", cx);
    assert_eq!(read(&dir, NAME), "\u{feff}one\r\ntwo\r\n");
}

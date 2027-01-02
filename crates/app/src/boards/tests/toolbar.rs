use std::prelude::v1::test;

use super::*;

fn colors(dir: &TempDir) -> Vec<Option<u32>> {
    let cards = board::read(dir.path()).unwrap();
    let color = |name| cards.iter().find(|card| card.name == name).unwrap().color;
    ["Welcome.md", "Guest list.md", "Lantern.svg", "Menu"]
        .map(color)
        .to_vec()
}

#[gpui_kit::test]
fn the_selected_cards_change_color_together(cx: &mut TestAppContext) {
    let (dir, boards, cx) = open(cx);
    let before = layout(&dir);
    select(
        &boards,
        &["Welcome.md", "Guest list.md", "Lantern.svg", "Menu"],
        cx,
    );
    use_tool("Color", cx);
    press("Teal", cx);
    let teal = Some(0x62dbc8);
    assert_eq!(colors(&dir), [teal, teal, teal, teal]);
    assert!(has_tool("Teal", cx));

    let shown = |cx: &mut VisualTestContext| {
        boards.read_with(cx, |boards, cx| match &boards.open {
            Some(Open::Colors(panel)) => panel.read(cx).current(),
            _ => panic!("the colors are closed"),
        })
    };
    assert_eq!(shown(cx), teal);
    keys("secondary-z", cx);
    assert_eq!((layout(&dir), shown(cx)), (before, None));
    keys("secondary-y", cx);
    assert_eq!(colors(&dir), [teal, teal, teal, teal]);
    press("No color", cx);
    assert_eq!(colors(&dir), [None, None, None, None]);

    keys("escape", cx);
    assert!(!has_tool("Teal", cx) && has_tool("Color", cx));
    keys("escape", cx);
    assert!(!has_tool("Color", cx));
}

#[gpui_kit::test]
fn a_color_is_written_as_a_hex_code(cx: &mut TestAppContext) {
    let (dir, boards, cx) = open(cx);
    select(&boards, &["Guest list.md"], cx);
    use_tool("Color", cx);
    cx.simulate_input("blue");
    keys("enter", cx);
    assert_eq!(colors(&dir)[1], None);
    assert!(has_tool("Teal", cx));
    keys("secondary-a", cx);
    cx.simulate_input("A9CDF0");
    keys("enter", cx);
    assert_eq!(colors(&dir)[1], Some(0xa9cdf0));
    assert!(!has_tool("Teal", cx) && has_tool("Color", cx));

    use_tool("Color", cx);
    assert!(has_tool("Teal", cx));
    use_tool("Color", cx);
    assert!(!has_tool("Teal", cx));
    use_tool("Color", cx);
    let at = grip(&boards, "Piñata.md", cx);
    cx.simulate_click(at, Modifiers::default());
    assert!(!has_tool("Teal", cx));
}

#[gpui_kit::test]
fn notes_become_headings_and_come_back_the_same(cx: &mut TestAppContext) {
    let (dir, boards, cx) = open(cx);
    let read = |name| fs::read(dir.path().join(name)).unwrap();
    let (before, text) = (layout(&dir), read("Welcome.md"));
    let headings = || {
        let cards = board::read(dir.path()).unwrap();
        let heading = Some(board::Style::Heading);
        cards.iter().filter(|card| card.style == heading).count()
    };
    select(&boards, &["Welcome.md", "Guest list.md"], cx);
    use_tool("More options", cx);
    press("Convert to Heading", cx);
    assert_eq!(headings(), 2);
    assert!(!has_tool("Color", cx) && !has_tool("Convert to Note", cx));
    use_tool("More options", cx);
    press("Convert to Note", cx);
    assert_eq!((layout(&dir), read("Welcome.md")), (before.clone(), text));

    keys("secondary-z", cx);
    assert_eq!(headings(), 2);
    keys("secondary-z", cx);
    assert_eq!(layout(&dir), before);

    select(&boards, &["Welcome.md", "Lantern.svg"], cx);
    use_tool("More options", cx);
    assert!(has_tool("Lock Position", cx) && !has_tool("Convert to Heading", cx));
}

#[gpui_kit::test]
fn the_position_of_the_selected_cards_is_locked_and_unlocked(cx: &mut TestAppContext) {
    let (dir, boards, cx) = open(cx);
    let before = layout(&dir);
    let locked = || {
        let cards = board::read(dir.path()).unwrap().into_iter();
        let locked = cards.filter(|card| card.is_locked);
        locked.map(|card| card.name).collect::<Vec<_>>()
    };
    select(&boards, &["Rain plan.md"], cx);
    use_tool("More options", cx);
    assert!(has_tool("Convert to Heading", cx));
    press("Lock Position", cx);
    assert_eq!(locked(), ["Rain plan.md"]);

    select(&boards, &["Rain plan.md", "Menu", "Lantern.svg"], cx);
    use_tool("More options", cx);
    press("Lock Position", cx);
    assert_eq!(locked(), ["Menu", "Lantern.svg", "Rain plan.md"]);
    use_tool("More options", cx);
    press("Unlock Position", cx);
    assert_eq!(layout(&dir), before);

    keys("secondary-z", cx);
    assert_eq!(locked().len(), 3);
    keys("secondary-z", cx);
    assert_eq!(locked(), ["Rain plan.md"]);
    keys("secondary-z", cx);
    assert_eq!(layout(&dir), before);
    keys("secondary-y", cx);
    assert_eq!(locked(), ["Rain plan.md"]);
}

#[gpui_kit::test]
fn the_selected_cards_change_layer_and_come_back(cx: &mut TestAppContext) {
    let (dir, boards, cx) = open(cx);
    let before = layout(&dir);
    let order = || {
        let cards = board::read(dir.path()).unwrap().into_iter();
        cards.map(|card| card.name).collect::<Vec<_>>()
    };
    let first = order();
    select(&boards, &["Menu", "Welcome.md"], cx);
    use_tool("More options", cx);
    press("Bring to Front", cx);
    let mut front = first.clone();
    front.retain(|name| name != "Welcome.md" && name != "Menu");
    front.extend(["Welcome.md".into(), "Menu".into()]);
    assert_eq!(order(), front);

    let saved = layout(&dir);
    use_tool("More options", cx);
    press("Bring to Front", cx);
    assert_eq!(layout(&dir), saved);

    use_tool("More options", cx);
    press("Send to Back", cx);
    assert_eq!(order()[..2], ["Welcome.md", "Menu"]);
    keys("secondary-z", cx);
    assert_eq!(layout(&dir), saved);
    keys("secondary-z", cx);
    assert_eq!(layout(&dir), before);
    keys("secondary-y", cx);
    assert_eq!(layout(&dir), saved);
    assert_eq!(notice(&boards, cx), None);
}

#[gpui_kit::test]
fn the_text_being_written_is_saved_before_changing_color(cx: &mut TestAppContext) {
    let (dir, boards, cx) = open(cx);
    double_click(&boards, "Guest list.md", cx);
    cx.simulate_input("New ");
    cx.simulate_keystrokes("escape");
    use_tool("Color", cx);
    press("Red", cx);
    assert_eq!(colors(&dir)[1], Some(0xff5757));
    let text = fs::read_to_string(dir.path().join("Guest list.md")).unwrap();
    assert!(text.contains("New "), "{text}");
}

#[gpui_kit::test]
fn the_tools_fit_in_a_short_window(cx: &mut TestAppContext) {
    let (_dir, boards, cx) = open(cx);
    for is_text in [false, true] {
        if is_text {
            cx.simulate_resize(size(px(1200.), px(1100.)));
            double_click(&boards, "Guest list.md", cx);
        }
        let last = if is_text { "More options" } else { "Upload" };
        let mut heights = Vec::new();
        for height in [1100., 760., 700., 640., 560., 500.] {
            cx.simulate_resize(size(px(1200.), px(height)));
            slide(cx);
            cx.update(|window, cx| {
                window.render_frame(cx);
                let (last, trash) = (window.find(last).bounds(), window.find("Trash").bounds());
                assert!(last.bottom() <= trash.top(), "{height} {last:?} {trash:?}");
                assert!(trash.bottom() <= px(height), "{height} {trash:?}");
                heights.push(trash.size.height);
            });
        }
        assert!(heights.is_sorted_by(|a, b| a >= b));
        assert_eq!(heights[0], px(67.));
    }
}

#[gpui_kit::test]
fn tables_and_tasks_are_created_and_filled(cx: &mut TestAppContext) {
    let (dir, _, cx) = open(cx);
    let read = |name: &str| fs::read_to_string(dir.path().join(name)).unwrap();
    for (label, keys) in [("Table", "a tab b tab tab c"), ("To-do", "a enter b")] {
        let at = tool(label, cx);
        cx.simulate_click(at, Modifiers::default());
        settle(cx);
        cx.simulate_keystrokes(keys);
        cx.simulate_keystrokes("escape");
        settle(cx);
        cx.simulate_keystrokes("escape");
        slide(cx);
    }
    let table = read("Table.md").replace([' ', '-'], "");
    assert_eq!(table, "|a|b||\n||||\n|c|||\n||||\n");
    assert_eq!(read("To-do.md"), "- [ ] a\n- [ ] b\n");
}

#[gpui_kit::test]
fn the_bar_changes_a_table(cx: &mut TestAppContext) {
    let (dir, boards, cx) = open(cx);
    double_click(&boards, "Guest list.md", cx);
    settle(cx);
    assert!(!has_tool("Row", cx));
    cx.simulate_keystrokes("secondary-a backspace secondary-alt-0");
    cx.write_to_clipboard(ClipboardItem::new_string("|a|b|\n|-|-|\n|c|d|".into()));
    cx.simulate_keystrokes("secondary-v up up left");
    let text = |cx: &mut VisualTestContext| {
        cx.executor().advance_clock(Duration::from_secs(1));
        settle(cx);
        fs::read_to_string(dir.path().join("Guest list.md")).unwrap()
    };
    let cells = |cx: &mut VisualTestContext| text(cx).replace([' ', '-'], "");
    assert!(has_tool("Row", cx), "{}", text(cx));
    use_tool("Row", cx);
    use_tool("Column", cx);
    assert_eq!(cells(cx).lines().count(), 4, "{}", text(cx));
    assert_eq!(cells(cx).lines().next().unwrap().matches('|').count(), 4);
    use_tool("Delete row", cx);
    use_tool("Delete column", cx);
    assert_eq!(cells(cx).trim(), "|a|b|\n|||\n|c|d|");
}

#[gpui_kit::test]
fn the_bar_changes_the_text_being_edited(cx: &mut TestAppContext) {
    let (dir, boards, cx) = open(cx);
    let path = dir.path().join("Guest list.md");
    double_click(&boards, "Guest list.md", cx);
    let text = |cx: &mut VisualTestContext| {
        cx.executor().advance_clock(Duration::from_secs(1));
        settle(cx);
        fs::read_to_string(&path).unwrap()
    };
    cx.simulate_keystrokes("secondary-a");
    cx.simulate_input("one\ntwo");
    cx.simulate_keystrokes("secondary-a secondary-alt-0");
    use_tool("Bold", cx);
    assert_eq!(text(cx), "**one**\n\n**two**\n");
    use_tool("Bold", cx);
    use_tool("List", cx);
    assert_eq!(text(cx), "- one\n- two\n");
    use_tool("To-do", cx);
    assert_eq!(text(cx), "- [ ] one\n- [ ] two\n");
    use_tool("To-do", cx);
    cx.simulate_keystrokes("secondary-end shift-secondary-left");

    use_tool("Text style", cx);
    press("Highlight Pink", cx);
    let pink = "<mark style=\"background:#FFA4DE\">two</mark>";
    assert!(text(cx).to_lowercase().contains(&pink.to_lowercase()));
    press("Color Blue", cx);
    let blue = "<span style=\"color:#4EBAFD\">two</span>";
    assert!(text(cx).to_lowercase().contains(&blue.to_lowercase()));
    press("Color Blue", cx);
    assert!(text(cx).contains("<span"));
    press("Color Default", cx);
    press("Large heading", cx);
    assert_eq!(text(cx), "one\n\n# two\n");
    assert!(boards.read_with(cx, |boards, _| boards.open.is_none()));

    for (typed, link) in [
        ("a.com", "[two](https://a.com)"),
        ("../b", "[two](../b)"),
        ("", "two"),
    ] {
        use_tool("Link", cx);
        cx.simulate_keystrokes("secondary-a backspace");
        cx.simulate_input(typed);
        cx.simulate_keystrokes("enter");
        assert_eq!(text(cx), format!("one\n\n# {link}\n"));
    }
    use_tool("Link", cx);
    cx.simulate_keystrokes("escape");
    cx.simulate_input("three");
    use_tool("Text style", cx);
    cx.simulate_keystrokes("escape");
    assert!(boards.read_with(cx, |boards, _| boards.open.is_none()));
    use_tool("More options", cx);
    press("Inline code", cx);
    cx.simulate_input("x");
    assert_eq!(text(cx), "one\n\n# three`x`\n");
    cx.simulate_keystrokes("enter");
    use_tool("Insert", cx);
    press("Divider line", cx);
    assert_eq!(text(cx), "one\n\n# three`x`\n\n---\n\n\n");
    use_tool("Insert", cx);
    press("Link to board", cx);
    cx.simulate_input("ménu");
    settle(cx);
    cx.simulate_keystrokes("enter");
    cx.simulate_input("!");
    assert!(text(cx).ends_with("[Menu](./Menu)!\n"), "{}", text(cx));
    use_tool("Back", cx);
    assert!(!has_tool("Bold", cx));
}

#[gpui_kit::test]
fn the_look_of_a_line_changes_from_the_toolbar(cx: &mut TestAppContext) {
    let (dir, boards, cx) = open(cx);
    let at = boards.read_with(cx, |boards, cx| match &boards.page {
        Page::Board(canvas) => canvas.read(cx).line_middle("line-1"),
        Page::Problem(_) => panic!("the board is not open"),
    });
    cx.simulate_mouse_move(at, None, Modifiers::default());
    cx.simulate_click(at, Modifiers::default());
    settle(cx);
    for tool in ["Start", "End", "Dashed", "Weight"] {
        use_tool(tool, cx);
    }
    press("Thick", cx);
    use_tool("Color", cx);
    press("Red", cx);
    use_tool("More options", cx);
    press("Lock Position", cx);
    let line = || board::open(dir.path(), &[]).unwrap().lines.remove(0);
    let changed = line();
    assert_eq!(changed.arrow, board::Arrow::Start);
    assert_eq!(changed.weight, board::Weight::Thick);
    assert_eq!(changed.color, Some(0xff5757));
    assert!(changed.is_dashed && changed.is_locked);
    use_tool("More options", cx);
    press("Unlock Position", cx);
    assert!(!line().is_locked);
    for _ in 0..7 {
        cx.simulate_keystrokes("secondary-z");
        settle(cx);
    }
    let example = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/Garden Party");
    assert_eq!(line(), board::open(&example, &[]).unwrap().lines[0]);
}

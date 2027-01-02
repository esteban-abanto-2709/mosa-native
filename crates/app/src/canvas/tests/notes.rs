use std::prelude::v1::test;

use super::*;

#[test]
fn a_style_changes_the_size_and_an_unknown_one_does_not() {
    let placed = |style| {
        let sizes = (Some(250.0), Some(90.0));
        Placed::new(Card {
            width: sizes.0,
            height: sizes.1,
            color: Some(0xffd14d),
            style,
            ..card("One.md", 0.0, 0.0)
        })
    };
    let size = |style| {
        let card = placed(style);
        (card.width, card.height, card.paper().is_some())
    };
    assert_eq!(size(None), (250.0, Some(90.0), true));
    assert_eq!(size(Some(Style::Unknown)), (250.0, Some(90.0), true));
    assert_eq!(size(Some(Style::Heading)), (250.0, None, false));
    assert_eq!(size(Some(Style::Swatch)), (SWATCH_WIDTH, None, false));
    let (note, mut heading) = (placed(None), placed(Some(Style::Heading)));
    heading.sit(&note.seat());
    assert!(heading == note);
}

#[gpui_kit::test]
fn a_click_follows_the_links_of_a_note(cx: &mut TestAppContext) {
    let text = "[Web page](https://example.com/a)\n\n[File link](file:///C:/a.exe)\n\nplain";
    let (_dir, canvas, cx) = open_file(text, None, cx);
    canvas.update(cx, |canvas, _| canvas.cards[0].set_text(text.into()));
    settle(cx);
    let links = canvas.read_with(cx, |canvas, _| canvas.cards[0].page.link_spots());
    let (web, file) = (links[0], links[1]);
    let away = web + point(px(40.), px(0.));
    cx.update(|window, cx| window.drag(web, away, cx));
    assert_eq!(cx.opened_url(), None);
    settle(cx);
    let web = canvas.read_with(cx, |canvas, _| canvas.cards[0].page.link_spots()[0]);
    cx.simulate_click(web, Modifiers::shift());
    assert_eq!(cx.opened_url(), None);
    cx.simulate_click(web, Modifiers::default());
    assert_eq!(cx.opened_url().as_deref(), Some("https://example.com/a"));
    assert!(canvas.read_with(cx, |canvas, _| canvas.notice()).is_none());
    settle(cx);
    cx.simulate_click(file + (web - links[0]), Modifiers::default());
    assert!(canvas.read_with(cx, |canvas, _| canvas.notice()).is_some());
    assert_eq!(cx.opened_url().as_deref(), Some("https://example.com/a"));
}

#[gpui_kit::test]
fn typing_is_saved_after_a_pause_and_when_leaving(cx: &mut TestAppContext) {
    let (dir, canvas, cx) = open_file("one", None, cx);
    double_click(point(px(300.), px(60.)), cx);
    cx.simulate_input(" \u{f1}");
    cx.run_until_parked();
    assert_eq!(on_disk(&dir), "one");
    cx.executor()
        .advance_clock(std::time::Duration::from_secs(1));
    cx.run_until_parked();
    assert_eq!(on_disk(&dir), "one \u{f1}");

    cx.simulate_input(" **two**");
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert_eq!(on_disk(&dir), "one \u{f1} **two**");
    canvas.read_with(cx, |canvas, _| {
        assert!(canvas.editing.is_none());
        assert_eq!(canvas.cards[0].page.shown(), ["one \u{f1} two"]);
    });
}

fn typed(text: &str, keys: &[&str], cx: &mut TestAppContext) -> String {
    let (dir, _, cx) = open_file(text, None, cx);
    double_click(point(px(320.), px(60.)), cx);
    settle(cx);
    for key in keys {
        match key.strip_prefix('~') {
            Some(text) => cx.simulate_input(text),
            None => cx.simulate_keystrokes(key),
        }
    }
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    on_disk(&dir)
}

#[gpui_kit::test]
fn formats_are_written_without_seeing_symbols(cx: &mut TestAppContext) {
    let bold = ["ctrl-shift-left", "ctrl-b", "end", "~ !"];
    assert_eq!(typed("one two", &bold, cx), "one **two !**");
    let shift = ["ctrl-shift-left", "ctrl-shift-s", "ctrl-i"];
    assert_eq!(typed("one two", &shift, cx), "one ~~*two*~~");
    assert_eq!(typed("one", &["~ **two** x"], cx), "one **two** x");
    let undone = ["~ two", "ctrl-z", "ctrl-z", "ctrl-shift-z"];
    assert_eq!(typed("one", &undone, cx), "one two");
}

#[gpui_kit::test]
fn keys_move_the_caret_and_change_the_lines(cx: &mut TestAppContext) {
    let lines = [
        "enter", "~- two", "enter", "tab", "~three", "up", "home", "~x",
    ];
    assert_eq!(typed("one", &lines, cx), "one\n\n- xtwo\n  - three");
    let heading = ["ctrl-alt-1", "enter", "ctrl-shift-9", "~do"];
    assert_eq!(typed("one", &heading, cx), "# one\n\n- [ ] do");
    let words = [
        "shift-home",
        "ctrl-c",
        "right",
        "ctrl-v",
        "ctrl-a",
        "ctrl-x",
        "~z",
        "ctrl-v",
    ];
    assert_eq!(typed("**a** b", &words, cx), "z**a** b**a** b");
    let table = "| a | b |\n| --- | --- |\n| c | d |";
    let cells = ["tab", "~x", "tab", "tab", "tab", "~y", "down", "~end"];
    let filled = "| a | x |\n| --- | --- |\n| c | d |\n| y |  |\n\nend";
    assert_eq!(typed(table, &["home", "tab", "home"], cx), table);
    assert_eq!(
        typed(table, &["ctrl-home", "tab", "~x"], cx),
        table.replace('b', "x")
    );
    assert_eq!(
        typed(table, &[&["ctrl-home"], &cells[..]].concat(), cx),
        filled
    );
}

#[gpui_kit::test]
fn pasting_keeps_the_formats(cx: &mut TestAppContext) {
    let html = "<p>x <b>bold</b> <a href=\"https://a.com\">link</a></p><ul><li>one</li></ul>";
    let line = "<b>bold</b>";
    let mut paste = |text: &str, html: &str, keys: &[&str]| {
        crate::note::editor::COPIED.set(Some(html.into()));
        cx.write_to_clipboard(ClipboardItem::new_string("plain".into()));
        typed(text, &[&["secondary-end"], keys].concat(), cx)
    };
    let whole = "one x **bold** [link](https://a.com)\n\n- one";
    assert_eq!(paste("one ", html, &["secondary-v"]), whole);
    assert_eq!(paste("one ", line, &["secondary-v"]), "one **bold**");
    assert_eq!(paste("one ", html, &["secondary-shift-v"]), "one plain");
    assert_eq!(paste("one ", html, &["secondary-v", "secondary-z"]), "one ");
    assert_eq!(
        paste("```\none\n```", line, &["secondary-v"]),
        "```\noneplain\n```"
    );
    let table = "|a|b|\n|-|-|\n|c|d|";
    assert_eq!(
        paste(table, line, &["secondary-v"]),
        "|a|b|\n|-|-|\n|c|d**bold**|"
    );
    assert_eq!(
        paste(table, html, &["secondary-v"]),
        "|a|b|\n|-|-|\n|c|dplain|"
    );
    let (title, item) = ("<h2>T <i>x</i></h2>", "<ul><li>one <b>b</b></li></ul>");
    let seen = [
        paste("one ", title, &["secondary-v"]),
        paste("one ", item, &["secondary-v"]),
        paste("- one", item, &["secondary-v"]),
        paste("- one", item, &["enter", "secondary-v"]),
        paste("- one", html, &["enter", "secondary-v"]),
        paste("", title, &["secondary-v"]),
        paste(table, title, &["secondary-v"]),
        paste(table, item, &["secondary-v"]),
    ];
    let wanted = [
        "one T *x*",
        "one one **b**",
        "- oneone **b**",
        "- one\n- one **b**",
        "- one\n- x **bold** [link](https://a.com)\n\n  - one",
        "## T *x*",
        "|a|b|\n|-|-|\n|c|dT *x*|",
        "|a|b|\n|-|-|\n|c|done **b**|",
    ];
    assert_eq!(seen, wanted);
}

#[gpui_kit::test]
fn an_accent_is_composed_before_it_is_written(cx: &mut TestAppContext) {
    let (dir, canvas, cx) = open_file("one", None, cx);
    double_click(point(px(320.), px(60.)), cx);
    settle(cx);
    let editor = canvas.read_with(cx, |canvas, _| {
        canvas.editing.as_ref().unwrap().editor.clone()
    });
    cx.update(|window, cx| {
        editor.update(cx, |editor, cx| {
            editor.replace_and_mark_text_in_range(None, "\u{b4}", None, window, cx);
            assert_eq!(editor.marked_text_range(window, cx), Some(3..4));
            editor.replace_text_in_range(None, "\u{e1}", window, cx);
            assert_eq!(editor.marked_text_range(window, cx), None);
        });
    });
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert_eq!(on_disk(&dir), "one\u{e1}");
}

#[gpui_kit::test]
fn a_task_is_checked_with_a_click(cx: &mut TestAppContext) {
    let text = "Before\r\n\r\n* [ ] one\r\n* [X] **two**\r\n\r\n<!-- kept -->\r\n";
    let (dir, canvas, cx) = open_file(text, None, cx);
    canvas.update(cx, |canvas, _| {
        canvas.cards[0].set_text(text.replace("\r\n", "\n"))
    });
    settle(cx);
    let boxes = canvas.read_with(cx, |canvas, _| canvas.cards[0].page.task_spots());
    cx.simulate_click(boxes[0], Modifiers::default());
    cx.simulate_click(boxes[1], Modifiers::default());
    let is_free = canvas.read_with(cx, |canvas, _| {
        canvas.editing.is_none() && canvas.drag.is_none() && canvas.selected.is_empty()
    });
    assert!(is_free);
    cx.run_until_parked();
    let both = text.replace("[ ]", "[x]").replace("[X]", "[ ]");
    assert_eq!(on_disk(&dir), both);

    std::fs::write(dir.path().join("Note.md"), "- [ ] another\n").unwrap();
    cx.simulate_click(boxes[0], Modifiers::default());
    cx.run_until_parked();
    assert_eq!(on_disk(&dir), "- [ ] another\n");
    canvas.read_with(cx, |canvas, _| {
        assert_eq!(canvas.cards[0].page.shown(), ["another"]);
    });
}

#[gpui_kit::test]
fn opens_with_the_text_on_disk_and_leaves_it_alone(cx: &mut TestAppContext) {
    let (dir, canvas, cx) = open_file("from disk\r\nand\nmixed  \n", None, cx);
    double_click(point(px(60.), px(60.)), cx);
    assert!(canvas.read_with(cx, |canvas, _| canvas.is_editing(0)));
    cx.simulate_click(point(px(700.), px(500.)), Modifiers::default());
    cx.run_until_parked();

    assert!(canvas.read_with(cx, |canvas, _| canvas.editing.is_none()));
    assert_eq!(on_disk(&dir), "from disk\r\nand\nmixed  \n");
}

#[gpui_kit::test]
fn selecting_text_does_not_move_the_card(cx: &mut TestAppContext) {
    let (dir, canvas, cx) = open_file("one two three", None, cx);
    double_click(point(px(60.), px(60.)), cx);
    cx.update(|window, cx| window.drag(point(px(53.), px(62.)), point(px(330.), px(62.)), cx));
    cx.simulate_input("all");
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();

    assert_eq!(on_disk(&dir), "all");
    assert_eq!(spot(&canvas, 0, cx), (0.0, 0.0));
}

#[gpui_kit::test]
fn an_edited_note_is_left_alone_and_view_and_selection_stay(cx: &mut TestAppContext) {
    let (dir, canvas, cx) = open_file("one", None, cx);
    double_click(point(px(300.), px(60.)), cx);
    cx.simulate_input(" two");
    let view = canvas.read_with(cx, |canvas, _| canvas.view);
    let mut note = card("Note.md", 50.0, 50.0);
    note.content = Content::Note("theirs".into());
    refresh(&canvas, vec![card("New.md", 0.0, 300.0), note.clone()], cx);
    cx.simulate_input(" three");
    canvas.read_with(cx, |canvas, _| {
        assert!(canvas.is_editing(1));
        assert_eq!(canvas.view, view);
        assert_eq!(canvas.cards[1].spot, Spot { x: 0.0, y: 0.0 });
    });

    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert_eq!(on_disk(&dir), "one two three");
    assert_eq!(selected(&canvas, cx), ["Note.md"]);
    refresh(&canvas, vec![note], cx);
    assert_eq!(spot(&canvas, 0, cx), (50.0, 50.0));
    assert_eq!(selected(&canvas, cx), ["Note.md"]);
    refresh(&canvas, vec![card("New.md", 0.0, 300.0)], cx);
    assert!(selected(&canvas, cx).is_empty());
}

#[gpui_kit::test]
fn the_board_follows_the_caret(cx: &mut TestAppContext) {
    let (_dir, canvas, cx) = open_file("one", None, cx);
    double_click(point(px(300.), px(60.)), cx);
    let before = canvas.read_with(cx, |canvas, _| canvas.view.corner.y);
    cx.simulate_input(&"\n".repeat(200));
    settle(cx);
    let corner = canvas.read_with(cx, |canvas, _| canvas.view.corner.y);
    assert!(corner > before + 2000.0, "{corner}");
}

#[gpui_kit::test]
fn a_fixed_height_scrolls_but_control_always_zooms(cx: &mut TestAppContext) {
    let text = "line\n".repeat(60);
    let (_dir, canvas, cx) = open_file(&text, Some(200.0), cx);
    let at = point(px(60.), px(60.));
    double_click(at, cx);
    let view = canvas.read_with(cx, |canvas, _| canvas.view);
    settle(cx);
    let caret = |cx: &mut VisualTestContext| {
        settle(cx);
        canvas.read_with(cx, |canvas, cx| {
            let editing = canvas.editing.as_ref().unwrap();
            editing.editor.read(cx).caret().unwrap().top()
        })
    };
    let top = caret(cx);
    scroll(cx, at, -100.0, false);
    assert_eq!(canvas.read_with(cx, |canvas, _| canvas.view), view);
    assert_eq!(caret(cx), top - px(100.));
    scroll(cx, at, 100.0, true);
    assert!(canvas.read_with(cx, |canvas, _| canvas.view.zoom) > view.zoom);
}

#[gpui_kit::test]
fn a_note_grows_only_if_its_text_used_to_fit(cx: &mut TestAppContext) {
    let (dir, canvas, cx) = open_file("one", Some(100.0), cx);
    let resized = Move {
        name: "Note.md".into(),
        height: Some(Height::Fixed(100)),
        ..Default::default()
    };
    board::save_moves(dir.path(), &[resized]).unwrap();
    let mut type_lines = |count: usize| {
        double_click(point(px(300.), px(60.)), cx);
        cx.simulate_input(&"\n".repeat(count));
        settle(cx);
        settle(cx);
        cx.simulate_input("end");
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        settle(cx);
        let height = canvas.read_with(cx, |canvas, _| canvas.cards[0].drawn_height);
        (size_on_disk(&dir).1, height)
    };
    assert_eq!(type_lines(2), (Some(100.0), 100.0));
    assert_eq!(
        type_lines(6),
        (None, 9.0 * LINE_HEIGHT + 8.0 * 8.0 + 2.0 * PADDING)
    );
    assert!(on_disk(&dir).ends_with("end"));
}

#[gpui_kit::test]
fn a_cut_note_keeps_its_height(cx: &mut TestAppContext) {
    let (dir, canvas, cx) = open_file(&"line\n".repeat(20), Some(100.0), cx);
    double_click(point(px(60.), px(60.)), cx);
    cx.simulate_input("\n\n\n");
    settle(cx);
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    let height = canvas.read_with(cx, |canvas, _| canvas.cards[0].height);
    assert_eq!(height, Some(100.0));
    assert!(!dir.path().join("board.json").exists());
}

use std::prelude::v1::test;

use super::*;

fn saved_tags(folder: &Path, name: &str) -> Vec<String> {
    let mut cards = board::read(folder).unwrap().into_iter();
    cards.find(|card| card.name == name).unwrap().tags
}

fn tag_states(boards: &Entity<Boards>, cx: &mut VisualTestContext) -> Vec<(String, Toggled)> {
    boards.read_with(cx, |boards, cx| match &boards.open {
        Some(Open::Tags { menu, .. }) => menu.read(cx).states(cx),
        _ => Vec::new(),
    })
}

fn read_tags(cx: &mut VisualTestContext) {
    for _ in 0..3 {
        cx.executor().advance_clock(PAUSE);
        settle(cx);
    }
}

#[gpui_kit::test]
fn cards_are_tagged_from_the_toolbar_and_undone(cx: &mut TestAppContext) {
    let (dir, boards, cx) = open(cx);
    select(&boards, &["Guest list.md", "Menu"], cx);
    click("Tags", cx);
    let state = |name: &str, state| (name.to_string(), state);
    assert_eq!(tag_states(&boards, cx), [state("People", Toggled::Mixed)]);
    click("tag People", cx);
    assert_eq!(tag_states(&boards, cx), [state("People", Toggled::True)]);
    cx.simulate_input("  por  aprobar");
    keys("enter", cx);
    cx.simulate_input("PÉOPLE");
    keys("enter", cx);
    for name in ["Guest list.md", "Menu"] {
        assert_eq!(saved_tags(dir.path(), name), ["People", "por aprobar"]);
    }
    read_tags(cx);
    let list = board::list_tags(dir.path()).list;
    assert_eq!(list.len(), 2);
    let shown = boards.read_with(cx, |boards, cx| boards.tags.read(cx).all().to_vec());
    assert_eq!(shown, list);

    click("tag People", cx);
    assert_eq!(saved_tags(dir.path(), "Menu"), ["por aprobar"]);
    keys("escape", cx);
    assert!(tag_states(&boards, cx).is_empty());
    keys("secondary-z secondary-z secondary-z", cx);
    assert_eq!(saved_tags(dir.path(), "Guest list.md"), ["People"]);
    assert!(saved_tags(dir.path(), "Menu").is_empty());
}

#[gpui_kit::test]
fn a_click_on_the_badge_opens_the_tags_of_its_card(cx: &mut TestAppContext) {
    let (dir, boards, cx) = open(cx);
    let badge = |cx: &mut VisualTestContext| {
        boards.read_with(cx, |boards, cx| match &boards.page {
            Page::Board(canvas) => canvas.read(cx).chosen_badge().unwrap().center(),
            Page::Problem(problem) => panic!("{problem}"),
        })
    };
    select(&boards, &["Guest list.md"], cx);
    let at = badge(cx);
    select(&boards, &["Menu"], cx);
    cx.simulate_click(at, Modifiers::default());
    settle(cx);
    assert_eq!(selected(&boards, cx)[0], ["Guest list.md"]);
    assert_eq!(tag_states(&boards, cx).len(), 1);
    click("tag People", cx);
    assert!(saved_tags(dir.path(), "Guest list.md").is_empty());
    assert_eq!(tag_states(&boards, cx).len(), 0);
    cx.simulate_input("Late");
    keys("enter", cx);
    assert_eq!(saved_tags(dir.path(), "Guest list.md"), ["Late"]);
    cx.simulate_click(at, Modifiers::default());
    settle(cx);
    assert!(boards.read_with(cx, |boards, _| boards.open.is_none()));
}

#[gpui_kit::test]
fn a_tag_is_renamed_recolored_and_deleted_in_every_board(cx: &mut TestAppContext) {
    let (dir, boards, cx) = open(cx);
    let menu = dir.path().join("Menu");
    let layout = r#"{ "cards": [{ "name": "Drinks.md", "x": 0, "y": 0, "tags": ["people"] }] }"#;
    fs::write(menu.join("board.json"), layout).unwrap();
    let both = || {
        let first = saved_tags(dir.path(), "Guest list.md");
        [first, saved_tags(&menu, "Drinks.md")].map(|tags| tags.join(","))
    };
    let color = |name: &str| {
        let list = board::list_tags(dir.path()).list;
        board::find_tag(&list, name).unwrap().color
    };
    select(&boards, &["Guest list.md", "Welcome.md"], cx);
    click("Tags", cx);
    cx.simulate_input("Late");
    keys("enter", cx);

    click("edit People", cx);
    keys("secondary-a", cx);
    cx.simulate_input("LÁTE");
    keys("enter", cx);
    assert_eq!(both(), ["People,Late", "people"]);
    keys("secondary-a", cx);
    cx.simulate_input("Guests");
    keys("enter", cx);
    assert_eq!(both(), ["Guests,Late", "Guests"]);
    assert_eq!(tag_states(&boards, cx).len(), 2);

    let before = color("Guests");
    click("edit Guests", cx);
    click("Teal", cx);
    assert_eq!(color("Guests"), 0x62dbc8);
    click("delete-tag", cx);
    assert_eq!(both(), ["Late", ""]);
    assert_eq!(tag_states(&boards, cx).len(), 1);

    keys("escape", cx);
    keys("secondary-z", cx);
    assert_eq!(both(), ["Guests,Late", "Guests"]);
    assert_eq!(color("Guests"), 0x62dbc8);
    keys("secondary-z secondary-z", cx);
    assert_eq!(
        (both(), color("People")),
        (["People,Late", "People"].map(String::from), before)
    );
    keys("secondary-y", cx);
    assert_eq!(both(), ["Guests,Late", "Guests"]);

    fs::write(menu.join("board.json"), "{ broken").unwrap();
    keys("secondary-y secondary-y", cx);
    let told = notice(&boards, cx).unwrap();
    assert!(told.contains("Menu"), "{told}");
    assert_eq!(saved_tags(dir.path(), "Guest list.md"), ["Guests", "Late"]);
    fs::write(menu.join("board.json"), layout).unwrap();
    keys("secondary-y", cx);
    assert_eq!(saved_tags(dir.path(), "Guest list.md"), ["Late"]);
}

#[gpui_kit::test]
fn the_panel_takes_to_the_tagged_cards_of_every_board(cx: &mut TestAppContext) {
    let (dir, boards, cx) = open(cx);
    let menu = dir.path().join("Menu");
    let layout = r#"{ "cards": [{ "name": "Drinks.md", "x": 0, "y": 0, "tags": ["people"] }],
        "columns": [{ "id": "c", "x": 900, "y": 0, "cards": [], "tags": ["People", "Idea"] }] }"#;
    fs::write(menu.join("board.json"), layout).unwrap();
    boards.update(cx, |boards, cx| {
        boards.tags.update(cx, |it, cx| it.read(cx))
    });
    read_tags(cx);
    click("browse-tags", cx);
    assert_eq!(panel(&boards, cx), ["Idea 1", "People 3"]);
    click("show People", cx);
    let all = [":Guest list", "Menu:Drinks", "Menu:Untitled"];
    assert_eq!(panel(&boards, cx), all);

    click("card Menu/Drinks.md", cx);
    assert_eq!(path(&boards, cx), "Menu");
    assert_eq!(selected(&boards, cx)[0], ["Drinks.md"]);
    assert_eq!(panel(&boards, cx), all);
    click("column Menu/c", cx);
    assert_eq!(selected(&boards, cx)[1], ["c"]);
    click("card /Guest list.md", cx);
    assert_eq!(path(&boards, cx), "");
    assert_eq!(selected(&boards, cx)[0], ["Guest list.md"]);

    select(&boards, &["Guest list.md"], cx);
    click("Tags", cx);
    boards.update(cx, |boards, cx| boards.tags.update(cx, |_, cx| cx.notify()));
    settle(cx);
    let states: Vec<_> = tag_states(&boards, cx).into_iter().map(|it| it.1).collect();
    assert_eq!(states, [Toggled::False, Toggled::True]);
    click("tag People", cx);
    read_tags(cx);
    assert_eq!(panel(&boards, cx), all[1..]);
    click("edit Idea", cx);
    click("browse-tag", cx);
    assert_eq!(panel(&boards, cx), ["Menu:Untitled"]);
    click("all-tags", cx);
    assert_eq!(panel(&boards, cx), ["Idea 1", "People 2"]);
    click("close-tags", cx);
    assert!(boards.read_with(cx, |boards, _| boards.side_panel.is_none()));
}

#[gpui_kit::test]
fn a_tag_written_by_another_program_shows_up_in_the_panel(cx: &mut TestAppContext) {
    let (dir, boards, cx) = open(cx);
    cx.executor().allow_parking();
    boards.update_in(cx, |boards, window, cx| boards.watch(window, cx));
    click("browse-tags", cx);
    until("the tags are read", cx, |cx| {
        panel(&boards, cx) == ["People 1"]
    });
    let file = dir.path().join("board.json");
    let layout = fs::read_to_string(&file).unwrap();
    fs::write(
        &file,
        layout.replace("\"People\"", "\"People\", \"Propuesta\""),
    )
    .unwrap();
    until("the new tag", cx, |cx| {
        panel(&boards, cx) == ["People 1", "Propuesta 1"]
    });
    fs::write(dir.path().join(".mosa/tags.json"), "{ broken").unwrap();
    until("the damaged file is reported", cx, |cx| {
        boards.read_with(cx, |boards, cx| boards.tags.read(cx).problem().is_some())
    });
    let kept = fs::read_to_string(dir.path().join(".mosa/tags.json")).unwrap();
    assert_eq!(kept, "{ broken");
    assert_eq!(panel(&boards, cx), ["People 1", "Propuesta 1"]);
}

use std::prelude::v1::test;

use board::{End, Line};

use super::*;

fn page(boards: &Entity<Boards>, cx: &mut VisualTestContext) -> Entity<Canvas> {
    boards.read_with(cx, |boards, _| match &boards.page {
        Page::Board(canvas) => canvas.clone(),
        Page::Problem(problem) => panic!("{problem}"),
    })
}

fn chosen(boards: &Entity<Boards>, cx: &mut VisualTestContext) -> [Vec<String>; 3] {
    let mut chosen = selected(boards, cx);
    chosen.iter_mut().for_each(|names| names.sort());
    chosen
}

fn saved(dir: &TempDir, board: &str) -> Contents {
    board::open(&dir.path().join(board), &[]).unwrap()
}

fn spot_in(contents: &Contents, name: &str) -> (f64, f64) {
    let mut cards = contents.cards.iter();
    cards
        .find(|card| card.name == name)
        .unwrap()
        .position
        .unwrap()
}

#[gpui_kit::test]
fn duplicated_cards_keep_their_look_and_the_line_between(cx: &mut TestAppContext) {
    let (dir, boards, cx) = open(cx);
    let before = layout(&dir);
    select(&boards, &["Welcome.md", "Guest list.md"], cx);
    keys("secondary-d", cx);
    let names = ["Guest list 2.md", "Welcome 2.md"];
    let [cards, _, lines] = chosen(&boards, cx);
    assert_eq!(cards, names);
    let now = saved(&dir, "");
    let find = |name: &str| now.cards.iter().find(|card| card.name == name).unwrap();
    assert_eq!(find("Welcome 2.md").color, Some(0xffe08a));
    assert_eq!(find("Welcome 2.md").width, Some(340.0));
    assert_eq!(find("Guest list 2.md").tags, ["People"]);
    assert_eq!(spot_in(&now, "Welcome 2.md"), (110.0, 90.0));
    assert_eq!(spot_in(&now, "Guest list 2.md"), (510.0, 90.0));
    let line = now.lines.last().unwrap();
    assert_eq!(lines, std::slice::from_ref(&line.id));
    assert_eq!(line.from, End::Card("Welcome 2.md".into()));
    assert_eq!(line.to, End::Card("Guest list 2.md".into()));

    keys("secondary-z", cx);
    assert_eq!(layout(&dir), before);
    assert!(!dir.path().join("Welcome 2.md").exists());
    assert_eq!(board::read_trash(dir.path()).unwrap().len(), 2);
    keys("secondary-y", cx);
    let again = saved(&dir, "");
    assert_eq!((again.cards.len(), again.lines.len()), (9, 3));
    assert!(dir.path().join("Welcome 2.md").exists());
}

fn choose_line(boards: &Entity<Boards>, id: &str, cx: &mut VisualTestContext) {
    keys("escape", cx);
    let at = page(boards, cx).read_with(cx, |canvas, _| canvas.line_middle(id));
    cx.simulate_click(at, Modifiers::default());
    cx.update(|window, cx| window.render_frame(cx));
    assert_eq!(chosen(boards, cx)[2], [id]);
}

fn line(dir: &TempDir, board: &str) -> Line {
    saved(dir, board).lines.pop().unwrap()
}

#[gpui_kit::test]
fn a_line_is_duplicated_on_its_own(cx: &mut TestAppContext) {
    let (dir, boards, cx) = open(cx);
    choose_line(&boards, "line-1", cx);
    keys("secondary-d", cx);
    let copy = line(&dir, "");
    assert_eq!(copy.color, Some(0x4c9ff0));
    assert_eq!(copy.from, End::Card("Welcome.md".into()));
    assert_eq!(chosen(&boards, cx)[2], [copy.id]);
    assert_eq!(saved(&dir, "").cards.len(), 7);
    keys("secondary-z", cx);
    assert_eq!(saved(&dir, "").lines.len(), 2);
    keys("secondary-y", cx);
    assert_eq!(saved(&dir, "").lines.len(), 3);
}

fn mouse_to(x: f32, y: f32, cx: &mut VisualTestContext) {
    cx.simulate_mouse_move(point(px(x), px(y)), None, Modifiers::default());
}

fn spot_at(boards: &Entity<Boards>, x: f32, y: f32, cx: &mut VisualTestContext) -> (f64, f64) {
    let (view, _) = shown(boards, cx);
    let origin = page(boards, cx).read_with(cx, |canvas, _| canvas.corner());
    let spot = view.to_canvas(Spot {
        x: f64::from(x - f32::from(origin.x)),
        y: f64::from(y - f32::from(origin.y)),
    });
    (spot.x.round(), spot.y.round())
}

#[gpui_kit::test]
fn cards_are_copied_to_another_board_as_many_times_as_wanted(cx: &mut TestAppContext) {
    let (dir, boards, cx) = open(cx);
    let home = layout(&dir);
    select(&boards, &["Welcome.md", "Guest list.md"], cx);
    keys("secondary-c", cx);
    assert_eq!(layout(&dir), home);
    enter(&boards, "Menu", cx);
    mouse_to(500., 400., cx);
    let (x, y) = spot_at(&boards, 500., 400., cx);
    keys("secondary-v", cx);
    let menu = saved(&dir, "Menu");
    assert_eq!(spot_in(&menu, "Welcome.md"), (x, y));
    assert_eq!(spot_in(&menu, "Guest list.md"), (x + 400.0, y));
    assert_eq!(chosen(&boards, cx)[0], ["Guest list.md", "Welcome.md"]);
    assert_eq!(menu.lines.len(), 1);
    keys("secondary-v", cx);
    assert!(dir.path().join("Menu/Welcome 2.md").exists());
    assert_eq!(layout(&dir), home);
    keys("secondary-z secondary-z", cx);
    assert_eq!(saved(&dir, "Menu").cards.len(), 1);
}

#[gpui_kit::test]
fn a_copied_board_brings_what_is_inside_but_never_goes_inside_itself(cx: &mut TestAppContext) {
    let (dir, boards, cx) = open(cx);
    select(&boards, &["Menu"], cx);
    keys("secondary-c", cx);
    mouse_to(200., 600., cx);
    keys("secondary-v", cx);
    assert!(dir.path().join("Menu 2/Drinks.md").exists());
    assert_eq!(saved(&dir, "").cards.len(), 8);
    enter(&boards, "Menu", cx);
    keys("secondary-v", cx);
    assert!(notice(&boards, cx).unwrap().contains("inside itself"));
    assert_eq!(saved(&dir, "Menu").cards.len(), 1);
}

#[gpui_kit::test]
fn the_last_thing_copied_is_pasted_and_what_is_gone_is_told(cx: &mut TestAppContext) {
    let (dir, boards, cx) = open(cx);
    select(&boards, &["Welcome.md"], cx);
    keys("secondary-c", cx);
    let copied = cx.read_from_clipboard().unwrap();
    mouse_to(900., 600., cx);
    cx.write_to_clipboard(ClipboardItem::new_string("https://example.com".into()));
    keys("secondary-v", cx);
    assert_eq!(chosen(&boards, cx)[0], ["example.com.link"]);

    cx.write_to_clipboard(copied.clone());
    fs::rename(dir.path().join("Welcome.md"), dir.path().join("Hi.md")).unwrap();
    keys("secondary-v", cx);
    assert!(
        notice(&boards, cx)
            .unwrap()
            .contains("Welcome.md is no longer")
    );
    fs::rename(dir.path().join("Hi.md"), dir.path().join("Welcome.md")).unwrap();
    select(&boards, &["Welcome.md"], cx);
    keys("delete", cx);
    fs::write(dir.path().join("Welcome.md"), "another").unwrap();
    keys("secondary-v", cx);
    assert!(notice(&boards, cx).unwrap().contains("Copy them again"));
    assert!(!dir.path().join("Welcome 2.md").exists());

    let other = ("mosa-cards", "1", "C:/Other");
    let other = ClipboardItem::new_string_with_json_metadata("Note.md".into(), other);
    cx.write_to_clipboard(other);
    keys("secondary-v", cx);
    assert!(
        notice(&boards, cx)
            .unwrap()
            .contains("the project they were copied from")
    );
    assert!(!dir.path().join("Note.md").exists());
}

#[gpui_kit::test]
fn a_line_pasted_on_another_board_is_loose(cx: &mut TestAppContext) {
    let (dir, boards, cx) = open(cx);
    choose_line(&boards, "line-1", cx);
    keys("secondary-c", cx);
    mouse_to(200., 600., cx);
    keys("secondary-v", cx);
    assert_eq!(line(&dir, "").from, End::Card("Welcome.md".into()));
    enter(&boards, "Menu", cx);
    keys("secondary-v", cx);
    let pasted = line(&dir, "Menu");
    assert!(pasted.ends().iter().all(|end| end.is_loose()));
    assert_eq!(pasted.color, Some(0x4c9ff0));
    keys("secondary-z", cx);
    assert!(saved(&dir, "Menu").lines.is_empty());
}

#[gpui_kit::test]
fn the_shortcuts_act_on_the_text_being_edited(cx: &mut TestAppContext) {
    let (dir, boards, cx) = open(cx);
    double_click(&boards, "Welcome.md", cx);
    settle(cx);
    keys("secondary-a secondary-c secondary-d", cx);
    let text = cx.read_from_clipboard().unwrap().text().unwrap();
    assert!(text.len() > "Welcome.md".len());
    keys("secondary-v escape", cx);
    assert_eq!(saved(&dir, "").cards.len(), 7);
}

#[gpui_kit::test]
fn cut_cards_go_to_another_board_once_and_undo_brings_them_back(cx: &mut TestAppContext) {
    let (dir, boards, cx) = open(cx);
    let (home, menu) = (layout(&dir), saved(&dir, "Menu"));
    select(&boards, &["Welcome.md", "Piñata.md"], cx);
    keys("secondary-x", cx);
    assert_eq!(layout(&dir), home);
    page(&boards, cx).read_with(cx, |canvas, cx| {
        assert!(canvas.is_cut_out("Piñata.md", cx) && !canvas.is_cut_out("Menu", cx));
    });
    enter(&boards, "Menu", cx);
    mouse_to(500., 400., cx);
    let (x, y) = spot_at(&boards, 500., 400., cx);
    keys("secondary-v", cx);
    let there = saved(&dir, "Menu");
    assert_eq!(spot_in(&there, "Welcome.md"), (x, y));
    assert_eq!(spot_in(&there, "Piñata.md"), (x + 760.0, y + 40.0));
    assert_eq!(chosen(&boards, cx)[0], ["Piñata.md", "Welcome.md"]);
    assert!(!dir.path().join("Welcome.md").exists());
    let left = saved(&dir, "");
    assert_eq!((left.cards.len(), left.lines.len()), (5, 1));

    keys("secondary-v", cx);
    assert!(notice(&boards, cx).is_some());
    assert_eq!(saved(&dir, "Menu"), there);

    keys("secondary-z", cx);
    assert_eq!(layout(&dir), home);
    assert_eq!(saved(&dir, "Menu"), menu);
    assert_eq!(names(&boards, cx), ["Drinks.md"]);
    keys("secondary-y", cx);
    assert_eq!(saved(&dir, "Menu"), there);
    assert_eq!(names(&boards, cx).len(), 3);
    keys("secondary-z", cx);
    go_home(cx);
    settle(cx);
    assert_eq!(names(&boards, cx).len(), 7);
}

#[gpui_kit::test]
fn cut_cards_only_change_place_on_the_same_board(cx: &mut TestAppContext) {
    let (dir, boards, cx) = open(cx);
    let home = layout(&dir);
    select(&boards, &["Welcome.md"], cx);
    keys("secondary-x", cx);
    mouse_to(700., 600., cx);
    let at = spot_at(&boards, 700., 600., cx);
    keys("secondary-v", cx);
    let now = saved(&dir, "");
    assert_eq!(spot_in(&now, "Welcome.md"), at);
    assert_eq!((now.cards.len(), now.lines.len()), (7, 2));
    assert_eq!(chosen(&boards, cx)[0], ["Welcome.md"]);
    keys("secondary-z", cx);
    assert_eq!(layout(&dir), home);
}

#[gpui_kit::test]
fn escape_cancels_a_cut(cx: &mut TestAppContext) {
    let (dir, boards, cx) = open(cx);
    let home = layout(&dir);
    select(&boards, &["Welcome.md"], cx);
    keys("secondary-x escape", cx);
    page(&boards, cx).read_with(cx, |canvas, cx| {
        assert!(!canvas.is_cut_out("Welcome.md", cx));
    });
    keys("secondary-v", cx);
    assert!(notice(&boards, cx).is_some());
    assert_eq!(layout(&dir), home);
}

#[gpui_kit::test]
fn a_cut_line_leaves_its_cards_on_another_board(cx: &mut TestAppContext) {
    let (dir, boards, cx) = open(cx);
    let home = layout(&dir);
    choose_line(&boards, "line-2", cx);
    keys("secondary-x", cx);
    enter(&boards, "Menu", cx);
    keys("secondary-v", cx);
    let moved = line(&dir, "Menu");
    assert!(moved.ends().iter().all(|end| end.is_loose()));
    assert_eq!(moved.label.as_deref(), Some("Same table?"));
    assert_eq!(saved(&dir, "").lines.len(), 1);
    keys("secondary-z", cx);
    assert_eq!(layout(&dir), home);
    assert!(saved(&dir, "Menu").lines.is_empty());
}

#[gpui_kit::test]
fn a_cut_board_can_be_opened_where_it_was_pasted(cx: &mut TestAppContext) {
    let (dir, boards, cx) = open(cx);
    fs::create_dir(dir.path().join("Plans")).unwrap();
    write_position(dir.path(), "Plans", 700);
    look(&boards, cx);
    enter(&boards, "Menu", cx);
    go_home(cx);
    settle(cx);
    select(&boards, &["Menu"], cx);
    keys("secondary-x", cx);
    enter(&boards, "Plans", cx);
    keys("secondary-v", cx);
    assert!(dir.path().join("Plans/Menu/Drinks.md").exists());
    enter(&boards, "Menu", cx);
    assert_eq!(path(&boards, cx), "Plans/Menu");
    assert_eq!(names(&boards, cx), ["Drinks.md"]);
}

#[gpui_kit::test]
fn a_cut_that_fails_changes_nothing_and_can_be_tried_again(cx: &mut TestAppContext) {
    let (dir, boards, cx) = open(cx);
    let home = layout(&dir);
    select(&boards, &["Welcome.md"], cx);
    keys("secondary-x", cx);
    enter(&boards, "Menu", cx);
    let file = dir.path().join("Menu/board.json");
    let good = fs::read(&file).unwrap();
    fs::write(&file, "{").unwrap();
    keys("secondary-v", cx);
    assert!(notice(&boards, cx).unwrap().contains("Couldn't paste"));
    assert_eq!(layout(&dir), home);
    fs::write(&file, good).unwrap();
    keys("secondary-v", cx);
    assert!(dir.path().join("Menu/Welcome.md").exists());
}

fn hold_over(from: Point<Pixels>, to: Point<Pixels>, cx: &mut VisualTestContext) {
    cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
    for at in [from + point(px(10.), px(10.)), to] {
        cx.simulate_mouse_move(at, MouseButton::Left, Modifiers::default());
    }
    cx.update(|window, cx| window.render_frame(cx));
}

fn drop_on(boards: &Entity<Boards>, name: &str, target: &str, cx: &mut VisualTestContext) {
    let (from, to) = (grip(boards, name, cx), grip(boards, target, cx));
    hold_over(from, to, cx);
    let to = grip(boards, target, cx);
    cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
    settle(cx);
}

fn aimed(boards: &Entity<Boards>, cx: &mut VisualTestContext) -> Option<String> {
    page(boards, cx).read_with(cx, |canvas, _| canvas.aimed_board())
}

fn count(boards: &Entity<Boards>, name: &str, cx: &mut VisualTestContext) -> String {
    page(boards, cx).read_with(cx, |canvas, _| canvas.board_count(name))
}

fn unsorted(dir: &TempDir, board: &str) -> Vec<String> {
    let cards = saved(dir, board).cards.into_iter();
    let cards = cards.filter(|card| card.position.is_none());
    cards.map(|card| card.name).collect()
}

fn edit_layout(dir: &TempDir, edit: impl FnOnce(&mut serde_json::Value)) {
    let mut saved = serde_json::from_str(&layout(dir)).unwrap();
    edit(&mut saved);
    fs::write(dir.path().join("board.json"), saved.to_string()).unwrap();
}

fn reread(boards: &Entity<Boards>, cx: &mut VisualTestContext) {
    look(boards, cx);
    wait(cx);
    settle(cx);
}

#[gpui_kit::test]
fn cards_dropped_on_a_board_wait_in_its_tray(cx: &mut TestAppContext) {
    let (dir, boards, cx) = open(cx);
    let (home, menu) = (layout(&dir), saved(&dir, "Menu"));
    select(&boards, &["Rain plan.md", "Piñata.md"], cx);
    assert_eq!(count(&boards, "Menu", cx), "1 card");
    drop_on(&boards, "Piñata.md", "Menu", cx);
    assert_eq!(aimed(&boards, cx), None);
    assert_eq!(count(&boards, "Menu", cx), "3 cards");
    assert_eq!(names(&boards, cx).len(), 5);
    assert!(!dir.path().join("Rain plan.md").exists());
    assert_eq!(unsorted(&dir, "Menu"), ["Piñata.md", "Rain plan.md"]);
    let there = saved(&dir, "Menu");
    let rain = there.cards.iter().find(|card| card.name == "Rain plan.md");
    let comment = rain.unwrap().comment.as_deref();
    assert_eq!(comment, Some("Ask who has the key"));

    keys("secondary-z", cx);
    assert_eq!(layout(&dir), home);
    assert_eq!(saved(&dir, "Menu"), menu);
    assert_eq!(count(&boards, "Menu", cx), "1 card");
    assert_eq!(names(&boards, cx).len(), 7);
    keys("secondary-y", cx);
    assert_eq!(saved(&dir, "Menu"), there);
    assert_eq!(count(&boards, "Menu", cx), "3 cards");
    assert_eq!(names(&boards, cx).len(), 5);
}

#[gpui_kit::test]
fn undo_returns_a_dropped_card_with_its_line(cx: &mut TestAppContext) {
    let (dir, boards, cx) = open(cx);
    let (home, before) = (layout(&dir), shown(&boards, cx));
    drop_on(&boards, "Guest list.md", "Menu", cx);
    let lines = |cx: &mut VisualTestContext| {
        page(&boards, cx).read_with(cx, |canvas, _| canvas.line_ids().len())
    };
    assert_eq!((lines(cx), saved(&dir, "").lines.len()), (1, 1));
    keys("secondary-z", cx);
    assert_eq!(layout(&dir), home);
    assert_eq!(shown(&boards, cx), before);
    assert_eq!(lines(cx), 2);
}

#[gpui_kit::test]
fn the_board_under_the_mouse_is_highlighted(cx: &mut TestAppContext) {
    let (dir, boards, cx) = open(cx);
    let home = layout(&dir);
    let (from, to) = (grip(&boards, "Piñata.md", cx), grip(&boards, "Menu", cx));
    hold_over(from, to, cx);
    assert_eq!(aimed(&boards, cx).as_deref(), Some("Menu"));
    cx.simulate_mouse_move(from, MouseButton::Left, Modifiers::default());
    assert_eq!(aimed(&boards, cx), None);
    cx.simulate_mouse_up(from, MouseButton::Left, Modifiers::default());
    settle(cx);
    assert_eq!(layout(&dir), home);
}

#[gpui_kit::test]
fn a_locked_card_stays_and_a_locked_board_takes_the_others(cx: &mut TestAppContext) {
    let (dir, boards, cx) = open(cx);
    edit_layout(&dir, |saved| {
        for index in [2, 4] {
            saved["cards"][index]["locked"] = true.into();
        }
    });
    reread(&boards, cx);
    let before = spot(&boards, "Piñata.md", cx);
    select(&boards, &["Piñata.md", "Rain plan.md"], cx);
    drop_on(&boards, "Rain plan.md", "Menu", cx);
    assert_eq!(unsorted(&dir, "Menu"), ["Rain plan.md"]);
    assert_eq!(spot(&boards, "Piñata.md", cx), before);
    drop_on(&boards, "Piñata.md", "Menu", cx);
    assert!(dir.path().join("Piñata.md").exists());
}

#[gpui_kit::test]
fn cards_move_between_a_column_and_a_board_inside_it(cx: &mut TestAppContext) {
    let (dir, boards, cx) = open(cx);
    edit_layout(&dir, |saved| {
        saved["columns"] = serde_json::json!([
            { "id": "c", "title": "One", "x": 800, "y": 40, "above": "Rain plan.md", "cards": ["Piñata.md", "Menu", "Rain plan.md"] }
        ]);
    });
    reread(&boards, cx);
    let (home, before) = (saved(&dir, ""), shown(&boards, cx));
    select(&boards, &["Rain plan.md", "Piñata.md"], cx);
    drop_on(&boards, "Piñata.md", "Menu", cx);
    assert_eq!(unsorted(&dir, "Menu"), ["Piñata.md", "Rain plan.md"]);
    assert_eq!(saved(&dir, "").columns[0].cards, ["Menu"]);
    keys("secondary-z", cx);
    assert_eq!(saved(&dir, ""), home);
    assert_eq!(shown(&boards, cx), before);
}

#[gpui_kit::test]
fn a_board_goes_into_another_and_can_be_opened_there(cx: &mut TestAppContext) {
    let (dir, boards, cx) = open(cx);
    fs::create_dir(dir.path().join("Plans")).unwrap();
    write_position(dir.path(), "Plans", 700);
    reread(&boards, cx);
    drop_on(&boards, "Menu", "Plans", cx);
    assert_eq!(count(&boards, "Plans", cx), "1 board");
    assert_eq!(unsorted(&dir, "Plans"), ["Menu"]);
    assert!(dir.path().join("Plans/Menu/Drinks.md").exists());
}

#[gpui_kit::test]
fn a_drop_that_fails_leaves_the_cards_where_they_were(cx: &mut TestAppContext) {
    let (dir, boards, cx) = open(cx);
    let (home, before) = (layout(&dir), shown(&boards, cx));
    fs::write(dir.path().join("Menu/board.json"), "{").unwrap();
    drop_on(&boards, "Guest list.md", "Menu", cx);
    let problem = notice(&boards, cx).unwrap();
    assert!(problem.contains("Couldn't move to the board"), "{problem}");
    wait(cx);
    assert_eq!(layout(&dir), home);
    assert_eq!(shown(&boards, cx), before);
}

#[gpui_kit::test]
fn cards_dropped_with_a_column_stay_on_the_board(cx: &mut TestAppContext) {
    let (dir, boards, cx) = open(cx);
    edit_layout(&dir, |saved| {
        saved["columns"] =
            serde_json::json!([{ "id": "c", "title": "One", "x": 80, "y": 560, "cards": [] }]);
    });
    reread(&boards, cx);
    select(&boards, &["Piñata.md"], cx);
    keys("secondary-a", cx);
    let menu = grip(&boards, "Menu", cx);
    cx.simulate_click(menu, Modifiers::shift());
    cx.simulate_modifiers_change(Modifiers::default());
    assert_eq!(selected(&boards, cx)[1], ["c"]);
    drop_on(&boards, "Piñata.md", "Menu", cx);
    assert_eq!(saved(&dir, "").cards.len(), 7);
    assert_eq!(unsorted(&dir, "Menu"), Vec::<String>::new());
}

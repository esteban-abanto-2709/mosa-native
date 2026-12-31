use std::prelude::v1::test;

use gpui_kit::base::test_support::snapshots;

use super::convert::{COLUMN, party};
use super::*;

const MENU: &str = "popup-menu";

pub(super) fn page(boards: &Entity<Boards>, cx: &mut VisualTestContext) -> Entity<Canvas> {
    boards.read_with(cx, |boards, _| match &boards.page {
        Page::Board(canvas) => canvas.clone(),
        Page::Problem(problem) => panic!("{problem}"),
    })
}

fn right_click(at: Point<Pixels>, cx: &mut VisualTestContext) {
    cx.simulate_mouse_down(at, MouseButton::Right, Modifiers::default());
    cx.simulate_mouse_up(at, MouseButton::Right, Modifiers::default());
    settle(cx);
}

fn open_on(boards: &Entity<Boards>, name: &str, cx: &mut VisualTestContext) {
    let at = grip(boards, name, cx);
    right_click(at, cx);
}

pub(super) fn on_column(boards: &Entity<Boards>, cx: &mut VisualTestContext) -> Point<Pixels> {
    at_spot(boards, (COLUMN.0 + 100.0, COLUMN.1 + 20.0), cx)
}

pub(super) fn on_line(boards: &Entity<Boards>, cx: &mut VisualTestContext) -> Point<Pixels> {
    let (x, y) = page(boards, cx).read_with(cx, |canvas, _| canvas.middle_of_line("line-1"));
    at_spot(boards, (x, y), cx)
}

pub(super) fn at_spot(
    boards: &Entity<Boards>,
    (x, y): (f64, f64),
    cx: &mut VisualTestContext,
) -> Point<Pixels> {
    settle(cx);
    let (view, _) = shown(boards, cx);
    let at = view.to_screen(Spot { x, y });
    let corner = page(boards, cx).read_with(cx, |canvas, _| canvas.corner());
    corner + point(px(at.x as f32), px(at.y as f32))
}

pub(super) fn is_open(cx: &mut VisualTestContext) -> bool {
    settle(cx);
    cx.update(|window, _| window.try_find(MENU).is_some())
}

fn items(cx: &mut VisualTestContext) -> Vec<(String, Point<Pixels>)> {
    settle(cx);
    let all = cx.update(|window, _| snapshots(window));
    let items = all.iter().filter(|it| it.role() == Some(Role::MenuItem));
    let named = items.filter_map(|it| Some((it.label()?.into(), it.bounds().center())));
    let mut named: Vec<_> = named.collect();
    named.sort_by(|(_, a), (_, b)| f32::from(a.y).total_cmp(&b.y.into()));
    named
}

fn actions(cx: &mut VisualTestContext) -> Vec<String> {
    items(cx).into_iter().map(|(label, _)| label).collect()
}

fn choose(label: &str, cx: &mut VisualTestContext) {
    let items = items(cx);
    let (_, at) = items.iter().find(|(name, _)| name == label).unwrap();
    cx.simulate_mouse_move(*at, None, Modifiers::default());
    cx.simulate_click(*at, Modifiers::default());
    settle(cx);
}

#[gpui_kit::test]
fn each_selection_shows_only_its_actions(cx: &mut TestAppContext) {
    let (_dir, boards, cx) = party(|_| {}, cx);
    open_on(&boards, "Guest list.md", cx);
    let card = actions(cx);
    let expected = [
        "Cut",
        "Copy",
        "Duplicate",
        "Create Synced Copy",
        "Move to Board",
        "Move to Trash",
        "Bring to Front",
        "Send to Back",
        "Convert to Heading",
        "Convert to Document",
        "Lock Position",
    ];
    assert_eq!(card, expected);
    assert_eq!(selected(&boards, cx), only("Guest list.md"));
    keys("escape", cx);
    assert!(!is_open(cx));
    assert_eq!(selected(&boards, cx), only("Guest list.md"));

    let at = on_line(&boards, cx);
    right_click(at, cx);
    let expected = ["Cut", "Copy", "Duplicate", "Move to Trash", "Lock Position"];
    assert_eq!(actions(cx), expected);
    assert_eq!(selected(&boards, cx)[2], ["line-1"]);
    choose("Lock Position", cx);

    let at = on_column(&boards, cx);
    right_click(at, cx);
    let expected = [
        "Bring to Front",
        "Send to Back",
        "Convert to Board",
        "Lock Position",
    ];
    assert_eq!(actions(cx), expected);
    assert_eq!(selected(&boards, cx)[1], ["c"]);
    keys("escape", cx);

    let at = on_line(&boards, cx);
    right_click(at, cx);
    assert!(actions(cx).contains(&"Unlock Position".to_string()));
}

#[gpui_kit::test]
fn an_action_is_for_everything_selected(cx: &mut TestAppContext) {
    let (dir, boards, cx) = open(cx);
    let before = layout(&dir);
    let names = ["Welcome.md", "Guest list.md", "Piñata.md"];
    select(&boards, &names, cx);
    open_on(&boards, "Guest list.md", cx);
    choose("Lock Position", cx);
    assert!(!is_open(cx));
    let contents = board::open(dir.path(), &[]).unwrap();
    let locked = contents.cards.iter().filter(|card| card.is_locked);
    let locked: Vec<_> = locked.map(|card| card.name.as_str()).collect();
    assert_eq!(locked, names);
    keys("secondary-z", cx);
    assert_eq!(layout(&dir), before);

    open_on(&boards, "Rain plan.md", cx);
    assert_eq!(selected(&boards, cx), only("Rain plan.md"));
}

#[gpui_kit::test]
fn the_menu_does_the_same_as_the_shortcuts(cx: &mut TestAppContext) {
    let (dir, boards, cx) = open(cx);
    let before = layout(&dir);
    open_on(&boards, "Piñata.md", cx);
    choose("Duplicate", cx);
    assert!(dir.path().join("Piñata 2.md").exists());
    keys("secondary-z", cx);
    assert_eq!(layout(&dir), before);

    open_on(&boards, "Piñata.md", cx);
    choose("Move to Trash", cx);
    assert!(!dir.path().join("Piñata.md").exists());
    keys("secondary-z", cx);
    assert_eq!(layout(&dir), before);

    open_on(&boards, "Piñata.md", cx);
    choose("Cut", cx);
    let is_cut = |canvas: &Canvas, cx: &App| canvas.is_cut_out("Piñata.md", cx);
    assert!(page(&boards, cx).read_with(cx, is_cut));
    open_on(&boards, "Piñata.md", cx);
    choose("Copy", cx);
    assert!(!page(&boards, cx).read_with(cx, is_cut));
}

#[gpui_kit::test]
fn the_keys_move_in_the_menu_and_not_the_cards(cx: &mut TestAppContext) {
    let (dir, boards, cx) = open(cx);
    let before = layout(&dir);
    open_on(&boards, "Piñata.md", cx);
    keys("left right delete", cx);
    assert!(is_open(cx));
    assert_eq!(layout(&dir), before);
    keys("up enter", cx);
    assert!(!is_open(cx));
    let contents = board::open(dir.path(), &[]).unwrap();
    let mut cards = contents.cards.iter();
    assert!(cards.any(|card| card.name == "Piñata.md" && card.is_locked));
    keys("secondary-z", cx);
    assert_eq!(layout(&dir), before);
}

#[gpui_kit::test]
fn a_click_outside_only_closes_it(cx: &mut TestAppContext) {
    let (_dir, boards, cx) = open(cx);
    let empty = at_spot(&boards, (450.0, 260.0), cx);
    right_click(empty, cx);
    assert!(!is_open(cx));

    open_on(&boards, "Welcome.md", cx);
    let other = grip(&boards, "Guest list.md", cx);
    cx.simulate_click(other + point(px(200.), px(0.)), Modifiers::default());
    assert!(!is_open(cx));
    assert_eq!(selected(&boards, cx), only("Welcome.md"));

    open_on(&boards, "Welcome.md", cx);
    right_click(empty + point(px(300.), px(0.)), cx);
    assert!(!is_open(cx));
}

#[gpui_kit::test]
fn the_whole_menu_is_seen_near_the_edges(cx: &mut TestAppContext) {
    let (_dir, boards, cx) = open(cx);
    let window = cx.update(|window, _| window.viewport_size());
    let from = grip(&boards, "Rain plan.md", cx);
    let to = point(window.width - px(20.), window.height - px(20.));
    page(&boards, cx).update(cx, |canvas, cx| {
        let (mut view, _) = canvas.shown();
        view.pan((to.x - from.x).into(), (to.y - from.y).into());
        canvas.look_from(view, cx);
    });
    let at = grip(&boards, "Rain plan.md", cx);
    right_click(at, cx);
    let menu = cx.update(|window, _| window.find(MENU).bounds());
    assert!(menu.left() >= px(0.) && menu.top() >= px(0.));
    assert_eq!(menu.bottom_right(), at);
}

fn unsorted(dir: &TempDir, board: &str) -> Vec<String> {
    let cards = board::open(&dir.path().join(board), &[]).unwrap().cards;
    let cards = cards.into_iter().filter(|card| card.position.is_none());
    cards.map(|card| card.name).collect()
}

fn point_at(label: &str, cx: &mut VisualTestContext) {
    let items = items(cx);
    let (_, at) = items.iter().find(|(name, _)| name == label).unwrap();
    cx.simulate_mouse_move(*at, None, Modifiers::default());
    settle(cx);
}

#[gpui_kit::test]
fn cards_go_to_a_board_of_the_second_menu(cx: &mut TestAppContext) {
    let (dir, boards, cx) = open(cx);
    let before = layout(&dir);
    select(&boards, &["Rain plan.md", "Piñata.md"], cx);
    open_on(&boards, "Piñata.md", cx);
    point_at("Move to Board", cx);
    let shown = actions(cx);
    assert!(shown.contains(&"Menu".into()) && !shown.contains(&"Parent board".into()));
    choose("Menu", cx);
    assert!(!is_open(cx));
    assert_eq!(unsorted(&dir, "Menu"), ["Piñata.md", "Rain plan.md"]);
    assert!(!dir.path().join("Piñata.md").exists());
    keys("secondary-z", cx);
    assert_eq!(layout(&dir), before);
    assert!(dir.path().join("Piñata.md").exists());
}

#[gpui_kit::test]
fn cards_go_to_the_parent_board_with_the_keys(cx: &mut TestAppContext) {
    let (dir, boards, cx) = open(cx);
    enter(&boards, "Menu", cx);
    open_on(&boards, "Drinks.md", cx);
    keys("down down down down down right", cx);
    assert!(actions(cx).contains(&"Parent board".into()));
    keys("enter", cx);
    assert!(!is_open(cx));
    assert_eq!(unsorted(&dir, ""), ["Drinks.md"]);
    assert!(!dir.path().join("Menu/Drinks.md").exists());
    keys("secondary-z", cx);
    assert!(dir.path().join("Menu/Drinks.md").exists());
    assert!(unsorted(&dir, "").is_empty());
}

#[gpui_kit::test]
fn a_board_with_nowhere_to_go_does_not_offer_it(cx: &mut TestAppContext) {
    let (_dir, boards, cx) = open(cx);
    open_on(&boards, "Menu", cx);
    let shown = actions(cx);
    assert!(shown.contains(&"Cut".into()) && !shown.contains(&"Move to Board".into()));
}

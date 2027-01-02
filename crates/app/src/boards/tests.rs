mod archive;
mod card_menu;
mod clip;
mod comments;
mod convert;
mod create;
mod disk;
mod documents;
mod export;
mod guest;
mod images;
mod look;
mod navigation;
mod pan;
mod screen_reader;
mod search;
mod shortcuts;
mod synced;
mod tags;
mod titles;
mod toolbar;
mod trash;
mod undo;
mod view;

use std::fs;

use gpui_kit::accesskit::Toggled;
use gpui_kit::base::Root;
use gpui_kit::test::TestWindowExt;
use tempfile::TempDir;

use std::path::Path;

use super::trail::Level;
use super::travel::Visit;
use super::*;
use crate::canvas::Crumb;
use crate::canvas::RenamedBoard;
use crate::canvas::geometry::{Spot, View};
use crate::canvas::grid::snap;
use crate::canvas::history::Way;
use crate::theme::{self, Choice};

fn copy(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for file in fs::read_dir(from).unwrap() {
        let file = file.unwrap();
        let target = to.join(file.file_name());
        if file.path().is_dir() {
            copy(&file.path(), &target);
        } else {
            fs::copy(file.path(), target).unwrap();
        }
    }
}

fn open(cx: &mut TestAppContext) -> (TempDir, Entity<Boards>, &mut VisualTestContext) {
    cx.update(gpui_kit::init);
    cx.update(crate::note::editor::init);
    let dir = tempfile::tempdir().unwrap();
    let example = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/Garden Party");
    copy(&example, dir.path());
    let root = dir.path().to_path_buf();
    let contents = board::open(&root, &[]).unwrap();
    let mut boards = None;
    let (_, cx) = cx.add_window_view(|window, cx| {
        let view = cx.new(|cx| Boards::new(root, contents, window, cx));
        boards = Some(view.clone());
        Root::new(view, window, cx)
    });
    let boards = boards.unwrap();
    cx.update(|window, cx| window.render_frame(cx));
    (dir, boards, cx)
}

fn grip(boards: &Entity<Boards>, name: &str, cx: &mut VisualTestContext) -> Point<Pixels> {
    cx.update(|window, cx| window.render_frame(cx));
    boards.read_with(cx, |boards, cx| match &boards.page {
        Page::Board(canvas) => canvas.read(cx).grip(name),
        Page::Problem(problem) => panic!("{problem}"),
    })
}

fn double_click(boards: &Entity<Boards>, name: &str, cx: &mut VisualTestContext) {
    let position = grip(boards, name, cx);
    for click_count in [1, 2] {
        cx.simulate_event(MouseDownEvent {
            position,
            button: MouseButton::Left,
            click_count,
            ..Default::default()
        });
        cx.simulate_event(MouseUpEvent {
            position,
            button: MouseButton::Left,
            click_count,
            ..Default::default()
        });
    }
}

fn enter(boards: &Entity<Boards>, name: &str, cx: &mut VisualTestContext) {
    double_click(boards, name, cx);
    settle(cx);
}

fn click_path(x: f32, cx: &mut VisualTestContext) {
    cx.update(|window, cx| window.render_frame(cx));
    cx.simulate_click(
        point(px(x), windows::TITLE_BAR + px(22.)),
        Modifiers::default(),
    );
}

fn go_home(cx: &mut VisualTestContext) {
    click_path(54., cx);
}

fn settle(cx: &mut VisualTestContext) {
    cx.run_until_parked();
    cx.update(|window, cx| window.render_frame(cx));
}

fn drag(boards: &Entity<Boards>, name: &str, by: (f32, f32), cx: &mut VisualTestContext) {
    let from = grip(boards, name, cx);
    let to = from + point(px(by.0), px(by.1));
    cx.update(|window, cx| window.drag(from, to, cx));
}

fn path(boards: &Entity<Boards>, cx: &mut VisualTestContext) -> String {
    boards.read_with(cx, |boards, _| boards.path.join("/"))
}

fn problem(boards: &Entity<Boards>, cx: &mut VisualTestContext) -> Option<SharedString> {
    boards.read_with(cx, |boards, _| match &boards.page {
        Page::Problem(problem) => Some(problem.clone()),
        Page::Board(_) => None,
    })
}

fn shown(boards: &Entity<Boards>, cx: &mut VisualTestContext) -> (View, Vec<(String, Spot)>) {
    boards.read_with(cx, |boards, cx| match &boards.page {
        Page::Board(canvas) => canvas.read(cx).shown(),
        Page::Problem(problem) => panic!("{problem}"),
    })
}

fn spot(boards: &Entity<Boards>, name: &str, cx: &mut VisualTestContext) -> (f64, f64) {
    let (_, cards) = shown(boards, cx);
    let (_, spot) = cards.iter().find(|(card, _)| card == name).unwrap();
    (spot.x, spot.y)
}

fn names(boards: &Entity<Boards>, cx: &mut VisualTestContext) -> Vec<String> {
    let (_, cards) = shown(boards, cx);
    cards.into_iter().map(|(name, _)| name).collect()
}

fn write_position(folder: &Path, name: &str, x: i64) {
    let name = name.into();
    let moved = board::Move {
        name,
        x,
        ..Default::default()
    };
    board::save_moves(folder, &[moved]).unwrap();
}

fn scroll(at: Point<Pixels>, y: f32, control: bool, cx: &mut VisualTestContext) {
    cx.simulate_event(ScrollEvent {
        position: at,
        delta: ScrollDelta::Pixels(point(px(0.), px(y))),
        modifiers: Modifiers {
            control,
            ..Default::default()
        },
        ..Default::default()
    });
    settle(cx);
}

fn trouble(boards: &Entity<Boards>, cx: &mut VisualTestContext) -> Option<SharedString> {
    boards.read_with(cx, |boards, cx| match &boards.page {
        Page::Board(canvas) => canvas.read(cx).trouble(),
        Page::Problem(problem) => panic!("{problem}"),
    })
}

fn wait(cx: &mut VisualTestContext) {
    for _ in 0..20 {
        cx.executor().advance_clock(READ_AGAIN);
        cx.run_until_parked();
    }
    settle(cx);
}

fn look(boards: &Entity<Boards>, cx: &mut VisualTestContext) {
    boards.update_in(cx, |boards, window, cx| boards.look(PAUSE, window, cx));
}

fn until(what: &str, cx: &mut VisualTestContext, is_done: impl Fn(&mut VisualTestContext) -> bool) {
    for _ in 0..200 {
        std::thread::sleep(Duration::from_millis(10));
        cx.executor().advance_clock(PAUSE);
        settle(cx);
        if is_done(cx) {
            return;
        }
    }
    panic!("it never happened: {what}");
}

fn tool(label: &'static str, cx: &mut VisualTestContext) -> Point<Pixels> {
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.find(label).bounds().center()
    })
}

fn has_tool(label: &'static str, cx: &mut VisualTestContext) -> bool {
    slide(cx);
    cx.update(|window, _| window.try_find(label).is_some())
}

fn slide(cx: &mut VisualTestContext) {
    settle(cx);
    cx.executor().advance_clock(Duration::from_millis(400));
    settle(cx);
}

fn use_tool(label: &'static str, cx: &mut VisualTestContext) {
    slide(cx);
    let at = tool(label, cx);
    cx.simulate_click(at, Modifiers::default());
    settle(cx);
}

fn pull(id: &'static str, by: (f32, f32), cx: &mut VisualTestContext) {
    settle(cx);
    cx.update(|window, cx| {
        let from = window.find(id).bounds().center();
        window.drag(from, from + point(px(by.0), px(by.1)), cx);
    });
    settle(cx);
}

fn press(id: &'static str, cx: &mut VisualTestContext) {
    settle(cx);
    cx.update(|window, cx| window.click(id, cx));
    settle(cx);
}

fn is_editing(boards: &Entity<Boards>, cx: &mut VisualTestContext) -> bool {
    settle(cx);
    boards.read_with(cx, |boards, _| boards.image_editor.is_some())
}

fn select(boards: &Entity<Boards>, names: &[&str], cx: &mut VisualTestContext) {
    for (index, name) in names.iter().enumerate() {
        let at = grip(boards, name, cx);
        let modifiers = Modifiers {
            shift: index > 0,
            ..Modifiers::default()
        };
        cx.simulate_click(at, modifiers);
    }
    slide(cx);
}

fn drag_tool(label: &'static str, to: Point<Pixels>, cx: &mut VisualTestContext) {
    let from = tool(label, cx);
    cx.update(|window, cx| window.drag(from, to, cx));
    settle(cx);
}

fn wait_for_double_click(cx: &mut VisualTestContext) {
    cx.executor()
        .advance_clock(std::time::Duration::from_millis(300));
    settle(cx);
}

fn click_board_name(boards: &Entity<Boards>, name: &str, cx: &mut VisualTestContext) {
    let at = grip(boards, name, cx) + point(px(0.), px(54.));
    cx.simulate_click(at, Modifiers::default());
    settle(cx);
}

fn click_card(boards: &Entity<Boards>, name: &str, cx: &mut VisualTestContext) {
    let at = grip(boards, name, cx) + point(px(10.), px(10.));
    cx.simulate_click(at, Modifiers::default());
    settle(cx);
}

fn new_board(typed: &str, key: &str, cx: &mut VisualTestContext) {
    drag_tool("Board", point(px(700.), px(620.)), cx);
    cx.simulate_input(typed);
    keys(key, cx);
}

fn delete(boards: &Entity<Boards>, name: &str, cx: &mut VisualTestContext) {
    click_card(boards, name, cx);
    cx.simulate_keystrokes("delete");
    settle(cx);
}

fn click(id: impl Into<ElementId>, cx: &mut VisualTestContext) {
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.click(id, cx);
    });
    settle(cx);
}

fn menu(dir: &TempDir) -> board::Card {
    let mut cards = board::read(dir.path()).unwrap().into_iter();
    cards.find(|card| card.name == "Menu").unwrap()
}

fn layout(dir: &TempDir) -> String {
    fs::read_to_string(dir.path().join("board.json")).unwrap()
}

fn keys(keys: &str, cx: &mut VisualTestContext) {
    cx.simulate_keystrokes(keys);
    settle(cx);
}

fn notice(boards: &Entity<Boards>, cx: &mut VisualTestContext) -> Option<SharedString> {
    boards.read_with(cx, |boards, cx| match &boards.page {
        Page::Board(canvas) => canvas.read(cx).notice(),
        Page::Problem(problem) => panic!("{problem}"),
    })
}

fn is_searching(boards: &Entity<Boards>, cx: &mut VisualTestContext) -> bool {
    boards.read_with(cx, |boards, _| boards.search.is_some())
}

fn search_and_enter(typed: &str, cx: &mut VisualTestContext) {
    keys("secondary-k", cx);
    cx.simulate_input(typed);
    settle(cx);
    keys("enter", cx);
    for _ in 0..12 {
        cx.update(|window, cx| {
            window.simulate_next_frame(cx);
            window.render_frame(cx);
        });
        settle(cx);
    }
}

fn selected(boards: &Entity<Boards>, cx: &mut VisualTestContext) -> [Vec<String>; 3] {
    boards.read_with(cx, |boards, cx| match &boards.page {
        Page::Board(canvas) => canvas.read(cx).chosen(),
        Page::Problem(problem) => panic!("{problem}"),
    })
}

fn only(card: &str) -> [Vec<String>; 3] {
    [vec![card.into()], vec![], vec![]]
}

fn panel(boards: &Entity<Boards>, cx: &mut VisualTestContext) -> Vec<String> {
    boards.read_with(cx, |boards, cx| match &boards.side_panel {
        Some(SidePanel::Tags(panel)) => panel.read(cx).rows(cx),
        Some(SidePanel::Comments(panel)) => panel.read(cx).rows(),
        None => Vec::new(),
    })
}

mod conflicts;
mod files;
mod mouse;
mod notes;
mod undo;
mod view;

use gpui_kit::test::TestWindowExt;

use super::card::{CARD_WIDTH, PADDING, SWATCH_WIDTH};
use board::Content;

use board::{Height, Move, Place};

use super::geometry::FIT;
use super::history::Way;
use super::*;
use crate::note::LINE_HEIGHT;
use board::Style;

impl Canvas {
    pub fn shown(&self) -> (View, Vec<(String, Spot)>) {
        let cards = self.cards.iter().map(|card| (card.name.clone(), card.spot));
        (self.view, cards.collect())
    }

    pub fn notice(&self) -> Option<SharedString> {
        self.notice.clone()
    }

    pub fn trouble(&self) -> Option<SharedString> {
        self.trouble.clone()
    }

    pub fn aimed_board(&self) -> Option<String> {
        self.drop_board.clone()
    }

    pub fn board_count(&self, name: &str) -> String {
        let look = self
            .index_of(name)
            .and_then(|at| self.cards[at].look.as_ref());
        look.unwrap().count.to_string()
    }

    pub fn note(&self, name: &str) -> (String, Place) {
        let card = &self.cards[self.index_of(name).unwrap()];
        (card.text.clone(), card.place.clone())
    }

    pub fn line_ids(&self) -> Vec<String> {
        self.lines.iter().map(|line| line.id.clone()).collect()
    }

    pub fn grip(&self, name: &str) -> Point<Pixels> {
        let card = self.cards.iter().find(|card| card.name == name).unwrap();
        let at = self.view.to_screen(card.spot);
        let (x, y) = if card.look.is_some() {
            (72., 40.)
        } else if card.place.comment.is_some() {
            (30., 10.)
        } else {
            (10., 10.)
        };
        self.bounds.origin + point(px(at.x as f32 + x), px(at.y as f32 + y))
    }
}

impl Canvas {
    pub fn chosen(&self) -> [Vec<String>; 3] {
        [&self.selected, &self.selected_columns, &self.selected_lines]
            .map(|chosen| chosen.iter().cloned().collect())
    }

    pub fn compact(&self, name: &str) -> Option<(String, SharedString, f64, f64)> {
        let card = &self.cards[self.index_of(name)?];
        let area = card.drawn_or_guessed_area();
        let words = (card.title().to_string(), card.detail());
        card.is_compact()
            .then_some((words.0, words.1, area.w, area.h))
    }

    pub fn is_editing_note(&self) -> bool {
        self.editing.is_some()
    }

    pub fn corner(&self) -> Point<Pixels> {
        self.bounds.origin
    }

    pub fn middle_of_line(&self, id: &str) -> (f64, f64) {
        let area = self.line_area(id).unwrap();
        (area.x + area.w / 2.0, area.y + area.h / 2.0)
    }

    pub fn off_center(&self) -> f64 {
        let cards = self.selected_cards().map(Placed::drawn_area);
        let columns = self.chosen_columns().map(|it| self.column_area(it));
        let lines = self.selected_lines.iter();
        let lines = lines.filter_map(|id| self.line_area(id));
        let area = cards.chain(columns).chain(lines).next().unwrap();
        let middle = self.view.to_screen(Spot {
            x: area.x + area.w / 2.0,
            y: area.y + area.h / 2.0,
        });
        let Size { width, height } = self.bounds.size;
        middle.distance(Spot {
            x: f64::from(width) / 2.0,
            y: f64::from(height) / 2.0,
        })
    }
}

fn card(name: &str, x: f64, y: f64) -> Card {
    Card {
        name: name.into(),
        content: Content::Note("A note".into()),
        position: Some((x, y)),
        width: None,
        height: None,
        color: None,
        style: None,
        tags: Vec::new(),
        comment: None,
        is_locked: false,
    }
}

fn open(cx: &mut TestAppContext) -> (Entity<Canvas>, &mut VisualTestContext) {
    cx.update(gpui_kit::init);
    cx.update(crate::note::editor::init);
    let folder = PathBuf::from("no such folder");
    let cards = vec![card("Below.md", 0.0, 0.0), card("Above.md", 100.0, 20.0)];
    let (canvas, cx) = cx.add_window_view(|window, cx| {
        let saver = cx.new(|_| Saver::default());
        let images = cx.new(|_| Images::default());
        Canvas::new(folder.clone(), folder, cards, saver, images, window, cx)
    });
    cx.update(|window, cx| window.render_frame(cx));
    (canvas, cx)
}

fn spot(canvas: &Entity<Canvas>, index: usize, cx: &mut VisualTestContext) -> (f64, f64) {
    canvas.read_with(cx, |canvas, _| {
        let spot = canvas.cards[index].spot;
        (spot.x, spot.y)
    })
}

fn scroll(cx: &mut VisualTestContext, at: Point<Pixels>, y: f32, control: bool) {
    cx.simulate_event(ScrollEvent {
        position: at,
        delta: ScrollDelta::Pixels(point(px(0.), px(y))),
        modifiers: Modifiers {
            control,
            ..Default::default()
        },
        ..Default::default()
    });
}

fn open_file<'a>(
    text: &str,
    height: Option<f64>,
    cx: &'a mut TestAppContext,
) -> (tempfile::TempDir, Entity<Canvas>, &'a mut VisualTestContext) {
    cx.update(gpui_kit::init);
    cx.update(crate::note::editor::init);
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("Note.md"), text).unwrap();
    let mut note = card("Note.md", 0.0, 0.0);
    note.height = height;
    let (folder, cards) = (dir.path().to_path_buf(), vec![note]);
    let (canvas, cx) = cx.add_window_view(|window, cx| {
        let saver = cx.new(|_| Saver::default());
        let images = cx.new(|_| Images::default());
        Canvas::new(folder.clone(), folder, cards, saver, images, window, cx)
    });
    cx.update(|window, cx| window.render_frame(cx));
    (dir, canvas, cx)
}

fn double_click(at: Point<Pixels>, cx: &mut VisualTestContext) {
    for click_count in [1, 2] {
        cx.simulate_event(MouseDownEvent {
            position: at,
            button: MouseButton::Left,
            click_count,
            ..Default::default()
        });
        cx.simulate_event(MouseUpEvent {
            position: at,
            button: MouseButton::Left,
            click_count,
            ..Default::default()
        });
    }
    cx.run_until_parked();
    settle(cx);
}

fn settle(cx: &mut VisualTestContext) {
    for _ in 0..3 {
        cx.update(|window, cx| {
            window.simulate_next_frame(cx);
            window.render_frame(cx);
        });
    }
}

fn on_disk(dir: &tempfile::TempDir) -> String {
    std::fs::read_to_string(dir.path().join("Note.md")).unwrap()
}

fn refresh(canvas: &Entity<Canvas>, cards: Vec<Card>, cx: &mut VisualTestContext) {
    canvas.update(cx, |canvas, cx| canvas.refresh(cards, cx));
    cx.update(|window, cx| window.render_frame(cx));
}

fn selected(canvas: &Entity<Canvas>, cx: &mut VisualTestContext) -> Vec<String> {
    canvas.read_with(cx, |canvas, _| {
        let mut names: Vec<_> = canvas.selected.iter().cloned().collect();
        names.sort();
        names
    })
}

fn size_on_disk(dir: &tempfile::TempDir) -> (Option<f64>, Option<f64>) {
    let card = &board::read(dir.path()).unwrap()[0];
    (card.width, card.height)
}

fn open_three(
    cx: &mut TestAppContext,
) -> (tempfile::TempDir, Entity<Canvas>, &mut VisualTestContext) {
    cx.update(gpui_kit::init);
    cx.update(crate::note::editor::init);
    let dir = tempfile::tempdir().unwrap();
    let mut moves = Vec::new();
    for (name, y) in [("A.md", 0), ("B.md", 100), ("C.md", 200)] {
        std::fs::write(dir.path().join(name), "A note").unwrap();
        moves.push(Move {
            name: name.into(),
            y,
            ..Default::default()
        });
    }
    board::save_moves(dir.path(), &moves).unwrap();
    let folder = dir.path().to_path_buf();
    let cards = board::read(&folder).unwrap();
    let (canvas, cx) = cx.add_window_view(|window, cx| {
        let saver = cx.new(|_| Saver::default());
        let images = cx.new(|_| Images::default());
        Canvas::new(folder.clone(), folder, cards, saver, images, window, cx)
    });
    cx.update(|window, cx| window.render_frame(cx));
    (dir, canvas, cx)
}

fn layout(dir: &tempfile::TempDir) -> String {
    std::fs::read_to_string(dir.path().join("board.json")).unwrap()
}

fn keys(keys: &str, cx: &mut VisualTestContext) {
    cx.simulate_keystrokes(keys);
    cx.run_until_parked();
    cx.update(|window, cx| window.render_frame(cx));
}

fn view(canvas: &Entity<Canvas>, cx: &mut VisualTestContext) -> View {
    canvas.read_with(cx, |canvas, _| canvas.view)
}

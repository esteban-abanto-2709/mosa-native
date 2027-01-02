use gpui_kit::component::ActiveTheme;
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::Canvas;
use super::card::Placed;
use super::clip::FADED;
use super::columns::Slot;
use super::draw::{SELECTION_WIDTH, draw_still, selection_ring};
use super::files::draw_link;
use super::geometry::Spot;
use super::mouse::{Action, Drag, Grabbed, Pressed, adds_to_selection};
use crate::i18n::tr;
use crate::panels::{draw_header, draw_panel, header_button, title};
use crate::theme::palette;

const WIDTH: f64 = 279.0;
pub(super) const DROP_OFFSET: f64 = 20.0;
const GAP: f64 = 20.0;
const ROW_SPACE: f32 = 6.0;
pub(super) const SLOT: Slot = Slot {
    width: WIDTH,
    is_hidden: true,
    is_in_tray: true,
};

#[derive(Default)]
pub(super) struct Tray {
    pub(super) is_open: bool,
    pub(super) is_aimed: bool,
    pub(super) area: Bounds<Pixels>,
    scroll: ScrollHandle,
}

impl Tray {
    pub(super) fn new(cards: &[Placed]) -> Self {
        Self {
            is_open: !cards.is_empty() && cards.iter().all(Placed::is_in_tray),
            ..Self::default()
        }
    }
}

impl Placed {
    pub(super) fn is_in_tray(&self) -> bool {
        self.slot.is_some_and(|slot| slot.is_in_tray)
    }
}

impl Canvas {
    pub(super) fn is_in_open_tray(&self, card: &Placed) -> bool {
        self.tray.is_open && card.is_in_tray()
    }

    pub(super) fn unsorted(&self) -> impl Iterator<Item = &Placed> {
        self.cards.iter().filter(|card| card.is_in_tray())
    }

    pub(super) fn reveal_unsorted(&mut self, name: &str, cx: &mut Context<Self>) -> bool {
        let Some(row) = self.unsorted().position(|card| card.name == name) else {
            return false;
        };
        self.tray.is_open = true;
        self.tray.scroll.scroll_to_item(row);
        self.clear_selection();
        self.selected.insert(name.into());
        cx.notify();
        true
    }

    pub(super) fn drags_from_tray(&self) -> bool {
        matches!(&self.drag, Some(Drag { action: Action::Move { grabbed, .. }, .. })
            if grabbed.is_from_tray)
    }

    fn takes_drag(&self) -> bool {
        matches!(&self.drag, Some(Drag {
            is_moving: true,
            action: Action::Move { pressed: Pressed::Card(_), grabbed },
            ..
        }) if !grabbed.is_from_tray
            && !grabbed.spots.is_empty()
            && self.selected_columns.is_empty())
    }

    pub(super) fn is_over_tray(&self) -> bool {
        let mut drag = self.drag.iter();
        self.takes_drag() && drag.any(|drag| self.tray.area.contains(&drag.cursor))
    }

    fn measure_tray(cx: &Context<Self>) -> impl IntoElement + use<> {
        let this = cx.entity();
        canvas(
            move |bounds, _, cx| this.update(cx, |this, _| this.tray.area = bounds),
            |_, _, _, _| {},
        )
        .absolute()
        .size_full()
    }

    pub(super) fn is_dragging_outside(&self) -> bool {
        let drag = self.drag.as_ref().filter(|drag| drag.is_moving);
        drag.is_some_and(|drag| !self.bounds.contains(&drag.cursor))
    }

    pub(super) fn pile_up(&mut self, grabbed: &Grabbed, cursor: Spot) {
        let x = (cursor.x - DROP_OFFSET).round();
        let mut y = cursor.y - DROP_OFFSET;
        for (index, _) in &grabbed.spots {
            let card = &mut self.cards[*index];
            card.spot = Spot { x, y: y.round() };
            y += card.drawn_or_guessed_area().h + GAP;
        }
    }

    fn press_unsorted(
        &mut self,
        name: &str,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        cx.stop_propagation();
        self.stop_editing(window, cx);
        self.focus(window, cx);
        cx.notify();
        let Some(index) = self.index_of(name) else {
            return;
        };
        let was_selected = self.selected.contains(name);
        self.may_name = false;
        if adds_to_selection(event) && was_selected {
            self.selected.remove(name);
            return;
        }
        if adds_to_selection(event) {
            self.selected.insert(name.into());
        } else if !was_selected {
            self.select_only(index);
        }
        let cards = self.cards.iter().enumerate();
        let chosen = cards.filter(|(_, card)| card.is_in_tray());
        let chosen = chosen.filter(|(_, card)| self.selected.contains(&card.name));
        let spots: Vec<_> = chosen.map(|(index, card)| (index, card.spot)).collect();
        let names = spots.iter().map(|(at, _)| self.cards[*at].name.clone());
        let action = Action::Move {
            pressed: Pressed::Card(index),
            grabbed: Grabbed {
                lifted: names.collect(),
                is_from_tray: true,
                spots,
                ..Grabbed::default()
            },
        };
        self.start_drag(event, action);
    }

    pub(super) fn close_tray(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.tray.is_open = false;
        self.focus(window, cx);
        cx.notify();
    }

    pub(super) fn render_tray_button(
        &self,
        cx: &Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        let count = self.unsorted().count();
        if self.tray.is_open || count == 0 && !self.takes_drag() {
            return None;
        }
        let (colors, theme) = (palette(cx), cx.theme());
        let (hover, focus) = (theme.muted, colors.focus);
        let is_aimed = self.tray.is_aimed;
        let number = div()
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(theme.foreground)
            .child(count.to_string());
        Some(
            div()
                .id("unsorted")
                .test_support()
                .role(Role::Button)
                .aria_label(format!("{count} Unsorted"))
                .tab_index(0)
                .occlude()
                .absolute()
                .top(px(12.))
                .right(px(12.))
                .flex()
                .gap(px(4.))
                .px(px(12.))
                .py(px(4.))
                .rounded(px(3.))
                .border_1()
                .border_color(colors.button_edge)
                .bg(theme.background)
                .text_size(px(14.))
                .line_height(px(20.))
                .text_color(colors.muted)
                .cursor_pointer()
                .hover(move |button| button.bg(hover))
                .focus_visible(move |button| button.border_color(focus))
                .when(is_aimed, |button| button.border_color(focus).bg(hover))
                .child(Self::measure_tray(cx))
                .child(number)
                .child(tr!("tray-unsorted"))
                .on_click(cx.listener(|this, _, window, cx| {
                    this.settle_down(window, cx);
                    this.tray.is_open = true;
                    cx.notify();
                })),
        )
    }

    pub(super) fn render_tray_hint(&self, cx: &App) -> Option<impl IntoElement + use<>> {
        let is_bare = self.columns.is_empty() && !self.cards.is_empty();
        (is_bare && self.cards.iter().all(Placed::is_in_tray)).then(|| {
            div()
                .absolute()
                .inset_0()
                .p(px(24.))
                .flex()
                .items_center()
                .justify_center()
                .text_center()
                .text_size(px(14.))
                .line_height(px(20.))
                .text_color(palette(cx).subtle)
                .child(
                    "This board's cards are in Unsorted. Drag them onto the board to place them.",
                )
        })
    }

    pub(super) fn render_tray(&self, cx: &Context<Self>) -> Option<impl IntoElement + use<>> {
        if !self.tray.is_open {
            return None;
        }
        let close = header_button("close-unsorted", tr!("tray-close-unsorted"), cx)
            .on_click(cx.listener(|this, _, window, cx| this.close_tray(window, cx)));
        let cards = self.unsorted().map(|card| self.render_unsorted(card, cx));
        let list = div()
            .id("unsorted-cards")
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .px(px(20.))
            .py(px(20. - ROW_SPACE))
            .overflow_y_scroll()
            .track_scroll(&self.tray.scroll)
            .children(cards);
        let colors = palette(cx);
        let paper = if cx.theme().is_dark() {
            colors.canvas
        } else {
            colors.panel
        };
        let ring = self.tray.is_aimed.then(|| {
            let edge = div().absolute().inset_0().border(SELECTION_WIDTH);
            edge.border_color(colors.focus)
        });
        Some(
            draw_panel("unsorted-panel", tr!("tray-unsorted"), cx)
                .test_support()
                .relative()
                .bg(paper)
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, window, cx| {
                        this.stop_editing(window, cx);
                        this.clear_selection();
                        cx.notify();
                    }),
                )
                .child(draw_header(
                    None::<Div>,
                    title(tr!("tray-unsorted")),
                    close,
                    cx,
                ))
                .child(list)
                .children(ring)
                .child(Self::measure_tray(cx)),
        )
    }

    fn render_unsorted(&self, card: &Placed, cx: &Context<Self>) -> impl IntoElement + use<> {
        let drawn = match &card.link {
            Some(link) => draw_link(card, link, self.preview_picture(card, cx), 1.0, cx),
            None => {
                let file = card.picture_file(self.folder.join(&card.name));
                draw_still(card, self.picture(&file, cx), card.width, cx)
            }
        };
        let (name, is_selected) = (card.name.clone(), self.selected.contains(&card.name));
        let row = div()
            .id(format!("unsorted-{}", card.name))
            .when(self.is_cut_out(&name, cx), |row| row.opacity(FADED))
            .test_support()
            .relative()
            .cursor_grab()
            .child(drawn)
            .children(is_selected.then(|| selection_ring(cx)))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event, window, cx| {
                    this.press_unsorted(&name, event, window, cx);
                }),
            );
        div().flex_none().py(px(ROW_SPACE)).child(row)
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::prelude::v1::test;

    use gpui_kit::test::TestWindowExt;
    use tempfile::TempDir;

    use super::*;
    use crate::images::Images;
    use crate::saver::Saver;

    const BOARD: &str = r##"{
  "cards": [
    { "name": "C.md", "color": "#ffd14d" },
    { "name": "A.md", "x": 0, "y": 0, "w": 200, "h": 100 },
    { "name": "B.md", "w": 200 }
  ],
  "columns": [
    { "id": "1", "title": "One", "x": 300, "y": 0, "cards": ["D.md"] }
  ],
  "lines": [{ "id": "l", "from": "A.md", "to": "B.md" }]
}
"##;

    fn open<'a>(
        layout: &str,
        names: &[&str],
        cx: &'a mut TestAppContext,
    ) -> (TempDir, Entity<Canvas>, &'a mut VisualTestContext) {
        cx.update(gpui_kit::init);
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("board.json"), layout).unwrap();
        for name in names {
            fs::write(dir.path().join(name), "A note").unwrap();
        }
        let folder = dir.path().to_path_buf();
        let contents = board::open(&folder, &[]).unwrap();
        let (canvas, cx) = cx.add_window_view(|window, cx| {
            let saver = cx.new(|_| Saver::default());
            let images = cx.new(|_| Images::default());
            Canvas::new(folder.clone(), folder, contents, saver, images, window, cx)
        });
        settle(cx);
        (dir, canvas, cx)
    }

    fn settle(cx: &mut VisualTestContext) {
        cx.run_until_parked();
        for _ in 0..3 {
            cx.update(|window, cx| {
                window.simulate_next_frame(cx);
                window.render_frame(cx);
            });
        }
    }

    fn unsorted(canvas: &Entity<Canvas>, cx: &mut VisualTestContext) -> Vec<String> {
        canvas.read_with(cx, |canvas, _| {
            canvas.unsorted().map(|card| card.name.clone()).collect()
        })
    }

    fn has(id: &'static str, cx: &mut VisualTestContext) -> bool {
        settle(cx);
        cx.update(|window, _| window.try_find(id).is_some())
    }

    fn click(id: &'static str, cx: &mut VisualTestContext) {
        settle(cx);
        cx.update(|window, cx| window.click(id, cx));
        settle(cx);
    }

    fn layout(dir: &TempDir) -> String {
        fs::read_to_string(dir.path().join("board.json")).unwrap()
    }

    #[gpui_kit::test]
    fn cards_without_a_position_wait_in_the_tray_and_nothing_is_written(cx: &mut TestAppContext) {
        let names = ["A.md", "B.md", "C.md", "D.md", "F.md", "E.md"];
        let (dir, canvas, cx) = open(BOARD, &names, cx);
        assert_eq!(unsorted(&canvas, cx), ["C.md", "B.md", "E.md", "F.md"]);
        assert!(has("unsorted", cx) && !has("unsorted-B.md", cx));
        canvas.read_with(cx, |canvas, _| {
            assert_eq!(canvas.shown_lines().count(), 0);
            assert_eq!(canvas.areas().len(), 3);
        });
        click("unsorted", cx);
        assert!(!has("unsorted", cx) && has("unsorted-B.md", cx));
        assert!(!has("unsorted-A.md", cx) && !has("unsorted-D.md", cx));
        click("close-unsorted", cx);
        assert!(has("unsorted", cx));
        assert_eq!(layout(&dir), BOARD);
    }

    fn place_of(id: &'static str, cx: &mut VisualTestContext) -> Point<Pixels> {
        settle(cx);
        cx.update(|window, _| window.find(id).bounds().center())
    }

    fn drag(from: Point<Pixels>, to: (f32, f32), cx: &mut VisualTestContext) {
        let to = point(px(to.0), px(to.1));
        cx.update(|window, cx| window.drag(from, to, cx));
        settle(cx);
    }

    fn keys(keys: &str, cx: &mut VisualTestContext) {
        cx.simulate_keystrokes(keys);
        settle(cx);
    }

    fn position(dir: &TempDir, name: &str) -> Option<(f64, f64)> {
        let cards = board::read(dir.path()).unwrap();
        cards.iter().find(|it| it.name == name).unwrap().position
    }

    #[gpui_kit::test]
    fn cards_are_dragged_together_to_the_board_and_undone_at_once(cx: &mut TestAppContext) {
        let (dir, canvas, cx) = open(BOARD, &["A.md", "B.md", "C.md", "D.md", "E.md"], cx);
        click("unsorted", cx);
        let at = place_of("unsorted-C.md", cx);
        cx.simulate_click(at, Modifiers::default());
        let e = place_of("unsorted-E.md", cx);
        cx.simulate_click(e, Modifiers::shift());
        cx.simulate_modifiers_change(Modifiers::default());
        let at = place_of("unsorted-C.md", cx);
        let corner = canvas.read_with(cx, |canvas, _| canvas.view.corner);
        drag(at, (120., 320.), cx);
        assert_eq!(unsorted(&canvas, cx), ["B.md"]);
        let (x, y) = (corner.x + 100.0, corner.y + 300.0);
        assert_eq!(position(&dir, "C.md"), Some((x, y)));
        let below = position(&dir, "E.md").unwrap();
        assert!(below.0 == x && below.1 > y + 40.0, "{below:?}");
        assert!(layout(&dir).contains("#ffd14d"));

        keys("secondary-z", cx);
        assert_eq!(unsorted(&canvas, cx), ["C.md", "B.md", "E.md"]);
        assert_eq!(
            (position(&dir, "C.md"), position(&dir, "E.md")),
            (None, None)
        );
        keys("secondary-y", cx);
        assert_eq!(position(&dir, "C.md"), Some((x, y)));
        keys("secondary-z", cx);
        let at = place_of("unsorted-C.md", cx);
        cx.simulate_click(at, Modifiers::default());
        drag(at, (120., 320.), cx);
        assert_eq!(position(&dir, "C.md"), Some((x, y)));

        let last = place_of("unsorted-B.md", cx);
        drag(last, (400., 400.), cx);
        assert_eq!(canvas.read_with(cx, |it, _| it.shown_lines().count()), 1);
        assert_eq!(unsorted(&canvas, cx), ["E.md"]);
        keys("escape", cx);
        assert!(has("unsorted-panel", cx));
        keys("escape", cx);
        assert!(has("unsorted", cx) && !has("unsorted-panel", cx));
    }

    #[gpui_kit::test]
    fn a_card_goes_from_the_tray_to_a_column(cx: &mut TestAppContext) {
        let (dir, canvas, cx) = open(BOARD, &["A.md", "B.md", "C.md", "D.md"], cx);
        click("unsorted", cx);
        let at = place_of("unsorted-B.md", cx);
        drag(at, (460., 60.), cx);
        let inside = || {
            board::open(dir.path(), &[]).unwrap().columns[0]
                .cards
                .clone()
        };
        assert_eq!(inside(), ["B.md", "D.md"]);
        assert_eq!(position(&dir, "B.md"), None);
        assert_eq!(unsorted(&canvas, cx), ["C.md"]);
        keys("secondary-z", cx);
        assert_eq!(inside(), ["D.md"]);
        assert_eq!(unsorted(&canvas, cx), ["C.md", "B.md"]);
    }

    fn grip(canvas: &Entity<Canvas>, name: &str, cx: &mut VisualTestContext) -> Point<Pixels> {
        settle(cx);
        canvas.read_with(cx, |canvas, _| canvas.grip(name))
    }

    #[gpui_kit::test]
    fn cards_go_back_to_the_open_tray_from_the_board_and_a_column(cx: &mut TestAppContext) {
        let (dir, canvas, cx) = open(BOARD, &["A.md", "B.md", "C.md", "D.md"], cx);
        click("unsorted", cx);
        let before = layout(&dir);
        let a = grip(&canvas, "A.md", cx);
        cx.simulate_click(a, Modifiers::default());
        let d = grip(&canvas, "D.md", cx);
        cx.simulate_click(d, Modifiers::shift());
        cx.simulate_modifiers_change(Modifiers::default());
        let to = place_of("unsorted-B.md", cx);
        drag(a, (to.x.into(), to.y.into()), cx);
        assert_eq!(unsorted(&canvas, cx), ["C.md", "A.md", "B.md", "D.md"]);
        assert_eq!(position(&dir, "A.md"), None);
        let contents = board::open(dir.path(), &[]).unwrap();
        assert!(contents.columns[0].cards.is_empty());
        let card = contents.cards.iter().find(|it| it.name == "A.md").unwrap();
        assert_eq!((card.width, card.height), (Some(200.0), Some(100.0)));

        keys("secondary-z", cx);
        assert_eq!(unsorted(&canvas, cx), ["C.md", "B.md"]);
        let (now, before): (serde_json::Value, serde_json::Value) = (
            serde_json::from_str(&layout(&dir)).unwrap(),
            serde_json::from_str(&before).unwrap(),
        );
        assert_eq!(now, before);
    }

    #[gpui_kit::test]
    fn the_button_shows_up_to_take_a_dragged_card(cx: &mut TestAppContext) {
        let board = r##"{ "cards": [{ "name": "A.md", "x": 0, "y": 0, "color": "#ffd14d" }] }"##;
        let (dir, canvas, cx) = open(board, &["A.md"], cx);
        let at = grip(&canvas, "A.md", cx);
        let follow = |to: Point<Pixels>, cx: &mut VisualTestContext| {
            cx.simulate_event(MouseMoveEvent {
                position: to,
                pressed_button: Some(MouseButton::Left),
                ..Default::default()
            });
            settle(cx);
        };
        cx.simulate_event(MouseDownEvent {
            position: at,
            button: MouseButton::Left,
            click_count: 1,
            ..Default::default()
        });
        assert!(!has("unsorted", cx));
        follow(at + point(px(50.), px(50.)), cx);
        assert!(has("unsorted", cx));
        let button = place_of("unsorted", cx);
        assert!(!canvas.read_with(cx, |canvas, _| canvas.tray.is_aimed));
        follow(button, cx);
        assert!(canvas.read_with(cx, |canvas, _| canvas.tray.is_aimed));
        cx.simulate_event(MouseUpEvent {
            position: button,
            button: MouseButton::Left,
            click_count: 1,
            ..Default::default()
        });
        assert_eq!(unsorted(&canvas, cx), ["A.md"]);
        assert_eq!(position(&dir, "A.md"), None);
        assert!(layout(&dir).contains("#ffd14d"));
        assert!(has("unsorted", cx) && !has("unsorted-panel", cx));
        keys("secondary-z", cx);
        assert!(!has("unsorted", cx));
        assert_eq!(position(&dir, "A.md"), Some((0.0, 0.0)));
    }

    #[gpui_kit::test]
    fn a_card_dropped_outside_the_board_stays_in_the_tray(cx: &mut TestAppContext) {
        let (dir, canvas, cx) = open("{}", &["A.md"], cx);
        let at = place_of("unsorted-A.md", cx);
        drag(at, (f32::from(at.x) - 40., f32::from(at.y) + 200.), cx);
        assert_eq!(unsorted(&canvas, cx), ["A.md"]);
        assert!(has("unsorted-A.md", cx));
        keys("right", cx);
        assert_eq!(layout(&dir), "{}");
        assert!(canvas.read_with(cx, |canvas, _| canvas.notice()).is_none());
        keys("delete", cx);
        assert!(!dir.path().join("A.md").exists());
        keys("secondary-z", cx);
        assert_eq!(unsorted(&canvas, cx), ["A.md"]);
        click("unsorted", cx);
        let at = place_of("unsorted-A.md", cx);
        drag(at, (300., 300.), cx);
        assert!(position(&dir, "A.md").is_some());
        assert!(!has("unsorted", cx) && !has("unsorted-panel", cx));
    }

    #[gpui_kit::test]
    fn new_files_go_to_the_tray_and_no_card_moves(cx: &mut TestAppContext) {
        let board = r#"{ "cards": [{ "name": "A.md", "x": 0, "y": 0 }] }"#;
        let (dir, canvas, cx) = open(board, &["A.md"], cx);
        assert!(!has("unsorted", cx));
        let before = canvas.read_with(cx, |canvas, _| canvas.shown());
        for name in ["New 2.md", "New 1.md"] {
            fs::write(dir.path().join(name), "New").unwrap();
        }
        let refresh = |cx: &mut VisualTestContext| {
            let contents = board::open(dir.path(), &[]).unwrap();
            canvas.update(cx, |canvas, cx| canvas.refresh(contents, cx));
        };
        refresh(cx);
        assert!(has("unsorted", cx));
        assert_eq!(unsorted(&canvas, cx), ["New 1.md", "New 2.md"]);
        let after = canvas.read_with(cx, |canvas, _| canvas.shown());
        assert_eq!((after.0, &after.1[0]), (before.0, &before.1[0]));
        click("unsorted", cx);
        for name in ["New 2.md", "New 1.md"] {
            fs::remove_file(dir.path().join(name)).unwrap();
        }
        refresh(cx);
        assert!(!has("unsorted", cx) && !has("unsorted-panel", cx));
        assert_eq!(layout(&dir), board);
    }

    #[gpui_kit::test]
    fn a_board_with_everything_unsorted_opens_its_tray(cx: &mut TestAppContext) {
        let (_dir, _, cx) = open("{}", &["A.md", "B.md"], cx);
        assert!(has("unsorted-A.md", cx) && !has("unsorted", cx));
    }
}

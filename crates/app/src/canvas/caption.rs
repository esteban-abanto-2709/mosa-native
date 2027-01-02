use std::ops::Range;

use gpui_kit::component::input::{Textarea, TextareaState};
use gpui_kit::component::{ActiveTheme, Sizable, Size};
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::Canvas;
use super::card::Placed;
use super::lines::FIELD_MARGIN;
use super::mouse::adds_to_selection;
use super::pan::keep_presses;
use crate::i18n::tr;
use crate::note::{LINE_HEIGHT, TEXT_SIZE};

pub(super) const SIDE: f64 = 24.0;
pub(super) const TOP: f64 = 16.0;
pub(super) const BOTTOM: f64 = 20.0;
const FIELD_SIZE: Size = Size::XSmall;
const NO_LIMIT: usize = 1_000_000;

pub(super) struct Captioning {
    name: String,
    pub(super) field: Entity<TextareaState>,
    caret: usize,
    _moves: Subscription,
}

impl Canvas {
    pub fn write_caption(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(name) = self.selected_image(cx) {
            self.start_captioning(name, None, window, cx);
        }
    }

    fn start_captioning(
        &mut self,
        name: String,
        at: Option<Point<Pixels>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.is_captioning(&name) {
            if let Some(Captioning { field, .. }) = &self.captioning {
                field.update(cx, |field, cx| field.focus(window, cx));
            }
            return;
        }
        self.drop_drag(window, cx);
        self.stop_editing(window, cx);
        let Some(index) = self.index_of(&name) else {
            return;
        };
        self.select_only(index);
        let title = self.cards[index].place.title.clone().unwrap_or_default();
        let field = cx.new(|cx| {
            let field = TextareaState::new(window, cx).placeholder(tr!("card-add-a-caption"));
            let mut field = field.auto_grow(1, NO_LIMIT);
            field.set_value(title.clone(), window, cx);
            field.focus(window, cx);
            field.set_selected_range(title.len()..title.len(), cx);
            field
        });
        let moves = cx.observe_in(&field, window, |this, field, window, cx| {
            let caret = field.read(cx).cursor();
            if let Some(captioning) = &mut this.captioning
                && captioning.caret != caret
            {
                captioning.caret = caret;
                Self::after_layout(window, cx, Self::show_caret);
            }
        });
        self.captioning = Some(Captioning {
            name,
            field,
            caret: title.len(),
            _moves: moves,
        });
        Self::after_layout(window, cx, move |this, window, cx| {
            if let (Some(Captioning { field, .. }), Some(at)) = (&this.captioning, at) {
                field.clone().update(cx, |field, cx| {
                    let (caret, _) = field.index_for_mouse_position(at);
                    field.set_selected_range(word_at(&title, caret), cx);
                });
            }
            this.show_caret(window, cx);
        });
        cx.notify();
    }

    pub(super) fn stop_captioning(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Captioning { name, field, .. }) = self.captioning.take() else {
            return;
        };
        let typed = field.read(cx).value().replace("\r\n", "\n");
        let typed = Some(typed.trim().to_string()).filter(|typed| !typed.is_empty());
        let moved = self.changed_cards(vec![name], |place| place.title = typed.clone());
        self.put_back(moved.into(), None, window, cx);
        self.focus.focus(window, cx);
    }

    pub(super) fn is_captioning(&self, name: &str) -> bool {
        self.captioning.as_ref().is_some_and(|it| it.name == name)
    }

    pub(super) fn render_caption(
        &self,
        card: &Placed,
        cx: &Context<Self>,
    ) -> Option<Stateful<Div>> {
        let zoom = self.view.zoom;
        let captioning = self.captioning.as_ref().filter(|it| it.name == card.name);
        let Some(Captioning { field, .. }) = captioning else {
            let caption = draw_caption(card, zoom, cx)?;
            let name = card.name.clone();
            let edit = move |this: &mut Self,
                             event: &MouseDownEvent,
                             window: &mut Window,
                             cx: &mut Context<Self>| {
                if event.click_count == 2 && !adds_to_selection(event) {
                    window.prevent_default();
                    cx.stop_propagation();
                    this.start_captioning(name.clone(), Some(event.position), window, cx);
                }
            };
            return Some(
                caption
                    .id("caption")
                    .on_mouse_down(MouseButton::Left, cx.listener(edit)),
            );
        };
        let scaled = |length: f64| px((length * zoom) as f32);
        let typed = Textarea::new(field)
            .aria_label(tr!("card-image-caption"))
            .appearance(false)
            .with_size(FIELD_SIZE)
            .p_0()
            .text_size(scaled(TEXT_SIZE))
            .line_height(scaled(LINE_HEIGHT));
        let side = scaled(SIDE) - FIELD_SIZE.input_px();
        let typed = div().ml(side).mr(side - FIELD_MARGIN).child(typed);
        Some(
            keep_presses(caption_box(zoom, cx))
                .px_0()
                .id("caption")
                .cursor_text()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(typed),
        )
    }
}

pub(super) fn draw_caption(card: &Placed, zoom: f64, cx: &App) -> Option<Div> {
    let title = card.place.title.clone()?;
    Some(caption_box(zoom, cx).child(title))
}

fn caption_box(zoom: f64, cx: &App) -> Div {
    let scaled = |length: f64| px((length * zoom) as f32);
    div()
        .w_full()
        .px(scaled(SIDE))
        .pt(scaled(TOP))
        .pb(scaled(BOTTOM))
        .text_size(scaled(TEXT_SIZE))
        .line_height(scaled(LINE_HEIGHT))
        .bg(cx.theme().background)
}

fn word_at(text: &str, at: usize) -> Range<usize> {
    let is_word = |letter: &char| letter.is_alphanumeric() || ['_', '\'', '’'].contains(letter);
    let length = |letters: &mut dyn Iterator<Item = char>| {
        letters
            .take_while(is_word)
            .map(char::len_utf8)
            .sum::<usize>()
    };
    let (before, after) = text.split_at(at);
    at - length(&mut before.chars().rev())..at + length(&mut after.chars())
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::fs;
    use std::prelude::v1::test;
    use std::rc::Rc;

    use board::Contents;
    use gpui_kit::test::TestWindowExt;
    use tempfile::TempDir;

    use super::super::OpenImage;
    use super::*;
    use crate::canvas::geometry::View;
    use crate::images::Images;
    use crate::saver::Saver;

    const BOARD: &str = r#"{
        "cards": [
            { "name": "A.png", "x": 0, "y": 0, "w": 300, "title": "Paper lantern" },
            { "name": "B.png", "x": 400, "y": 0, "w": 300, "title": "Inside" }
        ],
        "columns": [{ "id": "c", "title": "", "x": 400, "y": 0, "cards": ["B.png"] }]
    }"#;

    fn open<'a>(
        layout: &str,
        cx: &'a mut TestAppContext,
    ) -> (TempDir, Entity<Canvas>, &'a mut VisualTestContext) {
        cx.update(gpui_kit::init);
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("board.json"), layout).unwrap();
        for name in ["A.png", "B.png"] {
            let photo = image::RgbImage::new(600, 400);
            photo.save(dir.path().join(name)).unwrap();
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
        for _ in 0..5 {
            cx.update(|window, cx| {
                window.simulate_next_frame(cx);
                window.render_frame(cx);
            });
            cx.run_until_parked();
        }
    }

    fn keys(keys: &str, cx: &mut VisualTestContext) {
        cx.simulate_keystrokes(keys);
        settle(cx);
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
        settle(cx);
    }

    fn on_caption(canvas: &Entity<Canvas>, name: &str, cx: &VisualTestContext) -> Point<Pixels> {
        canvas.read_with(cx, |canvas, _| {
            let card = &canvas.cards[canvas.index_of(name).unwrap()];
            let zoom = canvas.view.zoom;
            let corner = canvas.view.to_screen(card.spot);
            let height = card.drawn_height - BOTTOM - LINE_HEIGHT / 2.0;
            let x = corner.x + (SIDE + 4.0) * zoom;
            let y = corner.y + height * zoom;
            canvas.bounds.origin + point(px(x as f32), px(y as f32))
        })
    }

    fn saved(dir: &TempDir) -> Contents {
        board::open(dir.path(), &[]).unwrap()
    }

    fn title(dir: &TempDir, name: &str) -> Option<String> {
        let cards = saved(dir).cards;
        let card = cards.iter().find(|card| card.name == name).unwrap();
        board::Place::of(card).title
    }

    fn height(canvas: &Entity<Canvas>, cx: &VisualTestContext) -> f64 {
        canvas.read_with(cx, |canvas, _| canvas.cards[0].drawn_height)
    }

    #[gpui_kit::test]
    fn a_double_click_edits_the_word_and_undo_brings_it_back(cx: &mut TestAppContext) {
        let (dir, canvas, cx) = open(BOARD, cx);
        for name in ["A.png", "B.png"] {
            let before = title(&dir, name);
            double_click(on_caption(&canvas, name, cx), cx);
            assert!(canvas.read_with(cx, |canvas, _| canvas.is_captioning(name)));
            cx.simulate_input("Glass");
            keys("escape", cx);
            let after = before.clone().unwrap();
            let after = after.replace("Paper", "Glass").replace("Inside", "Glass");
            assert_eq!(title(&dir, name), Some(after.clone()));
            keys("secondary-z", cx);
            assert_eq!(title(&dir, name), before);
            keys("secondary-y", cx);
            assert_eq!(title(&dir, name), Some(after));
        }
    }

    #[gpui_kit::test]
    fn the_field_takes_the_place_of_the_caption_and_grows(cx: &mut TestAppContext) {
        let (dir, canvas, cx) = open(BOARD, cx);
        let plain = height(&canvas, cx);
        assert_eq!(plain, 200.0 + TOP + LINE_HEIGHT + BOTTOM);
        double_click(on_caption(&canvas, "A.png", cx), cx);
        assert_eq!(height(&canvas, cx), plain);
        keys("end enter", cx);
        assert_eq!(height(&canvas, cx), plain + LINE_HEIGHT);
        cx.simulate_input("two");
        keys("escape", cx);
        assert_eq!(height(&canvas, cx), plain + LINE_HEIGHT);
        assert_eq!(title(&dir, "A.png").unwrap(), "Paper lantern\ntwo");
    }

    #[gpui_kit::test]
    fn the_field_keeps_the_size_of_the_caption_at_any_zoom(cx: &mut TestAppContext) {
        let long = "A caption that is long enough to need more than one line";
        let (_dir, canvas, cx) = open(&BOARD.replace("Paper lantern", long), cx);
        for zoom in [0.3, 0.5, 0.8, 1.0, 1.3, 2.0] {
            canvas.update(cx, |canvas, cx| {
                let corner = canvas.view.corner;
                canvas.look_from(View { corner, zoom }, cx);
            });
            settle(cx);
            let plain = height(&canvas, cx);
            double_click(on_caption(&canvas, "A.png", cx), cx);
            assert!(canvas.read_with(cx, |canvas, _| canvas.is_captioning("A.png")));
            let typed = height(&canvas, cx);
            assert!((typed - plain).abs() < 0.01, "{zoom}: {plain} {typed}");
            keys("escape", cx);
        }
    }

    #[gpui_kit::test]
    fn a_caption_is_added_to_the_chosen_image(cx: &mut TestAppContext) {
        let layout = BOARD.replace(r#", "title": "Paper lantern""#, "");
        let (dir, canvas, cx) = open(&layout, cx);
        let at = canvas.read_with(cx, |canvas, _| canvas.grip("A.png"));
        cx.simulate_click(at, Modifiers::default());
        settle(cx);
        let plain = height(&canvas, cx);
        for _ in 0..2 {
            canvas.update_in(cx, |canvas, window, cx| canvas.write_caption(window, cx));
            settle(cx);
        }
        assert_eq!(height(&canvas, cx), plain + TOP + LINE_HEIGHT + BOTTOM);
        cx.simulate_input("New");
        cx.simulate_click(at, Modifiers::default());
        settle(cx);
        assert_eq!(title(&dir, "A.png").as_deref(), Some("New"));
        keys("secondary-z", cx);
        assert_eq!(title(&dir, "A.png"), None);
        assert_eq!(height(&canvas, cx), plain);
    }

    #[gpui_kit::test]
    fn a_double_click_on_the_image_still_enlarges_it(cx: &mut TestAppContext) {
        let (_dir, canvas, cx) = open(BOARD, cx);
        let opened = Rc::new(RefCell::new(Vec::new()));
        let seen = opened.clone();
        cx.update(|_, cx| {
            cx.subscribe(&canvas, move |_, OpenImage(name), _| {
                seen.borrow_mut().push(name.clone());
            })
            .detach();
        });
        double_click(on_caption(&canvas, "A.png", cx), cx);
        assert!(opened.borrow().is_empty());
        let at = canvas.read_with(cx, |canvas, _| canvas.grip("A.png"));
        double_click(at, cx);
        assert_eq!(*opened.borrow(), ["A.png"]);
        assert!(canvas.read_with(cx, |canvas, _| canvas.captioning.is_none()));
    }

    #[gpui_kit::test]
    fn an_empty_caption_is_removed_and_the_same_one_is_not_written(cx: &mut TestAppContext) {
        let (dir, canvas, cx) = open(BOARD, cx);
        double_click(on_caption(&canvas, "A.png", cx), cx);
        keys("escape", cx);
        assert_eq!(
            fs::read_to_string(dir.path().join("board.json")).unwrap(),
            BOARD
        );
        assert!(!canvas.read_with(cx, |canvas, _| {
            canvas.can_travel(crate::canvas::history::Way::Undo)
        }));

        double_click(on_caption(&canvas, "A.png", cx), cx);
        keys("secondary-a", cx);
        cx.simulate_input("  ");
        keys("escape", cx);
        assert_eq!(title(&dir, "A.png"), None);
        assert_eq!(height(&canvas, cx), 200.0);
        keys("secondary-z", cx);
        assert_eq!(title(&dir, "A.png").as_deref(), Some("Paper lantern"));
    }

    #[gpui_kit::test]
    fn a_caption_changed_by_another_program_is_not_overwritten(cx: &mut TestAppContext) {
        let (dir, canvas, cx) = open(BOARD, cx);
        double_click(on_caption(&canvas, "A.png", cx), cx);
        cx.simulate_input("Mine");
        let theirs = BOARD.replace("Paper lantern", "Theirs");
        fs::write(dir.path().join("board.json"), theirs).unwrap();
        let contents = saved(&dir);
        canvas.update(cx, |canvas, cx| canvas.refresh(contents, cx));
        settle(cx);
        assert!(canvas.read_with(cx, |canvas, _| canvas.is_captioning("A.png")));
        keys("escape", cx);
        assert_eq!(title(&dir, "A.png").as_deref(), Some("Theirs"));
        let notice = canvas.read_with(cx, |canvas, _| canvas.notice());
        assert!(notice.unwrap().contains("Couldn't change the card"));
    }

    #[test]
    fn a_word_is_found_from_any_of_its_letters() {
        let text = "Don't cut, piñata";
        assert_eq!(word_at(text, 2), 0..5);
        assert_eq!(word_at(text, 15), 11..18);
        assert_eq!(word_at(text, text.len()), 11..18);
        assert_eq!(word_at("a  b", 2), 2..2);
        assert_eq!(word_at("", 0), 0..0);
    }
}

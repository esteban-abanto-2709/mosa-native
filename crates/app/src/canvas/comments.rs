use std::time::Duration;

use board::Column;
use board::search::Place;
use gpui_kit::base::input::Escape;
use gpui_kit::component::input::{InputEvent, Textarea, TextareaState};
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{ActiveTheme, Icon};
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::Canvas;
use super::card::{BOARD_WIDTH, Placed};
use super::geometry::{Area, Spot};
use super::history::Changes;
use super::tags::{OUT, SIZE};
use crate::i18n::tr;
use crate::theme::palette;
use crate::toolbar::popover;

const OVER_HEADING: f64 = 20.0;
const BESIDE: f64 = 28.0;
const TEXT_WIDTH: Pixels = px(280.);
const TEXT_HEIGHT: Pixels = px(264.);
const LETTERS: usize = 32;
const GAP: Pixels = px(8.);
const LEAVE_TIME: Duration = Duration::from_millis(150);
const FIELD_HEIGHT: Pixels = px(166.);

pub(super) struct Commenting {
    place: Place,
    field: Entity<TextareaState>,
    before: String,
    is_at_bubble: bool,
    _events: Subscription,
}

fn bubble(x: f64, y: f64) -> Area {
    let (w, h) = (SIZE, SIZE);
    Area { x, y, w, h }
}

fn beside(corner: Area, comment: Option<&String>) -> Area {
    let shift = comment.map_or(0.0, |_| BESIDE);
    let x = corner.x + shift;
    Area { x, ..corner }
}

impl Placed {
    pub(super) fn bubble_area(&self) -> Area {
        if let Some(tile) = self.tile().filter(|_| self.slot.is_none()) {
            return bubble((BOARD_WIDTH - tile) / 2.0 - OUT, 4.0 - OUT);
        }
        let above = if self.is_heading() { OVER_HEADING } else { OUT };
        bubble(-OUT, -above)
    }

    pub(super) fn comment_bubble(&self) -> Option<Area> {
        self.place.comment.as_ref().map(|_| self.bubble_area())
    }

    pub(super) fn padlock(&self) -> Option<Area> {
        let area = beside(self.bubble_area(), self.place.comment.as_ref());
        self.place.is_locked.then_some(area)
    }
}

pub(super) fn column_bubble(column: &Column) -> Option<Area> {
    column.comment.as_ref().map(|_| bubble(-OUT, -OUT))
}

pub(super) fn column_padlock(column: &Column) -> Option<Area> {
    let area = beside(bubble(-OUT, -OUT), column.comment.as_ref());
    column.is_locked.then_some(area)
}

fn guessed_height(text: &str) -> Pixels {
    let rows = |line: &str| line.chars().count().div_ceil(LETTERS).max(1);
    let rows: usize = text.lines().map(rows).sum();
    (px(24.) + px(20.) * rows as f32).min(TEXT_HEIGHT)
}

#[derive(Clone, Copy)]
enum Part {
    Bubble,
    Text,
}

pub(super) struct Reading {
    place: Place,
    is_over: [bool; 2],
    leaving: Option<Task<()>>,
}

impl Canvas {
    fn point_at_comment(
        &mut self,
        place: &Place,
        part: Part,
        is_over: bool,
        cx: &mut Context<Self>,
    ) {
        if self.commenting.is_some() {
            return;
        }
        if is_over && self.reading.as_ref().is_none_or(|it| it.place != *place) {
            self.reading = Some(Reading {
                place: place.clone(),
                is_over: [false; 2],
                leaving: None,
            });
            cx.notify();
        }
        let Some(reading) = self.reading.as_mut().filter(|it| it.place == *place) else {
            return;
        };
        reading.is_over[part as usize] = is_over;
        reading.leaving = (reading.is_over == [false; 2]).then(|| {
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(LEAVE_TIME).await;
                let _ = this.update(cx, |this, cx| {
                    this.reading = None;
                    cx.notify();
                });
            })
        });
    }

    fn render_reading(&self, cx: &Context<Self>) -> Option<(Bounds<Pixels>, Pixels, AnyElement)> {
        let place = self.reading.as_ref()?.place.clone();
        let text = self.comment_of(&place)?.clone();
        let (bubble, height) = (self.bubble_bounds(&place)?, guessed_height(&text));
        let text = div()
            .id("comment-text")
            .test_support()
            .max_w(TEXT_WIDTH)
            .max_h(TEXT_HEIGHT)
            .overflow_y_scroll()
            .p(px(12.))
            .text_size(px(14.))
            .line_height(px(20.))
            .on_hover(cx.listener(move |this, is_over: &bool, _, cx| {
                this.point_at_comment(&place, Part::Text, *is_over, cx);
            }))
            .child(text);
        Some((bubble, height, text.into_any_element()))
    }

    pub fn render_over_bubble(&self, cx: &Context<Self>) -> Option<Deferred> {
        if self.showing_copies.is_some() {
            return self.render_copy_list(cx);
        }
        let commenting = self.commenting.as_ref().filter(|it| it.is_at_bubble);
        let (bubble, height, content) = match commenting {
            Some(commenting) => {
                let bubble = self.bubble_bounds(&commenting.place)?;
                let field = self.render_comment_field(cx)?.into_any_element();
                (bubble, FIELD_HEIGHT, field)
            }
            None => self.render_reading(cx)?,
        };
        let (anchor, corner) = if bubble.top() - GAP - height < GAP {
            (Anchor::TopLeft, bubble.bottom_left() + point(px(0.), GAP))
        } else {
            (Anchor::BottomLeft, bubble.origin - point(px(0.), GAP))
        };
        let popover = popover(false, cx)
            .on_mouse_down_out(
                cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                    if !bubble.contains(&event.position) {
                        this.stop_commenting(window, cx);
                    }
                }),
            )
            .child(content);
        let popover = anchored()
            .anchor(anchor)
            .position(corner)
            .snap_to_window_with_margin(GAP)
            .child(popover);
        Some(deferred(popover))
    }

    fn comment_of(&self, place: &Place) -> Option<&String> {
        match place {
            Place::Card(name) => self.cards[self.index_of(name)?].place.comment.as_ref(),
            Place::Column(id) => self.column(id)?.comment.as_ref(),
            Place::Line(_) => None,
        }
    }

    fn only_chosen(&self) -> Option<Place> {
        let cards = self.selected_cards();
        let cards = cards.map(|card| Place::Card(card.name.clone()));
        let columns = self.chosen_columns();
        let mut chosen = cards.chain(columns.map(|column| Place::Column(column.id.clone())));
        chosen.next().filter(|_| chosen.next().is_none())
    }

    pub(super) fn takes_comment(&self) -> bool {
        self.only_chosen().is_some()
    }

    pub fn write_comment(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(place) = self.only_chosen() {
            self.start_commenting(place, false, window, cx);
        }
    }

    fn press_bubble(&mut self, place: Place, window: &mut Window, cx: &mut Context<Self>) {
        let is_open = self.commenting.as_ref().is_some_and(|it| it.place == place);
        self.finish_editing(window, cx);
        if is_open {
            return;
        }
        self.clear_selection();
        match &place {
            Place::Card(name) => self.selected.insert(name.clone()),
            Place::Column(id) => self.selected_columns.insert(id.clone()),
            Place::Line(_) => return,
        };
        self.start_commenting(place, true, window, cx);
    }

    fn start_commenting(
        &mut self,
        place: Place,
        is_at_bubble: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.finish_editing(window, cx);
        let before = self.comment_of(&place).cloned().unwrap_or_default();
        let field = cx.new(|cx| {
            let mut field = TextareaState::new(window, cx);
            field.set_value(before.clone(), window, cx);
            field.focus(window, cx);
            field.set_selected_range(before.len()..before.len(), cx);
            field
        });
        let events = cx.subscribe_in(&field, window, |this, _, event, window, cx| {
            if matches!(event, InputEvent::PressEnter { secondary, .. } if *secondary) {
                this.stop_commenting(window, cx);
            }
        });
        self.commenting = Some(Commenting {
            place,
            field,
            before,
            is_at_bubble,
            _events: events,
        });
        cx.notify();
    }

    pub fn stop_commenting(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(commenting) = self.commenting.take() else {
            return false;
        };
        let typed = commenting.field.read(cx).value().replace("\r\n", "\n");
        let typed = typed.trim();
        if typed != commenting.before {
            let comment = (!typed.is_empty()).then(|| typed.to_string());
            let changes: Changes = match commenting.place {
                Place::Card(name) => {
                    let change = |place: &mut board::Place| place.comment = comment.clone();
                    self.changed_cards(vec![name], change).into()
                }
                Place::Column(id) => {
                    let change = |column: &mut Column| column.comment = comment.clone();
                    self.changed_columns(&[id].into(), change).into()
                }
                Place::Line(_) => Changes::default(),
            };
            self.put_back(changes, None, window, cx);
        }
        self.focus.focus(window, cx);
        cx.notify();
        true
    }

    pub(super) fn forget_lost_comment(&mut self) {
        let is_shown = |place: &Place| match place {
            Place::Card(name) => self.index_of(name).is_some(),
            Place::Column(id) => self.column(id).is_some(),
            Place::Line(_) => false,
        };
        if self
            .commenting
            .as_ref()
            .is_some_and(|it| !is_shown(&it.place))
        {
            self.commenting = None;
        }
    }

    fn bubble_bounds(&self, place: &Place) -> Option<Bounds<Pixels>> {
        let (corner, area) = match place {
            Place::Card(name) => {
                let card = &self.cards[self.index_of(name)?];
                (card.spot, card.bubble_area())
            }
            Place::Column(id) => {
                let Area { x, y, .. } = self.column_area(self.column(id)?);
                (Spot { x, y }, bubble(-OUT, -OUT))
            }
            Place::Line(_) => return None,
        };
        Some(self.badge_bounds(corner, area))
    }

    pub fn is_commenting_from_the_bar(&self) -> bool {
        self.commenting.as_ref().is_some_and(|it| !it.is_at_bubble)
    }

    pub fn render_comment_field(&self, cx: &Context<Self>) -> Option<impl IntoElement + use<>> {
        let field = &self.commenting.as_ref()?.field;
        let small = || div().text_size(px(12.)).line_height(px(16.));
        let field = Textarea::new(field)
            .aria_label(tr!("comment"))
            .h(px(94.))
            .text_size(px(14.))
            .line_height(px(20.));
        Some(
            div()
                .id("comment-field")
                .test_support()
                .role(Role::Group)
                .aria_label(tr!("comment"))
                .on_action(cx.listener(|this, _: &Escape, window, cx| {
                    this.commenting = None;
                    this.focus(window, cx);
                    cx.notify();
                }))
                .w(px(264.))
                .h(FIELD_HEIGHT)
                .p(px(12.))
                .flex()
                .flex_col()
                .gap(px(8.))
                .child(
                    small()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(cx.theme().muted_foreground)
                        .child(tr!("comment")),
                )
                .child(field)
                .child(
                    small()
                        .text_color(palette(cx).subtle)
                        .child(tr!("comment-hint")),
                ),
        )
    }

    pub(super) fn render_bubble(
        &self,
        place: Place,
        area: Option<Area>,
        comment: Option<&String>,
        cx: &Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        let text = SharedString::from(comment?);
        let label = tr!("comment-label", text = text.as_ref());
        let icon = Icon::default()
            .path("icons/message-square.svg")
            .size(px((14.0 * self.view.zoom) as f32))
            .text_color(cx.theme().muted_foreground);
        let bubble = self.badge_box("comment", label, area?, cx);
        let pointed = place.clone();
        let bubble = bubble
            .test_support()
            .child(icon)
            .on_hover(cx.listener(move |this, is_over: &bool, _, cx| {
                this.point_at_comment(&pointed, Part::Bubble, *is_over, cx);
            }))
            .on_click(cx.listener(move |this, _, window, cx| {
                this.press_bubble(place.clone(), window, cx);
            }));
        Some(bubble)
    }

    pub(super) fn render_padlock(&self, area: Option<Area>, cx: &App) -> Option<Stateful<Div>> {
        let icon = Icon::default()
            .path("icons/lock.svg")
            .size(px((14.0 * self.view.zoom) as f32))
            .text_color(cx.theme().muted_foreground);
        let padlock = self.badge_frame("padlock", area?, cx);
        Some(
            padlock
                .role(Role::Image)
                .aria_label(tr!("card-locked"))
                .tooltip(|window, cx| Tooltip::new(tr!("card-locked")).build(window, cx))
                .child(icon),
        )
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::prelude::v1::test;

    use super::super::columns::Slot;
    use super::*;

    fn placed(name: &str, style: &str) -> Placed {
        let dir = tempfile::tempdir().unwrap();
        let layout = format!(r#"{{ "cards": [{{ "name": "{name}", "comment": "Ask"{style} }}] }}"#);
        fs::write(dir.path().join("board.json"), layout).unwrap();
        let file = dir.path().join(name);
        if name.ends_with(".md") {
            fs::write(file, "Text").unwrap();
        } else {
            fs::create_dir(file).unwrap();
        }
        Placed::new(board::read(dir.path()).unwrap().remove(0))
    }

    #[test]
    fn a_bubble_sits_where_it_does_not_cover_the_text() {
        let corner = |card: &Placed| {
            let area = card.comment_bubble().unwrap();
            (area.x, area.y, area.w, area.h)
        };
        let heading = r#", "style": "heading""#;
        assert_eq!(corner(&placed("a.md", "")), (-10.0, -10.0, 24.0, 24.0));
        assert_eq!(corner(&placed("a.md", heading)), (-10.0, -20.0, 24.0, 24.0));
        let mut menu = placed("Menu", "");
        assert_eq!(corner(&menu), (26.0, -6.0, 24.0, 24.0));
        menu.set_slot(Some(Slot {
            width: 300.0,
            is_hidden: false,
            is_in_tray: false,
        }));
        assert_eq!(corner(&menu), (-10.0, -10.0, 24.0, 24.0));
        menu.place.comment = None;
        assert!(menu.comment_bubble().is_none());
    }

    #[test]
    fn a_padlock_sits_in_the_corner_or_beside_the_bubble() {
        let corner = |card: &Placed| card.padlock().map(|area| (area.x, area.y));
        assert_eq!(corner(&placed("a.md", "")), None);
        let mut note = placed("a.md", r#", "locked": true"#);
        assert_eq!(corner(&note), Some((18.0, -10.0)));
        note.place.comment = None;
        assert_eq!(corner(&note), Some((-10.0, -10.0)));
        let menu = placed("Menu", r#", "locked": true"#);
        assert_eq!(corner(&menu), Some((54.0, -6.0)));
    }
}

use std::collections::HashMap;
use std::mem;
use std::path::PathBuf;
use std::time::Duration;

use board::Copies;
use board::search::About;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{ActiveTheme, Icon, IconName};
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::card::Placed;
use super::geometry::Area;
use super::{Canvas, FindCard};
use crate::boards::{CRUMB, home};
use crate::i18n::tr;
use crate::images::Want;
use crate::panels::search::crumb_of;
use crate::saver::File;
use crate::toolbar::popover;

const SIZE: f64 = 22.0;
const ICON: f64 = 12.0;
const FROM_RIGHT: f64 = 16.0;
const UNDER_HEADING: f64 = 15.0;
const INTO_CORNER: (f64, f64) = (-4.0, 5.0);
const WIDTH: Pixels = px(200.);
const HEIGHT: Pixels = px(240.);
const TEXT_HEIGHT: Pixels = px(54.);
const ROW_HEIGHT: Pixels = px(32.);
const GAP: Pixels = px(8.);
const PAUSE: Duration = Duration::from_millis(100);

#[derive(Default)]
pub struct CopyList {
    root: PathBuf,
    notes: HashMap<File, Copies>,
    reading: Option<Task<()>>,
    is_stale: bool,
}

impl CopyList {
    pub fn new(root: PathBuf) -> Self {
        Self {
            root,
            ..Self::default()
        }
    }

    pub fn read(&mut self, cx: &mut Context<Self>) {
        if self.reading.is_some() {
            self.is_stale = true;
            return;
        }
        let root = self.root.clone();
        self.reading = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(PAUSE).await;
            let _ = this.update(cx, |this, _| this.is_stale = false);
            let notes = cx.background_spawn(async move {
                let notes = board::list_copies(&root).into_iter();
                let file = |copies: &Copies| File {
                    folder: { copies.path.iter() }.fold(root.clone(), |it, name| it.join(name)),
                    name: copies.name.clone(),
                };
                notes.map(|copies| (file(&copies), copies)).collect()
            });
            let notes = notes.await;
            let _ = this.update(cx, |this, cx| {
                this.reading = None;
                if this.notes != notes {
                    this.notes = notes;
                    cx.notify();
                }
                if mem::take(&mut this.is_stale) {
                    this.read(cx);
                }
            });
        }));
    }
}

impl Placed {
    fn copies_area(&self) -> Area {
        let area = self.drawn_or_guessed_area();
        let from_right = area.w - FROM_RIGHT - SIZE;
        let (left, down) = INTO_CORNER;
        let (x, under) = if self.is_heading() {
            (left, UNDER_HEADING)
        } else if self.is_swatch() {
            (from_right, 0.0)
        } else if self.page.is_only_a_table() {
            (from_right, down)
        } else {
            (left, down)
        };
        Area {
            x,
            y: area.h - SIZE + under,
            w: SIZE,
            h: SIZE,
        }
    }
}

impl Canvas {
    pub fn share_copies(&mut self, copies: Entity<CopyList>, cx: &mut Context<Self>) {
        cx.observe(&copies, |_, _, cx| cx.notify()).detach();
        self.copies = copies;
        cx.notify();
    }

    pub(super) fn mark_copies(&mut self, cx: &App) {
        let notes = &self.copies.read(cx).notes;
        for index in 0..self.cards.len() {
            let has_copies = !notes.is_empty() && notes.contains_key(&self.file(index));
            self.cards[index].has_copies = has_copies;
        }
    }

    fn other_boards(&self, cx: &App) -> Option<(usize, Vec<(About, String)>)> {
        let index = self.index_of(self.showing_copies.as_ref()?)?;
        let copies = self.copies.read(cx).notes.get(&self.file(index))?;
        let here = self.path();
        let mut boards: Vec<(About, String)> = Vec::new();
        for (about, name) in &copies.cards {
            if about.path != here && boards.iter().all(|(it, _)| it.path != about.path) {
                boards.push((about.clone(), name.clone()));
            }
        }
        Some((copies.cards.len(), boards))
    }

    pub(super) fn want_copies(&self, scale: f64, cx: &App) -> Vec<Want> {
        let boards = self.other_boards(cx).map(|(_, boards)| boards);
        let boards = boards.unwrap_or_default().into_iter();
        let want = |(about, _): (About, String)| crumb_of(&self.root, &about, scale).want;
        boards.filter_map(want).collect()
    }

    fn press_copies(&mut self, name: &str, window: &mut Window, cx: &mut Context<Self>) {
        let was_open = self.showing_copies.as_deref() == Some(name);
        self.finish_editing(window, cx);
        self.showing_copies = (!was_open).then(|| name.into());
        cx.notify();
    }

    pub(super) fn render_copies(
        &self,
        card: &Placed,
        cx: &Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        if !card.has_copies {
            return None;
        }
        let scaled = |length: f64| px((length * self.view.zoom) as f32);
        let (area, name) = (card.copies_area(), card.name.clone());
        let bottom = card.drawn_or_guessed_area().h - area.y - SIZE;
        let ink = card
            .paper()
            .filter(|_| !card.is_compact())
            .map_or(cx.theme().foreground, |it| it.ink);
        let is_open = self.showing_copies.as_ref() == Some(&card.name);
        Some(
            div()
                .id("copies")
                .test_support()
                .role(Role::Button)
                .aria_label(tr!("card-synced-copies"))
                .when(!is_open, |button| {
                    button.tooltip(|window, cx| {
                        Tooltip::new(tr!("card-synced-copies")).build(window, cx)
                    })
                })
                .absolute()
                .left(scaled(area.x))
                .bottom(scaled(bottom))
                .size(scaled(SIZE))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .opacity(0.35)
                .hover(|button| button.opacity(0.8))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.press_copies(&name, window, cx);
                }))
                .child(Icon::new(IconName::Copy).size(scaled(ICON)).text_color(ink)),
        )
    }

    pub(super) fn render_copy_list(&self, cx: &Context<Self>) -> Option<Deferred> {
        let (total, boards) = self.other_boards(cx)?;
        let card = &self.cards[self.index_of(self.showing_copies.as_ref()?)?];
        let button = self.badge_bounds(card.spot, card.copies_area());
        let about = if boards.is_empty() {
            tr!("card-copies-here", count = total)
        } else {
            tr!("card-copies", count = total)
        };
        let height = TEXT_HEIGHT + (ROW_HEIGHT * boards.len() as f32).min(HEIGHT);
        let bottom = self.bounds.bottom() - GAP;
        let (anchor, corner) = if button.bottom() + GAP + height <= bottom {
            let corner = point(button.center().x, button.bottom() + GAP);
            (Anchor::TopCenter, corner)
        } else {
            let corner = point(button.center().x, button.top() - GAP);
            (Anchor::BottomCenter, corner)
        };
        let rows = boards.iter().map(|(about, name)| {
            let (path, name) = (about.path.clone(), name.clone());
            let home = home();
            let names = [home.as_ref()]
                .into_iter()
                .chain(about.titles.iter().map(String::as_str));
            let whole = SharedString::from(names.collect::<Vec<_>>().join(" / "));
            let label = about
                .titles
                .last()
                .map_or(home.as_ref(), String::as_str)
                .to_string();
            let hover = cx.theme().accent;
            div()
                .id(whole.clone())
                .test_support()
                .role(Role::Button)
                .aria_label(whole.clone())
                .tooltip(move |window, cx| Tooltip::new(whole.clone()).build(window, cx))
                .flex()
                .items_center()
                .gap(px(10.))
                .px(px(12.))
                .py(px(8.))
                .text_size(px(12.))
                .line_height(px(16.))
                .font_weight(FontWeight::SEMIBOLD)
                .cursor_pointer()
                .hover(move |row| row.bg(hover))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.showing_copies = None;
                    cx.emit(FindCard(path.clone(), name.clone()));
                    cx.notify();
                }))
                .child(crumb_of(&self.root, about, 1.0).draw(self.images.read(cx), CRUMB))
                .child(div().flex_1().min_w_0().truncate().child(label))
                .child(Icon::new(IconName::ChevronRight).flex_none().size(px(14.)))
        });
        let list = (!boards.is_empty()).then(|| {
            div()
                .id("copies-boards")
                .max_h(HEIGHT)
                .overflow_y_scroll()
                .border_t_1()
                .border_color(cx.theme().border)
                .children(rows)
        });
        let popover = popover(false, cx)
            .id("copies-list")
            .test_support()
            .w(WIDTH)
            .on_mouse_down_out(cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                if !button.contains(&event.position) {
                    this.showing_copies = None;
                    cx.notify();
                }
            }))
            .child(
                div()
                    .px(px(12.))
                    .py(px(10.))
                    .text_center()
                    .text_size(px(13.))
                    .line_height(px(17.))
                    .text_color(cx.theme().muted_foreground)
                    .child(about),
            )
            .children(list);
        let popover = anchored()
            .anchor(anchor)
            .position(corner)
            .snap_to_window_with_margin(GAP)
            .child(popover);
        Some(deferred(popover))
    }
}

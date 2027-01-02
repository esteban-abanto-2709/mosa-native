use std::path::Path;
use std::time::Duration;

use board::search::Place;
use board::{Error, Tags, Where, tag_key};
use gpui_kit::component::{ActiveTheme, Icon};
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::card::{BOARD_WIDTH, Placed};
use super::geometry::{Area, Spot};
use super::history::{Changes, Step, TagChange, Way};
use super::{Canvas, OpenTags, Released};
use crate::i18n::{self, explain, tr};
use crate::tags::{TagList, TagNames};
use crate::theme::palette;

type Edited = (TagChange, Vec<Where>);

pub(super) const SIZE: f64 = 24.0;
pub(super) const OUT: f64 = 10.0;
const PLAIN_WIDTH: f64 = 30.0;
const BESIDE_ARROW: f64 = 20.0;
const BESIDE_COPIES: f64 = 24.0;
const FROM_COPIES: f64 = 40.0;
const DIGIT_WIDTH: f64 = 7.8;
const HOVER_DELAY: Duration = Duration::from_millis(100);

fn badge(x: f64, y: f64, count: usize) -> Area {
    let digits = count.to_string().len() as f64;
    Area {
        x,
        y,
        w: PLAIN_WIDTH + DIGIT_WIDTH * digits,
        h: SIZE,
    }
}

impl Placed {
    pub(super) fn tag_badge(&self) -> Option<Area> {
        (!self.place.tags.is_empty()).then(|| self.badge_area())
    }

    pub(super) fn badge_area(&self) -> Area {
        let count = self.place.tags.len();
        let is_in_column = self.slot.is_some();
        if let Some(tile) = self.tile() {
            let left = if is_in_column {
                24.0
            } else {
                (BOARD_WIDTH - tile) / 2.0
            };
            let x = match is_in_column {
                _ if self.is_shortcut() => left + BESIDE_ARROW,
                true => left,
                false => left - OUT,
            };
            return badge(x, 58.0, count);
        }
        let bottom = match is_in_column {
            true if self.is_swatch() => 32.0,
            true => 2.0,
            false if self.is_swatch() || self.is_heading() => -16.0,
            false => -OUT,
        };
        let y = self.drawn_or_guessed_area().h - SIZE - bottom;
        let is_table = self.page.is_only_a_table();
        let has_copies = self.has_copies && !self.is_swatch();
        let left = if has_copies && !is_table {
            BESIDE_COPIES
        } else {
            -OUT
        };
        let mut area = badge(left, y, count);
        if is_in_column && self.is_note && !self.is_swatch() {
            let out = if has_copies && is_table {
                -FROM_COPIES
            } else {
                OUT
            };
            area.x = self.width + out - area.w;
        }
        area
    }
}

pub(super) fn column_badge(height: f64, tags: &[String]) -> Area {
    badge(-OUT, height - SIZE + OUT, tags.len())
}

fn apply(root: &Path, change: TagChange) -> Result<Edited, Error> {
    Ok(match change {
        TagChange::Rename { from, to } => {
            let left = board::rename_tag(root, &from, &to)?;
            let (from, to) = (to, from);
            (TagChange::Rename { from, to }, left)
        }
        TagChange::Recolor { name, from, to } => {
            board::recolor_tag(root, &name, to)?;
            let (from, to) = (to, from);
            (TagChange::Recolor { name, from, to }, Vec::new())
        }
        TagChange::Remove(name) => {
            let removed = board::remove_tag(root, &name)?;
            let left = removed.left.clone();
            (TagChange::Restore(Box::new(removed)), left)
        }
        TagChange::Restore(removed) => {
            let left = board::restore_tag(root, &removed)?;
            (TagChange::Remove(removed.name.clone()), left)
        }
    })
}

impl Canvas {
    pub fn share_tags(&mut self, tags: Entity<TagList>, cx: &mut Context<Self>) {
        cx.observe(&tags, |_, _, cx| cx.notify()).detach();
        self.tags = tags;
        cx.notify();
    }

    pub fn chosen_tags(&self) -> Vec<Vec<String>> {
        let cards = self.selected_cards().filter(|card| card.takes_tags());
        let cards = cards.map(|card| card.place.tags.clone());
        let columns = self.chosen_columns().map(|column| column.tags.clone());
        cards.chain(columns).collect()
    }

    pub fn add_tag(&mut self, name: &str, window: &mut Window, cx: &mut Context<Self>) {
        let key = tag_key(name);
        let add = |tags: &mut Vec<String>| {
            if !tags.iter().any(|tag| tag_key(tag) == key) {
                tags.push(name.into());
            }
        };
        self.change_tags(add, window, cx);
    }

    pub fn take_tag_off(&mut self, name: &str, window: &mut Window, cx: &mut Context<Self>) {
        let key = tag_key(name);
        let take_off = |tags: &mut Vec<String>| tags.retain(|tag| tag_key(tag) != key);
        self.change_tags(take_off, window, cx);
    }

    fn change_tags(
        &mut self,
        change: impl Fn(&mut Vec<String>),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let cards = self.selected_cards().filter(|card| card.takes_tags());
        let names = cards.map(|card| card.name.clone()).collect();
        let changes = Changes {
            cards: self.changed_cards(names, |place| change(&mut place.tags)),
            columns: self.changed_columns(&self.selected_columns, |it| change(&mut it.tags)),
            ..Changes::default()
        };
        self.put_back(changes, None, window, cx);
        let tags = self.tags.clone();
        let read = move |(), _: &mut Window, cx: &mut App| tags.update(cx, |it, cx| it.read(cx));
        self.saver
            .update(cx, |saver, cx| saver.run(|| (), read, window, cx));
    }

    pub fn edit_tag(
        &mut self,
        change: TagChange,
        way: Option<Way>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (root, this, tags) = (self.root.clone(), cx.weak_entity(), self.tags.clone());
        let action = match &change {
            TagChange::Rename { .. } => "rename",
            TagChange::Recolor { .. } => "color",
            TagChange::Remove(_) => "delete",
            TagChange::Restore(_) => "restore",
        };
        let done_to = change.clone();
        let work = move || {
            let result = apply(&root, change);
            (result, board::list_tags(&root))
        };
        let done = move |(result, list): (Result<Edited, Error>, Tags),
                         window: &mut Window,
                         cx: &mut App| {
            tags.update(cx, |tags, cx| tags.show(list, cx));
            let _ = this.update(cx, |this, cx| {
                let step = match result {
                    Ok((back, left)) => {
                        this.follow_tag(&done_to);
                        if !left.is_empty() {
                            let left = i18n::list(&left);
                            this.warn(tr!("warn-cant-tag-in", action = action, boards = left), cx);
                        }
                        Some(Step::Tag(back))
                    }
                    Err(error) => {
                        this.warn(
                            tr!("warn-cant-tag", action = action, error = explain(&error)),
                            cx,
                        );
                        if let Some(way) = way {
                            this.history.keep(way, Step::Tag(done_to));
                        }
                        None
                    }
                };
                cx.emit(Released);
                this.finish(way, step, window, cx);
            });
        };
        self.history.start();
        self.saver
            .update(cx, |saver, cx| saver.run(work, done, window, cx));
    }

    fn follow_tag(&mut self, change: &TagChange) {
        let cards = self.cards.iter_mut().map(|card| &mut card.place.tags);
        let all = cards.chain(self.columns.iter_mut().map(|it| &mut it.tags));
        match change {
            TagChange::Rename { from, to } => {
                let key = tag_key(from);
                let same = all
                    .flatten()
                    .filter(|tag: &&mut String| tag_key(tag) == key);
                same.for_each(|tag| tag.clone_from(to));
            }
            TagChange::Remove(name) => {
                let key = tag_key(name);
                all.for_each(|tags| tags.retain(|tag| tag_key(tag) != key));
            }
            TagChange::Recolor { .. } | TagChange::Restore(_) => {}
        }
    }

    pub fn chosen_badge(&self) -> Option<Bounds<Pixels>> {
        let card = self.selected_cards().next();
        let (corner, badge) = match card {
            Some(card) => (card.spot, card.badge_area()),
            None => {
                let column = self.chosen_columns().next()?;
                let Area { x, y, h, .. } = self.column_area(column);
                (Spot { x, y }, column_badge(h, &column.tags))
            }
        };
        Some(self.badge_bounds(corner, badge))
    }

    pub(super) fn badge_bounds(&self, corner: Spot, badge: Area) -> Bounds<Pixels> {
        let at = self.view.to_screen(Spot {
            x: corner.x + badge.x,
            y: corner.y + badge.y,
        });
        let scaled = |length: f64| px((length * self.view.zoom) as f32);
        Bounds {
            origin: self.bounds.origin + point(px(at.x as f32), px(at.y as f32)),
            size: size(scaled(badge.w), scaled(badge.h)),
        }
    }

    fn press_badge(&mut self, place: &Place, window: &mut Window, cx: &mut Context<Self>) {
        self.finish_editing(window, cx);
        self.clear_selection();
        match place {
            Place::Card(name) => self.selected.insert(name.clone()),
            Place::Column(id) => self.selected_columns.insert(id.clone()),
            Place::Line(_) => return,
        };
        cx.emit(OpenTags);
        cx.notify();
    }

    pub(super) fn badge_box(
        &self,
        id: &'static str,
        label: SharedString,
        area: Area,
        cx: &App,
    ) -> Stateful<Div> {
        self.badge_frame(id, area, cx)
            .role(Role::Button)
            .aria_label(label)
            .cursor_pointer()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
    }

    pub(super) fn badge_frame(&self, id: &'static str, area: Area, cx: &App) -> Stateful<Div> {
        let scaled = |length: f64| px((length * self.view.zoom) as f32);
        let shadow = BoxShadow::new(px(0.), scaled(1.0), palette(cx).tool_shadow);
        div()
            .id(id)
            .absolute()
            .left(scaled(area.x))
            .top(scaled(area.y))
            .w(scaled(area.w))
            .h(scaled(area.h))
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .bg(cx.theme().background)
            .shadow(vec![shadow.blur_radius(scaled(3.0))])
            .tooltip_show_delay(HOVER_DELAY)
    }

    pub(super) fn render_badge(
        &self,
        place: Place,
        area: Area,
        names: &[String],
        cx: &Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        if names.is_empty() {
            return None;
        }
        let scaled = |length: f64| px((length * self.view.zoom) as f32);
        let muted = cx.theme().muted_foreground;
        let label = tr!("card-tags", tags = names.join(", "));
        let (tags, shown) = (self.tags.clone(), names.to_vec());
        Some(
            self.badge_box("tags", label, area, cx)
                .test_support()
                .gap(scaled(4.0))
                .text_color(muted)
                .text_size(scaled(12.0))
                .line_height(scaled(12.0))
                .font_weight(FontWeight::SEMIBOLD)
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.press_badge(&place, window, cx);
                }))
                .tooltip(move |_, cx| {
                    let (names, tags) = (shown.clone(), tags.clone());
                    cx.new(|_| TagNames { names, tags }).into()
                })
                .child(
                    Icon::default()
                        .path("icons/tag.svg")
                        .size(scaled(14.0))
                        .text_color(muted),
                )
                .child(names.len().to_string()),
        )
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::prelude::v1::test;

    use super::*;

    fn placed(name: &str, entry: &str, text: &str) -> Placed {
        let dir = tempfile::tempdir().unwrap();
        let layout = format!(r#"{{ "cards": [{{ "name": "{name}", "x": 5, "y": 5{entry} }}] }}"#);
        fs::write(dir.path().join("board.json"), layout).unwrap();
        let file = dir.path().join(name);
        if Path::new(name).extension().is_some() {
            fs::write(file, text).unwrap();
        } else {
            fs::create_dir(file).unwrap();
        }
        let mut card = Placed::new(board::read(dir.path()).unwrap().remove(0));
        card.drawn_height = 60.0;
        card
    }

    #[test]
    fn a_badge_sits_where_it_does_not_cover_the_text() {
        let corner = |entry: &str| {
            let entry = format!(r#", "tags": ["x", "y"]{entry}"#);
            let area = placed("a.md", &entry, "text").badge_area();
            (area.x, area.y, area.w, area.h)
        };
        assert_eq!(corner(""), (-10.0, 46.0, 37.8, 24.0));
        assert_eq!(corner(r#", "style": "heading""#), (-10.0, 52.0, 37.8, 24.0));
        let board = placed("Menu", r#", "tags": ["x"]"#, "").badge_area();
        assert_eq!((board.x, board.y), (26.0, 58.0));

        let mut note = placed("a.md", r#", "tags": ["x"]"#, "text");
        note.has_copies = true;
        assert_eq!(note.badge_area().x, 24.0);

        let mut heading = placed("a.md", r#", "style": "heading", "tags": ["x"]"#, "Hi");
        heading.set_slot(Some(super::super::columns::Slot {
            width: 300.0,
            is_hidden: false,
            is_in_tray: false,
        }));
        let area = heading.badge_area();
        assert_eq!((area.x + area.w, area.y), (310.0, 34.0));
    }
}

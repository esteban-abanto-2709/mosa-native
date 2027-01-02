use board::search;
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::Canvas;
use super::card::{BOARD_TILE, Placed, ROW_TILE};
use super::geometry::{Area, FIT, FRAME, Spot, View};
use crate::images::Want;

const WHEEL_LINE: Pixels = px(20.);
const ZOOM_SPEED: f64 = 0.003;
const VIEW_MARGIN: f64 = 200.0;
const FRAMES: usize = 5;

impl Canvas {
    pub fn reveal(
        &mut self,
        place: &search::Place,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        use search::Place::{Card, Column, Line};
        let cards = match place {
            Card(name) => self.index_of(name).map(|_| vec![name.clone()]),
            Column(id) => self.column(id).map(|_| Vec::new()),
            Line(id) => self.line(id).map(|line| {
                let cards = line.ends().into_iter().filter_map(|end| end.card());
                cards.map(String::from).collect()
            }),
        };
        let Some(cards) = cards else {
            return false;
        };
        self.settle_down(window, cx);
        if let Card(name) = place
            && self.reveal_unsorted(name, cx)
        {
            return true;
        }
        self.unfold(&cards, window, cx);
        match place {
            Card(name) => {
                self.clear_selection();
                self.selected.insert(name.clone());
            }
            Column(id) => self.select_only_column(id.clone()),
            Line(id) => self.select_only_line(id.clone()),
        }
        self.frame(place.clone(), FRAMES, window, cx);
        cx.notify();
        true
    }

    fn frame(
        &mut self,
        place: search::Place,
        tries: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        Self::after_layout(window, cx, move |this, window, cx| {
            let area = match &place {
                search::Place::Card(name) => {
                    let index = this.index_of(name);
                    index.map(|index| this.cards[index].drawn_or_guessed_area())
                }
                search::Place::Column(id) => this.column(id).map(|it| this.column_area(it)),
                search::Place::Line(id) => this.line_area(id),
            };
            if let Some(area) = area {
                let Size { width, height } = this.bounds.size;
                let view = View::framing(&area, FRAME, width.into(), height.into());
                this.look_from(view, cx);
                if this.is_unsettled && tries > 0 {
                    this.frame(place, tries - 1, window, cx);
                }
            }
        });
    }

    pub fn zoom(&self) -> f64 {
        self.view.zoom
    }

    pub fn zoom_to(&mut self, zoom: f64, cx: &mut Context<Self>) {
        let Size { width, height } = self.bounds.size;
        let middle = Spot {
            x: f64::from(width) / 2.0,
            y: f64::from(height) / 2.0,
        };
        self.view.zoom_at(middle, zoom / self.view.zoom);
        self.follow_cursor();
        cx.notify();
    }

    pub fn scale_to_fit(&mut self, cx: &mut Context<Self>) {
        let Some(area) = self.areas().into_iter().reduce(Area::joined) else {
            return;
        };
        let Size { width, height } = self.bounds.size;
        self.view = View::framing(&area, FIT, width.into(), height.into());
        self.follow_cursor();
        cx.notify();
    }

    pub fn areas(&self) -> Vec<Area> {
        let cards = self.cards.iter().filter(|card| !card.is_hidden());
        let columns = self.columns.iter().map(|it| self.column_area(it));
        let all = cards.map(Placed::drawn_area).chain(columns);
        all.chain(self.line_areas()).collect()
    }

    pub fn look_from(&mut self, view: View, cx: &mut Context<Self>) {
        self.view = view;
        cx.notify();
    }

    pub(super) fn on_canvas(&self, position: Point<Pixels>) -> Spot {
        Spot {
            x: (position.x - self.bounds.origin.x).into(),
            y: (position.y - self.bounds.origin.y).into(),
        }
    }

    pub(super) fn scroll(&mut self, event: &ScrollEvent, _: &mut Window, cx: &mut Context<Self>) {
        let delta = event.delta.pixel_delta(WHEEL_LINE);
        let (dx, dy) = (f64::from(delta.x), f64::from(delta.y));
        if event.modifiers.control {
            let cursor = self.on_canvas(event.position);
            self.view.zoom_at(cursor, (dy * ZOOM_SPEED).exp());
        } else {
            self.view.pan(dx, dy);
        }
        self.follow_cursor();
        cx.notify();
    }

    pub(super) fn is_in_view(&self, index: usize) -> bool {
        let card = &self.cards[index];
        let is_near = || match card.slot {
            Some(_) => {
                let mut columns = self.columns.iter();
                let column = columns.find(|column| column.cards.contains(&card.name));
                column.is_none_or(|column| self.is_near(&self.column_area(column)))
            }
            None => self.is_near(&card.drawn_area()),
        };
        let is_typed = self.is_naming(index) || self.is_captioning(&card.name);
        !card.is_hidden() && (card.drawn_height == 0.0 || is_typed || is_near())
    }

    pub(super) fn is_near(&self, area: &Area) -> bool {
        let Size { width, height } = self.bounds.size;
        let view = Area {
            x: self.view.corner.x - VIEW_MARGIN,
            y: self.view.corner.y - VIEW_MARGIN,
            w: f64::from(width) / self.view.zoom + 2.0 * VIEW_MARGIN,
            h: f64::from(height) / self.view.zoom + 2.0 * VIEW_MARGIN,
        };
        view.overlaps(area)
    }

    pub(super) fn wanted_images(&self, scale: f64, cx: &App) -> Vec<Want> {
        let want = |card: &Placed| {
            let (tile, zoom) = if self.is_in_open_tray(card) {
                (ROW_TILE, 1.0)
            } else if card.is_hidden() || !self.is_near(&card.drawn_or_guessed_area()) {
                return None;
            } else {
                (BOARD_TILE, self.view.zoom)
            };
            if card.link.is_some() {
                return self.want_preview(card, zoom * scale);
            }
            card.want(self.folder.join(&card.name), tile, zoom * scale)
        };
        let wants = self.cards.iter().filter_map(want);
        let wants = wants.chain(self.want_guest(scale));
        wants.chain(self.want_copies(scale, cx)).collect()
    }
}

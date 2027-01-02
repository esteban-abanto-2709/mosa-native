use std::collections::HashSet;

use board::{Column, Height, Move, Place};
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::geometry::{Area, Spot};
use super::grid::snap_spot;
use super::history::{Changes, Moved, Seat, Step};
use super::lines::LineDrag;
use super::player::{self, Slider};
use super::{
    CLICK_DISTANCE, Canvas, MIN_HEIGHT, MIN_IMAGE_WIDTH, MIN_WIDTH, OpenBoard, OpenImage,
    OpenSwatch,
};

use crate::i18n::tr;

pub(super) struct Drag {
    pub(super) from: Spot,
    pub(super) pressed_at: Point<Pixels>,
    pub(super) cursor: Point<Pixels>,
    pub(super) adds: bool,
    pub(super) is_moving: bool,
    pub(super) action: Action,
}

pub(super) enum Action {
    Move {
        pressed: Pressed,
        grabbed: Grabbed,
    },
    Line(LineDrag),
    ResizeColumn(Column),
    Slide(String, Slider),
    Mark,
    Resize {
        index: usize,
        side: Side,
        drawn_height: f64,
        width: f64,
        height: Option<f64>,
    },
    Select {
        before: HashSet<String>,
        columns_before: HashSet<String>,
        lines_before: HashSet<String>,
    },
}

#[derive(Clone, Default)]
pub(super) struct Grabbed {
    pub(super) spots: Vec<(usize, Spot)>,
    pub(super) lifted: HashSet<String>,
    pub(super) is_from_tray: bool,
    pub(super) columns: Vec<Column>,
    pub(super) lines: Vec<board::Line>,
}

pub(super) enum Pressed {
    Card(usize),
    Column(String),
    Line(String),
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Side {
    Right,
    Bottom,
    Corner,
}

impl Canvas {
    pub(super) fn press(
        &mut self,
        name: &str,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        cx.stop_propagation();
        let Some(index) = self.index_of(name) else {
            return;
        };
        if self.is_editing(index) || self.is_naming(index) {
            return;
        }
        self.stop_editing(window, cx);
        self.focus.focus(window, cx);
        let task = Some(&self.cards[index]).filter(|card| card.shows_text());
        if !adds_to_selection(event)
            && let Some(at) = task.and_then(|card| card.page.task_at(event.position))
        {
            self.check_task(index, at, window, cx);
            return;
        }
        let name = &self.cards[index].name;
        let was_selected = self.selected.contains(name);
        if adds_to_selection(event) {
            self.may_name = false;
            if was_selected {
                self.selected.remove(name);
            } else {
                self.selected.insert(name.clone());
                self.grab(index, event);
            }
            cx.notify();
            return;
        }
        let is_only = self.selected.len() == 1 && self.selected_columns.is_empty();
        let is_board = self.cards[index].is_board();
        self.may_name = event.click_count == 1
            && was_selected
            && is_only
            && (is_board || self.cards[index].is_document());
        if !was_selected || event.click_count == 2 {
            self.select_only(index);
        }
        if event.click_count == 2 && self.cards[index].is_swatch() {
            window.prevent_default();
            cx.emit(OpenSwatch(self.cards[index].name.clone()));
        } else if event.click_count == 2 && self.cards[index].is_note {
            window.prevent_default();
            self.open_note(index, Some(event.position), window, cx);
        } else if event.click_count == 2 && self.cards[index].look.is_some() {
            let card = &self.cards[index];
            if card.is_renaming {
                return;
            }
            match self.destination(card) {
                Some(path) => cx.emit(OpenBoard {
                    path,
                    by_shortcut: !is_board,
                }),
                None => self.warn(tr!("board-gone"), cx),
            }
        } else if event.click_count == 2 && self.opens_outside(index) {
            window.prevent_default();
            self.open_outside(index, window, cx);
        } else if event.click_count == 2 && self.is_shown(index, cx) {
            window.prevent_default();
            cx.emit(OpenImage(self.cards[index].name.clone()));
        } else {
            self.grab(index, event);
        }
    }

    pub(super) fn resize(
        &mut self,
        index: usize,
        width: Option<f64>,
        height: Option<Height>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let card = &self.cards[index];
        if card.source.is_none() {
            let moved = self.save_card(index, card.spot, width, height, window, cx);
            self.share_look(index);
            self.history.record(Step::Move(vec![moved].into()));
            return;
        }
        let change = |place: &mut Place| {
            place.width = width.or(place.width);
            place.height = match height {
                Some(Height::Fixed(height)) => Some(height as f64),
                Some(Height::Auto) => None,
                None => place.height,
            };
        };
        let changes = self.changed_cards(vec![card.name.clone()], change);
        self.put_back(changes.into(), None, window, cx);
    }

    pub(super) fn grabbed(&self) -> Grabbed {
        Grabbed {
            spots: self.selected_spots(),
            lifted: HashSet::new(),
            is_from_tray: false,
            columns: self.movable_columns(),
            lines: self.loose_lines(),
        }
    }

    fn selected_spots(&self) -> Vec<(usize, Spot)> {
        let cards = self.cards.iter().enumerate();
        cards
            .filter(|(_, card)| card.slot.is_none() && !card.place.is_locked)
            .filter(|(_, card)| self.selected.contains(&card.name))
            .map(|(index, card)| (index, card.spot))
            .collect()
    }

    fn save_card(
        &mut self,
        index: usize,
        from: Spot,
        width: Option<f64>,
        height: Option<Height>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Moved {
        let card = &mut self.cards[index];
        let moved = Move {
            name: card.name.clone(),
            x: card.spot.x as i64,
            y: card.spot.y as i64,
            width: width.map(|width| width as i64),
            height,
        };
        let before = Seat {
            spot: from,
            place: card.place.clone(),
        };
        card.place = Place {
            position: Some((moved.x as f64, moved.y as f64)),
            width: moved.width.map(|width| width as f64).or(card.place.width),
            height: match height {
                Some(Height::Fixed(height)) => Some(height as f64),
                Some(Height::Auto) => None,
                None => card.place.height,
            },
            ..card.place.clone()
        };
        let step = Moved {
            name: card.name.clone(),
            from: card.seat(),
            to: before,
        };
        self.saver.update(cx, |saver, cx| {
            saver.save_move(&self.folder, moved, window, cx)
        });
        step
    }

    fn grab(&mut self, index: usize, event: &MouseDownEvent) {
        let mut grabbed = self.grabbed();
        let lifted = self.liftable_cards();
        for index in &lifted {
            let card = &self.cards[*index];
            grabbed.spots.push((*index, card.spot));
            grabbed.lifted.insert(card.name.clone());
        }
        let action = Action::Move {
            pressed: Pressed::Card(index),
            grabbed,
        };
        self.start_drag(event, action);
    }

    pub(super) fn press_side(
        &mut self,
        name: &str,
        side: Side,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        cx.stop_propagation();
        self.stop_editing(window, cx);
        self.focus.focus(window, cx);
        let Some(index) = self.index_of(name) else {
            return;
        };
        let card = &self.cards[index];
        let action = Action::Resize {
            index,
            side,
            drawn_height: card.drawn_height,
            width: card.width,
            height: card.height,
        };
        self.start_drag(event, action);
    }

    pub(super) fn start_drag(&mut self, event: &MouseDownEvent, action: Action) {
        self.drag = Some(Drag {
            from: self.view.to_canvas(self.on_canvas(event.position)),
            pressed_at: event.position,
            is_moving: false,
            cursor: event.position,
            adds: adds_to_selection(event),
            action,
        });
    }

    pub(super) fn press_empty(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.stop_editing(window, cx);
        if !adds_to_selection(event) {
            self.clear_selection();
        }
        let action = Action::Select {
            before: self.selected.clone(),
            columns_before: self.selected_columns.clone(),
            lines_before: self.selected_lines.clone(),
        };
        self.start_drag(event, action);
    }

    fn drag_to(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) {
        if let Some(drag) = &mut self.drag
            && drag.cursor != position
        {
            drag.cursor = position;
            self.follow_cursor();
            self.wait_to_pin(cx);
            cx.notify();
        }
    }

    pub(super) fn follow_cursor(&mut self) {
        let Some(drag) = &mut self.drag else {
            return;
        };
        let distance = (drag.cursor - drag.pressed_at).magnitude();
        drag.is_moving |= distance > CLICK_DISTANCE || !drag.action.waits();
        if !drag.is_moving {
            return;
        }
        let Some(drag) = &self.drag else {
            return;
        };
        let cursor = self.view.to_canvas(self.on_canvas(drag.cursor));
        match &drag.action {
            Action::Move { grabbed, .. } if grabbed.is_from_tray => {
                self.pile_up(&grabbed.clone(), cursor);
                self.aim(cursor);
            }
            Action::Move { grabbed, .. } => {
                let dx = (cursor.x - drag.from.x).round();
                let dy = (cursor.y - drag.from.y).round();
                self.move_all(&grabbed.clone(), dx, dy);
                self.aim(cursor);
            }
            Action::ResizeColumn(before) => {
                let before = before.clone();
                self.widen_column(&before, cursor.x - drag.from.x);
            }
            Action::Slide(name, slider) => {
                let (name, slider, at) = (name.clone(), *slider, drag.cursor);
                self.follow_slider(&name, slider, at);
            }
            Action::Line(line) => {
                let (line, tip) = (line.clone(), line.tip(cursor, drag.from));
                self.pull_line(&line, tip);
            }
            Action::Resize {
                index,
                side,
                drawn_height,
                width,
                height,
            } => {
                let resized = |size: f64, by: f64, min: f64| {
                    let is_moved = by.round() != 0.0;
                    is_moved.then(|| (size + by).max(min.min(size)).round())
                };
                let card = &mut self.cards[*index];
                if let Some(image) = &card.image {
                    let (seen_width, seen_height) = image.seen_size();
                    let across = cursor.x - drag.from.x;
                    let down = (cursor.y - drag.from.y) * seen_width / seen_height;
                    let by = match side {
                        Side::Right => across,
                        Side::Bottom => down,
                        Side::Corner => across.max(down),
                    };
                    card.width = resized(*width, by, MIN_IMAGE_WIDTH).unwrap_or(*width);
                    return;
                }
                if *side != Side::Bottom {
                    let by = cursor.x - drag.from.x;
                    let min = if card.is_audio() {
                        player::MIN_WIDTH
                    } else {
                        MIN_WIDTH
                    };
                    card.width = resized(*width, by, min).unwrap_or(*width);
                }
                if *side != Side::Right {
                    let by = cursor.y - drag.from.y;
                    card.height = resized(*drawn_height, by, MIN_HEIGHT).or(*height);
                }
            }
            Action::Mark => {}
            Action::Select {
                before,
                columns_before,
                lines_before,
            } => {
                let area = Area::between(drag.from, cursor);
                let columns = self.columns.iter().filter(|column| {
                    columns_before.contains(&column.id) || area.overlaps(&self.column_area(column))
                });
                self.selected_columns = columns.map(|column| column.id.clone()).collect();
                self.selected_lines = self
                    .shown_lines()
                    .filter(|line| lines_before.contains(&line.id) || self.is_touched(line, &area))
                    .map(|line| line.id.clone())
                    .collect();
                self.selected = self
                    .cards
                    .iter()
                    .filter(|card| {
                        let is_over = !card.is_hidden() && area.overlaps(&card.drawn_area());
                        is_over || before.contains(&card.name)
                    })
                    .map(|card| card.name.clone())
                    .collect();
            }
        }
    }

    pub(super) fn drop_drag(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let goes_to_tray = self.is_over_tray();
        let Some(drag) = self.drag.take() else {
            return;
        };
        let (gap, board) = (self.gap.take(), self.drop_board.take());
        self.release(cx);
        cx.notify();
        let (pressed, grabbed) = match drag.action {
            Action::Move { pressed, grabbed } => (pressed, grabbed),
            Action::ResizeColumn(before) => {
                let columns = self.columns_since(vec![before]);
                self.put_back(columns.into(), None, window, cx);
                return;
            }
            Action::Slide(name, _) => return self.drop_slider(&name, cx),
            Action::Line(line) => {
                self.hold = None;
                if drag.is_moving {
                    self.drop_line(line, window, cx);
                } else if line.edits_label {
                    self.start_labeling(line.line.id, window, cx);
                }
                return;
            }
            Action::Resize {
                index,
                width,
                height,
                ..
            } => {
                let card = &self.cards[index];
                let new_width = (card.width != width).then_some(card.width);
                let new_height = card.height.filter(|_| card.height != height);
                if new_width.is_some() || new_height.is_some() {
                    let fixed = new_height.map(|height| Height::Fixed(height as i64));
                    self.resize(index, new_width, fixed, window, cx);
                }
                return;
            }
            Action::Mark => {
                let end = self.view.to_canvas(self.on_canvas(drag.cursor));
                let area = Area::between(drag.from, end);
                let is_marked = drag.is_moving && area.w > 0.0 && area.h > 0.0;
                self.stop_marking(is_marked.then_some(area), cx);
                return;
            }
            Action::Select { .. } => return,
        };
        if let Some(board) = board {
            return self.drop_on_board(grabbed, board, window, cx);
        }
        let stays_loose = !goes_to_tray && gap.is_none() && !grabbed.is_from_tray;
        if drag.is_moving && stays_loose {
            let cursor = self.view.to_canvas(self.on_canvas(drag.cursor));
            let by = Spot {
                x: cursor.x - drag.from.x,
                y: cursor.y - drag.from.y,
            };
            self.snap_to_grid(&pressed, &grabbed, by);
        }
        let leaves_tray = grabbed.is_from_tray && drag.is_moving;
        if leaves_tray && !self.bounds.contains(&drag.cursor) {
            return;
        }
        let mut spots = grabbed.spots.iter();
        let is_still = !leaves_tray
            && spots.all(|(index, spot)| self.cards[*index].spot == *spot)
            && grabbed.columns.iter().all(|it| self.columns.contains(it))
            && grabbed.lines.iter().all(|it| self.lines.contains(it));
        if is_still {
            match pressed {
                _ if drag.adds || drag.is_moving => {}
                Pressed::Card(index) => self.select_only(index),
                Pressed::Column(id) => self.select_only_column(id),
                Pressed::Line(id) => self.select_only_line(id),
            }
            return;
        }
        if goes_to_tray || gap.is_some() || !grabbed.lifted.is_empty() {
            self.drop_cards(grabbed, gap, goes_to_tray, window, cx);
        } else {
            self.save_all(grabbed, window, cx);
        }
    }

    fn snap_to_grid(&mut self, pressed: &Pressed, grabbed: &Grabbed, by: Spot) {
        let by = snap_spot(by);
        if matches!(pressed, Pressed::Line(_)) {
            return self.move_all(grabbed, by.x, by.y);
        }
        for (index, _) in &grabbed.spots {
            let card = &mut self.cards[*index];
            card.spot = snap_spot(card.spot);
        }
        self.snap_columns(&grabbed.columns);
        self.move_lines(&grabbed.lines, by.x, by.y);
    }

    pub(super) fn move_all(&mut self, grabbed: &Grabbed, dx: f64, dy: f64) {
        for (index, spot) in &grabbed.spots {
            self.cards[*index].spot = spot.moved(dx, dy);
        }
        self.move_columns(&grabbed.columns, dx, dy);
        self.move_lines(&grabbed.lines, dx, dy);
    }

    pub(super) fn save_all(
        &mut self,
        grabbed: Grabbed,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let spots = grabbed.spots;
        let columns = self.columns_since(grabbed.columns);
        let lines = self.changes_since(grabbed.lines);
        if columns.is_empty() && lines.is_empty() {
            let save = |(index, spot)| self.save_card(index, spot, None, None, window, cx);
            let moved: Vec<_> = spots.into_iter().map(save).collect();
            if !moved.is_empty() {
                self.history.record(Step::Move(moved.into()));
            }
            return;
        }
        let moved = spots.into_iter().map(|(index, spot)| {
            let card = &self.cards[index];
            let (from, mut to) = (card.seat(), card.seat());
            to.place.position = Some((to.spot.x, to.spot.y));
            Moved {
                name: card.name.clone(),
                from: Seat { spot, ..from },
                to,
            }
        });
        let changes = Changes {
            cards: moved.collect(),
            columns,
            lines,
            order: None,
        };
        self.put_back(changes, None, window, cx);
    }

    pub(super) fn listen_to_mouse(this: &Entity<Self>, over: Hitbox, window: &mut Window) {
        let (entity, over_lines) = (this.clone(), over.clone());
        window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
            let is_press = phase == DispatchPhase::Capture && event.button == MouseButton::Left;
            if is_press && over_lines.is_hovered(window) {
                entity.update(cx, |this, cx| this.press_line(event, window, cx));
            }
        });
        let (entity, over_lines) = (this.clone(), over.clone());
        window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
            let is_press = phase == DispatchPhase::Capture && event.button == MouseButton::Right;
            if is_press && over_lines.is_hovered(window) {
                entity.update(cx, |this, cx| this.press_line_menu(event, window, cx));
            }
        });
        let (entity, over_lines) = (this.clone(), over.clone());
        window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
            if phase == DispatchPhase::Capture {
                entity.update(cx, |this, cx| {
                    if this.pan_to(event, cx) {
                        return;
                    }
                    if event.dragging() {
                        this.drag_to(event.position, cx);
                    } else {
                        this.drop_drag(window, cx);
                        this.point_at(over_lines.is_hovered(window), event.position, cx);
                    }
                });
            }
        });
        let entity = this.clone();
        window.on_mouse_event(move |event: &ScrollEvent, phase, window, cx| {
            let is_zoom = event.modifiers.control && over.should_handle_scroll(window);
            if phase == DispatchPhase::Capture && is_zoom {
                entity.update(cx, |this, cx| this.scroll(event, window, cx));
                cx.stop_propagation();
            }
        });
        let entity = this.clone();
        window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
            if phase == DispatchPhase::Capture {
                entity.update(cx, |this, cx| this.release_pan(event, window, cx));
            }
        });
        let entity = this.clone();
        window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
            if phase == DispatchPhase::Capture && event.button == MouseButton::Left {
                entity.update(cx, |this, cx| {
                    this.drag_to(event.position, cx);
                    let link = this.clicked_link(event.position);
                    this.drop_drag(window, cx);
                    if let Some((card, link)) = link {
                        this.follow(card, link.url(), cx);
                    }
                });
            }
        });
    }
}

pub(super) fn adds_to_selection(event: &MouseDownEvent) -> bool {
    let Modifiers {
        shift,
        control,
        platform,
        ..
    } = event.modifiers;
    shift || control || platform
}

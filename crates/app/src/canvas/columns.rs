use std::collections::{HashMap, HashSet};

use board::search::Place;
use board::{Column, ColumnChange};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{ActiveTheme, Icon};
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::card::{Placed, count_label};
use super::comments::{column_bubble, column_padlock};
use super::draw::{EDGE, GRIP, GRIP_SIZE, MIN_GRIP, SELECTION_WIDTH};
use super::geometry::{Area, Spot, reading_order};
use super::grid::snap;
use super::history::{Changes, Moved, Seat};
use super::mouse::{Action, Drag, Grabbed, Pressed, adds_to_selection};
use super::pan::keep_presses;
use super::tags::column_badge;
use super::{CLICK_DISTANCE, Canvas, DOUBLE_CLICK_WAIT, tray};
use crate::i18n::tr;
use crate::theme::{HEADING_FONT, Paper, palette};

const WIDTH: f64 = 338.0;
pub(super) const DROP_OFFSET: (f64, f64) = (WIDTH / 2.0, 30.0);
const MIN_WIDTH: f64 = 200.0;
const HEADER: f64 = 78.0;
const FOOT: f64 = 100.0;
const PADDING: f64 = 8.0;
const GAP: f64 = 8.0;
const TITLE_SIDE: f64 = 32.0;
const TITLE_TOP: f64 = 17.0;
const TITLE_SIZE: f64 = 17.0;
const TITLE_HEIGHT: f64 = 25.0;
const LONGEST_TITLE: usize = 200;
const TOGGLE: f64 = 24.0;
const TOGGLE_ICON: f64 = 16.0;
const SMALL_SIZE: f64 = 12.0;
const SMALL_HEIGHT: f64 = 16.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Slot {
    pub(super) width: f64,
    pub(super) is_hidden: bool,
    pub(super) is_in_tray: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Gap {
    column: String,
    index: usize,
    size: f64,
}

pub(super) struct Titling {
    id: String,
    field: Entity<InputState>,
    _changes: Subscription,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Layer {
    Card(usize),
    Column(usize),
}

fn width_of(column: &Column) -> f64 {
    column.width.unwrap_or(WIDTH).max(MIN_WIDTH)
}

pub(super) fn stack(
    cards: &mut [Placed],
    columns: &[Column],
    lifted: &HashSet<String>,
    gap: Option<&Gap>,
) -> HashMap<String, f64> {
    let listed: HashSet<_> = columns.iter().flat_map(|column| &column.cards).collect();
    let mut places = HashMap::new();
    for (index, card) in cards.iter_mut().enumerate() {
        if listed.contains(&card.name) {
            places.insert(card.name.clone(), index);
        } else {
            let is_unsorted = card.place.position.is_none() && !lifted.contains(&card.name);
            card.set_slot(is_unsorted.then_some(tray::SLOT));
        }
    }
    let mut heights = HashMap::new();
    for column in columns {
        let slot = Slot {
            width: width_of(column) - 2.0 * PADDING,
            is_hidden: column.is_collapsed,
            is_in_tray: false,
        };
        let mut end = HEADER;
        let mut gap = gap.filter(|gap| gap.column == column.id && !column.is_collapsed);
        let stays = column.cards.iter().filter(|name| !lifted.contains(*name));
        for (at, index) in stays.filter_map(|name| places.get(name)).enumerate() {
            if let Some(gap) = gap.take_if(|gap| gap.index == at) {
                end += gap.size + GAP;
            }
            let card = &mut cards[*index];
            card.set_slot(Some(slot));
            card.spot = Spot {
                x: column.x + PADDING,
                y: column.y + end,
            };
            end += card.drawn_or_guessed_area().h + GAP;
        }
        let is_empty = end == HEADER;
        end += gap.map_or(0.0, |gap| gap.size + GAP);
        let height = if column.is_collapsed {
            HEADER
        } else if is_empty {
            (HEADER + FOOT).max(end - GAP + PADDING)
        } else {
            end - GAP + PADDING
        };
        heights.insert(column.id.clone(), height);
    }
    heights
}

pub(super) fn draw_draft(zoom: f64, cx: &App) -> Div {
    let scaled = |length: f64| px((length * zoom) as f32);
    div()
        .w(scaled(WIDTH))
        .h(scaled(HEADER + FOOT))
        .pt(scaled(TITLE_TOP))
        .rounded(scaled(4.0))
        .bg(cx.theme().background)
        .text_center()
        .font_family(HEADING_FONT)
        .font_weight(FontWeight::SEMIBOLD)
        .text_size(scaled(TITLE_SIZE))
        .line_height(scaled(TITLE_HEIGHT))
        .text_color(palette(cx).placeholder)
        .child(tr!("column-untitled"))
}

pub(super) fn area_of(column: &Column, heights: &HashMap<String, f64>) -> Area {
    Area {
        x: column.x,
        y: column.y,
        w: width_of(column),
        h: heights.get(&column.id).copied().unwrap_or(HEADER),
    }
}

impl Canvas {
    pub fn stack_cards(&mut self) {
        self.is_unsettled = false;
        let lifted = match self.drag.as_ref().filter(|drag| drag.is_moving) {
            Some(Drag {
                action: Action::Move { grabbed, .. },
                ..
            }) => &grabbed.lifted,
            _ => &HashSet::new(),
        };
        let gap = self.gap.as_ref();
        self.column_heights = stack(&mut self.cards, &self.columns, lifted, gap);
        self.tray.is_open &= self.drags_from_tray() || self.unsorted().next().is_some();
        let is_open = self.tray.is_open;
        let is_unseen = |card: &&Placed| card.is_hidden() && !(is_open && card.is_in_tray());
        for card in self.cards.iter().filter(is_unseen) {
            self.selected.remove(&card.name);
        }
    }

    pub(super) fn column_area(&self, column: &Column) -> Area {
        area_of(column, &self.column_heights)
    }

    pub(super) fn loose_layers(&self) -> Vec<Layer> {
        let over = |name: Option<&String>| {
            let columns = self.columns.iter().enumerate();
            let columns = columns.filter(|(_, column)| column.above.as_ref() == name);
            let layers = columns.map(|(index, _)| Layer::Column(index));
            layers.collect::<Vec<_>>()
        };
        let mut layers = over(None);
        for (index, card) in self.cards.iter().enumerate() {
            if card.slot.is_none() {
                layers.push(Layer::Card(index));
            }
            layers.extend(over(Some(&card.name)));
        }
        layers
    }

    pub(super) fn layers(&self) -> Vec<Layer> {
        let mut all = Vec::new();
        for layer in self.loose_layers() {
            let inside = match layer {
                Layer::Card(_) => &[][..],
                Layer::Column(index) => &self.columns[index].cards,
            };
            all.push(layer);
            let inside = inside.iter().filter_map(|name| self.index_of(name));
            all.extend(inside.map(Layer::Card));
        }
        let dragged = self.dragged_cards();
        all.retain(|layer| !matches!(layer, Layer::Card(index) if dragged.contains(index)));
        all.extend(dragged.into_iter().map(Layer::Card));
        all
    }

    pub(super) fn dragged_cards(&self) -> Vec<usize> {
        match self.drag.as_ref().filter(|drag| drag.is_moving) {
            Some(Drag {
                action: Action::Move { grabbed, .. },
                ..
            }) => grabbed.spots.iter().map(|(index, _)| *index).collect(),
            _ => Vec::new(),
        }
    }

    pub(super) fn liftable_cards(&self) -> Vec<usize> {
        let columns = self.columns.iter();
        let columns = columns.filter(|column| !self.selected_columns.contains(&column.id));
        let names = columns.flat_map(|column| &column.cards);
        let names = names.filter(|name| self.selected.contains(*name));
        let cards = names.filter_map(|name| self.index_of(name));
        cards
            .filter(|index| !self.cards[*index].place.is_locked)
            .collect()
    }

    pub(super) fn aim(&mut self, cursor: Spot) {
        let before = self.gap.take();
        self.drop_board = self.find_board(cursor);
        self.gap = self.find_gap(cursor);
        if let Some(board) = &self.drop_board {
            let gap = self.gap.take().filter(|gap| {
                let column = self.column(&gap.column);
                column.is_some_and(|column| column.cards.contains(board))
            });
            self.gap = gap.map(|gap| before.filter(|it| it.column == gap.column).unwrap_or(gap));
        }
    }

    fn droppable(&self) -> Option<&Grabbed> {
        let Action::Move { pressed, grabbed } = &self.drag.as_ref()?.action else {
            return None;
        };
        let is_free = grabbed.is_from_tray || self.selected_columns.is_empty();
        let can_drop = matches!(pressed, Pressed::Card(_))
            && !grabbed.spots.is_empty()
            && is_free
            && !self.is_dragging_outside()
            && !self.is_over_tray();
        can_drop.then_some(grabbed)
    }

    fn find_board(&self, cursor: Spot) -> Option<String> {
        let grabbed = self.droppable()?;
        let is_dragged = |index: usize| grabbed.spots.iter().any(|(at, _)| *at == index);
        let is_over = |layer: &Layer| match *layer {
            Layer::Column(index) => self.column_area(&self.columns[index]).contains(cursor),
            Layer::Card(index) => {
                let card = &self.cards[index];
                let is_seen = !is_dragged(index) && !card.is_hidden();
                is_seen && card.drawn_or_guessed_area().contains(cursor)
            }
        };
        match self.layers().into_iter().rev().find(is_over)? {
            Layer::Card(index) => {
                let dragged = grabbed.spots.iter().map(|(at, _)| &*self.cards[*at].name);
                let card = &self.cards[index];
                self.takes_cards(card, dragged).then(|| card.name.clone())
            }
            Layer::Column(_) => None,
        }
    }

    fn find_gap(&self, cursor: Spot) -> Option<Gap> {
        let grabbed = self.droppable()?;
        let is_over = |column: &&Column| self.column_area(column).contains(cursor);
        let layers = self.layers().into_iter().rev();
        let columns = layers.filter_map(|layer| match layer {
            Layer::Column(index) => Some(&self.columns[index]),
            Layer::Card(_) => None,
        });
        let column = { columns }.find(is_over)?;
        let stays = column.cards.iter().filter_map(|name| self.index_of(name));
        let stays = stays.map(|index| &self.cards[index]);
        let stays = stays.filter(|card| !grabbed.lifted.contains(&card.name));
        let (mut index, mut top) = (0, column.y + HEADER);
        for card in stays {
            let area = card.drawn_or_guessed_area();
            let is_aimed = self.drop_board.as_ref() == Some(&card.name);
            let seen_top = if card.is_compact() { area.y } else { top };
            if !column.is_collapsed && !is_aimed && seen_top + area.h / 2.0 >= cursor.y {
                break;
            }
            index += 1;
            top += area.h + GAP;
        }
        let dragged = grabbed.spots.iter();
        let heights = dragged.map(|(index, _)| self.cards[*index].drawn_or_guessed_area().h);
        Some(Gap {
            column: column.id.clone(),
            index,
            size: heights.sum::<f64>() + GAP * (grabbed.spots.len() - 1) as f64,
        })
    }

    pub(super) fn drop_cards(
        &mut self,
        grabbed: Grabbed,
        gap: Option<Gap>,
        goes_to_tray: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if goes_to_tray {
            for line in &grabbed.lines {
                self.show_line(None, Some(line));
            }
        }
        let areas = grabbed.spots.iter();
        let areas: Vec<_> = areas
            .map(|(index, _)| self.cards[*index].drawn_or_guessed_area())
            .collect();
        let names = reading_order(&areas).into_iter();
        let names: Vec<_> = names
            .map(|at| self.cards[grabbed.spots[at].0].name.clone())
            .collect();
        let ids = self
            .columns
            .iter()
            .map(|column| column.id.clone())
            .collect();
        let columns = self.changed_columns(&ids, |column| {
            column.cards.retain(|card| !names.contains(card));
            if let Some(gap) = gap.as_ref().filter(|gap| gap.column == column.id) {
                let index = gap.index.min(column.cards.len());
                column.cards.splice(index..index, names.iter().cloned());
            }
        });
        let cards = grabbed.spots.into_iter().map(|(index, spot)| {
            let card = &self.cards[index];
            let (from, mut to) = (card.seat(), card.seat());
            if goes_to_tray {
                to.place.position = None;
            } else if gap.is_none() {
                to.place.position = Some((to.spot.x, to.spot.y));
            }
            Moved {
                name: card.name.clone(),
                from: Seat { spot, ..from },
                to,
            }
        });
        let changes = Changes {
            cards: cards.collect(),
            columns,
            lines: self.changes_since(grabbed.lines),
            order: None,
        };
        if gap.is_none() || !changes.columns.is_empty() || !changes.lines.is_empty() {
            self.put_back(changes, None, window, cx);
        }
    }

    pub(super) fn column(&self, id: &str) -> Option<&Column> {
        self.columns.iter().find(|column| column.id == id)
    }

    pub(super) fn chosen_columns(&self) -> impl Iterator<Item = &Column> + Clone {
        let is_chosen = |column: &&Column| self.selected_columns.contains(&column.id);
        self.columns.iter().filter(is_chosen)
    }

    pub(super) fn movable_columns(&self) -> Vec<Column> {
        let movable = self.chosen_columns().filter(|column| !column.is_locked);
        movable.cloned().collect()
    }

    pub(super) fn select_only_column(&mut self, id: String) {
        self.clear_selection();
        self.selected_columns.insert(id);
    }

    pub(super) fn holds_columns(&self) -> bool {
        let is_busy = self.editing.is_some()
            || self.naming.is_some()
            || self.captioning.is_some()
            || self.titling.is_some();
        let action = self.drag.as_ref().map(|drag| &drag.action);
        is_busy || matches!(action, Some(Action::Move { .. } | Action::ResizeColumn(_)))
    }

    pub(super) fn add_column(&mut self, at: Spot, window: &mut Window, cx: &mut Context<Self>) {
        let (left, top) = DROP_OFFSET;
        let above = self.cards.last().map(|card| card.name.clone());
        let column = Column::new(at.x - left, at.y - top, above);
        let id = column.id.clone();
        self.focus(window, cx);
        let (from, to) = (None, Some(column));
        self.put_back(vec![ColumnChange { from, to }].into(), None, window, cx);
        self.select_only_column(id.clone());
        self.start_titling(id, window, cx);
    }

    pub(super) fn forget_columns(&mut self, ids: &[String]) {
        self.columns.retain(|column| !ids.contains(&column.id));
        self.selected_columns.retain(|id| !ids.contains(id));
    }

    pub(super) fn forget_card(&mut self, name: &str) {
        let index = self.index_of(name).and_then(|index| index.checked_sub(1));
        let below = index.map(|index| self.cards[index].name.clone());
        for column in &mut self.columns {
            column.remove(name);
            if column.above.as_deref() == Some(name) {
                column.above = below.clone();
            }
        }
    }

    pub(super) fn take_back(&mut self, saved: &[Column], names: &[String]) {
        for saved in saved {
            let index = self.columns.iter().position(|it| it.id == saved.id);
            let Some(index) = index else {
                self.columns.push(saved.clone());
                continue;
            };
            if saved.above.as_ref().is_some_and(|it| names.contains(it)) {
                self.columns[index].above = saved.above.clone();
            }
            for (at, name) in saved.cards.iter().enumerate() {
                let is_shown = self.columns.iter().any(|it| it.cards.contains(name));
                if names.contains(name) && !is_shown {
                    let cards = &mut self.columns[index].cards;
                    cards.insert(at.min(cards.len()), name.clone());
                }
            }
        }
    }

    pub(super) fn show_column(&mut self, from: Option<&Column>, to: Option<&Column>) {
        let Some(id) = from.or(to).map(|column| column.id.clone()) else {
            return;
        };
        let index = self.columns.iter().position(|column| column.id == id);
        match (index, to) {
            (Some(index), Some(to)) => self.columns[index] = to.clone(),
            (None, Some(to)) => self.columns.push(to.clone()),
            (Some(index), None) => {
                self.columns.remove(index);
                self.selected_columns.remove(&id);
            }
            (None, None) => {}
        }
    }

    pub(super) fn refuse_columns(&mut self, changes: &[ColumnChange]) {
        for change in changes {
            if self.column(change.id()) == change.to.as_ref() {
                self.show_column(change.to.as_ref(), change.from.as_ref());
            }
        }
    }

    pub(super) fn columns_since(&self, before: Vec<Column>) -> Vec<ColumnChange> {
        let change = |before: Column| ColumnChange {
            to: self.column(&before.id).cloned(),
            from: Some(before),
        };
        let changes = before.into_iter().map(change);
        changes
            .filter(|it| it.to.is_some() && it.from != it.to)
            .collect()
    }

    pub(super) fn changed_columns(
        &self,
        ids: &HashSet<String>,
        change: impl Fn(&mut Column),
    ) -> Vec<ColumnChange> {
        let chosen = self.columns.iter().filter(|it| ids.contains(&it.id));
        let changed = |from: &Column| {
            let mut to = from.clone();
            change(&mut to);
            (*from != to).then(|| ColumnChange {
                from: Some(from.clone()),
                to: Some(to),
            })
        };
        chosen.filter_map(changed).collect()
    }

    fn change_column(
        &mut self,
        id: String,
        change: impl Fn(&mut Column),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let changes = self.changed_columns(&[id].into(), change);
        self.put_back(changes.into(), None, window, cx);
    }

    pub(super) fn move_columns(&mut self, started_at: &[Column], dx: f64, dy: f64) {
        for before in started_at {
            let at = Spot {
                x: before.x,
                y: before.y,
            };
            let at = at.moved(dx, dy);
            if let Some(column) = self.columns.iter_mut().find(|it| it.id == before.id) {
                (column.x, column.y) = (at.x, at.y);
            }
        }
    }

    pub(super) fn snap_columns(&mut self, moved: &[Column]) {
        for moved in moved {
            if let Some(column) = self.columns.iter_mut().find(|it| it.id == moved.id) {
                (column.x, column.y) = (snap(column.x), snap(column.y));
            }
        }
    }

    pub(super) fn widen_column(&mut self, before: &Column, by: f64) {
        if let Some(column) = self.columns.iter_mut().find(|it| it.id == before.id) {
            column.width = if by.round() == 0.0 {
                before.width
            } else {
                Some((width_of(before) + by).max(MIN_WIDTH).round())
            };
        }
    }

    fn press_column(
        &mut self,
        id: &str,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        cx.stop_propagation();
        if self.titling.as_ref().is_some_and(|it| it.id == id) {
            return;
        }
        self.stop_editing(window, cx);
        self.focus(window, cx);
        cx.notify();
        let was_selected = self.selected_columns.contains(id);
        let is_only = self.selected.is_empty() && self.selected_columns.len() == 1;
        let adds = adds_to_selection(event);
        self.may_name = !adds && event.click_count == 1 && was_selected && is_only;
        if adds && was_selected {
            self.selected_columns.remove(id);
            return;
        }
        if adds {
            self.selected_columns.insert(id.into());
        } else if !was_selected {
            self.select_only_column(id.into());
        }
        let action = Action::Move {
            pressed: Pressed::Column(id.into()),
            grabbed: self.grabbed(),
        };
        self.start_drag(event, action);
    }

    fn press_column_side(
        &mut self,
        id: &str,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        cx.stop_propagation();
        self.stop_editing(window, cx);
        self.focus(window, cx);
        if let Some(column) = self.column(id).cloned() {
            self.start_drag(event, Action::ResizeColumn(column));
        }
    }

    fn click_title(
        &mut self,
        id: String,
        event: &ClickEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let ClickEvent::Mouse(MouseClickEvent { down, up }) = event else {
            return;
        };
        let distance = (up.position - down.position).magnitude();
        if !std::mem::take(&mut self.may_name) || distance > CLICK_DISTANCE {
            return;
        }
        self.naming_soon = Some(cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(DOUBLE_CLICK_WAIT).await;
            let _ = this.update_in(cx, |this, window, cx| this.start_titling(id, window, cx));
        }));
    }

    pub(super) fn start_titling(
        &mut self,
        id: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(title) = self.column(&id).map(|column| column.title.clone()) else {
            return;
        };
        let field = cx.new(|cx| {
            let mut field = InputState::new(window, cx).placeholder(tr!("column-untitled"));
            field.set_value(title, window, cx);
            field.focus(window, cx);
            field.select_all(window, cx);
            field
        });
        let changes = cx.subscribe_in(&field, window, |this, _, event, window, cx| match event {
            InputEvent::PressEnter { .. } => this.stop_editing(window, cx),
            InputEvent::Change => cx.notify(),
            _ => {}
        });
        self.titling = Some(Titling {
            id,
            field,
            _changes: changes,
        });
        cx.notify();
    }

    pub(super) fn stop_titling(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Titling { id, field, .. }) = self.titling.take() else {
            return;
        };
        let typed = field.read(cx).value();
        let title: String = typed.trim().chars().take(LONGEST_TITLE).collect();
        self.change_column(id, |column| column.title = title.clone(), window, cx);
        self.focus(window, cx);
    }

    pub(super) fn unfold(&mut self, cards: &[String], window: &mut Window, cx: &mut Context<Self>) {
        let holds = |column: &&Column| {
            column.is_collapsed && cards.iter().any(|card| column.cards.contains(card))
        };
        let folded = self.columns.iter().filter(holds);
        let folded = folded.map(|column| column.id.clone()).collect();
        let changes = self.changed_columns(&folded, |column| column.is_collapsed = false);
        self.put_back(changes.into(), None, window, cx);
    }

    fn toggle_column(&mut self, id: String, window: &mut Window, cx: &mut Context<Self>) {
        self.settle_down(window, cx);
        let toggle = |column: &mut Column| column.is_collapsed = !column.is_collapsed;
        self.change_column(id, toggle, window, cx);
    }

    fn count(&self, column: &Column) -> SharedString {
        let cards = column.cards.iter().filter_map(|name| self.index_of(name));
        let (mut boards, mut plain, mut documents) = (0, 0, 0);
        for card in cards.map(|index| &self.cards[index]) {
            match &card.look {
                Some(_) => boards += 1,
                None if card.is_document() => documents += 1,
                None => plain += 1,
            }
        }
        count_label(boards, plain, documents)
    }

    #[cfg(test)]
    pub fn column_count(&self, id: &str) -> SharedString {
        let column = self.columns.iter().find(|column| column.id == id);
        self.count(column.unwrap())
    }

    pub(super) fn render_column(&self, index: usize, cx: &Context<Self>) -> Option<AnyElement> {
        let column = &self.columns[index];
        let area = self.column_area(column);
        if !self.is_near(&area) {
            return None;
        }
        let scaled = |length: f64| px((length * self.view.zoom) as f32);
        let corner = self.view.to_screen(Spot {
            x: area.x,
            y: area.y,
        });
        let colors = palette(cx);
        let paper = column.color.map(Paper::new);
        let ink = paper.map_or(colors.text, |paper| paper.ink);
        let faint = |plain: Hsla| paper.map_or(plain, |paper| paper.ink.opacity(0.7));
        let small = |text: SharedString| {
            div()
                .text_size(scaled(SMALL_SIZE))
                .line_height(scaled(SMALL_HEIGHT))
                .text_color(faint(colors.subtle))
                .child(text)
        };
        let id = column.id.clone();
        let titling = self.titling.as_ref().filter(|it| it.id == id);
        let title = match titling {
            Some(titling) => {
                let field = Input::new(&titling.field)
                    .id("column-title")
                    .aria_label(tr!("column-column-title"))
                    .appearance(false)
                    .p_0()
                    .text_center()
                    .text_color(ink)
                    .text_size(scaled(TITLE_SIZE))
                    .line_height(scaled(TITLE_HEIGHT));
                let field = Styled::h(field, scaled(TITLE_HEIGHT));
                keep_presses(div().id("title")).w_full().child(field)
            }
            None => {
                let (color, text) = if column.title.is_empty() {
                    (faint(colors.placeholder), tr!("column-untitled"))
                } else {
                    (ink, column.title.clone().into())
                };
                let id = id.clone();
                div()
                    .id("title")
                    .truncate()
                    .text_color(color)
                    .child(text)
                    .on_click(cx.listener(move |this, event, window, cx| {
                        this.click_title(id.clone(), event, window, cx);
                    }))
            }
        };
        let header = div()
            .flex()
            .flex_col()
            .h(scaled(HEADER))
            .px(scaled(TITLE_SIDE))
            .pt(scaled(TITLE_TOP))
            .text_center()
            .child(
                title
                    .h(scaled(TITLE_HEIGHT))
                    .font_family(HEADING_FONT)
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(scaled(TITLE_SIZE))
                    .line_height(scaled(TITLE_HEIGHT)),
            )
            .child(small(self.count(column)));
        let is_empty = !column.is_collapsed && column.cards.is_empty();
        let hint = is_empty.then(|| {
            small(tr!("column-drag-cards-here"))
                .flex()
                .items_center()
                .justify_center()
                .h(scaled(FOOT))
        });
        let press = |id: String| {
            cx.listener(move |this, event, window, cx| {
                this.press_column(&id, event, window, cx);
            })
        };
        let padlock = self.render_padlock(column_padlock(column), cx);
        let is_selected = self.selected_columns.contains(&column.id);
        let takes_cards = self.gap.as_ref().filter(|_| self.drop_board.is_none());
        let is_aimed = takes_cards.is_some_and(|gap| gap.column == column.id);
        let ring = |color| BoxShadow::new(px(0.), px(0.), color).spread_radius(SELECTION_WIDTH);
        let (ring, aim) = (ring(colors.text), ring(colors.focus));
        let drawn = div()
            .id(format!("column-{}", column.id))
            .absolute()
            .left(px(corner.x as f32))
            .top(px(corner.y as f32))
            .w(scaled(area.w))
            .h(scaled(area.h))
            .group("column")
            .bg(paper.map_or(cx.theme().background, |paper| paper.color))
            .when(is_selected, |frame| frame.shadow(vec![ring]))
            .when(is_aimed, |frame| frame.shadow(vec![aim]))
            .child(header)
            .children(hint)
            .child(self.render_toggle(column, faint(colors.subtle), cx))
            .children((!column.is_locked).then(|| self.render_column_sides(column, cx)))
            .children(self.render_badge(
                Place::Column(column.id.clone()),
                column_badge(area.h, &column.tags),
                &column.tags,
                cx,
            ))
            .children(self.render_bubble(
                Place::Column(column.id.clone()),
                column_bubble(column),
                column.comment.as_ref(),
                cx,
            ))
            .children(padlock.map(|it| it.on_mouse_down(MouseButton::Left, press(id.clone()))))
            .on_mouse_down(MouseButton::Left, press(id.clone()))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                    if this.titling.as_ref().is_none_or(|it| it.id != id) {
                        this.press_place(Place::Column(id.clone()), event, window, cx);
                    }
                }),
            );
        Some(drawn.into_any_element())
    }

    fn render_toggle(&self, column: &Column, ink: Hsla, cx: &Context<Self>) -> impl IntoElement {
        let scaled = |length: f64| px((length * self.view.zoom) as f32);
        let (action, label, about, icon) = if column.is_collapsed {
            (
                "Expand",
                tr!("column-expand"),
                tr!("column-expand-label"),
                "icons/chevrons-up-down.svg",
            )
        } else {
            (
                "Collapse",
                tr!("column-collapse"),
                tr!("column-collapse-label"),
                "icons/minus.svg",
            )
        };
        let id = column.id.clone();
        let tint = palette(cx).tint;
        let accent = cx.theme().accent;
        div()
            .id(format!("{action}-{id}"))
            .test_support()
            .role(Role::Button)
            .aria_label(about)
            .absolute()
            .top(scaled(8.0))
            .right(scaled(8.0))
            .size(scaled(TOGGLE))
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .map(|toggle| {
                if column.is_collapsed {
                    return toggle.rounded(scaled(6.0)).bg(accent);
                }
                toggle
                    .rounded(scaled(4.0))
                    .opacity(0.)
                    .group_hover("column", |toggle| toggle.opacity(1.))
                    .hover(move |toggle| toggle.bg(tint))
            })
            .tooltip(move |window, cx| Tooltip::new(label.clone()).build(window, cx))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(move |this, _, window, cx| {
                this.toggle_column(id.clone(), window, cx);
            }))
            .child(
                Icon::default()
                    .path(icon)
                    .size(scaled(TOGGLE_ICON))
                    .text_color(ink),
            )
    }

    fn render_column_sides(&self, column: &Column, cx: &Context<Self>) -> Div {
        let side = |id: &'static str| {
            let column = column.id.clone();
            div().id(id).absolute().cursor_ew_resize().on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event, window, cx| {
                    this.press_column_side(&column, event, window, cx);
                }),
            )
        };
        let size = px((GRIP_SIZE * self.view.zoom) as f32);
        let is_selected = self.selected_columns.contains(&column.id);
        let grip = svg()
            .data(GRIP)
            .size(size)
            .text_color(palette(cx).subtle)
            .when(!is_selected, |grip| {
                grip.opacity(0.)
                    .group_hover("column", |grip| grip.opacity(1.))
            });
        let right = side("right").top_0().bottom_0().right(-EDGE / 2.).w(EDGE);
        let corner = side("corner")
            .right_0()
            .bottom_0()
            .size(size.max(MIN_GRIP))
            .flex()
            .items_end()
            .justify_end()
            .child(grip);
        div()
            .absolute()
            .top_0()
            .right_0()
            .bottom_0()
            .child(right)
            .child(corner)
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
    use crate::toolbar::Kind;

    const BOARD: &str = r##"{
  "cards": [
    { "name": "A.md", "x": 0, "y": 0, "w": 200, "h": 100 },
    { "name": "B.md", "x": 500, "y": 9, "w": 200, "h": 150 },
    { "name": "C.md", "x": 0, "y": 300, "w": 200, "h": 100 },
    { "name": "Inside", "x": 0, "y": 300 }
  ],
  "columns": [
    { "id": "1", "title": "One", "x": 300, "y": 0, "cards": ["B.md", "Gone.md", "Inside"], "tags": ["t"] },
    { "id": "2", "title": "Two", "x": 700, "y": 0, "w": 250, "above": "C.md", "cards": [] }
  ]
}
"##;

    fn open<'a>(
        layout: &str,
        cx: &'a mut TestAppContext,
    ) -> (TempDir, Entity<Canvas>, &'a mut VisualTestContext) {
        cx.update(gpui_kit::init);
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("board.json"), layout).unwrap();
        for name in ["A.md", "B.md", "C.md"] {
            fs::write(dir.path().join(name), "A note").unwrap();
        }
        fs::create_dir(dir.path().join("Inside")).unwrap();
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

    fn area(canvas: &Entity<Canvas>, name: &str, cx: &mut VisualTestContext) -> [f64; 4] {
        canvas.read_with(cx, |canvas, _| {
            let card = &canvas.cards[canvas.index_of(name).unwrap()];
            assert!(!card.is_hidden(), "{name}");
            let Area { x, y, w, h } = card.drawn_area();
            [x, y, w, h]
        })
    }

    fn frame(canvas: &Entity<Canvas>, id: &str, cx: &mut VisualTestContext) -> [f64; 4] {
        canvas.read_with(cx, |canvas, _| {
            let mut columns = canvas.columns.iter();
            let column = columns.find(|column| column.id == id).unwrap();
            let Area { x, y, w, h } = canvas.column_area(column);
            [x, y, w, h]
        })
    }

    #[gpui_kit::test]
    fn cards_are_stacked_with_the_same_width(cx: &mut TestAppContext) {
        let (_dir, canvas, cx) = open(BOARD, cx);
        assert_eq!(area(&canvas, "A.md", cx), [0.0, 0.0, 200.0, 100.0]);
        assert_eq!(area(&canvas, "B.md", cx), [308.0, 78.0, 322.0, 44.0]);
        assert_eq!(area(&canvas, "Inside", cx), [308.0, 130.0, 322.0, 92.0]);
        assert_eq!(frame(&canvas, "1", cx), [300.0, 0.0, 338.0, 230.0]);
        assert_eq!(frame(&canvas, "2", cx), [700.0, 0.0, 250.0, 178.0]);
        let count = |id: usize| canvas.read_with(cx, |it, _| it.count(&it.columns[id]));
        assert_eq!([count(0), count(1)], ["1 board, 1 card", "0 cards"]);
    }

    #[gpui_kit::test]
    fn a_collapsed_column_hides_its_cards(cx: &mut TestAppContext) {
        let layout = BOARD.replace(r#""title": "One""#, r#""title": "One", "collapsed": true"#);
        let (_dir, canvas, cx) = open(&layout, cx);
        assert_eq!(frame(&canvas, "1", cx), [300.0, 0.0, 338.0, 78.0]);
        click(100.0, 200.0, cx);
        keys("secondary-a", cx);
        canvas.read_with(cx, |canvas, _| {
            assert!(canvas.selected.contains("A.md"));
            assert!(!canvas.selected.contains("B.md"));
            assert_eq!(canvas.areas().len(), 4);
        });
    }

    #[gpui_kit::test]
    fn a_column_is_drawn_over_the_card_it_names(cx: &mut TestAppContext) {
        let (_dir, canvas, cx) = open(BOARD, cx);
        let layers = layers(&canvas, cx);
        assert_eq!(layers, ["1", "B.md", "Inside", "A.md", "C.md", "2"]);
    }

    fn layers(canvas: &Entity<Canvas>, cx: &mut VisualTestContext) -> Vec<String> {
        canvas.read_with(cx, |canvas, _| {
            let name = |layer| match layer {
                Layer::Card(index) => canvas.cards[index].name.clone(),
                Layer::Column(index) => canvas.columns[index].id.clone(),
            };
            canvas.layers().into_iter().map(name).collect()
        })
    }

    fn restack(canvas: &Entity<Canvas>, to_front: bool, cx: &mut VisualTestContext) {
        canvas.update_in(cx, |it, window, cx| it.restack(to_front, window, cx));
        settle(cx);
    }

    #[gpui_kit::test]
    fn columns_change_layer_with_their_cards(cx: &mut TestAppContext) {
        let (dir, canvas, cx) = open(BOARD, cx);
        let text = || fs::read_to_string(dir.path().join("board.json")).unwrap();
        click(400.0, 20.0, cx);
        restack(&canvas, false, cx);
        assert_eq!(text(), BOARD);
        assert!(!canvas.read_with(cx, |canvas, _| {
            canvas.can_travel(crate::canvas::history::Way::Undo)
        }));

        restack(&canvas, true, cx);
        let front = ["A.md", "C.md", "2", "1", "B.md", "Inside"];
        assert_eq!(layers(&canvas, cx), front);
        check(&dir, &canvas, cx);
        let contents = board::open(dir.path(), &[]).unwrap();
        canvas.update(cx, |it, cx| it.refresh(contents, cx));
        assert_eq!(layers(&canvas, cx), front);

        click(50.0, 350.0, cx);
        restack(&canvas, true, cx);
        assert_eq!(
            layers(&canvas, cx),
            ["A.md", "2", "1", "B.md", "Inside", "C.md"]
        );
        restack(&canvas, false, cx);
        assert_eq!(
            layers(&canvas, cx),
            ["C.md", "A.md", "2", "1", "B.md", "Inside"]
        );
        check(&dir, &canvas, cx);
        keys("secondary-z secondary-z secondary-z", cx);
        let before: serde_json::Value = serde_json::from_str(BOARD).unwrap();
        assert_eq!(layout(&dir), before);
        assert_eq!(
            layers(&canvas, cx),
            ["1", "B.md", "Inside", "A.md", "C.md", "2"]
        );
        check(&dir, &canvas, cx);
    }

    #[gpui_kit::test]
    fn a_card_in_a_column_has_no_layer_of_its_own(cx: &mut TestAppContext) {
        let (dir, canvas, cx) = open(BOARD, cx);
        let can = |cx: &mut VisualTestContext| {
            canvas.read_with(cx, |it, cx| it.card_tools(cx).unwrap().can_restack)
        };
        click(400.0, 20.0, cx);
        assert!(can(cx));
        click(350.0, 100.0, cx);
        assert!(!can(cx));
        restack(&canvas, true, cx);
        assert_eq!(layout(&dir)["columns"][0].get("above"), None);
    }

    #[gpui_kit::test]
    fn an_order_changed_outside_is_not_replaced(cx: &mut TestAppContext) {
        let (dir, canvas, cx) = open(BOARD, cx);
        let shown = layers(&canvas, cx);
        let moved = BOARD.replace("A.md", "X.md").replace("C.md", "A.md");
        let moved = moved.replace("X.md", "C.md");
        fs::write(dir.path().join("board.json"), &moved).unwrap();
        click(100.0, 50.0, cx);
        restack(&canvas, true, cx);
        let text = fs::read_to_string(dir.path().join("board.json")).unwrap();
        assert_eq!(text, moved);
        assert_eq!(layers(&canvas, cx), shown);
        assert!(canvas.read_with(cx, |canvas, _| canvas.notice.is_some()));
    }

    #[gpui_kit::test]
    fn dragging_keeps_the_layer(cx: &mut TestAppContext) {
        let (_dir, canvas, cx) = open(BOARD, cx);
        let before = layers(&canvas, cx);
        drag((100.0, 50.0), (100.0, 250.0), cx);
        assert_eq!(layers(&canvas, cx), before);
        drag((400.0, 20.0), (420.0, 320.0), cx);
        assert_eq!(layers(&canvas, cx), before);
    }

    #[gpui_kit::test]
    fn a_change_from_outside_shows_up(cx: &mut TestAppContext) {
        let (dir, canvas, cx) = open(BOARD, cx);
        let refresh = |cx: &mut VisualTestContext| {
            let contents = board::open(dir.path(), &[]).unwrap();
            canvas.update(cx, |it, cx| it.refresh(contents, cx));
            settle(cx);
        };
        let layout = BOARD.replace(r#""B.md", "Gone.md""#, r#""A.md""#);
        fs::write(dir.path().join("board.json"), layout).unwrap();
        refresh(cx);
        assert_eq!(area(&canvas, "A.md", cx), [308.0, 78.0, 322.0, 44.0]);
        assert_eq!(area(&canvas, "B.md", cx)[..2], [500.0, 9.0]);
        canvas.read_with(cx, |canvas, _| {
            let mut cards = arrange_again(&dir);
            assert!(canvas.shows(&mut cards, &canvas.columns));
        });
    }

    fn at(x: f32, y: f32) -> Point<Pixels> {
        point(px(x + 40.), px(y + 40.))
    }

    fn drag(from: (f32, f32), to: (f32, f32), cx: &mut VisualTestContext) {
        cx.update(|window, cx| window.drag(at(from.0, from.1), at(to.0, to.1), cx));
        settle(cx);
    }

    fn click(x: f32, y: f32, cx: &mut VisualTestContext) {
        cx.simulate_mouse_move(at(x, y), None, Modifiers::default());
        cx.simulate_click(at(x, y), Modifiers::default());
        settle(cx);
    }

    fn keys(keys: &str, cx: &mut VisualTestContext) {
        cx.simulate_keystrokes(keys);
        settle(cx);
    }

    fn layout(dir: &TempDir) -> serde_json::Value {
        let text = fs::read_to_string(dir.path().join("board.json")).unwrap();
        serde_json::from_str(&text).unwrap()
    }

    fn check(dir: &TempDir, canvas: &Entity<Canvas>, cx: &mut VisualTestContext) {
        let look = |columns: &[Column]| {
            let look = |it: &Column| {
                let place = (it.x, it.y, it.width, it.is_collapsed, it.is_locked);
                let look = (it.title.clone(), it.color, it.above.clone());
                (it.id.clone(), place, look, it.cards.clone())
            };
            columns.iter().map(look).collect::<Vec<_>>()
        };
        let shown = canvas.read_with(cx, |canvas, _| {
            assert!(canvas.notice.is_none(), "{:?}", canvas.notice);
            look(&canvas.columns)
        });
        assert_eq!(shown, look(&board::open(dir.path(), &[]).unwrap().columns));
    }

    #[gpui_kit::test]
    fn a_column_moves_with_its_cards_and_can_be_resized(cx: &mut TestAppContext) {
        let (dir, canvas, cx) = open(BOARD, cx);
        let before = layout(&dir);
        drag((400.0, 20.0), (420.0, 320.0), cx);
        assert_eq!(frame(&canvas, "1", cx), [320.0, 300.0, 338.0, 230.0]);
        assert_eq!(area(&canvas, "B.md", cx)[..2], [328.0, 378.0]);
        check(&dir, &canvas, cx);
        drag((658.0, 400.0), (608.0, 400.0), cx);
        assert_eq!(frame(&canvas, "1", cx)[2], 288.0);
        assert_eq!(area(&canvas, "B.md", cx)[2], 272.0);
        drag((608.0, 400.0), (300.0, 400.0), cx);
        assert_eq!(frame(&canvas, "1", cx)[2], MIN_WIDTH);
        check(&dir, &canvas, cx);
        let mut expected = before.clone();
        expected["columns"][0]["x"] = 320.into();
        expected["columns"][0]["y"] = 300.into();
        expected["columns"][0]["w"] = 200.into();
        assert_eq!(layout(&dir), expected);
        keys("secondary-z secondary-z secondary-z", cx);
        assert_eq!(layout(&dir), before);
        assert_eq!(area(&canvas, "B.md", cx)[..2], [308.0, 78.0]);
        keys("secondary-y", cx);
        assert_eq!(frame(&canvas, "1", cx)[..2], [320.0, 300.0]);
    }

    #[gpui_kit::test]
    fn columns_and_cards_move_together(cx: &mut TestAppContext) {
        let (dir, canvas, cx) = open(BOARD, cx);
        click(100.0, 200.0, cx);
        keys("secondary-a", cx);
        drag((400.0, 20.0), (412.0, 28.0), cx);
        assert_eq!(area(&canvas, "A.md", cx)[..2], [10.0, 10.0]);
        assert_eq!(area(&canvas, "B.md", cx)[..2], [318.0, 88.0]);
        assert_eq!(frame(&canvas, "2", cx)[..2], [710.0, 10.0]);
        keys("left", cx);
        assert_eq!(frame(&canvas, "2", cx)[..2], [705.0, 10.0]);
        check(&dir, &canvas, cx);
        keys("secondary-z secondary-z", cx);
        assert_eq!(area(&canvas, "A.md", cx)[..2], [0.0, 0.0]);
        assert_eq!(frame(&canvas, "2", cx)[..2], [700.0, 0.0]);
    }

    #[gpui_kit::test]
    fn a_column_is_collapsed_and_expanded(cx: &mut TestAppContext) {
        let (dir, canvas, cx) = open(BOARD, cx);
        click(350.0, 100.0, cx);
        assert!(canvas.read_with(cx, |canvas, _| canvas.selected.contains("B.md")));
        click(618.0, 20.0, cx);
        assert_eq!(frame(&canvas, "1", cx)[3], HEADER);
        assert!(canvas.read_with(cx, |canvas, _| canvas.selected.is_empty()));
        assert_eq!(layout(&dir)["columns"][0]["collapsed"], true);
        check(&dir, &canvas, cx);
        click(618.0, 20.0, cx);
        assert_eq!(frame(&canvas, "1", cx)[3], 230.0);
        assert!(layout(&dir)["columns"][0].get("collapsed").is_none());
    }

    #[gpui_kit::test]
    fn the_title_is_written_on_the_column(cx: &mut TestAppContext) {
        let (dir, canvas, cx) = open(BOARD, cx);
        let start = |cx: &mut VisualTestContext| {
            click(470.0, 30.0, cx);
            click(470.0, 30.0, cx);
            cx.executor().advance_clock(DOUBLE_CLICK_WAIT);
            settle(cx);
            assert!(canvas.read_with(cx, |canvas, _| canvas.titling.is_some()));
        };
        start(cx);
        cx.simulate_input("  To do ");
        keys("enter", cx);
        assert_eq!(layout(&dir)["columns"][0]["title"], "To do");
        check(&dir, &canvas, cx);
        start(cx);
        cx.simulate_input("Other");
        keys("escape", cx);
        assert_eq!(layout(&dir)["columns"][0]["title"], "To do");
        keys("secondary-z", cx);
        assert_eq!(layout(&dir)["columns"][0]["title"], "One");
    }

    #[gpui_kit::test]
    fn color_and_lock_belong_to_the_column(cx: &mut TestAppContext) {
        let (dir, canvas, cx) = open(BOARD, cx);
        click(400.0, 20.0, cx);
        canvas.update_in(cx, |canvas, window, cx| {
            let tools = canvas.card_tools(cx).unwrap();
            assert!(tools.takes_color && tools.locks == Some(false));
            canvas.recolor(Some(0xffd14d), window, cx);
            canvas.toggle_lock(window, cx);
        });
        settle(cx);
        let saved = layout(&dir);
        assert_eq!(saved["columns"][0]["color"], "#ffd14d");
        assert_eq!(saved["columns"][0]["locked"], true);
        assert!(saved["cards"][1].get("color").is_none());
        check(&dir, &canvas, cx);
        drag((400.0, 20.0), (500.0, 20.0), cx);
        drag((638.0, 100.0), (700.0, 100.0), cx);
        assert_eq!(frame(&canvas, "1", cx), [300.0, 0.0, 338.0, 230.0]);
        assert_eq!(layout(&dir), saved);
    }

    #[gpui_kit::test]
    fn cards_and_columns_are_locked_together(cx: &mut TestAppContext) {
        let (dir, canvas, cx) = open(BOARD, cx);
        let before = layout(&dir);
        let toggle = |cx: &mut VisualTestContext| {
            canvas.update_in(cx, |canvas, window, cx| canvas.toggle_lock(window, cx));
            settle(cx);
        };
        click(400.0, 20.0, cx);
        toggle(cx);
        click(100.0, 200.0, cx);
        keys("secondary-a", cx);
        toggle(cx);
        let saved = layout(&dir);
        let is_locked = |entry: &serde_json::Value| entry["locked"] == true;
        for list in ["cards", "columns"] {
            assert!(saved[list].as_array().unwrap().iter().all(is_locked));
        }
        toggle(cx);
        assert_eq!(layout(&dir), before);
        keys("secondary-z secondary-z secondary-z", cx);
        assert_eq!(layout(&dir), before);
        check(&dir, &canvas, cx);
    }

    #[gpui_kit::test]
    fn a_locked_card_only_moves_with_its_column(cx: &mut TestAppContext) {
        let lock = |layout: String, name: &str| {
            let entry = format!(r#""name": "{name}","#);
            layout.replace(&entry, &format!(r#"{entry} "locked": true,"#))
        };
        let locked = lock(lock(BOARD.into(), "A.md"), "B.md");
        let (dir, canvas, cx) = open(&locked, cx);
        let before = layout(&dir);
        drag((100.0, 80.0), (100.0, 200.0), cx);
        assert!(canvas.read_with(cx, |canvas, _| canvas.selected.contains("A.md")));
        drag((100.0, 80.0), (400.0, 60.0), cx);
        drag((200.0, 50.0), (260.0, 50.0), cx);
        drag((196.0, 96.0), (260.0, 160.0), cx);
        click(100.0, 80.0, cx);
        keys("right shift-down", cx);
        drag((400.0, 100.0), (100.0, 520.0), cx);
        assert_eq!(layout(&dir), before);

        keys("secondary-a", cx);
        drag((100.0, 80.0), (110.0, 80.0), cx);
        assert_eq!(area(&canvas, "A.md", cx)[..2], [0.0, 0.0]);
        assert_eq!(area(&canvas, "C.md", cx)[..2], [10.0, 300.0]);
        assert_eq!(frame(&canvas, "1", cx)[..2], [310.0, 0.0]);
        assert_eq!(area(&canvas, "B.md", cx)[..2], [318.0, 78.0]);
        check(&dir, &canvas, cx);
        keys("secondary-z", cx);
        assert_eq!(layout(&dir), before);
    }

    #[gpui_kit::test]
    fn a_column_changed_by_another_program_is_not_overwritten(cx: &mut TestAppContext) {
        let (dir, canvas, cx) = open(BOARD, cx);
        let theirs = BOARD.replace(r#""title": "One""#, r#""title": "Theirs""#);
        fs::write(dir.path().join("board.json"), theirs).unwrap();
        let title = |canvas: &mut Canvas, window: &mut Window, cx: &mut Context<Canvas>| {
            canvas.change_column("1".into(), |it| it.title = "Mine".into(), window, cx);
        };
        canvas.update_in(cx, title);
        settle(cx);
        assert_eq!(layout(&dir)["columns"][0]["title"], "Theirs");
        let notice = canvas.read_with(cx, |canvas, _| canvas.notice()).unwrap();
        assert!(notice.starts_with("Couldn't change the column"), "{notice}");
    }

    fn listed(dir: &TempDir) -> [Vec<String>; 2] {
        let saved = layout(dir);
        [0, 1].map(|at| {
            let cards = saved["columns"][at]["cards"].as_array().unwrap();
            cards.iter().map(|it| it.as_str().unwrap().into()).collect()
        })
    }

    #[gpui_kit::test]
    fn cards_enter_leave_and_change_column(cx: &mut TestAppContext) {
        let (dir, canvas, cx) = open(BOARD, cx);
        let before = layout(&dir);
        drag((100.0, 80.0), (400.0, 60.0), cx);
        assert_eq!(listed(&dir)[0], ["A.md", "B.md", "Gone.md", "Inside"]);
        assert_eq!(area(&canvas, "A.md", cx), [308.0, 78.0, 322.0, 44.0]);
        assert_eq!(area(&canvas, "B.md", cx)[1], 130.0);
        check(&dir, &canvas, cx);

        drag((400.0, 100.0), (800.0, 150.0), cx);
        assert_eq!(listed(&dir)[1], ["A.md"]);
        assert_eq!(area(&canvas, "A.md", cx), [708.0, 78.0, 234.0, 44.0]);
        check(&dir, &canvas, cx);

        drag((750.0, 100.0), (150.0, 520.0), cx);
        assert_eq!(listed(&dir)[1], [""; 0]);
        assert_eq!(area(&canvas, "A.md", cx), [110.0, 500.0, 200.0, 100.0]);
        assert_eq!(layout(&dir)["cards"][0]["x"], 110);
        check(&dir, &canvas, cx);

        keys("secondary-z secondary-z secondary-z", cx);
        assert_eq!(layout(&dir), before);
        assert_eq!(area(&canvas, "A.md", cx), [0.0, 0.0, 200.0, 100.0]);
        keys("secondary-y", cx);
        assert_eq!(area(&canvas, "A.md", cx), [308.0, 78.0, 322.0, 44.0]);
        check(&dir, &canvas, cx);
    }

    #[gpui_kit::test]
    fn cards_change_their_order(cx: &mut TestAppContext) {
        let (dir, canvas, cx) = open(BOARD, cx);
        drag((400.0, 100.0), (400.0, 230.0), cx);
        assert_eq!(listed(&dir)[0], ["Inside", "B.md", "Gone.md"]);
        assert_eq!(area(&canvas, "Inside", cx)[1], 78.0);
        drag((400.0, 200.0), (400.0, 60.0), cx);
        assert_eq!(listed(&dir)[0], ["B.md", "Gone.md", "Inside"]);
        let saved = layout(&dir);
        drag((400.0, 100.0), (405.0, 110.0), cx);
        assert_eq!(layout(&dir), saved);
        assert_eq!(area(&canvas, "B.md", cx)[..2], [308.0, 78.0]);
    }

    #[gpui_kit::test]
    fn a_board_keeps_its_place_in_the_column_while_it_is_aimed_at(cx: &mut TestAppContext) {
        let (dir, canvas, cx) = open(BOARD, cx);
        cx.simulate_mouse_down(at(400.0, 100.0), MouseButton::Left, Modifiers::default());
        let hover = |y: f32, cx: &mut VisualTestContext| {
            let left = Some(MouseButton::Left);
            cx.simulate_mouse_move(at(400.0, y), left, Modifiers::default());
            settle(cx);
            let top = area(&canvas, "Inside", cx)[1];
            (canvas.read_with(cx, |it, _| it.aimed_board()), top)
        };
        let inside = || Some("Inside".to_string());
        assert_eq!(hover(110.0, cx), (None, 130.0));
        for y in [135.0, 210.0] {
            assert_eq!(hover(y, cx), (inside(), 130.0));
        }
        assert_eq!(hover(230.0, cx), (None, 78.0));
        for y in [160.0, 85.0] {
            assert_eq!(hover(y, cx), (inside(), 78.0));
        }
        assert_eq!(hover(200.0, cx), (None, 78.0));
        cx.simulate_mouse_up(at(400.0, 200.0), MouseButton::Left, Modifiers::default());
        settle(cx);
        assert_eq!(listed(&dir)[0], ["Inside", "B.md", "Gone.md"]);
    }

    #[gpui_kit::test]
    fn several_cards_enter_in_the_order_they_are_seen(cx: &mut TestAppContext) {
        let (dir, canvas, cx) = open(BOARD, cx);
        canvas.update(cx, |canvas, _| {
            canvas.selected = ["C.md", "A.md", "B.md"].map(String::from).into();
        });
        drag((100.0, 80.0), (800.0, 100.0), cx);
        assert_eq!(
            listed(&dir),
            [vec!["Gone.md", "Inside"], vec!["A.md", "B.md", "C.md"]]
        );
        check(&dir, &canvas, cx);
        keys("secondary-z", cx);
        assert_eq!(listed(&dir)[1], [""; 0]);
        assert_eq!(area(&canvas, "C.md", cx), [0.0, 300.0, 200.0, 100.0]);
    }

    #[gpui_kit::test]
    fn a_gap_opens_where_the_card_will_land(cx: &mut TestAppContext) {
        let (_dir, canvas, cx) = open(BOARD, cx);
        let press = MouseDownEvent {
            position: at(100.0, 80.0),
            button: MouseButton::Left,
            click_count: 1,
            ..Default::default()
        };
        cx.simulate_event(press);
        let left = Some(MouseButton::Left);
        cx.simulate_mouse_move(at(400.0, 127.0), left, Modifiers::default());
        settle(cx);
        assert_eq!(area(&canvas, "B.md", cx)[1], 78.0);
        assert_eq!(area(&canvas, "Inside", cx)[1], 238.0);
        assert_eq!(frame(&canvas, "1", cx)[3], 338.0);
        cx.simulate_mouse_move(at(100.0, 600.0), left, Modifiers::default());
        settle(cx);
        assert_eq!(area(&canvas, "Inside", cx)[1], 130.0);
        cx.simulate_mouse_up(at(100.0, 600.0), MouseButton::Left, Modifiers::default());
        settle(cx);
        assert_eq!(area(&canvas, "A.md", cx)[..2], [0.0, 520.0]);
    }

    #[gpui_kit::test]
    fn dragging_many_times_without_waiting_never_jumps_back(cx: &mut TestAppContext) {
        let (dir, canvas, cx) = open(BOARD, cx);
        let mut from = (100.0, 80.0);
        for step in 0..10 {
            let to = if step % 2 == 0 {
                (400.0, 85.0)
            } else {
                (150.0, 500.0)
            };
            cx.update(|window, cx| window.drag(at(from.0, from.1), at(to.0, to.1), cx));
            cx.update(|window, cx| window.render_frame(cx));
            let is_in = canvas.read_with(cx, |it, _| it.columns[0].cards[0] == "A.md");
            assert_eq!(is_in, step % 2 == 0, "{step}");
            from = to;
        }
        settle(cx);
        check(&dir, &canvas, cx);
        assert_eq!(listed(&dir)[0], ["B.md", "Gone.md", "Inside"]);
    }

    #[gpui_kit::test]
    fn a_collapsed_column_takes_cards_at_the_end(cx: &mut TestAppContext) {
        let shut = BOARD.replace(r#""title": "One""#, r#""title": "One", "collapsed": true"#);
        let (dir, canvas, cx) = open(&shut, cx);
        drag((100.0, 80.0), (400.0, 10.0), cx);
        assert_eq!(listed(&dir)[0], ["B.md", "Gone.md", "Inside", "A.md"]);
        check(&dir, &canvas, cx);
    }

    #[gpui_kit::test]
    fn the_column_tool_adds_one_and_asks_for_its_title(cx: &mut TestAppContext) {
        let (dir, canvas, cx) = open(BOARD, cx);
        let before = layout(&dir);
        let spot = at(269.0, 430.0);
        canvas.update_in(cx, |it, window, cx| {
            it.create(Kind::Column, spot, window, cx)
        });
        settle(cx);
        cx.simulate_input("New");
        keys("enter", cx);
        let made = layout(&dir)["columns"][2].clone();
        assert_eq!(
            (&made["title"], &made["above"]),
            (&"New".into(), &"Inside".into())
        );
        assert_eq!((&made["x"], &made["y"]), (&100.into(), &400.into()));
        check(&dir, &canvas, cx);
        keys("secondary-z secondary-z", cx);
        assert_eq!(layout(&dir), before);
        keys("secondary-y secondary-y", cx);
        assert_eq!(layout(&dir)["columns"][2], made);
        check(&dir, &canvas, cx);
    }

    #[gpui_kit::test]
    fn a_deleted_column_takes_its_cards_and_undo_brings_all_back(cx: &mut TestAppContext) {
        let (dir, canvas, cx) = open(BOARD, cx);
        let before = layout(&dir);
        let trashed = || board::read_trash(dir.path()).unwrap().len();
        click(400.0, 20.0, cx);
        for key in ["delete", "secondary-y"] {
            keys(key, cx);
            assert_eq!(trashed(), 2);
            assert_eq!(layout(&dir)["columns"].as_array().unwrap().len(), 1);
            check(&dir, &canvas, cx);
            keys("secondary-z", cx);
            assert_eq!(trashed(), 0);
            assert_eq!(layout(&dir), before);
            assert_eq!(area(&canvas, "Inside", cx), [308.0, 130.0, 322.0, 92.0]);
            let ids = canvas.read_with(cx, |it, _| {
                it.columns.iter().map(|c| c.id.clone()).collect::<Vec<_>>()
            });
            assert_eq!(ids.len(), 2);
        }
    }

    #[gpui_kit::test]
    fn a_deleted_card_goes_back_to_its_place_in_the_column(cx: &mut TestAppContext) {
        let (dir, canvas, cx) = open(BOARD, cx);
        let before = layout(&dir);
        click(400.0, 100.0, cx);
        keys("delete", cx);
        assert_eq!(listed(&dir)[0], ["Gone.md", "Inside"]);
        assert_eq!(area(&canvas, "Inside", cx)[1], 78.0);
        check(&dir, &canvas, cx);
        keys("secondary-z", cx);
        assert_eq!(layout(&dir), before);
        assert_eq!(area(&canvas, "B.md", cx)[1], 78.0);
        check(&dir, &canvas, cx);
    }

    #[gpui_kit::test]
    fn a_column_with_a_new_card_from_outside_is_not_deleted(cx: &mut TestAppContext) {
        let (dir, canvas, cx) = open(BOARD, cx);
        click(800.0, 20.0, cx);
        let theirs = BOARD.replace(r#""cards": [] }"#, r#""cards": ["A.md"] }"#);
        fs::write(dir.path().join("board.json"), theirs).unwrap();
        keys("delete", cx);
        assert_eq!(listed(&dir)[1], ["A.md"]);
        let (ids, notice) = canvas.read_with(cx, |it, _| (it.columns.len(), it.notice()));
        assert_eq!(ids, 2);
        assert!(notice.unwrap().contains("another program"));
    }

    fn with_line(ends: &str) -> String {
        let lines = format!(r#""lines": [{{ "id": "l", {ends}, "arrow": "end" }}], "cards"#);
        BOARD.replacen(r#""cards"#, &lines, 1)
    }

    fn line(dir: &TempDir) -> [serde_json::Value; 2] {
        let line = layout(dir)["lines"][0].clone();
        ["from", "to"].map(|end| line[end].clone())
    }

    #[gpui_kit::test]
    fn a_line_joins_the_column_unless_it_is_held_still(cx: &mut TestAppContext) {
        let (dir, canvas, cx) = open(BOARD, cx);
        click(100.0, 80.0, cx);
        drag((200.0, 0.0), (400.0, 100.0), cx);
        let column = serde_json::json!({ "column": "1" });
        assert_eq!(line(&dir), ["A.md".into(), column]);
        keys("secondary-z", cx);
        click(100.0, 80.0, cx);
        let left = Some(MouseButton::Left);
        cx.simulate_mouse_move(at(200.0, 0.0), None, Modifiers::default());
        cx.simulate_mouse_down(at(200.0, 0.0), MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_move(at(469.0, 100.0), left, Modifiers::default());
        cx.executor()
            .advance_clock(std::time::Duration::from_millis(600));
        settle(cx);
        cx.simulate_mouse_up(at(469.0, 100.0), MouseButton::Left, Modifiers::default());
        settle(cx);
        let pin = serde_json::json!({ "card": "B.md", "x": 0.5, "y": 0.5 });
        assert_eq!(line(&dir), ["A.md".into(), pin]);
        assert!(canvas.read_with(cx, |canvas, _| canvas.notice.is_none()));
    }

    #[gpui_kit::test]
    fn a_line_starts_at_the_corner_of_a_column(cx: &mut TestAppContext) {
        let (dir, _canvas, cx) = open(BOARD, cx);
        click(400.0, 20.0, cx);
        drag((638.0, 0.0), (800.0, 100.0), cx);
        let column = |id: &str| serde_json::json!({ "column": id });
        assert_eq!(line(&dir), [column("1"), column("2")]);
    }

    #[gpui_kit::test]
    fn cards_keep_their_lines_when_they_enter_and_leave(cx: &mut TestAppContext) {
        let layout = with_line(r#""from": "A.md", "to": "C.md""#);
        let (dir, canvas, cx) = open(&layout, cx);
        drag((50.0, 80.0), (400.0, 90.0), cx);
        assert_eq!(listed(&dir)[0][0], "A.md");
        assert_eq!(line(&dir), ["A.md", "C.md"]);
        let shown = |cx: &mut VisualTestContext| {
            canvas.read_with(cx, |canvas, _| canvas.shown_lines().count())
        };
        assert_eq!(shown(cx), 1);
        click(618.0, 20.0, cx);
        assert_eq!(shown(cx), 0);
        click(618.0, 20.0, cx);
        drag((400.0, 100.0), (100.0, 550.0), cx);
        assert_eq!(line(&dir), ["A.md", "C.md"]);
        assert_eq!(shown(cx), 1);
    }

    #[gpui_kit::test]
    fn the_line_of_a_deleted_column_stays_and_undo_joins_it(cx: &mut TestAppContext) {
        let ends = r#""from": "C.md", "to": { "column": "2" }"#;
        let (dir, canvas, cx) = open(&with_line(ends), cx);
        let before = layout(&dir);
        click(800.0, 20.0, cx);
        keys("delete", cx);
        assert!(line(&dir)[1]["x"].is_number());
        check(&dir, &canvas, cx);
        keys("secondary-z", cx);
        assert_eq!(layout(&dir), before);
        check(&dir, &canvas, cx);
    }

    #[gpui_kit::test]
    fn dragging_a_line_takes_its_column(cx: &mut TestAppContext) {
        let ends = r#""from": { "x": 760, "y": 500 }, "to": { "column": "2" }"#;
        let (dir, canvas, cx) = open(&with_line(ends), cx);
        let middle = canvas.read_with(cx, |canvas, _| canvas.line_middle("l"));
        cx.update(|window, cx| window.drag(middle, middle + point(px(10.), px(20.)), cx));
        settle(cx);
        assert_eq!(frame(&canvas, "2", cx)[..2], [710.0, 20.0]);
        assert_eq!(line(&dir)[0], serde_json::json!({ "x": 770, "y": 520 }));
        check(&dir, &canvas, cx);
    }

    fn arrange_again(dir: &TempDir) -> Vec<Placed> {
        let cards = board::read(dir.path()).unwrap();
        cards.into_iter().map(Placed::new).collect()
    }
}

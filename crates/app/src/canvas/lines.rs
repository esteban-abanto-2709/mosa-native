mod curve;

use std::time::Duration;

use board::search::Place;
use board::{Arrow, End, Line, LineChange, Weight};
use gpui_kit::component::input::{InputEvent, Textarea, TextareaState};
use gpui_kit::component::{ActiveTheme, Icon, Sizable, Size};
use gpui_kit::prelude::*;
use gpui_kit::*;

use self::curve::{Badge, Curve, Path, Shape, Stroke, Tip, bend_through};
use super::card::{BOARD_TILE, Placed};
use super::clip::{FADED, shifted};
use super::columns::Layer;
use super::comments::{column_bubble, column_padlock};
use super::draw::{LINE_HALF, SELECTION_WIDTH};
use super::geometry::{Area, Spot};
use super::history::Doomed;
use super::mouse::{Action, Grabbed, Pressed, adds_to_selection};
use super::pan::keep_presses;
use super::tags::column_badge;
use super::{CARET_WIDTH, CLICK_DISTANCE, Canvas};
use crate::i18n::tr;
use crate::theme::{KNOB, KNOB_INK, Paper, palette};
use crate::toolbar::{CardTools, LineEdit, LineTools};

const BOARD_PADDING: f64 = 4.0;
const BOARD_GAP: f64 = 13.0;
const DASH: f64 = 5.0;
const LABEL_WIDTH: f64 = 150.0;
const LABEL_SIZE: f64 = 12.0;
const LABEL_LINE_HEIGHT: f64 = 15.6;
const LABEL_PADDING: (f64, f64) = (5.0, 2.0);
const LABEL_RADIUS: f64 = 4.0;

const REACH: f64 = 10.0;
const GRIP_REACH: f64 = 15.0;
const GRIP: Pixels = px(8.);
const GRIP_EDGE: Pixels = px(1.5);
const HOLD: Duration = Duration::from_millis(500);
const CORNER_DOT: Pixels = px(18.);
const DOT_STEP: f64 = 6.0;
const DOT: f64 = 2.0;
const FIELD_SIZE: Size = Size::XSmall;
pub(super) const FIELD_MARGIN: Pixels = px(10.);
const LONGEST_LABEL: usize = 1_000;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Grip {
    From,
    Middle,
    To,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) enum Target {
    Dot(End),
    Grip(String, Grip),
    Label(String),
    Line(String),
}

#[derive(Clone)]
pub(super) struct LineDrag {
    pub(super) line: Line,
    is_new: bool,
    grip: Grip,
    grip_at: Spot,
    rested_at: Point<Pixels>,
    pins: bool,
    pub(super) edits_label: bool,
}

pub(super) struct Labeling {
    id: String,
    field: Entity<TextareaState>,
    _changes: Subscription,
}

impl LineDrag {
    fn before(&self) -> Option<&Line> {
        (!self.is_new).then_some(&self.line)
    }

    pub(super) fn tip(&self, cursor: Spot, from: Spot) -> Spot {
        Spot {
            x: self.grip_at.x + cursor.x - from.x,
            y: self.grip_at.y + cursor.y - from.y,
        }
    }
}

impl Action {
    pub(super) fn waits(&self) -> bool {
        let is_line = |pressed: &Pressed| matches!(pressed, Pressed::Line(_));
        match self {
            Action::Line(_) => true,
            Action::Move { pressed, grabbed } => is_line(pressed) || !grabbed.lifted.is_empty(),
            Action::Resize { .. }
            | Action::ResizeColumn(_)
            | Action::Mark
            | Action::Select { .. }
            | Action::Slide(..) => false,
        }
    }
}

struct Drawn {
    line: Line,
    path: Path,
}

struct Pen {
    origin: Point<Pixels>,
    view: super::geometry::View,
}

impl Pen {
    fn at(&self, spot: Spot) -> Point<Pixels> {
        let spot = self.view.to_screen(spot);
        self.origin + point(px(spot.x as f32), px(spot.y as f32))
    }

    fn scaled(&self, length: f64) -> Pixels {
        px((length * self.view.zoom) as f32)
    }

    fn draw(&self, Drawn { line, path }: &Drawn, color: Hsla, window: &mut Window) {
        let (width, head) = sizes(line.weight);
        let stroke = Stroke::new(&path.shown, line.arrow, head);
        if let Some(body) = stroke.body {
            let dash = self.scaled(DASH);
            let mut pen = PathBuilder::stroke(self.scaled(width));
            if line.is_dashed {
                pen = pen.dash_array(&[dash, dash]);
            }
            self.trace(pen, &body, color, window);
        }
        for head in stroke.heads {
            let mut pen = PathBuilder::fill();
            pen.add_polygon(&head.map(|spot| self.at(spot)), true);
            if let Ok(shape) = pen.build() {
                window.paint_path(shape, color);
            }
        }
    }

    fn dot(&self, curve: &Curve, color: Hsla, window: &mut Window) {
        let mut left = 0.0;
        let points: Vec<_> = curve.points().collect();
        for pair in points.windows(2) {
            let length = pair[0].distance(pair[1]);
            while left < length {
                let at = self.at(pair[0].toward(pair[1], left / length));
                let size = self.scaled(DOT);
                let corner = at - point(size / 2., size / 2.);
                let dot = Bounds::new(corner, gpui_kit::size(size, size));
                window.paint_quad(gpui_kit::fill(dot, color).corner_radii(size / 2.));
                left += DOT_STEP;
            }
            left -= length;
        }
    }

    fn trace(&self, mut pen: PathBuilder, curve: &Curve, color: Hsla, window: &mut Window) {
        pen.move_to(self.at(curve.start));
        pen.curve_to(self.at(curve.end), self.at(curve.control));
        if let Ok(shape) = pen.build() {
            window.paint_path(shape, color);
        }
    }
}

fn sizes(weight: Weight) -> (f64, f64) {
    match weight {
        Weight::Thin => (1.0, 8.0),
        Weight::Medium => (2.0, 10.0),
        Weight::Thick => (4.0, 13.0),
    }
}

fn color_of(line: &Line, cx: &App) -> Hsla {
    line.color
        .map_or(palette(cx).line, |color| rgb(color).into())
}

fn shown_label(line: &Line) -> Option<&String> {
    line.label.as_ref().filter(|_| !line.hides_label)
}

fn badge_at(corner: Spot, badge: Option<Area>, tip: Tip) -> Option<Badge> {
    let Area { x, y, w, h } = badge?;
    let (x, y) = (corner.x + x, corner.y + y);
    let area = Area { x, y, w, h };
    Some(Badge { area, tip })
}

impl Placed {
    fn face(&self) -> Area {
        let area = self.drawn_or_guessed_area();
        if !self.is_compact() || self.slot.is_some() {
            return area;
        }
        Area {
            x: area.x + (area.w - BOARD_TILE) / 2.0,
            y: area.y + BOARD_PADDING,
            w: BOARD_TILE,
            h: BOARD_TILE,
        }
    }

    fn shape(&self, tip: Tip) -> Shape {
        let area = self.drawn_or_guessed_area();
        let badges = [self.tag_badge(), self.comment_bubble(), self.padlock()];
        let badges = badges.map(|badge| badge_at(self.spot, badge, tip));
        let Area { x, y, w, h } = area;
        if !self.is_compact() || self.slot.is_some() {
            let center = Spot {
                x: x + w / 2.0,
                y: y + h / 2.0,
            };
            return Shape {
                center,
                wall: Some(area),
                badges,
            };
        }
        let (left, top) = (x + (w - BOARD_TILE) / 2.0, y + BOARD_PADDING);
        Shape {
            center: Spot {
                x: left + BOARD_TILE / 2.0,
                y: top + BOARD_TILE / 2.0,
            },
            wall: Some(Area {
                x: left - BOARD_GAP,
                y: top - BOARD_GAP,
                w: BOARD_TILE + 2.0 * BOARD_GAP,
                h: h - 2.0 * BOARD_PADDING + 2.0 * BOARD_GAP,
            }),
            badges,
        }
    }
}

impl Canvas {
    fn shape_of(&self, end: &End, tip: Tip) -> Option<Shape> {
        let card = |name: &str| {
            let card = &self.cards[self.index_of(name)?];
            (!card.is_hidden()).then_some(card)
        };
        Some(match end {
            End::Card(name) => card(name)?.shape(tip),
            End::Pin { card: name, x, y } => {
                let area = card(name)?.drawn_or_guessed_area();
                Shape::point(Spot {
                    x: area.x + area.w * x,
                    y: area.y + area.h * y,
                })
            }
            End::Column(id) => {
                let column = self.column(id)?;
                let area = self.column_area(column);
                let (x, y) = (area.x + area.w / 2.0, area.y + area.h / 2.0);
                let corner = Spot {
                    x: area.x,
                    y: area.y,
                };
                let tags = (!column.tags.is_empty()).then(|| column_badge(area.h, &column.tags));
                let badges = [tags, column_bubble(column), column_padlock(column)];
                Shape {
                    center: Spot { x, y },
                    wall: Some(area),
                    badges: badges.map(|badge| badge_at(corner, badge, tip)),
                }
            }
            End::ColumnPin { column, x, y } => {
                let area = self.column_area(self.column(column)?);
                Shape::point(Spot {
                    x: area.x + area.w * x,
                    y: area.y + area.h * y,
                })
            }
            End::Loose { x, y } => Shape::point(Spot { x: *x, y: *y }),
        })
    }

    fn path_of(&self, line: &Line) -> Option<Path> {
        let (width, head) = sizes(line.weight);
        let tip = |has_arrow| {
            let (length, width) = if has_arrow {
                (head, head)
            } else {
                (0.0, width)
            };
            Tip { length, width }
        };
        let from = self.shape_of(&line.from, tip(line.arrow.has_start()))?;
        let to = self.shape_of(&line.to, tip(line.arrow.has_end()))?;
        Some(Path::new(&from, &to, line.bend))
    }

    pub(super) fn line_areas(&self) -> impl Iterator<Item = Area> {
        let shown = self.lines.iter().filter_map(|line| {
            let curve = self.path_of(line)?.shown.area();
            Some([Some(curve), self.label_areas.get(&line.id).copied()])
        });
        shown.flatten().flatten()
    }

    pub(super) fn line_area(&self, id: &str) -> Option<Area> {
        Some(self.path_of(self.line(id)?)?.shown.area())
    }

    pub(super) fn shown_lines(&self) -> impl Iterator<Item = &Line> {
        let has_card = |end: &&End| {
            end.card().is_none_or(|name| {
                let index = self.index_of(name);
                index.is_some_and(|index| !self.cards[index].is_hidden())
            })
        };
        let has_column = |end: &&End| end.column().is_none_or(|id| self.column(id).is_some());
        let is_shown = move |line: &&Line| {
            let ends = line.ends();
            ends.iter().all(has_card) && ends.iter().all(has_column)
        };
        self.lines.iter().filter(is_shown)
    }

    pub(super) fn is_touched(&self, line: &Line, area: &Area) -> bool {
        self.path_of(line)
            .is_some_and(|path| path.shown.touches(area))
    }

    pub(super) fn line(&self, id: &str) -> Option<&Line> {
        self.lines.iter().find(|line| line.id == id)
    }

    pub(super) fn select_only_line(&mut self, id: String) {
        self.clear_selection();
        self.selected_lines = [id].into();
    }

    pub(super) fn holds_lines(&self) -> bool {
        match self.drag.as_ref().map(|drag| &drag.action) {
            _ if self.labeling.is_some() => true,
            Some(Action::Line(_)) => true,
            Some(Action::Move { grabbed, .. }) => !grabbed.lines.is_empty(),
            _ => false,
        }
    }

    pub(super) fn loose_lines(&self) -> Vec<Line> {
        let moves = |line: &&Line| {
            let is_loose = line.ends().iter().any(|end| end.is_loose());
            is_loose && !line.is_locked && self.selected_lines.contains(&line.id)
        };
        self.shown_lines().filter(moves).cloned().collect()
    }

    pub(super) fn move_lines(&mut self, started_at: &[Line], dx: f64, dy: f64) {
        for before in started_at {
            self.show_line(Some(before), Some(&shifted(before, dx, dy)));
        }
    }

    pub(super) fn changes_since(&self, before: Vec<Line>) -> Vec<LineChange> {
        let change = |before: Line| LineChange {
            to: self.line(&before.id).cloned(),
            from: Some(before),
        };
        let changes = before.into_iter().map(change);
        changes
            .filter(|it| it.to.is_some() && it.from != it.to)
            .collect()
    }

    pub(super) fn show_line(&mut self, from: Option<&Line>, to: Option<&Line>) {
        let Some(id) = from.or(to).map(|line| line.id.clone()) else {
            return;
        };
        let index = self.lines.iter().position(|line| line.id == id);
        match (index, to) {
            (Some(index), Some(to)) => self.lines[index] = to.clone(),
            (None, Some(to)) => self.lines.push(to.clone()),
            (Some(index), None) => {
                self.lines.remove(index);
                self.selected_lines.remove(&id);
            }
            (None, None) => {}
        }
    }

    pub(super) fn refuse_lines(&mut self, changes: &[LineChange]) {
        for change in changes {
            if self.line(change.id()) == change.to.as_ref() {
                self.show_line(change.to.as_ref(), change.from.as_ref());
            }
        }
    }

    fn change_line(
        &mut self,
        id: &str,
        change: impl Fn(&mut Line),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.change_lines(|line| line.id == id, change, window, cx);
    }

    pub(super) fn change_selected_lines(
        &mut self,
        change: impl Fn(&mut Line),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.drop_drag(window, cx);
        self.stop_editing(window, cx);
        self.focus(window, cx);
        let chosen = self.selected_lines.clone();
        self.change_lines(|line| chosen.contains(&line.id), change, window, cx);
    }

    fn change_lines(
        &mut self,
        is_chosen: impl Fn(&Line) -> bool,
        change: impl Fn(&mut Line),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let changed = |from: &Line| {
            let mut to = from.clone();
            change(&mut to);
            (*from != to).then(|| LineChange {
                from: Some(from.clone()),
                to: Some(to),
            })
        };
        let chosen = self.lines.iter().filter(|line| is_chosen(line));
        let changes: Vec<_> = chosen.filter_map(changed).collect();
        if !changes.is_empty() {
            self.put_back(changes.into(), None, window, cx);
        }
        cx.notify();
    }

    pub(super) fn chosen_lines(&self) -> impl Iterator<Item = &Line> {
        let is_chosen = |line: &&Line| self.selected_lines.contains(&line.id);
        self.lines.iter().filter(is_chosen)
    }

    pub(super) fn line_tools(&self) -> Option<CardTools> {
        let first = self.chosen_lines().next()?;
        let is_only = self.selected_lines.len() == 1;
        let is_same = self.chosen_lines().all(|line| line.color == first.color);
        Some(CardTools {
            takes_color: true,
            color: first.color.filter(|_| is_same),
            line: Some(LineTools {
                has_start: first.arrow.has_start(),
                has_end: first.arrow.has_end(),
                shows_label: is_only.then(|| shown_label(first).is_some()),
                is_dashed: first.is_dashed,
                weight: first.weight,
            }),
            locks: self.locks(),
            ..Default::default()
        })
    }

    pub fn edit_line(&mut self, edit: LineEdit, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tools) = self.line_tools().and_then(|tools| tools.line) else {
            return;
        };
        let has_label = self.chosen_lines().any(|line| line.label.is_some());
        if edit == LineEdit::Label && !has_label {
            let id = self.selected_lines.iter().next().cloned();
            if self.labeling.is_none()
                && let Some(id) = id
            {
                self.start_labeling(id, window, cx);
            }
            return;
        }
        let change = |line: &mut Line| match edit {
            LineEdit::Start => line.arrow = Arrow::new(!tools.has_start, line.arrow.has_end()),
            LineEdit::End => line.arrow = Arrow::new(line.arrow.has_start(), !tools.has_end),
            LineEdit::Label => line.hides_label = !line.hides_label,
            LineEdit::Dashed => line.is_dashed = !tools.is_dashed,
            LineEdit::Weight(weight) => line.weight = weight,
        };
        self.change_selected_lines(change, window, cx);
    }

    pub(super) fn start_labeling(
        &mut self,
        id: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.stop_editing(window, cx);
        let Some(line) = self.line(&id) else {
            return;
        };
        let text = line.label.clone().unwrap_or_else(|| "Label".into());
        let field = cx.new(|cx| {
            let field = TextareaState::new(window, cx);
            let mut field = field.auto_grow(1, LONGEST_LABEL).submit_on_enter(true);
            field.set_value(text, window, cx);
            field.focus(window, cx);
            field.select_all(window, cx);
            field
        });
        let changes = cx.subscribe_in(&field, window, |this, _, event, window, cx| match event {
            InputEvent::PressEnter { shift: false, .. } => this.stop_editing(window, cx),
            InputEvent::Change => cx.notify(),
            _ => {}
        });
        self.labeling = Some(Labeling {
            id,
            field,
            _changes: changes,
        });
        cx.notify();
    }

    pub(super) fn stop_labeling(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Labeling { id, field, .. }) = self.labeling.take() else {
            return;
        };
        let typed = field.read(cx).value().replace("\r\n", "\n");
        let typed = Some(typed.trim().to_string()).filter(|typed| !typed.is_empty());
        let change = |line: &mut Line| {
            if line.label != typed {
                line.label = typed.clone();
                line.hides_label = false;
            }
        };
        self.change_line(&id, change, window, cx);
        self.focus.focus(window, cx);
    }

    fn is_labeling(&self, id: &str) -> bool {
        self.labeling.as_ref().is_some_and(|it| it.id == id)
    }

    pub(super) fn delete_lines(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let chosen = self.lines.iter();
        let chosen = chosen.filter(|line| self.selected_lines.contains(&line.id));
        let gone = |line: &Line| LineChange {
            from: Some(line.clone()),
            to: None,
        };
        let gone: Vec<_> = chosen.map(gone).collect();
        if !gone.is_empty() {
            self.put_back(gone.into(), None, window, cx);
        }
    }

    pub(super) fn let_go(&self, doomed: &Doomed) -> Vec<LineChange> {
        let is_gone = |end: &End| {
            let mut names = doomed.cards.iter();
            let mut columns = doomed.columns.iter();
            end.card().is_some_and(|card| names.any(|it| it == card))
                || end.column().is_some_and(|id| columns.any(|it| it == id))
        };
        let change = |line: &Line| {
            let from = Some(line.clone());
            if doomed.lines.contains(&line.id) {
                return Some(LineChange { from, to: None });
            }
            let hits = line.ends().map(is_gone);
            if hits == [false, false] {
                return None;
            }
            let to = Some(self.loosened(line, hits)?);
            Some(LineChange { from, to })
        };
        self.shown_lines().filter_map(change).collect()
    }

    pub(super) fn loosened(&self, line: &Line, hits: [bool; 2]) -> Option<Line> {
        if hits == [false, false] {
            return Some(line.clone());
        }
        let Path { full, range, .. } = self.path_of(line)?;
        let start = if hits[0] { range.0 } else { 0.0 };
        let end = if hits[1] { range.1 } else { 1.0 };
        let (a, b) = (full.at(start), full.at(end));
        let loose = |spot: Spot| End::Loose {
            x: spot.x.round(),
            y: spot.y.round(),
        };
        let mut to = line.clone();
        if hits[0] {
            to.from = loose(a);
        }
        if hits[1] {
            to.to = loose(b);
        }
        let middle = full.at((start + end) / 2.0);
        to.bend = line.bend.map(|_| bend_through(a, b, middle));
        Some(to.rounded())
    }

    fn grips(&self, line: &Line, path: &Path) -> Vec<(Grip, Spot)> {
        let is_chosen = self.selected_lines.contains(&line.id);
        if line.is_locked || !is_chosen || self.is_labeling(&line.id) {
            return Vec::new();
        }
        let middle = shown_label(line).is_none();
        let middle = middle.then_some((Grip::Middle, path.middle));
        let ends = [(Grip::From, path.shown.start), (Grip::To, path.shown.end)];
        middle.into_iter().chain(ends).collect()
    }

    fn target_at(&self, position: Point<Pixels>) -> Option<Target> {
        let spot = self.view.to_canvas(self.on_canvas(position));
        let zoom = self.view.zoom;
        let paths: Vec<_> = self
            .shown_lines()
            .filter_map(|line| Some((line, self.path_of(line)?)))
            .collect();
        let grips = paths.iter().flat_map(|(line, path)| {
            let grips = self.grips(line, path).into_iter();
            grips.map(|(grip, at)| (&line.id, grip, at.distance(spot) * zoom))
        });
        let near = grips.filter(|(_, _, distance)| *distance <= GRIP_REACH);
        if let Some((id, grip, _)) = near.min_by(|a, b| a.2.total_cmp(&b.2)) {
            return Some(Target::Grip(id.clone(), grip));
        }
        if let Some((end, corner)) = self.dot() {
            let (dx, dy) = (corner.x - spot.x, corner.y - spot.y);
            if dx.abs().max(dy.abs()) * zoom <= GRIP_REACH {
                return Some(Target::Dot(end));
            }
        }
        let is_on = |area: &Area| {
            let across = (area.x..=area.x + area.w).contains(&spot.x);
            across && (area.y..=area.y + area.h).contains(&spot.y)
        };
        let mut labels = paths
            .iter()
            .rev()
            .filter(|(line, _)| shown_label(line).is_some());
        if let Some((line, _)) =
            labels.find(|(line, _)| self.label_areas.get(&line.id).is_some_and(is_on))
        {
            return Some(Target::Label(line.id.clone()));
        }
        let distances = paths.iter().rev();
        let distances = distances.map(|(line, path)| (line, path.shown.distance(spot) * zoom));
        let near = distances.filter(|(_, distance)| *distance <= REACH);
        let (line, _) = near.min_by(|a, b| a.1.total_cmp(&b.1))?;
        Some(Target::Line(line.id.clone()))
    }

    pub(super) fn point_at(&mut self, is_over: bool, at: Point<Pixels>, cx: &mut Context<Self>) {
        let pointed = is_over.then(|| self.target_at(at)).flatten();
        if self.pointed != pointed {
            self.pointed = pointed;
            cx.notify();
        }
    }

    fn line_cursor(&self) -> Option<CursorStyle> {
        match self.drag.as_ref().map(|drag| &drag.action) {
            Some(Action::Line(_)) => return Some(CursorStyle::ClosedHand),
            Some(_) => return None,
            None => {}
        }
        Some(match self.pointed.as_ref()? {
            Target::Grip(..) => CursorStyle::OpenHand,
            _ => CursorStyle::PointingHand,
        })
    }

    pub(super) fn press_line_menu(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let id = match self.target_at(event.position) {
            Some(Target::Label(id)) if self.is_labeling(&id) => return,
            Some(Target::Grip(id, _) | Target::Label(id) | Target::Line(id)) => id,
            Some(Target::Dot(_)) | None => return,
        };
        self.press_place(Place::Line(id), event, window, cx);
    }

    pub(super) fn press_line(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(target) = self.target_at(event.position) else {
            return;
        };
        if matches!(&target, Target::Label(id) if self.is_labeling(id)) {
            return;
        }
        cx.stop_propagation();
        window.prevent_default();
        self.stop_editing(window, cx);
        self.focus.focus(window, cx);
        cx.notify();
        if let Target::Dot(end) = target {
            self.start_line(end, event);
            return;
        }
        let is_double = event.click_count == 2;
        let (id, grip, can_straighten) = match target {
            Target::Grip(id, grip) => (id, Some(grip), grip == Grip::Middle),
            Target::Label(id) if !adds_to_selection(event) => {
                let edits_label = self.selected_lines.contains(&id) && self.has_only_lines();
                self.select_only_line(id.clone());
                if let Some(line) = self.line(&id).cloned() {
                    self.grab_line(line, Grip::Middle, event);
                }
                if let Some(Action::Line(line)) = self.drag.as_mut().map(|drag| &mut drag.action) {
                    line.edits_label = edits_label;
                }
                return;
            }
            Target::Label(id) => (id, None, false),
            Target::Line(id) => (id, None, true),
            Target::Dot(_) => return,
        };
        let Some(line) = self.line(&id).cloned() else {
            return;
        };
        if is_double && !line.is_locked && can_straighten {
            self.change_line(&id, |line| line.bend = None, window, cx);
            return;
        }
        if let Some(grip) = grip {
            self.grab_line(line, grip, event);
            return;
        }
        if adds_to_selection(event) {
            if !self.selected_lines.remove(&id) {
                self.selected_lines.insert(id);
            }
            return;
        }
        if !self.selected_lines.contains(&id) {
            self.select_only_line(id.clone());
        }
        if line.is_locked {
            return;
        }
        let is_chosen = |line: &&Line| !line.is_locked && self.selected_lines.contains(&line.id);
        let ends = self.shown_lines().filter(is_chosen).flat_map(Line::ends);
        let (joined, columns): (Vec<_>, Vec<_>) =
            ends.map(|end| (end.card(), end.column())).unzip();
        let columns = self.columns.iter().filter(|column| {
            let is_joined = columns.contains(&Some(&*column.id));
            !column.is_locked && (is_joined || self.selected_columns.contains(&column.id))
        });
        let moves = |card: &Placed| {
            let is_chosen = self.selected.contains(&card.name);
            let is_free = card.slot.is_none() && !card.place.is_locked;
            is_free && (is_chosen || joined.contains(&Some(&*card.name)))
        };
        let cards = self.cards.iter().enumerate();
        let started_at = cards.filter(|(_, card)| moves(card));
        let action = Action::Move {
            pressed: Pressed::Line(id),
            grabbed: Grabbed {
                lifted: Default::default(),
                is_from_tray: false,
                spots: started_at.map(|(index, card)| (index, card.spot)).collect(),
                columns: columns.cloned().collect(),
                lines: self.loose_lines(),
            },
        };
        self.start_drag(event, action);
    }

    pub(super) fn add_line(&mut self, at: Spot, window: &mut Window, cx: &mut Context<Self>) {
        let (x, y) = (at.x.round(), at.y.round());
        let from = End::Loose {
            x: x - LINE_HALF,
            y: y + LINE_HALF,
        };
        let to = End::Loose {
            x: x + LINE_HALF,
            y: y - LINE_HALF,
        };
        let line = Line::new(from, to);
        self.focus(window, cx);
        self.select_only_line(line.id.clone());
        let (from, to) = (None, Some(line));
        self.put_back(vec![LineChange { from, to }].into(), None, window, cx);
        cx.notify();
    }

    fn start_line(&mut self, from: End, event: &MouseDownEvent) {
        let at = self.view.to_canvas(self.on_canvas(event.position));
        let drag = LineDrag {
            line: Line::new(from, End::Loose { x: at.x, y: at.y }),
            is_new: true,
            grip: Grip::To,
            grip_at: at,
            rested_at: event.position,
            pins: false,
            edits_label: false,
        };
        self.start_drag(event, Action::Line(drag));
    }

    pub(super) fn wait_to_pin(&mut self, cx: &mut Context<Self>) {
        let Some(drag) = self.drag.as_mut().filter(|drag| drag.is_moving) else {
            return;
        };
        let cursor = drag.cursor;
        let Action::Line(line) = &mut drag.action else {
            return;
        };
        let distance = (cursor - line.rested_at).magnitude();
        if line.grip == Grip::Middle || distance <= CLICK_DISTANCE {
            return;
        }
        line.rested_at = cursor;
        line.pins = false;
        self.hold = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(HOLD).await;
            let _ = this.update(cx, |this, cx| {
                if let Some(Action::Line(line)) = this.drag.as_mut().map(|drag| &mut drag.action) {
                    line.pins = true;
                    cx.notify();
                }
            });
        }));
    }

    fn grab_line(&mut self, line: Line, grip: Grip, event: &MouseDownEvent) {
        let Some(path) = self.path_of(&line) else {
            return;
        };
        let grip_at = match grip {
            Grip::From => path.shown.start,
            Grip::Middle => path.middle,
            Grip::To => path.shown.end,
        };
        let drag = LineDrag {
            line,
            is_new: false,
            grip,
            grip_at,
            rested_at: event.position,
            pins: false,
            edits_label: false,
        };
        self.start_drag(event, Action::Line(drag));
    }

    pub(super) fn pull_line(&mut self, drag: &LineDrag, tip: Spot) {
        if drag.line.is_locked {
            return;
        }
        let mut line = drag.line.clone();
        let loose = End::Loose { x: tip.x, y: tip.y };
        match drag.grip {
            Grip::From => line.from = loose,
            Grip::To => line.to = loose,
            Grip::Middle => {
                let Some(path) = self.path_of(&line) else {
                    return;
                };
                line.bend = Some(bend_through(path.full.start, path.full.end, tip));
            }
        }
        self.show_line(None, Some(&line));
    }

    fn joint_at(&self, spot: Spot, pins: bool) -> Option<(End, Area)> {
        let layers = self.layers().into_iter().rev();
        let areas = layers.map(|layer| {
            let area = match layer {
                Layer::Card(index) => self.cards[index].drawn_or_guessed_area(),
                Layer::Column(index) => self.column_area(&self.columns[index]),
            };
            (layer, area)
        });
        let is_joint = |(layer, area): &(Layer, Area)| {
            let skips = matches!(layer, Layer::Card(index) if {
                let card = &self.cards[*index];
                card.is_hidden() || card.slot.is_some() && !pins
            });
            !skips && area.contains(spot)
        };
        let (layer, area) = { areas }.find(is_joint)?;
        let x = (spot.x - area.x) / area.w;
        let y = (spot.y - area.y) / area.h;
        Some(match layer {
            Layer::Card(index) => {
                let (card, face) = (self.cards[index].name.clone(), self.cards[index].face());
                let pin = |card| End::Pin { card, x, y };
                (if pins { pin(card) } else { End::Card(card) }, face)
            }
            Layer::Column(index) => {
                let column = self.columns[index].id.clone();
                let pin = |column| End::ColumnPin { column, x, y };
                (
                    if pins {
                        pin(column)
                    } else {
                        End::Column(column)
                    },
                    area,
                )
            }
        })
    }

    fn landing(&self, drag: &LineDrag) -> Option<(End, Area)> {
        let line = self.line(&drag.line.id)?;
        let (pulled, other) = match drag.grip {
            Grip::From => (&line.from, &line.to),
            Grip::To => (&line.to, &line.from),
            Grip::Middle => return None,
        };
        let End::Loose { x, y } = pulled else {
            return None;
        };
        let joint = self.joint_at(Spot { x: *x, y: *y }, drag.pins);
        joint.filter(|(end, _)| end.can_join(other))
    }

    fn aimed(&self) -> Option<(End, Area)> {
        let drag = self.drag.as_ref().filter(|drag| drag.is_moving)?;
        let Action::Line(line) = &drag.action else {
            return None;
        };
        self.landing(line)
    }

    pub(super) fn drop_line(
        &mut self,
        drag: LineDrag,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(mut line) = self.line(&drag.line.id).cloned() else {
            return;
        };
        let landing = self.landing(&drag).map(|(end, _)| end);
        let end = match drag.grip {
            Grip::From => Some(&mut line.from),
            Grip::To => Some(&mut line.to),
            Grip::Middle => None,
        };
        if let Some(End::Loose { x, y }) = &end {
            let spot = Spot { x: *x, y: *y };
            if self.joint_at(spot, drag.pins).is_some() && landing.is_none() {
                self.show_line(Some(&line), drag.before());
                cx.notify();
                return;
            }
        }
        if let (Some(end), Some(landing)) = (end, landing) {
            *end = landing;
        }
        let change = LineChange {
            from: drag.before().cloned(),
            to: Some(line.rounded()),
        };
        if drag.is_new {
            self.select_only_line(drag.line.id);
        }
        if change.from != change.to {
            self.put_back(vec![change].into(), None, window, cx);
        }
    }

    fn drawn_lines(&self) -> Vec<Drawn> {
        let drawn = |line: &Line| {
            let path = self.path_of(line)?;
            self.is_near(&path.shown.area()).then(|| Drawn {
                line: line.clone(),
                path,
            })
        };
        self.lines.iter().filter_map(drawn).collect()
    }

    pub(super) fn render_lines(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let (this, painted) = (cx.entity(), cx.entity());
        canvas(
            move |bounds, window, cx| {
                let over_all = window.insert_hitbox(bounds, HitboxBehavior::Normal);
                let (pen, over, drawn) = this.update(cx, |this, cx| {
                    let lines = &this.lines;
                    let labeled = this.labeling.as_ref().map(|it| &it.id);
                    this.label_areas.retain(|id, _| {
                        let mut lines = lines.iter();
                        if labeled == Some(id) {
                            return true;
                        }
                        lines.any(|line| line.id == *id && shown_label(line).is_some())
                    });
                    let drawn = this.drawn_lines();
                    let pen = Pen {
                        origin: bounds.origin,
                        view: this.view,
                    };
                    (pen, this.render_over(&drawn, cx), drawn)
                });
                (pen, drawn, over.prepaint_in(bounds, window, cx), over_all)
            },
            move |_, (pen, drawn, mut over, over_all), window, cx| {
                let (selected, cursor, faded) = {
                    let this = painted.read(cx);
                    let faded = drawn.iter().map(|it| this.is_cut_line(&it.line, cx));
                    let faded: Vec<_> = faded.collect();
                    (this.selected_lines.clone(), this.line_cursor(), faded)
                };
                for (drawn, faded) in drawn.iter().zip(faded) {
                    let color = color_of(&drawn.line, cx);
                    let color = if faded { color.opacity(FADED) } else { color };
                    pen.draw(drawn, color, window);
                }
                for drawn in drawn.iter().filter(|it| selected.contains(&it.line.id)) {
                    let color = color_of(&drawn.line, cx).opacity(0.3);
                    let hidden = drawn.path.hidden();
                    hidden.iter().for_each(|part| pen.dot(part, color, window));
                }
                if let Some(cursor) = cursor {
                    window.set_cursor_style(cursor, &over_all);
                }
                over.paint(window, cx);
            },
        )
        .absolute()
        .size_full()
    }

    fn render_over(&self, drawn: &[Drawn], cx: &Context<Self>) -> AnyElement {
        let labels = drawn
            .iter()
            .filter_map(|drawn| self.render_label(drawn, cx));
        div()
            .relative()
            .size_full()
            .children(self.render_aim(cx))
            .children(labels)
            .children(drawn.iter().flat_map(|drawn| self.render_grips(drawn, cx)))
            .children(self.render_dot(cx))
            .into_any_element()
    }

    fn render_aim(&self, cx: &App) -> Option<Div> {
        let (end, area) = self.aimed()?;
        let is_board = |name| {
            let index = self.index_of(name);
            index.is_some_and(|index| self.cards[index].is_compact())
        };
        let corner = self.view.to_screen(Spot {
            x: area.x,
            y: area.y,
        });
        let scaled = |length: f64| px((length * self.view.zoom) as f32);
        let radius = match end.card() {
            Some(name) if is_board(name) => 14.0,
            Some(_) => 4.0,
            None => 0.0,
        };
        Some(
            div()
                .absolute()
                .left(px(corner.x as f32) - SELECTION_WIDTH)
                .top(px(corner.y as f32) - SELECTION_WIDTH)
                .w(scaled(area.w) + SELECTION_WIDTH * 2.)
                .h(scaled(area.h) + SELECTION_WIDTH * 2.)
                .rounded(scaled(radius) + SELECTION_WIDTH)
                .border(SELECTION_WIDTH)
                .border_color(palette(cx).text),
        )
    }

    fn dot(&self) -> Option<(End, Spot)> {
        let is_busy = self.drag.is_some() || self.is_occupied() || !self.selected_lines.is_empty();
        if is_busy || self.selected.len() + self.selected_columns.len() != 1 {
            return None;
        }
        let (end, area) = match self.selected.iter().next() {
            Some(name) => {
                let card = &self.cards[self.index_of(name)?];
                if card.is_hidden() {
                    return None;
                }
                (End::Card(name.clone()), card.face())
            }
            None => {
                let column = self.chosen_columns().next()?;
                (End::Column(column.id.clone()), self.column_area(column))
            }
        };
        let corner = Spot {
            x: area.x + area.w,
            y: area.y,
        };
        Some((end, corner))
    }

    fn render_dot(&self, cx: &App) -> Option<Div> {
        let (_, corner) = self.dot()?;
        let is_over = matches!(self.pointed, Some(Target::Dot(_)));
        let shade = palette(cx).shade.opacity(0.5);
        let shadow = BoxShadow::new(px(0.), px(0.), shade).blur_radius(px(2.));
        let arrow = Icon::default()
            .path("icons/arrow-up-right.svg")
            .size(px(12.))
            .text_color(rgb(KNOB_INK));
        let dot = div()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .size(if is_over { CORNER_DOT } else { GRIP })
            .rounded_full()
            .bg(KNOB)
            .shadow(vec![shadow])
            .children(is_over.then_some(arrow));
        Some(self.centered(corner, dot))
    }

    fn render_grips(&self, drawn: &Drawn, cx: &App) -> Vec<Div> {
        let color = color_of(&drawn.line, cx);
        let shade = palette(cx).shade.opacity(0.5);
        let grip = |(grip, spot)| {
            let dot = div().flex_none().size(GRIP).rounded_full();
            let dot = if grip == Grip::Middle {
                let shadow = BoxShadow::new(px(0.), px(0.), shade).blur_radius(px(2.));
                dot.bg(KNOB).shadow(vec![shadow])
            } else {
                let edge = BoxShadow::new(px(0.), px(0.), KNOB).spread_radius(GRIP_EDGE);
                dot.bg(color).shadow(vec![edge])
            };
            self.centered(spot, dot)
        };
        self.grips(&drawn.line, &drawn.path)
            .into_iter()
            .map(grip)
            .collect()
    }

    fn render_label(&self, drawn: &Drawn, cx: &Context<Self>) -> Option<Div> {
        let Drawn { line, path } = drawn;
        if let Some(labeling) = self.labeling.as_ref().filter(|it| it.id == line.id) {
            let field = self.render_field(line, &labeling.field, cx);
            return Some(self.centered(path.middle, self.measured_label(line, field, cx)));
        }
        let label = shown_label(line)?;
        let zoom = self.view.zoom;
        let scaled = |length: f64| px((length * zoom) as f32);
        let paper = line.color.map(Paper::new);
        let colors = palette(cx);
        let (side, top) = LABEL_PADDING;
        let shown = div()
            .flex_none()
            .max_w(scaled(LABEL_WIDTH))
            .px(scaled(side))
            .py(scaled(top))
            .rounded(scaled(LABEL_RADIUS))
            .text_size(scaled(LABEL_SIZE))
            .line_height(scaled(LABEL_LINE_HEIGHT))
            .font_weight(FontWeight::SEMIBOLD)
            .text_center()
            .bg(paper.map_or(colors.line, |paper| paper.color))
            .text_color(paper.map_or(colors.line_ink, |paper| paper.ink))
            .when(self.is_cut_line(line, cx), |label| label.opacity(FADED))
            .child(label.clone());
        Some(self.centered(path.middle, self.measured_label(line, shown, cx)))
    }

    fn render_field(&self, line: &Line, field: &Entity<TextareaState>, cx: &App) -> Div {
        let scaled = |length: f64| px((length * self.view.zoom) as f32);
        let (side, top) = LABEL_PADDING;
        let edge = BoxShadow::new(px(0.), px(0.), color_of(line, cx)).spread_radius(GRIP_EDGE);
        let text = field.read(cx).value();
        let shown = if text.is_empty() || text.ends_with('\n') {
            format!("{text}\u{200b}").into()
        } else {
            text
        };
        let space = scaled(side) - FIELD_SIZE.input_px();
        let typed = Textarea::new(field)
            .aria_label(tr!("card-line-label"))
            .appearance(false)
            .with_size(FIELD_SIZE)
            .p_0()
            .text_size(scaled(LABEL_SIZE))
            .line_height(scaled(LABEL_LINE_HEIGHT));
        keep_presses(div())
            .flex_none()
            .min_w(scaled(LABEL_LINE_HEIGHT + 2.0 * side))
            .max_w(scaled(LABEL_WIDTH))
            .px(scaled(side) + CARET_WIDTH)
            .py(scaled(top))
            .rounded(scaled(LABEL_RADIUS))
            .text_size(scaled(LABEL_SIZE))
            .line_height(scaled(LABEL_LINE_HEIGHT))
            .font_weight(FontWeight::SEMIBOLD)
            .text_center()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .shadow(vec![edge])
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(div().invisible().child(shown))
            .child(
                div()
                    .absolute()
                    .top(scaled(top))
                    .bottom_0()
                    .left(space)
                    .right(space - FIELD_MARGIN)
                    .child(typed),
            )
    }

    fn measured_label(&self, line: &Line, label: Div, cx: &Context<Self>) -> Div {
        let (this, id) = (cx.weak_entity(), line.id.clone());
        let measure = canvas(
            move |bounds, _, cx| {
                let _ = this.update(cx, |this, _| {
                    let corner = this.view.to_canvas(this.on_canvas(bounds.origin));
                    let area = Area {
                        x: corner.x,
                        y: corner.y,
                        w: f64::from(bounds.size.width) / this.view.zoom,
                        h: f64::from(bounds.size.height) / this.view.zoom,
                    };
                    this.label_areas.insert(id.clone(), area);
                });
            },
            |_, _, _, _| {},
        );
        label.relative().child(measure.absolute().inset_0())
    }

    fn centered(&self, spot: Spot, child: impl IntoElement) -> Div {
        let at = self.view.to_screen(spot);
        div()
            .absolute()
            .left(px(at.x as f32))
            .top(px(at.y as f32))
            .size_0()
            .flex()
            .items_center()
            .justify_center()
            .child(child)
    }
}

trait PrepaintIn {
    fn prepaint_in(self, bounds: Bounds<Pixels>, window: &mut Window, cx: &mut App) -> Self;
}

impl PrepaintIn for AnyElement {
    fn prepaint_in(mut self, bounds: Bounds<Pixels>, window: &mut Window, cx: &mut App) -> Self {
        self.layout_as_root(bounds.size.into(), window, cx);
        self.prepaint_at(bounds.origin, window, cx);
        self
    }
}

#[cfg(test)]
impl Canvas {
    pub fn line_middle(&self, id: &str) -> Point<Pixels> {
        let path = self.path_of(self.line(id).unwrap()).unwrap();
        let at = self.view.to_screen(path.middle);
        self.bounds.origin + point(px(at.x as f32), px(at.y as f32))
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::prelude::v1::test;

    use board::Contents;
    use gpui_kit::test::TestWindowExt;
    use tempfile::TempDir;

    use super::*;
    use crate::images::Images;
    use crate::saver::Saver;

    const BOARD: &str = r##"{
  "cards": [
    { "name": "A.md", "x": 0, "y": 0, "w": 200, "h": 100 },
    { "name": "B.md", "x": 400, "y": 0, "w": 200, "h": 100 },
    { "name": "C.md", "x": 400, "y": 300, "w": 200, "h": 100 }
  ],
  "lines": [
    { "id": "1", "from": "A.md", "to": "B.md", "arrow": "end", "extra": 1 },
    { "id": "2", "from": { "x": 0, "y": 400 }, "to": { "x": 200, "y": 400 }, "arrow": "none" },
    { "id": "gone", "from": "A.md", "to": "Gone.md", "arrow": "end" }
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
        let folder = dir.path().to_path_buf();
        let contents = board::open(&folder, &[]).unwrap();
        let (canvas, cx) = cx.add_window_view(|window, cx| {
            let saver = cx.new(|_| Saver::default());
            let images = cx.new(|_| Images::default());
            Canvas::new(folder.clone(), folder, contents, saver, images, window, cx)
        });
        cx.update(|window, cx| window.render_frame(cx));
        (dir, canvas, cx)
    }

    fn at(x: f32, y: f32) -> Point<Pixels> {
        point(px(x + 40.), px(y + 40.))
    }

    fn click(x: f32, y: f32, modifiers: Modifiers, cx: &mut VisualTestContext) {
        cx.simulate_mouse_move(at(x, y), None, modifiers);
        cx.simulate_click(at(x, y), modifiers);
        cx.simulate_modifiers_change(Modifiers::default());
        settle(cx);
    }

    fn drag(from: (f32, f32), to: (f32, f32), cx: &mut VisualTestContext) {
        cx.update(|window, cx| window.drag(at(from.0, from.1), at(to.0, to.1), cx));
        settle(cx);
    }

    fn keys(keys: &str, cx: &mut VisualTestContext) {
        cx.simulate_keystrokes(keys);
        settle(cx);
    }

    fn settle(cx: &mut VisualTestContext) {
        cx.run_until_parked();
        cx.update(|window, cx| window.render_frame(cx));
    }

    fn saved(dir: &TempDir) -> Contents {
        board::open(dir.path(), &[]).unwrap()
    }

    fn text(dir: &TempDir) -> String {
        fs::read_to_string(dir.path().join("board.json")).unwrap()
    }

    fn layout(dir: &TempDir) -> serde_json::Value {
        serde_json::from_str(&text(dir)).unwrap()
    }

    fn card(name: &str) -> End {
        End::Card(name.into())
    }

    fn check(dir: &TempDir, canvas: &Entity<Canvas>, cx: &mut VisualTestContext) {
        let shown = canvas.read_with(cx, |canvas, _| {
            assert!(canvas.notice.is_none(), "{:?}", canvas.notice);
            canvas.lines.clone()
        });
        assert_eq!(shown, saved(dir).lines);
    }

    fn chosen(canvas: &Entity<Canvas>, cx: &mut VisualTestContext) -> Vec<String> {
        canvas.read_with(cx, |canvas, _| {
            let mut ids: Vec<_> = canvas.selected_lines.iter().cloned().collect();
            ids.sort();
            ids
        })
    }

    #[gpui_kit::test]
    fn cards_land_on_the_dots_and_a_line_keeps_them_apart(cx: &mut TestAppContext) {
        let layout = BOARD.replace(r#""A.md", "x": 0, "y": 0"#, r#""A.md", "x": 3, "y": 4"#);
        let (dir, canvas, cx) = open(&layout, cx);
        let spots = |cx: &mut VisualTestContext| {
            check(&dir, &canvas, cx);
            let cards = saved(&dir).cards;
            [0, 1].map(|index: usize| cards[index].position.unwrap())
        };
        drag((300., 52.), (312., 90.), cx);
        assert_eq!(spots(cx), [(13.0, 44.0), (410.0, 40.0)]);
        drag((100., 400.), (117., 396.), cx);
        let ends = saved(&dir).lines[1].ends().map(|end| end.clone());
        assert_eq!(ends, [20.0, 220.0].map(|x| End::Loose { x, y: 400.0 }));
        drag((40., 100.), (42., 104.), cx);
        assert_eq!(spots(cx), [(20.0, 50.0), (410.0, 40.0)]);
    }

    #[gpui_kit::test]
    fn a_line_does_not_move_a_locked_card(cx: &mut TestAppContext) {
        let layout = BOARD.replace(r#""A.md", "x""#, r#""A.md", "locked": true, "x""#);
        let (dir, canvas, cx) = open(&layout, cx);
        drag((300., 52.), (310., 92.), cx);
        check(&dir, &canvas, cx);
        let cards = saved(&dir).cards;
        let spots = [0, 1].map(|index: usize| cards[index].position.unwrap());
        assert_eq!(spots, [(0.0, 0.0), (410.0, 40.0)]);
    }

    #[gpui_kit::test]
    fn a_line_follows_its_card_while_it_is_dragged(cx: &mut TestAppContext) {
        let (_dir, canvas, cx) = open(BOARD, cx);
        let start = |cx: &mut VisualTestContext| {
            canvas.read_with(cx, |canvas, _| {
                canvas.path_of(&canvas.lines[0]).unwrap().full.start
            })
        };
        assert_eq!(start(cx), Spot { x: 100.0, y: 50.0 });
        cx.simulate_mouse_down(at(20., 20.), MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_move(at(50., 90.), MouseButton::Left, Modifiers::default());
        assert_eq!(start(cx), Spot { x: 130.0, y: 120.0 });
    }

    #[gpui_kit::test]
    fn a_line_is_easy_to_click_at_every_zoom(cx: &mut TestAppContext) {
        let thin = BOARD.replace(r#""arrow": "none""#, r#""arrow": "none", "weight": "thin""#);
        let (_dir, canvas, cx) = open(&thin, cx);
        for zoom in [0.25, 1.0, 2.0] {
            canvas.update(cx, |canvas, cx| {
                canvas.view.zoom = zoom;
                cx.notify();
            });
            settle(cx);
            let middle = canvas.read_with(cx, |canvas, _| {
                canvas.view.to_screen(Spot { x: 100.0, y: 400.0 })
            });
            for (off, found) in [(8.0, true), (-8.0, true), (12.0, false)] {
                let at = point(px(middle.x as f32), px((middle.y + off) as f32));
                canvas.update(cx, |canvas, _| canvas.clear_selection());
                cx.simulate_mouse_move(at, None, Modifiers::default());
                cx.simulate_click(at, Modifiers::default());
                assert_eq!(chosen(&canvas, cx) == ["2"], found, "{zoom} {off}");
            }
        }
    }

    #[gpui_kit::test]
    fn moving_a_line_takes_its_cards_and_loose_ends(cx: &mut TestAppContext) {
        let (dir, canvas, cx) = open(BOARD, cx);
        let before = layout(&dir);
        drag((300., 50.), (310., 80.), cx);
        let cards = saved(&dir).cards;
        assert_eq!(cards[0].position, Some((10.0, 30.0)));
        assert_eq!(cards[1].position, Some((410.0, 30.0)));
        assert_eq!(chosen(&canvas, cx), ["1"]);
        keys("secondary-z", cx);
        assert_eq!(layout(&dir), before);
        drag((100., 400.), (120., 390.), cx);
        assert_eq!(saved(&dir).lines[1].from, End::Loose { x: 20.0, y: 390.0 });
        check(&dir, &canvas, cx);
        keys("right", cx);
        assert_eq!(saved(&dir).lines[1].to, End::Loose { x: 225.0, y: 390.0 });
        keys("secondary-z secondary-z", cx);
        assert_eq!(layout(&dir), before);
        keys("secondary-y", cx);
        assert_eq!(saved(&dir).lines[1].from, End::Loose { x: 20.0, y: 390.0 });
        check(&dir, &canvas, cx);
    }

    #[gpui_kit::test]
    fn a_line_is_curved_by_its_middle_and_straightened(cx: &mut TestAppContext) {
        let (dir, canvas, cx) = open(BOARD, cx);
        let before = layout(&dir);
        click(300., 50., Modifiers::default(), cx);
        drag((300., 50.), (300., 150.), cx);
        let bend = saved(&dir).lines[0].bend.unwrap();
        assert_eq!((bend.along, bend.off), (0.5, 100.0));
        for click_count in [1, 2] {
            cx.simulate_event(MouseDownEvent {
                position: at(300., 150.),
                button: MouseButton::Left,
                click_count,
                ..Default::default()
            });
            cx.simulate_mouse_up(at(300., 150.), MouseButton::Left, Modifiers::default());
        }
        settle(cx);
        assert_eq!(layout(&dir), before);
        keys("secondary-z", cx);
        assert_eq!(saved(&dir).lines[0].bend, Some(bend));
        check(&dir, &canvas, cx);
    }

    #[gpui_kit::test]
    fn an_end_can_go_to_another_card_or_to_the_board(cx: &mut TestAppContext) {
        let (dir, canvas, cx) = open(BOARD, cx);
        click(300., 50., Modifiers::default(), cx);
        drag((400., 50.), (450., 350.), cx);
        assert_eq!(saved(&dir).lines[0].to, card("C.md"));
        keys("secondary-z", cx);
        assert_eq!(saved(&dir).lines[0].to, card("B.md"));
        drag((400., 50.), (300., 220.), cx);
        assert_eq!(saved(&dir).lines[0].to, End::Loose { x: 300.0, y: 220.0 });
        let before = layout(&dir);
        drag((300., 220.), (60., 60.), cx);
        assert_eq!(layout(&dir), before);
        check(&dir, &canvas, cx);
    }

    #[gpui_kit::test]
    fn a_line_is_drawn_from_the_corner_of_a_card(cx: &mut TestAppContext) {
        let (dir, canvas, cx) = open(BOARD, cx);
        let before = layout(&dir);
        let mut pull = |x: f32, y: f32| {
            click(20., 80., Modifiers::default(), cx);
            drag((200., 0.), (x, y), cx);
            check(&dir, &canvas, cx);
            let line = saved(&dir).lines.last().unwrap().clone();
            let is_chosen = chosen(&canvas, cx) == [line.id.clone()];
            (line, is_chosen)
        };
        let (line, is_chosen) = pull(450.0, 350.0);
        assert!(is_chosen && line.arrow == board::Arrow::End);
        assert_eq!((line.from, line.to), (card("A.md"), card("C.md")));
        let (line, is_chosen) = pull(300.0, 250.0);
        assert!(is_chosen);
        assert_eq!(line.to, End::Loose { x: 300.0, y: 250.0 });
        assert!(!pull(100.0, 50.0).1);
        assert_eq!(saved(&dir).lines.len(), 4);
        keys("secondary-z secondary-z", cx);
        assert_eq!(layout(&dir), before);
        keys("secondary-y", cx);
        assert_eq!(saved(&dir).lines.len(), 3);
        check(&dir, &canvas, cx);
    }

    #[gpui_kit::test]
    fn an_end_held_still_is_pinned_to_that_point(cx: &mut TestAppContext) {
        let (dir, canvas, cx) = open(BOARD, cx);
        let (x, y, pinned) = (0.25, 0.5, "C.md".into());
        let pin = End::Pin { card: pinned, x, y };
        for (wait, to) in [(400, card("C.md")), (600, pin)] {
            click(20., 80., Modifiers::default(), cx);
            cx.simulate_mouse_move(at(200., 0.), None, Modifiers::default());
            cx.simulate_mouse_down(at(200., 0.), MouseButton::Left, Modifiers::default());
            cx.simulate_mouse_move(at(450., 350.), MouseButton::Left, Modifiers::default());
            cx.executor().advance_clock(Duration::from_millis(wait));
            cx.run_until_parked();
            cx.simulate_mouse_up(at(450., 350.), MouseButton::Left, Modifiers::default());
            settle(cx);
            assert_eq!(saved(&dir).lines.last().unwrap().to, to);
            check(&dir, &canvas, cx);
        }
    }

    #[gpui_kit::test]
    fn a_label_is_written_hidden_and_removed(cx: &mut TestAppContext) {
        let (dir, canvas, cx) = open(BOARD, cx);
        let label = |cx: &mut VisualTestContext| {
            canvas.update_in(cx, |canvas, window, cx| {
                canvas.edit_line(LineEdit::Label, window, cx)
            });
            settle(cx);
        };
        let read = || {
            let line = saved(&dir).lines.remove(0);
            (line.label, line.hides_label)
        };
        click(300., 50., Modifiers::default(), cx);
        label(cx);
        cx.simulate_input("one");
        keys("shift-enter", cx);
        cx.simulate_input("two");
        assert_eq!(read(), (None, false));
        keys("enter", cx);
        assert_eq!(read(), (Some("one\ntwo".into()), false));
        check(&dir, &canvas, cx);

        label(cx);
        assert_eq!(read(), (Some("one\ntwo".into()), true));
        keys("secondary-z", cx);
        click(700., 600., Modifiers::default(), cx);
        click(300., 50., Modifiers::default(), cx);
        assert!(canvas.read_with(cx, |canvas, _| canvas.labeling.is_none()));
        drag((300., 50.), (300., 90.), cx);
        assert_eq!(saved(&dir).lines[0].bend.unwrap().off, 40.0);
        click(300., 90., Modifiers::default(), cx);
        cx.simulate_input("three");
        settle(cx);
        click(300., 90., Modifiers::default(), cx);
        assert!(canvas.read_with(cx, |canvas, _| canvas.labeling.is_some()));
        keys("escape", cx);
        assert_eq!(read(), (Some("three".into()), false));

        click(300., 90., Modifiers::default(), cx);
        keys("backspace", cx);
        click(700., 600., Modifiers::default(), cx);
        assert_eq!(read(), (None, false));
        check(&dir, &canvas, cx);
    }

    #[gpui_kit::test]
    fn a_line_being_labeled_is_not_replaced_by_the_file(cx: &mut TestAppContext) {
        let (dir, canvas, cx) = open(BOARD, cx);
        click(300., 50., Modifiers::default(), cx);
        canvas.update_in(cx, |canvas, window, cx| {
            canvas.edit_line(LineEdit::Label, window, cx)
        });
        settle(cx);
        cx.simulate_input("Hi");
        let mut theirs = saved(&dir);
        theirs.lines[0].is_dashed = true;
        canvas.update(cx, |canvas, cx| canvas.refresh(theirs, cx));
        let shown = canvas.read_with(cx, |canvas, _| {
            (canvas.lines[0].is_dashed, canvas.is_behind)
        });
        assert_eq!(shown, (false, true));
        keys("enter", cx);
        assert_eq!(saved(&dir).lines[0].label.as_deref(), Some("Hi"));
        assert!(canvas.read_with(cx, |canvas, _| !canvas.is_behind));
    }

    #[gpui_kit::test]
    fn the_line_tool_adds_a_loose_arrow(cx: &mut TestAppContext) {
        let (dir, canvas, cx) = open(BOARD, cx);
        canvas.update_in(cx, |canvas, window, cx| {
            canvas.create(crate::toolbar::Kind::Line, at(300., 250.), window, cx);
        });
        settle(cx);
        let line = saved(&dir).lines.pop().unwrap();
        assert_eq!(line.from, End::Loose { x: 240.0, y: 310.0 });
        assert_eq!(line.to, End::Loose { x: 360.0, y: 190.0 });
        assert_eq!(chosen(&canvas, cx), [line.id]);
        keys("secondary-z", cx);
        assert_eq!(saved(&dir).lines.len(), 2);
        check(&dir, &canvas, cx);
    }

    #[gpui_kit::test]
    fn the_line_of_a_deleted_card_stays_in_place_and_undo_joins_it(cx: &mut TestAppContext) {
        let bent = BOARD.replace(
            r#""extra": 1"#,
            r#""bend": { "along": 0.5, "off": 80 }, "extra": 1"#,
        );
        let (dir, canvas, cx) = open(&bent, cx);
        let before = layout(&dir);
        let path = |cx: &mut VisualTestContext| {
            canvas.read_with(cx, |canvas, _| {
                canvas.path_of(&canvas.lines[0]).unwrap().shown
            })
        };
        let shown = path(cx);
        click(20., 80., Modifiers::default(), cx);
        keys("delete", cx);
        check(&dir, &canvas, cx);
        let line = saved(&dir).lines.remove(0);
        assert!(line.from.is_loose());
        assert_eq!(line.to, card("B.md"));
        let after = path(cx);
        for share in [0.0, 0.3, 0.7, 1.0] {
            let distance = shown.at(share).distance(after.at(share));
            assert!(distance < 1.5, "{share} {distance}");
        }
        keys("secondary-z", cx);
        assert_eq!(layout(&dir)["lines"], before["lines"]);
        check(&dir, &canvas, cx);

        keys("secondary-a delete", cx);
        assert!(saved(&dir).lines.is_empty() && saved(&dir).cards.is_empty());
        keys("secondary-z", cx);
        assert_eq!(saved(&dir).cards.len(), 3);
        assert_eq!(saved(&dir).lines.len(), 2);
        check(&dir, &canvas, cx);
        keys("secondary-y", cx);
        assert!(saved(&dir).lines.is_empty() && saved(&dir).cards.is_empty());
        keys("secondary-z", cx);
        assert_eq!(saved(&dir).lines.len(), 2);
    }

    #[gpui_kit::test]
    fn a_locked_line_is_selected_but_stays_where_it_is(cx: &mut TestAppContext) {
        let locked = BOARD.replace(r#""arrow": "none""#, r#""arrow": "none", "locked": true"#);
        let (dir, canvas, cx) = open(&locked, cx);
        let before = layout(&dir);
        drag((100., 400.), (120., 300.), cx);
        assert_eq!(chosen(&canvas, cx), ["2"]);
        drag((200., 400.), (120., 300.), cx);
        keys("right", cx);
        assert_eq!(layout(&dir), before);
    }

    #[gpui_kit::test]
    fn a_box_and_shift_choose_lines_and_delete_can_be_undone(cx: &mut TestAppContext) {
        let (dir, canvas, cx) = open(BOARD, cx);
        drag((250., 200.), (350., 20.), cx);
        assert_eq!(chosen(&canvas, cx), ["1"]);
        click(100., 400., Modifiers::shift(), cx);
        assert_eq!(chosen(&canvas, cx), ["1", "2"]);
        keys("delete", cx);
        assert!(saved(&dir).lines.is_empty());
        assert!(text(&dir).contains("gone"));
        assert_eq!(saved(&dir).cards.len(), 3);
        keys("secondary-z", cx);
        assert_eq!(saved(&dir).lines.len(), 2);
        assert!(text(&dir).contains(r#""extra": 1"#));
        check(&dir, &canvas, cx);
        click(700., 600., Modifiers::default(), cx);
        assert!(chosen(&canvas, cx).is_empty());
    }

    #[gpui_kit::test]
    fn a_line_changed_by_another_program_shows_up_and_is_not_overwritten(cx: &mut TestAppContext) {
        let (dir, canvas, cx) = open(BOARD, cx);
        click(300., 50., Modifiers::default(), cx);
        drag((300., 50.), (300., 150.), cx);
        let theirs = text(&dir).replace(r#""off": 100"#, r#""off": 30"#);
        fs::write(dir.path().join("board.json"), &theirs).unwrap();
        keys("secondary-z", cx);
        assert_eq!(text(&dir), theirs);
        let notice = canvas.read_with(cx, |canvas, _| canvas.notice()).unwrap();
        assert!(
            notice.contains("Couldn't undo: the line was changed"),
            "{notice}"
        );
        let contents = saved(&dir);
        canvas.update(cx, |canvas, cx| canvas.refresh(contents, cx));
        let off = canvas.read_with(cx, |canvas, _| canvas.lines[0].bend.unwrap().off);
        assert_eq!(off, 30.0);
    }
}

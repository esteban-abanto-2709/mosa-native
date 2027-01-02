mod caption;
mod card;
mod card_menu;
mod clip;
mod columns;
mod comments;
mod convert;
mod copies;
mod create;
mod draw;
mod files;
pub mod geometry;
pub mod grid;
mod guest;
pub mod history;
mod import;
mod layers;
mod lines;
mod link_form;
mod marking;
mod naming;
mod options;
mod pan;
mod player;
mod previews;
pub mod sheet;
mod tags;
mod trash;
mod tray;
mod writing;

use std::collections::{HashMap, HashSet};
use std::mem;
use std::path::{Path, PathBuf};
use std::time::Duration;

use board::{
    Card, Column, ColumnChange, Contents, Error, Height, Image, LineChange, Move, Place, search,
};
use gpui_kit::base::input::Escape;
use gpui_kit::component::ActiveTheme;
use gpui_kit::prelude::*;
use gpui_kit::*;

use self::caption::Captioning;
pub use self::card::count_label;
use self::card::{BOARD_TILE, Leads, Placed, ROW_TILE, arrange};
use self::card_menu::CardMenu;
pub use self::clip::Clip;
use self::columns::{Gap, Layer, Titling, stack};
use self::comments::{Commenting, Reading};
pub use self::copies::CopyList;
pub use self::draw::{Preview, draw_draft};
use self::geometry::{Area, FIT, FRAME, Spot, View, reading_order};
use self::grid::{Grid, snap_spot};
use self::guest::Guest;
pub use self::guest::Untrashed;
use self::history::{Changes, History, Moved, Seat, Step, Way};
use self::lines::{Labeling, LineDrag, Target};
use self::link_form::LinkForm;
pub use self::marking::Marked;
use self::naming::{Dress, Naming};
use self::options::cover_back;
use self::pan::Pan;
use self::player::{Players, Slider};
use self::previews::Previews;
use self::tray::Tray;
use self::writing::Editing;
use crate::images;
use crate::images::{Images, Picture, Want};
use crate::saver::{File, Saver, moved_path};
use crate::tags::TagList;

const WHEEL_LINE: Pixels = px(20.);
const CARET_WIDTH: Pixels = px(2.);
const ZOOM_SPEED: f64 = 0.003;
const CLICK_DISTANCE: f64 = 3.0;
const MIN_WIDTH: f64 = 160.0;
const MIN_IMAGE_WIDTH: f64 = 80.0;
const MIN_HEIGHT: f64 = 64.0;
const SAME_HEIGHT: f64 = 0.01;
const VIEW_MARGIN: f64 = 200.0;
const FRAMES: usize = 5;
const NUDGE: f64 = 5.0;
const BIG_NUDGE: f64 = 20.0;
const DOUBLE_CLICK_WAIT: Duration = Duration::from_millis(250);

pub struct OpenBoard {
    pub path: Vec<String>,
    pub by_shortcut: bool,
}

pub struct FindCard(pub Vec<String>, pub String);

pub struct FollowLink(pub Vec<String>);

pub struct OpenImage(pub String);

pub struct OpenSwatch(pub String);

pub struct OpenTags;

pub struct Commented;

pub struct Released;

pub struct TrashedCard(pub PathBuf);

pub struct Importing(pub bool);

pub struct RenamedBoard {
    pub before: PathBuf,
    pub after: PathBuf,
}

pub struct Crumb {
    pub color: u32,
    pub file: PathBuf,
    pub want: Option<Want>,
}

impl Crumb {
    pub fn draw(&self, images: &Images, size: f64) -> Div {
        let radius = px(3.);
        let picture = match self.want {
            Some(_) => images.picture(&self.file),
            None => Picture::Failed,
        };
        let square = div().flex_none().size(px(size as f32)).rounded(radius);
        match picture {
            Picture::Ready(data) => square.child(images::draw_cover(data, radius)),
            Picture::Loading => square,
            Picture::Failed => square.bg(rgb(self.color)),
        }
    }
}

struct Drag {
    from: Spot,
    pressed_at: Point<Pixels>,
    cursor: Point<Pixels>,
    adds: bool,
    is_moving: bool,
    action: Action,
}

enum Action {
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
struct Grabbed {
    spots: Vec<(usize, Spot)>,
    lifted: HashSet<String>,
    is_from_tray: bool,
    columns: Vec<Column>,
    lines: Vec<board::Line>,
}

enum Pressed {
    Card(usize),
    Column(String),
    Line(String),
}

#[derive(Clone, Copy, PartialEq)]
enum Side {
    Right,
    Bottom,
    Corner,
}

pub struct Canvas {
    root: PathBuf,
    focus: FocusHandle,
    folder: PathBuf,
    titles: Vec<String>,
    cards: Vec<Placed>,
    columns: Vec<Column>,
    column_heights: HashMap<String, f64>,
    is_unsettled: bool,
    gap: Option<Gap>,
    drop_board: Option<String>,
    selected_columns: HashSet<String>,
    titling: Option<Titling>,
    lines: Vec<board::Line>,
    label_areas: HashMap<String, Area>,
    selected_lines: HashSet<String>,
    pointed: Option<Target>,
    hold: Option<Task<()>>,
    labeling: Option<Labeling>,
    view: View,
    grid: Option<Grid>,
    is_clear: bool,
    is_marking: bool,
    bounds: Bounds<Pixels>,
    drag: Option<Drag>,
    pan: Option<Pan>,
    editing: Option<Editing>,
    opening: Option<Task<()>>,
    notice: Option<SharedString>,
    trouble: Option<SharedString>,
    is_behind: bool,
    waits_for_new: bool,
    selected: HashSet<String>,
    naming: Option<Naming>,
    unnamed: Option<String>,
    captioning: Option<Captioning>,
    commenting: Option<Commenting>,
    reading: Option<Reading>,
    link_form: Option<LinkForm>,
    menu: Option<CardMenu>,
    may_name: bool,
    naming_soon: Option<Task<()>>,
    saver: Entity<Saver>,
    images: Entity<Images>,
    tags: Entity<TagList>,
    clip: Entity<Clip>,
    copies: Entity<CopyList>,
    showing_copies: Option<String>,
    previews: Previews,
    players: Players,
    tray: Tray,
    guest: Option<Guest>,
    history: History,
}

impl Canvas {
    pub fn new(
        root: PathBuf,
        folder: PathBuf,
        contents: impl Into<Contents>,
        saver: Entity<Saver>,
        images: Entity<Images>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let Contents {
            cards,
            columns,
            lines,
            titles,
        } = contents.into();
        let is_loose = |card: &&Card| columns.iter().all(|it| !it.cards.contains(&card.name));
        let loose = cards.iter().filter(is_loose);
        let corners = columns.iter().map(|column| (column.x, column.y));
        let corners = corners.chain(loose.filter_map(|card| card.position));
        let view = View::around(corners.map(|(x, y)| Spot { x, y }));
        let cards = arrange(cards, &columns);
        let tray = Tray::new(&cards);
        cx.observe(&saver, |_, _, cx| cx.notify()).detach();
        cx.observe(&images, |_, _, cx| cx.notify()).detach();
        cx.observe_window_activation(window, |_, _, cx| cx.notify())
            .detach();
        Self {
            root,
            focus: cx.focus_handle(),
            folder,
            titles,
            cards,
            columns,
            column_heights: HashMap::new(),
            is_unsettled: true,
            gap: None,
            drop_board: None,
            selected_columns: HashSet::new(),
            titling: None,
            lines,
            label_areas: HashMap::new(),
            selected_lines: HashSet::new(),
            pointed: None,
            hold: None,
            labeling: None,
            view,
            grid: Some(Grid::default()),
            is_clear: false,
            is_marking: false,
            bounds: Bounds::default(),
            drag: None,
            pan: None,
            editing: None,
            opening: None,
            notice: None,
            trouble: None,
            is_behind: false,
            waits_for_new: false,
            selected: HashSet::new(),
            naming: None,
            unnamed: None,
            captioning: None,
            commenting: None,
            reading: None,
            link_form: None,
            menu: None,
            may_name: false,
            naming_soon: None,
            saver,
            images,
            tags: cx.new(|_| TagList::default()),
            clip: cx.new(|_| Clip::default()),
            copies: cx.new(|_| CopyList::default()),
            showing_copies: None,
            previews: Previews::default(),
            players: Players::default(),
            tray,
            guest: None,
            history: History::default(),
        }
    }

    pub fn leave(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.stop_marking(None, cx);
        self.waits_for_new = false;
        self.menu = None;
        self.drop_drag(window, cx);
        self.stop_editing(window, cx);
        self.clear_selection();
    }

    fn clear_selection(&mut self) {
        self.selected.clear();
        self.selected_columns.clear();
        self.selected_lines.clear();
    }

    fn has_only_lines(&self) -> bool {
        self.selected.is_empty() && self.selected_columns.is_empty()
    }

    pub fn focus(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.focus.focus(window, cx);
    }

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

    pub fn can_travel(&self, way: Way) -> bool {
        self.history.can(way)
    }

    pub fn click_travel(&mut self, way: Way, window: &mut Window, cx: &mut Context<Self>) {
        self.drop_drag(window, cx);
        self.stop_editing(window, cx);
        self.focus(window, cx);
        self.travel(way, window, cx);
    }

    pub fn forget(&mut self) {
        self.history.clear();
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

    pub fn is_settled(&self) -> bool {
        !self.is_unsettled && self.previews.is_settled() && self.players.is_settled()
    }

    pub fn hide_grid(&mut self) {
        self.grid = None;
    }

    pub fn hide_background(&mut self) {
        self.is_clear = true;
    }

    pub fn look_from(&mut self, view: View, cx: &mut Context<Self>) {
        self.view = view;
        cx.notify();
    }

    pub fn image(&self, name: &str) -> Option<(PathBuf, Image)> {
        let card = &self.cards[self.index_of(name)?];
        Some((self.folder.join(name), card.image.clone()?))
    }

    pub fn image_background(&self, name: &str, cx: &App) -> Hsla {
        let paper = self
            .index_of(name)
            .and_then(|index| self.cards[index].paper());
        paper.map_or(cx.theme().muted, |paper| paper.color)
    }

    pub fn picture(&self, path: &Path, cx: &App) -> Picture {
        self.images.read(cx).picture(path)
    }

    pub fn next_image(&self, name: &str, step: isize, cx: &App) -> Option<String> {
        let is_image = |index: &usize| {
            let card = &self.cards[*index];
            card.name == name || !card.is_hidden() && self.is_shown(*index, cx)
        };
        let images: Vec<_> = (0..self.cards.len()).filter(is_image).collect();
        let area = |index: &usize| self.cards[*index].drawn_or_guessed_area();
        let areas: Vec<_> = images.iter().map(area).collect();
        let order = reading_order(&areas);
        let mut names = order.iter().map(|at| &self.cards[images[*at]].name);
        let place = names.clone().position(|other| other == name)?;
        names.nth(place.checked_add_signed(step)?).cloned()
    }

    fn is_shown(&self, index: usize, cx: &App) -> bool {
        let card = &self.cards[index];
        let picture = self.picture(&self.folder.join(&card.name), cx);
        card.image.is_some() && !matches!(picture, Picture::Failed)
    }

    fn destination(&self, card: &Placed) -> Option<Vec<String>> {
        match &card.look.as_ref()?.leads {
            Leads::Inside => {
                let mut path = self.path();
                path.push(card.name.clone());
                Some(path)
            }
            Leads::To { path, .. } => Some(path.clone()),
            Leads::Nowhere => None,
        }
    }

    pub fn shows_other_boards(&self) -> bool {
        let is_other = |card: &Placed| card.is_shortcut() || card.is_synced();
        self.cards.iter().any(is_other)
    }

    pub fn title_above(&self, path: &[String]) -> Option<&str> {
        let end = path.len().checked_sub(1)?;
        let title = self.titles.get(end)?;
        self.path().starts_with(path).then_some(title)
    }

    pub fn title_inside(&self, path: &[String]) -> Option<&str> {
        let leads_there = |card: &&Placed| self.destination(card).is_some_and(|to| to == path);
        self.cards.iter().find(leads_there).map(Placed::title)
    }

    pub fn crumb(&self, path: &[String], size: f64, scale: f64) -> Option<Crumb> {
        let leads_there = |card: &&Placed| self.destination(card).is_some_and(|to| to == path);
        let card = self.cards.iter().find(leads_there)?;
        let file = self.folder.join(&card.name);
        Some(Crumb {
            color: card.look.as_ref()?.color,
            want: card.want(file.clone(), size, scale),
            file: card.picture_file(file),
        })
    }

    fn selected_cards(&self) -> impl Iterator<Item = &Placed> + Clone {
        let is_selected = |card: &&Placed| self.selected.contains(&card.name);
        self.cards.iter().filter(is_selected)
    }

    fn settle_down(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.drop_drag(window, cx);
        self.stop_editing(window, cx);
        self.focus(window, cx);
    }

    fn select_only(&mut self, index: usize) {
        self.clear_selection();
        self.selected.insert(self.cards[index].name.clone());
    }

    pub fn warn(&mut self, notice: String, cx: &mut Context<Self>) {
        self.notice = Some(notice.into());
        cx.notify();
    }

    pub fn set_trouble(&mut self, trouble: Option<SharedString>, cx: &mut Context<Self>) {
        if self.trouble != trouble {
            self.trouble = trouble;
            cx.notify();
        }
    }

    fn release(&mut self, cx: &mut Context<Self>) {
        if mem::take(&mut self.is_behind) {
            cx.emit(Released);
        }
    }

    pub fn refresh(&mut self, contents: impl Into<Contents>, cx: &mut Context<Self>) {
        let Contents {
            cards,
            columns,
            lines,
            titles,
        } = contents.into();
        if self.titles != titles {
            self.titles = titles;
            cx.notify();
        }
        let held = self.held(cx);
        let lines = if self.holds_lines() {
            self.lines.clone()
        } else {
            lines
        };
        let columns = if self.holds_columns() {
            self.columns.clone()
        } else {
            columns
        };
        self.is_behind = !held.is_empty() || self.holds_lines() || self.holds_columns();
        let mut cards = arrange(cards, &columns);
        self.follow_file(&cards, cx);
        if held.is_empty() && self.shows(&mut cards, &columns) && self.lines == lines {
            return;
        }
        let names: Vec<_> = self.cards.iter().map(|card| card.name.clone()).collect();
        for (index, old) in mem::take(&mut self.cards).into_iter().enumerate() {
            let place = cards.iter().position(|card| card.name == old.name);
            match place {
                Some(place) if held.contains(&old.name) => cards[place] = old,
                Some(place) => cards[place].drawn_height = old.drawn_height,
                None if held.contains(&old.name) => cards.insert(index.min(cards.len()), old),
                None => {}
            }
        }
        self.cards = cards;
        self.columns = columns;
        self.lines = lines;
        self.follow_cards(&names);
        self.selected
            .retain(|name| self.cards.iter().any(|card| card.name == *name));
        self.selected_columns
            .retain(|id| self.columns.iter().any(|column| column.id == *id));
        self.selected_lines
            .retain(|id| self.lines.iter().any(|line| line.id == *id));
        self.menu.take_if(|_| {
            self.selected.is_empty()
                && self.selected_columns.is_empty()
                && self.selected_lines.is_empty()
        });
        self.forget_lost_comment();
        self.follow_cursor();
        cx.notify();
    }

    fn shows(&self, cards: &mut [Placed], columns: &[Column]) -> bool {
        if cards.len() != self.cards.len() || self.columns != columns {
            return false;
        }
        for (card, shown) in cards.iter_mut().zip(&self.cards) {
            card.drawn_height = shown.drawn_height;
            card.has_copies = shown.has_copies;
        }
        stack(cards, columns, &HashSet::new(), None);
        *cards == *self.cards
    }

    fn held(&self, cx: &App) -> HashSet<String> {
        let mut held: Vec<_> = match self.drag.as_ref().map(|drag| &drag.action) {
            Some(Action::Move { grabbed, .. }) => grabbed.spots.iter().map(|(i, _)| *i).collect(),
            Some(Action::Resize { index, .. }) => vec![*index],
            Some(
                Action::Line(_)
                | Action::ResizeColumn(_)
                | Action::Mark
                | Action::Select { .. }
                | Action::Slide(..),
            )
            | None => Vec::new(),
        };
        if let Some(editing) = &self.editing {
            held.extend(self.cards_of(&self.file(editing.index)));
        }
        held.extend(self.naming.as_ref().map(|naming| naming.index));
        held.extend((0..self.cards.len()).filter(|at| self.is_captioning(&self.cards[*at].name)));
        let saver = self.saver.read(cx);
        held.extend((0..self.cards.len()).filter(|index| saver.is_busy_with(&self.file(*index))));
        held.into_iter()
            .map(|index| self.cards[index].name.clone())
            .collect()
    }

    fn follow_cards(&mut self, names: &[String]) {
        let cards = &self.cards;
        let follow = |index: &mut usize| {
            if let Some(new) = cards.iter().position(|card| card.name == names[*index]) {
                *index = new;
            }
        };
        match self.drag.as_mut().map(|drag| &mut drag.action) {
            Some(Action::Move { pressed, grabbed }) => {
                if let Pressed::Card(index) = pressed {
                    follow(index);
                }
                let spots = grabbed.spots.iter_mut();
                spots.for_each(|(index, _)| follow(index));
            }
            Some(Action::Resize { index, .. }) => follow(index),
            Some(
                Action::Line(_)
                | Action::ResizeColumn(_)
                | Action::Mark
                | Action::Select { .. }
                | Action::Slide(..),
            )
            | None => {}
        }
        if let Some(editing) = &mut self.editing {
            follow(&mut editing.index);
        }
        if let Some(naming) = &mut self.naming {
            follow(&mut naming.index);
        }
    }

    fn index_of(&self, name: &str) -> Option<usize> {
        self.cards.iter().position(|card| card.name == name)
    }

    fn is_occupied(&self) -> bool {
        self.editing.is_some()
            || self.opening.is_some()
            || self.naming.is_some()
            || self.captioning.is_some()
            || self.commenting.is_some()
            || self.labeling.is_some()
            || self.titling.is_some()
            || self.link_form.is_some()
    }

    pub fn folder_moved(&mut self, folder: &Path) {
        let before = mem::replace(&mut self.folder, folder.into());
        self.follow_sources(&before, folder);
        self.titles = board::read_titles(&self.root, &self.path());
    }

    pub fn board_moved(&mut self, before: &Path, after: &Path, cx: &mut Context<Self>) {
        if let Some(editing) = &self.editing {
            let editor = editing.editor.clone();
            editor.update(cx, |editor, _| editor.file_moved(before, after));
        }
        self.follow_sources(before, after);
        for index in 0..self.cards.len() {
            let look = self.cards[index].look.as_ref();
            let Some(Leads::To { folder, .. }) = look.map(|look| &look.leads) else {
                continue;
            };
            if let Some(folder) = moved_path(folder, before, after) {
                let path = self.path_of_board(&folder);
                if let Some(look) = self.cards[index].look.as_mut() {
                    look.leads = Leads::To { path, folder };
                }
            }
        }
        if before.parent() != Some(&*self.folder) {
            return;
        }
        let (from, to) = (file_name(before), file_name(after));
        if after.parent() == before.parent() {
            self.swap_name(&from, &to);
            if let Some(unnamed) = self.unnamed.as_mut().filter(|name| **name == from) {
                unnamed.clone_from(&to);
            }
            let path = self.path();
            for way in [Way::Undo, Way::Redo] {
                self.history.renamed(way, &path, &from, &to);
            }
        } else {
            self.lift(vec![from], &[]);
        }
        cx.notify();
    }

    fn path(&self) -> Vec<String> {
        self.path_of_board(&self.folder)
    }

    fn path_of_board(&self, folder: &Path) -> Vec<String> {
        let inside = folder.strip_prefix(&self.root);
        let names = inside.unwrap_or(folder).iter();
        names
            .map(|name| name.to_string_lossy().into_owned())
            .collect()
    }

    fn file(&self, index: usize) -> File {
        self.file_of(&self.cards[index])
    }

    fn file_of(&self, card: &Placed) -> File {
        card.source.clone().unwrap_or_else(|| File {
            folder: self.folder.clone(),
            name: card.name.clone(),
        })
    }

    fn cards_of(&self, file: &File) -> Vec<usize> {
        let cards = self.cards.iter().enumerate();
        cards
            .filter(|(_, card)| self.file_of(card) == *file)
            .map(|(index, _)| index)
            .collect()
    }

    pub fn catch_up(&mut self, cx: &mut Context<Self>) {
        let saver = self.saver.clone();
        for index in 0..self.cards.len() {
            let latest = saver.read(cx).latest_text(&self.file(index));
            if let Some(text) = latest.filter(|text| **text != self.cards[index].text) {
                self.cards[index].set_text(text.clone());
                cx.notify();
            }
        }
    }

    fn follow_sources(&mut self, before: &Path, after: &Path) {
        for file in self.cards.iter_mut().filter_map(|it| it.source.as_mut()) {
            file.follow(before, after);
        }
    }

    fn on_canvas(&self, position: Point<Pixels>) -> Spot {
        Spot {
            x: (position.x - self.bounds.origin.x).into(),
            y: (position.y - self.bounds.origin.y).into(),
        }
    }

    fn scroll(&mut self, event: &ScrollEvent, _: &mut Window, cx: &mut Context<Self>) {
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

    fn press(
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
                None => self.warn("This board no longer exists.".into(), cx),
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

    fn press_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Keystroke { modifiers, key, .. } = &event.keystroke;
        if self.is_occupied() || self.menu.is_some() {
            return;
        }
        if self.is_marking {
            if key == "escape" {
                self.stop_marking(None, cx);
            }
            return;
        }
        let secondary = Modifiers::secondary_key(cx);
        let shifted = Modifiers {
            shift: true,
            ..secondary
        };
        match key.as_str() {
            "a" if *modifiers == secondary => {
                let shown = self.cards.iter().filter(|card| !card.is_hidden());
                self.selected = shown.map(|card| card.name.clone()).collect();
                let columns = self.columns.iter();
                self.selected_columns = columns.map(|column| column.id.clone()).collect();
                self.selected_lines = self.shown_lines().map(|line| line.id.clone()).collect();
                cx.notify();
            }
            "c" if *modifiers == secondary => self.copy(false, window, cx),
            "x" if *modifiers == secondary => self.copy(true, window, cx),
            "d" if *modifiers == secondary => self.duplicate(window, cx),
            "v" if *modifiers == secondary => self.paste(window, cx),
            "z" if *modifiers == secondary => self.travel(Way::Undo, window, cx),
            "z" if *modifiers == shifted => self.travel(Way::Redo, window, cx),
            "y" if *modifiers == secondary => self.travel(Way::Redo, window, cx),
            "0" if *modifiers == secondary => self.zoom_to(1.0, cx),
            "1" if *modifiers == Modifiers::shift() => self.scale_to_fit(cx),
            "!" if !modifiers.modified() => self.scale_to_fit(cx),
            _ => {}
        }
        let is_shifted = *modifiers == Modifiers::shift();
        if modifiers.modified() && !is_shifted {
            return;
        }
        let step = if is_shifted { BIG_NUDGE } else { NUDGE };
        match key.as_str() {
            "left" => self.nudge(-step, 0.0, window, cx),
            "right" => self.nudge(step, 0.0, window, cx),
            "up" => self.nudge(0.0, -step, window, cx),
            "down" => self.nudge(0.0, step, window, cx),
            _ if is_shifted => {}
            "delete" | "backspace" => self.trash_selected(window, cx),
            "escape" => {
                let is_idle = self.has_only_lines() && self.selected_lines.is_empty();
                self.tray.is_open &= !is_idle || self.drag.is_some();
                self.drop_drag(window, cx);
                self.showing_copies = None;
                self.clear_selection();
                self.cancel_cut(cx);
                cx.notify();
            }
            _ => {}
        }
    }

    fn nudge(&mut self, dx: f64, dy: f64, window: &mut Window, cx: &mut Context<Self>) {
        if self.drag.is_some() {
            return;
        }
        let grabbed = self.grabbed();
        self.move_all(&grabbed, dx, dy);
        self.save_all(grabbed, window, cx);
        cx.notify();
    }

    fn travel(&mut self, way: Way, window: &mut Window, cx: &mut Context<Self>) {
        if self.drag.is_some() || self.is_occupied() {
            return;
        }
        self.waits_for_new = false;
        let Some(step) = self.history.take(way) else {
            return;
        };
        self.notice = None;
        match step {
            Step::Move(changes) => self.put_back(changes, Some(way), window, cx),
            Step::Rename { from, to } if self.is_own_note(&from) => {
                let folder = self.folder.clone();
                self.send_title(File { folder, name: from }, to, Some(way), window, cx);
            }
            Step::RenameElsewhere { file, to } => {
                self.send_title(file, to, Some(way), window, cx);
            }
            Step::Rename { .. } => {}
            Step::Retitle { name, to, look } => {
                let typed = to.title.clone().or_else(|| to.folder.clone());
                let typed = typed.unwrap_or_default();
                self.send_name(name, typed, Dress::Back(to, look), Some(way), window, cx);
            }
            Step::Swatch(dyed) => self.dye(dyed, Some(way), window, cx),
            Step::Cover(covered) => {
                self.cover(|it| Ok(cover_back(it, covered)), Some(way), window, cx)
            }
            Step::Tag(change) => self.edit_tag(change, Some(way), window, cx),
            Step::Trash(doomed) if self.has_conflict(&doomed.cards, cx) => {
                self.history.keep(way, Step::Trash(doomed));
            }
            Step::Carry(carried) => self.carry_back(carried, way, window, cx),
            Step::Convert { id, icon, color } => {
                self.convert_column(id, Some((icon, color)), Some(way), window, cx);
            }
            Step::Revert(converted) => self.revert_column(converted, way, window, cx),
            Step::Land(landing) => self.land(landing, Some(way), window, cx),
            Step::Return(dropped) => self.return_guest(dropped, way, window, cx),
            Step::Trash(doomed) => self.trash(doomed, Some(way), window, cx),
            Step::Restore(gone, changes) => self.bring_back(gone, changes, way, window, cx),
        }
        cx.notify();
    }

    fn finish(
        &mut self,
        way: Option<Way>,
        step: Option<Step>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.history.finish(way, step);
        if self.cards.iter().any(Placed::is_synced) {
            cx.emit(Released);
        }
        while let Some(way) = self.history.next() {
            self.travel(way, window, cx);
        }
        cx.notify();
    }

    fn put_back(
        &mut self,
        changes: Changes,
        way: Option<Way>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        cx.notify();
        if changes.is_empty() {
            return;
        }
        for Moved { name, from, to } in &changes.cards {
            if let Some(index) = self.index_of(name) {
                self.seat(index, from, to);
            }
        }
        for ColumnChange { from, to } in &changes.columns {
            self.show_column(from.as_ref(), to.as_ref());
        }
        for LineChange { from, to } in &changes.lines {
            self.show_line(from.as_ref(), to.as_ref());
        }
        if let Some(order) = &changes.order {
            self.show_order(&order.to);
        }
        self.stack_cards();
        let shifts = changes.cards.iter().map(Moved::shift);
        let shifts: Vec<_> = shifts.filter(|shift| shift.from != shift.to).collect();
        let (folder, this) = (self.folder.clone(), cx.weak_entity());
        let (root, path) = (self.root.clone(), self.path());
        let (columns, lines) = (changes.columns.clone(), changes.lines.clone());
        let order = changes.order.clone();
        let work = move || match order {
            Some(order) => board::restack(&folder, &order, &columns),
            None => board::change_board(&root, &path, &shifts, &columns, &lines),
        };
        let done = move |result: Result<(), Error>, window: &mut Window, cx: &mut App| {
            let _ = this.update(cx, |this, cx| {
                let step = match result {
                    Ok(()) => {
                        if changes.has_comments() {
                            cx.emit(Commented);
                        }
                        Some(Step::Move(changes.back()))
                    }
                    Err(error) => {
                        this.refuse(&changes.cards);
                        this.refuse_columns(&changes.columns);
                        this.refuse_lines(&changes.lines);
                        if let Some(order) = &changes.order {
                            this.refuse_order(order);
                        }
                        let verb = match way {
                            Some(Way::Undo) => "undo",
                            Some(Way::Redo) => "redo",
                            None if changes.order.is_some() => "change the layers",
                            None if !changes.cards.is_empty() => "change the card",
                            None if !changes.columns.is_empty() => "change the column",
                            None => "change the line",
                        };
                        this.warn(format!("Couldn't {verb}: {error}"), cx);
                        None
                    }
                };
                this.finish(way, step, window, cx);
            });
        };
        self.history.start();
        self.saver
            .update(cx, |saver, cx| saver.run(work, done, window, cx));
    }

    fn refuse(&mut self, moved: &[Moved]) {
        for Moved { name, from, to } in moved {
            let index = self.index_of(name);
            if let Some(index) = index.filter(|index| self.cards[*index].seat() == *to) {
                self.seat(index, to, from);
            }
        }
    }

    fn seat(&mut self, index: usize, from: &Seat, to: &Seat) {
        self.cards[index].sit(to);
        if !to.place.wears(&from.place) {
            self.share_look(index);
        }
    }

    fn share_look(&mut self, index: usize) {
        let place = self.cards[index].place.clone();
        for other in self.cards_of(&self.file(index)) {
            if other != index {
                self.cards[other].wear(&place);
            }
        }
    }

    fn resize(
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

    fn grabbed(&self) -> Grabbed {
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

    fn escape(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.naming.take().is_some() {
            self.unnamed = None;
        }
        self.titling = None;
        self.stop_editing(window, cx);
        self.focus(window, cx);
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

    fn press_side(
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

    fn start_drag(&mut self, event: &MouseDownEvent, action: Action) {
        self.drag = Some(Drag {
            from: self.view.to_canvas(self.on_canvas(event.position)),
            pressed_at: event.position,
            is_moving: false,
            cursor: event.position,
            adds: adds_to_selection(event),
            action,
        });
    }

    fn press_empty(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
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

    fn follow_cursor(&mut self) {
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

    fn drop_drag(&mut self, window: &mut Window, cx: &mut Context<Self>) {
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

    fn move_all(&mut self, grabbed: &Grabbed, dx: f64, dy: f64) {
        for (index, spot) in &grabbed.spots {
            self.cards[*index].spot = spot.moved(dx, dy);
        }
        self.move_columns(&grabbed.columns, dx, dy);
        self.move_lines(&grabbed.lines, dx, dy);
    }

    fn save_all(&mut self, grabbed: Grabbed, window: &mut Window, cx: &mut Context<Self>) {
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

    fn listen_to_mouse(this: &Entity<Self>, over: Hitbox, window: &mut Window) {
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

    fn is_in_view(&self, index: usize) -> bool {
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

    fn is_near(&self, area: &Area) -> bool {
        let Size { width, height } = self.bounds.size;
        let view = Area {
            x: self.view.corner.x - VIEW_MARGIN,
            y: self.view.corner.y - VIEW_MARGIN,
            w: f64::from(width) / self.view.zoom + 2.0 * VIEW_MARGIN,
            h: f64::from(height) / self.view.zoom + 2.0 * VIEW_MARGIN,
        };
        view.overlaps(area)
    }

    fn wanted_images(&self, scale: f64, cx: &App) -> Vec<Want> {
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

    fn measured(&mut self, bounds: Bounds<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        if self.bounds != bounds {
            self.bounds = bounds;
            cx.on_next_frame(window, |_, _, cx| cx.notify());
        }
    }
}

fn file_name(file: &Path) -> String {
    let name = file.file_name().unwrap_or(file.as_os_str());
    name.to_string_lossy().into_owned()
}

fn adds_to_selection(event: &MouseDownEvent) -> bool {
    let Modifiers {
        shift,
        control,
        platform,
        ..
    } = event.modifiers;
    shift || control || platform
}

impl EventEmitter<OpenBoard> for Canvas {}
impl EventEmitter<FindCard> for Canvas {}
impl EventEmitter<FollowLink> for Canvas {}
impl EventEmitter<OpenImage> for Canvas {}
impl EventEmitter<OpenSwatch> for Canvas {}
impl EventEmitter<OpenTags> for Canvas {}
impl EventEmitter<Commented> for Canvas {}
impl EventEmitter<Released> for Canvas {}
impl EventEmitter<RenamedBoard> for Canvas {}
impl EventEmitter<TrashedCard> for Canvas {}
impl EventEmitter<Importing> for Canvas {}

impl Render for Canvas {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.stack_cards();
        self.tray.is_aimed = self.is_over_tray();
        self.tray.area = Bounds::default();
        self.check_links(cx);
        self.read_tracks(cx);
        self.mark_copies(cx);
        let plays = window.is_window_active();
        let wants = self.wanted_images(window.scale_factor().into(), cx);
        self.images
            .update(cx, |images, cx| images.show(wants, plays, cx));
        let (this, listening) = (cx.entity(), cx.entity());
        let edited = self.editing.as_ref().filter(|it| it.title.is_none());
        let edited = edited.map(|editing| editing.index);
        let edited = edited.filter(|index| !self.cards[*index].is_hidden());
        let is_drawn = |layer: &Layer| match layer {
            Layer::Card(index) => Some(*index) != edited && self.is_in_view(*index),
            Layer::Column(_) => true,
        };
        let layers = self.layers().into_iter().filter(is_drawn);
        let layers = layers.chain(edited.map(Layer::Card));
        let mut layers: Vec<_> = layers.collect();
        let mut over_edge = Vec::new();
        if self.is_dragging_outside() {
            let dragged = self.dragged_cards();
            let is_dragged =
                |layer: &mut Layer| matches!(layer, Layer::Card(index) if dragged.contains(index));
            over_edge.extend(layers.extract_if(.., is_dragged));
        }
        let over_edge = over_edge.into_iter().filter_map(|layer| match layer {
            Layer::Card(index) => Some(self.render_card(index, cx)),
            Layer::Column(_) => None,
        });
        let board = div()
            .id("canvas")
            .size_full()
            .relative()
            .overflow_hidden()
            .when(!self.is_clear, |board| board.bg(cx.theme().muted))
            .text_color(cx.theme().foreground)
            .on_scroll(cx.listener(Self::scroll))
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::press_key))
            .on_action(cx.listener(|this, _: &Escape, window, cx| this.escape(window, cx)))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::press_empty))
            .on_mouse_down(MouseButton::Middle, cx.listener(Self::press_pan))
            .on_mouse_down(MouseButton::Right, cx.listener(Self::press_pan))
            .on_drop(cx.listener(|this, files: &ExternalPaths, window, cx| {
                this.add_files(files.paths().to_vec(), window.mouse_position(), window, cx);
            }))
            .child(
                canvas(
                    move |bounds, window, cx| {
                        this.update(cx, |this, cx| this.measured(bounds, window, cx));
                        window.insert_hitbox(bounds, HitboxBehavior::Normal)
                    },
                    move |bounds, over, window, cx| {
                        listening.update(cx, |this, cx| {
                            let view = this.view;
                            if let Some(grid) = &mut this.grid {
                                grid.paint(bounds, view, window, cx);
                            }
                            if this.is_panning() || this.is_dragging_guest() {
                                window.set_window_cursor_style(CursorStyle::ClosedHand);
                            }
                        });
                        Self::listen_to_mouse(&listening, over, window);
                    },
                )
                .absolute()
                .size_full(),
            )
            .children(layers.into_iter().filter_map(|layer| match layer {
                Layer::Card(index) => Some(self.render_card(index, cx).into_any_element()),
                Layer::Column(index) => self.render_column(index, cx),
            }))
            .child(self.render_lines(cx))
            .children(self.render_link_form(cx))
            .children(self.render_tray_hint(cx))
            .children(self.render_tray_button(cx))
            .children(self.render_marking(cx))
            .children(self.render_box(cx))
            .children((!self.has_sheet()).then(|| self.render_messages(cx)));
        div()
            .size_full()
            .relative()
            .flex()
            .child(div().flex_1().min_w_0().h_full().child(board))
            .children(self.render_tray(cx))
            .children(over_edge)
            .children(self.render_menu(window))
    }
}

#[cfg(test)]
mod tests;

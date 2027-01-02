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
mod keys;
mod layers;
mod lines;
mod link_form;
mod marking;
mod mouse;
mod naming;
mod options;
mod pan;
mod player;
mod previews;
mod refresh;
pub mod sheet;
mod tags;
mod trash;
mod tray;
mod undo;
mod view;
mod writing;

use std::collections::{HashMap, HashSet};
use std::mem;
use std::path::{Path, PathBuf};
use std::time::Duration;

use board::{Card, Column, Contents, Image};
use gpui_kit::base::input::Escape;
use gpui_kit::component::ActiveTheme;
use gpui_kit::prelude::*;
use gpui_kit::*;

use self::caption::Captioning;
pub use self::card::count_label;
use self::card::{Leads, Placed, arrange};
use self::card_menu::CardMenu;
pub use self::clip::Clip;
use self::columns::{Gap, Layer, Titling};
use self::comments::{Commenting, Reading};
pub use self::copies::CopyList;
pub use self::draw::{Preview, draw_draft};
use self::geometry::{Area, Spot, View, reading_order};
use self::grid::Grid;
use self::guest::Guest;
pub use self::guest::Untrashed;
use self::history::History;
use self::lines::{Labeling, Target};
use self::link_form::LinkForm;
pub use self::marking::Marked;
use self::mouse::Drag;
use self::naming::Naming;
use self::pan::Pan;
use self::player::Players;
use self::previews::Previews;
use self::tray::Tray;
use self::writing::Editing;
use crate::i18n::{Chosen, tr};
use crate::images::{self, Images, Picture, Want};
use crate::saver::{File, Saver};
use crate::tags::TagList;

const CARET_WIDTH: Pixels = px(2.);
const CLICK_DISTANCE: f64 = 3.0;
const MIN_WIDTH: f64 = 160.0;
const MIN_IMAGE_WIDTH: f64 = 80.0;
const MIN_HEIGHT: f64 = 64.0;
const SAME_HEIGHT: f64 = 0.01;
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
        cx.observe_global::<Chosen>(|this, _| {
            for card in this.cards.iter_mut().filter(|card| card.is_lost) {
                card.set_text(tr!("card-note-not-found").into());
            }
        })
        .detach();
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

    pub fn is_settled(&self) -> bool {
        !self.is_unsettled && self.previews.is_settled() && self.players.is_settled()
    }

    pub fn hide_grid(&mut self) {
        self.grid = None;
    }

    pub fn hide_background(&mut self) {
        self.is_clear = true;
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

    pub fn warn(&mut self, notice: impl Into<SharedString>, cx: &mut Context<Self>) {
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

    fn index_of(&self, name: &str) -> Option<usize> {
        self.cards.iter().position(|card| card.name == name)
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

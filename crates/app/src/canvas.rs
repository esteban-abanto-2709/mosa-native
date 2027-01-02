mod caption;
mod card_menu;
mod clip;
mod columns;
mod comments;
mod convert;
mod copies;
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
mod pan;
mod player;
mod previews;
pub mod sheet;
mod tags;
mod tray;

use std::collections::{HashMap, HashSet};
use std::mem;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use board::{
    Board, Card, Column, ColumnChange, Content, Contents, Cover, CoverFile, Edit, Error, Height,
    Image, LineChange, Link, Move, Original, Place, Removed, Restored, Retitled, Shift, Shortcut,
    Style, Titled, search,
};
use gpui_kit::base::input::Escape;
use gpui_kit::component::ActiveTheme;
use gpui_kit::component::button::Button;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::prelude::*;
use gpui_kit::*;

use self::caption::{Captioning, draw_caption};
use self::card_menu::CardMenu;
pub use self::clip::Clip;
use self::clip::{FADED, Mark};
use self::columns::{Gap, Layer, Slot, Titling, stack};
use self::comments::{Commenting, Reading};
pub use self::copies::CopyList;
use self::files::{FILE_HEIGHT, draw_file, draw_link, guessed_link_height, paper_box};
use self::geometry::{Area, FIT, FRAME, Spot, View, reading_order};
use self::grid::{Grid, snap_spot};
use self::guest::Guest;
pub use self::guest::Untrashed;
use self::history::{Changes, Covered, Doomed, Dyed, Gone, History, Moved, Seat, Step, Way};
use self::lines::{Labeling, LineDrag, Target};
use self::link_form::LinkForm;
pub use self::marking::Marked;
use self::pan::{Pan, keep_presses};
use self::player::{Players, Slider};
use self::previews::Previews;
use self::sheet::{Title, document_name, new_name};
use self::tray::Tray;
use crate::boards::HOME;
use crate::boards::{describe_left, is_missing};
use crate::icons::{self, Glyph};
use crate::images::{self, Images, Picture, Want};
use crate::note::editor::{Editor, Follow, copied_note};
use crate::note::{HEADING_SIZE, LINE_HEIGHT, Page, PageView, Print, TEXT_SIZE};
use crate::saver::{File, Saver, moved_path};
use crate::tags::TagList;
use crate::theme::{self, HEADING_FONT, Paper, ink_on, palette};
use crate::toolbar::format_bar::TextEdit;
use crate::toolbar::icon_picker::Choice;
use crate::toolbar::{CardAction, CardTools, Kind};
use import::is_zip;

const CARD_WIDTH: f64 = 300.0;
const BOARD_WIDTH: f64 = 144.0;
const BOARD_HEIGHT: f64 = 124.0;
const BOARD_TILE: f64 = 72.0;
const PAGE_WIDTH: f64 = 56.0;
const PAGE_MARGIN: f64 = 8.0;
const ROW_HEIGHT: f64 = 92.0;
const ROW_TILE: f64 = 60.0;
const BOARD_NAME_SIZE: f64 = 15.0;
const NOTE_DROP_OFFSET: (f64, f64) = (150.0, 30.0);
const BOARD_DROP_OFFSET: (f64, f64) = (72.0, 40.0);
const SWATCH_DROP_OFFSET: (f64, f64) = (72.0, 70.0);
const HEADING_DROP_OFFSET: (f64, f64) = (200.0, 20.0);
const HEADING_WIDTH: f64 = 400.0;
const FILE_DROP_OFFSET: (f64, f64) = (150.0, 40.0);
const LINK_DROP_TOP: f64 = 24.0;
const FILE_STEP: f64 = 320.0;
const HEADING_PADDING: (f64, f64) = (2.0, 4.0);
const SWATCH_WIDTH: f64 = 144.0;
const SWATCH_COLOR: f64 = 112.0;
const SWATCH_NAME: f64 = 32.0;
const PREVIEW_WIDTH: f64 = 200.0;
const PADDING: f64 = 12.0;
const BORDER: Pixels = px(1.);
const LETTER_WIDTH: f64 = 7.0;
const WHEEL_LINE: Pixels = px(20.);
const CARET_WIDTH: Pixels = px(2.);
const CARET_MARGIN: Pixels = px(24.);
const ZOOM_SPEED: f64 = 0.003;
const SELECTION_WIDTH: Pixels = px(2.);
const CLICK_DISTANCE: f64 = 3.0;
const MIN_WIDTH: f64 = 160.0;
const MIN_IMAGE_WIDTH: f64 = 80.0;
const MIN_HEIGHT: f64 = 64.0;
const EDGE: Pixels = px(6.);
const GRIP_SIZE: f64 = 14.0;
const MIN_GRIP: Pixels = px(10.);
const GRIP: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 12 12" fill="none" stroke="#000" stroke-width="1.2" stroke-linecap="round"><path d="M11 3 3 11M11 7 7 11"/></svg>"##;
const ARROW: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#000" stroke-width="3" stroke-linecap="round" stroke-linejoin="round"><path d="M7 7h10v10M7 17 17 7"/></svg>"##;
const LINE_HALF: f64 = 60.0;
const LINE_DRAFT: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 120 120"><path d="M0 120 114 6" stroke="#000" stroke-width="2"/><path d="M120 0 116 11 109 4z"/></svg>"##;
const PAGE_SHADOW: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="-8 -8 72 88"><filter id="soft" x="-20%" y="-20%" width="140%" height="140%"><feGaussianBlur stdDeviation="2"/></filter><path d="M0 1h40l16 16v56H0z" filter="url(#soft)"/></svg>"##;
const PAGE_SHEET: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="-8 -8 72 88"><path d="M0 0h40l16 16v56H0z"/></svg>"##;
const PAGE_EDGE: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="-8 -8 72 88"><path d="M0 0h40l16 16v56H0z" fill="none" stroke="#000" stroke-width="2"/></svg>"##;
const PAGE_FOLD: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="-8 -8 72 88"><path d="M40 0v16h16z"/></svg>"##;
const PAGE_MARKS: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="-8 -8 72 88"><path d="M13 33v-3h12v3M19 30v13M16.5 43h5M31 32h12M31 40h12M13 51h30" fill="none" stroke="#000" stroke-width="2.4"/></svg>"##;
const SHORTCUT_OFFSET: (f64, f64) = (60.0, 50.0);
const SYNCED_OFFSET: f64 = 20.0;
const SAME_HEIGHT: f64 = 0.01;
const VIEW_MARGIN: f64 = 200.0;
const FRAMES: usize = 5;
const NUDGE: f64 = 5.0;
const BIG_NUDGE: f64 = 20.0;
const AIM_GAP: f64 = 6.0;
const AIM_RADIUS: f64 = 14.0;
const DOUBLE_CLICK_WAIT: Duration = Duration::from_millis(250);

#[derive(PartialEq)]
struct Placed {
    name: String,
    text: String,
    page: Arc<Page>,
    is_note: bool,
    look: Option<BoardLook>,
    image: Option<Image>,
    link: Option<Link>,
    file: Option<board::File>,
    source: Option<File>,
    is_renaming: bool,
    is_lost: bool,
    has_copies: bool,
    spot: Spot,
    width: f64,
    height: Option<f64>,
    drawn_height: f64,
    place: Place,
    slot: Option<Slot>,
}

#[derive(PartialEq)]
struct BoardLook {
    count: SharedString,
    glyph: Glyph,
    color: u32,
    cover: Option<Cover>,
    leads: Leads,
}

#[derive(PartialEq)]
enum Leads {
    Inside,
    To { path: Vec<String>, folder: PathBuf },
    Nowhere,
}

impl BoardLook {
    fn new(board: Board, color: Option<u32>, leads: Leads) -> Self {
        Self {
            count: count_label(board.boards, board.cards, 0).into(),
            glyph: Glyph::new(board.icon.as_deref()),
            color: color.unwrap_or(theme::BOARD),
            cover: board.cover,
            leads,
        }
    }

    fn of_shortcut(original: Option<Original>) -> Self {
        let Some(original) = original else {
            return Self {
                count: "Board not found".into(),
                ..Self::new(Board::default(), None, Leads::Nowhere)
            };
        };
        let Original {
            path,
            folder,
            color,
            board,
        } = original;
        Self::new(board, color, Leads::To { path, folder })
    }
}

impl Placed {
    fn new(card: Card) -> Self {
        let place = Place::of(&card);
        let (mut look, mut image, mut link, mut file) = (None, None, None, None);
        let mut source = None;
        let is_lost = matches!(card.content, Content::Synced(None));
        let clean = |text: String| {
            let text = text.trim_start_matches('\u{feff}');
            (text.replace("\r\n", "\n"), true)
        };
        let (text, is_note) = match card.content {
            Content::Note(text) => clean(text),
            Content::Synced(Some(note)) => {
                let (folder, name) = (note.folder, note.name);
                source = Some(File { folder, name });
                clean(note.text)
            }
            Content::Synced(None) => ("Note not found".into(), false),
            Content::Board(board) => {
                let title = board.title.clone();
                look = Some(BoardLook::new(board, card.color, Leads::Inside));
                (title.unwrap_or_else(|| card.name.clone()), false)
            }
            Content::Shortcut(Shortcut { name, original }) => {
                look = Some(BoardLook::of_shortcut(original));
                (name, false)
            }
            Content::Image(read) => {
                image = Some(read);
                (card.name.clone(), false)
            }
            Content::Link(read) => {
                link = Some(read);
                (card.name.clone(), false)
            }
            Content::File(read) => {
                file = Some(read);
                (card.name.clone(), false)
            }
        };
        let (x, y) = card.position.unwrap_or_default();
        let mut placed = Self {
            name: card.name,
            text: String::new(),
            page: Arc::new(Page::new("")),
            is_note,
            look,
            image,
            link,
            file,
            source,
            is_renaming: false,
            is_lost,
            has_copies: false,
            spot: Spot { x, y },
            width: 0.0,
            height: None,
            drawn_height: 0.0,
            place,
            slot: None,
        };
        placed.fit();
        placed.set_text(text);
        placed
    }

    fn set_text(&mut self, text: String) {
        if self.is_note {
            self.page = Arc::new(Page::new(text.trim_end()));
        }
        self.text = text;
    }

    fn seat(&self) -> Seat {
        Seat {
            spot: self.spot,
            place: self.place.clone(),
        }
    }

    fn sit(&mut self, seat: &Seat) {
        self.spot = seat.spot;
        self.place = seat.place.clone();
        if let Some(image) = &mut self.image {
            image.edit = seat.place.edit;
            image.title = seat.place.title.clone();
        }
        if let Some(look) = &mut self.look
            && look.leads == Leads::Inside
        {
            look.glyph = Glyph::new(self.place.icon.as_deref());
            look.color = self.place.color.unwrap_or(theme::BOARD);
        }
        self.fit();
    }

    fn wear(&mut self, place: &Place) {
        self.place.wear(place);
        self.fit();
    }

    fn is_synced(&self) -> bool {
        self.is_lost || self.source.is_some()
    }

    fn takes_tags(&self) -> bool {
        self.source.is_some() || board::takes_tags(&self.name)
    }

    fn set_slot(&mut self, slot: Option<Slot>) {
        if self.slot != slot {
            self.slot = slot;
            self.fit();
        }
    }

    fn is_hidden(&self) -> bool {
        self.slot.is_some_and(|slot| slot.is_hidden)
    }

    fn fit(&mut self) {
        if let Some(slot) = self.slot {
            let height = self.is_compact().then_some(ROW_HEIGHT);
            (self.width, self.height) = (slot.width, height);
            return;
        }
        let usual_width = if self.is_audio() {
            player::WIDTH
        } else {
            CARD_WIDTH
        };
        let own_width = self.place.width.unwrap_or(usual_width);
        (self.width, self.height) = match self.style() {
            _ if self.is_compact() => (BOARD_WIDTH, Some(BOARD_HEIGHT)),
            Some(Style::Swatch) => (SWATCH_WIDTH, None),
            Some(Style::Heading) => (own_width, None),
            _ => (
                own_width,
                self.place
                    .height
                    .filter(|_| self.is_note || self.link.is_some()),
            ),
        };
    }

    fn picture_file(&self, file: PathBuf) -> PathBuf {
        let Some(look) = &self.look else {
            return file;
        };
        let folder = match &look.leads {
            Leads::To { folder, .. } => folder.clone(),
            Leads::Inside | Leads::Nowhere => file,
        };
        match &look.cover {
            Some(cover) => folder.join(&cover.file),
            None => folder,
        }
    }

    fn want(&self, file: PathBuf, tile: f64, scale: f64) -> Option<Want> {
        let path = self.picture_file(file);
        let Some(look) = &self.look else {
            return Some(Want::new(path, self.image.as_ref()?, self.width * scale));
        };
        let image = look.cover.as_ref()?.image.as_ref()?;
        let width = tile * (image.width / image.height).max(1.0);
        Some(Want::new(path, image, width * scale))
    }

    fn style(&self) -> Option<Style> {
        self.place.style.filter(|_| self.is_note)
    }

    fn is_heading(&self) -> bool {
        self.style() == Some(Style::Heading)
    }

    fn is_swatch(&self) -> bool {
        self.style() == Some(Style::Swatch)
    }

    fn is_document(&self) -> bool {
        self.style() == Some(Style::Document)
    }

    fn tile(&self) -> Option<f64> {
        let page = self.is_document().then_some(PAGE_WIDTH);
        page.or(self.look.as_ref().map(|_| BOARD_TILE))
    }

    fn is_compact(&self) -> bool {
        self.tile().is_some()
    }

    fn shows_text(&self) -> bool {
        self.is_note && !self.is_swatch() && !self.is_document()
    }

    fn title(&self) -> &str {
        if self.is_document() {
            let source = self.source.as_ref();
            return document_name(source.map_or(&self.name, |it| &it.name));
        }
        &self.text
    }

    fn detail(&self) -> SharedString {
        if let Some(look) = &self.look {
            return look.count.clone();
        }
        plural(self.page.words(), "word").into()
    }

    fn is_board(&self) -> bool {
        { self.look.as_ref() }.is_some_and(|look| look.leads == Leads::Inside)
    }

    fn is_shortcut(&self) -> bool {
        self.look.is_some() && !self.is_board()
    }

    fn takes_color(&self) -> bool {
        !self.is_heading() && !self.is_swatch() && !self.is_shortcut() && !self.is_lost
    }

    fn is_audio(&self) -> bool {
        self.file.is_some() && board::is_audio(&self.name)
    }

    fn paper(&self) -> Option<Paper> {
        let color = self.place.color.filter(|_| self.takes_color());
        color.map(Paper::new)
    }

    fn print(&self) -> Print {
        Print {
            paper: self.paper(),
            is_heading: self.is_heading(),
            is_document: false,
        }
    }

    fn text_height(&self) -> Option<f64> {
        let height = self.height? - 2.0 * PADDING;
        Some(height.max(LINE_HEIGHT))
    }

    fn drawn_area(&self) -> Area {
        Area {
            x: self.spot.x,
            y: self.spot.y,
            w: self.width,
            h: self.drawn_height,
        }
    }

    fn drawn_or_guessed_area(&self) -> Area {
        if self.drawn_height == 0.0 {
            self.guessed_area()
        } else {
            self.drawn_area()
        }
    }

    fn guessed_height(&self) -> f64 {
        if self.is_swatch() {
            return SWATCH_COLOR + SWATCH_NAME;
        }
        if self.is_audio() {
            return player::HEIGHT;
        }
        if self.file.is_some() {
            return FILE_HEIGHT;
        }
        let (text_size, line_height) = self.print().size();
        let letters = |side: f64, text_size: f64| {
            let letter = LETTER_WIDTH * text_size / TEXT_SIZE;
            ((self.width - 2.0 * side) / letter).max(1.0)
        };
        let rows = |text: &str, side: f64, text_size: f64| {
            let letters = letters(side, text_size);
            let lines = text.trim_end().lines();
            let rows = lines.map(|line| (line.chars().count() as f64 / letters).ceil().max(1.0));
            rows.sum::<f64>().max(1.0)
        };
        if let Some(link) = &self.link {
            let rows = |text: &str, size| rows(text, PADDING, size) as usize;
            return guessed_link_height(&self.name, link, rows);
        }
        let lines = |text: &str, side| rows(text, side, text_size) * line_height;
        let Some(image) = &self.image else {
            let (side, top) = if self.is_heading() {
                HEADING_PADDING
            } else {
                (PADDING, PADDING)
            };
            let letters = |text_size| letters(side, text_size);
            return self.page.guessed_height(self.print(), letters) + 2.0 * top;
        };
        let title = image.title.as_ref();
        let caption =
            title.map(|title| lines(title, caption::SIDE) + caption::TOP + caption::BOTTOM);
        let (width, height) = image.seen_size();
        self.width * height / width + caption.unwrap_or_default()
    }

    fn guessed_area(&self) -> Area {
        Area {
            x: self.spot.x,
            y: self.spot.y,
            w: self.width,
            h: self.height.unwrap_or_else(|| self.guessed_height()),
        }
    }
}

fn plural(count: usize, noun: &str) -> String {
    let end = if count == 1 { "" } else { "s" };
    format!("{count} {noun}{end}")
}

pub fn count_label(boards: usize, cards: usize, documents: usize) -> String {
    let counts = [(boards, "board"), (cards, "card"), (documents, "document")];
    let counts = counts.into_iter().filter(|(count, _)| *count > 0);
    let counts: Vec<_> = counts.map(|(count, noun)| plural(count, noun)).collect();
    if counts.is_empty() {
        return plural(0, "card");
    }
    counts.join(", ")
}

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

fn board_names(contents: &Result<Contents, Error>) -> HashSet<String> {
    let cards = contents.iter().flat_map(|contents| &contents.cards);
    let boards = cards.filter(|card| matches!(card.content, Content::Board(_)));
    boards.map(|card| card.name.clone()).collect()
}

type Covering = Vec<(Covered, Result<Option<Cover>, Error>)>;

struct Trashing {
    loosened: Result<(), Error>,
    cards: Vec<(String, Result<Removed, Error>)>,
    columns: Vec<ColumnChange>,
    left: Vec<Column>,
}

struct Restoring {
    cards: Vec<(Gone, Result<Restored, Error>)>,
    changes: Changes,
    result: Result<(), Error>,
    contents: Result<Contents, Error>,
}

enum Source {
    File(PathBuf),
    Zip(PathBuf),
    Pasted(gpui_kit::Image),
    Address(String),
    Text(String),
}

impl Source {
    fn add(self, root: &Path, path: &[String], x: i64, y: i64) -> Result<Card, String> {
        let folder = &path
            .iter()
            .fold(root.to_path_buf(), |it, name| it.join(name));
        let (name, added) = match self {
            Source::File(file) => (file_name(&file), board::copy_file(root, path, &file, x, y)),
            Source::Zip(zip) => {
                let added = board::import_zip(root, path, &zip, x, y);
                return added.map_err(|error| {
                    format!("{} could not be imported: {error}", file_name(&zip))
                });
            }
            Source::Pasted(image) => {
                let (name, bytes) =
                    images::pasted(image).ok_or("The image could not be pasted.")?;
                let added = board::save_image(folder, &name, &bytes, x, y);
                (name, added)
            }
            Source::Address(url) => {
                let added = board::create_link(folder, &url, x, y);
                (url, added)
            }
            Source::Text(text) => {
                let added = board::create_note(folder, &text, x, y);
                ("The note".into(), added)
            }
        };
        added.map_err(|error| format!("{name} could not be added: {error}"))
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

struct Editing {
    index: usize,
    editor: Entity<Editor>,
    moves: usize,
    may_grow: bool,
    title: Option<Title>,
    _moves: Subscription,
    _follows: Subscription,
}

struct Naming {
    index: usize,
    field: Entity<InputState>,
    _enter: Subscription,
}

enum Dress {
    Keep,
    First,
    Back(Titled, Option<Box<Shift>>),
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

    pub fn finish_editing(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.stop_marking(None, cx);
        self.menu = None;
        self.drop_drag(window, cx);
        self.stop_editing(window, cx);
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

    pub fn edit_text(&mut self, edit: TextEdit, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(editing) = &self.editing {
            let editor = editing.editor.clone();
            editor.update(cx, |editor, cx| editor.apply(edit, window, cx));
        }
    }

    pub fn link_text(&mut self, typed: &str, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(editing) = &self.editing {
            let editor = editing.editor.clone();
            editor.update(cx, |editor, cx| editor.set_link(typed, window, cx));
        }
    }

    pub fn link_board(&mut self, to: &[String], window: &mut Window, cx: &mut Context<Self>) {
        let url = board::board_link(&self.text_path(), to);
        let titles = board::read_titles(&self.root, to);
        let name = titles.last().map_or(HOME, String::as_str);
        if let Some(editing) = &self.editing {
            let editor = editing.editor.clone();
            editor.update(cx, |editor, cx| editor.link_board(name, &url, window, cx));
        }
    }

    pub fn focus_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(editing) = &self.editing {
            let editor = editing.editor.clone();
            editor.update(cx, |editor, cx| editor.focus(window, cx));
        }
    }

    pub fn card_tools(&self, cx: &App) -> Option<CardTools> {
        if let Some(editing) = self.editing.as_ref().filter(|it| it.title.is_none()) {
            return Some(CardTools {
                text: Some(editing.editor.read(cx).tools()),
                ..CardTools::default()
            });
        }
        if self.has_only_lines() {
            return self.line_tools();
        }
        let colored = self.selected_cards().filter(|card| card.takes_color());
        let first = colored.clone().next();
        let columns = self.chosen_columns().map(|column| column.color);
        let mut colors = colored.map(|card| card.place.color).chain(columns);
        let takes_color = colors.clone().next().is_some();
        let color = colors.next().flatten();
        let is_same = colors.all(|other| other == color);
        let actions = self.card_actions();
        let look = first.and_then(|card| card.look.as_ref());
        let look = look.filter(|_| self.board_choice().is_some());
        let board_icon = look.map(|look| look.glyph.clone());
        let takes_tags = !self.chosen_tags().is_empty();
        let takes_comment = self.takes_comment();
        (takes_color || !actions.is_empty() || takes_tags || takes_comment).then(|| CardTools {
            text: None,
            line: None,
            locks: self.locks(),
            can_restack: self.can_restack(),
            takes_color,
            actions,
            can_sync: self.can_sync(),
            color: color.filter(|_| is_same),
            board_icon,
            has_only_images: self.selected_columns.is_empty()
                && self.selected_cards().all(|card| card.image.is_some()),
            can_edit_image: self.selected_image(cx).is_some(),
            loops: self.selected_loop(),
            takes_tags,
            takes_comment,
        })
    }

    pub fn board_choice(&self) -> Option<Choice> {
        let mut cards = self.selected_cards();
        let first = cards.next()?;
        let are_boards =
            self.selected_columns.is_empty() && self.selected_cards().all(Placed::is_board);
        let is_same = cards.all(|card| card.place.icon == first.place.icon);
        are_boards.then(|| Choice {
            name: first.name.clone(),
            icon: first.place.icon.clone().filter(|_| is_same),
            has_cover: self.selected_cards().any(|card| {
                let look = card.look.as_ref();
                look.is_some_and(|look| look.cover.is_some())
            }),
        })
    }

    pub fn change_icon(&mut self, icon: &str, window: &mut Window, cx: &mut Context<Self>) {
        let names = self.selected_boards();
        let change = |place: &mut Place| place.icon = Some(icon.into());
        self.change(names, change, window, cx);
    }

    pub fn selected_boards(&self) -> Vec<String> {
        let boards = self.selected_cards().filter(|card| card.is_board());
        boards.map(|card| card.name.clone()).collect()
    }

    pub fn choose_cover(
        &mut self,
        names: Vec<String>,
        picked: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.finish_editing(window, cx);
        self.focus(window, cx);
        let work = move |folder: &Path| {
            let cover = board::load_cover(&picked)
                .map_err(|error| format!("{} can't be a cover: {error}", file_name(&picked)))?;
            Ok(cover_all(folder, names, &[cover]))
        };
        self.cover(work, None, window, cx);
    }

    pub fn remove_cover(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.finish_editing(window, cx);
        self.focus(window, cx);
        let names = self.selected_boards();
        let work = move |folder: &Path| Ok(cover_all(folder, names, &[]));
        self.cover(work, None, window, cx);
    }

    fn cover(
        &mut self,
        work: impl FnOnce(&Path) -> Result<Covering, String> + Send + 'static,
        way: Option<Way>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (folder, this) = (self.folder.clone(), cx.weak_entity());
        let work = move || work(&folder);
        let done = move |covered: Result<Covering, String>, window: &mut Window, cx: &mut App| {
            let _ = this.update(cx, |this, cx| {
                let mut back = Vec::new();
                let covered = covered.unwrap_or_else(|problem| {
                    this.warn(problem, cx);
                    Vec::new()
                });
                for (Covered { name, from, to }, result) in covered {
                    match result {
                        Ok(cover) => {
                            let card = this.cards.iter_mut().find(|card| card.name == name);
                            if let Some(look) = card.and_then(|card| card.look.as_mut()) {
                                look.cover = cover;
                            }
                            if from != to {
                                let (from, to) = (to, from);
                                back.push(Covered { name, from, to });
                            }
                        }
                        Err(error) => {
                            this.warn(format!("Couldn't change the cover of {name}: {error}"), cx);
                        }
                    }
                }
                let step = (!back.is_empty()).then_some(Step::Cover(back));
                this.finish(way, step, window, cx);
            });
        };
        self.history.start();
        self.saver
            .update(cx, |saver, cx| saver.run(work, done, window, cx));
    }

    fn card_actions(&self) -> Vec<CardAction> {
        if !self.selected_columns.is_empty() {
            let is_alone = self.selected_columns.len() == 1 && self.selected.is_empty();
            let action = is_alone.then_some(CardAction::ConvertToBoard);
            return action.into_iter().collect();
        }
        let mut cards = self.selected_cards();
        let Some(first) = cards.next() else {
            return Vec::new();
        };
        if cards.next().is_none() && first.look.is_some() {
            let action = if first.is_board() {
                (!first.is_renaming).then_some(CardAction::CreateShortcut)
            } else {
                self.destination(first).map(|_| CardAction::FindOriginal)
            };
            return action.into_iter().collect();
        }
        if self.selected_cards().all(Placed::is_heading)
            || self.selected_cards().all(Placed::is_document)
        {
            return vec![CardAction::ConvertToNote];
        }
        let is_plain = |card: &Placed| card.is_note && card.style().is_none();
        if self.selected_cards().all(is_plain) {
            vec![CardAction::ConvertToHeading, CardAction::ConvertToDocument]
        } else {
            Vec::new()
        }
    }

    pub fn act(&mut self, action: CardAction, window: &mut Window, cx: &mut Context<Self>) {
        if action != CardAction::CreateSynced && !self.card_actions().contains(&action) {
            return;
        }
        let style = match action {
            CardAction::ConvertToBoard => return self.convert_chosen_column(window, cx),
            CardAction::CreateShortcut => return self.create_shortcut(window, cx),
            CardAction::CreateSynced => return self.create_synced(window, cx),
            CardAction::FindOriginal => return self.find_original(cx),
            CardAction::ConvertToDocument => Some(Style::Document),
            CardAction::ConvertToHeading => Some(Style::Heading),
            CardAction::ConvertToNote => None,
        };
        let names = self.selected_cards().map(|card| card.name.clone());
        let names = names.collect();
        self.change(names, |place| place.style = style, window, cx);
    }

    fn create_shortcut(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.settle_down(window, cx);
        let board = self.selected_cards().next();
        let Some((to, spot)) = board.and_then(|card| Some((self.destination(card)?, card.spot)))
        else {
            return;
        };
        self.waits_for_new = true;
        let x = (spot.x + SHORTCUT_OFFSET.0).round() as i64;
        let y = (spot.y + SHORTCUT_OFFSET.1).round() as i64;
        let (root, path) = (self.root.clone(), self.path());
        let work = move || board::create_shortcut(&root, &path, &to, x, y);
        self.add_card(work, window, cx);
    }

    fn can_sync(&self) -> bool {
        let mut cards = self.selected_cards();
        let is_note = cards.next().is_some_and(|card| card.is_note);
        is_note && cards.next().is_none() && self.selected_columns.is_empty()
    }

    fn create_synced(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.settle_down(window, cx);
        if !self.can_sync() {
            return;
        }
        let Some(card) = self.selected_cards().next() else {
            return;
        };
        let (name, spot) = (card.name.clone(), card.spot);
        self.waits_for_new = true;
        let x = (spot.x + SYNCED_OFFSET).round() as i64;
        let y = (spot.y + SYNCED_OFFSET).round() as i64;
        let (root, path) = (self.root.clone(), self.path());
        let work = move || board::create_synced(&root, &path, &name, x, y);
        self.add_card(work, window, cx);
    }

    fn find_original(&mut self, cx: &mut Context<Self>) {
        let mut cards = self.selected_cards();
        let path = cards.next().and_then(|card| self.destination(card));
        if let Some((name, above)) = path.as_deref().and_then(<[_]>::split_last) {
            cx.emit(FindCard(above.to_vec(), name.clone()));
        }
    }

    pub fn recolor(&mut self, color: Option<u32>, window: &mut Window, cx: &mut Context<Self>) {
        if self.has_only_lines() {
            self.change_selected_lines(|line| line.color = color, window, cx);
            return;
        }
        self.settle_down(window, cx);
        let takes_it = |card: &&Placed| card.takes_color();
        let names = self.selected_cards().filter(takes_it);
        let names = names.map(|card| card.name.clone()).collect();
        let chosen = self.selected_columns.clone();
        let changes = Changes {
            cards: self.changed_cards(names, |place| place.color = color),
            columns: self.changed_columns(&chosen, |column| column.color = color),
            ..Changes::default()
        };
        self.put_back(changes, None, window, cx);
    }

    fn locks(&self) -> Option<bool> {
        if self.has_only_lines() {
            self.chosen_lines().next()?;
            return Some(self.chosen_lines().all(|line| line.is_locked));
        }
        let are_locked = self.selected_cards().all(|card| card.place.is_locked);
        Some(are_locked && self.chosen_columns().all(|column| column.is_locked))
    }

    pub fn toggle_lock(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.settle_down(window, cx);
        let Some(is_locked) = self.locks() else {
            return;
        };
        if self.has_only_lines() {
            self.change_selected_lines(|line| line.is_locked = !is_locked, window, cx);
            return;
        }
        let names = self.selected_cards().map(|card| card.name.clone());
        let names = names.collect();
        let chosen = self.selected_columns.clone();
        let changes = Changes {
            cards: self.changed_cards(names, |place| place.is_locked = !is_locked),
            columns: self.changed_columns(&chosen, |column| column.is_locked = !is_locked),
            ..Changes::default()
        };
        self.put_back(changes, None, window, cx);
    }

    fn selected_loop(&self) -> Option<bool> {
        let has_only_audio =
            self.selected_columns.is_empty() && self.selected_cards().all(Placed::is_audio);
        has_only_audio.then(|| self.selected_cards().all(|card| card.place.loops))
    }

    pub fn toggle_loop(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(loops) = self.selected_loop() else {
            return;
        };
        let names = self.selected_cards().map(|card| card.name.clone());
        let names = names.collect();
        self.change(names, |place| place.loops = !loops, window, cx);
    }

    fn change(
        &mut self,
        names: Vec<String>,
        change: impl Fn(&mut Place),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.settle_down(window, cx);
        let moved = self.changed_cards(names, change);
        self.put_back(moved.into(), None, window, cx);
    }

    fn settle_down(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.drop_drag(window, cx);
        self.stop_editing(window, cx);
        self.focus(window, cx);
    }

    fn changed_cards(&self, names: Vec<String>, change: impl Fn(&mut Place)) -> Vec<Moved> {
        let mut moved = Vec::new();
        for name in names {
            let Some(index) = self.index_of(&name) else {
                continue;
            };
            let from = self.cards[index].seat();
            let mut to = from.clone();
            change(&mut to.place);
            if to != from {
                moved.push(Moved { name, from, to });
            }
        }
        moved
    }

    pub fn selected_image(&self, cx: &App) -> Option<String> {
        let mut names = self.selected.iter();
        let (Some(name), None) = (names.next(), names.next()) else {
            return None;
        };
        if !self.selected_columns.is_empty() {
            return None;
        }
        let index = self.index_of(name)?;
        self.is_shown(index, cx).then(|| name.clone())
    }

    pub fn edit_image(
        &mut self,
        name: &str,
        edit: Edit,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.change(vec![name.into()], |place| place.edit = edit, window, cx);
    }

    pub fn center(&self) -> Point<Pixels> {
        self.bounds.center()
    }

    pub fn create(
        &mut self,
        kind: Kind,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.bounds.contains(&at) {
            return;
        }
        self.leave(window, cx);
        let spot = self.view.to_canvas(self.on_canvas(at));
        match kind {
            Kind::Line => return self.add_line(spot, window, cx),
            Kind::Column => return self.add_column(spot, window, cx),
            Kind::Link => return self.ask_link(at, window, cx),
            _ => {}
        }
        self.waits_for_new = true;
        let (left, top) = drop_offset(kind);
        let x = (spot.x - left).round() as i64;
        let y = (spot.y - top).round() as i64;
        let folder = self.folder.clone();
        let work = move || match kind {
            Kind::Note | Kind::Link | Kind::Line | Kind::Column => {
                board::create_note(&folder, "", x, y)
            }
            Kind::Todo => board::create_todo(&folder, x, y),
            Kind::Table => board::create_table(&folder, x, y),
            Kind::Board => board::create_board(&folder, x, y),
            Kind::Swatch => board::create_swatch(&folder, x, y),
            Kind::Document => board::create_document(&folder, x, y),
            Kind::Heading => board::create_heading(&folder, x, y),
        };
        self.add_card(work, window, cx);
    }

    fn add_card(
        &mut self,
        work: impl FnOnce() -> Result<Card, Error> + Send + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let this = cx.weak_entity();
        let done = move |created: Result<Card, Error>, window: &mut Window, cx: &mut App| {
            let _ = this.update(cx, |this, cx| {
                let step = match created {
                    Ok(card) => {
                        let step = Step::Trash(vec![card.name.clone()].into());
                        this.created(card, window, cx);
                        Some(step)
                    }
                    Err(error) => {
                        this.waits_for_new = false;
                        this.warn(format!("The card could not be created: {error}"), cx);
                        None
                    }
                };
                this.finish(None, step, window, cx);
            });
        };
        self.history.start();
        self.saver
            .update(cx, |saver, cx| saver.run(work, done, window, cx));
    }

    pub fn add_files(
        &mut self,
        files: Vec<PathBuf>,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let is_folder = |file: &PathBuf| file.is_dir();
        let (folders, files): (Vec<_>, Vec<_>) = files.into_iter().partition(is_folder);
        let folders: Vec<_> = folders.iter().map(|folder| file_name(folder)).collect();
        let refused = (!folders.is_empty())
            .then(|| format!("Folders can't be added. Left out: {}", folders.join(", ")));
        let (zips, files): (Vec<_>, Vec<_>) = files.into_iter().partition(|file| is_zip(file));
        if !zips.is_empty() {
            self.sort_zips(zips, at, window, cx);
        }
        let files = files.into_iter().map(Source::File).collect();
        self.add_sources(files, refused, at, window, cx);
    }

    fn paste(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(item) = cx.read_from_clipboard() else {
            return;
        };
        let mouse = window.mouse_position();
        let at = if self.bounds.contains(&mouse) {
            mouse
        } else {
            self.center()
        };
        let (mut image, mut text) = (None, None);
        for entry in item.into_entries() {
            match entry {
                ClipboardEntry::ExternalPaths(files) => {
                    return self.add_files(files.paths().to_vec(), at, window, cx);
                }
                ClipboardEntry::Image(pasted) => image = Some(pasted),
                ClipboardEntry::String(text) if let Some(mark) = Mark::read(&text) => {
                    return self.paste_cards(mark, at, window, cx);
                }
                ClipboardEntry::String(copied) => text = Some(copied),
            }
        }
        let written = |text: ClipboardString| match board::web_address(text.text()) {
            Some(url) => Some(Source::Address(url)),
            None => copied_note(text.text()).map(Source::Text),
        };
        let source = image.map(Source::Pasted).or_else(|| written(text?));
        if let Some(source) = source {
            self.add_sources(vec![source], None, at, window, cx);
        }
    }

    fn add_sources(
        &mut self,
        sources: Vec<Source>,
        refused: Option<String>,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.leave(window, cx);
        self.focus(window, cx);
        if sources.is_empty() {
            if let Some(refused) = refused {
                self.warn(refused, cx);
            }
            return;
        }
        self.waits_for_new = true;
        let spot = self.view.to_canvas(self.on_canvas(at));
        let has_zips = sources.iter().any(|it| matches!(it, Source::Zip(_)));
        if has_zips {
            cx.emit(Importing(true));
        }
        let (root, path, this) = (self.root.clone(), self.path(), cx.weak_entity());
        let work = move || {
            let add = |(index, source): (usize, Source)| {
                let (left, top) = match source {
                    Source::Address(_) => (FILE_DROP_OFFSET.0, LINK_DROP_TOP),
                    Source::Text(_) => (FILE_DROP_OFFSET.0, NOTE_DROP_OFFSET.1),
                    Source::Zip(_) => drop_offset(Kind::Board),
                    _ => FILE_DROP_OFFSET,
                };
                let x = spot.x - left + index as f64 * FILE_STEP;
                let y = (spot.y - top).round() as i64;
                source.add(&root, &path, x.round() as i64, y)
            };
            sources.into_iter().enumerate().map(add).collect::<Vec<_>>()
        };
        let done = move |added: Vec<Result<Card, String>>, window: &mut Window, cx: &mut App| {
            let _ = this.update(cx, |this, cx| {
                if has_zips {
                    cx.emit(Importing(false));
                }
                let mut problems = Vec::from_iter(refused);
                let mut names = Vec::new();
                for card in added {
                    match card {
                        Ok(card) => {
                            names.push(card.name.clone());
                            this.cards.push(Placed::new(card));
                        }
                        Err(problem) => problems.push(problem),
                    }
                }
                if mem::take(&mut this.waits_for_new) {
                    this.selected = names.iter().cloned().collect();
                }
                if !problems.is_empty() {
                    this.warn(problems.join("\n"), cx);
                }
                let step = (!names.is_empty()).then_some(Step::Trash(names.into()));
                this.finish(None, step, window, cx);
            });
        };
        self.history.start();
        self.saver
            .update(cx, |saver, cx| saver.run(work, done, window, cx));
    }

    fn created(&mut self, card: Card, window: &mut Window, cx: &mut Context<Self>) {
        let index = self.cards.len();
        self.cards.push(Placed::new(card));
        if mem::take(&mut self.waits_for_new) {
            self.select_only(index);
            if self.cards[index].source.is_some() {
                self.focus(window, cx);
            } else if self.cards[index].is_swatch() {
                self.focus(window, cx);
                cx.emit(OpenSwatch(self.cards[index].name.clone()));
            } else if self.cards[index].is_note {
                self.open_note(index, None, window, cx);
            } else if self.cards[index].is_board() {
                self.unnamed = Some(self.cards[index].name.clone());
                self.start_naming(index, window, cx);
            }
        }
        cx.notify();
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

    fn write(&mut self, file: &File, text: &str) {
        for index in self.cards_of(file) {
            if self.cards[index].text != text {
                self.cards[index].set_text(text.into());
            }
        }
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

    fn text_path(&self) -> Vec<String> {
        let editing = self.editing.as_ref();
        editing.map_or_else(
            || self.path(),
            |it| self.path_of_board(&self.file(it.index).folder),
        )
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

    fn is_naming(&self, index: usize) -> bool {
        self.naming
            .as_ref()
            .is_some_and(|naming| naming.index == index)
    }

    fn click_name(
        &mut self,
        name: String,
        event: &ClickEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let ClickEvent::Mouse(MouseClickEvent { down, up }) = event else {
            return;
        };
        let distance = (up.position - down.position).magnitude();
        if !mem::take(&mut self.may_name) || distance > CLICK_DISTANCE {
            return;
        }
        self.naming_soon = Some(cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(DOUBLE_CLICK_WAIT).await;
            let _ = this.update_in(cx, |this, window, cx| {
                if let Some(index) = this.index_of(&name) {
                    this.start_naming(index, window, cx);
                }
            });
        }));
    }

    fn start_naming(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let name = self.cards[index].title().to_string();
        let field = cx.new(|cx| {
            let mut field = InputState::new(window, cx);
            field.set_value(name, window, cx);
            field.focus(window, cx);
            field.select_all(window, cx);
            field
        });
        let enter = cx.subscribe_in(&field, window, |this, _, event, window, cx| match event {
            InputEvent::PressEnter { .. } => this.stop_editing(window, cx),
            InputEvent::Change => cx.notify(),
            _ => {}
        });
        self.naming = Some(Naming {
            index,
            field,
            _enter: enter,
        });
        cx.notify();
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

    pub fn swatch(&self, name: &str) -> Option<(Option<u32>, Point<Pixels>)> {
        let card = &self.cards[self
            .index_of(name)
            .filter(|at| self.cards[*at].is_swatch())?];
        let area = card.drawn_or_guessed_area();
        let corner = self.view.to_screen(Spot {
            x: area.x + area.w,
            y: area.y,
        });
        let corner = self.bounds.origin + point(px(corner.x as f32), px(corner.y as f32));
        Some((board::parse_color(card.text.trim()), corner))
    }

    pub fn dye_swatch(
        &mut self,
        name: &str,
        color: u32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.finish_editing(window, cx);
        self.focus(window, cx);
        let Some(index) = self.index_of(name) else {
            return;
        };
        let from = self.cards[index].text.clone();
        if board::parse_color(from.trim()) == Some(color) {
            return;
        }
        let dyed = Dyed {
            name: name.into(),
            from,
            to: format!("{}\n", board::write_color(color).to_uppercase()),
        };
        self.dye(dyed, None, window, cx);
    }

    fn dye(&mut self, dyed: Dyed, way: Option<Way>, window: &mut Window, cx: &mut Context<Self>) {
        let Dyed { name, from, to } = dyed.clone();
        let index = self.index_of(&name);
        let file = index.map_or_else(
            || File {
                folder: self.folder.clone(),
                name,
            },
            |index| self.file(index),
        );
        self.write(&file, &to);
        let (shown, this) = (file.clone(), cx.weak_entity());
        let work = move || board::change_note(&file.folder, &file.name, &from, &to);
        let done = move |result: Result<(), Error>, window: &mut Window, cx: &mut App| {
            let _ = this.update(cx, |this, cx| {
                let Dyed { name, from, to } = dyed;
                let step = match result {
                    Ok(()) => Some(Step::Swatch(Dyed {
                        name,
                        from: to,
                        to: from,
                    })),
                    Err(error) => {
                        for index in this.cards_of(&shown) {
                            if this.cards[index].text == to {
                                this.cards[index].set_text(from.clone());
                            }
                        }
                        this.warn(format!("Couldn't change the color: {error}"), cx);
                        None
                    }
                };
                this.finish(way, step, window, cx);
            });
        };
        self.history.start();
        self.saver
            .update(cx, |saver, cx| saver.run(work, done, window, cx));
        cx.notify();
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

    fn trash_selected(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.drop_drag(window, cx);
        let columns: Vec<_> = self.selected_columns.iter().cloned().collect();
        let inside = self.chosen_columns().flat_map(|column| &column.cards);
        let inside: HashSet<_> = inside.collect();
        let is_chosen = |card: &&Placed| {
            let is_chosen = self.selected.contains(&card.name) || inside.contains(&card.name);
            is_chosen && !card.is_renaming
        };
        let chosen = self.cards.iter().filter(is_chosen);
        let cards: Vec<_> = chosen.map(|card| card.name.clone()).collect();
        if cards.is_empty() && columns.is_empty() {
            self.delete_lines(window, cx);
        } else if !self.has_conflict(&cards, cx) {
            let doomed = Doomed {
                cards,
                columns,
                lines: self.selected_lines.iter().cloned().collect(),
            };
            self.trash(doomed, None, window, cx);
        }
        cx.notify();
    }

    fn has_conflict(&mut self, names: &[String], cx: &mut Context<Self>) -> bool {
        let files = names.iter().map(|name| self.folder.join(name)).collect();
        self.has_conflict_in(files, cx)
    }

    fn has_conflict_in(&mut self, files: Vec<PathBuf>, cx: &mut Context<Self>) -> bool {
        let saver = self.saver.read(cx);
        let mut files = files.into_iter();
        let has_conflict = files.any(|file| saver.has_conflict_in(&file));
        if has_conflict {
            self.warn("Choose first which version of the note stays.".into(), cx);
        }
        has_conflict
    }

    fn trash(
        &mut self,
        doomed: Doomed,
        way: Option<Way>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let lines = self.let_go(&doomed);
        let (names, ids) = (doomed.cards, doomed.columns);
        for LineChange { from, to } in &lines {
            self.show_line(from.as_ref(), to.as_ref());
        }
        self.forget_columns(&ids);
        let mut cards = Vec::new();
        for name in &names {
            self.selected.remove(name);
            self.players.forget(name);
            let index = self.index_of(name);
            self.forget_card(name);
            cards.push(index.map(|index| self.cards.remove(index)));
        }
        let (root, folder, this) = (self.root.clone(), self.folder.clone(), cx.weak_entity());
        let path = self.path();
        let changes = lines.clone();
        let mut board = root.clone();
        board.extend(&path);
        let work = move || {
            let loosened = board::change(&board, &[], &[], &changes);
            let leaving = names.clone();
            let trash = |name: String| {
                let removed = board::trash(&root, &path, &name, &leaving);
                (name, removed)
            };
            let cards = names.into_iter().map(trash).collect();
            let (columns, left) = delete_columns(&root, &path, ids);
            Trashing {
                loosened,
                cards,
                columns,
                left,
            }
        };
        let done = move |trashed: Trashing, window: &mut Window, cx: &mut App| {
            let _ = this.update(cx, |this, cx| {
                let mut lines = lines;
                if let Err(error) = trashed.loosened {
                    this.refuse_lines(&lines);
                    lines.clear();
                    this.warn(format!("Couldn't change the lines: {error}"), cx);
                }
                let mut kept = Vec::new();
                let mut gone = Vec::new();
                for ((name, removed), card) in trashed.cards.into_iter().zip(cards) {
                    match removed {
                        Ok(removed) => {
                            if let Some(problem) = describe_left(&removed.left) {
                                this.warn(problem, cx);
                            }
                            let file = folder.join(&name);
                            this.clip.update(cx, |clip, cx| clip.forget(&file, cx));
                            cx.emit(TrashedCard(file));
                            let board = card.as_ref().filter(|card| card.is_board());
                            let title = board.map_or(&name, |board| &board.text).clone();
                            gone.push(Gone {
                                name,
                                title,
                                removed,
                            });
                        }
                        Err(error) => {
                            this.cards.extend(card);
                            kept.push(name);
                            this.warn(format!("Couldn't move to trash: {error}"), cx);
                        }
                    }
                }
                if kept.is_empty() && !trashed.left.is_empty() {
                    let problem = "A column was not deleted: another program changed it.";
                    this.warn(problem.into(), cx);
                }
                this.take_back(&trashed.left, &kept);
                let back = Changes {
                    columns: trashed.columns,
                    lines,
                    ..Changes::default()
                };
                let has_step = !gone.is_empty() || !back.is_empty();
                let step = has_step.then(|| Step::Restore(gone, back.back()));
                this.finish(way, step, window, cx);
            });
        };
        self.history.start();
        self.saver
            .update(cx, |saver, cx| saver.run(work, done, window, cx));
    }

    fn bring_back(
        &mut self,
        gone: Vec<Gone>,
        mut changes: Changes,
        way: Way,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (root, folder, this) = (self.root.clone(), self.folder.clone(), cx.weak_entity());
        let path = self.path();
        let work = move || {
            let restore = |gone: Gone| {
                let restored = board::undo_trash(&root, &gone.removed);
                (gone, restored)
            };
            let mut result = Ok(());
            changes.columns.retain(|column| {
                let one = board::change(&folder, &[], std::slice::from_ref(column), &[]);
                let is_done = one.is_ok();
                result = mem::replace(&mut result, Ok(())).and(one);
                is_done
            });
            let cards: Vec<_> = gone.into_iter().rev().map(restore).collect();
            for (Gone { name, .. }, restored) in &cards {
                if let Ok(Restored { name: new_name, .. }) = restored {
                    let lines = changes.lines.iter_mut();
                    lines.for_each(|line| line.rename(name, new_name));
                }
            }
            if board::change(&folder, &[], &[], &changes.lines).is_err() {
                changes.lines.retain(|line| {
                    let one = board::change(&folder, &[], &[], std::slice::from_ref(line));
                    let is_done = one.is_ok();
                    result = mem::replace(&mut result, Ok(())).and(one);
                    is_done
                });
            }
            Restoring {
                cards,
                changes,
                result,
                contents: board::open(&root, &path),
            }
        };
        let done = move |restored: Restoring, window: &mut Window, cx: &mut App| {
            let _ = this.update(cx, |this, cx| {
                let Changes { columns, lines, .. } = restored.changes;
                if this.drag.is_some() || this.is_occupied() {
                    this.drop_drag(window, cx);
                    this.stop_editing(window, cx);
                }
                let mut names = Vec::new();
                let boards = board_names(&restored.contents);
                for (Gone { name, title, .. }, restored) in restored.cards.into_iter().rev() {
                    match restored {
                        Ok(restored) => {
                            let new_name = restored.name;
                            if new_name != name {
                                this.history.renamed(way, &this.path(), &name, &new_name);
                                if !boards.contains(&new_name) {
                                    this.warn(format!("{name} came back as {new_name}"), cx);
                                }
                            }
                            if let Some(problem) = describe_left(&restored.left) {
                                this.warn(problem, cx);
                            }
                            names.push(new_name);
                        }
                        Err(error) => {
                            let reason = if is_missing(&error) {
                                "it is no longer in the trash".into()
                            } else {
                                error.to_string()
                            };
                            this.warn(format!("Couldn't restore {title}: {reason}"), cx);
                        }
                    }
                }
                let columns: Vec<_> = columns.iter().map(|it| it.id().to_string()).collect();
                match restored.contents {
                    Ok(Contents {
                        cards,
                        columns: all,
                        ..
                    }) => {
                        this.show_again(cards, &names);
                        let mut all = all;
                        all.retain(|column| {
                            columns.contains(&column.id) || this.column(&column.id).is_some()
                        });
                        this.take_back(&all, &names);
                    }
                    Err(error) => this.warn(format!("Couldn't read the board: {error}"), cx),
                }
                for LineChange { from, to } in &lines {
                    this.show_line(from.as_ref(), to.as_ref());
                }
                if let Err(error) = restored.result {
                    this.warn(format!("Couldn't restore a column or a line: {error}"), cx);
                }
                let deleted = lines.iter().filter(|line| line.from.is_none());
                let deleted: Vec<_> = deleted.map(|line| line.id().to_string()).collect();
                let has_step = !(names.is_empty() && columns.is_empty() && deleted.is_empty());
                let step = has_step.then_some(Step::Trash(Doomed {
                    cards: names,
                    columns,
                    lines: deleted,
                }));
                cx.emit(Released);
                this.finish(Some(way), step, window, cx);
            });
        };
        self.history.start();
        self.saver
            .update(cx, |saver, cx| saver.run(work, done, window, cx));
    }

    fn show_again(&mut self, cards: Vec<Card>, names: &[String]) {
        for (index, card) in cards.into_iter().enumerate() {
            if names.contains(&card.name) {
                let index = index.min(self.cards.len());
                self.cards.insert(index, Placed::new(card));
            }
        }
    }

    fn escape(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.naming.take().is_some() {
            self.unnamed = None;
        }
        self.titling = None;
        self.stop_editing(window, cx);
        self.focus(window, cx);
    }

    fn rename(&mut self, index: usize, typed: &str, window: &mut Window, cx: &mut Context<Self>) {
        let typed = typed.trim().to_string();
        let from = self.cards[index].name.clone();
        let is_first = self.unnamed.take_if(|name| *name == from).is_some();
        if self.cards[index].is_document() {
            let file = self.file(index);
            if let Some(typed) = new_name(&file.name, &typed) {
                self.send_title(file, typed, None, window, cx);
            }
        } else if is_first {
            let typed = if typed.is_empty() {
                self.cards[index].text.clone()
            } else {
                typed
            };
            self.send_name(from, typed, Dress::First, None, window, cx);
        } else if !typed.is_empty() && typed != self.cards[index].text {
            self.send_name(from, typed, Dress::Keep, None, window, cx);
        }
    }

    fn send_name(
        &mut self,
        from: String,
        typed: String,
        dress: Dress,
        way: Option<Way>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(card) = self.cards.iter_mut().find(|card| card.name == from) else {
            return;
        };
        let was = mem::replace(&mut card.text, typed.clone());
        card.is_renaming = true;
        let wanted = match &dress {
            Dress::Back(to, _) => to.folder.clone(),
            Dress::Keep | Dress::First => None,
        };
        let is_first = matches!(dress, Dress::First);
        let (root, path, this) = (self.root.clone(), self.path(), cx.weak_entity());
        let work = {
            let (from, typed) = (from.clone(), typed.clone());
            move || match dress {
                Dress::Keep => {
                    let to = Titled {
                        title: Some(typed),
                        folder: None,
                    };
                    let retitled = board::retitle_board(&root, &path, &from, &to, None)?;
                    Ok((retitled, None))
                }
                Dress::First => {
                    let (icon, color) = (icons::choose(&typed), icons::pastel());
                    let named = board::title_board(&root, &path, &from, &typed, icon, color)?;
                    Ok((named.0, Some(Box::new(named.1))))
                }
                Dress::Back(to, mut look) => {
                    if let Some(look) = &mut look {
                        look.name.clone_from(&from);
                    }
                    let retitled = board::retitle_board(&root, &path, &from, &to, look.as_deref())?;
                    Ok((retitled, look))
                }
            }
        };
        type Named = (Retitled, Option<Box<Shift>>);
        let done = move |named: Result<Named, Error>, window: &mut Window, cx: &mut App| {
            let _ = this.update(cx, |this, cx| {
                let (retitled, look) = match named {
                    Ok(named) => named,
                    Err(error) => {
                        let problem = format!("Couldn't rename to \"{typed}\": {error}");
                        this.warn(problem, cx);
                        if let Some(card) = this.cards.iter_mut().find(|card| card.name == from) {
                            card.text = was;
                            card.is_renaming = false;
                        }
                        if let Some((way, wanted)) = way.zip(wanted) {
                            this.history.renamed(way, &this.path(), &wanted, &from);
                        }
                        if is_first {
                            this.unnamed = Some(from);
                        }
                        return this.finish(way, None, window, cx);
                    }
                };
                this.retitled_board(&from, &retitled, cx);
                let Retitled {
                    folder: name,
                    title,
                    before,
                    ..
                } = retitled;
                if let Some(look) = &look {
                    this.dress(&name, look);
                    this.unnamed = (way == Some(Way::Undo)).then(|| name.clone());
                }
                let look = look.filter(|look| look.from != look.to);
                if let Some((way, wanted)) = way.zip(wanted)
                    && name != wanted
                {
                    this.history.renamed(way, &this.path(), &wanted, &name);
                }
                let has_step = name != from || title != was || look.is_some();
                let step = has_step.then_some(Step::Retitle {
                    name,
                    to: before,
                    look: look.map(|look| {
                        Box::new(Shift {
                            name: look.name,
                            from: look.to,
                            to: look.from,
                        })
                    }),
                });
                this.finish(way, step, window, cx);
            });
        };
        self.history.start();
        self.saver
            .update(cx, |saver, cx| saver.run(work, done, window, cx));
    }

    fn dress(&mut self, name: &str, Shift { from, to, .. }: &Shift) {
        if let Some(card) = self.cards.iter_mut().find(|card| card.name == name) {
            let mut seat = card.seat();
            if from.icon != to.icon {
                seat.place.icon = to.icon.clone();
            }
            if from.color != to.color {
                seat.place.color = to.color;
            }
            card.sit(&seat);
        }
    }

    fn retitled_board(&mut self, from: &str, retitled: &Retitled, cx: &mut Context<Self>) {
        let Retitled {
            folder: name,
            title,
            left,
            ..
        } = retitled;
        if let Some(problem) = describe_left(left) {
            self.warn(problem, cx);
        }
        if let Some(card) = self.cards.iter_mut().find(|card| card.name == from) {
            card.text.clone_from(title);
            card.is_renaming = false;
        }
        let (before, after) = (self.folder.join(from), self.folder.join(name));
        if name == from {
            cx.emit(RenamedBoard { before, after });
        } else {
            self.swap_name(from, name);
            self.file_moved(before, after, true, cx);
        }
        cx.notify();
    }

    fn swap_name(&mut self, from: &str, to: &str) {
        if let Some(card) = self.cards.iter_mut().find(|card| card.name == from) {
            card.name = to.into();
        }
        let ends = self.lines.iter_mut().flat_map(board::Line::ends_mut);
        ends.for_each(|end| end.rename(from, to));
        let columns = self.columns.iter_mut();
        columns.for_each(|column| column.rename(from, to));
        if self.selected.remove(from) {
            self.selected.insert(to.into());
        }
    }

    fn file_moved(
        &mut self,
        before: PathBuf,
        after: PathBuf,
        is_board: bool,
        cx: &mut Context<Self>,
    ) {
        self.saver
            .update(cx, |saver, _| saver.moved(&before, &after));
        self.follow_sources(&before, &after);
        self.clip.update(cx, |clip, cx| clip.forget(&before, cx));
        if is_board {
            cx.emit(RenamedBoard { before, after });
        }
    }

    fn is_editing(&self, index: usize) -> bool {
        self.editing
            .as_ref()
            .is_some_and(|editing| editing.index == index)
    }

    fn open_note(
        &mut self,
        index: usize,
        at: Option<Point<Pixels>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let edit = move |this: &mut Self, index, window: &mut Window, cx: &mut Context<Self>| {
            this.edit(index, at, window, cx);
        };
        self.opening = self.read_note(index, edit, window, cx);
    }

    fn check_task(&mut self, index: usize, at: usize, window: &mut Window, cx: &mut Context<Self>) {
        let shown = self.cards[index].text.clone();
        let check =
            move |this: &mut Self, index: usize, window: &mut Window, cx: &mut Context<Self>| {
                let mut text = this.cards[index].text.clone();
                if text != shown {
                    return;
                }
                let mark = if &text[at..=at] == " " { "x" } else { " " };
                text.replace_range(at..=at, mark);
                let file = this.file(index);
                this.write(&file, &text);
                this.saver
                    .update(cx, |saver, cx| saver.save_text(&file, text, window, cx));
                cx.notify();
            };
        if let Some(reading) = self.read_note(index, check, window, cx) {
            reading.detach();
        }
    }

    fn read_note(
        &mut self,
        index: usize,
        then: impl FnOnce(&mut Self, usize, &mut Window, &mut Context<Self>) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Task<()>> {
        let (file, name) = (self.file(index), self.cards[index].name.clone());
        let work = self
            .saver
            .update(cx, |saver, cx| saver.wait_for_work(window, cx));
        if work.is_none() && self.saver.read(cx).is_busy_with(&file) {
            self.catch_up(cx);
            then(self, index, window, cx);
            return None;
        }
        Some(cx.spawn_in(window, async move |this, cx| {
            if let Some(work) = work {
                let _ = work.recv().await;
            }
            let shown = |this: &Self, cx: &App| {
                let is_busy = this.saver.read(cx).is_busy_with(&file);
                let card = this.index_of(&name).map(|index| &this.cards[index]);
                (is_busy, card.map(|card| card.text.clone()))
            };
            let note = loop {
                let Ok((is_busy, before)) = this.read_with(cx, shown) else {
                    return;
                };
                if is_busy {
                    break None;
                }
                let reading = cx.background_spawn({
                    let file = file.clone();
                    async move { board::read_note(&file.folder, &file.name) }
                });
                let note = reading.await;
                let now = this.read_with(cx, shown);
                if now.is_ok_and(|now| now == (false, before)) {
                    break Some(note);
                }
            };
            let _ = this.update_in(cx, |this, window, cx| {
                let Some(index) = this.index_of(&name) else {
                    this.opening = None;
                    return;
                };
                match note {
                    None => {
                        this.catch_up(cx);
                        then(this, index, window, cx);
                    }
                    Some(Ok(note)) => {
                        this.write(&file, note.text());
                        this.saver.update(cx, |saver, _| saver.opened(file, note));
                        then(this, index, window, cx);
                    }
                    Some(Err(error)) => {
                        let name = file.name;
                        this.notice = Some(format!("{name} cannot be edited: {error}").into());
                    }
                }
                cx.notify();
            });
        }))
    }

    fn edit(
        &mut self,
        index: usize,
        at: Option<Point<Pixels>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let card = &self.cards[index];
        let (file, saver) = (self.file(index), self.saver.clone());
        let is_sheet = card.is_document();
        let print = if is_sheet {
            Print::DOCUMENT
        } else {
            card.print()
        };
        let editor = cx.new(|cx| Editor::new(file, &card.text, print, saver, window, cx));
        if at.is_none() && !is_sheet && !editor.read(cx).page().is_only_a_table() {
            editor.update(cx, |editor, cx| editor.select_all(cx));
        }
        let moves = cx.observe_in(&editor, window, |this, editor, window, cx| {
            let moves = editor.read(cx).moves();
            if let Some(editing) = &mut this.editing
                && editing.moves != moves
            {
                editing.moves = moves;
                if editing.title.is_none() {
                    let index = editing.index;
                    this.show_typed(index, editor.read(cx).text());
                }
                cx.notify();
                Self::after_layout(window, cx, |this, window, cx| {
                    if this.grow_note(window, cx) {
                        Self::after_layout(window, cx, Self::show_caret);
                    } else {
                        this.show_caret(window, cx);
                    }
                });
            }
        });
        let follows = cx.subscribe(&editor, |this, _, Follow(url), cx| {
            if let Some(index) = this.editing.as_ref().map(|it| it.index) {
                this.follow(index, url, cx);
            }
        });
        self.editing = Some(Editing {
            index,
            editor,
            moves: 0,
            may_grow: false,
            title: is_sheet.then(|| self.title(index, window, cx)),
            _moves: moves,
            _follows: follows,
        });
        Self::after_layout(window, cx, move |this, window, cx| {
            let fits = !this.is_cut(cx);
            if let Some(editing) = &mut this.editing
                && editing.title.is_none()
            {
                editing.may_grow = fits;
                if let Some(at) = at {
                    let editor = editing.editor.clone();
                    editor.update(cx, |editor, cx| editor.go_to(at, window, cx));
                }
            }
        });
        cx.notify();
    }

    fn show_typed(&mut self, index: usize, text: &str) {
        for other in self.cards_of(&self.file(index)) {
            if other != index && self.cards[other].text != text {
                self.cards[other].set_text(text.into());
            }
        }
    }

    fn is_cut(&self, cx: &App) -> bool {
        let Some(editing) = &self.editing else {
            return false;
        };
        let height = self.cards[editing.index].text_height();
        let content = f64::from(editing.editor.read(cx).page().height());
        height.is_some_and(|height| content > height * self.view.zoom + 1.0)
    }

    fn grow_note(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(editing) = &self.editing else {
            return false;
        };
        let (index, editor) = (editing.index, editing.editor.clone());
        let is_changed = editor.read(cx).text() != self.cards[index].text;
        if !editing.may_grow || !is_changed || !self.is_cut(cx) {
            return false;
        }
        self.cards[index].height = None;
        self.resize(index, None, Some(Height::Auto), window, cx);
        cx.notify();
        true
    }

    fn stop_editing(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.opening = None;
        self.notice = None;
        self.waits_for_new = false;
        self.naming_soon = None;
        self.link_form = None;
        if let Some(Naming { index, field, .. }) = self.naming.take() {
            let typed = field.read(cx).value();
            self.rename(index, &typed, window, cx);
            self.focus.focus(window, cx);
        }
        self.stop_captioning(window, cx);
        self.stop_commenting(window, cx);
        self.reading = None;
        self.showing_copies = None;
        self.stop_labeling(window, cx);
        self.stop_titling(window, cx);
        if let Some(Editing {
            index,
            editor,
            title,
            ..
        }) = self.editing.take()
        {
            editor.update(cx, |editor, cx| editor.save(window, cx));
            let text = editor.read(cx).text().to_string();
            self.write(&self.file(index), &text);
            self.focus.focus(window, cx);
            if let Some(typed) = title.and_then(|title| self.typed_title(index, &title, cx)) {
                self.send_title(self.file(index), typed, None, window, cx);
            }
        }
        self.release(cx);
        cx.notify();
    }

    fn keep_mine(&mut self, file: &File, window: &mut Window, cx: &mut Context<Self>) {
        match self.sheet_of(file) {
            Some(editor) => editor.update(cx, |editor, cx| editor.save(window, cx)),
            None => self.stop_editing(window, cx),
        }
        self.saver
            .update(cx, |saver, cx| saver.keep_mine(file, window, cx));
    }

    fn use_file(&mut self, file: File, window: &mut Window, cx: &mut Context<Self>) {
        if self.sheet_of(&file).is_none() {
            self.stop_editing(window, cx);
        }
        let reading = cx.background_spawn(async move {
            let note = board::read_note(&file.folder, &file.name);
            (file, note)
        });
        self.opening = Some(cx.spawn_in(window, async move |this, cx| {
            let (file, note) = reading.await;
            let _ = this.update_in(cx, |this, window, cx| {
                match note {
                    Ok(note) => {
                        if let Some(editor) = this.sheet_of(&file) {
                            editor.update(cx, |editor, cx| editor.reload(note.text(), cx));
                        }
                        this.write(&file, note.text());
                        this.saver
                            .update(cx, |saver, cx| saver.use_file(file, note, cx));
                    }
                    Err(error) if is_missing(&error) => {
                        if this.sheet_of(&file).is_some() {
                            this.editing = None;
                            this.focus(window, cx);
                        }
                        this.saver.update(cx, |saver, cx| saver.forget(&file, cx));
                    }
                    Err(error) => {
                        this.notice = Some(format!("{file} cannot be read: {error}").into());
                    }
                }
                this.release(cx);
                cx.notify();
            });
        }));
    }

    fn render_messages(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let saver = self.saver.read(cx);
        let problem = saver
            .problem()
            .map(|problem| format!("Your last changes are not saved. {problem}").into());
        let tags = self.tags.read(cx).problem();
        let strip = || {
            div()
                .flex()
                .items_center()
                .gap_3()
                .p_3()
                .bg(cx.theme().danger)
                .text_color(cx.theme().danger_foreground)
        };
        let conflict = saver.conflict().cloned().map(|file| {
            let text = format!("{file} was also changed by another program. Which one stays?");
            let mine = file.clone();
            strip()
                .child(div().flex_1().min_w_0().child(text))
                .child(Button::new("keep-mine").label("Keep mine").on_click(
                    cx.listener(move |this, _, window, cx| this.keep_mine(&mine, window, cx)),
                ))
                .child(
                    Button::new("use-file")
                        .label("Use the file")
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.use_file(file.clone(), window, cx);
                        })),
                )
        });
        div()
            .absolute()
            .bottom_0()
            .w_full()
            .map(|mut messages| {
                messages.interactivity().block_mouse_except_scroll();
                messages
            })
            .children(conflict)
            .children(
                [problem, self.trouble.clone(), tags, self.notice.clone()]
                    .into_iter()
                    .flatten()
                    .map(|message: SharedString| strip().child(message)),
            )
    }

    fn after_layout(
        window: &mut Window,
        cx: &mut Context<Self>,
        then: impl FnOnce(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) {
        cx.on_next_frame(window, |_, window, cx| cx.on_next_frame(window, then));
    }

    fn show_caret(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let caret = match (&self.editing, &self.captioning) {
            (Some(editing), _) if editing.title.is_some() => {
                let editor = editing.editor.clone();
                return editor.update(cx, |editor, cx| editor.show_caret(window, cx));
            }
            (Some(editing), _) => {
                let is_fixed = self.cards[editing.index].height.is_some();
                editing.editor.clone().update(cx, |editor, cx| {
                    if is_fixed {
                        editor.show_caret(window, cx);
                    }
                    editor.caret()
                })
            }
            (None, Some(captioning)) => {
                let caret = captioning.field.read(cx).prepaint_caret_geometry();
                caret.map(|caret| caret.cursor_bounds())
            }
            (None, None) => return,
        };
        let Some(caret) = caret else { return };
        let room = |start: Pixels, end: Pixels, size: Pixels| {
            if end + CARET_MARGIN > size {
                size - CARET_MARGIN - end
            } else {
                (CARET_MARGIN - start).max(px(0.))
            }
        };
        let Bounds { origin, size } = self.bounds;
        let (left, right) = (caret.left() - origin.x, caret.right() - origin.x);
        let (top, bottom) = (caret.top() - origin.y, caret.bottom() - origin.y);
        let dx = room(left, right, size.width);
        let dy = room(top, bottom, size.height);
        if dx != px(0.) || dy != px(0.) {
            self.view.pan(dx.into(), dy.into());
            cx.notify();
        }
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

    fn clicked_link(&self, at: Point<Pixels>) -> Option<(usize, note::Link)> {
        let drag = self.drag.as_ref().filter(|drag| !drag.is_moving)?;
        let Action::Move {
            pressed: Pressed::Card(index),
            ..
        } = drag.action
        else {
            return None;
        };
        let card = self.cards.get(index).filter(|_| !drag.adds)?;
        let card = Some(card).filter(|card| card.shows_text())?;
        Some((index, card.page.link_at(at)?))
    }

    fn follow(&mut self, card: usize, url: &str, cx: &mut Context<Self>) {
        let from = self.path_of_board(&self.file(card).folder);
        if let Some(path) = board::linked_board(&from, url) {
            cx.emit(FollowLink(path));
            return;
        }
        let mail = Some(url).filter(|url| url.to_lowercase().starts_with("mailto:"));
        match board::web_address(url).or(mail.map(String::from)) {
            Some(url) => cx.open_url(&url),
            None => self.warn(
                "This link has no web address that can be opened.".into(),
                cx,
            ),
        }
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

    fn render_card(&self, index: usize, cx: &Context<Self>) -> impl IntoElement + use<> {
        let card = &self.cards[index];
        let at = self.view.to_screen(card.spot);
        let editor = self
            .editing
            .as_ref()
            .filter(|editing| editing.index == index && editing.title.is_none())
            .map(|editing| &editing.editor);
        let is_selected = self.selected.contains(&card.name) && editor.is_none();
        let ring = BoxShadow::new(px(0.), px(0.), palette(cx).text).spread_radius(SELECTION_WIDTH);
        let is_cut_out = self.is_cut_out(&card.name, cx);
        let shadow = if is_selected && !is_cut_out {
            vec![ring]
        } else {
            Vec::new()
        };
        let zoom = self.view.zoom;
        let has_shadow = !card.is_compact() && card.image.is_none() && !card.is_heading();
        let cut_ring = (is_selected && is_cut_out && has_shadow)
            .then(|| selection_ring(cx).rounded(px((4.0 * zoom) as f32)));
        let drawn = match &card.look {
            _ if card.is_compact() => {
                let file = card.picture_file(self.folder.join(&card.name));
                let picture = self.picture(&file, cx);
                let name = self.render_name(index, cx);
                let row = card.slot.map(|_| card.width);
                draw_compact(
                    card,
                    picture,
                    name,
                    row,
                    is_selected && !is_cut_out,
                    zoom,
                    cx,
                )
            }
            _ if card.image.is_some() => {
                let picture = self.images.read(cx).picture(&self.folder.join(&card.name));
                draw_picture(
                    card,
                    picture,
                    self.render_caption(card, cx),
                    is_selected,
                    zoom,
                    cx,
                )
            }
            _ if card.is_heading() => {
                let ring = is_selected.then(|| selection_ring(cx));
                card_box(card, editor, zoom, cx).relative().children(ring)
            }
            _ => match &card.link {
                _ if let Some(file) = &card.file
                    && self.is_player(card) =>
                {
                    self.render_player(card, file, cx)
                }
                Some(link) => draw_link(card, link, self.preview_picture(card, cx), zoom, cx),
                None => card_box(card, editor, zoom, cx),
            }
            .shadow(shadow),
        };
        let (this, name) = (cx.entity(), card.name.clone());
        let measure = canvas(
            move |bounds, window, cx| {
                this.update(cx, |this, cx| {
                    if let Some(card) = this.cards.get_mut(index) {
                        let height = f64::from(bounds.size.height) / zoom;
                        let is_other = (card.drawn_height - height).abs() > SAME_HEIGHT;
                        card.drawn_height = height;
                        let is_stacked = card.slot.is_some();
                        if is_other && (is_stacked || card.has_copies) {
                            this.is_unsettled |= is_stacked;
                            cx.on_next_frame(window, |_, _, cx| cx.notify());
                        }
                    }
                });
            },
            |_, _, _, _| {},
        );
        let press = |name: String| {
            cx.listener(move |this, event, window, cx| this.press(&name, event, window, cx))
        };
        let padlock = self.render_padlock(card.padlock(), cx);
        let is_fixed = card.is_compact() || card.is_swatch() || card.slot.is_some();
        let is_fixed = is_fixed || card.is_lost || card.place.is_locked;
        let sides = (!is_fixed).then(|| self.render_sides(index, cx));
        let aim = (self.drop_board.as_ref() == Some(&card.name)).then(|| {
            div()
                .absolute()
                .inset(px(-(AIM_GAP * zoom) as f32) - SELECTION_WIDTH)
                .border(SELECTION_WIDTH)
                .border_color(palette(cx).focus)
                .rounded(px((AIM_RADIUS * zoom) as f32))
        });
        div()
            .id(format!("card-{name}"))
            .when(is_cut_out, |card| card.opacity(FADED))
            .when(self.is_editing(index), keep_presses)
            .group("card")
            .child(drawn)
            .children(cut_ring)
            .children(aim)
            .children(sides.into_iter().flatten())
            .children(self.render_copies(card, cx))
            .children(self.render_badge(
                search::Place::Card(card.name.clone()),
                card.badge_area(),
                &card.place.tags,
                cx,
            ))
            .children(self.render_bubble(
                search::Place::Card(card.name.clone()),
                card.comment_bubble(),
                card.place.comment.as_ref(),
                cx,
            ))
            .children(padlock.map(|it| it.on_mouse_down(MouseButton::Left, press(name.clone()))))
            .child(measure.absolute().size_full())
            .absolute()
            .left(px(at.x as f32))
            .top(px(at.y as f32))
            .on_mouse_down(MouseButton::Left, press(name.clone()))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                    let index = this.index_of(&name);
                    let is_written =
                        |at| this.is_editing(at) || this.is_naming(at) || this.is_captioning(&name);
                    if !index.is_some_and(is_written) {
                        let place = search::Place::Card(name.clone());
                        this.press_place(place, event, window, cx);
                    }
                }),
            )
    }

    fn render_sides(&self, index: usize, cx: &Context<Self>) -> Vec<Stateful<Div>> {
        let card = &self.cards[index].name;
        let is_selected = self.selected.contains(card);
        let side = |id: &'static str, side: Side| {
            let name = card.clone();
            div().id(id).absolute().on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event, window, cx| {
                    this.press_side(&name, side, event, window, cx);
                }),
            )
        };
        let size = px((GRIP_SIZE * self.view.zoom) as f32);
        let hit = size.max(MIN_GRIP);
        let is_flat = self.cards[index].is_heading() || self.cards[index].file.is_some();
        let corner = if is_flat {
            side("corner", Side::Right).cursor_ew_resize()
        } else {
            side("corner", Side::Corner).cursor_nwse_resize()
        };
        let mut sides = vec![
            side("right", Side::Right)
                .top_0()
                .bottom_0()
                .right(-EDGE / 2.)
                .w(EDGE)
                .cursor_ew_resize(),
            corner
                .right_0()
                .bottom_0()
                .size(hit)
                .flex()
                .items_end()
                .justify_end()
                .child(
                    svg()
                        .data(GRIP)
                        .size(size)
                        .text_color(palette(cx).subtle)
                        .when(!is_selected, |grip| {
                            grip.opacity(0.)
                                .group_hover("card", |grip| grip.opacity(1.))
                        }),
                ),
        ];
        if !is_flat {
            let bottom = side("bottom", Side::Bottom)
                .left_0()
                .right_0()
                .bottom(-EDGE / 2.)
                .h(EDGE)
                .cursor_ns_resize();
            sides.insert(1, bottom);
        }
        sides
    }

    fn render_box(&self, cx: &App) -> Option<impl IntoElement + use<>> {
        let drag = self.drag.as_ref()?;
        if !matches!(drag.action, Action::Select { .. } | Action::Mark) {
            return None;
        }
        let Area { x, y, w, h } =
            Area::between(self.view.to_screen(drag.from), self.on_canvas(drag.cursor));
        let colors = palette(cx);
        Some(
            div()
                .absolute()
                .left(px(x as f32))
                .top(px(y as f32))
                .w(px(w as f32))
                .h(px(h as f32))
                .border_1()
                .border_dashed()
                .border_color(colors.box_edge)
                .bg(colors.box_fill),
        )
    }

    fn render_name(&self, index: usize, cx: &Context<Self>) -> AnyElement {
        let scaled = |length: f64| px((length * self.view.zoom) as f32);
        let naming = self.naming.as_ref().filter(|naming| naming.index == index);
        let card = self.cards[index].name.clone();
        let pressed = card.clone();
        let name = div()
            .id("name")
            .flex_none()
            .whitespace_nowrap()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event, window, cx| this.press(&pressed, event, window, cx)),
            );
        if self.cards[index].is_shortcut() {
            let name = div().min_w_0().truncate();
            return name
                .child(self.cards[index].text.clone())
                .into_any_element();
        }
        let Some(naming) = naming else {
            return name
                .child(self.cards[index].title().to_string())
                .on_click(cx.listener(move |this, event, window, cx| {
                    this.click_name(card.clone(), event, window, cx);
                }))
                .into_any_element();
        };
        let paper = cx.theme().background;
        let edge = BoxShadow::new(px(0.), px(0.), paper).spread_radius(scaled(3.0));
        let field = Input::new(&naming.field)
            .id("board-name")
            .aria_label(if self.cards[index].is_document() {
                "Document name"
            } else {
                "Board name"
            })
            .appearance(false)
            .p_0()
            .text_center()
            .text_size(scaled(BOARD_NAME_SIZE))
            .line_height(scaled(LINE_HEIGHT));
        keep_presses(name)
            .relative()
            .h(scaled(LINE_HEIGHT))
            .min_w(scaled(LINE_HEIGHT))
            .px(CARET_WIDTH)
            .bg(paper)
            .shadow(vec![edge])
            .child(div().invisible().child(naming.field.read(cx).value()))
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .child(Styled::h(field, scaled(LINE_HEIGHT))),
            )
            .into_any_element()
    }
}

fn delete_columns(
    root: &Path,
    path: &[String],
    ids: Vec<String>,
) -> (Vec<ColumnChange>, Vec<Column>) {
    let mut folder = root.to_path_buf();
    folder.extend(path);
    let columns = board::open(root, path).map(|contents| contents.columns);
    let columns = columns.unwrap_or_default().into_iter();
    let (mut gone, mut left) = (Vec::new(), Vec::new());
    for column in columns.filter(|column| ids.contains(&column.id)) {
        let change = ColumnChange {
            from: Some(column.clone()),
            to: None,
        };
        let is_empty = column.cards.is_empty();
        if is_empty && board::change(&folder, &[], std::slice::from_ref(&change), &[]).is_ok() {
            gone.push(change);
        } else {
            left.push(column);
        }
    }
    (gone, left)
}

fn cover_all(folder: &Path, names: Vec<String>, covers: &[CoverFile]) -> Covering {
    let cover = |name: String| {
        let board = folder.join(&name);
        let before = board::change_cover(&board, None, covers);
        let (from, result) = match before {
            Ok(before) => (before, Ok(board::read_cover(&board))),
            Err(error) => (Vec::new(), Err(error)),
        };
        let to = covers.to_vec();
        (Covered { name, from, to }, result)
    };
    names.into_iter().map(cover).collect()
}

fn cover_back(folder: &Path, covered: Vec<Covered>) -> Covering {
    let cover = |it: Covered| {
        let board = folder.join(&it.name);
        let result = board::change_cover(&board, Some(&it.from), &it.to);
        let result = result.map(|_| board::read_cover(&board));
        (it, result)
    };
    covered.into_iter().map(cover).collect()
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

fn selection_ring(cx: &App) -> Div {
    div()
        .absolute()
        .inset(-SELECTION_WIDTH)
        .border(SELECTION_WIDTH)
        .border_color(palette(cx).text)
}

fn draw_heading(card: &Placed, editor: Option<&Entity<Editor>>, zoom: f64, cx: &App) -> Div {
    let scaled = |length: f64| px((length * zoom) as f32);
    let ((side, top), (text_size, line_height)) = (HEADING_PADDING, HEADING_SIZE);
    div()
        .w(scaled(card.width))
        .min_h(scaled(line_height + 2.0 * top))
        .py(scaled(top))
        .px(scaled(side))
        .font_family(HEADING_FONT)
        .font_weight(FontWeight::SEMIBOLD)
        .text_size(scaled(text_size))
        .line_height(scaled(line_height))
        .map(|heading| match editor {
            Some(editor) => heading.child(Editor::draw(editor, None, zoom, cx)),
            None => heading.child(PageView::new(&card.page, card.print(), zoom)),
        })
}

fn draw_swatch(card: &Placed, zoom: f64, cx: &App) -> Div {
    let scaled = |length: f64| px((length * zoom) as f32);
    let color = board::parse_color(card.text.trim()).unwrap_or(theme::EMPTY_SWATCH);
    div()
        .w(scaled(card.width))
        .rounded(scaled(4.0))
        .border(BORDER)
        .border_color(cx.theme().border)
        .bg(cx.theme().background)
        .child(
            div()
                .h(scaled(SWATCH_COLOR) - BORDER)
                .rounded_t(scaled(4.0) - BORDER)
                .bg(rgb(color)),
        )
        .child(
            div()
                .h(scaled(SWATCH_NAME) - BORDER)
                .flex()
                .items_center()
                .px(scaled(PADDING))
                .font_family(cx.theme().mono_font_family.clone())
                .text_size(scaled(12.0))
                .line_height(scaled(16.0))
                .text_color(cx.theme().muted_foreground)
                .child(board::write_color(color).to_uppercase()),
        )
}

fn card_box(card: &Placed, editor: Option<&Entity<Editor>>, zoom: f64, cx: &App) -> Div {
    match card.style() {
        Some(Style::Heading) => return draw_heading(card, editor, zoom, cx),
        Some(Style::Swatch) => return draw_swatch(card, zoom, cx),
        _ => {}
    }
    if let Some(link) = &card.link {
        return draw_link(card, link, None, zoom, cx);
    }
    if let Some(file) = &card.file {
        return draw_file(card, file, zoom, cx);
    }
    let scaled = |length: f64| px((length * zoom) as f32);
    let page = editor.map_or(&*card.page, |editor| editor.read(cx).page());
    let padding = if card.is_note && page.is_only_a_table() {
        px(0.)
    } else {
        scaled(PADDING) - BORDER
    };
    paper_box(card, zoom, cx)
        .map(|card_box| match card.height {
            Some(height) if card.is_note => card_box.h(scaled(height)).overflow_hidden(),
            Some(height) => card_box.min_h(scaled(height)),
            None => card_box,
        })
        .p(padding)
        .when(editor.is_some(), |card_box| {
            card_box.border_color(cx.theme().ring)
        })
        .when(card.is_lost, |card_box| {
            card_box.text_color(palette(cx).subtle)
        })
        .when(
            !card.is_note && !card.is_lost && card.paper().is_none(),
            |card_box| card_box.bg(cx.theme().secondary),
        )
        .map(|card_box| {
            if let Some(editor) = editor {
                card_box.child(Editor::draw(editor, card.text_height(), zoom, cx))
            } else if card.is_note {
                card_box.child(PageView::new(&card.page, card.print(), zoom))
            } else {
                card_box.child(card.text.clone())
            }
        })
}

fn draw_picture(
    card: &Placed,
    picture: Picture,
    caption: Option<impl IntoElement>,
    is_selected: bool,
    zoom: f64,
    cx: &App,
) -> Div {
    let scaled = |length: f64| px((length * zoom) as f32);
    let ring = is_selected.then(|| selection_ring(cx));
    let Some(image) = card.image.as_ref() else {
        return div();
    };
    let size = |element: Div| {
        let (width, height) = image.seen_size();
        let height = card.width * height / width;
        element.w(scaled(card.width)).h(scaled(height))
    };
    let shown = match picture {
        Picture::Failed => {
            return card_box(card, None, zoom, cx).relative().children(ring);
        }
        Picture::Loading => size(div()).bg(cx.theme().secondary),
        Picture::Ready(data) => size(div())
            .when_some(card.paper(), |shown, paper| shown.bg(paper.color))
            .child(images::draw(data, &image.edit)),
    };
    div()
        .relative()
        .w(scaled(card.width))
        .child(shown)
        .children(caption)
        .children(ring)
}

fn draw_tile(look: &BoardLook, picture: Picture, size: Pixels, radius: Pixels, cx: &App) -> Div {
    let has_image = look.cover.as_ref().is_some_and(|it| it.image.is_some());
    let tile = div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(size)
        .rounded(radius);
    match picture {
        Picture::Loading if has_image => tile.bg(cx.theme().secondary),
        Picture::Ready(data) if has_image => tile.child(images::draw_cover(data, radius)),
        _ if look.leads == Leads::Nowhere => tile
            .bg(palette(cx).track)
            .child(look.glyph.draw(size / 2., ink_on(look.color))),
        _ => tile
            .bg(rgb(look.color))
            .child(look.glyph.draw(size / 2., ink_on(look.color))),
    }
}

fn draw_icon(
    look: &BoardLook,
    picture: Picture,
    (size, radius): (Pixels, Pixels),
    shadow: Vec<BoxShadow>,
    zoom: f64,
    cx: &App,
) -> Div {
    let tile = draw_tile(look, picture, size, radius, cx).shadow(shadow);
    if look.leads == Leads::Inside {
        return tile;
    }
    let scaled = |length: f64| px((length * zoom) as f32);
    let shade = black().opacity(0.1);
    let arrow = div()
        .id("shortcut")
        .role(Role::Image)
        .aria_label("Shortcut")
        .tooltip(|window, cx| Tooltip::new("Shortcut").build(window, cx))
        .absolute()
        .left(scaled(-4.0))
        .bottom(scaled(-4.0))
        .flex()
        .items_center()
        .justify_center()
        .size(scaled(20.0))
        .rounded(scaled(5.0))
        .bg(cx.theme().background)
        .shadow(vec![
            BoxShadow::new(px(0.), scaled(1.0), shade).blur_radius(scaled(3.0)),
            BoxShadow::new(px(0.), scaled(1.0), shade)
                .blur_radius(scaled(2.0))
                .spread_radius(scaled(-1.0)),
        ])
        .child(
            svg()
                .data(ARROW)
                .size(scaled(14.0))
                .text_color(palette(cx).text),
        );
    div().relative().flex_none().child(tile).child(arrow)
}

fn draw_page(card: &Placed, height: f64, is_selected: bool, zoom: f64, cx: &App) -> Div {
    let scale = height / BOARD_TILE * zoom;
    let scaled = |length: f64| px((length * scale) as f32);
    let colors = palette(cx);
    let paper = card.paper();
    let sheet = if cx.theme().is_dark() {
        colors.button_edge
    } else {
        colors.page
    };
    let layer = |drawing: &'static [u8], color: Hsla| {
        svg()
            .data(drawing)
            .absolute()
            .left(scaled(-PAGE_MARGIN))
            .top(scaled(-PAGE_MARGIN))
            .w(scaled(PAGE_WIDTH + 2.0 * PAGE_MARGIN))
            .h(scaled(BOARD_TILE + 2.0 * PAGE_MARGIN))
            .text_color(color)
    };
    let ink = paper.as_ref().map_or(colors.text, |paper| paper.ink);
    div()
        .relative()
        .flex_none()
        .w(scaled(PAGE_WIDTH))
        .h(scaled(BOARD_TILE))
        .child(layer(PAGE_SHADOW, colors.shade.opacity(0.2)))
        .child(layer(PAGE_SHEET, paper.map_or(sheet, |paper| paper.color)))
        .child(layer(PAGE_FOLD, colors.shade.opacity(0.12)))
        .child(layer(PAGE_MARKS, ink))
        .children(is_selected.then(|| layer(PAGE_EDGE, colors.text)))
}

fn draw_compact(
    card: &Placed,
    picture: Picture,
    name: AnyElement,
    row: Option<f64>,
    is_selected: bool,
    zoom: f64,
    cx: &App,
) -> Div {
    let scaled = |length: f64| px((length * zoom) as f32);
    let (side, radius) = match row {
        Some(_) => (ROW_TILE, 13.0),
        None => (BOARD_TILE, 14.0),
    };
    let icon = match &card.look {
        Some(look) => {
            let ring =
                BoxShadow::new(px(0.), px(0.), palette(cx).text).spread_radius(SELECTION_WIDTH);
            let shadow = is_selected.then_some(ring).into_iter().collect();
            draw_icon(
                look,
                picture,
                (scaled(side), scaled(radius)),
                shadow,
                zoom,
                cx,
            )
        }
        None => div()
            .flex()
            .flex_none()
            .justify_center()
            .w(scaled(side))
            .child(draw_page(card, side, is_selected, zoom, cx)),
    };
    match row {
        Some(width) => draw_row(icon, name, card.detail(), width, zoom, cx),
        None => draw_board(icon, name, card.detail(), zoom, cx),
    }
}

fn draw_board(icon: Div, name: AnyElement, detail: SharedString, zoom: f64, cx: &App) -> Div {
    let scaled = |length: f64| px((length * zoom) as f32);
    div()
        .flex()
        .flex_col()
        .items_center()
        .gap(scaled(8.0))
        .w(scaled(BOARD_WIDTH))
        .p(scaled(4.0))
        .child(icon)
        .child(
            div()
                .flex()
                .flex_col()
                .items_center()
                .w_full()
                .text_center()
                .child(
                    div()
                        .flex()
                        .justify_center()
                        .w_full()
                        .text_size(scaled(BOARD_NAME_SIZE))
                        .line_height(scaled(LINE_HEIGHT))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(name),
                )
                .child(
                    div()
                        .text_size(scaled(12.0))
                        .line_height(scaled(16.0))
                        .text_color(palette(cx).subtle)
                        .child(detail),
                ),
        )
}

fn draw_row(
    icon: Div,
    name: AnyElement,
    detail: SharedString,
    width: f64,
    zoom: f64,
    cx: &App,
) -> Div {
    let scaled = |length: f64| px((length * zoom) as f32);
    div()
        .flex()
        .gap(scaled(15.0))
        .w(scaled(width))
        .min_h(scaled(ROW_HEIGHT))
        .py(scaled(16.0))
        .pr(scaled(16.0))
        .pl(scaled(24.0))
        .bg(palette(cx).tint)
        .child(icon)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .pt(scaled(11.0))
                .child(
                    div()
                        .truncate()
                        .text_size(scaled(BOARD_NAME_SIZE))
                        .line_height(scaled(LINE_HEIGHT))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(name),
                )
                .child(
                    div()
                        .text_size(scaled(12.0))
                        .line_height(scaled(16.0))
                        .text_color(palette(cx).subtle)
                        .child(detail),
                ),
        )
}

pub struct Preview(Placed);

impl Preview {
    pub fn new(card: &Card) -> Self {
        Self(Placed::new(Card {
            position: None,
            width: Some(PREVIEW_WIDTH),
            height: None,
            tags: Vec::new(),
            comment: None,
            is_locked: false,
            ..card.clone()
        }))
    }

    pub fn want(&self, path: PathBuf, scale: f64) -> Option<Want> {
        self.0.want(path, ROW_TILE, scale)
    }

    pub fn picture_file(&self, path: PathBuf) -> PathBuf {
        self.0.picture_file(path)
    }

    pub fn draw(&self, picture: Picture, cx: &App) -> Div {
        draw_still(&self.0, picture, PREVIEW_WIDTH, cx)
    }
}

fn draw_still(card: &Placed, picture: Picture, width: f64, cx: &App) -> Div {
    if card.image.is_some() {
        let caption = draw_caption(card, 1.0, cx);
        return draw_picture(card, picture, caption, false, 1.0, cx);
    }
    if !card.is_compact() {
        return card_box(card, None, 1.0, cx);
    }
    let name = card.title().to_string().into_any_element();
    draw_compact(card, picture, name, Some(width), false, 1.0, cx)
}

fn drop_offset(kind: Kind) -> (f64, f64) {
    match kind {
        Kind::Note | Kind::Todo | Kind::Table => NOTE_DROP_OFFSET,
        Kind::Link => (FILE_DROP_OFFSET.0, LINK_DROP_TOP),
        Kind::Line => (LINE_HALF, LINE_HALF),
        Kind::Column => columns::DROP_OFFSET,
        Kind::Board | Kind::Document => BOARD_DROP_OFFSET,
        Kind::Swatch => SWATCH_DROP_OFFSET,
        Kind::Heading => HEADING_DROP_OFFSET,
    }
}

pub fn draw_draft(kind: Kind, zoom: f64, cx: &App) -> Div {
    let scaled = |length: f64| px((length * zoom) as f32);
    if kind == Kind::Line {
        let line = svg().data(LINE_DRAFT).size_full();
        return div()
            .absolute()
            .left(scaled(-LINE_HALF))
            .top(scaled(-LINE_HALF))
            .size(scaled(2.0 * LINE_HALF))
            .child(line.text_color(palette(cx).line));
    }
    let shade = palette(cx).shade.opacity(0.22);
    let shadow = vec![BoxShadow::new(px(0.), scaled(12.), shade).blur_radius(scaled(28.))];
    let (left, top) = drop_offset(kind);
    if kind == Kind::Column {
        let drawn = columns::draw_draft(zoom, cx).shadow(shadow);
        return drawn.absolute().left(scaled(-left)).top(scaled(-top));
    }
    let card = Placed::new(draft(kind));
    let drawn = if card.is_compact() {
        let name = card.title().to_string().into_any_element();
        draw_compact(&card, Picture::Loading, name, None, false, zoom, cx)
    } else {
        let is_flat = card.is_heading();
        card_box(&card, None, zoom, cx).when(!is_flat, |drawn| drawn.shadow(shadow))
    };
    drawn.absolute().left(scaled(-left)).top(scaled(-top))
}

fn draft(kind: Kind) -> Card {
    let note = |text: &str| Content::Note(text.into());
    let (content, name, style) = match kind {
        Kind::Note | Kind::Link | Kind::Line | Kind::Column => (note(""), "Note.md", None),
        Kind::Todo => (note(board::TODO), "To-do.md", None),
        Kind::Table => (note(board::TABLE), "Table.md", None),
        Kind::Board => (Content::Board(Board::default()), "Untitled", None),
        Kind::Swatch => (note("#A9CDF0"), "Color.md", Some(Style::Swatch)),
        Kind::Document => (note(""), "Document.md", Some(Style::Document)),
        Kind::Heading => (note("Heading"), "Heading.md", Some(Style::Heading)),
    };
    Card {
        name: name.into(),
        content,
        position: None,
        width: (kind == Kind::Heading).then_some(HEADING_WIDTH),
        height: None,
        color: None,
        style,
        tags: Vec::new(),
        comment: None,
        is_locked: false,
    }
}

fn arrange(cards: Vec<Card>, columns: &[Column]) -> Vec<Placed> {
    let mut cards: Vec<_> = cards.into_iter().map(Placed::new).collect();
    stack(&mut cards, columns, &HashSet::new(), None);
    cards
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

#[cfg(test)]
impl Canvas {
    pub fn shown(&self) -> (View, Vec<(String, Spot)>) {
        let cards = self.cards.iter().map(|card| (card.name.clone(), card.spot));
        (self.view, cards.collect())
    }

    pub fn notice(&self) -> Option<SharedString> {
        self.notice.clone()
    }

    pub fn trouble(&self) -> Option<SharedString> {
        self.trouble.clone()
    }

    pub fn aimed_board(&self) -> Option<String> {
        self.drop_board.clone()
    }

    pub fn board_count(&self, name: &str) -> String {
        let look = self
            .index_of(name)
            .and_then(|at| self.cards[at].look.as_ref());
        look.unwrap().count.to_string()
    }

    pub fn note(&self, name: &str) -> (String, Place) {
        let card = &self.cards[self.index_of(name).unwrap()];
        (card.text.clone(), card.place.clone())
    }

    pub fn line_ids(&self) -> Vec<String> {
        self.lines.iter().map(|line| line.id.clone()).collect()
    }

    pub fn grip(&self, name: &str) -> Point<Pixels> {
        let card = self.cards.iter().find(|card| card.name == name).unwrap();
        let at = self.view.to_screen(card.spot);
        let (x, y) = if card.look.is_some() {
            (72., 40.)
        } else if card.place.comment.is_some() {
            (30., 10.)
        } else {
            (10., 10.)
        };
        self.bounds.origin + point(px(at.x as f32 + x), px(at.y as f32 + y))
    }
}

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
impl Canvas {
    pub fn chosen(&self) -> [Vec<String>; 3] {
        [&self.selected, &self.selected_columns, &self.selected_lines]
            .map(|chosen| chosen.iter().cloned().collect())
    }

    pub fn compact(&self, name: &str) -> Option<(String, SharedString, f64, f64)> {
        let card = &self.cards[self.index_of(name)?];
        let area = card.drawn_or_guessed_area();
        let words = (card.title().to_string(), card.detail());
        card.is_compact()
            .then_some((words.0, words.1, area.w, area.h))
    }

    pub fn is_editing_note(&self) -> bool {
        self.editing.is_some()
    }

    pub fn corner(&self) -> Point<Pixels> {
        self.bounds.origin
    }

    pub fn middle_of_line(&self, id: &str) -> (f64, f64) {
        let area = self.line_area(id).unwrap();
        (area.x + area.w / 2.0, area.y + area.h / 2.0)
    }

    pub fn off_center(&self) -> f64 {
        let cards = self.selected_cards().map(Placed::drawn_area);
        let columns = self.chosen_columns().map(|it| self.column_area(it));
        let lines = self.selected_lines.iter();
        let lines = lines.filter_map(|id| self.line_area(id));
        let area = cards.chain(columns).chain(lines).next().unwrap();
        let middle = self.view.to_screen(Spot {
            x: area.x + area.w / 2.0,
            y: area.y + area.h / 2.0,
        });
        let Size { width, height } = self.bounds.size;
        middle.distance(Spot {
            x: f64::from(width) / 2.0,
            y: f64::from(height) / 2.0,
        })
    }
}

#[cfg(test)]
mod tests {
    use std::prelude::v1::test;

    use gpui_kit::test::TestWindowExt;

    use super::*;

    fn card(name: &str, x: f64, y: f64) -> Card {
        Card {
            name: name.into(),
            content: Content::Note("A note".into()),
            position: Some((x, y)),
            width: None,
            height: None,
            color: None,
            style: None,
            tags: Vec::new(),
            comment: None,
            is_locked: false,
        }
    }

    fn open(cx: &mut TestAppContext) -> (Entity<Canvas>, &mut VisualTestContext) {
        cx.update(gpui_kit::init);
        cx.update(crate::note::editor::init);
        let folder = PathBuf::from("no such folder");
        let cards = vec![card("Below.md", 0.0, 0.0), card("Above.md", 100.0, 20.0)];
        let (canvas, cx) = cx.add_window_view(|window, cx| {
            let saver = cx.new(|_| Saver::default());
            let images = cx.new(|_| Images::default());
            Canvas::new(folder.clone(), folder, cards, saver, images, window, cx)
        });
        cx.update(|window, cx| window.render_frame(cx));
        (canvas, cx)
    }

    fn open_images<'a>(
        dir: &tempfile::TempDir,
        spots: &[(&str, i64)],
        cx: &'a mut TestAppContext,
    ) -> (Entity<Canvas>, &'a mut VisualTestContext) {
        cx.update(gpui_kit::init);
        cx.update(crate::note::editor::init);
        let mut moves = Vec::new();
        for (name, x) in spots {
            let photo = image::RgbImage::new(600, 400);
            photo.save(dir.path().join(name)).unwrap();
            moves.push(Move {
                name: (*name).into(),
                x: *x,
                ..Default::default()
            });
        }
        board::save_moves(dir.path(), &moves).unwrap();
        let folder = dir.path().to_path_buf();
        let cards = board::read(&folder).unwrap();
        let (canvas, cx) = cx.add_window_view(|window, cx| {
            let saver = cx.new(|_| Saver::default());
            let images = cx.new(|_| Images::default());
            Canvas::new(folder.clone(), folder, cards, saver, images, window, cx)
        });
        cx.update(|window, cx| window.render_frame(cx));
        settle(cx);
        cx.run_until_parked();
        settle(cx);
        (canvas, cx)
    }

    fn photo(dir: &tempfile::TempDir, name: &str) -> PathBuf {
        let path = dir.path().join(name);
        image::RgbImage::new(60, 40).save(&path).unwrap();
        path
    }

    #[test]
    fn a_style_changes_the_size_and_an_unknown_one_does_not() {
        let placed = |style| {
            let sizes = (Some(250.0), Some(90.0));
            Placed::new(Card {
                width: sizes.0,
                height: sizes.1,
                color: Some(0xffd14d),
                style,
                ..card("One.md", 0.0, 0.0)
            })
        };
        let size = |style| {
            let card = placed(style);
            (card.width, card.height, card.paper().is_some())
        };
        assert_eq!(size(None), (250.0, Some(90.0), true));
        assert_eq!(size(Some(Style::Unknown)), (250.0, Some(90.0), true));
        assert_eq!(size(Some(Style::Heading)), (250.0, None, false));
        assert_eq!(size(Some(Style::Swatch)), (SWATCH_WIDTH, None, false));
        let (note, mut heading) = (placed(None), placed(Some(Style::Heading)));
        heading.sit(&note.seat());
        assert!(heading == note);
    }

    #[gpui_kit::test]
    fn dropped_files_land_under_the_cursor_and_are_undone_together(cx: &mut TestAppContext) {
        let outside = tempfile::tempdir().unwrap();
        let (dir, canvas, cx) = open_file("one", None, cx);
        std::fs::write(outside.path().join("Plan.pdf"), "text").unwrap();
        std::fs::create_dir(outside.path().join("Trip")).unwrap();
        let files = [photo(&outside, "a.png"), outside.path().join("Trip")];
        let files = files.into_iter().chain([outside.path().join("Plan.pdf")]);
        let at = point(px(390.), px(280.));
        cx.simulate_event(FileDropEvent::Entered {
            position: at,
            paths: ExternalPaths(files.collect()),
        });
        cx.simulate_event(FileDropEvent::Pending { position: at });
        cx.simulate_event(FileDropEvent::Submit { position: at });
        cx.run_until_parked();

        assert_eq!(selected(&canvas, cx), ["Plan.pdf", "a.png"]);
        let spots = |canvas: &Canvas| {
            let spot = |name| canvas.cards[canvas.index_of(name).unwrap()].spot;
            (spot("a.png"), spot("Plan.pdf"))
        };
        let (a, b) = (Spot { x: 200.0, y: 200.0 }, Spot { x: 520.0, y: 200.0 });
        assert_eq!(canvas.read_with(cx, |canvas, _| spots(canvas)), (a, b));
        let notice = canvas.read_with(cx, |canvas, _| canvas.notice()).unwrap();
        assert!(notice.ends_with("Left out: Trip"), "{notice}");
        assert_eq!(board::read(dir.path()).unwrap().len(), 3);
        assert!(outside.path().join("a.png").exists());

        keys("secondary-z", cx);
        assert_eq!(board::read(dir.path()).unwrap().len(), 1);
        keys("secondary-y", cx);
        assert_eq!(board::read(dir.path()).unwrap().len(), 3);
        assert_eq!(canvas.read_with(cx, |canvas, _| spots(canvas)), (a, b));
    }

    #[gpui_kit::test]
    fn a_click_follows_the_links_of_a_note(cx: &mut TestAppContext) {
        let text = "[Web page](https://example.com/a)\n\n[File link](file:///C:/a.exe)\n\nplain";
        let (_dir, canvas, cx) = open_file(text, None, cx);
        canvas.update(cx, |canvas, _| canvas.cards[0].set_text(text.into()));
        settle(cx);
        let links = canvas.read_with(cx, |canvas, _| canvas.cards[0].page.link_spots());
        let (web, file) = (links[0], links[1]);
        let away = web + point(px(40.), px(0.));
        cx.update(|window, cx| window.drag(web, away, cx));
        assert_eq!(cx.opened_url(), None);
        settle(cx);
        let web = canvas.read_with(cx, |canvas, _| canvas.cards[0].page.link_spots()[0]);
        cx.simulate_click(web, Modifiers::shift());
        assert_eq!(cx.opened_url(), None);
        cx.simulate_click(web, Modifiers::default());
        assert_eq!(cx.opened_url().as_deref(), Some("https://example.com/a"));
        assert!(canvas.read_with(cx, |canvas, _| canvas.notice()).is_none());
        settle(cx);
        cx.simulate_click(file + (web - links[0]), Modifiers::default());
        assert!(canvas.read_with(cx, |canvas, _| canvas.notice()).is_some());
        assert_eq!(cx.opened_url().as_deref(), Some("https://example.com/a"));
    }

    #[gpui_kit::test]
    fn a_double_click_opens_files_and_links_outside(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        cx.update(crate::note::editor::init);
        let dir = tempfile::tempdir().unwrap();
        let files = [
            ("Plan.pdf", "text"),
            ("Setup.exe", "text"),
            ("Site.link", "URL=https://example.com/a"),
            ("Trap.link", "URL=file:///C:/Windows/calc.exe"),
        ];
        let mut moves = Vec::new();
        for (index, (name, text)) in files.into_iter().enumerate() {
            std::fs::write(dir.path().join(name), text).unwrap();
            moves.push(Move {
                name: name.into(),
                y: 100 * index as i64,
                ..Default::default()
            });
        }
        board::save_moves(dir.path(), &moves).unwrap();
        let folder = dir.path().to_path_buf();
        let cards = board::read(&folder).unwrap();
        let (canvas, cx) = cx.add_window_view(|window, cx| {
            let saver = cx.new(|_| Saver::default());
            let images = cx.new(|_| Images::default());
            Canvas::new(folder.clone(), folder, cards, saver, images, window, cx)
        });
        cx.update(|window, cx| window.render_frame(cx));
        let open = |name: &str, cx: &mut VisualTestContext| {
            let at = canvas.read_with(cx, |canvas, _| canvas.grip(name));
            double_click(at, cx);
            cx.run_until_parked();
        };
        open("Trap.link", cx);
        assert_eq!(cx.opened_url(), None);
        assert!(canvas.read_with(cx, |canvas, _| canvas.notice()).is_some());
        open("Site.link", cx);
        assert_eq!(cx.opened_url().as_deref(), Some("https://example.com/a"));

        open("Setup.exe", cx);
        cx.simulate_prompt_answer("Cancel");
        cx.run_until_parked();
        assert_eq!(cx.opened_path(), None);
        open("Plan.pdf", cx);
        assert_eq!(cx.opened_path(), Some(dir.path().join("Plan.pdf")));
        open("Setup.exe", cx);
        assert_eq!(cx.opened_path(), Some(dir.path().join("Plan.pdf")));
        cx.simulate_prompt_answer("Open");
        cx.run_until_parked();
        assert_eq!(cx.opened_path(), Some(dir.path().join("Setup.exe")));
    }

    #[gpui_kit::test]
    fn images_and_files_are_pasted_at_the_cursor(cx: &mut TestAppContext) {
        let outside = tempfile::tempdir().unwrap();
        let (dir, canvas, cx) = open_file("one", None, cx);
        let bytes = |format| {
            let mut bytes = std::io::Cursor::new(Vec::new());
            let picture = image::RgbImage::new(60, 40);
            picture.write_to(&mut bytes, format).unwrap();
            bytes.into_inner()
        };
        let png = gpui_kit::Image::from_bytes(ImageFormat::Png, bytes(image::ImageFormat::Png));
        let bmp = gpui_kit::Image::from_bytes(ImageFormat::Bmp, bytes(image::ImageFormat::Bmp));
        let files = ExternalPaths(vec![photo(&outside, "a.png")].into());
        let copied = [
            ClipboardEntry::Image(png),
            ClipboardEntry::Image(bmp),
            ClipboardEntry::ExternalPaths(files),
        ];
        cx.simulate_click(point(px(600.), px(400.)), Modifiers::default());
        for entry in copied {
            let text = ClipboardString::new("text".into());
            let entries = vec![entry, ClipboardEntry::String(text)];
            cx.write_to_clipboard(ClipboardItem { entries });
            keys("secondary-v", cx);
        }
        let cards = board::read(dir.path()).unwrap();
        let names: Vec<_> = cards.iter().map(|card| card.name.as_str()).collect();
        let pasted = ["Pasted image.png", "Pasted image 2.png", "a.png"];
        assert_eq!(names[..3], pasted);
        for card in &cards[..3] {
            assert!(matches!(card.content, Content::Image(_)));
            assert_eq!(card.position, Some((410.0, 320.0)));
        }
        assert_eq!(selected(&canvas, cx), ["a.png"]);

        let address = "https://example.com/a\n";
        cx.write_to_clipboard(ClipboardItem::new_string(address.into()));
        keys("secondary-v", cx);
        assert_eq!(selected(&canvas, cx), ["example.com.link"]);
        let cards = board::read(dir.path()).unwrap();
        assert_eq!(cards[3].position, Some((410.0, 336.0)));
        keys("secondary-z", cx);
        assert_eq!(board::read(dir.path()).unwrap().len(), 4);
    }

    #[gpui_kit::test]
    fn text_is_pasted_as_a_note_at_the_cursor(cx: &mut TestAppContext) {
        let (dir, canvas, cx) = open_file("one", None, cx);
        let paste = |text: &str, html: Option<&str>, cx: &mut VisualTestContext| {
            crate::note::editor::COPIED.set(html.map(Into::into));
            cx.write_to_clipboard(ClipboardItem::new_string(text.into()));
            keys("secondary-v", cx);
        };
        let read = |name: &str| std::fs::read_to_string(dir.path().join(name)).unwrap();
        cx.simulate_click(point(px(600.), px(400.)), Modifiers::default());
        paste(" \n\t\n", Some("<p><b> </b></p>"), cx);
        assert_eq!(board::read(dir.path()).unwrap().len(), 1);

        paste("two\n\nthree", None, cx);
        assert_eq!(read("Note 2.md"), "two\n\nthree");
        assert_eq!(selected(&canvas, cx), ["Note 2.md"]);
        let cards = board::read(dir.path()).unwrap();
        assert_eq!(cards[0].position, Some((410.0, 330.0)));
        assert_eq!(cards[0].width, Some(300.0));

        let html = "<p>x <b>bold</b></p><ul><li>one</li></ul>";
        paste("x bold\none", Some(html), cx);
        assert_eq!(read("Note 3.md"), "x **bold**\n\n- one");
        assert_eq!(selected(&canvas, cx), ["Note 3.md"]);

        keys("secondary-z", cx);
        assert!(!dir.path().join("Note 3.md").exists());
        assert!(dir.path().join("Note 2.md").exists());
        let trashed = std::fs::read_dir(dir.path().join(".mosa/trash")).unwrap();
        let mut texts = trashed
            .filter_map(|it| std::fs::read_to_string(it.unwrap().path().join("Note 3.md")).ok());
        assert!(texts.any(|text| text == "x **bold**\n\n- one"));
        keys("secondary-shift-z", cx);
        assert_eq!(read("Note 3.md"), "x **bold**\n\n- one");
    }

    #[gpui_kit::test]
    fn an_image_keeps_its_proportions(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let (canvas, cx) = open_images(&dir, &[("a.png", 0)], cx);
        let mut drag = |x: f64, y: f64, dx: f32, dy: f32| {
            let from = point(px(x as f32 + 40.), px(y as f32 + 40.));
            cx.update(|window, cx| window.drag(from, from + point(px(dx), px(dy)), cx));
            cx.run_until_parked();
            settle(cx);
            let area = canvas.read_with(cx, |canvas, _| canvas.cards[0].drawn_area());
            assert_eq!(size_on_disk(&dir), (Some(area.w), None));
            (area.w, area.h)
        };
        assert_eq!(drag(300.0, 50.0, 60.0, 0.0), (360.0, 240.0));
        assert_eq!(drag(100.0, 240.0, 0.0, 40.0), (420.0, 280.0));
        assert_eq!(drag(416.0, 276.0, -90.0, -100.0), (330.0, 220.0));
        assert_eq!(drag(330.0, 50.0, -900.0, 0.0).0, MIN_IMAGE_WIDTH);
        cx.simulate_keystrokes("secondary-z");
        cx.run_until_parked();
        assert_eq!(size_on_disk(&dir), (Some(330.0), None));
    }

    #[gpui_kit::test]
    fn only_the_images_near_the_view_are_loaded(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let (canvas, cx) = open_images(&dir, &[("a.png", 0), ("b.jpg", 9000)], cx);
        let ready = |cx: &mut VisualTestContext| {
            canvas.read_with(cx, |canvas, cx| {
                assert_eq!(canvas.cards[0].drawn_height, 200.0);
                let images = canvas.images.read(cx);
                ["a.png", "b.jpg"].map(|name| {
                    let picture = images.picture(&dir.path().join(name));
                    matches!(picture, Picture::Ready(_))
                })
            })
        };
        assert_eq!(ready(cx), [true, false]);
        canvas.update(cx, |canvas, cx| {
            canvas.view.corner.x = 8900.0;
            cx.notify();
        });
        settle(cx);
        cx.run_until_parked();
        assert_eq!(ready(cx), [true, true]);
    }

    fn spot(canvas: &Entity<Canvas>, index: usize, cx: &mut VisualTestContext) -> (f64, f64) {
        canvas.read_with(cx, |canvas, _| {
            let spot = canvas.cards[index].spot;
            (spot.x, spot.y)
        })
    }

    fn scroll(cx: &mut VisualTestContext, at: Point<Pixels>, y: f32, control: bool) {
        cx.simulate_event(ScrollEvent {
            position: at,
            delta: ScrollDelta::Pixels(point(px(0.), px(y))),
            modifiers: Modifiers {
                control,
                ..Default::default()
            },
            ..Default::default()
        });
    }

    fn open_file<'a>(
        text: &str,
        height: Option<f64>,
        cx: &'a mut TestAppContext,
    ) -> (tempfile::TempDir, Entity<Canvas>, &'a mut VisualTestContext) {
        cx.update(gpui_kit::init);
        cx.update(crate::note::editor::init);
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("Note.md"), text).unwrap();
        let mut note = card("Note.md", 0.0, 0.0);
        note.height = height;
        let (folder, cards) = (dir.path().to_path_buf(), vec![note]);
        let (canvas, cx) = cx.add_window_view(|window, cx| {
            let saver = cx.new(|_| Saver::default());
            let images = cx.new(|_| Images::default());
            Canvas::new(folder.clone(), folder, cards, saver, images, window, cx)
        });
        cx.update(|window, cx| window.render_frame(cx));
        (dir, canvas, cx)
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
        cx.run_until_parked();
        settle(cx);
    }

    fn settle(cx: &mut VisualTestContext) {
        for _ in 0..3 {
            cx.update(|window, cx| {
                window.simulate_next_frame(cx);
                window.render_frame(cx);
            });
        }
    }

    fn on_disk(dir: &tempfile::TempDir) -> String {
        std::fs::read_to_string(dir.path().join("Note.md")).unwrap()
    }

    #[gpui_kit::test]
    fn typing_is_saved_after_a_pause_and_when_leaving(cx: &mut TestAppContext) {
        let (dir, canvas, cx) = open_file("one", None, cx);
        double_click(point(px(300.), px(60.)), cx);
        cx.simulate_input(" \u{f1}");
        cx.run_until_parked();
        assert_eq!(on_disk(&dir), "one");
        cx.executor()
            .advance_clock(std::time::Duration::from_secs(1));
        cx.run_until_parked();
        assert_eq!(on_disk(&dir), "one \u{f1}");

        cx.simulate_input(" **two**");
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        assert_eq!(on_disk(&dir), "one \u{f1} **two**");
        canvas.read_with(cx, |canvas, _| {
            assert!(canvas.editing.is_none());
            assert_eq!(canvas.cards[0].page.shown(), ["one \u{f1} two"]);
        });
    }

    fn typed(text: &str, keys: &[&str], cx: &mut TestAppContext) -> String {
        let (dir, _, cx) = open_file(text, None, cx);
        double_click(point(px(320.), px(60.)), cx);
        settle(cx);
        for key in keys {
            match key.strip_prefix('~') {
                Some(text) => cx.simulate_input(text),
                None => cx.simulate_keystrokes(key),
            }
        }
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        on_disk(&dir)
    }

    #[gpui_kit::test]
    fn formats_are_written_without_seeing_symbols(cx: &mut TestAppContext) {
        let bold = ["ctrl-shift-left", "ctrl-b", "end", "~ !"];
        assert_eq!(typed("one two", &bold, cx), "one **two !**");
        let shift = ["ctrl-shift-left", "ctrl-shift-s", "ctrl-i"];
        assert_eq!(typed("one two", &shift, cx), "one ~~*two*~~");
        assert_eq!(typed("one", &["~ **two** x"], cx), "one **two** x");
        let undone = ["~ two", "ctrl-z", "ctrl-z", "ctrl-shift-z"];
        assert_eq!(typed("one", &undone, cx), "one two");
    }

    #[gpui_kit::test]
    fn keys_move_the_caret_and_change_the_lines(cx: &mut TestAppContext) {
        let lines = [
            "enter", "~- two", "enter", "tab", "~three", "up", "home", "~x",
        ];
        assert_eq!(typed("one", &lines, cx), "one\n\n- xtwo\n  - three");
        let heading = ["ctrl-alt-1", "enter", "ctrl-shift-9", "~do"];
        assert_eq!(typed("one", &heading, cx), "# one\n\n- [ ] do");
        let words = [
            "shift-home",
            "ctrl-c",
            "right",
            "ctrl-v",
            "ctrl-a",
            "ctrl-x",
            "~z",
            "ctrl-v",
        ];
        assert_eq!(typed("**a** b", &words, cx), "z**a** b**a** b");
        let table = "| a | b |\n| --- | --- |\n| c | d |";
        let cells = ["tab", "~x", "tab", "tab", "tab", "~y", "down", "~end"];
        let filled = "| a | x |\n| --- | --- |\n| c | d |\n| y |  |\n\nend";
        assert_eq!(typed(table, &["home", "tab", "home"], cx), table);
        assert_eq!(
            typed(table, &["ctrl-home", "tab", "~x"], cx),
            table.replace('b', "x")
        );
        assert_eq!(
            typed(table, &[&["ctrl-home"], &cells[..]].concat(), cx),
            filled
        );
    }

    #[gpui_kit::test]
    fn pasting_keeps_the_formats(cx: &mut TestAppContext) {
        let html = "<p>x <b>bold</b> <a href=\"https://a.com\">link</a></p><ul><li>one</li></ul>";
        let line = "<b>bold</b>";
        let mut paste = |text: &str, html: &str, keys: &[&str]| {
            crate::note::editor::COPIED.set(Some(html.into()));
            cx.write_to_clipboard(ClipboardItem::new_string("plain".into()));
            typed(text, &[&["secondary-end"], keys].concat(), cx)
        };
        let whole = "one x **bold** [link](https://a.com)\n\n- one";
        assert_eq!(paste("one ", html, &["secondary-v"]), whole);
        assert_eq!(paste("one ", line, &["secondary-v"]), "one **bold**");
        assert_eq!(paste("one ", html, &["secondary-shift-v"]), "one plain");
        assert_eq!(paste("one ", html, &["secondary-v", "secondary-z"]), "one ");
        assert_eq!(
            paste("```\none\n```", line, &["secondary-v"]),
            "```\noneplain\n```"
        );
        let table = "|a|b|\n|-|-|\n|c|d|";
        assert_eq!(
            paste(table, line, &["secondary-v"]),
            "|a|b|\n|-|-|\n|c|d**bold**|"
        );
        assert_eq!(
            paste(table, html, &["secondary-v"]),
            "|a|b|\n|-|-|\n|c|dplain|"
        );
        let (title, item) = ("<h2>T <i>x</i></h2>", "<ul><li>one <b>b</b></li></ul>");
        let seen = [
            paste("one ", title, &["secondary-v"]),
            paste("one ", item, &["secondary-v"]),
            paste("- one", item, &["secondary-v"]),
            paste("- one", item, &["enter", "secondary-v"]),
            paste("- one", html, &["enter", "secondary-v"]),
            paste("", title, &["secondary-v"]),
            paste(table, title, &["secondary-v"]),
            paste(table, item, &["secondary-v"]),
        ];
        let wanted = [
            "one T *x*",
            "one one **b**",
            "- oneone **b**",
            "- one\n- one **b**",
            "- one\n- x **bold** [link](https://a.com)\n\n  - one",
            "## T *x*",
            "|a|b|\n|-|-|\n|c|dT *x*|",
            "|a|b|\n|-|-|\n|c|done **b**|",
        ];
        assert_eq!(seen, wanted);
    }

    #[gpui_kit::test]
    fn an_accent_is_composed_before_it_is_written(cx: &mut TestAppContext) {
        let (dir, canvas, cx) = open_file("one", None, cx);
        double_click(point(px(320.), px(60.)), cx);
        settle(cx);
        let editor = canvas.read_with(cx, |canvas, _| {
            canvas.editing.as_ref().unwrap().editor.clone()
        });
        cx.update(|window, cx| {
            editor.update(cx, |editor, cx| {
                editor.replace_and_mark_text_in_range(None, "\u{b4}", None, window, cx);
                assert_eq!(editor.marked_text_range(window, cx), Some(3..4));
                editor.replace_text_in_range(None, "\u{e1}", window, cx);
                assert_eq!(editor.marked_text_range(window, cx), None);
            });
        });
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        assert_eq!(on_disk(&dir), "one\u{e1}");
    }

    #[gpui_kit::test]
    fn a_task_is_checked_with_a_click(cx: &mut TestAppContext) {
        let text = "Before\r\n\r\n* [ ] one\r\n* [X] **two**\r\n\r\n<!-- kept -->\r\n";
        let (dir, canvas, cx) = open_file(text, None, cx);
        canvas.update(cx, |canvas, _| {
            canvas.cards[0].set_text(text.replace("\r\n", "\n"))
        });
        settle(cx);
        let boxes = canvas.read_with(cx, |canvas, _| canvas.cards[0].page.task_spots());
        cx.simulate_click(boxes[0], Modifiers::default());
        cx.simulate_click(boxes[1], Modifiers::default());
        let is_free = canvas.read_with(cx, |canvas, _| {
            canvas.editing.is_none() && canvas.drag.is_none() && canvas.selected.is_empty()
        });
        assert!(is_free);
        cx.run_until_parked();
        let both = text.replace("[ ]", "[x]").replace("[X]", "[ ]");
        assert_eq!(on_disk(&dir), both);

        std::fs::write(dir.path().join("Note.md"), "- [ ] another\n").unwrap();
        cx.simulate_click(boxes[0], Modifiers::default());
        cx.run_until_parked();
        assert_eq!(on_disk(&dir), "- [ ] another\n");
        canvas.read_with(cx, |canvas, _| {
            assert_eq!(canvas.cards[0].page.shown(), ["another"]);
        });
    }

    #[gpui_kit::test]
    fn opens_with_the_text_on_disk_and_leaves_it_alone(cx: &mut TestAppContext) {
        let (dir, canvas, cx) = open_file("from disk\r\nand\nmixed  \n", None, cx);
        double_click(point(px(60.), px(60.)), cx);
        assert!(canvas.read_with(cx, |canvas, _| canvas.is_editing(0)));
        cx.simulate_click(point(px(700.), px(500.)), Modifiers::default());
        cx.run_until_parked();

        assert!(canvas.read_with(cx, |canvas, _| canvas.editing.is_none()));
        assert_eq!(on_disk(&dir), "from disk\r\nand\nmixed  \n");
    }

    #[gpui_kit::test]
    fn selecting_text_does_not_move_the_card(cx: &mut TestAppContext) {
        let (dir, canvas, cx) = open_file("one two three", None, cx);
        double_click(point(px(60.), px(60.)), cx);
        cx.update(|window, cx| window.drag(point(px(53.), px(62.)), point(px(330.), px(62.)), cx));
        cx.simulate_input("all");
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();

        assert_eq!(on_disk(&dir), "all");
        assert_eq!(spot(&canvas, 0, cx), (0.0, 0.0));
    }

    #[gpui_kit::test]
    fn a_note_opens_after_the_changes_that_wait(cx: &mut TestAppContext) {
        let (dir, canvas, cx) = open_file("one", None, cx);
        let file = dir.path().join("Note.md");
        canvas.update_in(cx, |canvas, window, cx| {
            canvas.saver.update(cx, |saver, cx| {
                let work = move || std::fs::write(file, "corrected").unwrap();
                saver.run(work, |(), _, _| {}, window, cx);
            });
            canvas.open_note(0, None, window, cx);
            assert!(canvas.editing.is_none());
        });
        cx.run_until_parked();
        assert!(canvas.read_with(cx, |canvas, _| canvas.is_editing(0)));
        cx.simulate_keystrokes("end");
        cx.simulate_input("!");
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        assert!(canvas.read_with(cx, |canvas, cx| canvas.saver.read(cx).conflict().is_none()));
        assert_eq!(on_disk(&dir), "corrected!");
    }

    fn conflict(
        cx: &mut TestAppContext,
    ) -> (tempfile::TempDir, Entity<Canvas>, &mut VisualTestContext) {
        let (dir, canvas, cx) = open_file("one", None, cx);
        double_click(point(px(300.), px(60.)), cx);
        std::fs::write(dir.path().join("Note.md"), "theirs").unwrap();
        cx.simulate_input(" two");
        cx.executor()
            .advance_clock(std::time::Duration::from_secs(1));
        cx.run_until_parked();
        cx.simulate_input(" three");
        assert_eq!(on_disk(&dir), "theirs");
        (dir, canvas, cx)
    }

    fn after_conflict(
        dir: &tempfile::TempDir,
        canvas: &Entity<Canvas>,
        cx: &mut VisualTestContext,
    ) {
        cx.run_until_parked();
        let shown = canvas.read_with(cx, |canvas, cx| {
            assert!(canvas.saver.read(cx).conflict().is_none());
            canvas.cards[0].text.clone()
        });
        assert_eq!(on_disk(dir), shown);
        double_click(point(px(300.), px(60.)), cx);
        cx.simulate_input("!");
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        assert_eq!(on_disk(dir), format!("{shown}!"));
    }

    #[gpui_kit::test]
    fn a_conflict_can_keep_what_was_typed(cx: &mut TestAppContext) {
        let (dir, canvas, cx) = conflict(cx);
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.click("keep-mine", cx);
        });
        cx.run_until_parked();
        assert_eq!(on_disk(&dir), "one two three");
        after_conflict(&dir, &canvas, cx);
    }

    #[gpui_kit::test]
    fn a_conflict_can_use_the_file(cx: &mut TestAppContext) {
        let (dir, canvas, cx) = conflict(cx);
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.click("use-file", cx);
        });
        cx.run_until_parked();
        assert_eq!(on_disk(&dir), "theirs");
        after_conflict(&dir, &canvas, cx);
    }

    fn refresh(canvas: &Entity<Canvas>, cards: Vec<Card>, cx: &mut VisualTestContext) {
        canvas.update(cx, |canvas, cx| canvas.refresh(cards, cx));
        cx.update(|window, cx| window.render_frame(cx));
    }

    #[gpui_kit::test]
    fn a_dragged_card_stays_under_the_cursor_while_the_others_change(cx: &mut TestAppContext) {
        let (canvas, cx) = open(cx);
        let press = |at| MouseDownEvent {
            position: at,
            button: MouseButton::Left,
            click_count: 1,
            ..Default::default()
        };
        let follow = |x, cx: &mut VisualTestContext| {
            cx.simulate_event(MouseMoveEvent {
                position: point(px(x), px(100.)),
                pressed_button: Some(MouseButton::Left),
                ..Default::default()
            });
        };
        let at = canvas.read_with(cx, |canvas, _| canvas.grip("Above.md"));
        cx.simulate_event(press(at));
        follow(500., cx);
        let held = canvas.read_with(cx, |canvas, _| canvas.shown().1[1].clone());
        assert_eq!(held.0, "Above.md");

        refresh(
            &canvas,
            vec![
                card("Above.md", 1.0, 1.0),
                card("New.md", 600.0, 0.0),
                card("Below.md", 7.0, 8.0),
            ],
            cx,
        );
        let shown = canvas.read_with(cx, |canvas, _| canvas.shown().1);
        assert_eq!(shown[0], held);
        assert_eq!(shown[2].1, Spot { x: 7.0, y: 8.0 });

        refresh(&canvas, vec![card("Below.md", 9.0, 9.0)], cx);
        follow(530., cx);
        let shown = canvas.read_with(cx, |canvas, _| canvas.shown().1);
        assert_eq!(shown[0].1, held.1.moved(30.0, 0.0));
        assert_eq!(shown[1].1, Spot { x: 9.0, y: 9.0 });
    }

    #[gpui_kit::test]
    fn an_edited_note_is_left_alone_and_view_and_selection_stay(cx: &mut TestAppContext) {
        let (dir, canvas, cx) = open_file("one", None, cx);
        double_click(point(px(300.), px(60.)), cx);
        cx.simulate_input(" two");
        let view = canvas.read_with(cx, |canvas, _| canvas.view);
        let mut note = card("Note.md", 50.0, 50.0);
        note.content = Content::Note("theirs".into());
        refresh(&canvas, vec![card("New.md", 0.0, 300.0), note.clone()], cx);
        cx.simulate_input(" three");
        canvas.read_with(cx, |canvas, _| {
            assert!(canvas.is_editing(1));
            assert_eq!(canvas.view, view);
            assert_eq!(canvas.cards[1].spot, Spot { x: 0.0, y: 0.0 });
        });

        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        assert_eq!(on_disk(&dir), "one two three");
        assert_eq!(selected(&canvas, cx), ["Note.md"]);
        refresh(&canvas, vec![note], cx);
        assert_eq!(spot(&canvas, 0, cx), (50.0, 50.0));
        assert_eq!(selected(&canvas, cx), ["Note.md"]);
        refresh(&canvas, vec![card("New.md", 0.0, 300.0)], cx);
        assert!(selected(&canvas, cx).is_empty());
    }

    #[gpui_kit::test]
    fn the_same_cards_are_not_drawn_again(cx: &mut TestAppContext) {
        let (canvas, cx) = open(cx);
        let drawn = std::rc::Rc::new(std::cell::Cell::new(0));
        let count = drawn.clone();
        cx.update(|_, cx| {
            cx.observe(&canvas, move |_, _| count.set(count.get() + 1))
                .detach();
        });
        let same = || vec![card("Below.md", 0.0, 0.0), card("Above.md", 100.0, 20.0)];
        refresh(&canvas, same(), cx);
        assert_eq!(drawn.get(), 0);
        refresh(&canvas, vec![card("Below.md", 0.0, 0.0)], cx);
        assert_eq!(drawn.get(), 1);
    }

    #[gpui_kit::test]
    fn a_conflict_with_a_deleted_note_can_let_it_go(cx: &mut TestAppContext) {
        let (dir, canvas, cx) = conflict(cx);
        std::fs::remove_file(dir.path().join("Note.md")).unwrap();
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.click("use-file", cx);
        });
        cx.run_until_parked();
        assert!(canvas.read_with(cx, |canvas, cx| canvas.saver.read(cx).conflict().is_none()));
        refresh(&canvas, Vec::new(), cx);
        assert!(canvas.read_with(cx, |canvas, _| canvas.cards.is_empty()));
    }

    #[gpui_kit::test]
    fn the_board_follows_the_caret(cx: &mut TestAppContext) {
        let (_dir, canvas, cx) = open_file("one", None, cx);
        double_click(point(px(300.), px(60.)), cx);
        let before = canvas.read_with(cx, |canvas, _| canvas.view.corner.y);
        cx.simulate_input(&"\n".repeat(200));
        settle(cx);
        let corner = canvas.read_with(cx, |canvas, _| canvas.view.corner.y);
        assert!(corner > before + 2000.0, "{corner}");
    }

    #[gpui_kit::test]
    fn a_fixed_height_scrolls_but_control_always_zooms(cx: &mut TestAppContext) {
        let text = "line\n".repeat(60);
        let (_dir, canvas, cx) = open_file(&text, Some(200.0), cx);
        let at = point(px(60.), px(60.));
        double_click(at, cx);
        let view = canvas.read_with(cx, |canvas, _| canvas.view);
        settle(cx);
        let caret = |cx: &mut VisualTestContext| {
            settle(cx);
            canvas.read_with(cx, |canvas, cx| {
                let editing = canvas.editing.as_ref().unwrap();
                editing.editor.read(cx).caret().unwrap().top()
            })
        };
        let top = caret(cx);
        scroll(cx, at, -100.0, false);
        assert_eq!(canvas.read_with(cx, |canvas, _| canvas.view), view);
        assert_eq!(caret(cx), top - px(100.));
        scroll(cx, at, 100.0, true);
        assert!(canvas.read_with(cx, |canvas, _| canvas.view.zoom) > view.zoom);
    }

    #[gpui_kit::test]
    fn dragging_five_times_follows_the_cursor(cx: &mut TestAppContext) {
        let (canvas, cx) = open(cx);
        let mut from = point(px(150.), px(70.));
        for step in 1..=5 {
            let to = from + point(px(31.), px(22.));
            cx.update(|window, cx| window.drag(from, to, cx));
            let moved = f64::from(step);
            assert_eq!(
                spot(&canvas, 1, cx),
                (100.0 + 30.0 * moved, 20.0 + 20.0 * moved)
            );
            from = to;
        }
        assert_eq!(spot(&canvas, 0, cx), (0.0, 0.0));
    }

    #[gpui_kit::test]
    fn a_dropped_card_ignores_the_mouse(cx: &mut TestAppContext) {
        let (canvas, cx) = open(cx);
        cx.update(|window, cx| window.drag(point(px(150.), px(70.)), point(px(250.), px(90.)), cx));
        cx.simulate_mouse_move(point(px(400.), px(400.)), None, Modifiers::default());
        assert_eq!(spot(&canvas, 1, cx), (200.0, 40.0));
    }

    #[gpui_kit::test]
    fn dragging_keeps_up_with_zoom_and_pan(cx: &mut TestAppContext) {
        let (canvas, cx) = open(cx);
        let start = point(px(150.), px(70.));
        scroll(cx, start, 200.0, true);
        let zoom = canvas.read_with(cx, |canvas, _| canvas.view.zoom);
        assert!(zoom > 1.5);

        cx.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
        let to = start + point(px(90.), px(60.));
        cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::default());
        scroll(cx, to, -120.0, false);
        let expected = (100.0 + 90.0 / zoom, 20.0 + (60.0 + 120.0) / zoom);
        assert_eq!(
            spot(&canvas, 1, cx),
            (expected.0.round(), expected.1.round())
        );
        cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
        assert_eq!(spot(&canvas, 1, cx), (150.0, 120.0));
    }

    fn selected(canvas: &Entity<Canvas>, cx: &mut VisualTestContext) -> Vec<String> {
        canvas.read_with(cx, |canvas, _| {
            let mut names: Vec<_> = canvas.selected.iter().cloned().collect();
            names.sort();
            names
        })
    }

    fn size_on_disk(dir: &tempfile::TempDir) -> (Option<f64>, Option<f64>) {
        let card = &board::read(dir.path()).unwrap()[0];
        (card.width, card.height)
    }

    #[gpui_kit::test]
    fn the_sides_change_the_size(cx: &mut TestAppContext) {
        let text = "word ".repeat(30);
        let (dir, canvas, cx) = open_file(text.trim(), None, cx);
        let shown = |cx: &mut VisualTestContext| {
            cx.update(|window, cx| window.render_frame(cx));
            cx.run_until_parked();
            canvas.read_with(cx, |canvas, _| canvas.cards[0].drawn_area())
        };
        let drag = |x: f64, y: f64, dx: f32, dy: f32, cx: &mut VisualTestContext| {
            let from = point(px(x as f32 + 40.), px(y as f32 + 40.));
            cx.update(|window, cx| window.drag(from, from + point(px(dx), px(dy)), cx));
        };
        let start = shown(cx);
        drag(start.w, 20.0, 0.0, 30.0, cx);
        shown(cx);
        assert_eq!(size_on_disk(&dir), (None, None));

        drag(start.w, 20.0, -100.0, 30.0, cx);
        let narrow = shown(cx);
        assert_eq!(narrow.w, 200.0);
        assert_eq!(size_on_disk(&dir), (Some(200.0), None));

        drag(50.0, narrow.h, 40.0, 25.0, cx);
        let tall = shown(cx);
        assert_eq!((tall.w, tall.h), (200.0, narrow.h + 25.0));
        assert_eq!(size_on_disk(&dir), (Some(200.0), Some(tall.h)));

        drag(tall.w - 4.0, tall.h - 4.0, -500.0, -900.0, cx);
        let least = shown(cx);
        assert_eq!((least.w, least.h), (MIN_WIDTH, MIN_HEIGHT));
        assert_eq!(size_on_disk(&dir), (Some(MIN_WIDTH), Some(MIN_HEIGHT)));
        assert_eq!(spot(&canvas, 0, cx), (0.0, 0.0));
    }

    #[gpui_kit::test]
    fn a_note_grows_only_if_its_text_used_to_fit(cx: &mut TestAppContext) {
        let (dir, canvas, cx) = open_file("one", Some(100.0), cx);
        let resized = Move {
            name: "Note.md".into(),
            height: Some(Height::Fixed(100)),
            ..Default::default()
        };
        board::save_moves(dir.path(), &[resized]).unwrap();
        let mut type_lines = |count: usize| {
            double_click(point(px(300.), px(60.)), cx);
            cx.simulate_input(&"\n".repeat(count));
            settle(cx);
            settle(cx);
            cx.simulate_input("end");
            cx.simulate_keystrokes("escape");
            cx.run_until_parked();
            settle(cx);
            let height = canvas.read_with(cx, |canvas, _| canvas.cards[0].drawn_height);
            (size_on_disk(&dir).1, height)
        };
        assert_eq!(type_lines(2), (Some(100.0), 100.0));
        assert_eq!(
            type_lines(6),
            (None, 9.0 * LINE_HEIGHT + 8.0 * 8.0 + 2.0 * PADDING)
        );
        assert!(on_disk(&dir).ends_with("end"));
    }

    #[gpui_kit::test]
    fn a_cut_note_keeps_its_height(cx: &mut TestAppContext) {
        let (dir, canvas, cx) = open_file(&"line\n".repeat(20), Some(100.0), cx);
        double_click(point(px(60.), px(60.)), cx);
        cx.simulate_input("\n\n\n");
        settle(cx);
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        let height = canvas.read_with(cx, |canvas, _| canvas.cards[0].height);
        assert_eq!(height, Some(100.0));
        assert!(!dir.path().join("board.json").exists());
    }

    #[gpui_kit::test]
    fn cards_out_of_view_come_back(cx: &mut TestAppContext) {
        let (canvas, cx) = open(cx);
        let at = point(px(500.), px(400.));
        let in_view = |cx: &mut VisualTestContext| {
            cx.update(|window, cx| window.render_frame(cx));
            canvas.read_with(cx, |canvas, _| [0, 1].map(|index| canvas.is_in_view(index)))
        };
        assert_eq!(in_view(cx), [true, true]);
        scroll(cx, at, -5000.0, false);
        assert_eq!(in_view(cx), [false, false]);
        scroll(cx, at, 5000.0, false);
        assert_eq!(in_view(cx), [true, true]);
        cx.simulate_click(point(px(150.), px(70.)), Modifiers::default());
        assert_eq!(selected(&canvas, cx), ["Above.md"]);
    }

    #[gpui_kit::test]
    fn selected_cards_move_together(cx: &mut TestAppContext) {
        let (dir, canvas, cx) = open_three(cx);
        let spots = |cx: &mut VisualTestContext| {
            cx.run_until_parked();
            let cards = board::read(dir.path()).unwrap();
            let saved: Vec<_> = cards.iter().map(|card| card.position.unwrap()).collect();
            let shown: Vec<_> = (0..3).map(|index| spot(&canvas, index, cx)).collect();
            assert_eq!(saved, shown);
            shown
        };
        let (a, b) = (point(px(60.), px(60.)), point(px(60.), px(160.)));
        cx.simulate_click(a, Modifiers::default());
        cx.simulate_click(b, Modifiers::shift());
        cx.simulate_modifiers_change(Modifiers::default());
        cx.update(|window, cx| window.drag(b, b + point(px(33.), px(-7.)), cx));
        assert_eq!(spots(cx), [(30.0, -10.0), (30.0, 90.0), (0.0, 200.0)]);

        cx.simulate_keystrokes("right down shift-left shift-up");
        assert_eq!(spots(cx), [(15.0, -25.0), (15.0, 75.0), (0.0, 200.0)]);

        cx.simulate_click(point(px(80.), px(140.)), Modifiers::default());
        assert_eq!(selected(&canvas, cx), ["B.md"]);
        cx.simulate_keystrokes("escape right");
        assert_eq!(spots(cx), [(15.0, -25.0), (15.0, 75.0), (0.0, 200.0)]);
    }

    #[gpui_kit::test]
    fn a_drag_that_ends_in_the_same_place_changes_nothing(cx: &mut TestAppContext) {
        let (dir, canvas, cx) = open_three(cx);
        let before = layout(&dir);
        let (a, b) = (point(px(60.), px(60.)), point(px(60.), px(160.)));
        cx.simulate_click(a, Modifiers::default());
        cx.simulate_click(b, Modifiers::shift());
        cx.simulate_modifiers_change(Modifiers::default());
        cx.update(|window, cx| window.drag(b, b + point(px(4.), px(-4.)), cx));
        cx.run_until_parked();
        assert_eq!(spot(&canvas, 0, cx), (0.0, 0.0));
        assert_eq!(selected(&canvas, cx), ["A.md", "B.md"]);
        assert_eq!(layout(&dir), before);
    }

    #[gpui_kit::test]
    fn clicks_and_keys_choose_the_cards(cx: &mut TestAppContext) {
        let (canvas, cx) = open(cx);
        let (above, below) = (point(px(150.), px(70.)), point(px(50.), px(50.)));
        let shift = Modifiers {
            shift: true,
            ..Default::default()
        };
        cx.simulate_click(above, Modifiers::default());
        cx.simulate_click(below, shift);
        assert_eq!(selected(&canvas, cx), ["Above.md", "Below.md"]);
        cx.simulate_click(above, shift);
        assert_eq!(selected(&canvas, cx), ["Below.md"]);
        cx.simulate_keystrokes("escape");
        assert!(selected(&canvas, cx).is_empty());
        cx.simulate_keystrokes("secondary-a");
        assert_eq!(selected(&canvas, cx), ["Above.md", "Below.md"]);
        cx.simulate_click(point(px(700.), px(500.)), Modifiers::default());
        assert!(selected(&canvas, cx).is_empty());
        assert_eq!(spot(&canvas, 0, cx), (0.0, 0.0));
    }

    #[gpui_kit::test]
    fn a_box_selects_what_it_touches(cx: &mut TestAppContext) {
        let (canvas, cx) = open(cx);
        for zoom in [0.0, 200.0, -500.0] {
            scroll(cx, point(px(0.), px(0.)), zoom, true);
            cx.simulate_modifiers_change(Modifiers::default());
            cx.update(|window, cx| window.render_frame(cx));
            let view = canvas.read_with(cx, |canvas, _| canvas.view);
            let at = |x, y| {
                let spot = view.to_screen(Spot { x, y });
                point(px(spot.x as f32), px(spot.y as f32))
            };
            let mut select = |from, to| {
                cx.update(|window, cx| window.drag(from, to, cx));
                selected(&canvas, cx)
            };
            assert_eq!(select(at(-30.0, 90.0), at(30.0, 40.0)), ["Below.md"]);
            assert!(select(at(-30.0, 90.0), at(30.0, 46.0)).is_empty());
            assert_eq!(
                select(at(-30.0, 90.0), at(120.0, 30.0)),
                ["Above.md", "Below.md"]
            );
            assert_eq!(select(at(420.0, 90.0), at(390.0, 30.0)), ["Above.md"]);
        }
        assert!(canvas.read_with(cx, |canvas, _| canvas.drag.is_none()));
    }

    fn open_three(
        cx: &mut TestAppContext,
    ) -> (tempfile::TempDir, Entity<Canvas>, &mut VisualTestContext) {
        cx.update(gpui_kit::init);
        cx.update(crate::note::editor::init);
        let dir = tempfile::tempdir().unwrap();
        let mut moves = Vec::new();
        for (name, y) in [("A.md", 0), ("B.md", 100), ("C.md", 200)] {
            std::fs::write(dir.path().join(name), "A note").unwrap();
            moves.push(Move {
                name: name.into(),
                y,
                ..Default::default()
            });
        }
        board::save_moves(dir.path(), &moves).unwrap();
        let folder = dir.path().to_path_buf();
        let cards = board::read(&folder).unwrap();
        let (canvas, cx) = cx.add_window_view(|window, cx| {
            let saver = cx.new(|_| Saver::default());
            let images = cx.new(|_| Images::default());
            Canvas::new(folder.clone(), folder, cards, saver, images, window, cx)
        });
        cx.update(|window, cx| window.render_frame(cx));
        (dir, canvas, cx)
    }

    #[gpui_kit::test]
    fn all_the_selected_cards_go_to_the_trash(cx: &mut TestAppContext) {
        let (dir, canvas, cx) = open_three(cx);
        let before = std::fs::read(dir.path().join("board.json")).unwrap();
        cx.update(|window, cx| window.drag(point(px(20.), px(20.)), point(px(60.), px(150.)), cx));
        cx.run_until_parked();
        assert_eq!(selected(&canvas, cx), ["A.md", "B.md"]);
        assert_eq!(
            std::fs::read(dir.path().join("board.json")).unwrap(),
            before
        );

        cx.simulate_keystrokes("delete");
        cx.run_until_parked();
        let left = board::read(dir.path()).unwrap();
        assert_eq!(left.len(), 1);
        assert_eq!(left[0].name, "C.md");
        assert_eq!(board::read_trash(dir.path()).unwrap().len(), 2);
        assert!(selected(&canvas, cx).is_empty());
    }

    fn layout(dir: &tempfile::TempDir) -> String {
        std::fs::read_to_string(dir.path().join("board.json")).unwrap()
    }

    fn all_spots(canvas: &Entity<Canvas>, cx: &mut VisualTestContext) -> Vec<(f64, f64)> {
        (0..3).map(|index| spot(canvas, index, cx)).collect()
    }

    fn keys(keys: &str, cx: &mut VisualTestContext) {
        cx.simulate_keystrokes(keys);
        cx.run_until_parked();
        cx.update(|window, cx| window.render_frame(cx));
    }

    fn view(canvas: &Entity<Canvas>, cx: &mut VisualTestContext) -> View {
        canvas.read_with(cx, |canvas, _| canvas.view)
    }

    #[gpui_kit::test]
    fn the_keys_go_back_to_full_size_and_fit_the_board(cx: &mut TestAppContext) {
        let (dir, canvas, cx) = open_three(cx);
        let before = layout(&dir);
        cx.simulate_click(point(px(700.), px(500.)), Modifiers::default());
        let size = canvas.read_with(cx, |canvas, _| canvas.bounds.size);
        let middle = Spot {
            x: f64::from(size.width) / 2.0,
            y: f64::from(size.height) / 2.0,
        };
        for wheel in [-200., 150.] {
            scroll(cx, point(px(30.), px(500.)), wheel, true);
            cx.simulate_modifiers_change(Modifiers::default());
            let old = view(&canvas, cx);
            assert_ne!(old.zoom, 1.0);
            keys("secondary-0", cx);
            let new = view(&canvas, cx);
            assert!((new.zoom - 1.0).abs() < 1e-9);
            assert!(old.to_canvas(middle).distance(new.to_canvas(middle)) < 1e-6);
        }

        for key in ["shift-1", "!"] {
            let away = View {
                corner: Spot { x: 9e4, y: -9e4 },
                zoom: 2.0,
            };
            canvas.update(cx, |canvas, cx| canvas.look_from(away, cx));
            keys(key, cx);
            let view = view(&canvas, cx);
            for area in canvas.read_with(cx, |canvas, _| canvas.areas()) {
                let start = view.to_screen(Spot {
                    x: area.x,
                    y: area.y,
                });
                let end = view.to_screen(Spot {
                    x: area.x + area.w,
                    y: area.y + area.h,
                });
                assert!(start.x >= FIT - 1e-6 && start.y >= FIT - 1e-6);
                assert!(end.x <= middle.x * 2.0 - FIT + 1e-6);
                assert!(end.y <= middle.y * 2.0 - FIT + 1e-6);
            }
        }
        assert_eq!(layout(&dir), before);
        assert!(!canvas.read_with(cx, |canvas, _| canvas.can_travel(Way::Undo)));

        keys("secondary-a delete", cx);
        let empty = view(&canvas, cx);
        keys("shift-1", cx);
        assert_eq!(view(&canvas, cx), empty);
    }

    #[gpui_kit::test]
    fn the_zoom_keys_write_in_a_note_that_is_edited(cx: &mut TestAppContext) {
        let (_dir, canvas, cx) = open_three(cx);
        scroll(cx, point(px(0.), px(0.)), -100., true);
        cx.simulate_modifiers_change(Modifiers::default());
        settle(cx);
        let at = canvas.read_with(cx, |canvas, _| canvas.grip("A.md"));
        double_click(at, cx);
        settle(cx);
        let before = view(&canvas, cx);
        cx.simulate_input("!");
        keys("secondary-0 shift-1 !", cx);
        assert_eq!(view(&canvas, cx), before);
        assert!(canvas.read_with(cx, |canvas, _| canvas.is_occupied()));
    }

    #[gpui_kit::test]
    fn moves_and_sizes_are_undone_and_repeated(cx: &mut TestAppContext) {
        let (dir, canvas, cx) = open_three(cx);
        let mut seen = vec![(layout(&dir), all_spots(&canvas, cx))];
        let a = point(px(60.), px(60.));
        let corner = canvas.read_with(cx, |canvas, _| {
            let area = canvas.cards[2].drawn_area();
            let at = canvas.view.to_screen(Spot {
                x: area.x + area.w - 4.0,
                y: area.y + area.h - 4.0,
            });
            point(px(at.x as f32), px(at.y as f32))
        });
        cx.update(|window, cx| window.drag(corner, corner + point(px(-60.), px(30.)), cx));
        cx.run_until_parked();
        seen.push((layout(&dir), all_spots(&canvas, cx)));
        cx.simulate_click(a, Modifiers::default());
        cx.simulate_click(point(px(60.), px(160.)), Modifiers::shift());
        cx.simulate_modifiers_change(Modifiers::default());
        cx.update(|window, cx| window.drag(a, a + point(px(33.), px(-7.)), cx));
        cx.run_until_parked();
        seen.push((layout(&dir), all_spots(&canvas, cx)));
        keys("right", cx);
        seen.push((layout(&dir), all_spots(&canvas, cx)));

        for redo in ["secondary-shift-z", "secondary-y"] {
            for state in seen.iter().rev().skip(1) {
                keys("secondary-z", cx);
                assert_eq!(&(layout(&dir), all_spots(&canvas, cx)), state);
            }
            keys("secondary-z", cx);
            for state in seen.iter().skip(1) {
                keys(redo, cx);
                assert_eq!(&(layout(&dir), all_spots(&canvas, cx)), state);
            }
        }
        keys("secondary-z secondary-z secondary-z", cx);
        assert_eq!((layout(&dir), all_spots(&canvas, cx)), seen[0]);
        let size = canvas.read_with(cx, |canvas, _| {
            (canvas.cards[2].width, canvas.cards[2].height)
        });
        assert_eq!(size, (CARD_WIDTH, None));
        assert!(canvas.read_with(cx, |canvas, _| canvas.notice.is_none()));
    }

    #[gpui_kit::test]
    fn a_new_change_after_undoing_wins(cx: &mut TestAppContext) {
        let (dir, canvas, cx) = open_three(cx);
        cx.simulate_click(point(px(60.), px(60.)), Modifiers::default());
        cx.simulate_keystrokes("right right secondary-z down");
        cx.run_until_parked();
        assert_eq!(spot(&canvas, 0, cx), (5.0, 5.0));
        assert_eq!(
            board::read(dir.path()).unwrap()[0].position,
            Some((5.0, 5.0))
        );
        keys("secondary-shift-z", cx);
        assert_eq!(spot(&canvas, 0, cx), (5.0, 5.0));
        keys("secondary-z secondary-z", cx);
        assert_eq!(spot(&canvas, 0, cx), (0.0, 0.0));
        assert!(canvas.read_with(cx, |canvas, _| canvas.notice.is_none()));
    }

    #[gpui_kit::test]
    fn undoing_never_discards_a_change_from_outside(cx: &mut TestAppContext) {
        let (dir, canvas, cx) = open_three(cx);
        cx.simulate_click(point(px(60.), px(160.)), Modifiers::default());
        keys("right secondary-a right", cx);
        let moved = |name: &str, x| Move {
            name: name.into(),
            x,
            ..Default::default()
        };
        board::save_moves(dir.path(), &[moved("C.md", 900)]).unwrap();
        let theirs = layout(&dir);
        keys("secondary-z", cx);
        assert_eq!(layout(&dir), theirs);
        assert_eq!(
            all_spots(&canvas, cx),
            [(5.0, 0.0), (10.0, 100.0), (5.0, 200.0)]
        );
        let notice = canvas.read_with(cx, |canvas, _| canvas.notice()).unwrap();
        assert!(
            notice.contains("Couldn't undo: C.md was changed"),
            "{notice}"
        );
        keys("secondary-shift-z", cx);
        assert_eq!(layout(&dir), theirs);
    }

    #[gpui_kit::test]
    fn the_text_of_a_note_has_its_own_history(cx: &mut TestAppContext) {
        let (dir, canvas, cx) = open_file("one", None, cx);
        cx.simulate_click(point(px(60.), px(60.)), Modifiers::default());
        keys("right", cx);
        double_click(point(px(300.), px(60.)), cx);
        cx.simulate_input("!");
        keys("secondary-z secondary-z escape", cx);
        assert_eq!(on_disk(&dir), "one");
        assert_eq!(spot(&canvas, 0, cx), (5.0, 0.0));
        keys("secondary-z", cx);
        assert_eq!(spot(&canvas, 0, cx), (0.0, 0.0));
    }

    #[gpui_kit::test]
    fn a_note_that_grew_goes_back_to_its_height(cx: &mut TestAppContext) {
        let (dir, canvas, cx) = open_file("one", Some(100.0), cx);
        let resized = Move {
            name: "Note.md".into(),
            height: Some(Height::Fixed(100)),
            ..Default::default()
        };
        board::save_moves(dir.path(), &[resized]).unwrap();
        double_click(point(px(300.), px(60.)), cx);
        cx.simulate_input(&"\n".repeat(9));
        settle(cx);
        settle(cx);
        keys("escape", cx);
        assert_eq!(size_on_disk(&dir).1, None);
        keys("secondary-z", cx);
        assert_eq!(size_on_disk(&dir).1, Some(100.0));
        let height = canvas.read_with(cx, |canvas, _| canvas.cards[0].height);
        assert_eq!(height, Some(100.0));
    }
}

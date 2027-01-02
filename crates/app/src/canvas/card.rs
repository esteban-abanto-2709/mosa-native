use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Arc;

use board::{Board, Card, Column, Content, Cover, Image, Link, Original, Place, Shortcut, Style};
use gpui_kit::*;

use super::columns::{Slot, stack};
use super::files::{FILE_HEIGHT, guessed_link_height};
use super::geometry::{Area, Spot};
use super::history::Seat;
use super::sheet::document_name;
use super::{caption, player};
use crate::i18n::tr;
use crate::icons::Glyph;
use crate::images::Want;
use crate::note::{LINE_HEIGHT, Page, Print, TEXT_SIZE};
use crate::saver::File;
use crate::theme::{self, Paper};

pub(super) const CARD_WIDTH: f64 = 300.0;
pub(super) const BOARD_WIDTH: f64 = 144.0;
const BOARD_HEIGHT: f64 = 124.0;
pub(super) const BOARD_TILE: f64 = 72.0;
pub(super) const PAGE_WIDTH: f64 = 56.0;
pub(super) const ROW_HEIGHT: f64 = 92.0;
pub(super) const ROW_TILE: f64 = 60.0;
pub(super) const BOARD_NAME_SIZE: f64 = 15.0;
pub(super) const HEADING_PADDING: (f64, f64) = (2.0, 4.0);
pub(super) const SWATCH_WIDTH: f64 = 144.0;
pub(super) const SWATCH_COLOR: f64 = 112.0;
pub(super) const SWATCH_NAME: f64 = 32.0;
pub(super) const PADDING: f64 = 12.0;
const LETTER_WIDTH: f64 = 7.0;

#[derive(PartialEq)]
pub(super) struct Placed {
    pub(super) name: String,
    pub(super) text: String,
    pub(super) page: Arc<Page>,
    pub(super) is_note: bool,
    pub(super) look: Option<BoardLook>,
    pub(super) image: Option<Image>,
    pub(super) link: Option<Link>,
    pub(super) file: Option<board::File>,
    pub(super) source: Option<File>,
    pub(super) is_renaming: bool,
    pub(super) is_lost: bool,
    pub(super) has_copies: bool,
    pub(super) spot: Spot,
    pub(super) width: f64,
    pub(super) height: Option<f64>,
    pub(super) drawn_height: f64,
    pub(super) place: Place,
    pub(super) slot: Option<Slot>,
}

#[derive(PartialEq)]
pub(super) struct BoardLook {
    pub(super) count: Option<(usize, usize)>,
    pub(super) glyph: Glyph,
    pub(super) color: u32,
    pub(super) cover: Option<Cover>,
    pub(super) leads: Leads,
}

#[derive(PartialEq)]
pub(super) enum Leads {
    Inside,
    To { path: Vec<String>, folder: PathBuf },
    Nowhere,
}

impl BoardLook {
    pub(super) fn new(board: Board, color: Option<u32>, leads: Leads) -> Self {
        Self {
            count: Some((board.boards, board.cards)),
            glyph: Glyph::new(board.icon.as_deref()),
            color: color.unwrap_or(theme::BOARD),
            cover: board.cover,
            leads,
        }
    }

    fn of_shortcut(original: Option<Original>) -> Self {
        let Some(original) = original else {
            return Self {
                count: None,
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
    pub(super) fn new(card: Card) -> Self {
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
            Content::Synced(None) => (tr!("card-note-not-found").into(), false),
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

    pub(super) fn set_text(&mut self, text: String) {
        if self.is_note {
            self.page = Arc::new(Page::new(text.trim_end()));
        }
        self.text = text;
    }

    pub(super) fn seat(&self) -> Seat {
        Seat {
            spot: self.spot,
            place: self.place.clone(),
        }
    }

    pub(super) fn sit(&mut self, seat: &Seat) {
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

    pub(super) fn wear(&mut self, place: &Place) {
        self.place.wear(place);
        self.fit();
    }

    pub(super) fn is_synced(&self) -> bool {
        self.is_lost || self.source.is_some()
    }

    pub(super) fn takes_tags(&self) -> bool {
        self.source.is_some() || board::takes_tags(&self.name)
    }

    pub(super) fn set_slot(&mut self, slot: Option<Slot>) {
        if self.slot != slot {
            self.slot = slot;
            self.fit();
        }
    }

    pub(super) fn is_hidden(&self) -> bool {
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

    pub(super) fn picture_file(&self, file: PathBuf) -> PathBuf {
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

    pub(super) fn want(&self, file: PathBuf, tile: f64, scale: f64) -> Option<Want> {
        let path = self.picture_file(file);
        let Some(look) = &self.look else {
            return Some(Want::new(path, self.image.as_ref()?, self.width * scale));
        };
        let image = look.cover.as_ref()?.image.as_ref()?;
        let width = tile * (image.width / image.height).max(1.0);
        Some(Want::new(path, image, width * scale))
    }

    pub(super) fn style(&self) -> Option<Style> {
        self.place.style.filter(|_| self.is_note)
    }

    pub(super) fn is_heading(&self) -> bool {
        self.style() == Some(Style::Heading)
    }

    pub(super) fn is_swatch(&self) -> bool {
        self.style() == Some(Style::Swatch)
    }

    pub(super) fn is_document(&self) -> bool {
        self.style() == Some(Style::Document)
    }

    pub(super) fn tile(&self) -> Option<f64> {
        let page = self.is_document().then_some(PAGE_WIDTH);
        page.or(self.look.as_ref().map(|_| BOARD_TILE))
    }

    pub(super) fn is_compact(&self) -> bool {
        self.tile().is_some()
    }

    pub(super) fn shows_text(&self) -> bool {
        self.is_note && !self.is_swatch() && !self.is_document()
    }

    pub(super) fn title(&self) -> &str {
        if self.is_document() {
            let source = self.source.as_ref();
            return document_name(source.map_or(&self.name, |it| &it.name));
        }
        &self.text
    }

    pub(super) fn detail(&self) -> SharedString {
        if let Some(look) = &self.look {
            return match look.count {
                Some((boards, cards)) => count_label(boards, cards, 0),
                None => tr!("card-board-not-found"),
            };
        }
        tr!("card-words", count = self.page.words())
    }

    pub(super) fn is_board(&self) -> bool {
        { self.look.as_ref() }.is_some_and(|look| look.leads == Leads::Inside)
    }

    pub(super) fn is_shortcut(&self) -> bool {
        self.look.is_some() && !self.is_board()
    }

    pub(super) fn takes_color(&self) -> bool {
        !self.is_heading() && !self.is_swatch() && !self.is_shortcut() && !self.is_lost
    }

    pub(super) fn is_audio(&self) -> bool {
        self.file.is_some() && board::is_audio(&self.name)
    }

    pub(super) fn paper(&self) -> Option<Paper> {
        let color = self.place.color.filter(|_| self.takes_color());
        color.map(Paper::new)
    }

    pub(super) fn print(&self) -> Print {
        Print {
            paper: self.paper(),
            is_heading: self.is_heading(),
            is_document: false,
        }
    }

    pub(super) fn text_height(&self) -> Option<f64> {
        let height = self.height? - 2.0 * PADDING;
        Some(height.max(LINE_HEIGHT))
    }

    pub(super) fn drawn_area(&self) -> Area {
        Area {
            x: self.spot.x,
            y: self.spot.y,
            w: self.width,
            h: self.drawn_height,
        }
    }

    pub(super) fn drawn_or_guessed_area(&self) -> Area {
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

pub fn count_label(boards: usize, cards: usize, documents: usize) -> SharedString {
    let boards = (boards > 0).then(|| tr!("card-boards", count = boards));
    let documents = (documents > 0).then(|| tr!("card-documents", count = documents));
    let is_bare = boards.is_none() && documents.is_none();
    let cards = (cards > 0 || is_bare).then(|| tr!("card-cards", count = cards));
    let counts: Vec<_> = [boards, cards, documents].into_iter().flatten().collect();
    counts.join(", ").into()
}

pub(super) fn arrange(cards: Vec<Card>, columns: &[Column]) -> Vec<Placed> {
    let mut cards: Vec<_> = cards.into_iter().map(Placed::new).collect();
    stack(&mut cards, columns, &HashSet::new(), None);
    cards
}

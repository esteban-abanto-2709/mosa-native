pub mod board_picker;
pub mod colors;
pub mod format_bar;
pub mod icon_picker;

use std::ops::Deref;
use std::time::Duration;

use gpui_kit::base::motion::{Easing, Transition, transition};
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{ActiveTheme, Icon};
use gpui_kit::prelude::*;
use gpui_kit::*;

use board::Weight;

use note::{Format, List};

use self::format_bar::{TextEdit, TextTools};
use crate::i18n::tr;
use crate::icons::{Glyph, logo};
use crate::theme::{Palette, TOOL_NONE, TOOL_PINK, TOOL_TEAL, palette};

pub const WIDTH: Pixels = px(73.);
const LIFT: f32 = 5.0;
const LIFT_TIME: Duration = Duration::from_millis(100);
const SLIDE_TIME: Duration = Duration::from_millis(350);
const SLIDE_EASING: Easing = Easing::CubicBezier {
    x1: 0.2,
    y1: 0.65,
    x2: 0.3,
    y2: 1.0,
};
const STRIKE: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 28" fill="none" stroke="#000" stroke-width="1.8"><path d="M6.5 21.5 25.5 6.5"/></svg>"##;
const ARROW: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 8 16"><path d="M8 0 0 8l8 8z"/></svg>"##;
const BACK: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none" stroke="#000" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round"><path d="M12.5 8h-9M6 5.5 3.5 8 6 10.5"/></svg>"##;
const NOTE_LINES: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 24" fill="none" stroke="#000" stroke-width="1.5" stroke-linecap="round"><path d="M5.75 5.75h20.5M5.75 10.75h20.5M5.75 15.75h18.1"/></svg>"##;

const TODO_LINES: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 24" fill="none" stroke="#000" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><path d="M5.8 7.8l1.5 1.5 3-3M5.8 15.4l1.5 1.5 3-3M14.75 8.15h11.3M14.75 15.75h11.3"/></svg>"##;
const TABLE_GRID: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 24" fill="none" stroke="#000"><path d="M10.5 0v24M21.5 0v24M0 10.5h32M0 17.5h32"/></svg>"##;
const COMMENT: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32" fill="none" stroke="#000" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><path d="M18.25 9.25h-8a2 2 0 0 0-2 2v9a2 2 0 0 0 2 2h2.25L15.75 24.5 19 22.25h3.25a2 2 0 0 0 2-2V16"/><path d="M12 13.75h8M12 17.25h6M24.5 6.75v5.5M21.75 9.5h5.5"/></svg>"##;
const TAGS: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32" fill="none" stroke="#000" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><path d="M16.6 8.25h6.15a1 1 0 0 1 1 1v6.15a1.5 1.5 0 0 1-.44 1.06l-7 7a1.5 1.5 0 0 1-2.12 0l-5.65-5.65a1.5 1.5 0 0 1 0-2.12l7-7a1.5 1.5 0 0 1 1.06-.44z"/><path d="M19.75 12.25h.01" stroke-width="2.6"/></svg>"##;
const UPLOAD: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32" fill="none" stroke="#000" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><path d="M17.8 6.75h-7.3A1.75 1.75 0 0 0 8.75 8.5v15a1.75 1.75 0 0 0 1.75 1.75h11a1.75 1.75 0 0 0 1.75-1.75V12.2z"/><path d="M17.8 6.75v5.45h5.45"/></svg>"##;
const CHAIN: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 24" fill="none" stroke="#000" stroke-linecap="round" stroke-linejoin="round"><g transform="translate(8.44 4.44) scale(.63)" stroke-width="2.35"><path d="M11 14a5 5 0 0 1-.54-7.54l3-3a5 5 0 0 1 7.07 7.07l-.9.9"/><path d="M13 10a5 5 0 0 1 .54 7.54l-3 3a5 5 0 0 1-7.07-7.07l.9-.9"/></g></svg>"##;

const SWATCHES: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32"><path transform="translate(2 1) rotate(-3.2)" d="M1 0h16a1 1 0 0 1 1 1v21a1 1 0 0 1-1 1H1a1 1 0 0 1-1-1V1a1 1 0 0 1 1-1z"/><path transform="translate(12.2 8) rotate(4)" d="M1 0h16a1 1 0 0 1 1 1v21a1 1 0 0 1-1 1H1a1 1 0 0 1-1-1V1a1 1 0 0 1 1-1z"/></svg>"##;
const BACK_SWATCH: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32"><path transform="translate(2 1) rotate(-3.2)" d="M0 1a1 1 0 0 1 1-1h16a1 1 0 0 1 1 1v15H0z"/></svg>"##;
const BACK_NAME: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32"><path transform="translate(2 1) rotate(-3.2)" d="M0 16h18v6a1 1 0 0 1-1 1H1a1 1 0 0 1-1-1z"/></svg>"##;
const FRONT_SWATCH: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32"><path transform="translate(12.2 8) rotate(4)" d="M0 1a1 1 0 0 1 1-1h16a1 1 0 0 1 1 1v15H0z"/></svg>"##;
const FRONT_NAME: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32"><path transform="translate(12.2 8) rotate(4)" d="M0 16h18v6a1 1 0 0 1-1 1H1a1 1 0 0 1-1-1z"/></svg>"##;
const PAGE: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 26 32"><path d="M.85 0H17l9 9v22.15a.85.85 0 0 1-.85.85H.85A.85.85 0 0 1 0 31.15V.85A.85.85 0 0 1 .85 0z"/></svg>"##;
const PAGE_SHADE: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="-4 -4 34 40"><filter id="soft" x="-20%" y="-20%" width="140%" height="140%"><feGaussianBlur stdDeviation="1"/></filter><path d="M.85 1H17l9 9v22.15a.85.85 0 0 1-.85.85H.85A.85.85 0 0 1 0 32.15V1.85A.85.85 0 0 1 .85 1z" filter="url(#soft)"/></svg>"##;
const PAGE_FOLD: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 26 32"><path d="M17 0v8.15c0 .47.38.85.85.85H26z"/></svg>"##;
const PAGE_MARKS: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 26 32"><path d="M5 18v-2h5.5v2h-.8l-.3-1h-.95v3.7l.8.3v.5h-3V21l.8-.3V17H6.1l-.3 1z"/><path d="M13.75 16.75h6.5M13.75 20.25h6.5M5.75 24.75h14.5" fill="none" stroke="#000" stroke-width="1.5" stroke-linecap="round"/></svg>"##;
const DASHES: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 24" fill="none" stroke="#000"><rect x=".5" y=".5" width="31" height="23" stroke-dasharray="2 1.5"/></svg>"##;
const LETTER: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 24"><path d="M10 9.7V6h12v3.7h-1.2c-.3-1.5-.8-2.2-2-2.2h-1.2v8.2c0 .6.3.8 1.7.9V18h-6.6v-1.4c1.4-.1 1.7-.3 1.7-.9V7.5h-1.2c-1.2 0-1.7.7-2 2.2z"/></svg>"##;
const MORE: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 16"><circle cx="9" cy="8" r="2"/><circle cx="16" cy="8" r="2"/><circle cx="23" cy="8" r="2"/></svg>"##;

const EDIT: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32" fill="none" stroke="#000" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><path d="M10.75 11.75v10.5h10.5M6.75 14.25h12v11"/><path d="M17 8.75h3.5a4 4 0 0 1 4 4v3M19.25 6 16.5 8.75l2.75 2.75"/></svg>"##;

const CAPTION: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32" fill="none" stroke="#000" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><path d="M6.75 23.25h18.5M6.75 26.25h16.5"/></svg>"##;
const CAPTION_EDGE: f32 = 18.0;

const LINE: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 28"><path d="M3.3 27.1 25.5 4.9" stroke="#000" stroke-width="1.8" stroke-linecap="round"/><path d="M30.4 0 27.3 8.3 25.4 5 22.1 3.1z"/></svg>"##;
const START: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32"><path d="M8.5 16 15 12v3.1h8.2a.9.9 0 0 1 0 1.8H15V20z"/></svg>"##;
const END: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32"><path d="M23.5 16 17 12v3.1H8.8a.9.9 0 0 0 0 1.8H17V20z"/></svg>"##;
const LABEL: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32" fill="none" stroke="#000" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><path d="M6 16h2.5M23.5 16H26"/><rect x="9.25" y="13.25" width="13.5" height="5.5" rx="1.5" stroke-width="2.5"/></svg>"##;
const DASHED: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32" fill="none" stroke="#000" stroke-width="1.7" stroke-linecap="round" stroke-dasharray="2.5 3"><path d="M7 25 25 7"/></svg>"##;
const WEIGHT: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32" fill="none" stroke="#000" stroke-linecap="round"><path d="M8 8.75h16" stroke-width="1"/><path d="M8 15h16" stroke-width="2"/><path d="M8 22.25h16" stroke-width="3.2"/></svg>"##;
const THIN: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 20 20" stroke="#000"><path d="M2 10h16" stroke-width="1"/></svg>"##;
const MEDIUM: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 20 20" stroke="#000"><path d="M2 10h16" stroke-width="2"/></svg>"##;
const THICK: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 20 20" stroke="#000"><path d="M2 10h16" stroke-width="4"/></svg>"##;

const BOLD: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32" fill="none" stroke="#000" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><path d="M12.5 10.5h4a2.75 2.75 0 0 1 0 5.5h-4zM12.5 16h4.75a2.75 2.75 0 0 1 0 5.5H12.5z" stroke-width="2.3"/></svg>"##;
const ITALIC: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32" fill="none" stroke="#000" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><path d="M14.5 10h5.5M12 22h5.5M17.3 10l-2.6 12" stroke-width="2.1"/></svg>"##;
const STRIKETHROUGH: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32" fill="none" stroke="#000" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><path d="M8 16.25h16"/><path d="M19.5 12.2c-.5-1.5-1.9-2.2-3.6-2.2-2 0-3.5 1-3.5 2.7 0 1.2.7 2 1.8 2.5M12.3 19.5c.5 1.7 2 2.5 3.9 2.5 2.1 0 3.7-1 3.7-2.9 0-.6-.2-1.1-.5-1.5" stroke-width="1.9"/></svg>"##;
const LIST: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32" fill="none" stroke="#000" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><path d="M14.75 11.25h8.5M14.75 16h8.5M14.75 20.75h8.5"/><path d="M9.75 11.25h.01M9.75 16h.01M9.75 20.75h.01" stroke-width="2.8"/></svg>"##;
const NUMBERED: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32" fill="none" stroke="#000" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><path d="M14.75 11.25h8.5M14.75 16h8.5M14.75 20.75h8.5"/><path d="M8.5 10.2 9.9 9.4v4M8.4 18.9c.3-.9 2.4-.8 2.4.4 0 .9-1.3 1.5-2.5 2.7h2.6" stroke-width="1.2"/></svg>"##;
const TODO: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32" fill="none" stroke="#000" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><path d="M7.75 12l1.5 1.5 3-3.25M7.75 20l1.5 1.5 3-3.25M16.25 12h8M16.25 20h8"/></svg>"##;
const INSERT: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32" fill="none" stroke="#000" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><path d="M8 9.25h16M8 13.75h8M8 18.25h8M8 22.75h16M22 13v6M19 16h6"/></svg>"##;
const TEXT_LINK: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32" fill="none" stroke="#000" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><g transform="translate(7 7) scale(.75)"><path d="M11 14a5 5 0 0 1-.54-7.54l3-3a5 5 0 0 1 7.07 7.07l-.9.9"/><path d="M13 10a5 5 0 0 1 .54 7.54l-3 3a5 5 0 0 1-7.07-7.07l.9-.9"/></g></svg>"##;
const TEXT_STYLE: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32"><path transform="translate(-1.5 3.5)" d="M10 9.7V6h12v3.7h-1.2c-.3-1.5-.8-2.2-2-2.2h-1.2v8.2c0 .6.3.8 1.7.9V18h-6.6v-1.4c1.4-.1 1.7-.3 1.7-.9V7.5h-1.2c-1.2 0-1.7.7-2 2.2z"/></svg>"##;

const CAN: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32"><path d="M3.5 4h25l-2.2 24.2a2 2 0 0 1-2 1.8H7.7a2 2 0 0 1-2-1.8z"/></svg>"##;
const CAN_SHADE: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32"><path d="M3.4 6h25.2l-.2 2L4 10.4z"/></svg>"##;
const CAN_LID: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32"><rect x="2" y="3" width="28" height="4" rx="1"/></svg>"##;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Note,
    Link,
    Todo,
    Table,
    Line,
    Board,
    Column,
    Swatch,
    Document,
    Heading,
}

impl Kind {
    const FIRST: [Kind; 7] = [
        Kind::Note,
        Kind::Link,
        Kind::Todo,
        Kind::Line,
        Kind::Board,
        Kind::Column,
        Kind::Table,
    ];
    const MORE: [Kind; 3] = [Kind::Swatch, Kind::Document, Kind::Heading];

    pub fn id(self) -> &'static str {
        match self {
            Kind::Note => "Note",
            Kind::Link => "Link",
            Kind::Todo => "To-do",
            Kind::Table => "Table",
            Kind::Line => "Line",
            Kind::Board => "Board",
            Kind::Column => "Column",
            Kind::Swatch => "Color",
            Kind::Document => "Document",
            Kind::Heading => "Heading",
        }
    }

    pub fn label(self) -> SharedString {
        match self {
            Kind::Note => tr!("tool-note"),
            Kind::Link => tr!("tool-link"),
            Kind::Todo => tr!("tool-to-do"),
            Kind::Table => tr!("tool-table"),
            Kind::Line => tr!("tool-line"),
            Kind::Board => tr!("tool-board"),
            Kind::Column => tr!("tool-column"),
            Kind::Swatch => tr!("tool-color"),
            Kind::Document => tr!("tool-document"),
            Kind::Heading => tr!("tool-heading"),
        }
    }
}

pub struct Tool {
    pub kind: Kind,
    pub pressed_at: Point<Pixels>,
    pub cursor: Point<Pixels>,
    pub is_dragged: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum CardAction {
    ConvertToBoard,
    ConvertToDocument,
    ConvertToHeading,
    ConvertToNote,
    CreateShortcut,
    CreateSynced,
    FindOriginal,
}

impl CardAction {
    fn id(self) -> &'static str {
        match self {
            CardAction::ConvertToBoard => "Convert to Board",
            CardAction::ConvertToDocument => "Convert to Document",
            CardAction::ConvertToHeading => "Convert to Heading",
            CardAction::ConvertToNote => "Convert to Note",
            CardAction::CreateShortcut => "Create a Shortcut to This Board",
            CardAction::CreateSynced => "Create Synced Copy",
            CardAction::FindOriginal => "Find Original Board",
        }
    }

    pub fn label(self) -> SharedString {
        match self {
            CardAction::ConvertToBoard => tr!("card-convert-to-board"),
            CardAction::ConvertToDocument => tr!("card-convert-to-document"),
            CardAction::ConvertToHeading => tr!("card-convert-to-heading"),
            CardAction::ConvertToNote => tr!("card-convert-to-note"),
            CardAction::CreateShortcut => tr!("card-create-a-shortcut-to-this-board"),
            CardAction::CreateSynced => tr!("card-create-synced-copy"),
            CardAction::FindOriginal => tr!("card-find-original-board"),
        }
    }

    fn icon(self) -> &'static str {
        match self {
            CardAction::ConvertToBoard => "icons/layout-dashboard.svg",
            CardAction::ConvertToDocument => "icons/file-text.svg",
            CardAction::ConvertToHeading => "icons/heading.svg",
            CardAction::ConvertToNote => "icons/sticky-note.svg",
            CardAction::CreateShortcut => "icons/square-arrow-out-up-right.svg",
            CardAction::CreateSynced => "icons/copy.svg",
            CardAction::FindOriginal => "icons/locate-fixed.svg",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum LineEdit {
    Start,
    End,
    Label,
    Dashed,
    Weight(Weight),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LineTools {
    pub has_start: bool,
    pub has_end: bool,
    pub shows_label: Option<bool>,
    pub is_dashed: bool,
    pub weight: Weight,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct CardTools {
    pub text: Option<TextTools>,
    pub line: Option<LineTools>,
    pub locks: Option<bool>,
    pub can_restack: bool,
    pub takes_color: bool,
    pub actions: Vec<CardAction>,
    pub can_sync: bool,
    pub color: Option<u32>,
    pub board_icon: Option<Glyph>,
    pub has_only_images: bool,
    pub can_edit_image: bool,
    pub loops: Option<bool>,
    pub takes_tags: bool,
    pub takes_comment: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Menu {
    Color,
    Icon,
    Tags,
    Comment,
    CardMore,
    CreateMore,
    Weight,
    TextStyle,
    TextLink,
    TextMore,
    Insert,
}

pub struct Bar {
    pub top: Pixels,
    pub cards: Option<CardTools>,
    pub last_cards: CardTools,
    pub hovered: Option<Kind>,
    pub open: Option<(Menu, AnyElement)>,
    pub is_sheet: bool,
}

impl Bar {
    fn count(&self) -> (usize, usize, usize, f32) {
        let Some(tools) = &self.cards else {
            return (Kind::FIRST.len() + 2, 0, 1, 22.0);
        };
        let named = [
            tools.takes_color,
            tools.board_icon.is_some(),
            tools.takes_tags,
            tools.takes_comment,
            tools.can_edit_image,
            tools.can_edit_image,
            tools.loops.is_some(),
        ];
        let named = named.into_iter().filter(|is_shown| *is_shown).count();
        let line = tools
            .line
            .map_or(0, |line| 4 + usize::from(line.shows_label.is_some()));
        let (text, rich) = tools
            .text
            .as_ref()
            .map_or((0, 0), |text| (if text.is_in_table { 6 } else { 2 }, 7));
        if self.is_sheet {
            return (text, rich, 1, 26.0);
        }
        (1 + named + line + text, rich, 1, 25.0)
    }

    fn popover(&mut self, menu: Menu) -> Option<Deferred> {
        let (_, content) = self.open.take_if(|(open, _)| *open == menu)?;
        Some(deferred(content))
    }
}

pub enum ToolEvent {
    Hover(Kind, bool),
    Press(Kind, Point<Pixels>),
    Create(Kind),
    Upload,
    Loop,
    CreateMore,
    Color,
    Icon,
    Tags,
    Comment,
    CardMore,
    Act(CardAction),
    Line(LineEdit),
    BringToFront,
    SendToBack,
    Lock,
    Weight,
    EditImage,
    Caption,
    Text(TextEdit),
    TextStyle,
    TextLink,
    TextMore,
    Insert,
    PickBoard,
    Back,
    Trash,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Fit {
    Full,
    Compact,
    Bare,
    Tight,
}

impl Fit {
    fn new(room: Pixels, bar: &Bar) -> Self {
        let (named, rich, small, rest) = bar.count();
        let fits = |fit: &Self| {
            let (above, below) = fit.padding();
            let around = above + below + px(2.);
            let icon = px(32.) * fit.scale();
            let name = fit.name_size().map_or(px(0.), |size| size + px(6.));
            let named = (around + icon + name) * named as f32;
            let rich = (around + icon) * rich as f32;
            let small = (around + icon / 2.) * small as f32;
            named + rich + small + px(rest) + fit.top() + fit.bottom() <= room
        };
        let fits_all = [Self::Full, Self::Compact, Self::Bare]
            .into_iter()
            .find(fits);
        fits_all.unwrap_or(Self::Tight)
    }

    fn scale(self) -> f32 {
        match self {
            Self::Full => 1.0,
            Self::Compact | Self::Bare => 0.875,
            Self::Tight => 0.75,
        }
    }

    fn padding(self) -> (Pixels, Pixels) {
        match self {
            Self::Full => (px(9.), px(8.)),
            Self::Compact => (px(6.), px(6.)),
            Self::Bare => (px(4.), px(4.)),
            Self::Tight => (px(2.), px(2.)),
        }
    }

    fn name_size(self) -> Option<Pixels> {
        match self {
            Self::Full => Some(px(10.)),
            Self::Compact => Some(px(9.)),
            Self::Bare | Self::Tight => None,
        }
    }

    fn top(self) -> Pixels {
        px(if self == Self::Full { 10. } else { 6. })
    }

    fn bottom(self) -> Pixels {
        px(if self == Self::Full { 20. } else { 8. })
    }
}

struct Rail {
    fit: Fit,
    is_sheet: bool,
    palette: Palette,
}

impl Rail {
    fn px(&self, length: f32) -> Pixels {
        px(length * self.fit.scale())
    }
}

impl Deref for Rail {
    type Target = Palette;

    fn deref(&self) -> &Palette {
        &self.palette
    }
}

pub fn draw(
    mut bar: Bar,
    on_event: impl Fn(ToolEvent, &mut Window, &mut App) + Clone + 'static,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    let room = window.viewport_size().height - bar.top;
    let rail = Rail {
        fit: Fit::new(room, &bar),
        is_sheet: false,
        palette: palette(cx),
    };
    let slide = Transition::new(SLIDE_TIME).easing(SLIDE_EASING);
    let target = if bar.cards.is_some() { 1.0 } else { 0.0 };
    let slide = transition("slide", target, slide, window, cx);
    let create = (slide < 1.0)
        .then(|| create_tools(&mut bar, &rail, on_event.clone(), window, cx).left(-WIDTH * slide));
    let cards = (slide > 0.0)
        .then(|| card_tools(&mut bar, &rail, on_event.clone()).left(WIDTH * (1.0 - slide)));
    div()
        .flex_none()
        .w(WIDTH)
        .h_full()
        .flex()
        .flex_col()
        .pb(rail.fit.bottom())
        .border_r_1()
        .border_color(rail.tool_rule)
        .bg(rail.canvas)
        .child(
            div()
                .relative()
                .flex_1()
                .when(slide > 0.0 && slide < 1.0, |tools| tools.overflow_hidden())
                .children(create)
                .children(cards),
        )
        .child(
            button("Trash", tr!("tool-trash"), &rail)
                .test_support()
                .on_click(move |_, window, cx| on_event(ToolEvent::Trash, window, cx))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .items_center()
                        .child(trash_icon(&rail))
                        .child(name(tr!("tool-trash"), &rail)),
                ),
        )
}

pub fn draw_sheet_tools(
    mut bar: Bar,
    on_event: impl Fn(ToolEvent, &mut Window, &mut App) + Clone + 'static,
    window: &Window,
    cx: &App,
) -> Option<Div> {
    let text = bar.cards.as_ref()?.text.clone()?;
    let rail = Rail {
        fit: Fit::new(window.viewport_size().height - bar.top, &bar),
        is_sheet: true,
        palette: palette(cx),
    };
    let tools = format_tools(&text, &mut bar, &rail, on_event);
    Some(div().pt(px(28.)).children(tools))
}

fn more_button(
    id: &'static str,
    label: SharedString,
    is_on: bool,
    popover: Option<Deferred>,
    rail: &Rail,
    on_click: impl Fn(&mut Window, &mut App) + 'static,
) -> Div {
    let is_open = popover.is_some();
    let more = button(id, label.clone(), rail)
        .test_support()
        .aria_expanded(is_open)
        .when(!is_open, |more| {
            more.tooltip(move |window, cx| Tooltip::new(label.clone()).build(window, cx))
        })
        .on_click(move |_, window, cx| on_click(window, cx))
        .child(
            div().flex().justify_center().child(
                paint_tile(div(), is_open || is_on, rail)
                    .w(rail.px(32.))
                    .h(rail.px(16.))
                    .rounded(px(4.))
                    .child(svg().data(MORE).size_full().text_color(rail.text)),
            ),
        );
    div().relative().child(more).children(popover)
}

fn paint_tile(tile: Div, is_open: bool, rail: &Rail) -> Div {
    if !rail.is_sheet || is_open {
        return tile.bg(tile_color(is_open, rail));
    }
    let edge = div().absolute().inset_0().rounded(px(4.));
    tile.relative()
        .child(edge.border_1().border_color(rail.tool_rule))
}

fn tile_color(is_open: bool, rail: &Rail) -> Hsla {
    if is_open {
        rail.tool_tile_open
    } else {
        rail.tool_tile
    }
}

pub fn card_menu(
    tools: &CardTools,
    on_event: impl Fn(ToolEvent, &mut Window, &mut App) + Clone + 'static,
    cx: &App,
) -> Option<Stateful<Div>> {
    let (id, label, icon) = if tools.locks? {
        (
            "Unlock Position",
            tr!("card-unlock-position"),
            "icons/lock-open.svg",
        )
    } else {
        ("Lock Position", tr!("card-lock-position"), "icons/lock.svg")
    };
    let sync = tools.can_sync.then_some(CardAction::CreateSynced);
    let act = on_event.clone();
    let actions = tools
        .actions
        .iter()
        .copied()
        .chain(sync)
        .map(move |action| {
            let on_event = act.clone();
            let click = move |window: &mut Window, cx: &mut App| {
                on_event(ToolEvent::Act(action), window, cx);
            };
            menu_item(action.id(), action.label(), action.icon(), click, cx)
        });
    let front = {
        let on_event = on_event.clone();
        move |window: &mut Window, cx: &mut App| on_event(ToolEvent::BringToFront, window, cx)
    };
    let back = {
        let on_event = on_event.clone();
        move |window: &mut Window, cx: &mut App| on_event(ToolEvent::SendToBack, window, cx)
    };
    let layers = tools.can_restack.then(|| {
        [
            menu_item(
                "Bring to Front",
                tr!("card-bring-to-front"),
                "icons/bring-to-front.svg",
                front,
                cx,
            ),
            menu_item(
                "Send to Back",
                tr!("card-send-to-back"),
                "icons/send-to-back.svg",
                back,
                cx,
            ),
        ]
    });
    let click = move |window: &mut Window, cx: &mut App| on_event(ToolEvent::Lock, window, cx);
    let menu = div()
        .id("card-menu")
        .role(Role::Menu)
        .aria_label(tr!("tool-more-options"))
        .min_w(px(224.))
        .p(px(8.))
        .children(actions)
        .children(layers.into_iter().flatten())
        .child(menu_item(id, label, icon, click, cx));
    Some(menu)
}

fn menu_item(
    id: &'static str,
    label: SharedString,
    icon: &'static str,
    on_click: impl Fn(&mut Window, &mut App) + 'static,
    cx: &App,
) -> AnyElement {
    let (hover, focus) = (cx.theme().accent, palette(cx).focus);
    div()
        .id(id)
        .role(Role::MenuItem)
        .aria_label(label.clone())
        .tab_index(0)
        .flex()
        .items_center()
        .gap(px(8.))
        .py(px(6.))
        .pl(px(8.))
        .pr(px(12.))
        .rounded(px(6.))
        .border_1()
        .border_color(transparent_black())
        .focus_visible(move |item| item.border_color(focus))
        .hover(move |item| item.bg(hover))
        .cursor_pointer()
        .text_size(px(14.))
        .line_height(px(20.))
        .on_click(move |_, window, cx| on_click(window, cx))
        .child(
            Icon::default()
                .path(icon)
                .size(px(16.))
                .text_color(cx.theme().muted_foreground),
        )
        .child(label)
        .test_support()
        .into_any_element()
}

pub fn weight_menu(
    current: Weight,
    on_event: impl Fn(ToolEvent, &mut Window, &mut App) + Clone + 'static,
    cx: &App,
) -> Stateful<Div> {
    let (hover, colors) = (cx.theme().accent, palette(cx));
    let weights = [
        ("Thin", tr!("tool-thin"), Weight::Thin, THIN),
        ("Medium", tr!("tool-medium"), Weight::Medium, MEDIUM),
        ("Thick", tr!("tool-thick"), Weight::Thick, THICK),
    ];
    let weights = weights.map(|(id, label, weight, icon)| {
        let on_event = on_event.clone();
        let edge = if weight == current {
            colors.text
        } else {
            transparent_black()
        };
        div()
            .id(id)
            .test_support()
            .role(Role::Button)
            .aria_label(label.clone())
            .aria_toggled(Toggled::from(weight == current))
            .tab_index(0)
            .flex()
            .items_center()
            .justify_center()
            .size(px(36.))
            .rounded(px(6.))
            .border(px(1.5))
            .border_color(edge)
            .focus_visible({
                let focus = colors.focus;
                move |button| button.border_color(focus)
            })
            .hover(move |button| button.bg(hover))
            .cursor_pointer()
            .tooltip(move |window, cx| Tooltip::new(label.clone()).build(window, cx))
            .on_click(move |_, window, cx| {
                on_event(ToolEvent::Line(LineEdit::Weight(weight)), window, cx);
            })
            .child(svg().data(icon).size(px(20.)).text_color(colors.text))
    });
    div()
        .id("weights")
        .role(Role::Group)
        .aria_label(tr!("tool-weight"))
        .flex()
        .gap(px(4.))
        .p(px(8.))
        .children(weights)
}

pub fn popover(has_arrow: bool, cx: &App) -> Div {
    let color = cx.theme().popover;
    let arrow = svg()
        .data(ARROW)
        .absolute()
        .left(px(-8.))
        .top(px(18.))
        .w(px(8.))
        .h(px(16.))
        .text_color(color);
    div()
        .relative()
        .occlude()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .rounded(px(8.))
        .bg(color)
        .text_color(cx.theme().popover_foreground)
        .shadow_lg()
        .children(has_arrow.then_some(arrow))
}

fn create_tools(
    bar: &mut Bar,
    rail: &Rail,
    on_event: impl Fn(ToolEvent, &mut Window, &mut App) + Clone + 'static,
    window: &mut Window,
    cx: &mut App,
) -> Stateful<Div> {
    let tools = kinds(Kind::FIRST, bar.hovered, rail, on_event.clone(), window, cx);
    let more = on_event.clone();
    let more = more_button(
        "More",
        tr!("tool-more"),
        false,
        bar.popover(Menu::CreateMore),
        rail,
        move |window, cx| more(ToolEvent::CreateMore, window, cx),
    );
    div()
        .id("create-tools")
        .absolute()
        .top_0()
        .w_full()
        .pt(rail.fit.top())
        .children(tools)
        .child(more)
        .child(
            div()
                .mx(px(20.))
                .mt(px(11.))
                .mb(px(10.))
                .border_t_1()
                .border_color(rail.tool_rule),
        )
        .child(
            button("Upload", tr!("tool-upload"), rail)
                .test_support()
                .tooltip(|window, cx| {
                    let text = tr!("tool-upload-hint");
                    Tooltip::new(text).build(window, cx)
                })
                .on_click(move |_, window, cx| on_event(ToolEvent::Upload, window, cx))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .items_center()
                        .child(tile(UPLOAD, rail))
                        .child(name(tr!("tool-upload"), rail)),
                ),
        )
}

fn kinds<const COUNT: usize>(
    kinds: [Kind; COUNT],
    hovered: Option<Kind>,
    rail: &Rail,
    on_event: impl Fn(ToolEvent, &mut Window, &mut App) + Clone + 'static,
    window: &mut Window,
    cx: &mut App,
) -> [AnyElement; COUNT] {
    kinds.map(|kind| {
        let target = if hovered == Some(kind) { 1.0 } else { 0.0 };
        let id = SharedString::from(format!("lift-{}", kind.id()));
        let lift = transition(id, target, Transition::new(LIFT_TIME), window, cx);
        draw_tool(kind, lift, rail, on_event.clone())
    })
}

pub fn create_menu(
    hovered: Option<Kind>,
    on_event: impl Fn(ToolEvent, &mut Window, &mut App) + Clone + 'static,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let rail = Rail {
        fit: Fit::Full,
        is_sheet: false,
        palette: palette(cx),
    };
    let tools = kinds(Kind::MORE, hovered, &rail, on_event, window, cx);
    div()
        .flex()
        .px(px(8.))
        .py(px(12.))
        .children(tools.map(|tool| div().w(px(64.)).child(tool)))
        .into_any_element()
}

fn card_tools(
    bar: &mut Bar,
    rail: &Rail,
    on_event: impl Fn(ToolEvent, &mut Window, &mut App) + Clone + 'static,
) -> Stateful<Div> {
    let tools = bar.cards.as_ref().unwrap_or(&bar.last_cards).clone();
    let color = on_event.clone();
    let popover = bar.popover(Menu::Color);
    let is_open = popover.is_some();
    let color = button("Color", tr!("tool-color"), rail)
        .test_support()
        .aria_expanded(is_open)
        .when(!is_open, |color| {
            color.tooltip(|window, cx| Tooltip::new(tr!("tool-color")).build(window, cx))
        })
        .on_click(move |_, window, cx| color(ToolEvent::Color, window, cx))
        .child(
            div()
                .flex()
                .flex_col()
                .items_center()
                .child(color_icon(&tools, is_open, rail))
                .child(name(tr!("tool-color"), rail)),
        );
    let icon = tools.board_icon.as_ref().map(|glyph| {
        let popover = bar.popover(Menu::Icon);
        let is_open = popover.is_some();
        let icon = on_event.clone();
        let button = button("Icon", tr!("tool-icon"), rail)
            .test_support()
            .aria_expanded(is_open)
            .when(!is_open, |button| {
                button.tooltip(|window, cx| Tooltip::new(tr!("tool-icon")).build(window, cx))
            })
            .on_click(move |_, window, cx| icon(ToolEvent::Icon, window, cx))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_center()
                            .size(rail.px(32.))
                            .rounded(px(4.))
                            .bg(tile_color(is_open, rail))
                            .child(glyph.draw(px(20.), rail.text)),
                    )
                    .child(name(tr!("tool-icon"), rail)),
            );
        div().relative().child(button).children(popover)
    });
    let tags = tools.takes_tags.then(|| {
        let (popover, on_event) = (bar.popover(Menu::Tags), on_event.clone());
        menu_tool(
            "Tags",
            tr!("tool-tags"),
            ink(TAGS, rail),
            popover,
            rail,
            move |window, cx| {
                on_event(ToolEvent::Tags, window, cx);
            },
        )
    });
    let comment = tools.takes_comment.then(|| {
        let (popover, on_event) = (bar.popover(Menu::Comment), on_event.clone());
        menu_tool(
            "Comment",
            tr!("tool-comment"),
            ink(COMMENT, rail),
            popover,
            rail,
            move |window, cx| {
                on_event(ToolEvent::Comment, window, cx);
            },
        )
    });
    let more = on_event.clone();
    let edit = on_event.clone();
    let edit = button("Edit", tr!("tool-edit"), rail)
        .test_support()
        .tooltip(|window, cx| Tooltip::new(tr!("tool-edit")).build(window, cx))
        .on_click(move |_, window, cx| edit(ToolEvent::EditImage, window, cx))
        .child(
            div()
                .flex()
                .flex_col()
                .items_center()
                .child(tile(EDIT, rail))
                .child(name(tr!("tool-edit"), rail)),
        );
    let caption = on_event.clone();
    let caption = button("Caption", tr!("tool-caption"), rail)
        .test_support()
        .tooltip(|window, cx| Tooltip::new(tr!("tool-caption")).build(window, cx))
        .on_click(move |_, window, cx| caption(ToolEvent::Caption, window, cx))
        .child(
            div()
                .flex()
                .flex_col()
                .items_center()
                .child(caption_icon(rail))
                .child(name(tr!("tool-caption"), rail)),
        );
    let text_tools = tools.text.as_ref();
    let text_tools = text_tools.map(|text| format_tools(text, bar, rail, on_event.clone()));
    let line = tools
        .line
        .map(|line| line_tools(line, bar, rail, on_event.clone()));
    let repeat = tools.loops.map(|is_on| {
        let on_event = on_event.clone();
        let icon = Icon::default()
            .path("icons/repeat.svg")
            .size(px(20.))
            .text_color(rail.text);
        let icon = div()
            .flex()
            .items_center()
            .justify_center()
            .size(rail.px(32.))
            .rounded(px(4.))
            .bg(rail.tool_tile)
            .child(icon);
        toggle_tool(
            "Loop",
            tr!("tool-loop"),
            icon,
            is_on,
            rail,
            move |window, cx| {
                on_event(ToolEvent::Loop, window, cx);
            },
        )
    });
    let (focus, text) = (rail.focus, rail.text);
    div()
        .id("card-tools")
        .absolute()
        .top_0()
        .w_full()
        .child(
            div()
                .id("Back")
                .test_support()
                .role(Role::Button)
                .aria_label(tr!("tool-back"))
                .tab_index(0)
                .group("back")
                .flex()
                .items_center()
                .justify_center()
                .h(px(25.))
                .mb(rail.fit.top())
                .border_b_1()
                .border_color(rail.tool_rule)
                .focus_visible(move |button| button.border_color(focus))
                .cursor_pointer()
                .tooltip(|window, cx| Tooltip::new(tr!("tool-back")).build(window, cx))
                .on_click(move |_, window, cx| on_event(ToolEvent::Back, window, cx))
                .child(
                    svg()
                        .data(BACK)
                        .size(px(16.))
                        .text_color(rail.muted)
                        .group_hover("back", move |icon| icon.text_color(text)),
                ),
        )
        .children(
            tools
                .takes_color
                .then(|| div().relative().child(color).children(popover)),
        )
        .children(icon)
        .children(tags)
        .children(comment)
        .children(tools.can_edit_image.then_some(edit))
        .children(tools.can_edit_image.then_some(caption))
        .children(repeat)
        .children(line.into_iter().flatten())
        .children(text_tools.into_iter().flatten())
        .children(tools.locks.map(|_| {
            let popover = bar.popover(Menu::CardMore);
            more_button(
                "More options",
                tr!("tool-more-options"),
                false,
                popover,
                rail,
                move |window, cx| {
                    more(ToolEvent::CardMore, window, cx);
                },
            )
        }))
}

fn menu_tool(
    id: &'static str,
    label: SharedString,
    drawing: impl IntoElement,
    popover: Option<Deferred>,
    rail: &Rail,
    on_click: impl Fn(&mut Window, &mut App) + 'static,
) -> Div {
    let is_open = popover.is_some();
    let icon = paint_tile(div(), is_open, rail)
        .size(rail.px(32.))
        .rounded(px(4.))
        .child(drawing);
    let tip = label.clone();
    let button = button(id, label.clone(), rail)
        .test_support()
        .aria_expanded(is_open)
        .when(!is_open, |button| {
            button.tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
        })
        .on_click(move |_, window, cx| on_click(window, cx))
        .child(
            div()
                .flex()
                .flex_col()
                .items_center()
                .child(icon)
                .child(name(label, rail)),
        );
    div().relative().child(button).children(popover)
}

fn toggle_tool(
    id: &'static str,
    label: SharedString,
    icon: impl IntoElement,
    is_on: bool,
    rail: &Rail,
    on_click: impl Fn(&mut Window, &mut App) + 'static,
) -> Div {
    let ring = div()
        .absolute()
        .inset_0()
        .rounded(px(4.))
        .border_2()
        .border_color(rail.text);
    let tip = label.clone();
    let tool = button(id, label.clone(), rail)
        .test_support()
        .aria_toggled(Toggled::from(is_on))
        .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
        .on_click(move |_, window, cx| on_click(window, cx))
        .child(
            div()
                .flex()
                .flex_col()
                .items_center()
                .child(div().relative().child(icon).children(is_on.then_some(ring)))
                .child(name(label, rail)),
        );
    div().child(tool)
}

fn line_tools(
    line: LineTools,
    bar: &mut Bar,
    rail: &Rail,
    on_event: impl Fn(ToolEvent, &mut Window, &mut App) + Clone + 'static,
) -> Vec<Div> {
    let text = rail.text;
    let toggle = |id: &'static str, label: SharedString, icon, is_on: bool, edit| {
        let on_event = on_event.clone();
        let on_click = move |window: &mut Window, cx: &mut App| {
            on_event(ToolEvent::Line(edit), window, cx);
        };
        toggle_tool(id, label, tile(icon, rail), is_on, rail, on_click)
    };
    let popover = bar.popover(Menu::Weight);
    let is_open = popover.is_some();
    let open = on_event.clone();
    let weight = button("Weight", tr!("tool-weight"), rail)
        .test_support()
        .aria_expanded(is_open)
        .when(!is_open, |weight| {
            weight.tooltip(|window, cx| Tooltip::new(tr!("tool-weight")).build(window, cx))
        })
        .on_click(move |_, window, cx| open(ToolEvent::Weight, window, cx))
        .child(
            div()
                .flex()
                .flex_col()
                .items_center()
                .child(
                    div()
                        .size(rail.px(32.))
                        .rounded(px(4.))
                        .bg(tile_color(is_open, rail))
                        .child(svg().data(WEIGHT).size_full().text_color(text)),
                )
                .child(name(tr!("tool-weight"), rail)),
        );
    let label = line.shows_label;
    [
        Some(toggle(
            "Start",
            tr!("tool-start"),
            START,
            line.has_start,
            LineEdit::Start,
        )),
        Some(toggle(
            "End",
            tr!("tool-end"),
            END,
            line.has_end,
            LineEdit::End,
        )),
        label.map(|is_on| toggle("Label", tr!("tool-label"), LABEL, is_on, LineEdit::Label)),
        Some(toggle(
            "Dashed",
            tr!("tool-dashed"),
            DASHED,
            line.is_dashed,
            LineEdit::Dashed,
        )),
        Some(div().relative().child(weight).children(popover)),
    ]
    .into_iter()
    .flatten()
    .collect()
}

fn rich_tool(
    id: &'static str,
    label: SharedString,
    icon: &'static [u8],
    is_on: bool,
    popover: Option<Deferred>,
    rail: &Rail,
    on_click: impl Fn(&mut Window, &mut App) + 'static,
) -> Div {
    let is_open = popover.is_some();
    let (color, back) = match (is_on, is_open) {
        (true, _) => (rail.canvas, rail.text),
        (false, true) => (rail.text, rail.tool_tile_open),
        (false, false) => (rail.text, transparent_black()),
    };
    let icon = svg().data(icon).size(rail.px(32.)).text_color(color);
    let tool = button(id, label.clone(), rail)
        .test_support()
        .aria_toggled(Toggled::from(is_on))
        .when(!is_open, |tool| {
            tool.tooltip(move |window, cx| Tooltip::new(label.clone()).build(window, cx))
        })
        .on_click(move |_, window, cx| on_click(window, cx))
        .flex()
        .justify_center()
        .child(div().rounded(px(4.)).bg(back).child(icon));
    div().relative().child(tool).children(popover)
}

fn format_tools(
    text: &TextTools,
    bar: &mut Bar,
    rail: &Rail,
    on_event: impl Fn(ToolEvent, &mut Window, &mut App) + Clone + 'static,
) -> Vec<AnyElement> {
    let send = |event: fn() -> ToolEvent| {
        let on_event = on_event.clone();
        move |window: &mut Window, cx: &mut App| on_event(event(), window, cx)
    };
    let toggle = |id: &'static str, label: SharedString, icon: &'static [u8], is_on: bool, edit| {
        let on_event = on_event.clone();
        let on_click = move |window: &mut Window, cx: &mut App| {
            on_event(ToolEvent::Text(edit), window, cx);
        };
        rich_tool(id, label, icon, is_on, None, rail, on_click).into_any_element()
    };
    let list = |id, label, icon, list| {
        let is_on = text.list == Some(list);
        toggle(id, label, icon, is_on, TextEdit::List(list))
    };
    let format =
        |id, label, icon, is_on, format| toggle(id, label, icon, is_on, TextEdit::Format(format));
    let style = bar.popover(Menu::TextStyle);
    let style = menu_tool(
        "Text style",
        tr!("tool-text-style"),
        style_icon(rail),
        style,
        rail,
        send(|| ToolEvent::TextStyle),
    );
    let insert = bar.popover(Menu::Insert);
    let insert = menu_tool(
        "Insert",
        tr!("tool-insert"),
        ink(INSERT, rail),
        insert,
        rail,
        send(|| ToolEvent::Insert),
    );
    let link = rich_tool(
        "Link",
        tr!("tool-link"),
        TEXT_LINK,
        text.link.is_some(),
        bar.popover(Menu::TextLink),
        rail,
        send(|| ToolEvent::TextLink),
    );
    let more = bar.popover(Menu::TextMore);
    let table = [
        (
            "Row",
            tr!("tool-row"),
            "icons/between-horizontal-end.svg",
            TextEdit::AddRow,
        ),
        (
            "Column",
            tr!("tool-column"),
            "icons/between-vertical-end.svg",
            TextEdit::AddColumn,
        ),
        (
            "Delete row",
            tr!("tool-delete-row"),
            "icons/table-rows-split.svg",
            TextEdit::DeleteRow,
        ),
        (
            "Delete column",
            tr!("tool-delete-column"),
            "icons/table-columns-split.svg",
            TextEdit::DeleteColumn,
        ),
    ];
    let table = table.map(|(id, label, icon, edit)| {
        let on_event = on_event.clone();
        let icon = Icon::default()
            .path(icon)
            .size(rail.px(20.))
            .text_color(rail.text);
        let tip = label.clone();
        button(id, label.clone(), rail)
            .test_support()
            .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
            .on_click(move |_, window, cx| on_event(ToolEvent::Text(edit), window, cx))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .child(
                        paint_tile(div(), false, rail)
                            .flex()
                            .items_center()
                            .justify_center()
                            .size(rail.px(32.))
                            .rounded(px(4.))
                            .child(icon),
                    )
                    .child(name(label, rail)),
            )
            .into_any_element()
    });
    let table = table.into_iter().filter(|_| text.is_in_table);
    let tools = [
        style.into_any_element(),
        insert.into_any_element(),
        format("Bold", tr!("tool-bold"), BOLD, text.is_bold, Format::Bold),
        format(
            "Italic",
            tr!("tool-italic"),
            ITALIC,
            text.is_italic,
            Format::Italic,
        ),
        format(
            "Strikethrough",
            tr!("tool-strikethrough"),
            STRIKETHROUGH,
            text.is_strike,
            Format::Strike,
        ),
        list("List", tr!("tool-list"), LIST, List::Bullet),
        list("Numbered", tr!("tool-numbered"), NUMBERED, List::Number),
        list("To-do", tr!("tool-to-do"), TODO, List::Task),
        link.into_any_element(),
        more_button(
            "More options",
            tr!("tool-more-options"),
            text.is_code,
            more,
            rail,
            send(|| ToolEvent::TextMore),
        )
        .into_any_element(),
    ];
    tools.into_iter().chain(table).collect()
}

fn draw_tool(
    kind: Kind,
    lift: f32,
    rail: &Rail,
    on_event: impl Fn(ToolEvent, &mut Window, &mut App) + Clone + 'static,
) -> AnyElement {
    let (hover, press, create) = (on_event.clone(), on_event.clone(), on_event);
    let icon = match kind {
        Kind::Note => paper_icon(NOTE_LINES, lift, rail).into_any_element(),
        Kind::Link => paper_icon(CHAIN, lift, rail).into_any_element(),
        Kind::Todo => paper_icon(TODO_LINES, lift, rail).into_any_element(),
        Kind::Table => table_icon(lift, rail).into_any_element(),
        Kind::Line => line_icon(rail).into_any_element(),
        Kind::Board => logo(32.0 * rail.fit.scale())
            .shadow(shadows(lift, rail))
            .into_any_element(),
        Kind::Column => column_icon(lift, rail).into_any_element(),
        Kind::Swatch => swatch_icon(lift, rail).into_any_element(),
        Kind::Document => document_icon(lift, rail).into_any_element(),
        Kind::Heading => heading_icon(rail).into_any_element(),
    };
    let label = kind.label();
    let tip = label.clone();
    button(kind.id(), label.clone(), rail)
        .test_support()
        .tooltip(move |window, cx| {
            Tooltip::new(tr!("tool-add-hint", tool = tip.as_ref())).build(window, cx)
        })
        .on_hover(move |is_over, window, cx| hover(ToolEvent::Hover(kind, *is_over), window, cx))
        .on_mouse_down(MouseButton::Left, move |event, window, cx| {
            press(ToolEvent::Press(kind, event.position), window, cx);
        })
        .on_click(move |event, window, cx| {
            if event.is_keyboard() {
                create(ToolEvent::Create(kind), window, cx);
            }
        })
        .child(
            div()
                .relative()
                .left(px(LIFT * lift))
                .flex()
                .flex_col()
                .items_center()
                .child(icon)
                .child(name(label, rail)),
        )
        .into_any_element()
}

fn button(id: &'static str, label: SharedString, rail: &Rail) -> Stateful<Div> {
    let focus = rail.focus;
    div()
        .id(id)
        .role(Role::Button)
        .aria_label(label)
        .tab_index(0)
        .w_full()
        .pt(rail.fit.padding().0)
        .pb(rail.fit.padding().1)
        .rounded(px(4.))
        .border_1()
        .border_color(transparent_black())
        .focus_visible(move |button| button.border_color(focus))
        .cursor_pointer()
}

fn name(label: SharedString, rail: &Rail) -> impl IntoElement + use<> {
    let size = rail.fit.name_size();
    div()
        .when(size.is_none(), |name| name.hidden())
        .mt(px(6.))
        .text_size(size.unwrap_or_default())
        .line_height(size.unwrap_or_default())
        .text_color(rail.tool_name)
        .child(label)
}

fn shadows(lift: f32, rail: &Rail) -> Vec<BoxShadow> {
    vec![
        BoxShadow::new(px(0.), px(1.), rail.tool_shadow).blur_radius(px(2.)),
        BoxShadow::new(px(-3.), px(2.), rail.tool_lift.opacity(lift)).blur_radius(px(8.)),
    ]
}

fn paper_icon(marks: &'static [u8], lift: f32, rail: &Rail) -> impl IntoElement + use<> {
    div()
        .my(rail.px(2.))
        .w(rail.px(32.))
        .h(rail.px(24.))
        .rounded(rail.px(2.))
        .bg(rail.tool_paper)
        .shadow(shadows(lift, rail))
        .child(svg().data(marks).size_full().text_color(rail.tool_mark))
}

fn table_icon(lift: f32, rail: &Rail) -> impl IntoElement + use<> {
    let head = div()
        .absolute()
        .top_0()
        .w_full()
        .h(rail.px(5.))
        .rounded_t(px(2.))
        .bg(rail.tool_head);
    let grid = svg().data(TABLE_GRID).absolute().inset_0().size_full();
    div()
        .relative()
        .my(rail.px(2.))
        .w(rail.px(32.))
        .h(rail.px(24.))
        .rounded(px(2.))
        .bg(rail.tool_paper)
        .shadow(shadows(lift, rail))
        .child(head)
        .child(grid.text_color(rail.tool_grid))
}

fn line_icon(rail: &Rail) -> impl IntoElement + use<> {
    div()
        .w(rail.px(32.))
        .h(rail.px(28.))
        .child(svg().data(LINE).size_full().text_color(rail.line))
}

fn column_icon(lift: f32, rail: &Rail) -> impl IntoElement + use<> {
    let strip = |top: f32, height: f32| {
        div()
            .absolute()
            .left(rail.px(3.))
            .top(rail.px(top))
            .w(rail.px(26.))
            .h(rail.px(height))
            .bg(rail.tool_strip)
    };
    div()
        .relative()
        .size(rail.px(32.))
        .rounded(rail.px(2.))
        .bg(rail.tool_paper)
        .shadow(shadows(lift, rail))
        .child(
            div()
                .absolute()
                .left(rail.px(7.))
                .top(rail.px(4.))
                .w(rail.px(18.))
                .h(rail.px(1.5))
                .rounded(rail.px(0.75))
                .bg(rail.text),
        )
        .child(strip(9., 9.5))
        .child(strip(19.5, 9.5))
}

fn swatch_icon(lift: f32, rail: &Rail) -> impl IntoElement + use<> {
    let layer = |data, color: Hsla| {
        let layer = svg().data(data).absolute().inset_0().size_full();
        layer.text_color(color)
    };
    let shade = rail.tool_shadow.blend(rail.tool_lift.opacity(lift));
    div()
        .relative()
        .size(rail.px(32.))
        .child(layer(SWATCHES, shade).top(rail.px(1.)))
        .child(layer(BACK_SWATCH, rgb(TOOL_TEAL).into()))
        .child(layer(BACK_NAME, rail.tool_paper))
        .child(layer(FRONT_SWATCH, rgb(TOOL_PINK).into()))
        .child(layer(FRONT_NAME, rail.tool_paper))
}

fn document_icon(lift: f32, rail: &Rail) -> impl IntoElement + use<> {
    let layer = |data, color: Hsla| {
        let layer = svg().data(data).absolute().inset_0().size_full();
        layer.text_color(color)
    };
    let shade = rail.tool_shadow.blend(rail.tool_lift.opacity(lift));
    div()
        .relative()
        .w(rail.px(26.))
        .h(rail.px(32.))
        .child(
            svg()
                .data(PAGE_SHADE)
                .absolute()
                .inset(rail.px(-4.))
                .text_color(shade),
        )
        .child(layer(PAGE, rail.tool_paper))
        .child(layer(PAGE_FOLD, rail.tool_head))
        .child(layer(PAGE_MARKS, rail.tool_mark))
}

fn heading_icon(rail: &Rail) -> impl IntoElement + use<> {
    let layer = |data, color: Hsla| {
        let layer = svg().data(data).absolute().inset_0().size_full();
        layer.text_color(color)
    };
    div()
        .relative()
        .my(rail.px(4.))
        .w(rail.px(32.))
        .h(rail.px(24.))
        .child(layer(DASHES, rail.subtle))
        .child(layer(LETTER, rail.tool_mark))
}

fn ink(icon: &'static [u8], rail: &Rail) -> Svg {
    svg().data(icon).size_full().text_color(rail.text)
}

fn tile(icon: &'static [u8], rail: &Rail) -> impl IntoElement + use<> {
    div()
        .size(rail.px(32.))
        .rounded(rail.px(4.))
        .bg(rail.tool_tile)
        .child(ink(icon, rail))
}

fn caption_icon(rail: &Rail) -> impl IntoElement + use<> {
    let edge = div()
        .absolute()
        .top(rail.px(CAPTION_EDGE))
        .w_full()
        .h(rail.px(1.))
        .bg(rail.canvas.opacity(0.5));
    div().relative().child(tile(CAPTION, rail)).child(edge)
}

fn style_icon(rail: &Rail) -> impl IntoElement + use<> {
    let part = |color| div().size(rail.px(4.)).bg(rgb(color));
    let round = rail.px(4.);
    let wheel = div()
        .absolute()
        .right(rail.px(5.75))
        .bottom(rail.px(5.75))
        .flex()
        .flex_wrap()
        .size(rail.px(8.))
        .child(part(0xff6396).rounded_tl(round))
        .child(part(0xffb44f).rounded_tr(round))
        .child(part(0x7e95fe).rounded_bl(round))
        .child(part(0x6fd98c).rounded_br(round));
    div()
        .relative()
        .child(
            svg()
                .data(TEXT_STYLE)
                .size(rail.px(32.))
                .text_color(rail.text),
        )
        .child(wheel)
}

fn color_icon(tools: &CardTools, is_open: bool, rail: &Rail) -> impl IntoElement + use<> {
    let has_none = tools.color.is_none() && tools.has_only_images;
    let color = tools.color.map(|color| rgb(color).into());
    let plain = if tools.line.is_some() {
        rail.line
    } else {
        rail.tool_paper
    };
    div()
        .relative()
        .w(rail.px(32.))
        .h(rail.px(28.))
        .rounded(rail.px(4.))
        .bg(tile_color(is_open, rail))
        .child(
            div()
                .absolute()
                .left(rail.px(6.))
                .top(rail.px(6.))
                .w(rail.px(20.))
                .h(rail.px(16.))
                .rounded(rail.px(1.5))
                .bg(color.unwrap_or(plain)),
        )
        .when(has_none, |icon| {
            let strike = svg().data(STRIKE).absolute().inset_0().size_full();
            icon.child(strike.text_color(rgb(TOOL_NONE)))
        })
}

fn trash_icon(rail: &Rail) -> impl IntoElement + use<> {
    let layer = |data, color| {
        svg()
            .data(data)
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .text_color(color)
    };
    div()
        .relative()
        .size(rail.px(32.))
        .child(layer(CAN, rail.can))
        .child(layer(CAN_SHADE, rail.can_shade))
        .child(layer(CAN_LID, rail.can))
}

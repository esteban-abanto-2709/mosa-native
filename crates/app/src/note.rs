mod caret;
pub mod editor;

use std::mem;
use std::ops::Range;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use gpui_kit::component::ActiveTheme;
use gpui_kit::prelude::*;
use gpui_kit::*;
use note::{Document, Kind, Look, Marker, Place, Strip};

pub use self::caret::Marks;
use crate::theme::{HEADING_FONT, Paper, palette};

pub const TEXT_SIZE: f64 = 14.0;
const DOCUMENT_SIZE: f64 = 16.0;
pub const LINE_HEIGHT: f64 = 20.0;
pub const HEADING_SIZE: (f64, f64) = (28.0, 36.0);
const CODE_SIZE: f64 = 13.0;
const INDENT: f64 = 27.0;
const NUMBER_GAP: f64 = 19.0;
const BULLET: f64 = 5.0;
const CHECKBOX: f64 = 16.0;
const GAP: f64 = 8.0;
const ITEM_GAP: f64 = 10.0;
const RULE_GAP: f64 = 16.0;
const DOCUMENT_GAP: f64 = 12.0;
const DOCUMENT_RULE_GAPS: (f64, f64) = (22.0, 19.0);
const CELL: f64 = 8.0;
const CODE_PADDING: (f64, f64) = (10.0, 8.0);
const QUOTE_EDGE: f64 = 3.0;
const QUOTE_INDENT: f64 = 15.0;
const CALLOUT_INDENT: f64 = 36.0;
const CALLOUT_PADDING: (f64, f64) = (10.0, 8.0);
const CORNER: f64 = 3.0;
const HAIR: Pixels = px(1.);

#[derive(Clone, Copy, Default)]
pub struct Print {
    pub paper: Option<Paper>,
    pub is_heading: bool,
    pub is_document: bool,
}

impl Print {
    pub const DOCUMENT: Self = Self {
        paper: None,
        is_heading: false,
        is_document: true,
    };

    pub fn size(self) -> (f64, f64) {
        if self.is_heading {
            HEADING_SIZE
        } else if self.is_document {
            (DOCUMENT_SIZE, LINE_HEIGHT)
        } else {
            (TEXT_SIZE, LINE_HEIGHT)
        }
    }

    fn strip_size(self, strip: &Strip) -> (f64, f64) {
        match strip.heading {
            _ if self.is_heading => HEADING_SIZE,
            1 if self.is_document => (24.0, 29.0),
            2 if self.is_document => (18.0, 29.0),
            1 => (20.0, 28.0),
            2 => (15.0, 25.0),
            _ if strip.kind == Kind::Code => (CODE_SIZE, LINE_HEIGHT),
            _ => self.size(),
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
struct Inks {
    text: Hsla,
    done: Hsla,
    link: Hsla,
    gray: Hsla,
    rule: Hsla,
    code: Hsla,
    code_text: Hsla,
    callout: Hsla,
    callout_text: Hsla,
    callout_icon: Hsla,
    checkbox: Hsla,
    checkbox_back: Hsla,
    checked: Hsla,
}

impl Inks {
    fn new(paper: Option<Paper>, cx: &App) -> Self {
        let theme = cx.theme();
        let colors = palette(cx);
        let Some(Paper { ink, .. }) = paper else {
            return Self {
                text: theme.foreground,
                done: colors.subtle,
                link: colors.link,
                gray: theme.muted_foreground,
                rule: colors.note_rule,
                code: theme.secondary,
                code_text: theme.foreground,
                callout: colors.callout,
                callout_text: theme.foreground,
                callout_icon: colors.callout_icon,
                checkbox: colors.checkbox,
                checkbox_back: theme.background,
                checked: colors.checked,
            };
        };
        Self {
            text: ink,
            done: ink.opacity(0.6),
            link: ink,
            gray: ink.opacity(0.7),
            rule: ink.opacity(0.4),
            code: rgb(PAPER_CODE).into(),
            code_text: rgb(PAPER_INK).into(),
            callout: rgb(PAPER_CALLOUT).into(),
            callout_text: rgb(PAPER_INK).into(),
            callout_icon: rgb(PAPER_CALLOUT_ICON).into(),
            checkbox: ink,
            checkbox_back: white(),
            checked: rgb(PAPER_CHECKED).into(),
        }
    }
}

impl Inks {
    fn on(&self, strip: &Strip) -> Hsla {
        match back(strip) {
            _ if strip.kind == Kind::Code => self.code_text,
            Some(Back::Callout) => self.callout_text,
            _ => self.text,
        }
    }
}

const PAPER_INK: u32 = 0x323b4a;
const PAPER_CODE: u32 = 0xf1f2f4;
const PAPER_CALLOUT: u32 = 0xfff4d6;
const PAPER_CALLOUT_ICON: u32 = 0xc98a00;
const PAPER_CHECKED: u32 = 0xc5c9cf;
const GRAY: u32 = 0x5f6672;

#[derive(Clone, PartialEq)]
pub struct Setting {
    width: Pixels,
    zoom: f64,
    is_heading: bool,
    text_size: f64,
    inks: Inks,
    font: Font,
}

struct Laid {
    line: Option<WrappedLine>,
    at: Point<Pixels>,
    area: Bounds<Pixels>,
    row: Pixels,
}

enum Back {
    Quote,
    Callout,
    Code,
}

#[derive(Default)]
struct Sheet {
    document: Arc<Document>,
    setting: Option<Setting>,
    laid: Vec<Laid>,
    backs: Vec<(Bounds<Pixels>, Back)>,
    height: Pixels,
    origin: Point<Pixels>,
}

impl Laid {
    fn checkbox(&self, zoom: f64) -> Bounds<Pixels> {
        let scaled = |length: f64| px((length * zoom) as f32);
        let side = scaled(CHECKBOX);
        let corner = self.at + point(-scaled(INDENT), (self.row - side) / 2.);
        Bounds::new(corner, size(side, side))
    }
}

pub struct Page {
    document: Arc<Document>,
    sheet: Mutex<Sheet>,
}

fn gap(above: &Strip, below: &Strip, print: Print) -> f64 {
    let is_row = |strip: &Strip| strip.cell().map(|place| place.table);
    if above.block == below.block || is_row(above).is_some() && is_row(above) == is_row(below) {
        0.0
    } else if print.is_document {
        match (above.kind, below.kind) {
            (_, Kind::Rule) => DOCUMENT_RULE_GAPS.0,
            (Kind::Rule, _) => DOCUMENT_RULE_GAPS.1,
            _ => DOCUMENT_GAP,
        }
    } else if above.kind == Kind::Rule || below.kind == Kind::Rule {
        RULE_GAP
    } else if above.depth > 0 && below.depth > 0 {
        ITEM_GAP
    } else {
        GAP
    }
}

fn back(strip: &Strip) -> Option<Back> {
    let quote = strip.quote.as_ref()?;
    Some(if quote.is_callout {
        Back::Callout
    } else {
        Back::Quote
    })
}

fn quote_padding(strip: &Strip) -> (f64, f64, f64) {
    match back(strip) {
        Some(Back::Callout) => (CALLOUT_INDENT, CALLOUT_PADDING.0, CALLOUT_PADDING.1),
        Some(_) => (QUOTE_INDENT, 0.0, 0.0),
        None => (0.0, 0.0, 0.0),
    }
}

fn share(widths: &[(f64, f64)], room: f64) -> Vec<f64> {
    let least: f64 = widths.iter().map(|(least, _)| least).sum();
    let most: f64 = widths.iter().map(|(_, most)| most).sum();
    let width = |(small, large): &(f64, f64)| {
        if room >= most {
            large * room / most
        } else if room > least {
            small + (large - small) * (room - least) / (most - least)
        } else {
            small * room / least
        }
    };
    widths.iter().map(width).collect()
}

fn looks_the_same(old: &Strip, new: &Strip) -> bool {
    let col = |strip: &Strip| strip.cell().map(|place| place.col);
    let is_callout = |strip: &Strip| strip.quote.as_ref().map(|quote| quote.is_callout);
    let same_kind = match (old.kind, new.kind) {
        (Kind::Cell(_), Kind::Cell(_)) => col(old) == col(new),
        (old, new) => old == new,
    };
    same_kind
        && old.heading == new.heading
        && old.depth == new.depth
        && old.marker == new.marker
        && is_callout(old) == is_callout(new)
        && old.chars.len() == new.chars.len()
        && (old.chars.iter().zip(&new.chars)).all(|(a, b)| a.shown == b.shown && a.look == b.look)
}

#[derive(Default)]
struct Known {
    old: Sheet,
    front: usize,
    back: usize,
    count: usize,
}

impl Known {
    fn new(old: Sheet, document: &Document) -> Self {
        let (before, now) = (old.document.strips(), document.strips());
        let same = |(old, new): &(&Strip, &Strip)| looks_the_same(old, new);
        let front = before.iter().zip(now).take_while(same).count();
        let ends = before[front..].iter().rev().zip(now[front..].iter().rev());
        Self {
            back: ends.take_while(same).count(),
            count: now.len(),
            front,
            old,
        }
    }

    fn place(&self, index: usize) -> Option<usize> {
        if index < self.front {
            Some(index)
        } else if index + self.back >= self.count {
            Some(index + self.old.laid.len() - self.count)
        } else {
            None
        }
    }

    fn line(&mut self, index: usize) -> Option<WrappedLine> {
        let place = self.place(index)?;
        self.old.laid.get_mut(place)?.line.take()
    }

    fn columns(&self, strips: Range<usize>, cols: usize) -> Vec<Pixels> {
        let places: Option<Vec<usize>> = strips.map(|strip| self.place(strip)).collect();
        let places = places.unwrap_or_default();
        let cell = places
            .first()
            .and_then(|first| self.old.document.strips().get(*first));
        let table = cell
            .and_then(Strip::cell)
            .map(|place| self.old.document.table(place));
        let is_whole = table.is_some_and(|table| {
            table.cols == cols && places.iter().copied().eq(table.strips.clone())
        });
        let cells = places.iter().take(cols).filter(|_| is_whole);
        cells
            .map(|cell| self.old.laid[*cell].area.size.width)
            .collect()
    }

    fn forget(&mut self, strips: Range<usize>) {
        for strip in strips {
            self.line(strip);
        }
    }
}

fn is_same_code(above: &Strip, below: &Strip) -> bool {
    above.kind == Kind::Code && below.kind == Kind::Code && above.block == below.block
}

fn shape(
    strip: &Strip,
    print: Print,
    setting: &Setting,
    room: Option<Pixels>,
    window: &mut Window,
    cx: &App,
) -> Option<WrappedLine> {
    let inks = &setting.inks;
    let mono = &cx.theme().mono_font_family;
    let mut font = setting.font.clone();
    if strip.heading > 0 || print.is_heading {
        font.family = HEADING_FONT.into();
        font.weight = match strip.heading {
            3.. if !print.is_heading => FontWeight::BOLD,
            _ => FontWeight::SEMIBOLD,
        };
    }
    let is_code = strip.kind == Kind::Code;
    if is_code {
        font.family = mono.clone();
    }
    let ink = match strip.marker {
        Some(Marker::Task(true)) => inks.done,
        _ => inks.on(strip),
    };
    let style = |look: &Look| {
        let mut font = font.clone();
        if look.bold && !print.is_heading {
            font.weight = FontWeight::BOLD;
        }
        if look.italic {
            font.style = FontStyle::Italic;
        }
        if look.code {
            font.family = mono.clone();
        }
        let color = match (look.highlight, look.color) {
            (Some(color), _) => Paper::new(color).ink,
            (_, Some(GRAY)) => inks.gray,
            (_, Some(color)) => rgb(color).into(),
            _ if look.code => inks.code_text,
            _ if look.link.is_some() => inks.link,
            _ => ink,
        };
        let highlight = look.highlight.map(|color| rgb(color).into());
        TextRun {
            len: 0,
            font,
            color,
            background_color: highlight.or(look.code.then_some(inks.code)),
            underline: look.link.is_some().then(|| UnderlineStyle {
                thickness: HAIR,
                ..Default::default()
            }),
            strikethrough: look.strike.then(|| StrikethroughStyle {
                thickness: HAIR,
                ..Default::default()
            }),
        }
    };
    let runs: Vec<TextRun> = strip
        .chars
        .chunk_by(|a, b| a.look == b.look)
        .map(|run| TextRun {
            len: run.iter().map(|char| char.shown.len_utf8()).sum(),
            ..style(&run[0].look)
        })
        .collect();
    let size = px((print.strip_size(strip).0 * setting.zoom) as f32);
    let text: SharedString = strip.text().into();
    let lines = window
        .text_system()
        .shape_text(text, size, &runs, room, None);
    lines.ok()?.into_iter().next()
}

impl PartialEq for Page {
    fn eq(&self, other: &Self) -> bool {
        self.document.source() == other.document.source()
    }
}

impl Page {
    pub fn new(text: &str) -> Self {
        Self {
            document: Arc::new(Document::new(text.into())),
            sheet: Mutex::default(),
        }
    }

    pub fn next(&self, document: &Arc<Document>) -> Self {
        Self {
            document: document.clone(),
            sheet: Mutex::new(mem::take(&mut self.sheet())),
        }
    }

    pub fn words(&self) -> usize {
        self.document.words()
    }

    #[cfg(test)]
    pub fn shown(&self) -> Vec<String> {
        self.document.strips().iter().map(Strip::text).collect()
    }

    #[cfg(test)]
    pub fn task_spots(&self) -> Vec<Point<Pixels>> {
        let boxes = self.checkboxes().into_iter();
        boxes.map(|(_, area)| area.center()).collect()
    }

    #[cfg(test)]
    pub fn link_spots(&self) -> Vec<Point<Pixels>> {
        let links = self.links().into_iter();
        links.map(|(_, area)| area.center()).collect()
    }

    fn sheet(&self) -> MutexGuard<'_, Sheet> {
        self.sheet.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn checkboxes(&self) -> Vec<(usize, Bounds<Pixels>)> {
        let sheet = self.sheet();
        let zoom = sheet.setting.as_ref().map_or(1.0, |setting| setting.zoom);
        let strips = self.document.strips().iter().zip(&sheet.laid).enumerate();
        strips
            .filter(|(_, (strip, _))| strip.check.is_some())
            .map(|(index, (_, laid))| (index, laid.checkbox(zoom) + sheet.origin))
            .collect()
    }

    pub fn task_at(&self, at: Point<Pixels>) -> Option<usize> {
        self.document.strips()[self.task_strip_at(at)?].check
    }

    pub fn is_only_a_table(&self) -> bool {
        let strips = self.document.strips();
        let first = strips.first().and_then(Strip::cell);
        first.is_some_and(|place| self.document.table(place).strips.len() == strips.len())
    }

    pub fn guessed_height(&self, print: Print, letters: impl Fn(f64) -> f64) -> f64 {
        let strips = self.document.strips();
        let gaps: f64 = strips
            .windows(2)
            .map(|pair| gap(&pair[0], &pair[1], print))
            .sum();
        let heights = strips.iter().map(|strip| {
            let (text_size, row) = print.strip_size(strip);
            let count = strip.chars.len() as f64;
            match strip.cell() {
                Some(place) if place.col > 0 => 0.0,
                Some(place) => {
                    let cols = self.document.table(place).cols as f64;
                    (count * cols / letters(text_size)).ceil().max(1.0) * row + 2.0 * CELL
                }
                None if strip.kind == Kind::Rule => 1.0,
                None => (count / letters(text_size)).ceil().max(1.0) * row,
            }
        });
        gaps + heights.sum::<f64>()
    }

    fn lay(&self, print: Print, setting: Setting, window: &mut Window, cx: &App) -> Pixels {
        let mut sheet = self.sheet();
        let is_same = sheet.setting.as_ref() == Some(&setting);
        if !is_same || !Arc::ptr_eq(&sheet.document, &self.document) {
            let old = mem::take(&mut *sheet);
            let origin = old.origin;
            let known = if is_same {
                Known::new(old, &self.document)
            } else {
                Known::default()
            };
            *sheet = self.layout(print, setting, known, window, cx);
            sheet.origin = origin;
        }
        sheet.height
    }

    fn is_last_row(&self, strip: usize, place: Place) -> bool {
        let table = self.document.table(place);
        strip - place.col + table.cols >= table.strips.end
    }

    fn columns(
        &self,
        place: Place,
        room: Pixels,
        print: Print,
        setting: &Setting,
        window: &mut Window,
        cx: &App,
    ) -> Vec<Pixels> {
        let table = self.document.table(place);
        let padding = 2.0 * CELL * setting.zoom;
        let mut widths = vec![(padding, padding); table.cols];
        for strip in &self.document.strips()[table.strips.clone()] {
            let Some(place) = strip.cell() else { continue };
            let line = shape(strip, print, setting, None, window, cx);
            let whole = line.map_or(0.0, |line| f64::from(line.width()));
            let text = strip.text();
            let word = text
                .split_whitespace()
                .map(|word| word.chars().count())
                .max();
            let part = word.unwrap_or(0) as f64 / text.chars().count().max(1) as f64;
            let (least, most) = &mut widths[place.col];
            *least = least.max(whole * part + padding);
            *most = most.max(whole + padding);
        }
        let room = f64::from(room);
        share(&widths, room)
            .into_iter()
            .map(|width| px(width as f32))
            .collect()
    }

    fn layout(
        &self,
        print: Print,
        setting: Setting,
        mut known: Known,
        window: &mut Window,
        cx: &App,
    ) -> Sheet {
        let scaled = |length: f64| px((length * setting.zoom) as f32);
        let strips = self.document.strips();
        let mut laid: Vec<Laid> = Vec::with_capacity(strips.len());
        let mut backs = Vec::new();
        let mut y = px(0.);
        let (mut quote_top, mut code_top) = (y, y);
        let mut cols: Vec<Pixels> = Vec::new();
        for (index, strip) in strips.iter().enumerate() {
            let above = index.checked_sub(1).map(|above| &strips[above]);
            let below = strips.get(index + 1);
            let is_quoted = strip.quote.is_some();
            let is_code = strip.kind == Kind::Code;
            let (quote_left, quote_right, quote_top_padding) = quote_padding(strip);
            let col = strip.cell().map_or(0, |place| place.col);
            if col == 0 {
                y += scaled(above.map_or(0.0, |above| gap(above, strip, print)));
                if is_quoted && above.is_none_or(|above| above.quote != strip.quote) {
                    quote_top = y;
                    y += scaled(quote_top_padding);
                }
                if is_code && above.is_none_or(|above| !is_same_code(above, strip)) {
                    code_top = y;
                    y += scaled(CODE_PADDING.1);
                }
            }
            let left = scaled(quote_left);
            let whole = (setting.width - left - scaled(quote_right)).max(HAIR);
            let row = scaled(print.strip_size(strip).1);
            let (area_left, wide, (side, top)) = match strip.cell() {
                Some(place) => {
                    if place.row == 0 && place.col == 0 {
                        let strips = self.document.table(place).strips.clone();
                        cols = known.columns(strips.clone(), self.document.table(place).cols);
                        if cols.is_empty() {
                            known.forget(strips);
                            cols = self.columns(place, whole, print, &setting, window, cx);
                        }
                    }
                    let before = cols[..place.col].iter().copied();
                    let before = before.fold(px(0.), |sum, wide| sum + wide);
                    (left + before, cols[place.col], (CELL, CELL))
                }
                None if is_code => (left, whole, (CODE_PADDING.0, 0.0)),
                None => {
                    let indent = scaled(strip.depth as f64 * INDENT);
                    (left + indent, whole - indent, (0.0, 0.0))
                }
            };
            let room = (wide - scaled(2.0 * side)).max(HAIR);
            let line = known.line(index);
            let line = line.or_else(|| shape(strip, print, &setting, Some(room), window, cx));
            let tall = line.as_ref().map_or(row, |line| line.size(row).height);
            let tall = match strip.kind {
                Kind::Rule => HAIR,
                Kind::Cell(place) if !self.is_last_row(index, place) => {
                    tall.max(row) + scaled(2.0 * top) + HAIR
                }
                _ => tall.max(row) + scaled(2.0 * top),
            };
            let area = Bounds::new(point(area_left, y), size(wide, tall));
            laid.push(Laid {
                line,
                at: area.origin + point(scaled(side), scaled(top)),
                area,
                row,
            });
            if below.is_some_and(|below| below.cell().is_some_and(|place| place.col > 0)) {
                continue;
            }
            let cells = &mut laid[index - col..];
            let tallest = cells.iter().map(|cell| cell.area.size.height);
            let tallest = tallest.fold(px(0.), Pixels::max);
            for cell in cells {
                cell.area.size.height = tallest;
            }
            y += tallest;
            if is_code && below.is_none_or(|below| !is_same_code(strip, below)) {
                y += scaled(CODE_PADDING.1);
                let area = Bounds::from_corners(point(left, code_top), point(left + whole, y));
                backs.push((area, Back::Code));
            }
            if let Some(back) = back(strip)
                && below.is_none_or(|below| below.quote != strip.quote)
            {
                y += scaled(quote_top_padding);
                let corners = (point(px(0.), quote_top), point(setting.width, y));
                backs.insert(0, (Bounds::from_corners(corners.0, corners.1), back));
            }
        }
        Sheet {
            document: self.document.clone(),
            laid,
            backs,
            height: y,
            origin: Point::default(),
            setting: Some(setting),
        }
    }

    fn paint(&self, marks: Option<&Marks>, window: &mut Window, cx: &mut App) {
        let sheet = self.sheet();
        let Some(setting) = &sheet.setting else {
            return;
        };
        let brush = Brush {
            zoom: setting.zoom,
            text_size: setting.text_size,
            inks: setting.inks,
        };
        let origin = sheet.origin;
        let seen = window.content_mask().bounds;
        for (area, back) in &sheet.backs {
            brush.back(*area + origin, back, window);
        }
        let strips = self.document.strips();
        for (index, (strip, laid)) in strips.iter().zip(&sheet.laid).enumerate() {
            let area = laid.area + origin;
            if area.bottom() < seen.top() || area.top() > seen.bottom() {
                continue;
            }
            match strip.kind {
                Kind::Rule => window.paint_quad(fill(area, setting.inks.rule)),
                Kind::Cell(place) => {
                    let is_last = self.is_last_row(index, place);
                    brush.cell(area, place.col > 0, !is_last, window);
                }
                _ => {}
            }
            let at = origin + laid.at;
            if let Some(line) = &laid.line {
                let _ = line.paint_background(at, laid.row, TextAlign::Left, None, window, cx);
            }
            if let Some(marks) = marks {
                marks.paint_selection((index, strip, laid), setting, origin, window);
            }
            if let Some(line) = &laid.line {
                let _ = line.paint(at, laid.row, TextAlign::Left, None, window, cx);
            }
            match strip.marker {
                Some(Marker::Task(done)) => {
                    brush.checkbox(laid.checkbox(setting.zoom) + origin, done, window);
                }
                Some(marker) => {
                    let ink = setting.inks.on(strip);
                    brush.marker(marker, at, laid.row, (&setting.font, ink), window, cx);
                }
                None => {}
            }
        }
        if let Some(marks) = marks {
            marks.paint_caret(self, &sheet, &setting.inks, window);
        }
    }
}

struct Brush {
    zoom: f64,
    text_size: f64,
    inks: Inks,
}

impl Brush {
    fn scaled(&self, length: f64) -> Pixels {
        px((length * self.zoom) as f32)
    }

    fn back(&self, area: Bounds<Pixels>, back: &Back, window: &mut Window) {
        let corner = self.scaled(CORNER);
        match back {
            Back::Quote => {
                let edge = size(self.scaled(QUOTE_EDGE), area.size.height);
                window.paint_quad(fill(Bounds::new(area.origin, edge), self.inks.rule));
            }
            Back::Code => window.paint_quad(fill(area, self.inks.code).corner_radii(corner)),
            Back::Callout => {
                window.paint_quad(fill(area, self.inks.callout).corner_radii(corner));
                self.callout_icon(area.origin, window);
            }
        }
    }

    fn callout_icon(&self, corner: Point<Pixels>, window: &mut Window) {
        let ink = self.inks.callout_icon;
        let part = |x: f64, y: f64, w: f64, h: f64| {
            let at = point(self.scaled(10.0 + x), self.scaled(10.0 + y));
            Bounds::new(corner + at, size(self.scaled(w), self.scaled(h)))
        };
        window.paint_quad(quad(
            part(0.67, 0.67, 14.66, 14.66),
            self.scaled(7.33),
            transparent_black(),
            self.scaled(1.33),
            ink,
            BorderStyle::Solid,
        ));
        for stroke in [part(7.33, 4.67, 1.33, 4.0), part(7.33, 10.0, 1.33, 1.33)] {
            window.paint_quad(fill(stroke, ink).corner_radii(self.scaled(0.67)));
        }
    }

    fn cell(&self, area: Bounds<Pixels>, has_left: bool, has_below: bool, window: &mut Window) {
        if has_left {
            let edge = Bounds::new(area.origin, size(HAIR, area.size.height));
            window.paint_quad(fill(edge, self.inks.rule));
        }
        if has_below {
            let corner = area.bottom_left() - point(px(0.), HAIR);
            let edge = Bounds::new(corner, size(area.size.width, HAIR));
            window.paint_quad(fill(edge, self.inks.rule));
        }
    }

    fn checkbox(&self, area: Bounds<Pixels>, done: bool, window: &mut Window) {
        let (edge, back) = if done {
            (self.inks.checked, self.inks.checked)
        } else {
            (self.inks.checkbox, self.inks.checkbox_back)
        };
        window.paint_quad(quad(
            area,
            self.scaled(2.0),
            back,
            self.scaled(1.5),
            edge,
            BorderStyle::Solid,
        ));
        if !done {
            return;
        }
        let spot = |x: f64, y: f64| area.origin + point(self.scaled(x), self.scaled(y));
        let mut path = PathBuilder::stroke(self.scaled(1.75));
        path.move_to(spot(12.0, 5.0));
        path.line_to(spot(6.5, 10.5));
        path.line_to(spot(4.0, 8.0));
        if let Ok(path) = path.build() {
            window.paint_path(path, white());
        }
    }

    fn marker(
        &self,
        marker: Marker,
        at: Point<Pixels>,
        row: Pixels,
        (font, ink): (&Font, Hsla),
        window: &mut Window,
        cx: &mut App,
    ) {
        let Marker::Number(number) = marker else {
            let side = self.scaled(BULLET);
            let corner = at + point(-self.scaled(INDENT), (row - side) / 2.);
            let area = Bounds::new(corner, size(side, side));
            window.paint_quad(fill(area, ink).corner_radii(side / 2.));
            return;
        };
        let text = format!("{number}.");
        let run = TextRun {
            len: text.len(),
            font: font.clone(),
            color: ink,
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let size = self.scaled(self.text_size);
        let line = window
            .text_system()
            .shape_line(text.into(), size, &[run], None);
        let left = (line.width() + self.scaled(NUMBER_GAP)).min(self.scaled(INDENT + 2.0));
        let _ = line.paint(
            at - point(left, px(0.)),
            row,
            TextAlign::Left,
            None,
            window,
            cx,
        );
    }
}

pub struct PageView {
    page: Arc<Page>,
    print: Print,
    zoom: f64,
    marks: Option<Marks>,
    opens_links: bool,
}

impl PageView {
    pub fn new(page: &Arc<Page>, print: Print, zoom: f64) -> Self {
        Self {
            page: page.clone(),
            print,
            zoom,
            marks: None,
            opens_links: true,
        }
    }

    pub fn for_editing(mut self) -> Self {
        self.opens_links = false;
        self
    }

    pub fn mark(&mut self, marks: Marks) {
        self.marks = Some(marks);
    }
}

impl Element for PageView {
    type RequestLayoutState = Setting;
    type PrepaintState = Vec<Hitbox>;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Setting) {
        let setting = Setting {
            width: px(0.),
            zoom: self.zoom,
            is_heading: self.print.is_heading,
            text_size: if self.print.is_document {
                DOCUMENT_SIZE
            } else {
                TEXT_SIZE
            },
            inks: Inks::new(self.print.paper, cx),
            font: window.text_style().font(),
        };
        let mut style = Style::default();
        style.size.width = relative(1.).into();
        let (page, print, base) = (self.page.clone(), self.print, setting.clone());
        let layout = window.request_measured_layout(style, move |known, room, window, cx| {
            let width = known.width.or(match room.width {
                AvailableSpace::Definite(width) => Some(width),
                _ => None,
            });
            let Some(width) = width else {
                return size(px(0.), px(0.));
            };
            let setting = Setting {
                width,
                ..base.clone()
            };
            size(width, page.lay(print, setting, window, cx))
        });
        (layout, setting)
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        setting: &mut Setting,
        window: &mut Window,
        cx: &mut App,
    ) -> Vec<Hitbox> {
        setting.width = bounds.size.width;
        self.page.lay(self.print, setting.clone(), window, cx);
        self.page.sheet().origin = bounds.origin;
        let boxes = self.page.checkboxes().into_iter().map(|(_, area)| area);
        let links = self.opens_links.then(|| self.page.links());
        let links = links.into_iter().flatten().map(|(_, area)| area);
        boxes
            .chain(links)
            .map(|area| window.insert_hitbox(area, HitboxBehavior::Normal))
            .collect()
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut Setting,
        boxes: &mut Vec<Hitbox>,
        window: &mut Window,
        cx: &mut App,
    ) {
        for hitbox in boxes {
            window.set_cursor_style(CursorStyle::PointingHand, hitbox);
        }
        self.page.paint(self.marks.as_ref(), window, cx);
    }
}

#[cfg(test)]
mod tests {
    use std::prelude::v1::test;

    use super::*;

    #[test]
    fn columns_share_the_width_by_what_they_hold() {
        let widths = [(40.0, 100.0), (20.0, 60.0)];
        assert_eq!(share(&widths, 320.0), [200.0, 120.0]);
        assert_eq!(share(&widths, 110.0), [70.0, 40.0]);
        assert_eq!(share(&widths, 30.0), [20.0, 10.0]);
    }
}

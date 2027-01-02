use std::mem;
use std::path::{Path, PathBuf};

use board::{Card, Error};
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::card::Placed;
use super::clip::Mark;
use super::draw::LINE_HALF;
use super::history::Step;
use super::import::is_zip;
use super::{Canvas, Importing, OpenSwatch, columns, file_name};
use crate::i18n::{explain, tr};
use crate::images;
use crate::note::editor::copied_note;
use crate::toolbar::Kind;

const NOTE_DROP_OFFSET: (f64, f64) = (150.0, 30.0);
const BOARD_DROP_OFFSET: (f64, f64) = (72.0, 40.0);
const SWATCH_DROP_OFFSET: (f64, f64) = (72.0, 70.0);
const HEADING_DROP_OFFSET: (f64, f64) = (200.0, 20.0);
const FILE_DROP_OFFSET: (f64, f64) = (150.0, 40.0);
const LINK_DROP_TOP: f64 = 24.0;
const FILE_STEP: f64 = 320.0;
const SHORTCUT_OFFSET: (f64, f64) = (60.0, 50.0);
const SYNCED_OFFSET: f64 = 20.0;

pub(super) enum Source {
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
                    tr!(
                        "warn-not-imported",
                        file = file_name(&zip),
                        error = explain(&error)
                    )
                    .into()
                });
            }
            Source::Pasted(image) => {
                let (name, bytes) =
                    images::pasted(image).ok_or_else(|| String::from(tr!("warn-not-pasted")))?;
                let added = board::save_image(folder, &name, &bytes, x, y);
                (name, added)
            }
            Source::Address(url) => {
                let added = board::create_link(folder, &url, x, y);
                (url, added)
            }
            Source::Text(text) => {
                let added = board::create_note(folder, &text, x, y);
                return added
                    .map_err(|error| tr!("warn-note-not-added", error = explain(&error)).into());
            }
        };
        added.map_err(|error| tr!("warn-not-added", name = name, error = explain(&error)).into())
    }
}

impl Canvas {
    pub(super) fn create_shortcut(&mut self, window: &mut Window, cx: &mut Context<Self>) {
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

    pub(super) fn can_sync(&self) -> bool {
        let mut cards = self.selected_cards();
        let is_note = cards.next().is_some_and(|card| card.is_note);
        is_note && cards.next().is_none() && self.selected_columns.is_empty()
    }

    pub(super) fn create_synced(&mut self, window: &mut Window, cx: &mut Context<Self>) {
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
                        this.warn(tr!("warn-not-created", error = explain(&error)), cx);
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
        let refused =
            (!folders.is_empty()).then(|| tr!("warn-folders", folders = folders.join(", ")).into());
        let (zips, files): (Vec<_>, Vec<_>) = files.into_iter().partition(|file| is_zip(file));
        if !zips.is_empty() {
            self.sort_zips(zips, at, window, cx);
        }
        let files = files.into_iter().map(Source::File).collect();
        self.add_sources(files, refused, at, window, cx);
    }

    pub(super) fn paste(&mut self, window: &mut Window, cx: &mut Context<Self>) {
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

    pub(super) fn add_sources(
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
}

pub(super) fn drop_offset(kind: Kind) -> (f64, f64) {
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

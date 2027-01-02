mod archive;
mod column;
mod convert;
mod cover;
mod create;
mod edit;
mod file;
mod identity;
mod image;
mod layers;
mod line;
mod link;
mod project;
mod references;
pub mod search;
mod shortcut;
mod style;
mod synced;
mod tags;
mod title;
mod transfer;
mod trash;
mod unpack;

use std::collections::{HashMap, HashSet};
use std::fmt;
use std::fs;
use std::io;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;
use std::time::Duration;

use serde_json::{Map, Value, json};
use unicode_normalization::UnicodeNormalization;

use edit::number;
use image::read_text;

pub use archive::{Export, Outside, export_zip, find_outside};
use column::Names;
pub use column::{Column, ColumnChange};
pub use convert::{Converted, Reverted, convert_column, revert_column};
pub use cover::{Cover, CoverFile, change_cover, is_cover, load_cover, read_cover};
pub use create::{
    Renamed, TABLE, TODO, clean_name, copy_file, create_board, create_document, create_heading,
    create_link, create_note, create_shortcut, create_swatch, create_synced, create_table,
    create_todo, keep_my_version, rename_card, save_image,
};
pub use edit::{Crop, Edit};
pub use file::{File, is_audio};
pub use identity::{Settled, is_settled, settle};
pub use image::{Image, Stamp, is_image, read as read_image};
pub use layers::{Layers, Restack, restack};
pub use line::{Arrow, Bend, End, Line, LineChange, Weight};
pub use link::{Link, fill_link, is_link, preview_name, web_address};
pub use project::{PREVIEWS, find_project, prepare_project};
pub use references::{board_link, linked_board};
use shortcut::is_shortcut;
pub use shortcut::{Original, Shortcut};
use style::read_color;
pub use style::{Style, parse_color, write_color};
pub use synced::{Copies, Source, change_board, list_copies};
pub use tags::{
    RemovedTag, TAGS_FILE, Tag, Tags, clean_tag, find_tag, list_tags, next_tag_color, recolor_tag,
    remove_tag, rename_tag, restore_tag, tag_key,
};
use tags::{read_tags, write_tags};
use title::read_title;
pub use title::{Retitled, Titled, board_title, read_titles, retitle_board, title_board};
pub use transfer::{Carried, CarriedCard, Copied, Parcel, carry_back, carry_cards, copy_cards};
use trash::board_dir;
pub use trash::{
    Dropped, Removed, Restored, Returned, Trashed, delete_forever, empty_trash, read_trash,
    restore, restore_at, trash, undo_restore_at, undo_trash,
};
pub use unpack::{import_zip, is_exported, open_zip};

const LAYOUT_FILE: &str = "board.json";
const BYTE_ORDER_MARK: char = '\u{feff}';
const IGNORED: [&str; 3] = [LAYOUT_FILE, "CLAUDE.md", "CLAUDE.local.md"];

#[derive(Clone, Debug, PartialEq)]
pub struct Card {
    pub name: String,
    pub content: Content,
    pub position: Option<(f64, f64)>,
    pub width: Option<f64>,
    pub height: Option<f64>,
    pub color: Option<u32>,
    pub style: Option<Style>,
    pub tags: Vec<String>,
    pub comment: Option<String>,
    pub is_locked: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Content {
    Note(String),
    Board(Board),
    Shortcut(Shortcut),
    Synced(Option<Source>),
    Image(Image),
    Link(Link),
    File(File),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Board {
    pub title: Option<String>,
    pub boards: usize,
    pub cards: usize,
    pub icon: Option<String>,
    pub cover: Option<Cover>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Height {
    Fixed(i64),
    Auto,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Move {
    pub name: String,
    pub x: i64,
    pub y: i64,
    pub width: Option<i64>,
    pub height: Option<Height>,
}

impl Move {
    pub fn after(self, earlier: &Move) -> Self {
        Self {
            width: self.width.or(earlier.width),
            height: self.height.or(earlier.height),
            ..self
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Place {
    pub position: Option<(f64, f64)>,
    pub width: Option<f64>,
    pub height: Option<f64>,
    pub edit: Edit,
    pub title: Option<String>,
    pub color: Option<u32>,
    pub style: Option<Style>,
    pub icon: Option<String>,
    pub loops: bool,
    pub tags: Vec<String>,
    pub comment: Option<String>,
    pub is_locked: bool,
}

impl Place {
    pub fn of(card: &Card) -> Self {
        Self {
            position: card.position,
            width: card.width,
            height: card.height,
            edit: match &card.content {
                Content::Image(image) => image.edit,
                _ => Edit::default(),
            },
            title: match &card.content {
                Content::Image(image) => image.title.clone(),
                _ => None,
            },
            color: card.color,
            style: card.style,
            icon: match &card.content {
                Content::Board(board) => board.icon.clone(),
                _ => None,
            },
            loops: matches!(&card.content, Content::File(file) if file.loops),
            tags: card.tags.clone(),
            comment: card.comment.clone(),
            is_locked: card.is_locked,
        }
    }

    pub fn wear(&mut self, other: &Self) {
        self.width = other.width;
        self.height = other.height;
        self.color = other.color;
        self.style = other.style;
        self.tags.clone_from(&other.tags);
    }

    pub fn wears(&self, other: &Self) -> bool {
        let mut dressed = self.clone();
        dressed.wear(other);
        dressed == *self
    }

    fn numbers(&self) -> [(&'static str, Option<f64>); 4] {
        let (x, y) = self.position.unzip();
        [("x", x), ("y", y), ("w", self.width), ("h", self.height)]
    }

    fn looks(&self) -> [(&'static str, Option<Value>); 11] {
        let [crop, rotate, flip] = self.edit.values();
        let color = self.color.map(|color| write_color(color).into());
        let style = self.style.map(|style| style.name().into());
        let icon = self.icon.clone().map(Value::from);
        let title = self.title.clone().map(Value::from);
        [
            crop,
            rotate,
            flip,
            ("title", title),
            ("color", color),
            ("style", style),
            ("icon", icon),
            ("loop", self.loops.then(|| true.into())),
            ("locked", self.is_locked.then(|| true.into())),
            ("tags", write_tags(&self.tags)),
            ("comment", self.comment.clone().map(Value::from)),
        ]
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Shift {
    pub name: String,
    pub from: Place,
    pub to: Place,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Note {
    text: String,
    on_disk: String,
}

impl Note {
    pub fn text(&self) -> &str {
        &self.text
    }

    fn new(on_disk: String) -> Self {
        let text = on_disk.strip_prefix(BYTE_ORDER_MARK).unwrap_or(&on_disk);
        Self {
            text: text.replace("\r\n", "\n"),
            on_disk,
        }
    }

    fn with_text(&self, text: &str) -> String {
        let mut written = String::new();
        if self.on_disk.starts_with(BYTE_ORDER_MARK) {
            written.push(BYTE_ORDER_MARK);
        }
        let first_line = self.on_disk.split_inclusive('\n').next();
        if first_line.is_some_and(|line| line.ends_with("\r\n")) {
            written.push_str(&text.replace('\n', "\r\n"));
        } else {
            written.push_str(text);
        }
        written
    }
}

#[derive(Debug)]
pub enum Error {
    Io(io::Error),
    Damaged(String),
    DamagedTrash(String),
    DamagedTags(String),
    Unreadable(Vec<String>),
    NoTag(String),
    TagTaken(String),
    Changed,
    Moved(String),
    LineMoved,
    ColumnMoved,
    Restacked,
    NotText,
    BadName,
    Taken,
    Gone(String),
    InsideItself,
    NotCover,
    BadZip(&'static str),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Error::Io(error) => write!(f, "{error}"),
            Error::Damaged(reason) => write!(f, "{LAYOUT_FILE} is damaged: {reason}"),
            Error::DamagedTrash(reason) => write!(f, "the trash index is damaged: {reason}"),
            Error::DamagedTags(reason) => write!(f, "{TAGS_FILE} is damaged: {reason}"),
            Error::Unreadable(boards) => write!(
                f,
                "nothing was changed, because the board.json of {} can't be read",
                boards.join(", ")
            ),
            Error::NoTag(name) => write!(f, "there is no tag called \"{name}\""),
            Error::TagTaken(name) => write!(f, "there is already a tag called \"{name}\""),
            Error::Changed => write!(f, "the file was changed by another program"),
            Error::Moved(name) => {
                write!(f, "{name} was changed or deleted by another program")
            }
            Error::LineMoved => {
                write!(f, "the line was changed or deleted by another program")
            }
            Error::ColumnMoved => {
                write!(f, "the column was changed or deleted by another program")
            }
            Error::Restacked => {
                write!(f, "the order of the cards was changed by another program")
            }
            Error::NotText => write!(f, "the file is not UTF-8 text"),
            Error::BadName => write!(
                f,
                "a name can't be empty, start or end with a dot, or have \\ / : * ? \" < > |"
            ),
            Error::Taken => write!(f, "something with that name already exists"),
            Error::Gone(name) => write!(f, "{name} is no longer in its board"),
            Error::InsideItself => write!(f, "a board can't go inside itself"),
            Error::NotCover => write!(
                f,
                "it is not a PNG, JPG, GIF or WebP image that can be read"
            ),
            Error::BadZip(reason) => write!(f, "{reason}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<io::Error> for Error {
    fn from(error: io::Error) -> Self {
        Error::Io(error)
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Contents {
    pub titles: Vec<String>,
    pub cards: Vec<Card>,
    pub columns: Vec<Column>,
    pub lines: Vec<Line>,
}

impl From<Vec<Card>> for Contents {
    fn from(cards: Vec<Card>) -> Self {
        Self {
            cards,
            ..Self::default()
        }
    }
}

pub fn read(dir: &Path) -> Result<Vec<Card>, Error> {
    open(dir, &[]).map(|contents| contents.cards)
}

pub fn open(root: &Path, path: &[String]) -> Result<Contents, Error> {
    let dir = &board_dir(root, path);
    let mut layout = Layout::read(dir)?;
    layout.find_renamed(dir);
    let mut order = HashMap::new();
    for (index, entry) in layout.cards().iter().enumerate() {
        if let Some(name) = entry_name(entry) {
            order.entry(name).or_insert((index, entry));
        }
    }

    let mut found = Vec::new();
    for file in fs::read_dir(dir)? {
        let file = file?;
        let name = file.file_name().to_string_lossy().into_owned();
        if !is_card(&name) {
            continue;
        }
        let (index, entry) = match order.get(&normalized(&name)) {
            Some((index, entry)) => (*index, Some(*entry)),
            None => (usize::MAX, None),
        };
        found.push((index, Card::read(root, &file.path(), name, entry)));
    }
    found.sort_by(|(a, left), (b, right)| a.cmp(b).then_with(|| left.name.cmp(&right.name)));
    let cards: Vec<_> = found.into_iter().map(|(_, card)| card).collect();
    let names = cards
        .iter()
        .map(|card| (normalized(&card.name), card.name.clone()))
        .collect();
    Ok(Contents {
        titles: read_titles(root, path),
        columns: layout.columns(&names),
        lines: layout.lines(&names),
        cards,
    })
}

pub fn save_moves(dir: &Path, moves: &[Move]) -> Result<(), Error> {
    let mut layout = Layout::read(dir)?;
    for moved in moves {
        layout.place(dir, moved);
    }
    layout.write(dir)
}

pub fn shift(dir: &Path, shifts: &[Shift]) -> Result<(), Error> {
    change(dir, shifts, &[], &[])
}

pub fn change(
    dir: &Path,
    shifts: &[Shift],
    columns: &[ColumnChange],
    lines: &[LineChange],
) -> Result<(), Error> {
    if shifts.is_empty() && columns.is_empty() && lines.is_empty() {
        return Ok(());
    }
    let mut layout = Layout::read(dir)?;
    layout.change(dir, shifts, columns, lines)?;
    layout.write(dir)
}

pub fn read_note(dir: &Path, name: &str) -> Result<Note, Error> {
    let bytes = fs::read(dir.join(name))?;
    let on_disk = String::from_utf8(bytes).map_err(|_| Error::NotText)?;
    Ok(Note::new(on_disk))
}

pub fn save_note(dir: &Path, name: &str, before: &Note, text: &str) -> Result<Note, Error> {
    let text = text.replace("\r\n", "\n");
    if text == before.text {
        return Ok(before.clone());
    }
    let written = before.with_text(&text);
    let path = dir.join(name);
    match fs::read(&path) {
        Ok(bytes) if bytes == written.as_bytes() => {}
        Ok(bytes) if bytes == before.on_disk.as_bytes() => write_file(&path, written.as_bytes())?,
        Ok(_) => return Err(Error::Changed),
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Err(Error::Changed),
        Err(error) => return Err(error.into()),
    }
    Ok(Note {
        text,
        on_disk: written,
    })
}

pub fn change_note(dir: &Path, name: &str, before: &str, text: &str) -> Result<(), Error> {
    let note = read_note(dir, name)?;
    if note.text != before {
        return Err(Error::Moved(name.into()));
    }
    save_note(dir, name, &note, text).map(|_| ())
}

pub fn replace_note(dir: &Path, name: &str, text: &str) -> Result<Note, Error> {
    let before = match read_note(dir, name) {
        Ok(note) => note,
        Err(Error::Io(error)) if error.kind() != io::ErrorKind::NotFound => {
            return Err(error.into());
        }
        Err(_) => Note::new(String::new()),
    };
    let written = before.with_text(&text.replace("\r\n", "\n"));
    fs::create_dir_all(dir)?;
    write_file(&dir.join(name), written.as_bytes())?;
    Ok(Note::new(written))
}

fn is_card(name: &str) -> bool {
    !name.starts_with('.') && !IGNORED.contains(&name)
}

pub fn takes_tags(name: &str) -> bool {
    !synced::is_synced(name)
}

fn card_names(dir: &Path) -> io::Result<Names> {
    let mut names = Names::new();
    for file in fs::read_dir(dir)? {
        let name = file?.file_name().to_string_lossy().into_owned();
        if is_card(&name) {
            names.insert(normalized(&name), name);
        }
    }
    Ok(names)
}

fn count_inside(dir: &Path) -> (usize, usize) {
    let files = fs::read_dir(dir).into_iter().flatten().flatten();
    let shown = files.filter(|file| is_card(&file.file_name().to_string_lossy()));
    let is_board = |file: &fs::DirEntry| {
        file.path().is_dir() || is_shortcut(&file.file_name().to_string_lossy())
    };
    let (boards, cards): (Vec<_>, Vec<_>) = shown.partition(is_board);
    (boards.len(), cards.len())
}

impl Card {
    pub(crate) fn read(root: &Path, path: &Path, name: String, entry: Option<&Value>) -> Self {
        let number = |key| entry.and_then(|entry| entry.get(key)?.as_f64());
        let card = Self {
            content: read_content(root, path, &name, entry),
            position: number("x").zip(number("y")),
            width: number("w").filter(|w| *w > 0.0),
            height: number("h").filter(|h| *h > 0.0),
            color: entry.and_then(read_color),
            style: entry.and_then(Style::read),
            tags: entry
                .filter(|_| takes_tags(&name))
                .map_or_else(Vec::new, read_tags),
            comment: entry.and_then(|entry| read_text(entry, "comment")),
            is_locked: entry.is_some_and(|entry| is_on(entry, "locked")),
            name,
        };
        if synced::is_synced(&card.name) && path.is_file() {
            synced::dress(root, path, card)
        } else {
            card
        }
    }
}

fn read_content(root: &Path, path: &Path, name: &str, entry: Option<&Value>) -> Content {
    let text = |key| entry.and_then(|entry| entry.get(key)?.as_str());
    if path.is_dir() {
        let (boards, cards) = count_inside(path);
        return Content::Board(Board {
            title: read_title(path),
            boards,
            cards,
            icon: text("icon").map(String::from),
            cover: read_cover(path),
        });
    }
    let file = || {
        Content::File(File::read(
            path,
            name,
            entry.is_some_and(|entry| is_on(entry, "loop")),
        ))
    };
    if !path.is_file() {
        return file();
    }
    if image::is_image(name) {
        let edit = entry.and_then(Value::as_object).map(Edit::read);
        let title = entry.and_then(|entry| read_text(entry, "title"));
        return image::read(path, title, edit.unwrap_or_default())
            .map_or_else(file, Content::Image);
    }
    if is_shortcut(name) {
        return Content::Shortcut(Shortcut::read(root, path));
    }
    if is_link(name) {
        let text = fs::read(path).unwrap_or_default();
        return Content::Link(Link::read(&String::from_utf8_lossy(&text)));
    }
    if !name.to_lowercase().ends_with(".md") {
        return file();
    }
    match fs::read(path) {
        Ok(bytes) => Content::Note(String::from_utf8_lossy(&bytes).into_owned()),
        Err(_) => file(),
    }
}

fn is_on(entry: &Value, key: &str) -> bool {
    entry.get(key) == Some(&Value::Bool(true))
}

fn normalized(name: &str) -> String {
    name.nfc().collect()
}

fn entry_name(entry: &Value) -> Option<String> {
    entry.get("name")?.as_str().map(normalized)
}

fn set(entry: &mut Map<String, Value>, key: &str, value: Option<Value>) {
    match value {
        Some(value) => entry.insert(key.into(), value),
        None => entry.shift_remove(key),
    };
}

fn end_name(line: &mut Value, end: &str) -> Option<String> {
    end_card(line, end)?.as_str().map(normalized)
}

fn end_card<'a>(line: &'a mut Value, end: &str) -> Option<&'a mut Value> {
    let end = line.get_mut(end)?;
    if end.is_string() {
        Some(end)
    } else {
        end.get_mut("card")
    }
}

fn rename_ends(line: &mut Value, from: &str, to: &str) {
    for end in ["from", "to"] {
        if end_name(line, end).as_deref() == Some(from)
            && let Some(card) = end_card(line, end)
        {
            *card = to.into();
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
struct Layout {
    root: Map<String, Value>,
    ends_with_newline: bool,
}

impl Layout {
    fn read(dir: &Path) -> Result<Self, Error> {
        let bytes = match fs::read(dir.join(LAYOUT_FILE)) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == io::ErrorKind::NotFound => b"{}\n".to_vec(),
            Err(error) => return Err(error.into()),
        };
        let root = match serde_json::from_slice(&bytes) {
            Ok(Value::Object(root)) => root,
            Ok(_) => return Err(Error::Damaged("it is not an object".into())),
            Err(error) => return Err(Error::Damaged(error.to_string())),
        };
        if root.get("cards").is_some_and(|cards| !cards.is_array()) {
            return Err(Error::Damaged("\"cards\" is not a list".into()));
        }
        Ok(Self {
            root,
            ends_with_newline: bytes.ends_with(b"\n"),
        })
    }

    fn change(
        &mut self,
        dir: &Path,
        shifts: &[Shift],
        columns: &[ColumnChange],
        lines: &[LineChange],
    ) -> Result<(), Error> {
        for shift in shifts {
            self.shift(dir, shift)?;
        }
        if !columns.is_empty() {
            self.change_columns(&card_names(dir)?, columns)?;
        }
        for line in lines {
            self.change_line(dir, line)?;
        }
        Ok(())
    }

    fn cards(&self) -> &[Value] {
        self.root
            .get("cards")
            .and_then(Value::as_array)
            .map_or(&[], Vec::as_slice)
    }

    fn columns(&self, names: &Names) -> Vec<Column> {
        let entries = self.root.get("columns").and_then(Value::as_array);
        let entries = entries.into_iter().flatten().enumerate();
        let (mut ids, mut taken) = (HashSet::new(), HashSet::new());
        entries
            .filter_map(|(index, entry)| {
                let mut column = Column::read(entry, index, names)?;
                if !ids.insert(column.id.clone()) {
                    return None;
                }
                column.cards.retain(|card| taken.insert(card.clone()));
                Some(column)
            })
            .collect()
    }

    fn change_columns(&mut self, names: &Names, changes: &[ColumnChange]) -> Result<(), Error> {
        let shown = self.columns(names);
        let columns = self.root.entry("columns").or_insert_with(|| json!([]));
        let columns = columns
            .as_array_mut()
            .ok_or_else(|| Error::Damaged("\"columns\" is not a list".into()))?;
        for change in changes {
            let is_it =
                |column: &Value| column.get("id").and_then(Value::as_str) == Some(change.id());
            let index = columns.iter().position(is_it);
            let shown = shown.iter().find(|column| column.id == change.id());
            match (&change.from, &change.to, index.zip(shown)) {
                (None, Some(to), None) => to.insert_in(columns, names),
                (Some(from), None, Some((index, shown))) if from.is_like(shown) => {
                    columns.remove(index);
                }
                (Some(from), Some(to), Some((index, shown))) => {
                    let entry = columns[index].as_object_mut().ok_or(Error::ColumnMoved)?;
                    if !from.change(to, shown, entry, names) {
                        return Err(Error::ColumnMoved);
                    }
                }
                _ => return Err(Error::ColumnMoved),
            }
        }
        if columns.is_empty() {
            self.root.shift_remove("columns");
        }
        Ok(())
    }

    fn lines(&self, names: &Names) -> Vec<Line> {
        let columns = self.columns(names);
        let has = |id: &str| columns.iter().any(|column| column.id == id);
        let mut ids = HashSet::new();
        let entries = self.root.get("lines").and_then(Value::as_array);
        let lines = entries.into_iter().flatten().filter_map(Line::read);
        lines
            .filter_map(|mut line| {
                for end in line.ends_mut() {
                    if end.column().is_some_and(|id| !has(id)) {
                        return None;
                    }
                    if let End::Card(card) | End::Pin { card, .. } = end {
                        *card = (*names.get(&normalized(card))?).clone();
                    }
                }
                ids.insert(line.id.clone()).then_some(line)
            })
            .collect()
    }

    fn change_line(&mut self, dir: &Path, change: &LineChange) -> Result<(), Error> {
        let mut ends = change.to.iter().flat_map(Line::ends);
        let gone = ends.find_map(|end| end.card().filter(|card| !dir.join(card).exists()));
        if let Some(card) = gone {
            return Err(Error::Moved(card.into()));
        }
        let has = |id: &str| {
            let mut columns = self
                .root
                .get("columns")
                .and_then(Value::as_array)
                .into_iter()
                .flatten();
            columns.any(|column| column.get("id").and_then(Value::as_str) == Some(id))
        };
        let mut ends = change
            .to
            .iter()
            .flat_map(Line::ends)
            .filter_map(End::column);
        if ends.any(|id| !has(id)) {
            return Err(Error::ColumnMoved);
        }
        let lines = self.root.entry("lines").or_insert_with(|| json!([]));
        let lines = lines
            .as_array_mut()
            .ok_or_else(|| Error::Damaged("\"lines\" is not a list".into()))?;
        let is_it = |line: &Value| line.get("id").and_then(Value::as_str) == Some(change.id());
        let index = lines.iter().position(is_it);
        match (&change.from, &change.to, index) {
            (None, Some(to), None) => lines.push(to.entry().into()),
            (Some(from), None, Some(index)) => {
                let shown = Line::read(&lines[index]).ok_or(Error::LineMoved)?;
                if shown.values() != from.values() {
                    return Err(Error::LineMoved);
                }
                lines.remove(index);
            }
            (Some(from), Some(to), Some(index)) => {
                let entry = lines[index].as_object_mut().ok_or(Error::LineMoved)?;
                if !from.change(to, entry) {
                    return Err(Error::LineMoved);
                }
            }
            _ => return Err(Error::LineMoved),
        }
        if lines.is_empty() {
            self.root.shift_remove("lines");
        }
        Ok(())
    }

    fn entry(&mut self, dir: &Path, name: &str) -> Option<&mut Map<String, Value>> {
        let id = normalized(name);
        let cards = self.root.entry("cards").or_insert_with(|| json!([]));
        let cards = cards.as_array_mut()?;
        let mut index = cards
            .iter()
            .position(|entry| entry_name(entry).as_ref() == Some(&id));
        if index.is_none() && dir.join(name).exists() {
            index = Some(cards.len());
            cards.push(json!({ "name": id }));
        }
        cards[index?].as_object_mut()
    }

    fn shift(&mut self, dir: &Path, Shift { name, from, to }: &Shift) -> Result<(), Error> {
        let moved = || Error::Moved(name.clone());
        if !dir.join(name).exists() {
            return Err(moved());
        }
        let entry = self.entry(dir, name).ok_or_else(moved)?;
        let shown = |entry: &Map<String, Value>, key| entry.get(key).and_then(Value::as_f64);
        if to.position.is_some() && shown(entry, "x").zip(shown(entry, "y")).is_none() {
            entry.shift_remove("x");
            entry.shift_remove("y");
        }
        for ((key, from), (_, to)) in from.numbers().into_iter().zip(to.numbers()) {
            if from == to {
                continue;
            }
            if shown(entry, key) != from {
                return Err(moved());
            }
            set(entry, key, to.map(number));
        }
        let value = Value::Object(entry.clone());
        let shown = Place {
            edit: Edit::read(entry),
            title: read_text(&value, "title"),
            color: read_color(&value),
            style: Style::read(&value),
            icon: value.get("icon").and_then(Value::as_str).map(String::from),
            loops: is_on(&value, "loop"),
            is_locked: is_on(&value, "locked"),
            tags: read_tags(&value),
            comment: read_text(&value, "comment"),
            ..Place::default()
        };
        let looks = from.looks().into_iter().zip(to.looks());
        for (((key, from), (_, to)), (_, shown)) in looks.zip(shown.looks()) {
            if from == to {
                continue;
            }
            if shown != from {
                return Err(moved());
            }
            set(entry, key, to);
        }
        if entry.len() == 1
            && let Some(cards) = self.array("cards")
        {
            let id = Some(normalized(name));
            cards.retain(|card| entry_name(card) != id);
        }
        Ok(())
    }

    fn place(&mut self, dir: &Path, moved: &Move) {
        let Some(entry) = self.entry(dir, &moved.name) else {
            return;
        };
        entry.insert("x".into(), moved.x.into());
        entry.insert("y".into(), moved.y.into());
        if let Some(width) = moved.width {
            entry.insert("w".into(), width.into());
        }
        match moved.height {
            Some(Height::Fixed(height)) => {
                entry.insert("h".into(), height.into());
            }
            Some(Height::Auto) => {
                entry.shift_remove("h");
            }
            None => {}
        }
    }

    fn list(&mut self, key: &str) -> impl Iterator<Item = &mut Value> {
        self.array(key).into_iter().flatten()
    }

    fn array(&mut self, key: &str) -> Option<&mut Vec<Value>> {
        self.root.get_mut(key)?.as_array_mut()
    }

    fn add(&mut self, entry: Value) {
        let name = entry_name(&entry);
        let cards = self.root.entry("cards").or_insert_with(|| json!([]));
        if let Some(cards) = cards.as_array_mut() {
            cards.retain(|card| entry_name(card) != name);
            cards.push(entry);
        }
    }

    fn rename(&mut self, from: &str, to: &str) {
        self.rename_by(|name| (name == from).then(|| to.into()));
    }

    fn rename_by(&mut self, new_name: impl Fn(&str) -> Option<String>) {
        let rename = |value: Option<&mut Value>| {
            if let Some(value) = value
                && let Some(new) = value.as_str().and_then(|name| new_name(&normalized(name)))
            {
                *value = new.into();
            }
        };
        self.list("cards")
            .for_each(|card| rename(card.get_mut("name")));
        for column in self.list("columns") {
            rename(column.get_mut("above"));
            let cards = column.get_mut("cards").and_then(Value::as_array_mut);
            cards
                .into_iter()
                .flatten()
                .for_each(|card| rename(Some(card)));
        }
        for line in self.list("lines") {
            for end in ["from", "to"] {
                rename(end_card(line, end));
            }
        }
    }

    fn write(&self, dir: &Path) -> Result<(), Error> {
        let mut bytes = serde_json::to_vec_pretty(&self.root).map_err(io::Error::from)?;
        if self.ends_with_newline {
            bytes.push(b'\n');
        }
        Ok(write_file(&dir.join(LAYOUT_FILE), &bytes)?)
    }
}

pub fn write_file(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let temporary = temporary_beside(path);
    let written = fs::File::create(&temporary)
        .and_then(|mut file| {
            file.write_all(bytes)?;
            file.sync_all()
        })
        .and_then(|()| replace(&temporary, path));
    if written.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    written
}

fn temporary_beside(path: &Path) -> PathBuf {
    static COUNT: AtomicUsize = AtomicUsize::new(0);
    let count = COUNT.fetch_add(1, Ordering::Relaxed);
    path.with_file_name(format!(".mosa.{}.{count}.tmp", process::id()))
}

fn replace(from: &Path, to: &Path) -> io::Result<()> {
    for _ in 0..10 {
        match fs::rename(from, to) {
            Err(error) if error.kind() == io::ErrorKind::PermissionDenied => {
                thread::sleep(Duration::from_millis(20));
            }
            result => return result,
        }
    }
    fs::rename(from, to)
}

use std::fs;
use std::hash::{BuildHasher, RandomState};
use std::io;
use std::path::{Component, Path, PathBuf};

use jiff::Timestamp;
use serde_json::{Map, Value, json};

use crate::create::free_name;
use crate::edit::number;
use crate::project::move_inside;
use crate::references::{entries_at, follow, follow_since, inside};
use crate::synced::{hand_over, reclaim, take_look};
use crate::title::{free_folder, keep_title, read_title, read_titles};
use crate::{
    Card, Error, Flaw, Layout, Where, end_name, entry_name, normalized, rename_ends, replace, set,
    write_file,
};

pub(crate) const TRASH: &str = ".mosa/trash";
pub(crate) const OLD_TRASH: &str = ".trash";
const INDEX: &str = "index.json";
const STEP: f64 = 120.0;
pub(crate) const ENDS: [&str; 2] = ["from", "to"];

#[derive(Clone, Debug, PartialEq)]
pub struct Trashed {
    pub id: String,
    pub path: Vec<String>,
    pub titles: Vec<String>,
    pub deleted_at: Option<Timestamp>,
    pub card: Card,
}

impl Trashed {
    pub fn file(&self, root: &Path) -> PathBuf {
        root.join(TRASH).join(&self.id).join(&self.card.name)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Restored {
    pub path: Vec<String>,
    pub name: String,
    pub left: Vec<Where>,
}

#[derive(Clone, Debug)]
pub struct Dropped {
    pub name: String,
    pub spot: (i64, i64),
    pub left: Vec<Where>,
    saved: Value,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Returned {
    pub id: String,
    pub left: Vec<Where>,
}

enum Goal<'a> {
    Home,
    Undo(&'a Removed),
    Spot(&'a [String], (i64, i64)),
}

#[derive(Clone, Debug)]
pub struct Removed {
    pub id: String,
    pub left: Vec<Where>,
    name: String,
    before: Layout,
    after: Layout,
}

pub(crate) struct Entry {
    pub(crate) id: String,
    pub(crate) name: String,
    path: Vec<String>,
}

impl Entry {
    fn new(value: &Value) -> Option<Self> {
        let text = |key| value.get(key)?.as_str().map(String::from);
        let path = value.get("path")?.as_array()?.iter();
        let entry = Self {
            id: text("id")?,
            name: text("name")?,
            path: path
                .map(|name| name.as_str().map(String::from))
                .collect::<Option<_>>()?,
        };
        let is_safe = is_plain(&entry.id)
            && is_plain(&entry.name)
            && entry.path.iter().all(|name| is_plain(name));
        is_safe.then_some(entry)
    }

    pub(crate) fn at(&self) -> Vec<String> {
        [&self.path[..], std::slice::from_ref(&self.name)].concat()
    }

    pub(crate) fn find(&self, root: &Path, target: &[String]) -> Option<PathBuf> {
        let inside = inside(target, &self.at())?;
        Some(board_dir(&self.file(root), inside))
    }

    fn holder(&self, root: &Path) -> PathBuf {
        root.join(TRASH).join(&self.id)
    }

    pub(crate) fn file(&self, root: &Path) -> PathBuf {
        self.holder(root).join(&self.name)
    }
}

pub(crate) fn is_plain(name: &str) -> bool {
    let mut parts = Path::new(name).components();
    matches!(parts.next(), Some(Component::Normal(part)) if part == name)
        && parts.next().is_none()
        && !name.contains(['/', '\\'])
}

pub(crate) fn read_index(root: &Path) -> Result<Vec<Value>, Error> {
    read_list(&root.join(TRASH))
}

fn read_list(trash: &Path) -> Result<Vec<Value>, Error> {
    let bytes = match fs::read(trash.join(INDEX)) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error.into()),
    };
    match serde_json::from_slice(&bytes) {
        Ok(Value::Array(entries)) => Ok(entries),
        Ok(_) => Err(Error::DamagedTrash(Flaw::NotList)),
        Err(error) => Err(Error::DamagedTrash(Flaw::Syntax(error.to_string()))),
    }
}

pub(crate) fn write_index(root: &Path, entries: &[Value]) -> Result<(), Error> {
    let mut bytes = serde_json::to_vec_pretty(entries).map_err(io::Error::from)?;
    bytes.push(b'\n');
    Ok(write_file(&root.join(TRASH).join(INDEX), &bytes)?)
}

pub(crate) fn take_trash(root: &Path, board: &[String]) -> Result<(), Error> {
    let (old, new) = (board_dir(root, board).join(OLD_TRASH), root.join(TRASH));
    if !old.is_dir() {
        return Ok(());
    }
    if !new.exists() && board.is_empty() {
        return Ok(replace(&old, &new)?);
    }
    fs::create_dir_all(&new)?;
    let mut entries = read_index(root)?;
    for mut value in read_list(&old)? {
        let Some(entry) = Entry::new(&value) else {
            continue;
        };
        if old.join(&entry.id).exists() && !entries.iter().any(|it| has_id(it, &entry.id)) {
            value["path"] = [board, &entry.path].concat().into();
            entries.push(value);
        }
    }
    write_index(root, &entries)?;
    move_inside(&old, &new)?;
    let _ = fs::remove_file(old.join(INDEX));
    let _ = fs::remove_dir(old);
    Ok(())
}

pub(crate) fn read_entries(root: &Path) -> Vec<Entry> {
    let entries = read_index(root).unwrap_or_default();
    entries.iter().filter_map(Entry::new).collect()
}

pub(crate) fn move_entries(
    root: &Path,
    follow: impl Fn(&[String]) -> Option<Vec<String>>,
) -> Result<(), Error> {
    let mut entries = read_index(root)?;
    let mut has_moved = false;
    for value in &mut entries {
        if let Some(entry) = Entry::new(value)
            && let Some(path) = follow(&entry.path)
        {
            value["path"] = path.into();
            has_moved = true;
        }
    }
    if has_moved {
        write_index(root, &entries)?;
    }
    Ok(())
}

pub(crate) fn find_in_trash(root: &Path, target: &[String]) -> Option<(PathBuf, Option<String>)> {
    if !target.iter().all(|name| is_plain(name)) {
        return None;
    }
    read_entries(root).into_iter().find_map(|entry| {
        let file = entry.find(root, target).filter(|file| file.exists())?;
        let is_whole = target.len() == entry.at().len();
        Some((file, is_whole.then_some(entry.id)))
    })
}

pub(crate) fn rename_entry(root: &Path, id: &str, to: &str) -> Result<Map<String, Value>, Error> {
    let mut entries = read_index(root)?;
    let (entry, _) = find(&entries, id)?;
    let mut look = Map::new();
    let mut found = entries.iter_mut().filter(|value| has_id(value, id));
    if let Some(value) = found.next() {
        value["name"] = to.into();
        if let Some(card) = value.get_mut("layout").and_then(Value::as_object_mut) {
            card.insert("name".into(), to.into());
            look = take_look(card);
        }
        let lines = value.get_mut("lines").and_then(Value::as_array_mut);
        for line in lines.into_iter().flatten() {
            rename_ends(line, &entry.name, to);
        }
    }
    write_index(root, &entries)?;
    Ok(look)
}

fn has_id(value: &Value, id: &str) -> bool {
    value.get("id").and_then(Value::as_str) == Some(id)
}

fn find(entries: &[Value], id: &str) -> Result<(Entry, Value), Error> {
    entries
        .iter()
        .find(|value| has_id(value, id))
        .and_then(|value| Some((Entry::new(value)?, value.clone())))
        .ok_or_else(|| io::Error::from(io::ErrorKind::NotFound).into())
}

pub(crate) fn board_dir(root: &Path, path: &[String]) -> PathBuf {
    let mut dir = root.to_path_buf();
    dir.extend(path);
    dir
}

fn new_id() -> String {
    let random = RandomState::new().hash_one(0) as u32;
    format!("{}-{random:08x}", Timestamp::now().as_millisecond())
}

fn kind(path: &Path, name: &str) -> &'static str {
    let extension = Path::new(name).extension().unwrap_or_default();
    let extension = extension.to_string_lossy().to_lowercase();
    match extension.as_str() {
        _ if path.is_dir() => "board",
        "md" | "synced" => "note",
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "avif" | "svg" => "image",
        "link" => "link",
        "shortcut" => "shortcut",
        _ => "file",
    }
}

pub fn trash(
    root: &Path,
    path: &[String],
    name: &str,
    leaving: &[String],
) -> Result<Removed, Error> {
    let dir = board_dir(root, path);
    let mut entries = read_index(root)?;
    Layout::read(&dir)?;
    let (mut from, mut card) = (dir.join(name), normalized(name));
    let is_board = fs::symlink_metadata(&from)?.is_dir();
    let handed = hand_over(root, path, &card, leaving)?;
    if !is_board && let Some([copy]) = handed.copies.first().map(Vec::as_slice) {
        (from, card) = (dir.join(copy), copy.clone());
    }
    let mut layout = Layout::read(&dir)?;
    let before = layout.clone();

    let id = new_id();
    let mut entry = Map::new();
    entry.insert("id".into(), id.clone().into());
    entry.insert("name".into(), card.clone().into());
    entry.insert("type".into(), kind(&from, &card).into());
    let path = path.iter().map(|name| normalized(name).into()).collect();
    entry.insert("path".into(), Value::Array(path));
    layout.take(&card, &mut entry);
    if !handed.copies.is_empty() {
        entry.insert("handed".into(), json!(handed.copies));
    }
    let now = Timestamp::now().strftime("%Y-%m-%dT%H:%M:%S%.3fZ");
    entry.insert("deletedAt".into(), now.to_string().into());
    entries.push(entry.into());

    fs::create_dir_all(root.join(TRASH))?;
    let holder = root.join(TRASH).join(&id);
    fs::create_dir(&holder)?;
    let to = holder.join(&card);
    let moved = replace(&from, &to)
        .map_err(Error::from)
        .and_then(|()| write_index(root, &entries))
        .and_then(|()| {
            layout.write(&dir).inspect_err(|_| {
                entries.pop();
                let _ = write_index(root, &entries);
            })
        });
    if moved.is_err() {
        let _ = replace(&to, &from);
        let _ = fs::remove_dir(&holder);
    }
    moved.map(|()| Removed {
        id,
        left: handed.left,
        name: card,
        before,
        after: layout,
    })
}

pub fn read_trash(root: &Path) -> Result<Vec<Trashed>, Error> {
    let mut found = Vec::new();
    for value in read_index(root)? {
        let Some(entry) = Entry::new(&value) else {
            continue;
        };
        let file = entry.file(root);
        if fs::symlink_metadata(&file).is_err() {
            continue;
        }
        let deleted_at = value.get("deletedAt").and_then(Value::as_str);
        found.push(Trashed {
            deleted_at: deleted_at.and_then(|time| time.parse().ok()),
            card: Card::read(root, &file, entry.name, value.get("layout")),
            id: entry.id,
            titles: read_titles(root, &entry.path),
            path: entry.path,
        });
    }
    found.reverse();
    found.sort_by_key(|card| std::cmp::Reverse(card.deleted_at));
    Ok(found)
}

pub fn restore(root: &Path, id: &str) -> Result<Restored, Error> {
    bring_back(root, id, &Goal::Home)
}

pub fn restore_at(
    root: &Path,
    id: &str,
    path: &[String],
    spot: (i64, i64),
) -> Result<Dropped, Error> {
    let (_, saved) = find(&read_index(root)?, id)?;
    let Restored { name, left, .. } = bring_back(root, id, &Goal::Spot(path, spot))?;
    Ok(Dropped {
        name,
        spot,
        left,
        saved,
    })
}

pub fn undo_restore_at(root: &Path, path: &[String], dropped: &Dropped) -> Result<Returned, Error> {
    let Removed { id, mut left, .. } = trash(root, path, &dropped.name, &[])?;
    match return_entry(root, &id, dropped) {
        Ok(others) => left.extend(others),
        Err(_) => left.push(Where::Trash),
    }
    Ok(Returned { id, left })
}

fn return_entry(root: &Path, id: &str, dropped: &Dropped) -> Result<Vec<Where>, Error> {
    let old = entries_at(root);
    let mut entries = read_index(root)?;
    let (now, _) = find(&entries, id)?;
    let Some(before) = Entry::new(&dropped.saved) else {
        return Ok(Vec::new());
    };
    let extension = |name: &str| Path::new(name).extension().map(ToOwned::to_owned);
    let is_same_file = now.name == normalized(&dropped.name)
        && (now.file(root).is_dir() || extension(&now.name) == extension(&before.name));
    let name = if is_same_file {
        before.name.clone()
    } else {
        now.name.clone()
    };
    for value in entries.iter_mut().filter(|value| has_id(value, id)) {
        let Some(entry) = value.as_object_mut() else {
            continue;
        };
        let saved = |key: &str| dropped.saved.get(key).cloned();
        entry.insert("name".into(), name.clone().into());
        for key in ["path", "column", "deletedAt"] {
            set(entry, key, saved(key));
        }
        if now.path != before.path {
            set(entry, "lines", saved("lines"));
        }
        for line in entry
            .get_mut("lines")
            .and_then(Value::as_array_mut)
            .into_iter()
            .flatten()
        {
            rename_ends(line, &now.name, &name);
            rename_ends(line, &before.name, &name);
        }
        if let Some(card) = entry.get_mut("layout").and_then(Value::as_object_mut) {
            card.insert("name".into(), name.clone().into());
            for key in ["x", "y"] {
                let place = dropped.saved.get("layout").and_then(|card| card.get(key));
                set(card, key, place.cloned());
            }
        }
    }
    let (from, to) = (now.file(root), now.holder(root).join(&name));
    replace(&from, &to)?;
    write_index(root, &entries).inspect_err(|_| {
        let _ = replace(&to, &from);
    })?;
    let home = [&before.path[..], &[name]].concat();
    let is_replaced = board_dir(root, &home).exists();
    Ok(follow_since(root, &[(now.at(), home)], !is_replaced, &old))
}

pub fn undo_trash(root: &Path, removed: &Removed) -> Result<Restored, Error> {
    bring_back(root, &removed.id, &Goal::Undo(removed))
}

fn bring_back(root: &Path, id: &str, goal: &Goal) -> Result<Restored, Error> {
    let mut entries = read_index(root)?;
    let (entry, mut saved) = find(&entries, id)?;
    let file = entry.file(root);
    fs::symlink_metadata(&file)?;
    let mut path = entry.path.clone();
    let mut dir = board_dir(root, &path);
    if let Goal::Spot(board, spot) = goal {
        path = board.iter().map(|name| normalized(name)).collect();
        dir = board_dir(root, board);
        put_at(&mut saved, *spot);
    }
    if !dir.is_dir() {
        if !matches!(goal, Goal::Home) {
            return Err(io::Error::from(io::ErrorKind::NotFound).into());
        }
        (path, dir) = (Vec::new(), root.to_path_buf());
    }
    let mut layout = Layout::read(&dir)?;
    let mut name = entry.name.clone();
    if free_name(&dir, &name, "")? != name {
        let extension = match Path::new(&name).extension() {
            Some(extension) => format!(".{}", extension.to_string_lossy()),
            _ => String::new(),
        };
        name = if file.is_dir() {
            let title = read_title(&file).unwrap_or(name);
            free_folder(&dir, &title, None)?
        } else {
            let base = &name[..name.len() - extension.len()];
            free_name(&dir, &format!("{base} (restored)"), &extension)?
        };
    }
    let to = dir.join(&name);
    replace(&file, &to)?;
    if name != entry.name && to.is_dir() {
        keep_title(&to, &entry.name);
    }

    entries.retain(|value| !has_id(value, id));
    match goal {
        Goal::Undo(removed)
            if [&entry.name, &removed.name] == [&name; 2] && layout == removed.after =>
        {
            layout = removed.before.clone();
            if let Some(saved) = saved.get("layout") {
                layout.put_in_place(saved);
            }
        }
        _ => {
            let same_board = path == entry.path;
            layout.give_back(&entry, &name, &saved, same_board, &mut entries, &dir);
        }
    }
    layout.write(&dir).inspect_err(|_| {
        let _ = replace(&to, &file);
    })?;
    let _ = write_index(root, &entries);
    let _ = fs::remove_dir(entry.holder(root));
    let (from, to) = (entry.at(), [&path[..], &[name.clone()]].concat());
    let is_replaced = board_dir(root, &from).exists();
    let mut left = follow(root, &[(from, to.clone())], !is_replaced);
    let handed = saved.get("handed");
    if let Some(original) = reclaim(root, &to, handed, matches!(goal, Goal::Undo(_)), &mut left) {
        name = original;
    }
    Ok(Restored { path, name, left })
}

fn put_at(saved: &mut Value, (x, y): (i64, i64)) {
    let Some(entry) = saved.as_object_mut() else {
        return;
    };
    entry.shift_remove("column");
    let card = entry.entry("layout").or_insert_with(|| json!({}));
    if !card.is_object() {
        *card = json!({});
    }
    card["x"] = x.into();
    card["y"] = y.into();
}

pub fn delete_forever(root: &Path, id: &str) -> Result<(), Error> {
    let mut entries = read_index(root)?;
    let (entry, _) = find(&entries, id)?;
    match fs::remove_dir_all(entry.holder(root)) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error.into()),
        _ => {}
    }
    entries.retain(|value| !has_id(value, id));
    write_index(root, &entries)
}

pub fn empty_trash(root: &Path) -> Result<(), Error> {
    read_index(root)?;
    match fs::remove_dir_all(root.join(TRASH)) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error.into()),
        _ => Ok(()),
    }
}

impl Layout {
    fn put_in_place(&mut self, saved: &Value) {
        let name = entry_name(saved);
        let mut cards = self.list("cards");
        if let Some(card) = cards.find(|card| entry_name(card) == name) {
            *card = saved.clone();
        }
    }

    pub(crate) fn take(&mut self, name: &str, entry: &mut Map<String, Value>) {
        let is_card = |value: &Value| entry_name(value).as_deref() == Some(name);
        let is_name = |value: &Value| value.as_str().map(normalized).as_deref() == Some(name);
        let mut below = None;
        if let Some(cards) = self.array("cards") {
            if let Some(at) = cards.iter().position(is_card) {
                entry.insert("layout".into(), cards[at].clone());
                below = cards[..at].iter().rev().find_map(entry_name);
            }
            cards.retain(|card| !is_card(card));
        }
        for column in self.list("columns") {
            if column.get("above").is_some_and(is_name)
                && let Some(column) = column.as_object_mut()
            {
                match &below {
                    Some(below) => column.insert("above".into(), below.clone().into()),
                    None => column.shift_remove("above"),
                };
            }
            let id = column.get("id").cloned();
            let place = |key| column.get(key).and_then(Value::as_f64).unwrap_or_default();
            let (x, y) = (place("x"), place("y"));
            let cards = column.get_mut("cards").and_then(Value::as_array_mut);
            if let Some(cards) = cards
                && let Some(index) = cards.iter().position(is_name)
            {
                cards.retain(|card| !is_name(card));
                let y = number(y + index as f64 * STEP);
                let place = json!({ "id": id, "index": index, "x": number(x), "y": y });
                entry.insert("column".into(), place);
            }
        }
        if let Some(lines) = self.array("lines") {
            let touches = |line: &mut Value| {
                ENDS.iter()
                    .any(|end| end_name(line, end).as_deref() == Some(name))
            };
            let taken: Vec<_> = lines.extract_if(.., touches).collect();
            if !taken.is_empty() {
                entry.insert("lines".into(), taken.into());
            }
        }
    }

    fn give_back(
        &mut self,
        entry: &Entry,
        name: &str,
        saved: &Value,
        same_board: bool,
        others: &mut [Value],
        dir: &Path,
    ) {
        self.put_card(name, saved, same_board);
        if !same_board {
            return;
        }
        let lines = saved.get("lines").and_then(Value::as_array).cloned();
        for mut line in lines.unwrap_or_default() {
            rename_ends(&mut line, &entry.name, name);
            let ends = ENDS.map(|end| end_name(&mut line, end));
            let missing = ends
                .into_iter()
                .flatten()
                .find(|end| !dir.join(end).exists());
            let waiting = missing.and_then(|missing| {
                others.iter_mut().rev().find(|other| {
                    Entry::new(other)
                        .is_some_and(|other| other.name == missing && other.path == entry.path)
                })
            });
            let owner = match waiting {
                Some(other) => other.as_object_mut(),
                None => Some(&mut self.root),
            };
            let lines = owner.map(|owner| owner.entry("lines").or_insert_with(|| json!([])));
            if let Some(lines) = lines.and_then(Value::as_array_mut)
                && !lines.iter().any(|other| other.get("id") == line.get("id"))
            {
                lines.push(line);
            }
        }
    }

    pub(crate) fn put_card(&mut self, name: &str, saved: &Value, same_board: bool) {
        let mut card = saved.get("layout").cloned().unwrap_or(json!({}));
        if !card.is_object() {
            card = json!({});
        }
        card["name"] = name.into();
        if let Some(column) = saved.get("column").filter(|_| same_board) {
            let index = column.get("index").and_then(Value::as_u64).unwrap_or(0);
            let mut columns = self.list("columns");
            let found = columns.find(|c| c.get("id") == column.get("id"));
            match found.and_then(|found| found.get_mut("cards")?.as_array_mut()) {
                Some(cards) => cards.insert(cards.len().min(index as usize), name.into()),
                None => {
                    for key in ["x", "y"] {
                        if let Some(place) = column.get(key) {
                            card[key] = place.clone();
                        }
                    }
                }
            }
        }
        self.add(card);
    }
}

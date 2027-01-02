use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

use crate::create::names_in;
pub(crate) use crate::references::pointer;
use crate::references::{Copy, find_copies, follow, inside, read_copy, write_copy};
use crate::search::{About, Texts};
use crate::shortcut::real_path;
use crate::title::read_titles;
use crate::transfer::split_number;
use crate::trash::{board_dir, find_in_trash, is_plain, rename_entry};
use crate::{
    Card, ColumnChange, Content, Error, Layout, LineChange, Place, Shift, Where, entry_name,
    normalized, replace,
};

pub(crate) const EXTENSION: &str = ".synced";
const NOTE: &str = ".md";
const LOOK: [&str; 5] = ["color", "style", "tags", "w", "h"];

#[derive(Clone, Debug, PartialEq)]
pub struct Source {
    pub folder: PathBuf,
    pub name: String,
    pub text: String,
}

#[derive(Default)]
pub(crate) struct Handed {
    pub(crate) copies: Vec<Vec<String>>,
    pub(crate) left: Vec<Where>,
}

struct Taken {
    name: String,
    copy: String,
    left: Vec<Where>,
}

pub(crate) fn is_synced(name: &str) -> bool {
    name.to_lowercase().ends_with(EXTENSION)
}

pub(crate) fn dress(root: &Path, file: &Path, copy: Card) -> Card {
    let bare = Card {
        content: Content::Synced(None),
        width: None,
        height: None,
        color: None,
        style: None,
        tags: Vec::new(),
        ..copy
    };
    let Some((path, name)) = find_original(root, file) else {
        return bare;
    };
    let folder = board_dir(root, &path);
    let layout = Layout::read(&folder).unwrap_or_default();
    let entry = layout.card_entry(&name);
    let note = Card::read(root, &folder.join(&name), name, entry);
    let Content::Note(text) = note.content else {
        return bare;
    };
    Card {
        content: Content::Synced(Some(Source {
            folder,
            name: note.name,
            text,
        })),
        width: note.width,
        height: note.height,
        color: note.color,
        style: note.style,
        tags: note.tags,
        ..bare
    }
}

pub(crate) fn find_original(root: &Path, file: &Path) -> Option<(Vec<String>, String)> {
    let mut path = real_note(root, &read_copy(file).ok()?)?;
    let name = path.pop()?;
    Some((path, name))
}

fn real_note(root: &Path, target: &[String]) -> Option<Vec<String>> {
    let real = || real_path(root, target).unwrap_or_else(|| target.to_vec());
    is_note(root, target).then(real)
}

pub(crate) fn noted(root: &Path, target: &[String]) -> Option<Vec<String>> {
    let real = real_note(root, target)?;
    Some(real.iter().map(|name| normalized(name)).collect())
}

#[derive(Clone, Debug, PartialEq)]
pub struct Copies {
    pub path: Vec<String>,
    pub name: String,
    pub cards: Vec<(About, String)>,
}

pub fn list_copies(root: &Path) -> Vec<Copies> {
    let mut all: Vec<Copies> = Vec::new();
    let texts = Texts::read_names(root);
    for (board, copy) in texts.synced() {
        let file = board_dir(root, &board.path).join(copy);
        let Some((path, name)) = find_original(root, &file) else {
            continue;
        };
        let card = (board.clone(), copy.to_string());
        let mut known = all.iter_mut();
        if let Some(copies) = known.find(|it| it.path == path && it.name == name) {
            copies.cards.push(card);
            continue;
        }
        let about = texts.board(&path).cloned().unwrap_or_else(|| About {
            path: path.clone(),
            titles: read_titles(root, &path),
            ..About::default()
        });
        let cards = vec![(about, name.clone()), card];
        all.push(Copies { path, name, cards });
    }
    all
}

pub(crate) fn note_of(root: &Path, path: &[String], name: &str) -> Option<Vec<String>> {
    let target = if is_synced(name) {
        read_copy(&board_dir(root, path).join(name)).ok()?
    } else {
        [path, &[name.to_string()]].concat()
    };
    noted(root, &target)
}

pub(crate) fn free_copy(dir: &Path, note: &[String]) -> Result<String, Error> {
    let name = note.last().map_or("", String::as_str);
    let stem = split_number(stem(name)).map_or(stem(name), |(stem, _)| stem);
    free_stem(&names_in(dir)?, stem, EXTENSION)
}

pub fn change_board(
    root: &Path,
    path: &[String],
    shifts: &[Shift],
    columns: &[ColumnChange],
    lines: &[LineChange],
) -> Result<(), Error> {
    let dir = board_dir(root, path);
    let real = fs::canonicalize(&dir)?;
    let (copies, others): (Vec<_>, Vec<_>) =
        shifts.iter().partition(|shift| is_synced(&shift.name));
    let others = others.into_iter().cloned();
    let mut all: Vec<_> = others.map(|shift| (real.clone(), shift)).collect();
    for Shift { name, from, to } in copies {
        let mut own = to.clone();
        own.wear(from);
        if own != *from {
            let (name, from) = (name.clone(), from.clone());
            all.push((
                real.clone(),
                Shift {
                    name,
                    from,
                    to: own,
                },
            ));
        }
        if to.wears(from) {
            continue;
        }
        let original = find_original(root, &dir.join(name));
        let (path, name) = original.ok_or_else(|| Error::Moved(name.clone()))?;
        let folder = fs::canonicalize(board_dir(root, &path))?;
        let is_done = |(there, shift): &(PathBuf, Shift)| {
            *there == folder
                && normalized(&shift.name) == normalized(&name)
                && shift.from.wears(from)
                && shift.to.wears(to)
        };
        if !all.iter().any(is_done) {
            let position = None;
            let from = Place {
                position,
                ..from.clone()
            };
            let mut look = from.clone();
            look.wear(to);
            let to = look;
            all.push((folder, Shift { name, from, to }));
        }
    }

    let mut layouts = vec![(real.clone(), Layout::read(&real)?)];
    for (folder, _) in &all {
        if !layouts.iter().any(|(there, _)| there == folder) {
            layouts.push((folder.clone(), Layout::read(folder)?));
        }
    }
    let mut changed = Vec::new();
    for (folder, before) in &layouts {
        let shifts = all.iter().filter(|(there, _)| there == folder);
        let shifts: Vec<_> = shifts.map(|(_, shift)| shift.clone()).collect();
        let is_here = *folder == real;
        let (columns, lines) = if is_here {
            (columns, lines)
        } else {
            (&[][..], &[][..])
        };
        let mut after = before.clone();
        after.change(folder, &shifts, columns, lines)?;
        if after != *before {
            changed.push((folder, before, after));
        }
    }
    for (at, (folder, _, after)) in changed.iter().enumerate() {
        after.write(folder).inspect_err(|_| {
            for (folder, before, _) in &changed[..at] {
                let _ = before.write(folder);
            }
        })?;
    }
    Ok(())
}

pub(crate) fn hand_over(
    root: &Path,
    path: &[String],
    name: &str,
    leaving: &[String],
) -> Result<Handed, Error> {
    let at = |name: &String| [path, std::slice::from_ref(name)].concat();
    let here = at(&name.into());
    let leaving: Vec<_> = leaving.iter().map(at).collect();
    let mut handed = Handed::default();
    let mut given = HashSet::new();
    for Copy { at, target } in find_copies(root) {
        let leaves = |board: &Vec<String>| inside(&at, board).is_some();
        if inside(&target, &here).is_none()
            || leaves(&here)
            || leaving.iter().any(leaves)
            || !is_note(root, &target)
            || !given.insert(target.clone())
        {
            continue;
        }
        if let Some(taken) = take_original(root, &at)? {
            let mut copy = target[path.len()..].to_vec();
            copy.pop();
            copy.push(taken.copy);
            handed.copies.push(copy);
            handed.left.extend(taken.left);
        }
    }
    Ok(handed)
}

pub(crate) fn reclaim(
    root: &Path,
    item: &[String],
    handed: Option<&Value>,
    is_undo: bool,
    left: &mut Vec<Where>,
) -> Option<String> {
    let handed: Vec<Vec<String>> = handed
        .and_then(|handed| serde_json::from_value(handed.clone()).ok())
        .unwrap_or_default();
    let is_handed = |at: &[String]| {
        let inside = &at[item.len()..];
        handed.iter().any(|copy| copy.get(1..) == Some(inside))
    };
    let mut name = None;
    for Copy { at, target } in find_copies(root) {
        if inside(&at, item).is_none() || (!is_handed(&at) && (is_undo || is_note(root, &target))) {
            continue;
        }
        match take_original(root, &at) {
            Ok(Some(taken)) => {
                left.extend(taken.left);
                if at.len() == item.len() {
                    name = Some(taken.name);
                }
            }
            Ok(None) => {}
            Err(_) => left.push(Where::Inside(at.join("/"))),
        }
    }
    name
}

fn is_note(root: &Path, target: &[String]) -> bool {
    let is_shown = |name: &String| is_plain(name) && !name.starts_with('.');
    let has_name = |name: &String| name.to_lowercase().ends_with(NOTE);
    target.last().is_some_and(has_name)
        && target.iter().all(is_shown)
        && board_dir(root, target).is_file()
}

fn take_original(root: &Path, copy: &[String]) -> Result<Option<Taken>, Error> {
    let Some((name, path)) = copy.split_last() else {
        return Ok(None);
    };
    let dir = board_dir(root, path);
    let pointer = dir.join(name);
    let target = read_copy(&pointer)?;
    let Some((old, _)) = target.split_last() else {
        return Ok(None);
    };
    let (note, trashed) = if is_note(root, &target) {
        (board_dir(root, &target), None)
    } else {
        match find_in_trash(root, &target) {
            Some((note, entry)) if note.is_file() => (note, entry),
            _ => return Ok(None),
        }
    };
    let there = note.parent().map(PathBuf::from).unwrap_or_default();
    Layout::read(&dir)?;
    let mut layout = Layout::read(&there)?;

    let taken = free_note(&dir, name, NOTE)?;
    let left_name = free_note(&there, old, EXTENSION)?;
    let now = [path, std::slice::from_ref(&taken)].concat();
    replace(&note, &dir.join(&taken))?;
    write_copy(&there.join(&left_name), &now)?;
    fs::remove_file(&pointer)?;

    let look = match &trashed {
        Some(id) => rename_entry(root, id, &left_name)?,
        None => {
            layout.rename(old, &left_name);
            let look = layout.card(&left_name).map(take_look);
            layout.write(&there)?;
            look.unwrap_or_default()
        }
    };
    let mut layout = Layout::read(&dir)?;
    layout.rename(name, &taken);
    layout.wear(&taken, look);
    layout.write(&dir)?;
    Ok(Some(Taken {
        left: follow(root, &[(target.clone(), now)], true),
        name: taken,
        copy: left_name,
    }))
}

pub(crate) fn take_look(card: &mut Map<String, Value>) -> Map<String, Value> {
    let take = |key: &str| Some((key.to_string(), card.shift_remove(key)?));
    LOOK.into_iter().filter_map(take).collect()
}

fn free_note(dir: &Path, own: &str, extension: &str) -> Result<String, Error> {
    let mut taken = names_in(dir)?;
    taken.remove(&own.to_lowercase());
    free_stem(&taken, stem(own), extension)
}

pub(crate) fn stem(name: &str) -> &str {
    name.rfind('.').map_or(name, |dot| &name[..dot])
}

pub(crate) fn free_stem(
    taken: &HashSet<String>,
    stem: &str,
    extension: &str,
) -> Result<String, Error> {
    let is_free = |stem: &String| {
        let mut names = [NOTE, EXTENSION].into_iter();
        names.all(|extension| !taken.contains(&format!("{stem}{extension}").to_lowercase()))
    };
    let numbered = (2..).map(|number| format!("{stem} {number}"));
    let mut stems = std::iter::once(stem.to_string()).chain(numbered);
    let stem = stems.find(is_free).unwrap_or_default();
    Ok(stem + extension)
}

impl Layout {
    fn card(&mut self, name: &str) -> Option<&mut Map<String, Value>> {
        let mut cards = self.list("cards");
        let card = cards.find(|card| entry_name(card).as_deref() == Some(name));
        card?.as_object_mut()
    }

    pub(crate) fn wear(&mut self, name: &str, look: Map<String, Value>) {
        if look.is_empty() {
            return;
        }
        if self.card(name).is_none() {
            self.add(json!({ "name": name }));
        }
        if let Some(card) = self.card(name) {
            card.extend(look);
        }
    }
}

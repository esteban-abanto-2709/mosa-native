use std::collections::{HashMap, HashSet};
use std::fs;
use std::hash::{BuildHasher, RandomState};
use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

use crate::references::{Trip, arrives, follow, read_pointer, write_pointer};
use crate::shortcut::is_shortcut;
use crate::trash::board_dir;
use crate::{Error, Layout, Where, entry_name, is_card, normalized};

const DEEPEST: usize = 100;

pub(crate) fn new_id() -> String {
    format!("{:016x}", RandomState::new().hash_one(0))
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Settled {
    pub moved: Vec<Trip>,
    pub left: Vec<Where>,
}

struct Found {
    path: Vec<String>,
    dir: PathBuf,
    saved: Option<Layout>,
    layout: Layout,
    old_id: Option<String>,
    receives: bool,
}

struct Way {
    file: PathBuf,
    target: Vec<String>,
    id: Option<String>,
}

struct Note {
    board: usize,
    name: String,
    id: String,
}

struct Project {
    boards: Vec<Found>,
    ways: Vec<Way>,
    at: HashMap<Vec<String>, usize>,
    trips: Vec<Trip>,
}

pub fn is_settled(root: &Path) -> bool {
    let project = Project::read(root);
    let mut boards = project.boards.iter();
    let mut ways = project.ways.iter();
    project.trips.is_empty()
        && boards.all(|board| !board.is_changed())
        && ways.all(|way| project.lead(way).is_none())
}

pub fn settle(root: &Path) -> Result<Settled, Error> {
    let project = Project::read(root);
    let mut changed: Vec<_> = { project.boards.iter() }
        .filter(|board| board.is_changed())
        .collect();
    for board in &changed {
        if Some(Layout::read(&board.dir)?) != board.saved {
            return Err(Error::Changed);
        }
    }
    let mut left = follow(root, &project.trips, true);
    for way in &project.ways {
        if let Some((target, id)) = project.lead(way)
            && write_pointer(&way.file, &target, &id).is_err()
        {
            left.push(Where::Inside(target.join("/")));
        }
    }
    changed.sort_by_key(|board| !board.receives);
    for board in changed {
        board.layout.write(&board.dir)?;
    }
    Ok(Settled {
        moved: project.trips,
        left,
    })
}

pub(crate) fn renew_ids(folder: &Path) -> Option<String> {
    let saved = Layout::read(folder).ok()?;
    let mut layout = saved.clone();
    for file in fs::read_dir(folder).ok()?.flatten() {
        let name = normalized(&file.file_name().to_string_lossy());
        if is_card(&name)
            && file.file_type().is_ok_and(|kind| kind.is_dir())
            && let Some(id) = renew_ids(&file.path())
        {
            layout.note_id(&name, &id);
        }
    }
    let id = layout.id().map(|_| new_id());
    if let Some(id) = &id {
        layout.set_id(id);
    }
    if layout != saved {
        layout.write(folder).ok()?;
    }
    id
}

impl Found {
    fn is_changed(&self) -> bool {
        { self.saved.as_ref() }.is_some_and(|saved| *saved != self.layout)
    }

    fn id(&self) -> Option<String> {
        self.layout.id()
    }
}

impl Project {
    fn read(root: &Path) -> Self {
        let mut project = Self {
            boards: Vec::new(),
            ways: Vec::new(),
            at: HashMap::new(),
            trips: Vec::new(),
        };
        project.scan(root.into(), Vec::new());
        let boards = project.boards.iter().enumerate();
        project.at = boards.map(|(at, it)| (it.path.clone(), at)).collect();
        let notes = project.notes();
        project.give_ids(&notes);
        project.find_moved(&notes);
        project.note_ids();
        project
    }

    fn scan(&mut self, dir: PathBuf, path: Vec<String>) {
        let Ok(files) = fs::read_dir(&dir) else {
            return;
        };
        let mut inside = Vec::new();
        for file in files.flatten() {
            let name = normalized(&file.file_name().to_string_lossy());
            if !is_card(&name) {
                continue;
            }
            if file.file_type().is_ok_and(|kind| kind.is_dir()) {
                inside.push((file.path(), [&path[..], &[name]].concat()));
            } else if is_shortcut(&name)
                && let Ok((target, id)) = read_pointer(&file.path())
            {
                let file = file.path();
                self.ways.push(Way { file, target, id });
            }
        }
        inside.sort();
        let saved = Layout::read(&dir).ok();
        let layout = saved.clone().unwrap_or_default();
        self.boards.push(Found {
            old_id: layout.id().filter(|_| !path.is_empty()),
            path,
            dir,
            saved,
            layout,
            receives: false,
        });
        for (dir, path) in inside {
            self.scan(dir, path);
        }
    }

    fn notes(&self) -> Vec<Note> {
        let boards = self.boards.iter().enumerate();
        let notes = boards.flat_map(|(board, found)| {
            let mut names = HashSet::new();
            let entries = found.layout.cards().iter();
            let notes = entries.filter_map(move |entry| {
                let (name, id) = (entry_name(entry)?, read_id(entry)?);
                names
                    .insert(name.clone())
                    .then_some(Note { board, name, id })
            });
            notes.collect::<Vec<_>>()
        });
        notes.collect()
    }

    fn parent(&self, board: usize) -> Option<usize> {
        let (_, above) = self.boards[board].path.split_last()?;
        self.at.get(above).copied()
    }

    fn noted(&self, Note { board, name, .. }: &Note) -> Option<usize> {
        let path = [&self.boards[*board].path[..], std::slice::from_ref(name)].concat();
        self.at.get(&path).copied()
    }

    fn give_ids(&mut self, notes: &[Note]) {
        let mut groups: HashMap<&String, Vec<usize>> = HashMap::new();
        for (at, board) in self.boards.iter().enumerate() {
            if let Some(id) = &board.old_id {
                groups.entry(id).or_default().push(at);
            }
        }
        let is_it = |note: &Note, board: usize| {
            self.noted(note) == Some(board) && self.boards[board].old_id.as_ref() == Some(&note.id)
        };
        let noted: HashSet<_> = { notes.iter() }
            .filter_map(|note| self.noted(note).filter(|board| is_it(note, *board)))
            .collect();
        groups.retain(|_, boards| boards.len() > 1);
        let strays: HashSet<_> = { groups.values().flatten() }
            .copied()
            .filter(|board| !noted.contains(board))
            .collect();
        let copied_above = |board: usize| {
            let above = std::iter::successors(self.parent(board), |above| self.parent(*above));
            above.filter(|above| strays.contains(above)).count()
        };
        let is_known_here = |board: usize| {
            let mut notes = notes.iter();
            notes.any(|note| {
                Some(note.board) == self.parent(board)
                    && self.boards[board].old_id.as_ref() == Some(&note.id)
            })
        };
        let mut new: Vec<usize> = Vec::new();
        if self.boards.iter().all(|board| board.saved.is_some()) {
            for boards in groups.values_mut() {
                boards.sort_by_cached_key(|board| {
                    (
                        copied_above(*board),
                        !noted.contains(board),
                        !is_known_here(*board),
                        self.boards[*board].path.clone(),
                    )
                });
                new.extend(&boards[1..]);
            }
        }
        let has_left = |note: &Note| {
            let mut boards = self.boards.iter();
            !self.noted(note).is_some_and(|board| is_it(note, board))
                && boards.any(|board| board.old_id.as_ref() == Some(&note.id))
        };
        let replaced: HashSet<_> = { notes.iter() }
            .filter(|note| has_left(note))
            .filter_map(|note| self.noted(note))
            .collect();
        let led: HashSet<_> = { self.ways.iter() }
            .filter_map(|way| self.board_at(&way.target))
            .collect();
        for (at, board) in self.boards.iter().enumerate().skip(1) {
            let name = board.path.last().map_or("", String::as_str);
            let is_placed = !replaced.contains(&at) && { self.parent(at) }
                .is_some_and(|above| self.boards[above].layout.is_listed(name));
            if board.saved.is_some() && board.old_id.is_none() && (is_placed || led.contains(&at)) {
                new.push(at);
            }
        }
        for board in new {
            self.boards[board].layout.set_id(&new_id());
        }
    }

    fn with_id(&self, id: &str) -> Option<usize> {
        let mut boards = self.boards.iter().skip(1);
        let at = boards.position(|board| board.id().as_deref() == Some(id))?;
        Some(at + 1)
    }

    fn find_moved(&mut self, notes: &[Note]) {
        let ids: HashMap<_, _> = { self.boards.iter().enumerate().skip(1) }
            .filter_map(|(at, board)| Some((board.id()?, at)))
            .collect();
        let stale = notes.iter().filter_map(|note| {
            let there = self.noted(note);
            let is_there =
                there.is_some_and(|at| self.boards[at].old_id.as_ref() == Some(&note.id));
            let now = *ids.get(&note.id)?;
            let can_go =
                { self.parent(now) }.is_some_and(|above| self.boards[above].saved.is_some());
            (!is_there && can_go).then_some((note, now))
        });
        let stale: Vec<_> = stale.collect();
        let was: HashMap<_, _> = stale.iter().map(|(note, now)| (*now, *note)).collect();
        let trips = stale.iter().map(|(note, now)| {
            let above = self.old_path(note.board, &was, 0);
            let from = [&above[..], std::slice::from_ref(&note.name)].concat();
            (from, self.boards[*now].path.clone())
        });
        self.trips = trips.filter(|(from, to)| from != to).collect();
        self.trips.sort_by_key(|(from, _)| usize::MAX - from.len());

        let mut renames: HashMap<usize, HashMap<String, String>> = HashMap::new();
        let mut taken = Vec::new();
        for (note, now) in &stale {
            let name = self.boards[*now].path.last().cloned().unwrap_or_default();
            if self.parent(*now) == Some(note.board) {
                let renames = renames.entry(note.board).or_default();
                renames.insert(note.name.clone(), name);
                continue;
            }
            let mut entry = Map::new();
            let layout = &mut self.boards[note.board].layout;
            layout.take(&note.name, &mut entry);
            if let Some(Value::Object(mut card)) = entry.shift_remove("layout") {
                card.shift_remove("x");
                card.shift_remove("y");
                taken.push((*now, name, card));
            }
        }
        for (board, names) in renames {
            self.boards[board].layout.rename_all(&names);
        }
        for (now, name, card) in taken {
            if let Some(above) = self.parent(now) {
                let board = &mut self.boards[above];
                board.layout.bring_card(&name, card);
                board.receives = true;
            }
        }
    }

    fn old_path(&self, board: usize, was: &HashMap<usize, &Note>, depth: usize) -> Vec<String> {
        let path = &self.boards[board].path;
        let (Some(name), Some(above)) = (path.last(), self.parent(board)) else {
            return path.clone();
        };
        if depth > DEEPEST {
            return path.clone();
        }
        let (above, name) = { was.get(&board) }.map_or((above, name), |it| (it.board, &it.name));
        let above = self.old_path(above, was, depth + 1);
        [&above[..], std::slice::from_ref(name)].concat()
    }

    fn note_ids(&mut self) {
        for at in 1..self.boards.len() {
            let (id, above) = (self.boards[at].id(), self.parent(at));
            let name = self.boards[at].path.last().cloned();
            if let (Some(id), Some(above), Some(name)) = (id, above, name) {
                self.boards[above].layout.note_id(&name, &id);
            }
        }
    }

    fn board_at(&self, path: &[String]) -> Option<usize> {
        let lower = |path: &[String]| path.join("/").to_lowercase();
        let in_another_case = || {
            let root = &self.boards.first()?.dir;
            let wanted = board_dir(root, path).is_dir().then(|| lower(path))?;
            { self.boards.iter() }.position(|board| lower(&board.path) == wanted)
        };
        let found = self.at.get(path).copied().or_else(in_another_case);
        found.filter(|at| *at > 0)
    }

    fn lead(&self, Way { target, id, .. }: &Way) -> Option<(Vec<String>, String)> {
        let here = self.board_at(target);
        let is_same = |at: &usize| id.is_some() && self.boards[*at].old_id == *id;
        let moved = || self.board_at(&arrives(target, &self.trips)?);
        let known = || self.with_id(id.as_ref()?);
        let at = here
            .filter(is_same)
            .or_else(moved)
            .or(here)
            .or_else(known)?;
        let (path, now) = (&self.boards[at].path, self.boards[at].id()?);
        (path != target || id.as_ref() != Some(&now)).then(|| (path.clone(), now))
    }
}

fn read_id(value: &Value) -> Option<String> {
    let id = value.get("id")?.as_str()?.trim();
    (!id.is_empty()).then(|| id.into())
}

impl Layout {
    pub(crate) fn id(&self) -> Option<String> {
        let id = self.root.get("id")?.as_str()?.trim();
        (!id.is_empty()).then(|| id.into())
    }

    pub(crate) fn set_id(&mut self, id: &str) {
        self.root.shift_remove("id");
        let after_title = usize::from(self.root.keys().next().is_some_and(|key| key == "title"));
        self.root.shift_insert(after_title, "id".into(), id.into());
    }

    pub(crate) fn is_listed(&self, name: &str) -> bool {
        let is_it = |card: &Value| card.as_str().map(normalized).as_deref() == Some(name);
        let columns = self.root.get("columns").and_then(Value::as_array);
        let columns = columns.into_iter().flatten();
        let mut inside = columns.filter_map(|column| column.get("cards")?.as_array());
        self.card_entry(name).is_some() || inside.any(|cards| cards.iter().any(is_it))
    }

    pub(crate) fn note_id(&mut self, name: &str, id: &str) {
        let mut cards = self.list("cards");
        let card = cards.find(|card| entry_name(card).as_deref() == Some(name));
        match card.and_then(Value::as_object_mut) {
            Some(card) => {
                card.insert("id".into(), id.into());
            }
            None => {
                drop(cards);
                self.add(json!({ "name": name, "id": id }));
            }
        }
    }

    fn bring_card(&mut self, name: &str, mut card: Map<String, Value>) {
        if let Some(Value::Object(newer)) = self.card_entry(name) {
            card.extend(newer.clone());
        }
        card.insert("name".into(), name.into());
        let name = Some(name.to_string());
        let place = self.cards().iter().position(|it| entry_name(it) == name);
        match (place, self.array("cards")) {
            (Some(place), Some(cards)) => cards[place] = card.into(),
            _ => self.add(card.into()),
        }
    }

    pub(crate) fn find_renamed(&mut self, dir: &Path) {
        let lost = { self.cards().iter() }.filter_map(|card| {
            let (name, id) = (entry_name(card)?, read_id(card)?);
            (!dir.join(&name).exists()).then_some((id, name))
        });
        let lost: HashMap<_, _> = lost.collect();
        if lost.is_empty() {
            return;
        }
        let files = fs::read_dir(dir).into_iter().flatten().flatten();
        let renames = files.filter_map(|file| {
            let name = normalized(&file.file_name().to_string_lossy());
            let is_board = is_card(&name) && file.file_type().is_ok_and(|kind| kind.is_dir());
            let id = is_board.then(|| Layout::read(&file.path()).ok()?.id())??;
            Some((lost.get(&id)?.clone(), name))
        });
        let renames = renames.collect();
        self.rename_all(&renames);
    }

    fn rename_all(&mut self, names: &HashMap<String, String>) {
        let mut newer = HashMap::new();
        if let Some(cards) = self.array("cards") {
            let is_new =
                |name: &String| !names.contains_key(name) && names.values().any(|new| new == name);
            let replaced =
                cards.extract_if(.., |card| entry_name(card).as_ref().is_some_and(is_new));
            newer.extend(replaced.filter_map(|card| Some((entry_name(&card)?, card))));
        }
        self.rename_by(|name| names.get(name).cloned());
        for card in self.list("cards") {
            let newer = entry_name(card).and_then(|name| newer.remove(&name));
            if let (Some(card), Some(Value::Object(newer))) = (card.as_object_mut(), newer) {
                card.extend(newer);
            }
        }
        for card in newer.into_values() {
            self.add(card);
        }
    }
}

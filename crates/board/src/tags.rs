use std::collections::{HashMap, HashSet};
use std::fs;
use std::io;
use std::path::Path;
use std::sync::{Mutex, MutexGuard, PoisonError};

use serde_json::{Map, Value, json};

use crate::project::make_folder;
use crate::search::{Place, fold};
use crate::trash::{TRASH, board_dir, read_entries, read_index, write_index};
use crate::{
    Error, Layout, card_names, entry_name, is_card, normalized, read_color, replace, set,
    takes_tags, write_color, write_file,
};

const TAG_LIMIT: usize = 60;
const TAGS: &str = "tags";
pub const TAGS_FILE: &str = ".mosa/tags.json";
const OLD_TAGS_FILE: &str = ".tags.json";
const COLORS: [u32; 10] = [
    0x8074ee, 0xfa1e88, 0xffd14d, 0x4ebafd, 0x7cd651, 0xff8d48, 0x62dbc8, 0xff5757, 0x5882f8,
    0xd58558,
];

static CHANGING: Mutex<()> = Mutex::new(());

#[derive(Clone, Debug, PartialEq)]
pub struct Tag {
    pub name: String,
    pub color: u32,
    pub count: usize,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tags {
    pub list: Vec<Tag>,
    pub problem: Option<String>,
}

#[derive(Clone, Debug)]
pub struct RemovedTag {
    pub name: String,
    pub left: Vec<String>,
    entry: Value,
    places: Vec<(Holder, usize)>,
}

type Holder = (Vec<String>, Place);

pub fn clean_tag(name: &str) -> String {
    let name = normalized(name);
    let words: Vec<_> = name.split_whitespace().collect();
    let name: String = words.join(" ").chars().take(TAG_LIMIT).collect();
    name.trim_end().into()
}

pub fn tag_key(name: &str) -> String {
    fold(&clean_tag(name)).0
}

pub fn find_tag<'a>(tags: &'a [Tag], name: &str) -> Option<&'a Tag> {
    let key = tag_key(name);
    tags.iter().find(|tag| tag_key(&tag.name) == key)
}

pub fn next_tag_color(tags: &[Tag]) -> u32 {
    let uses = |color: &u32| tags.iter().filter(|tag| tag.color == *color).count();
    COLORS.into_iter().min_by_key(uses).unwrap_or(COLORS[0])
}

pub(crate) fn read_tags(entry: &Value) -> Vec<String> {
    let names = entry.get(TAGS).and_then(Value::as_array);
    let names = names.into_iter().flatten().filter_map(Value::as_str);
    let mut known = HashSet::new();
    names
        .map(clean_tag)
        .filter(|name| !name.is_empty() && known.insert(tag_key(name)))
        .collect()
}

pub(crate) fn write_tags(tags: &[String]) -> Option<Value> {
    (!tags.is_empty()).then(|| tags.into())
}

pub fn list_tags(root: &Path) -> Tags {
    let _guard = lock();
    let used = count_tags(root);
    let names = used.iter().map(|(name, _)| name.as_str());
    let (file, problem) = match TagFile::read(root) {
        Ok(mut file) => {
            let is_new = file.add_missing(names);
            let saved = if is_new { file.write(root) } else { Ok(()) };
            (file, saved.err())
        }
        Err(error) => {
            let mut file = TagFile::default();
            file.add_missing(names);
            (file, Some(error))
        }
    };
    let counts: HashMap<_, _> = used
        .into_iter()
        .map(|(name, count)| (tag_key(&name), count))
        .collect();
    let mut list = file.tags();
    for tag in &mut list {
        tag.count = counts.get(&tag_key(&tag.name)).copied().unwrap_or(0);
    }
    list.sort_by_cached_key(|tag| tag_key(&tag.name));
    Tags {
        list,
        problem: problem.map(|error| error.to_string()),
    }
}

pub fn recolor_tag(root: &Path, name: &str, color: u32) -> Result<(), Error> {
    let _guard = lock();
    let mut file = TagFile::open(root)?;
    let at = file.find(name)?;
    file.entries()[at]["color"] = write_color(color).into();
    file.write(root)
}

pub fn rename_tag(root: &Path, from: &str, to: &str) -> Result<Vec<String>, Error> {
    let _guard = lock();
    let (from_key, to) = (tag_key(from), clean_tag(to));
    if to.is_empty() {
        return Err(Error::NoTag(to));
    }
    let mut file = TagFile::open(root)?;
    let at = file.find(from)?;
    if tag_key(&to) != from_key && file.find(&to).is_ok() {
        return Err(Error::TagTaken(to));
    }
    check_boards(root)?;
    file.entries()[at]["name"] = to.clone().into();
    file.write(root)?;
    let rename = |tags: &mut Vec<String>, _: &Holder| {
        for tag in tags.iter_mut().filter(|tag| tag_key(tag) == from_key) {
            *tag = to.clone();
        }
    };
    Ok(change_tags(root, rename))
}

pub fn remove_tag(root: &Path, name: &str) -> Result<RemovedTag, Error> {
    let _guard = lock();
    let mut file = TagFile::open(root)?;
    let at = file.find(name)?;
    check_boards(root)?;
    let entry = file.entries().remove(at);
    file.write(root)?;
    let (key, mut places) = (tag_key(name), Vec::new());
    let left = change_tags(root, |tags, holder| {
        if let Some(at) = tags.iter().position(|tag| tag_key(tag) == key) {
            tags.remove(at);
            places.push((holder.clone(), at));
        }
    });
    Ok(RemovedTag {
        left,
        name: read_name(&entry).unwrap_or_default(),
        entry,
        places,
    })
}

pub fn restore_tag(root: &Path, removed: &RemovedTag) -> Result<Vec<String>, Error> {
    let _guard = lock();
    let mut file = TagFile::open(root)?;
    check_boards(root)?;
    let name = &removed.name;
    if file.find(name).is_err() {
        file.entries().push(removed.entry.clone());
        file.write(root)?;
    }
    let key = tag_key(name);
    let places = &removed.places;
    let restore = |tags: &mut Vec<String>, holder: &Holder| {
        let place = places.iter().find(|(place, _)| place == holder);
        if let Some((_, at)) = place
            && !tags.iter().any(|tag| tag_key(tag) == key)
        {
            tags.insert(tags.len().min(*at), name.clone());
        }
    };
    Ok(change_tags(root, restore))
}

pub(crate) fn add_tags(root: &Path, tags: &[Tag]) -> Result<(), Error> {
    let _guard = lock();
    let mut file = TagFile::open(root)?;
    file.add(tags.iter());
    file.write(root)
}

pub(crate) fn take_tags(root: &Path, board: &Path) -> Result<(), Error> {
    let _guard = lock();
    let (old, new) = (board.join(OLD_TAGS_FILE), root.join(TAGS_FILE));
    if !old.is_file() {
        return if new.exists() {
            Ok(())
        } else {
            TagFile::default().write(root)
        };
    }
    if !new.exists() && board == root {
        return Ok(replace(&old, &new)?);
    }
    let Some(mut taken) = TagFile::load(&old)? else {
        return Ok(());
    };
    let mut file = TagFile::read(root)?;
    for entry in taken.entries() {
        if read_name(entry).is_some_and(|name| file.find(&name).is_err()) {
            file.entries().push(entry.clone());
        }
    }
    file.write(root)?;
    Ok(fs::remove_file(old)?)
}

fn lock() -> MutexGuard<'static, ()> {
    CHANGING.lock().unwrap_or_else(PoisonError::into_inner)
}

fn read_name(entry: &Value) -> Option<String> {
    let name = clean_tag(entry.get("name")?.as_str()?);
    (!name.is_empty()).then_some(name)
}

pub(crate) struct TagFile(pub(crate) Map<String, Value>);

impl Default for TagFile {
    fn default() -> Self {
        Self(Map::from_iter([(TAGS.into(), json!([]))]))
    }
}

impl TagFile {
    pub(crate) fn read(root: &Path) -> Result<Self, Error> {
        let file = match Self::load(&root.join(TAGS_FILE))? {
            None => Self::load(&root.join(OLD_TAGS_FILE))?,
            file => file,
        };
        Ok(file.unwrap_or_default())
    }

    fn load(file: &Path) -> Result<Option<Self>, Error> {
        let bytes = match fs::read(file) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error.into()),
        };
        match serde_json::from_slice(&bytes) {
            Ok(Value::Object(file)) if file.get(TAGS).is_some_and(Value::is_array) => {
                Ok(Some(Self(file)))
            }
            Ok(_) => Err(Error::DamagedTags("it has no list of tags".into())),
            Err(error) => Err(Error::DamagedTags(error.to_string())),
        }
    }

    fn open(root: &Path) -> Result<Self, Error> {
        let mut file = Self::read(root)?;
        let used = count_tags(root);
        file.add_missing(used.iter().map(|(name, _)| name.as_str()));
        Ok(file)
    }

    fn write(&self, root: &Path) -> Result<(), Error> {
        let mut bytes = serde_json::to_vec_pretty(&self.0).map_err(io::Error::from)?;
        bytes.push(b'\n');
        make_folder(root)?;
        Ok(write_file(&root.join(TAGS_FILE), &bytes)?)
    }

    fn entries(&mut self) -> &mut Vec<Value> {
        let tags = self.0.entry(TAGS).or_insert_with(|| json!([]));
        if !tags.is_array() {
            *tags = json!([]);
        }
        match tags {
            Value::Array(tags) => tags,
            _ => unreachable!(),
        }
    }

    pub(crate) fn tags(&self) -> Vec<Tag> {
        let entries = self.0.get(TAGS).and_then(Value::as_array);
        let mut tags: Vec<Tag> = Vec::new();
        for entry in entries.into_iter().flatten() {
            if let Some(name) = read_name(entry)
                && find_tag(&tags, &name).is_none()
            {
                let color = read_color(entry).unwrap_or_else(|| next_tag_color(&tags));
                let count = 0;
                tags.push(Tag { name, color, count });
            }
        }
        tags
    }

    fn find(&mut self, name: &str) -> Result<usize, Error> {
        let key = tag_key(name);
        let is_it = |entry: &Value| read_name(entry).is_some_and(|name| tag_key(&name) == key);
        let at = self.entries().iter().position(is_it);
        at.ok_or_else(|| Error::NoTag(name.into()))
    }

    pub(crate) fn add<'a>(&mut self, tags: impl Iterator<Item = &'a Tag>) {
        for Tag { name, color, .. } in tags {
            if self.find(name).is_err() {
                let entry = json!({ "name": name, "color": write_color(*color) });
                self.entries().push(entry);
            }
        }
    }

    fn add_missing<'a>(&mut self, names: impl Iterator<Item = &'a str>) -> bool {
        let mut tags = self.tags();
        let known = tags.len();
        for name in names {
            if find_tag(&tags, name).is_none() {
                let color = next_tag_color(&tags);
                let entry = json!({ "name": name, "color": write_color(color) });
                self.entries().push(entry);
                let (name, count) = (name.into(), 0);
                tags.push(Tag { name, color, count });
            }
        }
        tags.len() > known
    }
}

fn count_tags(root: &Path) -> Vec<(String, usize)> {
    let mut boards = Vec::new();
    find_boards(root, Vec::new(), &mut boards);
    let mut places: HashMap<String, usize> = HashMap::new();
    let mut counts: Vec<(String, usize)> = Vec::new();
    let mut count = |tags: Vec<String>| {
        for name in tags {
            let place = *places.entry(tag_key(&name)).or_insert(counts.len());
            if place == counts.len() {
                counts.push((name, 0));
            }
            counts[place].1 += 1;
        }
    };
    for path in boards {
        let dir = board_dir(root, &path);
        let Ok(layout) = Layout::read(&dir) else {
            continue;
        };
        let Ok(names) = card_names(&dir) else {
            continue;
        };
        for column in layout.columns(&names) {
            count(column.tags);
        }
        let mut seen = HashSet::new();
        for card in layout.cards() {
            if let Some(name) = entry_name(card)
                && takes_tags(&name)
                && names.contains_key(&name)
                && seen.insert(name)
            {
                count(read_tags(card));
            }
        }
    }
    counts
}

fn find_boards(root: &Path, path: Vec<String>, found: &mut Vec<Vec<String>>) {
    let files = fs::read_dir(board_dir(root, &path));
    let folders = files.into_iter().flatten().flatten();
    let folders = folders.filter(|file| file.file_type().is_ok_and(|kind| kind.is_dir()));
    let names = folders.map(|file| file.file_name().to_string_lossy().into_owned());
    let mut names: Vec<_> = names.filter(|name| is_card(name)).collect();
    names.sort();
    found.push(path.clone());
    for name in names {
        find_boards(root, [&path[..], &[name]].concat(), found);
    }
}

fn all_boards(root: &Path) -> Vec<Vec<String>> {
    let mut boards = Vec::new();
    find_boards(root, Vec::new(), &mut boards);
    for entry in read_entries(root) {
        if entry.file(root).is_dir() {
            let path = vec![TRASH.into(), entry.id, entry.name];
            find_boards(root, path, &mut boards);
        }
    }
    boards
}

fn shown_path(path: &[String]) -> String {
    match path {
        [] => "Home".into(),
        [trash, _, inside @ ..] if trash == TRASH => format!("{} (in the trash)", inside.join("/")),
        path => path.join("/"),
    }
}

fn check_boards(root: &Path) -> Result<(), Error> {
    read_index(root)?;
    let boards = all_boards(root).into_iter();
    let damaged = boards.filter(|path| Layout::read(&board_dir(root, path)).is_err());
    let damaged: Vec<_> = damaged.map(|path| shown_path(&path)).collect();
    if damaged.is_empty() {
        Ok(())
    } else {
        Err(Error::Unreadable(damaged))
    }
}

fn change_tags(root: &Path, mut change: impl FnMut(&mut Vec<String>, &Holder)) -> Vec<String> {
    let mut left = Vec::new();
    for path in all_boards(root) {
        let dir = board_dir(root, &path);
        let changed = Layout::read(&dir).and_then(|mut layout| {
            let mut has_changed = false;
            for (key, id, place) in [
                ("cards", "name", Place::Card as fn(String) -> Place),
                ("columns", "id", Place::Column),
            ] {
                for entry in layout.list(key) {
                    let id = entry.get(id).and_then(Value::as_str).map(normalized);
                    if let Some(id) = id {
                        let holder = (path.clone(), place(id));
                        has_changed |= change_entry(entry, |tags| change(tags, &holder));
                    }
                }
            }
            if has_changed {
                layout.write(&dir)?;
            }
            Ok(())
        });
        if changed.is_err() {
            left.push(shown_path(&path));
        }
    }
    let changed = read_index(root).and_then(|mut entries| {
        let mut has_changed = false;
        for entry in &mut entries {
            let id = entry.get("id").and_then(Value::as_str).map(String::from);
            if let (Some(id), Some(card)) = (id, entry.get_mut("layout")) {
                let place = Place::Card(entry_name(card).unwrap_or_default());
                let holder = (vec![TRASH.into(), id], place);
                has_changed |= change_entry(card, |tags| change(tags, &holder));
            }
        }
        if has_changed {
            write_index(root, &entries)?;
        }
        Ok(())
    });
    if changed.is_err() {
        left.push("the trash".into());
    }
    left
}

fn change_entry(entry: &mut Value, change: impl FnOnce(&mut Vec<String>)) -> bool {
    let before = read_tags(entry);
    let mut tags = before.clone();
    change(&mut tags);
    let Some(entry) = entry.as_object_mut().filter(|_| tags != before) else {
        return false;
    };
    set(entry, TAGS, write_tags(&tags));
    true
}

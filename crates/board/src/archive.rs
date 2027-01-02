use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{self, BufWriter, Write};
use std::path::Path;

use serde_json::{Map, Value};
use zip::ZipWriter;
use zip::write::SimpleFileOptions;

use crate::create::names_in;
use crate::link::Link;
use crate::project::PREVIEWS;
use crate::references::{
    Holder, Kind, cut_links, find_holders, inside, kind, read_target, write_target,
};
use crate::shortcut::{is_shortcut, real_path};
use crate::synced::{find_original, free_stem, is_synced, stem, take_look};
use crate::tags::{TAGS_FILE, TagFile, read_tags, tag_key};
use crate::title::board_title;
use crate::trash::{board_dir, is_plain};
use crate::{
    Error, LAYOUT_FILE, Layout, Where, entry_name, is_card, is_cover, is_link, normalized,
    preview_name, replace, set, temporary_beside,
};

pub(crate) const CARD_FILE: &str = ".mosa/card.json";
pub(crate) const LOOKS: [&str; 4] = ["icon", "color", "tags", "comment"];
const NOTE: &str = ".md";
const SHORTCUT_WIDTH: i64 = 160;
const LARGE: u64 = u32::MAX as u64;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Export {
    pub path: Vec<String>,
    pub has_tags: bool,
    pub has_comments: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Outside {
    pub shortcuts: usize,
    pub copies: usize,
}

pub fn find_outside(root: &Path, path: &[String]) -> Outside {
    let mut outside = Outside::default();
    let mut holders = Vec::new();
    if !path.is_empty() {
        let dir = board_dir(root, path);
        find_holders(&dir, path.to_vec(), &mut holders, &mut Vec::new());
    }
    for Holder { file, .. } in holders {
        let Some(Kind::Pointer(line)) = kind(&file) else {
            continue;
        };
        let text = fs::read(&file).unwrap_or_default();
        let target = read_target(line, &String::from_utf8_lossy(&text));
        if target_in(root, path, &target).is_none() {
            let name = file.file_name().unwrap_or_default().to_string_lossy();
            match is_shortcut(&name) {
                true => outside.shortcuts += 1,
                false => outside.copies += 1,
            }
        }
    }
    outside
}

pub fn export_zip(root: &Path, export: &Export, file: &Path) -> Result<(), Error> {
    let temporary = temporary_beside(file);
    let written = Pack::start(root, export, &temporary).and_then(Pack::fill);
    written
        .and_then(|()| Ok(replace(&temporary, file)?))
        .inspect_err(|_| {
            let _ = fs::remove_file(&temporary);
        })
}

fn target_in(root: &Path, base: &[String], target: &[String]) -> Option<Vec<String>> {
    let is_safe = target.iter().all(|name| is_plain(name));
    let real = { is_safe.then(|| real_path(root, target)).flatten() };
    let target = real.unwrap_or_else(|| target.to_vec());
    let inside = inside(&target, base)?;
    (base.is_empty() || !inside.is_empty()).then(|| inside.to_vec())
}

struct Pack<'a> {
    root: &'a Path,
    export: &'a Export,
    zip: ZipWriter<BufWriter<File>>,
    tags: HashSet<String>,
    previews: HashSet<String>,
}

impl<'a> Pack<'a> {
    fn start(root: &'a Path, export: &'a Export, file: &Path) -> Result<Self, Error> {
        Ok(Self {
            root,
            export,
            zip: ZipWriter::new(BufWriter::new(File::create_new(file)?)),
            tags: HashSet::new(),
            previews: HashSet::new(),
        })
    }

    fn fill(mut self) -> Result<(), Error> {
        self.add_board(&self.export.path.clone())?;
        if let Some((name, above)) = self.export.path.split_last() {
            let layout = Layout::read(&board_dir(self.root, above))?;
            let mut card = Map::new();
            if let Some(entry) = layout.card_entry(&normalized(name)) {
                let look = |key: &str| Some((key.to_string(), entry.get(key)?.clone()));
                card.extend(LOOKS.into_iter().filter_map(look));
            }
            self.clean(&mut card);
            self.add_json(CARD_FILE, &card)?;
        }
        self.add_tags()?;
        for name in std::mem::take(&mut self.previews) {
            let file = format!("{PREVIEWS}/{name}");
            let from = self.root.join(&file);
            if from.is_file() {
                self.add_file(&from, &file)?;
            }
        }
        let mut file = self.zip.finish().map_err(io::Error::from)?;
        file.flush()?;
        Ok(file.get_ref().sync_all()?)
    }

    fn add_board(&mut self, path: &[String]) -> Result<(), Error> {
        let (dir, base) = (board_dir(self.root, path), &self.export.path);
        let inside = path[base.len()..].join("/");
        let at = |name: &str| match inside.as_str() {
            "" => name.to_string(),
            inside => format!("{inside}/{name}"),
        };
        if !inside.is_empty() {
            self.zip
                .add_directory(inside.as_str(), SimpleFileOptions::default())
                .map_err(io::Error::from)?;
        }
        let damaged = |error| match error {
            Error::Damaged(_) => Error::Unreadable(vec![match path {
                [] => Where::Home,
                path => Where::Inside(path.join("/")),
            }]),
            error => error,
        };
        let mut layout = Layout::read(&dir).map_err(damaged)?;
        layout.find_renamed(&dir);
        let mut taken = names_in(&dir)?;
        let mut boards = Vec::new();
        let mut files = fs::read_dir(&dir)?.collect::<io::Result<Vec<_>>>()?;
        files.sort_by_key(|file| file.file_name());
        for entry in files {
            let (file, name) = (entry.path(), entry.file_name());
            let name = name.to_string_lossy();
            if entry.file_type()?.is_dir() {
                if is_card(&name) {
                    boards.push([path, &[name.into_owned()]].concat());
                }
            } else if !file.is_file() || !(is_card(&name) || is_cover(&name)) {
            } else if is_shortcut(&name) || is_synced(&name) {
                let (name, text) =
                    self.follow_pointer(path, &file, &name, &mut taken, &mut layout)?;
                self.add_bytes(&at(&name), &text)?;
            } else if name.to_lowercase().ends_with(NOTE) {
                let bytes = fs::read(&file)?;
                let bytes = self.cut(bytes, path, &path[base.len()..]);
                self.add_bytes(&at(&name), &bytes)?;
            } else {
                if is_link(&name) {
                    let link = Link::read(&String::from_utf8_lossy(&fs::read(&file)?));
                    self.previews
                        .extend(link.image.as_deref().map(preview_name));
                }
                self.add_file(&file, &at(&name))?;
            }
        }
        for key in ["cards", "columns"] {
            for entry in layout.list(key).filter_map(Value::as_object_mut) {
                self.clean(entry);
            }
        }
        if path == base.as_slice() && !path.is_empty() {
            layout.set_title(Some(&board_title(&dir)));
        }
        self.add_json(&at(LAYOUT_FILE), &layout.root)?;
        boards.iter().try_for_each(|board| self.add_board(board))
    }

    fn follow_pointer(
        &self,
        path: &[String],
        file: &Path,
        name: &str,
        taken: &mut HashSet<String>,
        layout: &mut Layout,
    ) -> Result<(String, Vec<u8>), Error> {
        let base = &self.export.path;
        let bytes = fs::read(file)?;
        let Some(Kind::Pointer(line)) = kind(file).filter(|_| !base.is_empty()) else {
            return Ok((name.into(), bytes));
        };
        let text = String::from_utf8_lossy(&bytes);
        let target = read_target(line, &text);
        if let Some(target) = target_in(self.root, base, &target) {
            let text = write_target(line, &text, &target).unwrap_or_default();
            return Ok((name.into(), text.into_bytes()));
        }
        let old = normalized(name);
        taken.remove(&old.to_lowercase());
        let new = free_stem(taken, stem(&old), NOTE)?;
        taken.insert(new.to_lowercase());
        if let Some(cards) = layout.array("cards") {
            cards.retain(|card| entry_name(card).as_ref() != Some(&new));
        }
        layout.rename(&old, &new);
        if is_shortcut(name) {
            let board = board_dir(self.root, &target);
            let is_found = !target.is_empty() && target.iter().all(|name| is_plain(name));
            let title = match is_found && board.is_dir() {
                true => board_title(&board),
                false => target.last().map_or(stem(&old), String::as_str).into(),
            };
            let width = Map::from_iter([("w".into(), SHORTCUT_WIDTH.into())]);
            layout.wear(&new, width);
            return Ok((new, title.into_bytes()));
        }
        let Some((folder, note)) = find_original(self.root, file) else {
            let title = target.last().map_or(stem(&old), |name| stem(name));
            return Ok((new, title.as_bytes().to_vec()));
        };
        let dir = board_dir(self.root, &folder);
        let entry = Layout::read(&dir).unwrap_or_default();
        if let Some(Value::Object(mut entry)) = entry.card_entry(&normalized(&note)).cloned() {
            layout.wear(&new, take_look(&mut entry));
        }
        let text = self.cut(fs::read(dir.join(&note))?, &folder, &path[base.len()..]);
        Ok((new, text))
    }

    fn cut(&self, bytes: Vec<u8>, from: &[String], to: &[String]) -> Vec<u8> {
        if self.export.path.is_empty() {
            return bytes;
        }
        match String::from_utf8(bytes) {
            Ok(text) => cut_links(&text, from, &self.export.path, to).into_bytes(),
            Err(error) => error.into_bytes(),
        }
    }

    fn clean(&mut self, entry: &mut Map<String, Value>) {
        if self.export.has_tags {
            let tags = read_tags(&Value::Object(entry.clone()));
            self.tags.extend(tags.iter().map(|tag| tag_key(tag)));
        } else {
            set(entry, "tags", None);
        }
        if !self.export.has_comments {
            set(entry, "comment", None);
        }
    }

    fn add_tags(&mut self) -> Result<(), Error> {
        let mut file = TagFile::default();
        if self.export.has_tags {
            let is_whole = self.export.path.is_empty();
            let tags = TagFile::read(self.root)?.tags();
            let tags =
                { tags.iter() }.filter(|tag| is_whole || self.tags.contains(&tag_key(&tag.name)));
            file.add(tags);
        }
        self.add_json(TAGS_FILE, &file.0)
    }

    fn add_json(&mut self, name: &str, value: &Map<String, Value>) -> Result<(), Error> {
        let mut bytes = serde_json::to_vec_pretty(value).map_err(io::Error::from)?;
        bytes.push(b'\n');
        self.add_bytes(name, &bytes)
    }

    fn add_bytes(&mut self, name: &str, bytes: &[u8]) -> Result<(), Error> {
        self.start_file(name, bytes.len() as u64)?;
        Ok(self.zip.write_all(bytes)?)
    }

    fn add_file(&mut self, from: &Path, name: &str) -> Result<(), Error> {
        let mut file = File::open(from)?;
        self.start_file(name, file.metadata()?.len())?;
        io::copy(&mut file, &mut self.zip)?;
        Ok(())
    }

    fn start_file(&mut self, name: &str, size: u64) -> Result<(), Error> {
        let options = SimpleFileOptions::default().large_file(size >= LARGE);
        self.zip
            .start_file(name, options)
            .map_err(io::Error::from)?;
        Ok(())
    }
}

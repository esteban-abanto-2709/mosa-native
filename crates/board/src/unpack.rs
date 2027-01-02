use std::fs::{self, File};
use std::io::{self, BufReader, Read};
use std::path::Path;

use serde_json::{Map, Value};
use zip::ZipArchive;

use crate::archive::{CARD_FILE, LOOKS};
use crate::create::{FORBIDDEN, is_reserved};
use crate::identity::{new_id, renew_ids};
use crate::project::{PREVIEWS, make_folder, move_inside};
use crate::references::move_pointers;
use crate::tags::{TAGS_FILE, TagFile, add_tags};
use crate::title::{free_folder, read_title};
use crate::transfer::{put, remove};
use crate::trash::board_dir;
use crate::{Card, Error, IGNORED, LAYOUT_FILE, Layout, is_cover, replace, temporary_beside};

const FREE_SIZE: u64 = 128 << 20;
const MOST_GROWTH: u64 = 100;
const DAMAGED: Error = Error::BadZip("it is damaged");
const UNSAFE: Error = Error::BadZip("it has files with names that are not safe");

pub fn is_exported(zip: &Path) -> bool {
    let archive = File::open(zip).ok().map(BufReader::new);
    let archive = archive.and_then(|file| ZipArchive::new(file).ok());
    archive.is_some_and(|archive| archive.index_for_name(TAGS_FILE).is_some())
}

pub fn open_zip(zip: &Path, folder: &Path) -> Result<(), Error> {
    let staging = temporary_beside(folder);
    unpack(zip, &staging)
        .and_then(|()| {
            let _ = fs::remove_file(staging.join(CARD_FILE));
            fs::remove_dir(folder)?;
            Ok(replace(&staging, folder)?)
        })
        .inspect_err(|_| {
            let _ = fs::remove_dir_all(&staging);
        })
}

pub fn import_zip(root: &Path, path: &[String], zip: &Path, x: i64, y: i64) -> Result<Card, Error> {
    let dir = board_dir(root, path);
    let mut layout = Layout::read(&dir)?;
    TagFile::read(root)?;
    let staging = temporary_beside(&dir.join(LAYOUT_FILE));
    let result = unpack(zip, &staging).and_then(|()| {
        let stem = zip.file_stem().unwrap_or_default().to_string_lossy();
        let title = read_title(&staging).unwrap_or_else(|| stem.into_owned());
        let mut inside = Layout::read(&staging)?;
        inside.set_title(Some(&title));
        inside.set_id(&new_id());
        inside.write(&staging)?;
        let id = renew_ids(&staging);

        let mut card = read_look(&staging);
        let tags = TagFile::read(&staging)?.tags();
        let previews = temporary_beside(&dir.join(LAYOUT_FILE));
        let has_previews = replace(&staging.join(PREVIEWS), &previews).is_ok();
        fs::remove_dir_all(staging.join(".mosa"))?;

        let name = put(&staging, &dir, &free_folder(&dir, &title, None)?)?;
        card.insert("name".into(), name.clone().into());
        card.insert("id".into(), id.into());
        card.insert("x".into(), x.into());
        card.insert("y".into(), y.into());
        let card = Value::Object(card);
        layout.add(card.clone());
        let board = dir.join(&name);
        move_pointers(&board, &[path, std::slice::from_ref(&name)].concat())
            .map_err(Error::from)
            .and_then(|()| layout.write(&dir))
            .inspect_err(|_| {
                let _ = remove(&board);
                let _ = fs::remove_dir_all(&previews);
            })?;

        let _ = add_tags(root, &tags);
        if has_previews {
            let to = root.join(PREVIEWS);
            let _ = make_folder(root).and_then(|()| fs::create_dir_all(&to));
            let _ = move_inside(&previews, &to);
            let _ = fs::remove_dir_all(&previews);
        }
        Ok(Card::read(root, &board, name, Some(&card)))
    });
    result.inspect_err(|_| {
        let _ = fs::remove_dir_all(&staging);
    })
}

fn read_look(staging: &Path) -> Map<String, Value> {
    let bytes = fs::read(staging.join(CARD_FILE)).unwrap_or_default();
    let look: Map<String, Value> = serde_json::from_slice(&bytes).unwrap_or_default();
    let is_look = |(key, _): &(String, Value)| LOOKS.contains(&key.as_str());
    look.into_iter().filter(is_look).collect()
}

fn unpack(zip: &Path, to: &Path) -> Result<(), Error> {
    let file = File::open(zip)?;
    let mut left = FREE_SIZE.max(file.metadata()?.len().saturating_mul(MOST_GROWTH));
    let mut archive = ZipArchive::new(BufReader::new(file)).map_err(|_| DAMAGED)?;
    if archive.index_for_name(TAGS_FILE).is_none() {
        return Err(Error::BadZip("it was not exported from Mosa Native"));
    }
    fs::create_dir(to)?;
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).map_err(|_| DAMAGED)?;
        let name = entry.name().map_err(|_| DAMAGED)?.into_owned();
        let is_dir = name.ends_with('/');
        let parts: Vec<_> = name.trim_end_matches('/').split('/').collect();
        if entry.is_symlink() || !parts.iter().all(|part| is_safe(part)) {
            return Err(UNSAFE);
        }
        if !is_wanted(&parts, is_dir) {
            continue;
        }
        let target = to.join(parts.join("/"));
        if is_dir {
            fs::create_dir_all(&target)?;
            continue;
        }
        if let Some(above) = target.parent() {
            fs::create_dir_all(above)?;
        }
        let mut file = File::create_new(&target).map_err(|error| match error.kind() {
            io::ErrorKind::AlreadyExists => DAMAGED,
            _ => error.into(),
        })?;
        let copied = io::copy(&mut entry.by_ref().take(left.saturating_add(1)), &mut file);
        let copied = copied.map_err(|error| match error.kind() {
            io::ErrorKind::InvalidData
            | io::ErrorKind::InvalidInput
            | io::ErrorKind::UnexpectedEof
            | io::ErrorKind::Other => DAMAGED,
            _ => error.into(),
        })?;
        left = left
            .checked_sub(copied)
            .ok_or(Error::BadZip("it is too big for its size"))?;
        drop(file);
        if parts.last() == Some(&LAYOUT_FILE) {
            Layout::read(target.parent().unwrap_or(to)).map_err(|_| DAMAGED)?;
        }
    }
    TagFile::read(to).map(|_| ()).map_err(|_| DAMAGED)
}

fn is_safe(name: &str) -> bool {
    !name.is_empty()
        && !name.contains(|c: char| FORBIDDEN.contains(c) || c.is_control())
        && !name.ends_with(['.', ' '])
        && !is_reserved(name)
}

fn is_wanted(parts: &[&str], is_dir: bool) -> bool {
    let name = parts.join("/");
    if let Some(preview) = name.strip_prefix(PREVIEWS) {
        return !is_dir && preview.ends_with(".jpg") && preview.matches('/').count() == 1;
    }
    if [TAGS_FILE, CARD_FILE].contains(&name.as_str()) {
        return !is_dir;
    }
    let is_shown = |name: &&str| {
        !name.starts_with('.') && !IGNORED.iter().any(|it| it.eq_ignore_ascii_case(name))
    };
    let (last, above) = parts.split_last().unwrap_or((&"", &[]));
    above.iter().all(is_shown) && (is_shown(last) || (!is_dir && is_file_of_board(last)))
}

fn is_file_of_board(name: &str) -> bool {
    name == LAYOUT_FILE || is_cover(name)
}

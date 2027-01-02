use std::collections::HashSet;
use std::fs;
use std::io::{self, Write};
use std::path::Path;

use serde_json::json;

use crate::identity::new_id;
use crate::references::{board_pointer, follow};
use crate::title::{clean_title, free_folder};
use crate::trash::board_dir;
use crate::{
    Card, Content, Error, IGNORED, LAYOUT_FILE, Layout, Style, Where, link, normalized, read_note,
    replace, shortcut, synced, temporary_beside, write_color,
};

pub(crate) const FORBIDDEN: &str = r#"\/:*?"<>|"#;
const LONGEST_NAME: usize = 120;
pub(crate) const UNTITLED: &str = "Untitled";
const NOTE_WIDTH: i64 = 300;
const HEADING_WIDTH: i64 = 400;
const SWATCH: u32 = 0xa9cdf0;

pub const TODO: &str = "- [ ] \n";
pub const TABLE: &str = "|  |  |  |\n| --- | --- | --- |\n|  |  |  |\n|  |  |  |\n";

pub fn clean_name(typed: &str) -> Option<String> {
    let name = normalized(typed.trim());
    let is_forbidden = |c: char| FORBIDDEN.contains(c) || c.is_control();
    let is_bad = name.is_empty()
        || name.chars().count() > LONGEST_NAME
        || name.contains(is_forbidden)
        || name.starts_with('.')
        || name.ends_with('.')
        || IGNORED.contains(&name.as_str())
        || is_reserved(&name);
    (!is_bad).then_some(name)
}

pub(crate) fn is_reserved(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or(name).trim_end();
    let stem = stem.to_uppercase();
    let is_port = |port| {
        let number = stem.strip_prefix(port).map(str::as_bytes);
        matches!(number, Some([b'1'..=b'9']))
    };
    ["CON", "PRN", "AUX", "NUL"].contains(&stem.as_str()) || is_port("COM") || is_port("LPT")
}

pub fn create_note(dir: &Path, text: &str, x: i64, y: i64) -> Result<Card, Error> {
    create_text(dir, "Note", text.into(), Some(NOTE_WIDTH), None, x, y)
}

pub fn create_todo(dir: &Path, x: i64, y: i64) -> Result<Card, Error> {
    create_text(dir, "To-do", TODO.into(), Some(NOTE_WIDTH), None, x, y)
}

pub fn create_table(dir: &Path, x: i64, y: i64) -> Result<Card, Error> {
    create_text(dir, "Table", TABLE.into(), Some(NOTE_WIDTH), None, x, y)
}

pub fn create_heading(dir: &Path, x: i64, y: i64) -> Result<Card, Error> {
    let (text, style) = ("Heading".into(), Some(Style::Heading));
    create_text(dir, "Heading", text, Some(HEADING_WIDTH), style, x, y)
}

pub fn create_document(dir: &Path, x: i64, y: i64) -> Result<Card, Error> {
    let style = Some(Style::Document);
    create_text(dir, "Document", String::new(), None, style, x, y)
}

pub fn create_swatch(dir: &Path, x: i64, y: i64) -> Result<Card, Error> {
    let text = format!("{}\n", write_color(SWATCH).to_uppercase());
    create_text(dir, "Color", text, None, Some(Style::Swatch), x, y)
}

pub fn create_text(
    dir: &Path,
    base: &str,
    text: String,
    width: Option<i64>,
    style: Option<Style>,
    x: i64,
    y: i64,
) -> Result<Card, Error> {
    let mut layout = Layout::read(dir)?;
    let name = claim(dir, base, ".md", |path| {
        fs::File::create_new(path)?.write_all(text.as_bytes())
    })?;
    let mut entry = json!({ "name": name, "x": x, "y": y });
    if let Some(width) = width {
        entry["w"] = width.into();
    }
    if let Some(style) = style {
        entry["style"] = style.name().into();
    }
    layout.add(entry);
    layout.write(dir).inspect_err(|_| {
        let _ = fs::remove_file(dir.join(&name));
    })?;
    Ok(Card {
        name,
        content: Content::Note(text),
        position: Some((x as f64, y as f64)),
        width: width.map(|width| width as f64),
        height: None,
        color: None,
        style,
        tags: Vec::new(),
        comment: None,
        is_locked: false,
    })
}

pub fn create_board(dir: &Path, x: i64, y: i64) -> Result<Card, Error> {
    create_titled_board(dir, UNTITLED, x, y)
}

pub fn create_titled_board(dir: &Path, title: &str, x: i64, y: i64) -> Result<Card, Error> {
    let mut layout = Layout::read(dir)?;
    let title = clean_title(title).ok_or(Error::BadName)?;
    let (name, id) = make_board(dir, &title)?;
    let entry = json!({ "name": name, "id": id, "x": x, "y": y });
    layout.add(entry.clone());
    layout.write(dir).inspect_err(|_| {
        let _ = remove_board(&dir.join(&name));
    })?;
    Ok(Card::read(dir, &dir.join(&name), name, Some(&entry)))
}

pub(crate) fn make_board(dir: &Path, title: &str) -> Result<(String, String), Error> {
    let name = loop {
        let name = free_folder(dir, title, None)?;
        match fs::create_dir(dir.join(&name)) {
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            result => break result.map(|()| name)?,
        }
    };
    let folder = dir.join(&name);
    let mut inside = Layout::read(&folder)?;
    let id = new_id();
    inside.set_title(Some(title));
    inside.set_id(&id);
    inside.write(&folder).inspect_err(|_| {
        let _ = remove_board(&folder);
    })?;
    Ok((name, id))
}

pub(crate) fn remove_board(folder: &Path) -> io::Result<()> {
    let _ = fs::remove_file(folder.join(LAYOUT_FILE));
    fs::remove_dir(folder)
}

pub fn copy_file(root: &Path, path: &[String], from: &Path, x: i64, y: i64) -> Result<Card, Error> {
    let name = from.file_name().unwrap_or_default().to_string_lossy();
    add_file(root, &board_dir(root, path), &name, x, y, |to| {
        fs::copy(from, to).map(|_| ())
    })
}

pub fn save_image(dir: &Path, name: &str, bytes: &[u8], x: i64, y: i64) -> Result<Card, Error> {
    add_file(dir, dir, name, x, y, |to| fs::write(to, bytes))
}

pub fn create_link(dir: &Path, url: &str, x: i64, y: i64) -> Result<Card, Error> {
    let site = link::site(url).unwrap_or_default();
    let name = clean_name(&site).unwrap_or_else(|| "Link".into()) + link::EXTENSION;
    let text = format!("[InternetShortcut]\r\nURL={url}\r\n");
    add_file(dir, dir, &name, x, y, |to| fs::write(to, text))
}

pub fn create_shortcut(
    root: &Path,
    path: &[String],
    to: &[String],
    x: i64,
    y: i64,
) -> Result<Card, Error> {
    let target: Vec<_> = to.iter().map(|name| normalized(name)).collect();
    let name = target.last().cloned().unwrap_or_default();
    if target.is_empty() || !board_dir(root, to).is_dir() {
        return Err(Error::Gone(name));
    }
    let id = Layout::read(&board_dir(root, to))?.id();
    let text = board_pointer(&target, id.as_deref());
    let (dir, name) = (board_dir(root, path), name + shortcut::EXTENSION);
    add_file(root, &dir, &name, x, y, |to| fs::write(to, text))
}

pub fn create_synced(
    root: &Path,
    path: &[String],
    name: &str,
    x: i64,
    y: i64,
) -> Result<Card, Error> {
    let dir = board_dir(root, path);
    let target = synced::note_of(root, path, name).ok_or_else(|| Error::Gone(name.into()))?;
    let name = synced::free_copy(&dir, &target)?;
    add_file(root, &dir, &name, x, y, |to| {
        fs::write(to, synced::pointer(&target))
    })
}

fn add_file(
    root: &Path,
    dir: &Path,
    name: &str,
    x: i64,
    y: i64,
    fill: impl FnOnce(&Path) -> io::Result<()>,
) -> Result<Card, Error> {
    let mut layout = Layout::read(dir)?;
    let name = normalized(name.trim_start_matches('.'));
    let (base, extension) = name.split_at(name.rfind('.').unwrap_or(name.len()));
    let extension = match extension {
        _ if extension.eq_ignore_ascii_case(".url") => link::EXTENSION,
        _ => extension,
    };
    let is_ignored = IGNORED.iter().any(|it| it.eq_ignore_ascii_case(&name));
    let numbered = format!("{base} 2");
    let base = if is_ignored { &numbered } else { base };
    let temporary = temporary_beside(&dir.join(&name));
    let claimed = fill(&temporary).and_then(|()| {
        claim(dir, base, extension, |path| {
            fs::File::create_new(path).map(|_| ())
        })
    });
    let name = claimed.inspect_err(|_| {
        let _ = fs::remove_file(&temporary);
    })?;
    let path = dir.join(&name);
    let entry = json!({ "name": name, "x": x, "y": y });
    layout.add(entry.clone());
    replace(&temporary, &path)
        .map_err(Error::from)
        .and_then(|()| layout.write(dir))
        .inspect_err(|_| {
            let _ = fs::remove_file(&temporary);
            let _ = fs::remove_file(&path);
        })?;
    Ok(Card::read(root, &path, name, Some(&entry)))
}

#[derive(Clone, Debug, PartialEq)]
pub struct Renamed {
    pub name: String,
    pub left: Vec<Where>,
}

pub fn rename_card(root: &Path, path: &[String], from: &str, to: &str) -> Result<Renamed, Error> {
    let name = clean_name(to).ok_or(Error::BadName)?;
    if name == normalized(from) {
        return Ok(Renamed {
            name: from.into(),
            left: Vec::new(),
        });
    }
    let layout = Layout::read(&board_dir(root, path))?;
    rename_in(layout, root, path, from, name)
}

fn rename_in(
    mut layout: Layout,
    root: &Path,
    path: &[String],
    from: &str,
    name: String,
) -> Result<Renamed, Error> {
    let dir = &board_dir(root, path);
    let old = normalized(from);
    if name == old {
        layout.write(dir)?;
        return Ok(Renamed {
            name: from.into(),
            left: Vec::new(),
        });
    }
    let mut taken = names_in(dir)?;
    taken.remove(&old.to_lowercase());
    if taken.contains(&name.to_lowercase()) {
        return Err(Error::Taken);
    }
    let (before, after) = (dir.join(from), dir.join(&name));
    replace(&before, &after)?;
    layout.rename(&old, &name);
    layout.write(dir).inspect_err(|_| {
        let _ = replace(&after, &before);
    })?;
    let at = |name: &str| {
        let names = path.iter().map(String::as_str).chain([name]);
        names.map(normalized).collect::<Vec<_>>()
    };
    let left = follow(root, &[(at(&old), at(&name))], true);
    Ok(Renamed { name, left })
}

pub(crate) fn names_in(dir: &Path) -> io::Result<HashSet<String>> {
    fs::read_dir(dir)?
        .map(|file| Ok(normalized(&file?.file_name().to_string_lossy()).to_lowercase()))
        .collect()
}

pub(crate) fn free_name(dir: &Path, base: &str, extension: &str) -> io::Result<String> {
    let taken = names_in(dir)?;
    let mut name = format!("{base}{extension}");
    let mut number = 2;
    while taken.contains(&name.to_lowercase()) {
        name = format!("{base} {number}{extension}");
        number += 1;
    }
    Ok(name)
}

pub fn keep_my_version(dir: &Path, name: &str, text: &str) -> Result<Option<String>, Error> {
    let text = text.replace("\r\n", "\n");
    if read_note(dir, name).is_ok_and(|note| note.text() == text) {
        return Ok(None);
    }
    fs::create_dir_all(dir)?;
    let base = name.strip_suffix(".md").unwrap_or(name);
    let name = claim(dir, &format!("{base} (my version)"), ".md", |path| {
        let mut file = fs::File::create_new(path)?;
        let written = file.write_all(text.as_bytes());
        written.and_then(|()| file.sync_all()).inspect_err(|_| {
            let _ = fs::remove_file(path);
        })
    })?;
    Ok(Some(name))
}

pub(crate) fn claim(
    dir: &Path,
    base: &str,
    extension: &str,
    create: impl Fn(&Path) -> io::Result<()>,
) -> io::Result<String> {
    loop {
        let name = free_name(dir, base, extension)?;
        match create(&dir.join(&name)) {
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            result => return result.map(|()| name),
        }
    }
}

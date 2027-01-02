use std::io;
use std::path::Path;

use serde_json::Value;

use crate::create::{is_reserved, names_in};
use crate::references::follow;
use crate::trash::{board_dir, find_in_trash, is_plain};
use crate::{
    Card, Content, Error, Layout, Place, Shift, Where, normalized, read_color, read_text, replace,
};

const LONGEST_FOLDER: usize = 60;
const NO_LETTERS: &str = "board";

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Titled {
    pub title: Option<String>,
    pub folder: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Retitled {
    pub folder: String,
    pub title: String,
    pub before: Titled,
    pub left: Vec<Where>,
}

fn standard_name(title: &str) -> String {
    let mut name = slug::slugify(title);
    if name.len() > LONGEST_FOLDER {
        let is_whole = name.as_bytes()[LONGEST_FOLDER] == b'-';
        name.truncate(LONGEST_FOLDER);
        if let Some(end) = name.rfind('-').filter(|_| !is_whole) {
            name.truncate(end);
        }
    }
    if name.is_empty() {
        NO_LETTERS.into()
    } else {
        name
    }
}

pub(crate) fn free_folder(dir: &Path, title: &str, own: Option<&str>) -> io::Result<String> {
    let mut taken = names_in(dir)?;
    if let Some(own) = own {
        taken.remove(&normalized(own).to_lowercase());
    }
    let name = standard_name(title);
    let numbered = (2..).map(|number| format!("{name}-{number}"));
    let mut names = std::iter::once(name.clone()).chain(numbered);
    let is_free = |name: &String| !taken.contains(name) && !is_reserved(name);
    Ok(names.find(is_free).unwrap_or_default())
}

pub fn title_board(
    root: &Path,
    path: &[String],
    folder: &str,
    typed: &str,
    icon: &str,
    color: u32,
) -> Result<(Retitled, Shift), Error> {
    let layout = Layout::read(&board_dir(root, path))?;
    let entry = layout.card_entry(folder);
    let has_icon = entry.is_some_and(|entry| read_text(entry, "icon").is_some());
    let has_color = entry.is_some_and(|entry| read_color(entry).is_some());
    let look = Shift {
        name: folder.into(),
        from: Place::default(),
        to: Place {
            icon: (!has_icon).then(|| icon.into()),
            color: (!has_color).then_some(color),
            ..Place::default()
        },
    };
    let to = Titled {
        title: Some(typed.into()),
        folder: None,
    };
    Ok((retitle_board(root, path, folder, &to, Some(&look))?, look))
}

pub fn retitle_board(
    root: &Path,
    path: &[String],
    folder: &str,
    to: &Titled,
    look: Option<&Shift>,
) -> Result<Retitled, Error> {
    let dir = &board_dir(root, path);
    let from = dir.join(folder);
    if !from.is_dir() {
        return Err(Error::Gone(folder.into()));
    }
    let mut layout = Layout::read(dir)?;
    if let Some(look) = look {
        layout.shift(dir, look)?;
    }
    let mut title = to.title.as_deref().and_then(clean_title);
    let wanted = to.folder.as_deref().filter(|wanted| is_plain(wanted));
    let is_own = |name: &str| normalized(name).to_lowercase() == normalized(folder).to_lowercase();
    let name = match wanted {
        Some(wanted) if is_own(wanted) || !dir.join(wanted).exists() => normalized(wanted),
        _ => {
            title = title.or_else(|| wanted.map(String::from));
            free_folder(dir, title.as_deref().unwrap_or(folder), Some(folder))?
        }
    };
    let inside = Layout::read(&from)?;
    let mut titled = inside.clone();
    titled.set_title(title.as_deref());
    if titled != inside {
        titled.write(&from)?;
    }
    let old = normalized(folder);
    let after = dir.join(&name);
    let is_moved = name != old && replace(&from, &after).is_ok();
    if is_moved {
        layout.rename(&old, &name);
    }
    if is_moved || look.is_some() {
        layout.write(dir).inspect_err(|_| {
            if is_moved {
                let _ = replace(&after, &from);
            }
            if titled != inside {
                let _ = inside.write(&from);
            }
        })?;
    }
    let at = |name: &str| {
        let names = path.iter().map(String::as_str).chain([name]);
        names.map(normalized).collect::<Vec<_>>()
    };
    let (folder, left) = if is_moved {
        let left = follow(root, &[(at(&old), at(&name))], true);
        (name, left)
    } else {
        (folder.into(), Vec::new())
    };
    Ok(Retitled {
        title: title.unwrap_or_else(|| folder.clone()),
        before: Titled {
            title: inside.title(),
            folder: Some(old),
        },
        folder,
        left,
    })
}

pub(crate) fn clean_title(typed: &str) -> Option<String> {
    let title = typed.split_whitespace().collect::<Vec<_>>().join(" ");
    (!title.is_empty()).then_some(title)
}

pub(crate) fn keep_title(folder: &Path, title: &str) {
    if let Ok(mut layout) = Layout::read(folder)
        && layout.title().is_none()
    {
        layout.set_title(Some(title));
        let _ = layout.write(folder);
    }
}

pub(crate) fn read_title(folder: &Path) -> Option<String> {
    Layout::read(folder).ok()?.title()
}

pub fn board_title(folder: &Path) -> String {
    let name = || folder.file_name().unwrap_or(folder.as_os_str());
    read_title(folder).unwrap_or_else(|| name().to_string_lossy().into_owned())
}

pub fn read_titles(root: &Path, path: &[String]) -> Vec<String> {
    if !path.iter().all(|name| is_plain(name)) {
        return path.to_vec();
    }
    let title = |end: usize| {
        let folder = board_dir(root, &path[..end]);
        let title = if folder.is_dir() {
            read_title(&folder)
        } else {
            find_in_trash(root, &path[..end]).and_then(|(folder, _)| read_title(&folder))
        };
        title.unwrap_or_else(|| path[end - 1].clone())
    };
    (1..=path.len()).map(title).collect()
}

impl Card {
    pub fn title(&self) -> &str {
        match &self.content {
            Content::Board(board) => board.title.as_ref().unwrap_or(&self.name),
            _ => &self.name,
        }
    }
}

impl Layout {
    pub(crate) fn title(&self) -> Option<String> {
        self.root
            .get("title")
            .and_then(Value::as_str)
            .and_then(clean_title)
    }

    pub(crate) fn set_title(&mut self, title: Option<&str>) {
        self.root.shift_remove("title");
        if let Some(title) = title {
            self.root.shift_insert(0, "title".into(), title.into());
        }
    }
}

use std::path::{Component, Path, PathBuf, absolute};
use std::{fs, io};

use crate::tags::take_tags;
use crate::trash::take_trash;
use crate::{Error, Layout, is_card, normalized, replace};

pub const PREVIEWS: &str = ".mosa/previews";
const OLD_PREVIEWS: &str = ".previews";
const FOLDER: &str = ".mosa";
const OLD_MARKS: [&str; 4] = [
    ".trash/index.json",
    ".tags.json",
    ".claude/rules/mosa-native.md",
    ".claude/rules/mosa.md",
];

pub fn find_project(folder: &Path) -> Option<(PathBuf, Vec<String>)> {
    let mut folder = absolute(folder).ok()?;
    if folder.components().any(|part| part == Component::ParentDir) {
        folder = folder.canonicalize().ok()?;
    }
    let mut above = folder.ancestors().filter(|_| folder.is_dir());
    let mut root = above.find(|folder| is_marked(folder))?;
    if !is_project(root) {
        root = project_around(root).unwrap_or(root);
    }
    let real = folder.canonicalize().ok().zip(root.canonicalize().ok());
    let inside = { real.as_ref() }.and_then(|(folder, root)| folder.strip_prefix(root).ok());
    let inside = inside.or_else(|| folder.strip_prefix(root).ok())?;
    let names = inside
        .iter()
        .map(|name| normalized(&name.to_string_lossy()));
    let path = names.take_while(|name| is_card(name)).collect();
    Some((root.components().collect(), path))
}

pub fn prepare_project(root: &Path) -> Result<(), Error> {
    make_folder(root)?;
    let trash = take_trash(root);
    let tags = take_tags(root);
    take_previews(root)?;
    trash.and(tags)
}

pub(crate) fn make_folder(root: &Path) -> io::Result<()> {
    let folder = root.join(FOLDER);
    fs::create_dir(&folder).or_else(|error| if folder.is_dir() { Ok(()) } else { Err(error) })
}

fn take_previews(root: &Path) -> io::Result<()> {
    let (old, new) = (root.join(OLD_PREVIEWS), root.join(PREVIEWS));
    if !old.is_dir() {
        return Ok(());
    }
    if !new.exists() {
        return replace(&old, &new);
    }
    move_inside(&old, &new)?;
    let _ = fs::remove_dir(old);
    Ok(())
}

pub(crate) fn move_inside(from: &Path, to: &Path) -> io::Result<()> {
    for file in fs::read_dir(from)? {
        let file = file?;
        let to = to.join(file.file_name());
        if !to.exists() {
            replace(&file.path(), &to)?;
        }
    }
    Ok(())
}

fn is_project(folder: &Path) -> bool {
    folder.join(FOLDER).is_dir()
}

fn is_marked(folder: &Path) -> bool {
    is_project(folder) || OLD_MARKS.iter().any(|mark| folder.join(mark).is_file())
}

fn project_around(board: &Path) -> Option<&Path> {
    let mut found = None;
    for (inside, above) in board.ancestors().zip(board.ancestors().skip(1)) {
        if !is_listed(above, inside) {
            break;
        }
        if is_marked(above) {
            found = Some(above);
        }
        if is_project(above) {
            break;
        }
    }
    found
}

fn is_listed(above: &Path, board: &Path) -> bool {
    let name = board.file_name().unwrap_or_default().to_string_lossy();
    Layout::read(above).is_ok_and(|layout| layout.is_listed(&normalized(&name)))
}

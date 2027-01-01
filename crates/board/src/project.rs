use std::path::{Component, Path, PathBuf, absolute};

use crate::{Layout, is_card, normalized};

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

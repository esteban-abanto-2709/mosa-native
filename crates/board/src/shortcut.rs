use std::fs;
use std::path::{Path, PathBuf};

use crate::references::read_shortcut;
use crate::trash::{board_dir, is_plain};
use crate::{Board, Content, Layout, read_color, read_content};

pub(crate) const EXTENSION: &str = ".shortcut";

#[derive(Clone, Debug, PartialEq)]
pub struct Shortcut {
    pub name: String,
    pub original: Option<Original>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Original {
    pub path: Vec<String>,
    pub folder: PathBuf,
    pub color: Option<u32>,
    pub board: Board,
}

pub(crate) fn is_shortcut(name: &str) -> bool {
    name.to_lowercase().ends_with(EXTENSION)
}

impl Shortcut {
    pub(crate) fn read(root: &Path, file: &Path) -> Self {
        let written = read_shortcut(file).unwrap_or_default();
        let original = Original::read(root, &written);
        let path = original
            .as_ref()
            .map_or(&written, |original| &original.path);
        let title = { original.as_ref() }.and_then(|original| original.board.title.clone());
        let name = title.or_else(|| path.last().cloned()).unwrap_or_else(|| {
            let stem = file.file_stem().unwrap_or_default();
            stem.to_string_lossy().into_owned()
        });
        Self { name, original }
    }
}

impl Original {
    fn read(root: &Path, written: &[String]) -> Option<Self> {
        let is_shown = |name: &String| is_plain(name) && !name.starts_with('.');
        if written.is_empty() || !written.iter().all(is_shown) {
            return None;
        }
        let path = real_path(root, written).unwrap_or_else(|| written.to_vec());
        let (name, above) = path.split_last()?;
        let folder = board_dir(root, &path);
        let layout = Layout::read(&board_dir(root, above)).unwrap_or_default();
        let entry = layout.card_entry(name);
        let Content::Board(board) = read_content(root, &folder, name, entry) else {
            return None;
        };
        Some(Self {
            color: entry.and_then(read_color),
            path,
            folder,
            board,
        })
    }
}

pub(crate) fn real_path(root: &Path, written: &[String]) -> Option<Vec<String>> {
    let real = fs::canonicalize(board_dir(root, written)).ok()?;
    let inside = real.strip_prefix(fs::canonicalize(root).ok()?).ok()?;
    let names: Vec<_> = inside
        .iter()
        .map(|name| name.to_string_lossy().into_owned())
        .collect();
    (names.len() == written.len()).then_some(names)
}

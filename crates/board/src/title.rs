use std::path::Path;

use serde_json::Value;

use crate::trash::{board_dir, find_in_trash, is_plain};
use crate::{Card, Content, Layout};

pub(crate) fn clean_title(typed: &str) -> Option<String> {
    let title = typed.split_whitespace().collect::<Vec<_>>().join(" ");
    (!title.is_empty()).then_some(title)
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
}

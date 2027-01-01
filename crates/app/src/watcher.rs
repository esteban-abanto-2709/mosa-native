use std::path::{Path, PathBuf};

use async_channel::Sender;
use notify::event::{EventKind, ModifyKind};
use notify::{Event, RecommendedWatcher, RecursiveMode, Result, Watcher};

#[derive(Debug, PartialEq)]
pub enum Change {
    Paths(Vec<PathBuf>),
    Root,
    Unknown,
}

impl Change {
    pub fn concerns(&self, folder: &Path) -> bool {
        match self {
            Change::Paths(paths) => paths.iter().any(|path| {
                let is_title = || {
                    let above = path.parent().filter(|_| path.ends_with("board.json"));
                    above.is_some_and(|above| folder.starts_with(above))
                };
                is_title()
                    || folder.starts_with(path)
                    || path.ancestors().skip(1).take(2).any(|up| up == folder)
            }),
            Change::Root | Change::Unknown => true,
        }
    }

    fn new(root: &Path, event: Result<Event>) -> Option<Self> {
        let event = match event {
            Ok(event) if !event.need_rescan() => event,
            _ => return Some(Change::Unknown),
        };
        if matches!(event.kind, EventKind::Access(_)) {
            return None;
        }
        let is_content =
            matches!(event.kind, EventKind::Modify(kind) if !matches!(kind, ModifyKind::Name(_)));
        if !is_content && event.paths.iter().any(|path| is_same(path, root)) {
            return Some(Change::Root);
        }
        let is_shown = |path: &PathBuf| {
            let Ok(inside) = path.strip_prefix(root) else {
                return false;
            };
            if inside == Path::new(board::TAGS_FILE) {
                return true;
            }
            let is_hidden = |name: &str| name.starts_with('.') && !board::is_cover(name);
            let mut names = inside.iter();
            inside != Path::new("") && !names.any(|name| is_hidden(&name.to_string_lossy()))
        };
        let paths: Vec<_> = event.paths.into_iter().filter(is_shown).collect();
        (!paths.is_empty()).then_some(Change::Paths(paths))
    }
}

fn is_same(path: &Path, root: &Path) -> bool {
    let lower = |path: &Path| path.to_string_lossy().to_lowercase();
    path == root || lower(path) == lower(root)
}

pub fn start(root: PathBuf, changes: Sender<Change>) -> Result<RecommendedWatcher> {
    let mut watcher = notify::recommended_watcher({
        let root = root.clone();
        move |event| {
            if let Some(change) = Change::new(&root, event) {
                let _ = changes.try_send(change);
            }
        }
    })?;
    if let Some(parent) = root.parent() {
        let _ = watcher.watch(parent, RecursiveMode::NonRecursive);
    }
    match watcher.watch(&root, RecursiveMode::Recursive) {
        Err(error) if root.is_dir() => Err(error),
        _ => Ok(watcher),
    }
}

#[cfg(test)]
mod tests {
    use notify::event::{CreateKind, DataChange, RemoveKind};

    use super::*;

    fn change(kind: EventKind, paths: &[&str]) -> Option<Change> {
        let event = Event {
            paths: paths.iter().map(PathBuf::from).collect(),
            ..Event::new(kind)
        };
        Change::new(Path::new("/up/Ideas"), Ok(event))
    }

    #[test]
    fn hidden_files_and_the_neighbors_of_the_project_do_not_count() {
        let created = EventKind::Create(CreateKind::Any);
        for path in [
            "/up/Ideas/.mosa",
            "/up/Ideas/.mosa/trash/1/Note.md",
            "/up/Ideas/.mosa/previews/1.jpg",
            "/up/Ideas/Menu/.mosa.1.2.tmp",
            "/up/Other",
        ] {
            assert_eq!(change(created, &[path]), None, "{path}");
        }
        let written = EventKind::Modify(ModifyKind::Data(DataChange::Any));
        assert_eq!(change(written, &["/up/Ideas"]), None);
        let renamed = &["/up/Ideas/.mosa.1.2.tmp", "/up/Ideas/board.json"];
        let expected = Change::Paths(vec!["/up/Ideas/board.json".into()]);
        assert_eq!(change(written, renamed), Some(expected));
        let cover = "/up/Ideas/Menu/.portada.png";
        let expected = Change::Paths(vec![cover.into()]);
        assert_eq!(change(created, &[cover]), Some(expected));
        let tags = "/up/Ideas/.mosa/tags.json";
        let expected = Change::Paths(vec![tags.into()]);
        assert_eq!(change(created, &[tags]), Some(expected));
        let removed = EventKind::Remove(RemoveKind::Any);
        assert_eq!(change(removed, &["/up/ideas"]), Some(Change::Root));
    }

    #[test]
    fn a_board_cares_about_itself_and_what_its_cards_count() {
        let concerns = |path: &str| {
            let change = Change::Paths(vec![path.into()]);
            change.concerns(Path::new("/Ideas/Menu/Year"))
        };
        for path in [
            "Menu",
            "Menu/board.json",
            "Menu/Year",
            "Menu/Year/A.md",
            "Menu/Year/In/A.md",
        ] {
            assert!(concerns(&format!("/Ideas/{path}")), "{path}");
        }
        for path in ["A.md", "Menu/A.md", "Menu/Year/In/Deep/A.md", "Menu/Yearly"] {
            assert!(!concerns(&format!("/Ideas/{path}")), "{path}");
        }
    }
}

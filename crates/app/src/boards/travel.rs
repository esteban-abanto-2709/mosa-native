use std::mem;
use std::path::{Path, PathBuf};
use std::time::Duration;

use board::{Contents, Error};
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::sync::read_patiently;
use super::trail::Level;
use super::{Boards, PAUSE, Page, is_missing};
use crate::canvas::{Canvas, RenamedBoard};
use crate::saver::moved_path;

const RETRY: Duration = Duration::from_millis(500);

pub(super) struct Visit {
    pub(super) level: Level,
    pub(super) folder: PathBuf,
    pub(super) settled: Option<u64>,
}

impl Boards {
    pub(super) fn follow(
        &mut self,
        RenamedBoard { before, after }: &RenamedBoard,
        cx: &mut Context<Self>,
    ) {
        self.track(before, after, cx);
        self.save_viewed(cx);
    }

    fn track(&mut self, before: &Path, after: &Path, cx: &mut Context<Self>) {
        self.visited = mem::take(&mut self.visited)
            .into_iter()
            .map(
                |(folder, canvas)| match moved_path(&folder, before, after) {
                    Some(folder) => {
                        canvas.update(cx, |canvas, _| canvas.folder_moved(&folder));
                        (folder, canvas)
                    }
                    None => (folder, canvas),
                },
            )
            .collect();
        let mut level = self.level();
        let mut here = self.path.clone();
        let paths = self.viewed.iter_mut().chain(level.paths_mut());
        for path in paths.chain([&mut here]) {
            let mut folder = self.root.clone();
            folder.extend(&*path);
            let moved = moved_path(&folder, before, after);
            let inside = moved.as_deref().map(|moved| moved.strip_prefix(&self.root));
            if let Some(Ok(inside)) = inside {
                let names = inside.iter().map(|name| name.to_string_lossy().into());
                *path = names.collect();
            }
        }
        self.way = level.way;
        self.path = here;
    }

    pub(super) fn follow_moved(
        &mut self,
        moved: &[(Vec<String>, Vec<String>)],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let folder = |path: &[String]| {
            let mut folder = self.root.clone();
            folder.extend(path);
            folder
        };
        let moved: Vec<_> = { moved.iter().enumerate() }
            .map(|(at, (from, to))| {
                let from = folder(from);
                let between = from.with_file_name(format!(".moving-{at}"));
                (from, between, folder(to))
            })
            .collect();
        let leaving = moved.iter().map(|(from, between, _)| (from, between));
        let arriving = moved.iter().map(|(_, between, to)| (between, to));
        for (before, after) in leaving.chain(arriving) {
            for canvas in self.visited.values() {
                canvas.update(cx, |canvas, cx| canvas.board_moved(before, after, cx));
            }
            self.saver.update(cx, |saver, _| saver.moved(before, after));
            self.clip.update(cx, |clip, cx| clip.forget(before, cx));
            self.track(before, after, cx);
        }
        if !moved.is_empty() {
            self.saver
                .update(cx, |saver, cx| saver.try_conflicts_again(window, cx));
            self.save_viewed(cx);
        }
    }

    pub(super) fn level(&self) -> Level {
        Level {
            path: self.path.clone(),
            way: self.way.clone(),
        }
    }

    pub(super) fn show(
        &mut self,
        level: Level,
        page: Page,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Level { path, way } = level;
        self.leave(window, cx);
        if let Page::Board(old) = &self.page
            && !matches!(&page, Page::Board(new) if new == old)
        {
            old.update(cx, |canvas, _| canvas.silence());
        }
        let is_another = self.path != path;
        if is_another {
            self.wanted.take_if(|(wanted, _)| *wanted != path);
            self.trash = None;
            if let Page::Board(canvas) = &page {
                canvas.update(cx, |canvas, _| canvas.forget());
            }
        }
        if let Page::Board(canvas) = &page {
            canvas.update(cx, |canvas, cx| canvas.catch_up(cx));
        }
        self.path = path;
        self.way = way;
        self.page = page;
        self.open = None;
        self.note_view(cx);
        let had_search = self.search.take().is_some();
        if self.viewer.take().is_some()
            | self.image_editor.take().is_some()
            | had_search
            | is_another
        {
            self.focus_page(window, cx);
        }
        cx.notify();
    }

    pub(super) fn follow_link(
        &mut self,
        canvas: &Entity<Canvas>,
        path: Vec<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut folder = self.root.clone();
        folder.extend(&path);
        let canvas = canvas.downgrade();
        let exists = cx.background_spawn(async move { folder.is_dir() });
        cx.spawn_in(window, async move |this, cx| {
            if exists.await {
                let _ = this.update_in(cx, |this, window, cx| this.go(path, window, cx));
            } else {
                let _ = canvas.update(cx, |canvas, cx| {
                    canvas.warn("This board no longer exists.".into(), cx);
                });
            }
        })
        .detach();
    }

    pub fn start_at(
        &mut self,
        path: Vec<String>,
        contents: Result<Contents, Error>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let way = Vec::new();
        let visit = self.visit(Level { path, way }, cx);
        self.arrive(visit, contents, window, cx);
    }

    pub fn go(&mut self, path: Vec<String>, window: &mut Window, cx: &mut Context<Self>) {
        let way = if path == self.path {
            self.way.clone()
        } else {
            Vec::new()
        };
        self.travel(Level { path, way }, window, cx);
    }

    pub(super) fn travel(&mut self, level: Level, window: &mut Window, cx: &mut Context<Self>) {
        let mut folder = self.root.clone();
        folder.extend(&level.path);
        if let Some(canvas) = self.visited.get(&folder) {
            let page = Page::Board(canvas.clone());
            self.show(level.clone(), page, window, cx);
        }
        let reading = read_patiently(self.root.clone(), level.path.clone(), cx);
        let visit = self.visit(level, cx);
        self.reading = Some(cx.spawn_in(window, async move |this, cx| {
            let contents = reading.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.arrive(visit, contents, window, cx)
            });
        }));
    }

    pub(super) fn visit(&self, level: Level, cx: &App) -> Visit {
        let mut folder = self.root.clone();
        folder.extend(&level.path);
        Visit {
            settled: self.saver.read(cx).settled(&folder),
            folder,
            level,
        }
    }

    pub(super) fn shows_other_boards(&self, cx: &App) -> bool {
        matches!(&self.page, Page::Board(canvas) if canvas.read(cx).shows_other_boards())
    }

    pub(super) fn arrive(
        &mut self,
        visit: Visit,
        contents: Result<Contents, Error>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Visit {
            level,
            folder,
            settled,
        } = visit;
        let visited = self.visited.get(&folder).cloned();
        let mut is_fresh = true;
        let (canvas, trouble) = match (contents, visited) {
            (Err(error), None) => {
                if !is_missing(&error) {
                    self.look(RETRY, window, cx);
                }
                let problem = describe(&folder, &error);
                return self.show(level, Page::Problem(problem), window, cx);
            }
            (Err(error), Some(_)) if is_missing(&error) => {
                let problem = describe(&folder, &error);
                return self.show(level, Page::Problem(problem), window, cx);
            }
            (Ok(contents), None) => {
                let root = self.root.clone();
                let shared = (
                    &self.saver,
                    &self.images,
                    &self.tags,
                    &self.clip,
                    &self.copies,
                );
                let canvas = Self::canvas(root, folder.clone(), contents, shared, window, cx);
                self.visited.insert(folder, canvas.clone());
                self.look(PAUSE, window, cx);
                (canvas, self.unwatched.clone())
            }
            (Ok(contents), Some(canvas)) => {
                if settled.is_some() && self.saver.read(cx).settled(&folder) == settled {
                    canvas.update(cx, |canvas, cx| canvas.refresh(contents, cx));
                } else {
                    is_fresh = false;
                    self.look(RETRY, window, cx);
                }
                (canvas, self.unwatched.clone())
            }
            (Err(error), Some(canvas)) => {
                is_fresh = false;
                self.look(RETRY, window, cx);
                let trouble = format!("This is the last version that could be read. {error}");
                (canvas, Some(trouble.into()))
            }
        };
        canvas.update(cx, |canvas, cx| canvas.set_trouble(trouble, cx));
        let is_shown = matches!(&self.page, Page::Board(page) if *page == canvas);
        if !is_shown || self.path != level.path {
            self.show(level, Page::Board(canvas), window, cx);
        }
        self.reveal(is_fresh, window, cx);
    }
}

pub(super) fn describe(folder: &Path, error: &Error) -> SharedString {
    if is_missing(error) {
        "The folder of this board is gone. It may have been renamed, moved or deleted.".into()
    } else {
        format!("Could not open {}: {error}", folder.display()).into()
    }
}

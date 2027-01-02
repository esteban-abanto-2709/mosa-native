use std::borrow::Cow;
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::ffi::OsStr;
use std::fmt;
use std::mem;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::Duration;

use async_channel::Receiver;
use board::{Error, Move, Note};
use gpui_kit::*;

use crate::i18n::{explain, tr};

const RETRY: Duration = Duration::from_secs(1);
const LAST_RETRY: Duration = Duration::from_millis(if cfg!(test) { 1 } else { 200 });
const LAST_RETRIES: usize = 10;

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct File {
    pub folder: PathBuf,
    pub name: String,
}

impl File {
    pub fn follow(&mut self, before: &Path, after: &Path) {
        let path = moved_path(&self.folder.join(&self.name), before, after);
        let place = path
            .as_deref()
            .and_then(|path| path.parent().zip(path.file_name()));
        if let Some((folder, name)) = place {
            self.folder = folder.into();
            self.name = name.to_string_lossy().into_owned();
        }
    }
}

impl fmt::Display for File {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{}/{}", board::board_title(&self.folder), self.name)
    }
}

pub fn board_name(folder: &Path) -> Cow<'_, str> {
    folder
        .file_name()
        .map_or_else(|| folder.to_string_lossy(), OsStr::to_string_lossy)
}

type Moves = BTreeMap<String, Move>;

fn add_move(moves: &mut Moves, moved: Move) {
    let moved = match moves.get(&moved.name) {
        Some(earlier) => moved.after(earlier),
        None => moved,
    };
    moves.insert(moved.name.clone(), moved);
}

type Done = Box<dyn FnOnce(&mut Window, &mut App) + Send>;
type Work = Box<dyn FnOnce() -> Done + Send>;

#[derive(Default)]
struct Changes {
    moves: BTreeMap<PathBuf, Moves>,
    texts: BTreeMap<File, String>,
    work: Vec<Work>,
}

impl Changes {
    fn is_empty(&self) -> bool {
        self.moves.is_empty() && self.texts.is_empty() && self.work.is_empty()
    }
}

struct Job {
    root: Option<PathBuf>,
    moves: BTreeMap<PathBuf, Moves>,
    texts: Vec<(File, Option<Note>, String)>,
    work: Vec<Work>,
}

struct Outcome {
    moves: Vec<(PathBuf, Moves, Result<(), Error>)>,
    texts: Vec<(File, String, Result<Note, Error>)>,
    done: Vec<Done>,
    held: Vec<Work>,
}

impl Job {
    fn run(self) -> Outcome {
        let _lock = self.root.as_deref().map(board::lock);
        let place = |(folder, moves): (PathBuf, Moves)| {
            let list: Vec<_> = moves.values().cloned().collect();
            let result = if folder.is_dir() {
                board::save_moves(&folder, &list)
            } else {
                Ok(())
            };
            (folder, moves, result)
        };
        let save = |(file, before, text): (File, Option<Note>, String)| {
            let result = match before {
                Some(before) => board::save_note(&file.folder, &file.name, &before, &text),
                None => board::replace_note(&file.folder, &file.name, &text),
            };
            (file, text, result)
        };
        let moves: Vec<_> = self.moves.into_iter().map(place).collect();
        let texts: Vec<_> = self.texts.into_iter().map(save).collect();
        let failed = moves.iter().any(|(_, _, result)| result.is_err())
            || texts.iter().any(
                |(_, _, result)| matches!(result, Err(error) if !matches!(error, Error::Changed)),
            );
        let (work, held) = if failed {
            (Vec::new(), self.work)
        } else {
            (self.work, Vec::new())
        };
        Outcome {
            moves,
            texts,
            done: work.into_iter().map(|work| work()).collect(),
            held,
        }
    }
}

enum Stage {
    Ready(Job),
    Done(Outcome),
    Collected,
}

#[derive(Clone)]
struct Running(Arc<Mutex<Stage>>);

impl Running {
    fn new(job: Job) -> Self {
        Self(Arc::new(Mutex::new(Stage::Ready(job))))
    }

    fn run(&self) {
        let mut stage = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        *stage = match mem::replace(&mut *stage, Stage::Collected) {
            Stage::Ready(job) => Stage::Done(job.run()),
            stage => stage,
        };
    }

    fn outcome(self) -> Option<Outcome> {
        self.run();
        let mut stage = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        match mem::replace(&mut *stage, Stage::Collected) {
            Stage::Done(outcome) => Some(outcome),
            _ => None,
        }
    }
}

#[derive(Default)]
pub struct Saver {
    root: Option<PathBuf>,
    waiting: VecDeque<Changes>,
    notes: HashMap<File, Note>,
    saving: BTreeMap<File, String>,
    moving: HashSet<PathBuf>,
    working: bool,
    current: Option<Running>,
    changes: u64,
    conflicts: BTreeMap<File, String>,
    running: bool,
    closing: bool,
    problem: Option<SharedString>,
}

impl Saver {
    pub fn new(root: PathBuf) -> Self {
        Self {
            root: Some(root),
            ..Self::default()
        }
    }

    pub fn problem(&self) -> Option<SharedString> {
        self.problem.clone()
    }

    pub fn conflict(&self) -> Option<&File> {
        self.conflicts.keys().next()
    }

    pub fn keep_mine(&mut self, file: &File, window: &mut Window, cx: &mut Context<Self>) {
        self.changes += 1;
        if let Some(text) = self.conflicts.remove(file) {
            self.notes.remove(file);
            self.latest().texts.insert(file.clone(), text);
            self.start(window, cx);
            cx.notify();
        }
    }

    pub fn try_conflicts_again(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.conflicts.is_empty() {
            return;
        }
        self.changes += 1;
        let conflicts = mem::take(&mut self.conflicts);
        self.latest().texts.extend(conflicts);
        self.start(window, cx);
        cx.notify();
    }

    pub fn use_file(&mut self, file: File, note: Note, cx: &mut Context<Self>) {
        self.changes += 1;
        self.conflicts.remove(&file);
        self.notes.insert(file, note);
        cx.notify();
    }

    pub fn forget(&mut self, file: &File, cx: &mut Context<Self>) {
        self.changes += 1;
        self.conflicts.remove(file);
        self.notes.remove(file);
        cx.notify();
    }

    pub fn is_busy_with(&self, file: &File) -> bool {
        let mut waiting = self.waiting.iter();
        waiting.any(|changes| changes.texts.contains_key(file))
            || self.saving.contains_key(file)
            || self.conflicts.contains_key(file)
    }

    pub fn is_saved(&self, file: &File, text: &str) -> bool {
        !self.is_busy_with(file) && self.notes.get(file).map(Note::text) == Some(text)
    }

    pub fn latest_text(&self, file: &File) -> Option<&String> {
        let mut waiting = self.waiting.iter().rev();
        waiting
            .find_map(|changes| changes.texts.get(file))
            .or_else(|| self.saving.get(file))
            .or_else(|| self.conflicts.get(file))
    }

    pub fn settled(&self, folder: &Path) -> Option<u64> {
        let is_waiting = |changes: &Changes| {
            !changes.work.is_empty()
                || changes.moves.contains_key(folder)
                || !changes.texts.is_empty()
        };
        let busy = self.working
            || self.moving.contains(folder)
            || !self.saving.is_empty()
            || self.waiting.iter().any(is_waiting);
        (!busy).then_some(self.changes)
    }

    pub fn is_idle(&self) -> bool {
        !self.working
            && self.moving.is_empty()
            && self.saving.is_empty()
            && self.waiting.iter().all(Changes::is_empty)
    }

    pub fn opened(&mut self, file: File, note: Note) {
        self.notes.insert(file, note);
    }

    fn latest(&mut self) -> &mut Changes {
        let is_open = |changes: &Changes| changes.work.is_empty();
        if !self.waiting.back().is_some_and(is_open) {
            self.waiting.push_back(Changes::default());
        }
        let last = self.waiting.len() - 1;
        &mut self.waiting[last]
    }

    pub fn save_text(
        &mut self,
        file: &File,
        text: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.changes += 1;
        if let Some(conflict) = self.conflicts.get_mut(file) {
            *conflict = text;
            return;
        }
        let saved = self.notes.get(file).map(Note::text);
        if !self.is_busy_with(file) && saved == Some(&text) {
            return;
        }
        self.latest().texts.insert(file.clone(), text);
        self.start(window, cx);
    }

    pub fn save_move(
        &mut self,
        folder: &Path,
        moved: Move,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.changes += 1;
        let moves = self.latest().moves.entry(folder.into()).or_default();
        add_move(moves, moved);
        self.start(window, cx);
    }

    pub fn run<T: Send + 'static>(
        &mut self,
        work: impl FnOnce() -> T + Send + 'static,
        done: impl FnOnce(T, &mut Window, &mut App) + Send + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.changes += 1;
        let work: Work = Box::new(move || {
            let result = work();
            Box::new(move |window, cx| done(result, window, cx))
        });
        match self.waiting.back_mut() {
            Some(changes) => changes.work.push(work),
            None => self.waiting.push_back(Changes {
                work: vec![work],
                ..Default::default()
            }),
        }
        self.start(window, cx);
    }

    pub fn wait_for_work(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Receiver<()>> {
        let mut waiting = self.waiting.iter();
        let has_work = self.working || waiting.any(|changes| !changes.work.is_empty());
        if !has_work || self.problem.is_some() {
            return None;
        }
        let (sender, receiver) = async_channel::bounded(1);
        let done = move |(), _: &mut Window, _: &mut App| {
            let _ = sender.try_send(());
        };
        self.run(|| (), done, window, cx);
        Some(receiver)
    }

    pub fn has_conflict_in(&self, path: &Path) -> bool {
        let mut files = self.conflicts.keys();
        files.any(|file| file.folder.join(&file.name).starts_with(path))
    }

    pub fn moved(&mut self, before: &Path, after: &Path) {
        let follow = |mut file: File| {
            file.follow(before, after);
            file
        };
        self.notes = mem::take(&mut self.notes)
            .into_iter()
            .map(|(file, note)| (follow(file), note))
            .collect();
        let follow_texts = |texts: &mut BTreeMap<File, String>| {
            *texts = mem::take(texts)
                .into_iter()
                .map(|(file, text)| (follow(file), text))
                .collect();
        };
        follow_texts(&mut self.conflicts);
        let (from, to) = (board_name(before), board_name(after));
        for changes in &mut self.waiting {
            follow_texts(&mut changes.texts);
            let moves = before.parent().and_then(|it| changes.moves.get_mut(it));
            if let Some(moves) = moves
                && let Some(mut moved) = moves.remove(&*from)
                && before.parent() == after.parent()
            {
                moved.name = to.to_string();
                moves.insert(to.to_string(), moved);
            }
            changes.moves = mem::take(&mut changes.moves)
                .into_iter()
                .map(|(folder, moves)| {
                    let folder = moved_path(&folder, before, after).unwrap_or(folder);
                    (folder, moves)
                })
                .collect();
        }
    }

    fn start(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if mem::replace(&mut self.running, true) {
            return;
        }
        cx.spawn_in(window, async move |this, cx| {
            while let Ok(running) = this.update(cx, |this, _| this.begin()) {
                cx.background_spawn(async move { running.run() }).await;
                let done = this.update(cx, |this, _| this.end());
                let _ = cx.update(|window, cx| {
                    for done in done.into_iter().flatten() {
                        done(window, cx);
                    }
                });
                let failed = this
                    .update_in(cx, |this, window, cx| this.finish(window, cx))
                    .unwrap_or(false);
                if failed {
                    cx.background_executor().timer(RETRY).await;
                } else if !this.read_with(cx, |this, _| this.running).unwrap_or(false) {
                    break;
                }
            }
        })
        .detach();
    }

    pub fn save_now(this: &Entity<Self>, window: &mut Window, cx: &mut App) {
        let mut retries = 0;
        while this.read(cx).has_pending() || this.read(cx).conflict().is_some() {
            let done = this.update(cx, |this, _| {
                this.problem = None;
                let pending = this.has_pending();
                let done = if pending { this.end() } else { Vec::new() };
                this.keep_both();
                done
            });
            for done in done {
                done(window, cx);
            }
            if this.read(cx).problem.is_some() {
                if retries == LAST_RETRIES {
                    return;
                }
                retries += 1;
                thread::sleep(LAST_RETRY);
            }
        }
    }

    fn keep_both(&mut self) {
        let root = self.root.as_deref().filter(|_| !self.conflicts.is_empty());
        let _lock = root.map(board::lock);
        for (file, text) in mem::take(&mut self.conflicts) {
            if let Err(error) = board::keep_my_version(&file.folder, &file.name, &text) {
                self.problem = Some(format!("{file}: {}", explain(&error)).into());
                self.conflicts.insert(file, text);
            }
        }
    }

    fn has_pending(&self) -> bool {
        self.current.is_some() || !self.waiting.is_empty()
    }

    fn begin(&mut self) -> Running {
        let running = Running::new(self.take());
        self.current = Some(running.clone());
        running
    }

    fn end(&mut self) -> Vec<Done> {
        let running = self.current.take().unwrap_or_else(|| self.begin());
        self.current = None;
        let outcome = running.outcome();
        outcome.map_or_else(Vec::new, |outcome| self.collect(outcome))
    }

    pub fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        self.closing = self.running;
        let asks = self.unsaved().is_some();
        if asks {
            self.ask_to_close(window, cx);
        }
        !self.running && !asks
    }

    fn unsaved(&self) -> Option<SharedString> {
        let conflict = || {
            let file = self.conflict()?;
            Some(tr!("save-changed-outside", note = file.to_string()))
        };
        self.problem().or_else(conflict)
    }

    fn take(&mut self) -> Job {
        let waiting = self.waiting.pop_front().unwrap_or_default();
        self.saving = waiting.texts.clone();
        self.moving = waiting.moves.keys().cloned().collect();
        self.working = !waiting.work.is_empty();
        let texts = waiting.texts.into_iter().map(|(file, text)| {
            let before = self.notes.get(&file).cloned();
            (file, before, text)
        });
        Job {
            root: self.root.clone(),
            moves: waiting.moves,
            texts: texts.collect(),
            work: waiting.work,
        }
    }

    fn collect(&mut self, outcome: Outcome) -> Vec<Done> {
        self.problem = None;
        self.saving.clear();
        self.moving.clear();
        self.working = false;
        let mut again = Changes {
            work: outcome.held,
            ..Default::default()
        };
        for (folder, moves, result) in outcome.moves {
            if let Err(error) = result {
                self.problem =
                    Some(format!("{}: {}", board::board_title(&folder), explain(&error)).into());
                again.moves.insert(folder, moves);
            }
        }
        for (file, text, result) in outcome.texts {
            match result {
                Ok(note) => {
                    self.notes.insert(file, note);
                }
                Err(Error::Changed) => {
                    let waiting = self.waiting.iter_mut();
                    let newer = waiting.filter_map(|changes| changes.texts.remove(&file));
                    let text = newer.last().unwrap_or(text);
                    self.conflicts.insert(file, text);
                }
                Err(error) => {
                    self.problem = Some(format!("{file}: {}", explain(&error)).into());
                    again.texts.insert(file, text);
                }
            }
        }
        if !again.is_empty() {
            self.waiting.push_front(again);
        }
        outcome.done
    }

    fn finish(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        self.running = !self.waiting.is_empty();
        if self.closing {
            if self.unsaved().is_some() {
                self.ask_to_close(window, cx);
            } else if !self.running {
                window.remove_window();
            }
        }
        cx.notify();
        self.problem.is_some()
    }

    fn ask_to_close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.closing = false;
        let answer = window.prompt(
            PromptLevel::Warning,
            tr!("save-unsaved").as_ref(),
            self.unsaved().as_ref().map(SharedString::as_ref),
            &[
                tr!("save-keep-open").as_ref(),
                tr!("save-close-without-saving").as_ref(),
            ],
            cx,
        );
        cx.spawn_in(window, async move |_, cx| {
            if answer.await == Ok(1) {
                let _ = cx.update(|window, _| window.remove_window());
            }
        })
        .detach();
    }
}

pub fn moved_path(path: &Path, before: &Path, after: &Path) -> Option<PathBuf> {
    let inside = path.strip_prefix(before).ok()?;
    Some(after.components().chain(inside.components()).collect())
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::prelude::v1::test;

    use tempfile::TempDir;

    use super::*;

    struct Empty;

    impl Render for Empty {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div()
        }
    }

    fn open(cx: &mut TestAppContext) -> (TempDir, Entity<Saver>, &mut VisualTestContext) {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("Note.md"), "").unwrap();
        let (_, cx) = cx.add_window_view(|_, _| Empty);
        let saver = cx.new(|_| Saver::default());
        (dir, saver, cx)
    }

    fn file(folder: &Path) -> File {
        File {
            folder: folder.into(),
            name: "Note.md".into(),
        }
    }

    fn save(dir: &TempDir, saver: &Entity<Saver>, x: i64, cx: &mut VisualTestContext) {
        let name = "Note.md".into();
        saver.update_in(cx, |saver, window, cx| {
            let moved = Move {
                name,
                x,
                ..Default::default()
            };
            saver.save_move(dir.path(), moved, window, cx);
        });
    }

    fn saved(dir: &TempDir) -> Option<(f64, f64)> {
        board::read(dir.path()).unwrap()[0].position
    }

    #[gpui_kit::test]
    fn the_last_move_wins_and_closing_waits_for_it(cx: &mut TestAppContext) {
        let (dir, saver, cx) = open(cx);
        for x in 1..=5 {
            save(&dir, &saver, x, cx);
        }
        assert!(!saver.update_in(cx, |saver, window, cx| saver.close(window, cx)));

        cx.run_until_parked();

        assert_eq!(saved(&dir), Some((5.0, 0.0)));
        assert!(cx.windows().is_empty());
    }

    #[gpui_kit::test]
    fn a_move_keeps_the_size_that_waits(cx: &mut TestAppContext) {
        let (dir, saver, cx) = open(cx);
        let layout = dir.path().join("board.json");
        fs::write(&layout, "{").unwrap();
        let resized = Move {
            name: "Note.md".into(),
            width: Some(200),
            height: Some(board::Height::Fixed(90)),
            ..Default::default()
        };
        saver.update_in(cx, |saver, window, cx| {
            saver.save_move(dir.path(), resized, window, cx);
        });
        save(&dir, &saver, 7, cx);
        let job = saver.update(cx, |saver, _| saver.take());
        save(&dir, &saver, 8, cx);
        saver.update(cx, |saver, _| saver.collect(job.run()));
        fs::write(&layout, "{}").unwrap();
        cx.run_until_parked();

        let card = &board::read(dir.path()).unwrap()[0];
        assert_eq!(card.position, Some((8.0, 0.0)));
        assert_eq!((card.width, card.height), (Some(200.0), Some(90.0)));
    }

    fn type_text(dir: &TempDir, saver: &Entity<Saver>, text: &str, cx: &mut VisualTestContext) {
        saver.update_in(cx, |saver, window, cx| {
            saver.save_text(&file(dir.path()), text.into(), window, cx);
        });
    }

    fn open_note(dir: &TempDir, saver: &Entity<Saver>, cx: &mut VisualTestContext) {
        let note = board::read_note(dir.path(), "Note.md").unwrap();
        saver.update(cx, |saver, _| saver.opened(file(dir.path()), note));
    }

    fn written(dir: &TempDir) -> String {
        fs::read_to_string(dir.path().join("Note.md")).unwrap()
    }

    #[gpui_kit::test]
    fn the_last_text_wins_and_closing_waits_for_it(cx: &mut TestAppContext) {
        let (dir, saver, cx) = open(cx);
        open_note(&dir, &saver, cx);
        for text in ["o", "on", "one"] {
            type_text(&dir, &saver, text, cx);
        }
        cx.run_until_parked();
        assert_eq!(written(&dir), "one");

        type_text(&dir, &saver, "one two", cx);
        save(&dir, &saver, 3, cx);
        assert!(!saver.update_in(cx, |saver, window, cx| saver.close(window, cx)));
        cx.run_until_parked();

        assert_eq!(written(&dir), "one two");
        assert_eq!(saved(&dir), Some((3.0, 0.0)));
        assert!(cx.windows().is_empty());
    }

    #[gpui_kit::test]
    fn a_conflict_keeps_both_versions(cx: &mut TestAppContext) {
        let (dir, saver, cx) = open(cx);
        open_note(&dir, &saver, cx);
        fs::write(dir.path().join("Note.md"), "theirs").unwrap();
        type_text(&dir, &saver, "mine", cx);
        save(&dir, &saver, 7, cx);
        cx.run_until_parked();
        type_text(&dir, &saver, "mine, longer", cx);
        cx.run_until_parked();

        assert_eq!(written(&dir), "theirs");
        assert_eq!(saved(&dir), Some((7.0, 0.0)));
        saver.read_with(cx, |saver, _| {
            assert_eq!(saver.conflicts[&file(dir.path())], "mine, longer");
        });
        assert!(!saver.update_in(cx, |saver, window, cx| saver.close(window, cx)));
        cx.simulate_prompt_answer("Close without saving");
        cx.run_until_parked();
        assert!(cx.windows().is_empty());
    }

    #[gpui_kit::test]
    fn a_failed_save_is_reported_and_tried_again(cx: &mut TestAppContext) {
        let (dir, saver, cx) = open(cx);
        let layout = dir.path().join("board.json");
        fs::write(&layout, "{ \"cards\": [").unwrap();
        save(&dir, &saver, 7, cx);
        cx.run_until_parked();
        assert!(saver.read_with(cx, |saver, _| saver.problem().is_some()));

        assert!(!saver.update_in(cx, |saver, window, cx| saver.close(window, cx)));
        cx.run_until_parked();
        cx.simulate_prompt_answer("Keep open");
        cx.run_until_parked();
        assert_eq!(cx.windows().len(), 1);

        fs::write(&layout, "{}").unwrap();
        cx.executor().advance_clock(RETRY);
        cx.run_until_parked();

        assert_eq!(saved(&dir), Some((7.0, 0.0)));
        assert!(saver.read_with(cx, |saver, _| saver.problem().is_none()));
        assert!(saver.update_in(cx, |saver, window, cx| saver.close(window, cx)));
    }

    #[gpui_kit::test]
    fn boards_are_saved_apart_and_closing_waits_for_all(cx: &mut TestAppContext) {
        let (dir, saver, cx) = open(cx);
        let other = tempfile::tempdir().unwrap();
        fs::write(other.path().join("Note.md"), "").unwrap();
        let broken = tempfile::tempdir().unwrap();
        fs::write(broken.path().join("board.json"), "{").unwrap();
        for (dir, text, x) in [(&dir, "one", 1), (&other, "two", 2)] {
            open_note(dir, &saver, cx);
            type_text(dir, &saver, text, cx);
            save(dir, &saver, x, cx);
        }
        save(&broken, &saver, 3, cx);
        assert!(!saver.update_in(cx, |saver, window, cx| saver.close(window, cx)));
        cx.run_until_parked();

        assert_eq!(
            (written(&dir), saved(&dir)),
            ("one".into(), Some((1.0, 0.0)))
        );
        assert_eq!(
            (written(&other), saved(&other)),
            ("two".into(), Some((2.0, 0.0)))
        );
        assert_eq!(cx.windows().len(), 1);
        cx.simulate_prompt_answer("Close without saving");
        cx.run_until_parked();
        assert!(cx.windows().is_empty());
    }

    #[gpui_kit::test]
    fn a_folder_that_is_gone_does_not_stop_the_other_saves(cx: &mut TestAppContext) {
        let (dir, saver, cx) = open(cx);
        let gone = tempfile::tempdir().unwrap();
        fs::write(gone.path().join("Note.md"), "").unwrap();
        open_note(&gone, &saver, cx);
        let folder = gone.path().to_path_buf();
        fs::remove_dir_all(&folder).unwrap();
        save(&gone, &saver, 1, cx);
        type_text(&gone, &saver, "typed", cx);
        save(&dir, &saver, 2, cx);
        cx.run_until_parked();
        assert_eq!(saved(&dir), Some((2.0, 0.0)));
        assert!(saver.read_with(cx, |saver, _| saver.problem().is_none()));

        saver.update_in(cx, |saver, window, cx| {
            saver.keep_mine(&file(&folder), window, cx);
        });
        cx.run_until_parked();
        assert_eq!(written(&gone), "typed");
    }

    fn rename(dir: &TempDir, saver: &Entity<Saver>, cx: &mut VisualTestContext) {
        let (folder, weak) = (dir.path().to_path_buf(), saver.downgrade());
        saver.update_in(cx, |saver, window, cx| {
            let inside = folder.clone();
            saver.run(
                move || board::rename_card(&inside, &[], "Menu", "Food"),
                move |name, _, cx| {
                    let name = name.unwrap().name;
                    let _ = weak.update(cx, |saver, _| {
                        saver.moved(&folder.join("Menu"), &folder.join(name))
                    });
                },
                window,
                cx,
            );
        });
    }

    #[gpui_kit::test]
    fn a_change_waits_for_the_saves_before_it_and_the_later_ones_follow(cx: &mut TestAppContext) {
        let (dir, saver, cx) = open(cx);
        let menu = dir.path().join("Menu");
        fs::create_dir(&menu).unwrap();
        fs::write(menu.join("Note.md"), "").unwrap();
        let type_inside = |text: &str, cx: &mut VisualTestContext| {
            saver.update_in(cx, |saver, window, cx| {
                saver.save_text(&file(&menu), text.into(), window, cx);
            });
        };
        let move_menu = |x: i64, cx: &mut VisualTestContext| {
            let name = "Menu".into();
            saver.update_in(cx, |saver, window, cx| {
                let moved = Move {
                    name,
                    x,
                    ..Default::default()
                };
                saver.save_move(dir.path(), moved, window, cx);
            });
        };
        type_inside("first", cx);
        move_menu(1, cx);
        rename(&dir, &saver, cx);
        assert!(saver.read_with(cx, |saver, _| saver.settled(dir.path()).is_none()));
        let job = saver.update(cx, |saver, _| saver.take());
        let outcome = job.run();
        type_inside("second", cx);
        move_menu(2, cx);
        let done = saver.update(cx, |saver, _| saver.collect(outcome));
        cx.update(|window, cx| done.into_iter().for_each(|done| done(window, cx)));
        cx.run_until_parked();

        let text = fs::read_to_string(dir.path().join("Food/Note.md")).unwrap();
        assert_eq!(text, "second");
        assert!(!menu.exists());
        let cards = board::read(dir.path()).unwrap();
        assert_eq!(
            (&*cards[0].name, cards[0].position),
            ("Food", Some((2.0, 0.0)))
        );
        assert!(saver.read_with(cx, |saver, _| saver.settled(dir.path()).is_some()));
    }

    #[gpui_kit::test]
    fn a_move_after_a_change_is_saved_after_it(cx: &mut TestAppContext) {
        let (dir, saver, cx) = open(cx);
        let folder = dir.path().to_path_buf();
        save(&dir, &saver, 1, cx);
        saver.update_in(cx, |saver, window, cx| {
            let work = move || board::read(&folder).unwrap()[0].position;
            let done = |seen, _: &mut Window, _: &mut App| assert_eq!(seen, Some((1.0, 0.0)));
            saver.run(work, done, window, cx);
        });
        save(&dir, &saver, 2, cx);
        cx.run_until_parked();
        assert_eq!(saved(&dir), Some((2.0, 0.0)));
    }

    #[gpui_kit::test]
    fn a_change_is_held_while_a_save_fails(cx: &mut TestAppContext) {
        let (dir, saver, cx) = open(cx);
        fs::create_dir(dir.path().join("Menu")).unwrap();
        let layout = dir.path().join("board.json");
        fs::write(&layout, "{").unwrap();
        save(&dir, &saver, 7, cx);
        rename(&dir, &saver, cx);
        cx.run_until_parked();
        assert!(dir.path().join("Menu").exists());

        fs::write(&layout, "{}").unwrap();
        cx.executor().advance_clock(RETRY);
        cx.run_until_parked();
        assert!(dir.path().join("Food").exists());
        assert_eq!(saved(&dir), Some((7.0, 0.0)));
    }

    fn save_now(saver: &Entity<Saver>, cx: &mut VisualTestContext) {
        cx.update(|window, cx| Saver::save_now(saver, window, cx));
    }

    #[gpui_kit::test]
    fn saving_now_takes_what_waits_and_what_is_being_saved(cx: &mut TestAppContext) {
        let (dir, saver, cx) = open(cx);
        for has_run in [false, true] {
            fs::write(dir.path().join("Note.md"), "").unwrap();
            open_note(&dir, &saver, cx);
            type_text(&dir, &saver, "one", cx);
            let running = saver.update(cx, |saver, _| saver.begin());
            if has_run {
                running.run();
            }
            type_text(&dir, &saver, "one two", cx);
            save(&dir, &saver, 3, cx);
            save_now(&saver, cx);

            assert_eq!(written(&dir), "one two");
            assert_eq!(saved(&dir), Some((3.0, 0.0)));
            saver.read_with(cx, |saver, _| {
                assert!(!saver.has_pending() && saver.unsaved().is_none());
            });
            cx.run_until_parked();
            assert_eq!(written(&dir), "one two");
        }
    }

    #[gpui_kit::test]
    fn saving_now_follows_a_board_that_is_being_renamed(cx: &mut TestAppContext) {
        let (dir, saver, cx) = open(cx);
        let menu = dir.path().join("Menu");
        fs::create_dir(&menu).unwrap();
        fs::write(menu.join("Note.md"), "").unwrap();
        rename(&dir, &saver, cx);
        saver.update(cx, |saver, _| saver.begin());
        saver.update_in(cx, |saver, window, cx| {
            saver.save_text(&file(&menu), "typed".into(), window, cx);
        });
        save_now(&saver, cx);
        let text = fs::read_to_string(dir.path().join("Food/Note.md")).unwrap();
        assert_eq!(text, "typed");
        assert!(!menu.exists());
    }

    #[gpui_kit::test]
    fn saving_now_gives_up_on_what_fails_and_saves_the_rest(cx: &mut TestAppContext) {
        let (dir, saver, cx) = open(cx);
        fs::write(dir.path().join("board.json"), "{").unwrap();
        open_note(&dir, &saver, cx);
        save(&dir, &saver, 7, cx);
        type_text(&dir, &saver, "typed", cx);
        save_now(&saver, cx);
        assert_eq!(written(&dir), "typed");
        assert!(saver.read_with(cx, |saver, _| saver.problem().is_some()));
    }

    #[gpui_kit::test]
    fn saving_now_keeps_both_versions_of_a_conflict(cx: &mut TestAppContext) {
        let (dir, saver, cx) = open(cx);
        fs::write(dir.path().join("board.json"), "{").unwrap();
        open_note(&dir, &saver, cx);
        fs::write(dir.path().join("Note.md"), "theirs").unwrap();
        type_text(&dir, &saver, "mine", cx);
        save(&dir, &saver, 7, cx);
        save_now(&saver, cx);
        save_now(&saver, cx);

        assert_eq!(written(&dir), "theirs");
        let copy = |name| fs::read_to_string(dir.path().join(name));
        assert_eq!(copy("Note (my version).md").unwrap(), "mine");
        assert!(copy("Note (my version) 2.md").is_err());
    }
}

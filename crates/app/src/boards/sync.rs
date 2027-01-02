use std::mem;
use std::path::PathBuf;
use std::time::Duration;

use board::{Contents, Error, Settled};
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::watcher::{self, Change};
use super::{Boards, PAUSE, READ_AGAIN, describe_left, is_missing};

use crate::i18n::tr;

const EXTRA_READS: usize = 5;

#[derive(Default)]
pub(super) struct Settling {
    is_checking: bool,
    is_queued: bool,
    pub(super) again: bool,
    pub(super) looks: bool,
    has_failed: bool,
}

impl Boards {
    fn settle(
        &mut self,
        looks: bool,
        after: Duration,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.settling.looks |= looks;
        self.settling.again = true;
        if mem::replace(&mut self.settling.is_checking, true) {
            return;
        }
        cx.spawn_in(window, async move |this, cx| {
            let mut after = after;
            loop {
                cx.background_executor().timer(after).await;
                after = PAUSE;
                let root = this.update(cx, |this, _| {
                    this.settling.again = false;
                    this.root.clone()
                });
                let Ok(root) = root else {
                    return;
                };
                let check = cx.background_spawn(async move { board::is_settled(&root) });
                let is_settled = check.await;
                let goes_on = this.update_in(cx, |this, window, cx| {
                    if !is_settled {
                        this.queue_settle(window, cx);
                    }
                    let waits = this.settling.is_queued && this.saver.read(cx).problem().is_none();
                    if !waits && mem::take(&mut this.settling.looks) {
                        this.look(Duration::ZERO, window, cx);
                    }
                    this.settling.is_checking = this.settling.again;
                    this.settling.again
                });
                if !goes_on.unwrap_or(false) {
                    return;
                }
            }
        })
        .detach();
    }

    fn queue_settle(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if mem::replace(&mut self.settling.is_queued, true) {
            return;
        }
        let (root, this) = (self.root.clone(), cx.weak_entity());
        let work = move || board::settle(&root);
        let done = move |settled: Result<Settled, Error>, window: &mut Window, cx: &mut App| {
            let _ = this.update(cx, |this, cx| {
                this.settling.is_queued = false;
                this.settling.looks = false;
                this.settling.has_failed = settled.is_err();
                match settled {
                    Ok(Settled { moved, left }) => {
                        this.follow_moved(&moved, window, cx);
                        if let Some(problem) = describe_left(&left) {
                            this.warn(problem, cx);
                        }
                        if let Some(trash) = &this.trash {
                            trash.update(cx, |trash, cx| trash.read(cx));
                        }
                    }
                    Err(Error::Changed) => this.settle(true, PAUSE, window, cx),
                    Err(error) => eprintln!("Could not follow the boards: {error:?}"),
                }
                this.look(Duration::ZERO, window, cx);
                cx.notify();
            });
        };
        self.saver
            .update(cx, |saver, cx| saver.run(work, done, window, cx));
    }

    pub(super) fn read_copies(&self, cx: &mut Context<Self>) {
        self.copies.update(cx, |copies, cx| copies.read(cx));
    }

    pub fn watch(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (sender, changes) = async_channel::unbounded();
        let root = self.root.clone();
        let starting = cx.background_spawn(async move { watcher::start(root, sender) });
        self.watching = Some(cx.spawn_in(window, async move |this, cx| {
            let started = starting.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.unwatched = started
                    .as_ref()
                    .err()
                    .map(|error| tr!("board-unwatched", error = error.to_string()));
                this.settle(true, Duration::ZERO, window, cx);
                this.tags.update(cx, |tags, cx| tags.read(cx));
                this.read_copies(cx);
            });
            while let Ok(change) = changes.recv().await {
                let _ = this.update_in(cx, |this, window, cx| {
                    this.tags.update(cx, |tags, cx| tags.read(cx));
                    this.read_copies(cx);
                    if let Some(search) = &this.search {
                        search.update(cx, |search, cx| search.read(cx));
                    }
                    this.read_panel(cx);
                    if change == Change::Root {
                        this.watch(window, cx);
                    } else {
                        let looks = this.shows_other_boards(cx)
                            || change.concerns(&this.visit(this.level(), cx).folder);
                        this.settle(looks, PAUSE, window, cx);
                    }
                });
            }
        }));
    }

    pub(super) fn look(&mut self, after: Duration, window: &mut Window, cx: &mut Context<Self>) {
        self.look_after = Some(self.look_after.map_or(after, |wait| wait.min(after)));
        if mem::replace(&mut self.is_looking, true) {
            return;
        }
        cx.spawn_in(window, async move |this, cx| {
            while let Ok(Some(wait)) = this.read_with(cx, |this, _| this.look_after) {
                cx.background_executor().timer(wait).await;
                let Ok((visit, reading)) = this.update(cx, |this, cx| {
                    this.look_after = None;
                    let visit = this.visit(this.level(), cx);
                    let reading = read_patiently(this.root.clone(), this.path.clone(), cx);
                    (visit, reading)
                }) else {
                    return;
                };
                let contents = reading.await;
                let mut may_have_moved = false;
                if contents.as_ref().is_err_and(is_missing)
                    && let Ok(root) = this.read_with(cx, |this, _| this.root.clone())
                {
                    let check = cx.background_spawn(async move { board::is_settled(&root) });
                    may_have_moved = !check.await;
                }
                let _ = this.update_in(cx, |this, window, cx| {
                    if may_have_moved && !this.settling.has_failed {
                        this.queue_settle(window, cx);
                    } else if this.path == visit.level.path {
                        this.arrive(visit, contents, window, cx);
                    }
                    this.is_looking = this.look_after.is_some();
                });
            }
        })
        .detach();
    }
}

pub fn read_patiently(root: PathBuf, path: Vec<String>, cx: &App) -> Task<Result<Contents, Error>> {
    let executor = cx.background_executor().clone();
    cx.background_spawn(async move {
        for _ in 0..EXTRA_READS {
            match board::open(&root, &path) {
                Err(error) if !is_missing(&error) => executor.timer(READ_AGAIN).await,
                result => return result,
            }
        }
        board::open(&root, &path)
    })
}

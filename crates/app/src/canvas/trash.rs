use std::collections::HashSet;
use std::mem;
use std::path::{Path, PathBuf};

use board::{Card, Column, ColumnChange, Contents, Error, LineChange, Removed, Restored};
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::card::Placed;
use super::history::{Changes, Doomed, Gone, Step, Way};
use super::naming::board_names;
use super::{Canvas, Released, TrashedCard};
use crate::boards::{describe_left, is_missing};
use crate::i18n::tr;

struct Trashing {
    pub(super) loosened: Result<(), Error>,
    pub(super) cards: Vec<(String, Result<Removed, Error>)>,
    pub(super) columns: Vec<ColumnChange>,
    pub(super) left: Vec<Column>,
}

struct Restoring {
    pub(super) cards: Vec<(Gone, Result<Restored, Error>)>,
    pub(super) changes: Changes,
    pub(super) result: Result<(), Error>,
    pub(super) contents: Result<Contents, Error>,
}

impl Canvas {
    pub(super) fn trash_selected(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.drop_drag(window, cx);
        let columns: Vec<_> = self.selected_columns.iter().cloned().collect();
        let inside = self.chosen_columns().flat_map(|column| &column.cards);
        let inside: HashSet<_> = inside.collect();
        let is_chosen = |card: &&Placed| {
            let is_chosen = self.selected.contains(&card.name) || inside.contains(&card.name);
            is_chosen && !card.is_renaming
        };
        let chosen = self.cards.iter().filter(is_chosen);
        let cards: Vec<_> = chosen.map(|card| card.name.clone()).collect();
        if cards.is_empty() && columns.is_empty() {
            self.delete_lines(window, cx);
        } else if !self.has_conflict(&cards, cx) {
            let doomed = Doomed {
                cards,
                columns,
                lines: self.selected_lines.iter().cloned().collect(),
            };
            self.trash(doomed, None, window, cx);
        }
        cx.notify();
    }

    pub(super) fn has_conflict(&mut self, names: &[String], cx: &mut Context<Self>) -> bool {
        let files = names.iter().map(|name| self.folder.join(name)).collect();
        self.has_conflict_in(files, cx)
    }

    pub(super) fn has_conflict_in(&mut self, files: Vec<PathBuf>, cx: &mut Context<Self>) -> bool {
        let saver = self.saver.read(cx);
        let mut files = files.into_iter();
        let has_conflict = files.any(|file| saver.has_conflict_in(&file));
        if has_conflict {
            self.warn(tr!("warn-choose-version"), cx);
        }
        has_conflict
    }

    pub(super) fn trash(
        &mut self,
        doomed: Doomed,
        way: Option<Way>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let lines = self.let_go(&doomed);
        let (names, ids) = (doomed.cards, doomed.columns);
        for LineChange { from, to } in &lines {
            self.show_line(from.as_ref(), to.as_ref());
        }
        self.forget_columns(&ids);
        let mut cards = Vec::new();
        for name in &names {
            self.selected.remove(name);
            self.players.forget(name);
            let index = self.index_of(name);
            self.forget_card(name);
            cards.push(index.map(|index| self.cards.remove(index)));
        }
        let (root, folder, this) = (self.root.clone(), self.folder.clone(), cx.weak_entity());
        let path = self.path();
        let changes = lines.clone();
        let mut board = root.clone();
        board.extend(&path);
        let work = move || {
            let loosened = board::change(&board, &[], &[], &changes);
            let leaving = names.clone();
            let trash = |name: String| {
                let removed = board::trash(&root, &path, &name, &leaving);
                (name, removed)
            };
            let cards = names.into_iter().map(trash).collect();
            let (columns, left) = delete_columns(&root, &path, ids);
            Trashing {
                loosened,
                cards,
                columns,
                left,
            }
        };
        let done = move |trashed: Trashing, window: &mut Window, cx: &mut App| {
            let _ = this.update(cx, |this, cx| {
                let mut lines = lines;
                if let Err(error) = trashed.loosened {
                    this.refuse_lines(&lines);
                    lines.clear();
                    this.warn(tr!("warn-cant-lines", error = error.to_string()), cx);
                }
                let mut kept = Vec::new();
                let mut gone = Vec::new();
                for ((name, removed), card) in trashed.cards.into_iter().zip(cards) {
                    match removed {
                        Ok(removed) => {
                            if let Some(problem) = describe_left(&removed.left) {
                                this.warn(problem, cx);
                            }
                            let file = folder.join(&name);
                            this.clip.update(cx, |clip, cx| clip.forget(&file, cx));
                            cx.emit(TrashedCard(file));
                            let board = card.as_ref().filter(|card| card.is_board());
                            let title = board.map_or(&name, |board| &board.text).clone();
                            gone.push(Gone {
                                name,
                                title,
                                removed,
                            });
                        }
                        Err(error) => {
                            this.cards.extend(card);
                            kept.push(name);
                            this.warn(tr!("warn-cant-trash", error = error.to_string()), cx);
                        }
                    }
                }
                if kept.is_empty() && !trashed.left.is_empty() {
                    let problem = tr!("warn-column-stays");
                    this.warn(problem, cx);
                }
                this.take_back(&trashed.left, &kept);
                let back = Changes {
                    columns: trashed.columns,
                    lines,
                    ..Changes::default()
                };
                let has_step = !gone.is_empty() || !back.is_empty();
                let step = has_step.then(|| Step::Restore(gone, back.back()));
                this.finish(way, step, window, cx);
            });
        };
        self.history.start();
        self.saver
            .update(cx, |saver, cx| saver.run(work, done, window, cx));
    }

    pub(super) fn bring_back(
        &mut self,
        gone: Vec<Gone>,
        mut changes: Changes,
        way: Way,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (root, folder, this) = (self.root.clone(), self.folder.clone(), cx.weak_entity());
        let path = self.path();
        let work = move || {
            let restore = |gone: Gone| {
                let restored = board::undo_trash(&root, &gone.removed);
                (gone, restored)
            };
            let mut result = Ok(());
            changes.columns.retain(|column| {
                let one = board::change(&folder, &[], std::slice::from_ref(column), &[]);
                let is_done = one.is_ok();
                result = mem::replace(&mut result, Ok(())).and(one);
                is_done
            });
            let cards: Vec<_> = gone.into_iter().rev().map(restore).collect();
            for (Gone { name, .. }, restored) in &cards {
                if let Ok(Restored { name: new_name, .. }) = restored {
                    let lines = changes.lines.iter_mut();
                    lines.for_each(|line| line.rename(name, new_name));
                }
            }
            if board::change(&folder, &[], &[], &changes.lines).is_err() {
                changes.lines.retain(|line| {
                    let one = board::change(&folder, &[], &[], std::slice::from_ref(line));
                    let is_done = one.is_ok();
                    result = mem::replace(&mut result, Ok(())).and(one);
                    is_done
                });
            }
            Restoring {
                cards,
                changes,
                result,
                contents: board::open(&root, &path),
            }
        };
        let done = move |restored: Restoring, window: &mut Window, cx: &mut App| {
            let _ = this.update(cx, |this, cx| {
                let Changes { columns, lines, .. } = restored.changes;
                if this.drag.is_some() || this.is_occupied() {
                    this.drop_drag(window, cx);
                    this.stop_editing(window, cx);
                }
                let mut names = Vec::new();
                let boards = board_names(&restored.contents);
                for (Gone { name, title, .. }, restored) in restored.cards.into_iter().rev() {
                    match restored {
                        Ok(restored) => {
                            let new_name = restored.name;
                            if new_name != name {
                                this.history.renamed(way, &this.path(), &name, &new_name);
                                if !boards.contains(&new_name) {
                                    this.warn(
                                        tr!("warn-renamed", name = name, new = new_name.as_str()),
                                        cx,
                                    );
                                }
                            }
                            if let Some(problem) = describe_left(&restored.left) {
                                this.warn(problem, cx);
                            }
                            names.push(new_name);
                        }
                        Err(error) => {
                            let problem = if is_missing(&error) {
                                tr!("warn-not-in-trash", card = title)
                            } else {
                                tr!("warn-cant-restore", card = title, error = error.to_string())
                            };
                            this.warn(problem, cx);
                        }
                    }
                }
                let columns: Vec<_> = columns.iter().map(|it| it.id().to_string()).collect();
                match restored.contents {
                    Ok(Contents {
                        cards,
                        columns: all,
                        ..
                    }) => {
                        this.show_again(cards, &names);
                        let mut all = all;
                        all.retain(|column| {
                            columns.contains(&column.id) || this.column(&column.id).is_some()
                        });
                        this.take_back(&all, &names);
                    }
                    Err(error) => this.warn(tr!("warn-unread", error = error.to_string()), cx),
                }
                for LineChange { from, to } in &lines {
                    this.show_line(from.as_ref(), to.as_ref());
                }
                if let Err(error) = restored.result {
                    this.warn(
                        tr!("warn-cant-restore-column", error = error.to_string()),
                        cx,
                    );
                }
                let deleted = lines.iter().filter(|line| line.from.is_none());
                let deleted: Vec<_> = deleted.map(|line| line.id().to_string()).collect();
                let has_step = !(names.is_empty() && columns.is_empty() && deleted.is_empty());
                let step = has_step.then_some(Step::Trash(Doomed {
                    cards: names,
                    columns,
                    lines: deleted,
                }));
                cx.emit(Released);
                this.finish(Some(way), step, window, cx);
            });
        };
        self.history.start();
        self.saver
            .update(cx, |saver, cx| saver.run(work, done, window, cx));
    }

    pub(super) fn show_again(&mut self, cards: Vec<Card>, names: &[String]) {
        for (index, card) in cards.into_iter().enumerate() {
            if names.contains(&card.name) {
                let index = index.min(self.cards.len());
                self.cards.insert(index, Placed::new(card));
            }
        }
    }
}

fn delete_columns(
    root: &Path,
    path: &[String],
    ids: Vec<String>,
) -> (Vec<ColumnChange>, Vec<Column>) {
    let mut folder = root.to_path_buf();
    folder.extend(path);
    let columns = board::open(root, path).map(|contents| contents.columns);
    let columns = columns.unwrap_or_default().into_iter();
    let (mut gone, mut left) = (Vec::new(), Vec::new());
    for column in columns.filter(|column| ids.contains(&column.id)) {
        let change = ColumnChange {
            from: Some(column.clone()),
            to: None,
        };
        let is_empty = column.cards.is_empty();
        if is_empty && board::change(&folder, &[], std::slice::from_ref(&change), &[]).is_ok() {
            gone.push(change);
        } else {
            left.push(column);
        }
    }
    (gone, left)
}

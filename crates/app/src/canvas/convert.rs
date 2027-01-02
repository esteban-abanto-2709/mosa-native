use std::collections::HashMap;
use std::mem;

use board::{Contents, Converted, Error, Line, Reverted};
use gpui_kit::*;

use super::history::{Step, Way};
use super::{Canvas, Commented, TrashedCard};
use crate::i18n::{explain, tr};
use crate::icons;

type Made<T> = Result<(T, Result<Contents, Error>), Error>;

fn joins(line: &Line, id: &str) -> bool {
    line.ends().iter().any(|end| end.column() == Some(id))
}

impl Canvas {
    pub(super) fn convert_chosen_column(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.settle_down(window, cx);
        let chosen = self.chosen_columns().next();
        if let Some(id) = chosen.map(|column| column.id.clone()) {
            self.convert_column(id, None, None, window, cx);
        }
    }

    pub(super) fn convert_column(
        &mut self,
        id: String,
        look: Option<(String, u32)>,
        way: Option<Way>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let cards = self.column(&id).map(|column| column.cards.clone());
        let cards = cards.unwrap_or_default();
        if self.has_conflict(&cards, cx) {
            if let Some((way, (icon, color))) = way.zip(look) {
                self.history.keep(way, Step::Convert { id, icon, color });
            }
            return;
        }
        self.notice = None;
        self.waits_for_new = way.is_none();
        let joined = self.lines.iter().filter(|line| joins(line, &id));
        let joined: Vec<_> = joined.map(|line| line.id.clone()).collect();
        let lifted = self.lift(cards, &joined);
        self.forget_columns(std::slice::from_ref(&id));
        let (root, path, this) = (self.root.clone(), self.path(), cx.weak_entity());
        let work = move || {
            let look =
                |name: &str| look.unwrap_or_else(|| (icons::choose(name).into(), icons::pastel()));
            let converted = board::convert_column(&root, &path, &id, look)?;
            Ok((converted, board::open(&root, &path)))
        };
        let done = move |made: Made<Converted>, window: &mut Window, cx: &mut App| {
            let _ = this.update(cx, |this, cx| {
                let step = match made {
                    Ok((converted, contents)) => {
                        let names = std::slice::from_ref(&converted.name);
                        this.show_converted(contents, &converted.id, names, cx);
                        if mem::take(&mut this.waits_for_new) {
                            this.clear_selection();
                            this.selected.insert(converted.name.clone());
                        }
                        let from = this.folder.clone();
                        let to = from.join(&converted.name);
                        this.follow_moved(&converted.cards, (&from, &to), &converted.left, cx);
                        cx.emit(Commented);
                        Some(Step::Revert(Box::new(converted)))
                    }
                    Err(error) => {
                        this.waits_for_new = false;
                        this.put_down(lifted, cx);
                        this.warn(tr!("warn-cant-convert", error = explain(&error)), cx);
                        None
                    }
                };
                this.finish(way, step, window, cx);
            });
        };
        self.history.start();
        self.saver
            .update(cx, |saver, cx| saver.run(work, done, window, cx));
        cx.notify();
    }

    pub(super) fn revert_column(
        &mut self,
        converted: Box<Converted>,
        way: Way,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let inside = self.folder.join(&converted.name);
        let files = converted.cards.iter().map(|card| inside.join(&card.name));
        if self.has_conflict_in(files.collect(), cx) {
            return self.history.keep(way, Step::Revert(converted));
        }
        let wanted: HashMap<_, _> = { converted.cards.iter() }
            .map(|card| (card.name.clone(), card.was.clone()))
            .collect();
        let lifted = self.lift(vec![converted.name.clone()], &[]);
        let (root, path, this) = (self.root.clone(), self.path(), cx.weak_entity());
        let Converted {
            id,
            name,
            icon,
            color,
            ..
        } = (*converted).clone();
        let work = move || {
            let reverted = board::revert_column(&root, &path, &converted)?;
            Ok((reverted, board::open(&root, &path)))
        };
        let done = move |made: Made<Reverted>, window: &mut Window, cx: &mut App| {
            let _ = this.update(cx, |this, cx| {
                let step = match made {
                    Ok((reverted, contents)) => {
                        if this.drag.is_some() || this.is_occupied() {
                            this.drop_drag(window, cx);
                            this.stop_editing(window, cx);
                        }
                        let mut names = Vec::new();
                        if reverted.keeps_board {
                            names.push(name.clone());
                            let title = board::board_title(&this.folder.join(&name));
                            this.warn(tr!("warn-board-stays", board = title), cx);
                        }
                        for card in &reverted.cards {
                            let wanted = &wanted[&card.was];
                            if card.name != *wanted {
                                let path = this.path();
                                this.history.renamed(way, &path, wanted, &card.name);
                                if !card.is_board {
                                    this.warn(
                                        tr!(
                                            "warn-renamed",
                                            name = wanted.as_str(),
                                            new = card.name.as_str()
                                        ),
                                        cx,
                                    );
                                }
                            }
                            names.push(card.name.clone());
                        }
                        this.show_converted(contents, &id, &names, cx);
                        let (from, to) = (this.folder.join(&name), this.folder.clone());
                        this.follow_moved(&reverted.cards, (&from, &to), &reverted.left, cx);
                        if !reverted.keeps_board {
                            this.clip.update(cx, |clip, cx| clip.forget(&from, cx));
                            cx.emit(TrashedCard(from));
                        }
                        cx.emit(Commented);
                        Some(Step::Convert { id, icon, color })
                    }
                    Err(error) => {
                        this.put_down(lifted, cx);
                        let action = match way {
                            Way::Undo => "undo",
                            Way::Redo => "redo",
                        };
                        this.warn(
                            tr!("warn-cant", action = action, error = explain(&error)),
                            cx,
                        );
                        None
                    }
                };
                this.finish(Some(way), step, window, cx);
            });
        };
        self.history.start();
        self.saver
            .update(cx, |saver, cx| saver.run(work, done, window, cx));
        cx.notify();
    }

    fn show_converted(
        &mut self,
        contents: Result<Contents, Error>,
        id: &str,
        names: &[String],
        cx: &mut Context<Self>,
    ) {
        self.show_counts(&contents);
        match contents {
            Ok(Contents {
                cards,
                mut columns,
                lines,
                ..
            }) => {
                self.show_again(cards, names);
                columns.retain(|column| column.id == id || self.column(&column.id).is_some());
                self.take_back(&columns, names);
                let is_new = |line: &Line| {
                    let is_shown = self.lines.iter().any(|shown| shown.id == line.id);
                    !is_shown && (joins(line, id) || names.iter().any(|name| line.touches(name)))
                };
                let lines: Vec<_> = lines.into_iter().filter(is_new).collect();
                self.lines.extend(lines);
            }
            Err(error) => self.warn(tr!("warn-unread", error = explain(&error)), cx),
        }
    }
}

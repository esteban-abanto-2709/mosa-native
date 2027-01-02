use board::{ColumnChange, Error, LineChange};
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::card::Placed;
use super::history::{Changes, Moved, Seat, Step, Way};
use super::naming::Dress;
use super::options::cover_back;
use super::{Canvas, Commented, Released};
use crate::i18n::{explain, tr};
use crate::saver::File;

impl Canvas {
    pub fn can_travel(&self, way: Way) -> bool {
        self.history.can(way)
    }

    pub fn click_travel(&mut self, way: Way, window: &mut Window, cx: &mut Context<Self>) {
        self.drop_drag(window, cx);
        self.stop_editing(window, cx);
        self.focus(window, cx);
        self.travel(way, window, cx);
    }

    pub fn forget(&mut self) {
        self.history.clear();
    }

    pub(super) fn travel(&mut self, way: Way, window: &mut Window, cx: &mut Context<Self>) {
        if self.drag.is_some() || self.is_occupied() {
            return;
        }
        self.waits_for_new = false;
        let Some(step) = self.history.take(way) else {
            return;
        };
        self.notice = None;
        match step {
            Step::Move(changes) => self.put_back(changes, Some(way), window, cx),
            Step::Rename { from, to } if self.is_own_note(&from) => {
                let folder = self.folder.clone();
                self.send_title(File { folder, name: from }, to, Some(way), window, cx);
            }
            Step::RenameElsewhere { file, to } => {
                self.send_title(file, to, Some(way), window, cx);
            }
            Step::Rename { .. } => {}
            Step::Retitle { name, to, look } => {
                let typed = to.title.clone().or_else(|| to.folder.clone());
                let typed = typed.unwrap_or_default();
                self.send_name(name, typed, Dress::Back(to, look), Some(way), window, cx);
            }
            Step::Swatch(dyed) => self.dye(dyed, Some(way), window, cx),
            Step::Cover(covered) => {
                self.cover(|it| Ok(cover_back(it, covered)), Some(way), window, cx)
            }
            Step::Tag(change) => self.edit_tag(change, Some(way), window, cx),
            Step::Trash(doomed) if self.has_conflict(&doomed.cards, cx) => {
                self.history.keep(way, Step::Trash(doomed));
            }
            Step::Carry(carried) => self.carry_back(carried, way, window, cx),
            Step::Convert { id, icon, color } => {
                self.convert_column(id, Some((icon, color)), Some(way), window, cx);
            }
            Step::Revert(converted) => self.revert_column(converted, way, window, cx),
            Step::Land(landing) => self.land(landing, Some(way), window, cx),
            Step::Return(dropped) => self.return_guest(dropped, way, window, cx),
            Step::Trash(doomed) => self.trash(doomed, Some(way), window, cx),
            Step::Restore(gone, changes) => self.bring_back(gone, changes, way, window, cx),
        }
        cx.notify();
    }

    pub(super) fn finish(
        &mut self,
        way: Option<Way>,
        step: Option<Step>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.history.finish(way, step);
        if self.cards.iter().any(Placed::is_synced) {
            cx.emit(Released);
        }
        while let Some(way) = self.history.next() {
            self.travel(way, window, cx);
        }
        cx.notify();
    }

    pub(super) fn put_back(
        &mut self,
        changes: Changes,
        way: Option<Way>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        cx.notify();
        if changes.is_empty() {
            return;
        }
        for Moved { name, from, to } in &changes.cards {
            if let Some(index) = self.index_of(name) {
                self.seat(index, from, to);
            }
        }
        for ColumnChange { from, to } in &changes.columns {
            self.show_column(from.as_ref(), to.as_ref());
        }
        for LineChange { from, to } in &changes.lines {
            self.show_line(from.as_ref(), to.as_ref());
        }
        if let Some(order) = &changes.order {
            self.show_order(&order.to);
        }
        self.stack_cards();
        let shifts = changes.cards.iter().map(Moved::shift);
        let shifts: Vec<_> = shifts.filter(|shift| shift.from != shift.to).collect();
        let (folder, this) = (self.folder.clone(), cx.weak_entity());
        let (root, path) = (self.root.clone(), self.path());
        let (columns, lines) = (changes.columns.clone(), changes.lines.clone());
        let order = changes.order.clone();
        let work = move || match order {
            Some(order) => board::restack(&folder, &order, &columns),
            None => board::change_board(&root, &path, &shifts, &columns, &lines),
        };
        let done = move |result: Result<(), Error>, window: &mut Window, cx: &mut App| {
            let _ = this.update(cx, |this, cx| {
                let step = match result {
                    Ok(()) => {
                        if changes.has_comments() {
                            cx.emit(Commented);
                        }
                        Some(Step::Move(changes.back()))
                    }
                    Err(error) => {
                        this.refuse(&changes.cards);
                        this.refuse_columns(&changes.columns);
                        this.refuse_lines(&changes.lines);
                        if let Some(order) = &changes.order {
                            this.refuse_order(order);
                        }
                        let action = match way {
                            Some(Way::Undo) => "undo",
                            Some(Way::Redo) => "redo",
                            None if changes.order.is_some() => "layers",
                            None if !changes.cards.is_empty() => "card",
                            None if !changes.columns.is_empty() => "column",
                            None => "line",
                        };
                        this.warn(
                            tr!("warn-cant", action = action, error = explain(&error)),
                            cx,
                        );
                        None
                    }
                };
                this.finish(way, step, window, cx);
            });
        };
        self.history.start();
        self.saver
            .update(cx, |saver, cx| saver.run(work, done, window, cx));
    }

    fn refuse(&mut self, moved: &[Moved]) {
        for Moved { name, from, to } in moved {
            let index = self.index_of(name);
            if let Some(index) = index.filter(|index| self.cards[*index].seat() == *to) {
                self.seat(index, to, from);
            }
        }
    }

    pub(super) fn seat(&mut self, index: usize, from: &Seat, to: &Seat) {
        self.cards[index].sit(to);
        if !to.place.wears(&from.place) {
            self.share_look(index);
        }
    }

    pub(super) fn share_look(&mut self, index: usize) {
        let place = self.cards[index].place.clone();
        for other in self.cards_of(&self.file(index)) {
            if other != index {
                self.cards[other].wear(&place);
            }
        }
    }
}

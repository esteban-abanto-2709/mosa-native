use std::collections::VecDeque;

use board::{
    Carried, Column, ColumnChange, Converted, CoverFile, Dropped, LineChange, Place, Removed,
    RemovedTag, Restack, Shift, Titled,
};

use super::geometry::Spot;
use crate::saver::File;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Way {
    Undo,
    Redo,
}

#[derive(Clone, PartialEq)]
pub struct Seat {
    pub spot: Spot,
    pub place: Place,
}

#[derive(Clone)]
pub struct Moved {
    pub name: String,
    pub from: Seat,
    pub to: Seat,
}

impl Moved {
    pub fn back(self) -> Self {
        Self {
            name: self.name,
            from: self.to,
            to: self.from,
        }
    }

    pub fn shift(&self) -> Shift {
        Shift {
            name: self.name.clone(),
            from: self.from.place.clone(),
            to: self.to.place.clone(),
        }
    }
}

#[derive(Clone, Default)]
pub struct Changes {
    pub cards: Vec<Moved>,
    pub columns: Vec<ColumnChange>,
    pub lines: Vec<LineChange>,
    pub order: Option<Restack>,
}

impl Changes {
    pub fn is_empty(&self) -> bool {
        let has_cards = !self.cards.is_empty() || self.order.is_some();
        !has_cards && self.columns.is_empty() && self.lines.is_empty()
    }

    pub fn has_comments(&self) -> bool {
        let of = |column: &Option<Column>| column.as_ref().and_then(|it| it.comment.clone());
        let mut cards = self.cards.iter();
        cards.any(|card| card.from.place.comment != card.to.place.comment)
            || self.columns.iter().any(|it| of(&it.from) != of(&it.to))
    }

    pub fn back(self) -> Self {
        Self {
            cards: self.cards.into_iter().map(Moved::back).collect(),
            columns: self.columns.into_iter().map(ColumnChange::back).collect(),
            lines: self.lines.into_iter().map(LineChange::back).collect(),
            order: self.order.map(Restack::back),
        }
    }

    fn rename(&mut self, from: &str, to: &str) {
        let cards = self.cards.iter_mut().filter(|card| card.name == from);
        cards.for_each(|card| card.name = to.into());
        self.columns.iter_mut().for_each(|it| it.rename(from, to));
        self.lines.iter_mut().for_each(|it| it.rename(from, to));
        self.order.iter_mut().for_each(|it| it.rename(from, to));
    }
}

impl From<Vec<Moved>> for Changes {
    fn from(cards: Vec<Moved>) -> Self {
        Self {
            cards,
            ..Self::default()
        }
    }
}

impl From<Vec<String>> for Doomed {
    fn from(cards: Vec<String>) -> Self {
        Self {
            cards,
            ..Self::default()
        }
    }
}

impl From<Vec<ColumnChange>> for Changes {
    fn from(columns: Vec<ColumnChange>) -> Self {
        Self {
            columns,
            ..Self::default()
        }
    }
}

impl From<Vec<LineChange>> for Changes {
    fn from(lines: Vec<LineChange>) -> Self {
        Self {
            lines,
            ..Self::default()
        }
    }
}

#[derive(Default)]
pub struct Doomed {
    pub cards: Vec<String>,
    pub columns: Vec<String>,
    pub lines: Vec<String>,
}

pub struct Gone {
    pub name: String,
    pub title: String,
    pub removed: Removed,
}

pub struct Landing {
    pub id: String,
    pub name: String,
    pub title: String,
    pub spot: (i64, i64),
}

#[derive(Clone)]
pub struct Dyed {
    pub name: String,
    pub from: String,
    pub to: String,
}

#[derive(Clone)]
pub struct Covered {
    pub name: String,
    pub from: Vec<CoverFile>,
    pub to: Vec<CoverFile>,
}

#[derive(Clone)]
pub enum TagChange {
    Rename { from: String, to: String },
    Recolor { name: String, from: u32, to: u32 },
    Remove(String),
    Restore(Box<RemovedTag>),
}

pub enum Step {
    Move(Changes),
    Rename {
        from: String,
        to: String,
    },
    Retitle {
        name: String,
        to: Titled,
        look: Option<Box<Shift>>,
    },
    RenameElsewhere {
        file: File,
        to: String,
    },
    Swatch(Dyed),
    Cover(Vec<Covered>),
    Tag(TagChange),
    Trash(Doomed),
    Carry(Box<Carried>),
    Convert {
        id: String,
        icon: String,
        color: u32,
    },
    Revert(Box<Converted>),
    Restore(Vec<Gone>, Changes),
    Land(Landing),
    Return(Box<Dropped>),
}

#[derive(Default)]
pub struct History {
    past: Vec<Step>,
    future: Vec<Step>,
    busy: usize,
    taken_at: usize,
    waiting: VecDeque<Way>,
}

impl History {
    pub fn record(&mut self, step: Step) {
        self.past.push(step);
        self.future.clear();
    }

    pub fn start(&mut self) {
        self.busy += 1;
    }

    pub fn take(&mut self, way: Way) -> Option<Step> {
        if self.busy > 0 {
            self.waiting.push_back(way);
            return None;
        }
        let step = self.steps(way).pop();
        self.taken_at = self.past.len();
        step
    }

    pub fn finish(&mut self, way: Option<Way>, step: Option<Step>) {
        self.busy -= 1;
        match (way, step) {
            (_, None) => {}
            (None, Some(step)) => self.record(step),
            (Some(Way::Undo), Some(step)) => {
                if self.past.len() <= self.taken_at {
                    self.future.push(step);
                }
            }
            (Some(Way::Redo), Some(step)) => {
                let index = self.taken_at.min(self.past.len());
                self.past.insert(index, step);
            }
        }
    }

    pub fn keep(&mut self, way: Way, step: Step) {
        self.steps(way).push(step);
    }

    pub fn renamed(&mut self, way: Way, board: &[String], from: &str, to: &str) {
        let follow = |name: &mut String| {
            if name == from {
                *name = to.into();
            }
        };
        for step in self.steps(way).iter_mut().rev() {
            match step {
                Step::Move(changes) => changes.rename(from, to),
                Step::Trash(doomed) => doomed.cards.iter_mut().for_each(follow),
                Step::Cover(covered) => covered.iter_mut().for_each(|it| follow(&mut it.name)),
                Step::Swatch(dyed) => follow(&mut dyed.name),
                Step::Restore(_, changes) => changes.rename(from, to),
                Step::Carry(carried) => carried.rename(board, from, to),
                Step::Revert(converted) => converted.rename(from, to),
                Step::Return(dropped) => follow(&mut dropped.name),
                Step::Land(landing) => follow(&mut landing.name),
                Step::Tag(_) | Step::Convert { .. } | Step::RenameElsewhere { .. } => {}
                Step::Retitle {
                    to: Titled { folder: None, .. },
                    ..
                } => {}
                Step::Rename {
                    from: name,
                    to: old,
                }
                | Step::Retitle {
                    name,
                    to: Titled {
                        folder: Some(old), ..
                    },
                    ..
                } => {
                    if name == from && old == from {
                        *name = to.into();
                        *old = to.into();
                    } else if name == from {
                        *name = to.into();
                        return;
                    }
                }
            }
        }
    }

    pub fn next(&mut self) -> Option<Way> {
        if self.busy > 0 {
            return None;
        }
        self.waiting.pop_front()
    }

    pub fn can(&self, way: Way) -> bool {
        let steps = match way {
            Way::Undo => &self.past,
            Way::Redo => &self.future,
        };
        !steps.is_empty()
    }

    pub fn clear(&mut self) {
        self.past.clear();
        self.future.clear();
        self.waiting.clear();
    }

    fn steps(&mut self, way: Way) -> &mut Vec<Step> {
        match way {
            Way::Undo => &mut self.past,
            Way::Redo => &mut self.future,
        }
    }
}

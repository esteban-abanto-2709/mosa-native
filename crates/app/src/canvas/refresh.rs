use std::collections::HashSet;
use std::mem;
use std::path::Path;

use board::{Column, Contents};
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::card::{Leads, Placed, arrange};
use super::columns::stack;
use super::history::Way;
use super::mouse::{Action, Pressed};
use super::{Canvas, file_name};
use crate::saver::moved_path;

impl Canvas {
    pub fn refresh(&mut self, contents: impl Into<Contents>, cx: &mut Context<Self>) {
        let Contents {
            cards,
            columns,
            lines,
            titles,
        } = contents.into();
        if self.titles != titles {
            self.titles = titles;
            cx.notify();
        }
        let held = self.held(cx);
        let lines = if self.holds_lines() {
            self.lines.clone()
        } else {
            lines
        };
        let columns = if self.holds_columns() {
            self.columns.clone()
        } else {
            columns
        };
        self.is_behind = !held.is_empty() || self.holds_lines() || self.holds_columns();
        let mut cards = arrange(cards, &columns);
        self.follow_file(&cards, cx);
        if held.is_empty() && self.shows(&mut cards, &columns) && self.lines == lines {
            return;
        }
        let names: Vec<_> = self.cards.iter().map(|card| card.name.clone()).collect();
        for (index, old) in mem::take(&mut self.cards).into_iter().enumerate() {
            let place = cards.iter().position(|card| card.name == old.name);
            match place {
                Some(place) if held.contains(&old.name) => cards[place] = old,
                Some(place) => cards[place].drawn_height = old.drawn_height,
                None if held.contains(&old.name) => cards.insert(index.min(cards.len()), old),
                None => {}
            }
        }
        self.cards = cards;
        self.columns = columns;
        self.lines = lines;
        self.follow_cards(&names);
        self.selected
            .retain(|name| self.cards.iter().any(|card| card.name == *name));
        self.selected_columns
            .retain(|id| self.columns.iter().any(|column| column.id == *id));
        self.selected_lines
            .retain(|id| self.lines.iter().any(|line| line.id == *id));
        self.menu.take_if(|_| {
            self.selected.is_empty()
                && self.selected_columns.is_empty()
                && self.selected_lines.is_empty()
        });
        self.forget_lost_comment();
        self.follow_cursor();
        cx.notify();
    }

    pub(super) fn shows(&self, cards: &mut [Placed], columns: &[Column]) -> bool {
        if cards.len() != self.cards.len() || self.columns != columns {
            return false;
        }
        for (card, shown) in cards.iter_mut().zip(&self.cards) {
            card.drawn_height = shown.drawn_height;
            card.has_copies = shown.has_copies;
        }
        stack(cards, columns, &HashSet::new(), None);
        *cards == *self.cards
    }

    pub(super) fn held(&self, cx: &App) -> HashSet<String> {
        let mut held: Vec<_> = match self.drag.as_ref().map(|drag| &drag.action) {
            Some(Action::Move { grabbed, .. }) => grabbed.spots.iter().map(|(i, _)| *i).collect(),
            Some(Action::Resize { index, .. }) => vec![*index],
            Some(
                Action::Line(_)
                | Action::ResizeColumn(_)
                | Action::Mark
                | Action::Select { .. }
                | Action::Slide(..),
            )
            | None => Vec::new(),
        };
        if let Some(editing) = &self.editing {
            held.extend(self.cards_of(&self.file(editing.index)));
        }
        held.extend(self.naming.as_ref().map(|naming| naming.index));
        held.extend((0..self.cards.len()).filter(|at| self.is_captioning(&self.cards[*at].name)));
        let saver = self.saver.read(cx);
        held.extend((0..self.cards.len()).filter(|index| saver.is_busy_with(&self.file(*index))));
        held.into_iter()
            .map(|index| self.cards[index].name.clone())
            .collect()
    }

    pub(super) fn follow_cards(&mut self, names: &[String]) {
        let cards = &self.cards;
        let follow = |index: &mut usize| {
            if let Some(new) = cards.iter().position(|card| card.name == names[*index]) {
                *index = new;
            }
        };
        match self.drag.as_mut().map(|drag| &mut drag.action) {
            Some(Action::Move { pressed, grabbed }) => {
                if let Pressed::Card(index) = pressed {
                    follow(index);
                }
                let spots = grabbed.spots.iter_mut();
                spots.for_each(|(index, _)| follow(index));
            }
            Some(Action::Resize { index, .. }) => follow(index),
            Some(
                Action::Line(_)
                | Action::ResizeColumn(_)
                | Action::Mark
                | Action::Select { .. }
                | Action::Slide(..),
            )
            | None => {}
        }
        if let Some(editing) = &mut self.editing {
            follow(&mut editing.index);
        }
        if let Some(naming) = &mut self.naming {
            follow(&mut naming.index);
        }
    }

    pub(super) fn is_occupied(&self) -> bool {
        self.editing.is_some()
            || self.opening.is_some()
            || self.naming.is_some()
            || self.captioning.is_some()
            || self.commenting.is_some()
            || self.labeling.is_some()
            || self.titling.is_some()
            || self.link_form.is_some()
    }

    pub fn folder_moved(&mut self, folder: &Path) {
        let before = mem::replace(&mut self.folder, folder.into());
        self.follow_sources(&before, folder);
        self.titles = board::read_titles(&self.root, &self.path());
    }

    pub fn board_moved(&mut self, before: &Path, after: &Path, cx: &mut Context<Self>) {
        if let Some(editing) = &self.editing {
            let editor = editing.editor.clone();
            editor.update(cx, |editor, _| editor.file_moved(before, after));
        }
        self.follow_sources(before, after);
        for index in 0..self.cards.len() {
            let look = self.cards[index].look.as_ref();
            let Some(Leads::To { folder, .. }) = look.map(|look| &look.leads) else {
                continue;
            };
            if let Some(folder) = moved_path(folder, before, after) {
                let path = self.path_of_board(&folder);
                if let Some(look) = self.cards[index].look.as_mut() {
                    look.leads = Leads::To { path, folder };
                }
            }
        }
        if before.parent() != Some(&*self.folder) {
            return;
        }
        let (from, to) = (file_name(before), file_name(after));
        if after.parent() == before.parent() {
            self.swap_name(&from, &to);
            if let Some(unnamed) = self.unnamed.as_mut().filter(|name| **name == from) {
                unnamed.clone_from(&to);
            }
            let path = self.path();
            for way in [Way::Undo, Way::Redo] {
                self.history.renamed(way, &path, &from, &to);
            }
        } else {
            self.lift(vec![from], &[]);
        }
        cx.notify();
    }

    pub fn catch_up(&mut self, cx: &mut Context<Self>) {
        let saver = self.saver.clone();
        for index in 0..self.cards.len() {
            let latest = saver.read(cx).latest_text(&self.file(index));
            if let Some(text) = latest.filter(|text| **text != self.cards[index].text) {
                self.cards[index].set_text(text.clone());
                cx.notify();
            }
        }
    }

    pub(super) fn follow_sources(&mut self, before: &Path, after: &Path) {
        for file in self.cards.iter_mut().filter_map(|it| it.source.as_mut()) {
            file.follow(before, after);
        }
    }
}

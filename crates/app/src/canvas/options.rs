use std::path::{Path, PathBuf};

use board::{Cover, CoverFile, Edit, Error, Place, Style};
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::card::Placed;
use super::geometry::Spot;
use super::history::{Changes, Covered, Dyed, Moved, Step, Way};
use super::{Canvas, FindCard, file_name};
use crate::i18n::{explain, tr};
use crate::saver::File;
use crate::toolbar::icon_picker::Choice;
use crate::toolbar::{CardAction, CardTools};

type Covering = Vec<(Covered, Result<Option<Cover>, Error>)>;

impl Canvas {
    pub fn card_tools(&self, cx: &App) -> Option<CardTools> {
        if let Some(editing) = self.editing.as_ref().filter(|it| it.title.is_none()) {
            return Some(CardTools {
                text: Some(editing.editor.read(cx).tools()),
                ..CardTools::default()
            });
        }
        if self.has_only_lines() {
            return self.line_tools();
        }
        let colored = self.selected_cards().filter(|card| card.takes_color());
        let first = colored.clone().next();
        let columns = self.chosen_columns().map(|column| column.color);
        let mut colors = colored.map(|card| card.place.color).chain(columns);
        let takes_color = colors.clone().next().is_some();
        let color = colors.next().flatten();
        let is_same = colors.all(|other| other == color);
        let actions = self.card_actions();
        let look = first.and_then(|card| card.look.as_ref());
        let look = look.filter(|_| self.board_choice().is_some());
        let board_icon = look.map(|look| look.glyph.clone());
        let takes_tags = !self.chosen_tags().is_empty();
        let takes_comment = self.takes_comment();
        (takes_color || !actions.is_empty() || takes_tags || takes_comment).then(|| CardTools {
            text: None,
            line: None,
            locks: self.locks(),
            can_restack: self.can_restack(),
            takes_color,
            actions,
            can_sync: self.can_sync(),
            color: color.filter(|_| is_same),
            board_icon,
            has_only_images: self.selected_columns.is_empty()
                && self.selected_cards().all(|card| card.image.is_some()),
            can_edit_image: self.selected_image(cx).is_some(),
            loops: self.selected_loop(),
            takes_tags,
            takes_comment,
        })
    }

    pub fn board_choice(&self) -> Option<Choice> {
        let mut cards = self.selected_cards();
        let first = cards.next()?;
        let are_boards =
            self.selected_columns.is_empty() && self.selected_cards().all(Placed::is_board);
        let is_same = cards.all(|card| card.place.icon == first.place.icon);
        are_boards.then(|| Choice {
            name: first.name.clone(),
            icon: first.place.icon.clone().filter(|_| is_same),
            has_cover: self.selected_cards().any(|card| {
                let look = card.look.as_ref();
                look.is_some_and(|look| look.cover.is_some())
            }),
        })
    }

    pub fn change_icon(&mut self, icon: &str, window: &mut Window, cx: &mut Context<Self>) {
        let names = self.selected_boards();
        let change = |place: &mut Place| place.icon = Some(icon.into());
        self.change(names, change, window, cx);
    }

    pub fn selected_boards(&self) -> Vec<String> {
        let boards = self.selected_cards().filter(|card| card.is_board());
        boards.map(|card| card.name.clone()).collect()
    }

    pub fn choose_cover(
        &mut self,
        names: Vec<String>,
        picked: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.finish_editing(window, cx);
        self.focus(window, cx);
        let work = move |folder: &Path| {
            let cover = board::load_cover(&picked).map_err(|error| {
                String::from(tr!(
                    "warn-no-cover",
                    file = file_name(&picked),
                    error = explain(&error)
                ))
            })?;
            Ok(cover_all(folder, names, &[cover]))
        };
        self.cover(work, None, window, cx);
    }

    pub fn remove_cover(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.finish_editing(window, cx);
        self.focus(window, cx);
        let names = self.selected_boards();
        let work = move |folder: &Path| Ok(cover_all(folder, names, &[]));
        self.cover(work, None, window, cx);
    }

    pub(super) fn cover(
        &mut self,
        work: impl FnOnce(&Path) -> Result<Covering, String> + Send + 'static,
        way: Option<Way>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (folder, this) = (self.folder.clone(), cx.weak_entity());
        let work = move || work(&folder);
        let done = move |covered: Result<Covering, String>, window: &mut Window, cx: &mut App| {
            let _ = this.update(cx, |this, cx| {
                let mut back = Vec::new();
                let covered = covered.unwrap_or_else(|problem| {
                    this.warn(problem, cx);
                    Vec::new()
                });
                for (Covered { name, from, to }, result) in covered {
                    match result {
                        Ok(cover) => {
                            let card = this.cards.iter_mut().find(|card| card.name == name);
                            if let Some(look) = card.and_then(|card| card.look.as_mut()) {
                                look.cover = cover;
                            }
                            if from != to {
                                let (from, to) = (to, from);
                                back.push(Covered { name, from, to });
                            }
                        }
                        Err(error) => {
                            this.warn(
                                tr!("warn-cant-cover", board = name, error = explain(&error)),
                                cx,
                            );
                        }
                    }
                }
                let step = (!back.is_empty()).then_some(Step::Cover(back));
                this.finish(way, step, window, cx);
            });
        };
        self.history.start();
        self.saver
            .update(cx, |saver, cx| saver.run(work, done, window, cx));
    }

    pub(super) fn card_actions(&self) -> Vec<CardAction> {
        if !self.selected_columns.is_empty() {
            let is_alone = self.selected_columns.len() == 1 && self.selected.is_empty();
            let action = is_alone.then_some(CardAction::ConvertToBoard);
            return action.into_iter().collect();
        }
        let mut cards = self.selected_cards();
        let Some(first) = cards.next() else {
            return Vec::new();
        };
        if cards.next().is_none() && first.look.is_some() {
            let action = if first.is_board() {
                (!first.is_renaming).then_some(CardAction::CreateShortcut)
            } else {
                self.destination(first).map(|_| CardAction::FindOriginal)
            };
            return action.into_iter().collect();
        }
        if self.selected_cards().all(Placed::is_heading)
            || self.selected_cards().all(Placed::is_document)
        {
            return vec![CardAction::ConvertToNote];
        }
        let is_plain = |card: &Placed| card.is_note && card.style().is_none();
        if self.selected_cards().all(is_plain) {
            vec![CardAction::ConvertToHeading, CardAction::ConvertToDocument]
        } else {
            Vec::new()
        }
    }

    pub fn act(&mut self, action: CardAction, window: &mut Window, cx: &mut Context<Self>) {
        if action != CardAction::CreateSynced && !self.card_actions().contains(&action) {
            return;
        }
        let style = match action {
            CardAction::ConvertToBoard => return self.convert_chosen_column(window, cx),
            CardAction::CreateShortcut => return self.create_shortcut(window, cx),
            CardAction::CreateSynced => return self.create_synced(window, cx),
            CardAction::FindOriginal => return self.find_original(cx),
            CardAction::ConvertToDocument => Some(Style::Document),
            CardAction::ConvertToHeading => Some(Style::Heading),
            CardAction::ConvertToNote => None,
        };
        let names = self.selected_cards().map(|card| card.name.clone());
        let names = names.collect();
        self.change(names, |place| place.style = style, window, cx);
    }

    fn find_original(&mut self, cx: &mut Context<Self>) {
        let mut cards = self.selected_cards();
        let path = cards.next().and_then(|card| self.destination(card));
        if let Some((name, above)) = path.as_deref().and_then(<[_]>::split_last) {
            cx.emit(FindCard(above.to_vec(), name.clone()));
        }
    }

    pub fn recolor(&mut self, color: Option<u32>, window: &mut Window, cx: &mut Context<Self>) {
        if self.has_only_lines() {
            self.change_selected_lines(|line| line.color = color, window, cx);
            return;
        }
        self.settle_down(window, cx);
        let takes_it = |card: &&Placed| card.takes_color();
        let names = self.selected_cards().filter(takes_it);
        let names = names.map(|card| card.name.clone()).collect();
        let chosen = self.selected_columns.clone();
        let changes = Changes {
            cards: self.changed_cards(names, |place| place.color = color),
            columns: self.changed_columns(&chosen, |column| column.color = color),
            ..Changes::default()
        };
        self.put_back(changes, None, window, cx);
    }

    pub(super) fn locks(&self) -> Option<bool> {
        if self.has_only_lines() {
            self.chosen_lines().next()?;
            return Some(self.chosen_lines().all(|line| line.is_locked));
        }
        let are_locked = self.selected_cards().all(|card| card.place.is_locked);
        Some(are_locked && self.chosen_columns().all(|column| column.is_locked))
    }

    pub fn toggle_lock(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.settle_down(window, cx);
        let Some(is_locked) = self.locks() else {
            return;
        };
        if self.has_only_lines() {
            self.change_selected_lines(|line| line.is_locked = !is_locked, window, cx);
            return;
        }
        let names = self.selected_cards().map(|card| card.name.clone());
        let names = names.collect();
        let chosen = self.selected_columns.clone();
        let changes = Changes {
            cards: self.changed_cards(names, |place| place.is_locked = !is_locked),
            columns: self.changed_columns(&chosen, |column| column.is_locked = !is_locked),
            ..Changes::default()
        };
        self.put_back(changes, None, window, cx);
    }

    fn selected_loop(&self) -> Option<bool> {
        let has_only_audio =
            self.selected_columns.is_empty() && self.selected_cards().all(Placed::is_audio);
        has_only_audio.then(|| self.selected_cards().all(|card| card.place.loops))
    }

    pub fn toggle_loop(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(loops) = self.selected_loop() else {
            return;
        };
        let names = self.selected_cards().map(|card| card.name.clone());
        let names = names.collect();
        self.change(names, |place| place.loops = !loops, window, cx);
    }

    pub(super) fn change(
        &mut self,
        names: Vec<String>,
        change: impl Fn(&mut Place),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.settle_down(window, cx);
        let moved = self.changed_cards(names, change);
        self.put_back(moved.into(), None, window, cx);
    }

    pub(super) fn changed_cards(
        &self,
        names: Vec<String>,
        change: impl Fn(&mut Place),
    ) -> Vec<Moved> {
        let mut moved = Vec::new();
        for name in names {
            let Some(index) = self.index_of(&name) else {
                continue;
            };
            let from = self.cards[index].seat();
            let mut to = from.clone();
            change(&mut to.place);
            if to != from {
                moved.push(Moved { name, from, to });
            }
        }
        moved
    }

    pub fn selected_image(&self, cx: &App) -> Option<String> {
        let mut names = self.selected.iter();
        let (Some(name), None) = (names.next(), names.next()) else {
            return None;
        };
        if !self.selected_columns.is_empty() {
            return None;
        }
        let index = self.index_of(name)?;
        self.is_shown(index, cx).then(|| name.clone())
    }

    pub fn edit_image(
        &mut self,
        name: &str,
        edit: Edit,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.change(vec![name.into()], |place| place.edit = edit, window, cx);
    }

    pub fn swatch(&self, name: &str) -> Option<(Option<u32>, Point<Pixels>)> {
        let card = &self.cards[self
            .index_of(name)
            .filter(|at| self.cards[*at].is_swatch())?];
        let area = card.drawn_or_guessed_area();
        let corner = self.view.to_screen(Spot {
            x: area.x + area.w,
            y: area.y,
        });
        let corner = self.bounds.origin + point(px(corner.x as f32), px(corner.y as f32));
        Some((board::parse_color(card.text.trim()), corner))
    }

    pub fn dye_swatch(
        &mut self,
        name: &str,
        color: u32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.finish_editing(window, cx);
        self.focus(window, cx);
        let Some(index) = self.index_of(name) else {
            return;
        };
        let from = self.cards[index].text.clone();
        if board::parse_color(from.trim()) == Some(color) {
            return;
        }
        let dyed = Dyed {
            name: name.into(),
            from,
            to: format!("{}\n", board::write_color(color).to_uppercase()),
        };
        self.dye(dyed, None, window, cx);
    }

    pub(super) fn dye(
        &mut self,
        dyed: Dyed,
        way: Option<Way>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Dyed { name, from, to } = dyed.clone();
        let index = self.index_of(&name);
        let file = index.map_or_else(
            || File {
                folder: self.folder.clone(),
                name,
            },
            |index| self.file(index),
        );
        self.write(&file, &to);
        let (shown, this) = (file.clone(), cx.weak_entity());
        let work = move || board::change_note(&file.folder, &file.name, &from, &to);
        let done = move |result: Result<(), Error>, window: &mut Window, cx: &mut App| {
            let _ = this.update(cx, |this, cx| {
                let Dyed { name, from, to } = dyed;
                let step = match result {
                    Ok(()) => Some(Step::Swatch(Dyed {
                        name,
                        from: to,
                        to: from,
                    })),
                    Err(error) => {
                        for index in this.cards_of(&shown) {
                            if this.cards[index].text == to {
                                this.cards[index].set_text(from.clone());
                            }
                        }
                        this.warn(tr!("warn-cant-color", error = explain(&error)), cx);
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
}

fn cover_all(folder: &Path, names: Vec<String>, covers: &[CoverFile]) -> Covering {
    let cover = |name: String| {
        let board = folder.join(&name);
        let before = board::change_cover(&board, None, covers);
        let (from, result) = match before {
            Ok(before) => (before, Ok(board::read_cover(&board))),
            Err(error) => (Vec::new(), Err(error)),
        };
        let to = covers.to_vec();
        (Covered { name, from, to }, result)
    };
    names.into_iter().map(cover).collect()
}

pub(super) fn cover_back(folder: &Path, covered: Vec<Covered>) -> Covering {
    let cover = |it: Covered| {
        let board = folder.join(&it.name);
        let result = board::change_cover(&board, Some(&it.from), &it.to);
        let result = result.map(|_| board::read_cover(&board));
        (it, result)
    };
    covered.into_iter().map(cover).collect()
}

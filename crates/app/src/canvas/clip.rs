use std::hash::{BuildHasher, RandomState};
use std::path::{Path, PathBuf};

use board::{
    Carried, CarriedCard, Column, Content, Contents, Copied, End, Error, Line, LineChange, Parcel,
    Where,
};
use gpui_kit::*;

use super::card::Placed;
use super::geometry::{Spot, reading_order};
use super::history::{Changes, Doomed, Moved, Step, Way};
use super::mouse::Grabbed;
use super::{Canvas, Released};
use crate::boards::describe_left;
use crate::i18n::{explain, tr};

const CARD_OFFSET: f64 = 30.0;
const LINE_OFFSET: f64 = 20.0;
const UNSORTED_STEP: f64 = 20.0;

pub(super) const FADED: f32 = 0.45;
const MARK: &str = "mosa-cards";

#[derive(Default)]
pub struct Clip {
    held: Option<Held>,
}

struct Held {
    id: String,
    folder: PathBuf,
    taken: Taken,
    is_cut: bool,
}

impl Clip {
    pub fn forget(&mut self, gone: &Path, cx: &mut Context<Self>) {
        let is_gone = |held: &mut Held| {
            let mut cards = held.taken.cards.iter();
            held.folder.starts_with(gone) || cards.any(|(name, _)| held.folder.join(name) == gone)
        };
        if self.held.take_if(is_gone).is_some() {
            cx.notify();
        }
    }
}

pub(super) struct Mark {
    id: String,
    root: String,
}

impl Mark {
    pub(super) fn read(text: &ClipboardString) -> Option<Self> {
        let (kind, id, root) = text.metadata_json::<(String, String, String)>()?;
        (kind == MARK).then_some(Self { id, root })
    }

    fn write(self, text: String, cx: &App) {
        let mark = (MARK, self.id, self.root);
        cx.write_to_clipboard(ClipboardItem::new_string_with_json_metadata(text, mark));
    }
}

type Brought = Result<(Carried, Result<Contents, Error>), Error>;

pub(super) struct Lifted {
    names: Vec<String>,
    cards: Vec<Placed>,
    columns: Vec<Column>,
    lines: Vec<Line>,
}

pub(super) struct TakenLine {
    line: Line,
    loose: Line,
}

pub(super) struct Taken {
    cards: Vec<(String, Spot)>,
    lines: Vec<TakenLine>,
    corner: Option<Spot>,
}

impl Taken {
    fn parcel(&self, path: Vec<String>, corner: Spot, joins: impl Fn(&Line) -> bool) -> Parcel {
        let cards = self.cards.iter().map(|(name, from_corner)| {
            let spot = corner.moved(from_corner.x, from_corner.y);
            let spot = (spot.x.round() as i64, spot.y.round() as i64);
            (name.clone(), Some(spot))
        });
        let start = self.corner.unwrap_or(corner);
        let lines = self.lines.iter().map(|TakenLine { line, loose }| {
            let chosen = if joins(line) { line } else { loose };
            shifted(chosen, corner.x - start.x, corner.y - start.y).rounded()
        });
        Parcel {
            path,
            cards: cards.collect(),
            lines: lines.collect(),
        }
    }
}

fn in_reading_order<'a>(cards: impl Iterator<Item = &'a Placed>) -> Vec<String> {
    let (names, areas): (Vec<_>, Vec<_>) = cards
        .map(|card| (card.name.clone(), card.drawn_or_guessed_area()))
        .unzip();
    let order = reading_order(&areas).into_iter();
    order.map(|at| names[at].clone()).collect()
}

pub(super) fn shifted(line: &Line, dx: f64, dy: f64) -> Line {
    let mut line = line.clone();
    for end in line.ends_mut() {
        if let End::Loose { x, y } = end {
            let moved = Spot { x: *x, y: *y }.moved(dx, dy);
            (*x, *y) = (moved.x, moved.y);
        }
    }
    line
}

impl Canvas {
    pub fn share_clip(&mut self, clip: Entity<Clip>, cx: &mut Context<Self>) {
        cx.observe(&clip, |_, _, cx| cx.notify()).detach();
        self.clip = clip;
        cx.notify();
    }

    pub(super) fn copy(&mut self, is_cut: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.drop_drag(window, cx);
        let Some(taken) = self.taken() else {
            return self.warn_of_columns(cx);
        };
        self.notice = None;
        let names: Vec<_> = taken.cards.iter().map(|(name, _)| name.as_str()).collect();
        let text = if names.is_empty() {
            " ".into()
        } else {
            names.join("\n")
        };
        let id = format!("{:016x}", RandomState::new().hash_one(0));
        let mark = Mark {
            id: id.clone(),
            root: self.root.to_string_lossy().into_owned(),
        };
        mark.write(text, cx);
        let held = Held {
            id,
            folder: self.folder.clone(),
            taken,
            is_cut,
        };
        self.clip.update(cx, |clip, cx| {
            clip.held = Some(held);
            cx.notify();
        });
        cx.notify();
    }

    pub(super) fn paste_cards(
        &mut self,
        mark: Mark,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if mark.root != self.root.to_string_lossy() {
            let problem = tr!("warn-other-project");
            return self.warn(problem, cx);
        }
        let clip = self.clip.clone();
        let Some(held) = clip.read(cx).held.as_ref().filter(|it| it.id == mark.id) else {
            let problem = tr!("warn-stale-copy");
            return self.warn(problem, cx);
        };
        let is_here = held.folder == self.folder;
        let corner = self.view.to_canvas(self.on_canvas(at));
        let parcel = held
            .taken
            .parcel(self.path_of_board(&held.folder), corner, |line| {
                is_here && self.can_join(line)
            });
        let files: Vec<_> = { parcel.cards.iter() }
            .map(|(name, _)| held.folder.join(name))
            .collect();
        let is_cut = held.is_cut;
        if self.has_conflict_in(files, cx) {
            return;
        }
        if !is_cut {
            return self.copy_in(parcel, "paste", window, cx);
        }
        let held = self.clip.update(cx, |clip, cx| {
            cx.notify();
            clip.held.take()
        });
        if is_here {
            self.move_here(parcel, window, cx);
        } else {
            self.carry_in(parcel, held, window, cx);
        }
    }

    pub(super) fn cancel_cut(&mut self, cx: &mut Context<Self>) {
        self.clip.update(cx, |clip, cx| {
            if clip.held.take_if(|held| held.is_cut).is_some() {
                cx.notify();
            }
        });
    }

    fn cut_out<'a>(&self, cx: &'a App) -> Option<&'a Taken> {
        let held = self.clip.read(cx).held.as_ref()?;
        (held.is_cut && held.folder == self.folder).then_some(&held.taken)
    }

    pub fn is_cut_out(&self, name: &str, cx: &App) -> bool {
        let cut = self.cut_out(cx);
        cut.is_some_and(|cut| cut.cards.iter().any(|(card, _)| card == name))
    }

    pub(super) fn is_cut_line(&self, line: &Line, cx: &App) -> bool {
        let is_cut = |end: &End| end.card().is_some_and(|name| self.is_cut_out(name, cx));
        let own = |cut: &Taken| cut.lines.iter().any(|it| it.line.id == line.id);
        self.cut_out(cx).is_some_and(own) || line.ends().into_iter().all(is_cut)
    }

    fn move_here(&mut self, parcel: Parcel, window: &mut Window, cx: &mut Context<Self>) {
        self.leave(window, cx);
        self.notice = None;
        let gone = parcel
            .cards
            .iter()
            .find(|(name, _)| self.index_of(name).is_none());
        if let Some((name, _)) = gone {
            let error = Error::Gone(name.clone());
            return self.warn(
                tr!("warn-cant", action = "paste", error = explain(&error)),
                cx,
            );
        }
        let ids = self
            .columns
            .iter()
            .map(|column| column.id.clone())
            .collect();
        let columns = self.changed_columns(&ids, |column| {
            let is_cut = |card: &String| parcel.cards.iter().any(|(name, _)| name == card);
            column.cards.retain(|card| !is_cut(card));
        });
        let cards = parcel.cards.iter().filter_map(|(name, spot)| {
            let (x, y) = spot.map(|(x, y)| (x as f64, y as f64))?;
            let from = self.cards[self.index_of(name)?].seat();
            let mut to = from.clone();
            to.spot = Spot { x, y };
            to.place.position = Some((x, y));
            let name = name.clone();
            Some(Moved { name, from, to })
        });
        let lines = parcel.lines.iter().filter_map(|moved| {
            let from = self.line(&moved.id)?.clone();
            let mut to = from.clone();
            (to.from, to.to, to.bend) = (moved.from.clone(), moved.to.clone(), moved.bend);
            (from != to).then(|| LineChange {
                from: Some(from),
                to: Some(to),
            })
        });
        let changes = Changes {
            cards: cards.collect(),
            lines: lines.collect(),
            columns,
            order: None,
        };
        self.selected = parcel.cards.into_iter().map(|(name, _)| name).collect();
        let lines = parcel.lines.into_iter().map(|line| line.id);
        self.selected_lines = lines.filter(|id| self.line(id).is_some()).collect();
        self.put_back(changes, None, window, cx);
    }

    fn carry_in(
        &mut self,
        parcel: Parcel,
        held: Option<Held>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.leave(window, cx);
        self.notice = None;
        self.waits_for_new = true;
        let (root, path, this) = (self.root.clone(), self.path(), cx.weak_entity());
        let work = move || {
            let carried = board::carry_cards(&root, &parcel, &path)?;
            Ok((carried, board::open(&root, &path)))
        };
        let done = move |made: Brought, window: &mut Window, cx: &mut App| {
            let _ = this.update(cx, |this, cx| {
                if made.is_err() {
                    this.clip.update(cx, |clip, cx| {
                        clip.held = clip.held.take().or(held);
                        cx.notify();
                    });
                }
                let step = this.arrived(made, "paste", cx);
                this.finish(None, step, window, cx);
            });
        };
        self.history.start();
        self.saver
            .update(cx, |saver, cx| saver.run(work, done, window, cx));
        cx.notify();
    }

    pub(super) fn drop_on_board(
        &mut self,
        grabbed: Grabbed,
        board: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let cards = grabbed.spots.iter().map(|(index, _)| &self.cards[*index]);
        let names = in_reading_order(cards);
        for (index, spot) in &grabbed.spots {
            self.cards[*index].spot = *spot;
        }
        for line in &grabbed.lines {
            self.show_line(None, Some(line));
        }
        let card = self.index_of(&board).map(|index| &self.cards[index]);
        if let Some(to) = card.and_then(|card| self.destination(card)) {
            self.send_to_board(names, to, window, cx);
        }
    }

    pub(super) fn takes_cards<'a>(
        &self,
        board: &Placed,
        cards: impl IntoIterator<Item = &'a str>,
    ) -> bool {
        let here = self.path();
        let Some(to) = self.destination(board).filter(|to| *to != here) else {
            return false;
        };
        let next = to.strip_prefix(&here[..]).and_then(|inside| inside.first());
        !cards
            .into_iter()
            .any(|card| Some(card) == next.map(String::as_str))
    }

    pub(super) fn boards_to_go(&self) -> Vec<(String, Vec<String>)> {
        let mut parent = self.path();
        let parent = parent
            .pop()
            .map(|_| (tr!("card-parent-board").into(), parent));
        let mut boards = Vec::from_iter(parent);
        let (inside, shortcuts): (Vec<_>, _) = { self.cards.iter() }.partition(|it| it.is_board());
        for card in inside.into_iter().chain::<Vec<_>>(shortcuts) {
            let selected = self.selected.iter().map(String::as_str);
            let is_free = !self.selected.contains(&card.name) && self.takes_cards(card, selected);
            if let Some(to) = self.destination(card).filter(|_| is_free)
                && !boards.iter().any(|(_, path)| *path == to)
            {
                boards.push((card.text.clone(), to));
            }
        }
        boards
    }

    pub(super) fn send_selected(
        &mut self,
        to: Vec<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let names = in_reading_order(self.selected_cards());
        if !names.is_empty() {
            self.send_to_board(names, to, window, cx);
        }
    }

    fn send_to_board(
        &mut self,
        names: Vec<String>,
        to: Vec<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.has_conflict(&names, cx) {
            return;
        }
        self.leave(window, cx);
        self.notice = None;
        let parcel = Parcel {
            path: self.path(),
            cards: names.iter().map(|name| (name.clone(), None)).collect(),
            lines: Vec::new(),
        };
        let lifted = self.lift(names, &[]);
        let (root, path, this) = (self.root.clone(), self.path(), cx.weak_entity());
        let work = move || {
            let carried = board::carry_cards(&root, &parcel, &to)?;
            Ok((carried, board::open(&root, &path)))
        };
        let done = move |made: Brought, window: &mut Window, cx: &mut App| {
            let _ = this.update(cx, |this, cx| {
                let step = match made {
                    Ok((carried, contents)) => {
                        this.show_counts(&contents);
                        this.follow_carried(&carried, cx);
                        Some(Step::Carry(Box::new(carried)))
                    }
                    Err(error) => {
                        this.put_down(lifted, cx);
                        this.warn(tr!("warn-cant-move", error = explain(&error)), cx);
                        None
                    }
                };
                this.finish(None, step, window, cx);
            });
        };
        self.history.start();
        self.saver
            .update(cx, |saver, cx| saver.run(work, done, window, cx));
        cx.notify();
    }

    pub(super) fn show_counts(&mut self, contents: &Result<Contents, Error>) {
        for card in contents.iter().flat_map(|it| &it.cards) {
            let index = self.index_of(&card.name);
            let board = match &card.content {
                Content::Board(board) => Some(board),
                Content::Shortcut(shortcut) => { shortcut.original.as_ref() }.map(|it| &it.board),
                _ => None,
            };
            if let Some(board) = board
                && let Some(look) = index.and_then(|index| self.cards[index].look.as_mut())
            {
                look.count = Some((board.boards, board.cards));
            }
        }
    }

    fn arrived(&mut self, made: Brought, action: &str, cx: &mut Context<Self>) -> Option<Step> {
        match made {
            Ok((carried, contents)) => {
                let names: Vec<_> = carried.cards.iter().map(|it| it.name.clone()).collect();
                self.show_new(&names, &carried.lines, contents, cx);
                self.follow_carried(&carried, cx);
                Some(Step::Carry(Box::new(carried)))
            }
            Err(error) => {
                self.waits_for_new = false;
                self.warn(
                    tr!("warn-cant", action = action, error = explain(&error)),
                    cx,
                );
                None
            }
        }
    }

    fn follow_carried(&mut self, carried: &Carried, cx: &mut Context<Self>) {
        let folder = |path: &[String]| {
            path.iter()
                .fold(self.root.clone(), |it, name| it.join(name))
        };
        let (from, to) = (folder(&carried.from), folder(&carried.path));
        self.follow_moved(&carried.cards, (&from, &to), &carried.left, cx);
    }

    pub(super) fn follow_moved(
        &mut self,
        cards: &[CarriedCard],
        (from, to): (&Path, &Path),
        left: &[Where],
        cx: &mut Context<Self>,
    ) {
        for card in cards {
            self.file_moved(from.join(&card.was), to.join(&card.name), card.is_board, cx);
        }
        if let Some(problem) = describe_left(left) {
            self.warn(problem, cx);
        }
    }

    pub(super) fn carry_back(
        &mut self,
        carried: Box<Carried>,
        way: Way,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let folder = carried
            .path
            .iter()
            .fold(self.root.clone(), |it, name| it.join(name));
        let files = carried.cards.iter().map(|card| folder.join(&card.name));
        if self.has_conflict_in(files.collect(), cx) {
            return self.history.keep(way, Step::Carry(carried));
        }
        let names = carried.cards.iter().map(|card| card.name.clone());
        let lifted =
            (carried.path == self.path()).then(|| self.lift(names.collect(), &carried.lines));
        let (root, path, this) = (self.root.clone(), self.path(), cx.weak_entity());
        let wanted: Vec<_> = carried.cards.iter().map(|card| card.was.clone()).collect();
        let work = move || {
            let back = board::carry_back(&root, &carried)?;
            Ok((back, board::open(&root, &path)))
        };
        let done = move |back: Brought, window: &mut Window, cx: &mut App| {
            let _ = this.update(cx, |this, cx| {
                let leaves = lifted.is_some();
                let step = match back {
                    Ok((back, contents)) => {
                        this.show_counts(&contents);
                        for (card, wanted) in back.cards.iter().zip(&wanted) {
                            if card.name != *wanted {
                                if !leaves {
                                    let path = this.path();
                                    this.history.renamed(way, &path, wanted, &card.name);
                                }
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
                        }
                        if !leaves {
                            this.show_returned(&back, contents, window, cx);
                        }
                        this.follow_carried(&back, cx);
                        Some(Step::Carry(Box::new(back)))
                    }
                    Err(error) => {
                        if let Some(lifted) = lifted {
                            this.put_down(lifted, cx);
                        }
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

    pub(super) fn lift(&mut self, names: Vec<String>, ids: &[String]) -> Lifted {
        let columns = self.columns.clone();
        let mut cards = Vec::new();
        for name in &names {
            self.selected.remove(name);
            self.players.forget(name);
            let index = self.index_of(name);
            self.forget_card(name);
            cards.extend(index.map(|index| self.cards.remove(index)));
        }
        let is_gone =
            |line: &mut Line| ids.contains(&line.id) || names.iter().any(|name| line.touches(name));
        let lines: Vec<_> = self.lines.extract_if(.., is_gone).collect();
        for line in &lines {
            self.selected_lines.remove(&line.id);
        }
        Lifted {
            names,
            cards,
            columns,
            lines,
        }
    }

    pub(super) fn put_down(&mut self, lifted: Lifted, cx: &mut Context<Self>) {
        self.cards.extend(lifted.cards);
        self.lines.extend(lifted.lines);
        self.take_back(&lifted.columns, &lifted.names);
        cx.emit(Released);
    }

    fn show_returned(
        &mut self,
        back: &Carried,
        contents: Result<Contents, Error>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.drag.is_some() || self.is_occupied() {
            self.drop_drag(window, cx);
            self.stop_editing(window, cx);
        }
        match contents {
            Ok(Contents {
                cards,
                mut columns,
                lines,
                ..
            }) => {
                let names: Vec<_> = back.cards.iter().map(|card| card.name.clone()).collect();
                self.show_again(cards, &names);
                columns.retain(|column| self.column(&column.id).is_some());
                self.take_back(&columns, &names);
                let lines = lines.into_iter();
                self.lines
                    .extend(lines.filter(|line| back.lines.contains(&line.id)));
            }
            Err(error) => self.warn(tr!("warn-unread", error = explain(&error)), cx),
        }
    }

    fn taken(&self) -> Option<Taken> {
        let chosen: Vec<_> = self.selected_cards().collect();
        let comes = |end: &End| {
            let name = end.card();
            name.is_some_and(|name| chosen.iter().any(|card| card.name == name))
        };
        let own = self
            .chosen_lines()
            .filter(|line| !line.ends().into_iter().all(comes));
        let lines: Vec<_> = own
            .filter_map(|line| {
                let hits = line.ends().map(|end| !end.is_loose() && !comes(end));
                Some(TakenLine {
                    loose: self.loosened(line, hits)?,
                    line: line.clone(),
                })
            })
            .collect();
        if chosen.is_empty() && lines.is_empty() {
            return None;
        }
        let is_placed = |card: &&&Placed| !card.is_in_tray();
        let mut spots: Vec<_> = chosen.iter().filter(is_placed).map(|it| it.spot).collect();
        if chosen.is_empty() {
            let ends = lines.iter().flat_map(|it| it.loose.ends());
            spots.extend(ends.filter_map(|end| match end {
                End::Loose { x, y } => Some(Spot { x: *x, y: *y }),
                _ => None,
            }));
        }
        let corner = spots.into_iter().reduce(|a, b| Spot {
            x: a.x.min(b.x),
            y: a.y.min(b.y),
        });
        let mut unsorted = 0.0;
        let cards = chosen.iter().map(|card| {
            let from_corner = match corner {
                Some(corner) if !card.is_in_tray() => card.spot.moved(-corner.x, -corner.y),
                _ => {
                    let step = unsorted * UNSORTED_STEP;
                    unsorted += 1.0;
                    Spot { x: step, y: step }
                }
            };
            (card.name.clone(), from_corner)
        });
        Some(Taken {
            cards: cards.collect(),
            lines,
            corner,
        })
    }

    fn can_join(&self, line: &Line) -> bool {
        line.ends().into_iter().all(|end| {
            end.card().is_none_or(|name| self.index_of(name).is_some())
                && end.column().is_none_or(|id| self.column(id).is_some())
        })
    }

    pub(super) fn duplicate(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.drop_drag(window, cx);
        let Some(taken) = self.taken() else {
            return self.warn_of_columns(cx);
        };
        let offset = if taken.cards.is_empty() {
            LINE_OFFSET
        } else {
            CARD_OFFSET
        };
        let middle = || self.view.to_canvas(self.on_canvas(self.center()));
        let corner = taken.corner.map(|corner| corner.moved(offset, offset));
        let parcel = taken.parcel(self.path(), corner.unwrap_or_else(middle), |line| {
            self.can_join(line)
        });
        self.copy_in(parcel, "duplicate", window, cx);
    }

    fn warn_of_columns(&mut self, cx: &mut Context<Self>) {
        if !self.selected_columns.is_empty() {
            self.warn(tr!("warn-columns"), cx);
        }
    }

    fn copy_in(
        &mut self,
        parcel: Parcel,
        action: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.leave(window, cx);
        self.notice = None;
        self.waits_for_new = true;
        let (root, path, this) = (self.root.clone(), self.path(), cx.weak_entity());
        let work = move || {
            let copied = board::copy_cards(&root, &parcel, &path)?;
            Ok((copied, board::open(&root, &path)))
        };
        type Made = Result<(Copied, Result<Contents, Error>), Error>;
        let done = move |made: Made, window: &mut Window, cx: &mut App| {
            let _ = this.update(cx, |this, cx| {
                let step = match made {
                    Ok((Copied { cards, lines, left }, contents)) => {
                        this.show_new(&cards, &lines, contents, cx);
                        if let Some(problem) = describe_left(&left) {
                            this.warn(problem, cx);
                        }
                        Some(Step::Trash(Doomed {
                            cards,
                            lines,
                            ..Doomed::default()
                        }))
                    }
                    Err(error) => {
                        this.waits_for_new = false;
                        this.warn(
                            tr!("warn-cant", action = action, error = explain(&error)),
                            cx,
                        );
                        None
                    }
                };
                this.finish(None, step, window, cx);
            });
        };
        self.history.start();
        self.saver
            .update(cx, |saver, cx| saver.run(work, done, window, cx));
        cx.notify();
    }

    pub(super) fn show_new(
        &mut self,
        names: &[String],
        ids: &[String],
        contents: Result<Contents, Error>,
        cx: &mut Context<Self>,
    ) {
        match contents {
            Ok(Contents { cards, lines, .. }) => {
                let cards = cards.into_iter().filter(|it| names.contains(&it.name));
                self.cards.extend(cards.map(Placed::new));
                self.lines
                    .extend(lines.into_iter().filter(|it| ids.contains(&it.id)));
            }
            Err(error) => self.warn(tr!("warn-unread", error = explain(&error)), cx),
        }
        if std::mem::take(&mut self.waits_for_new) {
            self.selected = names.iter().cloned().collect();
            self.selected_lines = ids.iter().cloned().collect();
        }
    }
}

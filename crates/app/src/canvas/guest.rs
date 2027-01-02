use std::path::PathBuf;

use board::search::Place;
use board::{Contents, Dropped, Error, Returned, Trashed};
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::card::{BOARD_TILE, Placed};
use super::draw::{card_box, draw_compact, draw_picture};
use super::files::draw_link;
use super::history::{Landing, Step, Way};
use super::naming::board_names;
use super::tray::DROP_OFFSET;
use super::{Canvas, SAME_HEIGHT, TrashedCard};
use crate::boards::{DRAG_START, describe_left, is_missing};
use crate::canvas::caption::draw_caption;
use crate::i18n::{explain, tr};
use crate::images::Want;

pub struct Untrashed(pub Option<SharedString>);

impl EventEmitter<Untrashed> for Canvas {}

pub(super) struct Guest {
    id: String,
    card: Placed,
    file: PathBuf,
    pressed_at: Point<Pixels>,
    cursor: Point<Pixels>,
    is_dragged: bool,
}

type Landed = Result<(Dropped, Result<Contents, Error>), Error>;

impl Canvas {
    pub fn press_guest(&mut self, trashed: &Trashed, at: Point<Pixels>, cx: &mut Context<Self>) {
        let card = Placed::new(trashed.card.clone());
        if let Some(link) = card.link.clone() {
            self.read_preview(link, cx);
        }
        self.guest = Some(Guest {
            id: trashed.id.clone(),
            card,
            file: trashed.file(&self.root),
            pressed_at: at,
            cursor: at,
            is_dragged: false,
        });
    }

    pub fn has_guest(&self) -> bool {
        self.guest.is_some()
    }

    pub fn drag_guest(&mut self, at: Point<Pixels>, cx: &mut Context<Self>) {
        if let Some(guest) = &mut self.guest {
            guest.cursor = at;
            guest.is_dragged |= (at - guest.pressed_at).magnitude() > DRAG_START;
            cx.notify();
        }
    }

    pub fn drop_guest(&mut self, cx: &mut Context<Self>) -> bool {
        let guest = self.guest.take();
        cx.notify();
        guest.is_some_and(|guest| guest.is_dragged)
    }

    pub fn land_guest(
        &mut self,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<String> {
        self.drag_guest(at, cx);
        let guest = self.guest.take_if(|guest| guest.is_dragged)?;
        if !self.bounds.contains(&at) {
            return None;
        }
        self.leave(window, cx);
        self.focus(window, cx);
        self.waits_for_new = true;
        let spot = self.view.to_canvas(self.on_canvas(at));
        let place = |length: f64| (length - DROP_OFFSET).round() as i64;
        let landing = Landing {
            id: guest.id.clone(),
            title: if guest.card.is_board() {
                guest.card.text
            } else {
                guest.card.name.clone()
            },
            name: guest.card.name,
            spot: (place(spot.x), place(spot.y)),
        };
        self.land(landing, None, window, cx);
        Some(guest.id)
    }

    pub(super) fn land(
        &mut self,
        Landing {
            id,
            name,
            title,
            spot,
        }: Landing,
        way: Option<Way>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (root, path, this) = (self.root.clone(), self.path(), cx.weak_entity());
        let work = move || {
            let dropped = board::restore_at(&root, &id, &path, spot)?;
            Ok((dropped, board::open(&root, &path)))
        };
        let done = move |landed: Landed, window: &mut Window, cx: &mut App| {
            let _ = this.update(cx, |this, cx| {
                let step = match landed {
                    Ok((dropped, contents)) => {
                        this.show_landed(&name, &dropped, contents, way, cx);
                        cx.emit(Untrashed(None));
                        Some(Step::Return(Box::new(dropped)))
                    }
                    Err(error) => {
                        this.waits_for_new = false;
                        let problem = if is_missing(&error) {
                            tr!("warn-cant-restore-here", card = title)
                        } else {
                            tr!("warn-cant-restore", card = title, error = explain(&error))
                        };
                        cx.emit(Untrashed(Some(problem)));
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

    fn show_landed(
        &mut self,
        name: &str,
        dropped: &Dropped,
        contents: Result<Contents, Error>,
        way: Option<Way>,
        cx: &mut Context<Self>,
    ) {
        if dropped.name != name {
            if let Some(way) = way {
                let path = self.path();
                self.history.renamed(way, &path, name, &dropped.name);
            }
            if !board_names(&contents).contains(&dropped.name) {
                self.warn(
                    tr!("warn-renamed", name = name, new = dropped.name.as_str()),
                    cx,
                );
            }
        }
        let lines = contents.iter().flat_map(|contents| &contents.lines);
        let lines = lines.filter(|line| line.touches(&dropped.name));
        let ids: Vec<_> = lines.map(|line| line.id.clone()).collect();
        self.cards.retain(|card| card.name != dropped.name);
        self.lines.retain(|line| !ids.contains(&line.id));
        self.show_new(std::slice::from_ref(&dropped.name), &ids, contents, cx);
        if way.is_none() {
            self.selected_lines.clear();
        }
        if let Some(problem) = describe_left(&dropped.left) {
            self.warn(problem, cx);
        }
    }

    pub(super) fn return_guest(
        &mut self,
        dropped: Box<Dropped>,
        way: Way,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.has_conflict(std::slice::from_ref(&dropped.name), cx) {
            return self.history.keep(way, Step::Return(dropped));
        }
        let title = board::board_title(&self.folder.join(&dropped.name));
        let lifted = self.lift(vec![dropped.name.clone()], &[]);
        let (root, path) = (self.root.clone(), self.path());
        let (file, this) = (self.folder.join(&dropped.name), cx.weak_entity());
        let work = move || {
            let returned = board::undo_restore_at(&root, &path, &dropped);
            (dropped, returned)
        };
        let done = move |(dropped, returned): (Box<Dropped>, Result<Returned, Error>),
                         window: &mut Window,
                         cx: &mut App| {
            let _ = this.update(cx, |this, cx| {
                let step = match returned {
                    Ok(Returned { id, left }) => {
                        if let Some(problem) = describe_left(&left) {
                            this.warn(problem, cx);
                        }
                        this.clip.update(cx, |clip, cx| clip.forget(&file, cx));
                        cx.emit(TrashedCard(file));
                        Some(Step::Land(Landing {
                            id,
                            name: dropped.name,
                            title,
                            spot: dropped.spot,
                        }))
                    }
                    Err(error) => {
                        this.put_down(lifted, cx);
                        this.warn(
                            tr!("warn-cant", action = "undo", error = explain(&error)),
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
    }

    pub(super) fn want_guest(&self, scale: f64) -> Option<Want> {
        let Guest { card, file, .. } = self.guest.as_ref()?;
        let scale = self.view.zoom * scale;
        if card.link.is_some() {
            return self.want_preview(card, scale);
        }
        card.want(file.clone(), BOARD_TILE, scale)
    }

    pub(super) fn is_dragging_guest(&self) -> bool {
        self.guest.as_ref().is_some_and(|guest| guest.is_dragged)
    }

    pub fn render_guest(&self, cx: &Context<Self>) -> Option<impl IntoElement + use<>> {
        let guest = self.guest.as_ref().filter(|guest| guest.is_dragged)?;
        let (card, zoom) = (&guest.card, self.view.zoom);
        let picture = || {
            let file = card.picture_file(guest.file.clone());
            self.images.read(cx).picture(&file)
        };
        let drawn = if card.is_compact() {
            let name = card.title().to_string().into_any_element();
            draw_compact(card, picture(), name, None, false, zoom, cx)
        } else if card.image.is_some() {
            let caption = draw_caption(card, zoom, cx);
            draw_picture(card, picture(), caption, false, zoom, cx)
        } else if let Some(link) = &card.link {
            draw_link(card, link, self.preview_picture(card, cx), zoom, cx)
        } else if let Some(file) = card.file.as_ref().filter(|_| card.is_audio()) {
            self.render_player(card, file, cx)
        } else {
            card_box(card, None, zoom, cx)
        };
        let this = cx.entity();
        let measure = canvas(
            move |bounds, window, cx| {
                this.update(cx, |this, cx| {
                    let height = f64::from(bounds.size.height) / zoom;
                    if let Some(guest) = &mut this.guest
                        && (guest.card.drawn_height - height).abs() > SAME_HEIGHT
                    {
                        guest.card.drawn_height = height;
                        cx.on_next_frame(window, |_, _, cx| cx.notify());
                    }
                });
            },
            |_, _, _, _| {},
        );
        let place = || Place::Card(card.name.clone());
        let corner = guest.cursor - point(px(1.), px(1.)) * (DROP_OFFSET * zoom) as f32;
        Some(
            div()
                .id("guest")
                .test_support()
                .absolute()
                .left(corner.x)
                .top(corner.y)
                .child(drawn)
                .children(self.render_badge(place(), card.badge_area(), &card.place.tags, cx))
                .children(self.render_bubble(
                    place(),
                    card.comment_bubble(),
                    card.place.comment.as_ref(),
                    cx,
                ))
                .children(self.render_padlock(card.padlock(), cx))
                .child(measure.absolute().size_full())
                .child(div().absolute().inset(px(-20.)).occlude()),
        )
    }
}

use std::collections::HashSet;
use std::mem;
use std::path::PathBuf;

use board::{Content, Contents, Error, Retitled, Shift, Titled};
use gpui_kit::component::ActiveTheme;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::card::BOARD_NAME_SIZE;
use super::history::{Step, Way};
use super::pan::keep_presses;
use super::sheet::new_name;
use super::{CARET_WIDTH, CLICK_DISTANCE, Canvas, DOUBLE_CLICK_WAIT, RenamedBoard};
use crate::boards::describe_left;
use crate::i18n::{explain, tr};
use crate::icons;
use crate::note::LINE_HEIGHT;

impl Canvas {
    pub(super) fn is_naming(&self, index: usize) -> bool {
        self.naming
            .as_ref()
            .is_some_and(|naming| naming.index == index)
    }

    fn click_name(
        &mut self,
        name: String,
        event: &ClickEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let ClickEvent::Mouse(MouseClickEvent { down, up }) = event else {
            return;
        };
        let distance = (up.position - down.position).magnitude();
        if !mem::take(&mut self.may_name) || distance > CLICK_DISTANCE {
            return;
        }
        self.naming_soon = Some(cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(DOUBLE_CLICK_WAIT).await;
            let _ = this.update_in(cx, |this, window, cx| {
                if let Some(index) = this.index_of(&name) {
                    this.start_naming(index, window, cx);
                }
            });
        }));
    }

    pub(super) fn start_naming(
        &mut self,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let name = self.cards[index].title().to_string();
        let field = cx.new(|cx| {
            let mut field = InputState::new(window, cx);
            field.set_value(name, window, cx);
            field.focus(window, cx);
            field.select_all(window, cx);
            field
        });
        let enter = cx.subscribe_in(&field, window, |this, _, event, window, cx| match event {
            InputEvent::PressEnter { .. } => this.stop_editing(window, cx),
            InputEvent::Change => cx.notify(),
            _ => {}
        });
        self.naming = Some(Naming {
            index,
            field,
            _enter: enter,
        });
        cx.notify();
    }

    pub(super) fn rename(
        &mut self,
        index: usize,
        typed: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let typed = typed.trim().to_string();
        let from = self.cards[index].name.clone();
        let is_first = self.unnamed.take_if(|name| *name == from).is_some();
        if self.cards[index].is_document() {
            let file = self.file(index);
            if let Some(typed) = new_name(&file.name, &typed) {
                self.send_title(file, typed, None, window, cx);
            }
        } else if is_first {
            let typed = if typed.is_empty() {
                self.cards[index].text.clone()
            } else {
                typed
            };
            self.send_name(from, typed, Dress::First, None, window, cx);
        } else if !typed.is_empty() && typed != self.cards[index].text {
            self.send_name(from, typed, Dress::Keep, None, window, cx);
        }
    }

    pub(super) fn send_name(
        &mut self,
        from: String,
        typed: String,
        dress: Dress,
        way: Option<Way>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(card) = self.cards.iter_mut().find(|card| card.name == from) else {
            return;
        };
        let was = mem::replace(&mut card.text, typed.clone());
        card.is_renaming = true;
        let wanted = match &dress {
            Dress::Back(to, _) => to.folder.clone(),
            Dress::Keep | Dress::First => None,
        };
        let is_first = matches!(dress, Dress::First);
        let (root, path, this) = (self.root.clone(), self.path(), cx.weak_entity());
        let work = {
            let (from, typed) = (from.clone(), typed.clone());
            move || match dress {
                Dress::Keep => {
                    let to = Titled {
                        title: Some(typed),
                        folder: None,
                    };
                    let retitled = board::retitle_board(&root, &path, &from, &to, None)?;
                    Ok((retitled, None))
                }
                Dress::First => {
                    let (icon, color) = (icons::choose(&typed), icons::pastel());
                    let named = board::title_board(&root, &path, &from, &typed, icon, color)?;
                    Ok((named.0, Some(Box::new(named.1))))
                }
                Dress::Back(to, mut look) => {
                    if let Some(look) = &mut look {
                        look.name.clone_from(&from);
                    }
                    let retitled = board::retitle_board(&root, &path, &from, &to, look.as_deref())?;
                    Ok((retitled, look))
                }
            }
        };
        type Named = (Retitled, Option<Box<Shift>>);
        let done = move |named: Result<Named, Error>, window: &mut Window, cx: &mut App| {
            let _ = this.update(cx, |this, cx| {
                let (retitled, look) = match named {
                    Ok(named) => named,
                    Err(error) => {
                        let problem = tr!(
                            "warn-cant-rename",
                            name = typed.to_string(),
                            error = explain(&error)
                        );
                        this.warn(problem, cx);
                        if let Some(card) = this.cards.iter_mut().find(|card| card.name == from) {
                            card.text = was;
                            card.is_renaming = false;
                        }
                        if let Some((way, wanted)) = way.zip(wanted) {
                            this.history.renamed(way, &this.path(), &wanted, &from);
                        }
                        if is_first {
                            this.unnamed = Some(from);
                        }
                        return this.finish(way, None, window, cx);
                    }
                };
                this.retitled_board(&from, &retitled, cx);
                let Retitled {
                    folder: name,
                    title,
                    before,
                    ..
                } = retitled;
                if let Some(look) = &look {
                    this.dress(&name, look);
                    this.unnamed = (way == Some(Way::Undo)).then(|| name.clone());
                }
                let look = look.filter(|look| look.from != look.to);
                if let Some((way, wanted)) = way.zip(wanted)
                    && name != wanted
                {
                    this.history.renamed(way, &this.path(), &wanted, &name);
                }
                let has_step = name != from || title != was || look.is_some();
                let step = has_step.then_some(Step::Retitle {
                    name,
                    to: before,
                    look: look.map(|look| {
                        Box::new(Shift {
                            name: look.name,
                            from: look.to,
                            to: look.from,
                        })
                    }),
                });
                this.finish(way, step, window, cx);
            });
        };
        self.history.start();
        self.saver
            .update(cx, |saver, cx| saver.run(work, done, window, cx));
    }

    fn dress(&mut self, name: &str, Shift { from, to, .. }: &Shift) {
        if let Some(card) = self.cards.iter_mut().find(|card| card.name == name) {
            let mut seat = card.seat();
            if from.icon != to.icon {
                seat.place.icon = to.icon.clone();
            }
            if from.color != to.color {
                seat.place.color = to.color;
            }
            card.sit(&seat);
        }
    }

    fn retitled_board(&mut self, from: &str, retitled: &Retitled, cx: &mut Context<Self>) {
        let Retitled {
            folder: name,
            title,
            left,
            ..
        } = retitled;
        if let Some(problem) = describe_left(left) {
            self.warn(problem, cx);
        }
        if let Some(card) = self.cards.iter_mut().find(|card| card.name == from) {
            card.text.clone_from(title);
            card.is_renaming = false;
        }
        let (before, after) = (self.folder.join(from), self.folder.join(name));
        if name == from {
            cx.emit(RenamedBoard { before, after });
        } else {
            self.swap_name(from, name);
            self.file_moved(before, after, true, cx);
        }
        cx.notify();
    }

    pub(super) fn swap_name(&mut self, from: &str, to: &str) {
        if let Some(card) = self.cards.iter_mut().find(|card| card.name == from) {
            card.name = to.into();
        }
        let ends = self.lines.iter_mut().flat_map(board::Line::ends_mut);
        ends.for_each(|end| end.rename(from, to));
        let columns = self.columns.iter_mut();
        columns.for_each(|column| column.rename(from, to));
        if self.selected.remove(from) {
            self.selected.insert(to.into());
        }
    }

    pub(super) fn file_moved(
        &mut self,
        before: PathBuf,
        after: PathBuf,
        is_board: bool,
        cx: &mut Context<Self>,
    ) {
        self.saver
            .update(cx, |saver, _| saver.moved(&before, &after));
        self.follow_sources(&before, &after);
        self.clip.update(cx, |clip, cx| clip.forget(&before, cx));
        if is_board {
            cx.emit(RenamedBoard { before, after });
        }
    }

    pub(super) fn render_name(&self, index: usize, cx: &Context<Self>) -> AnyElement {
        let scaled = |length: f64| px((length * self.view.zoom) as f32);
        let naming = self.naming.as_ref().filter(|naming| naming.index == index);
        let card = self.cards[index].name.clone();
        let pressed = card.clone();
        let name = div()
            .id("name")
            .flex_none()
            .whitespace_nowrap()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event, window, cx| this.press(&pressed, event, window, cx)),
            );
        if self.cards[index].is_shortcut() {
            let name = div().min_w_0().truncate();
            return name
                .child(self.cards[index].text.clone())
                .into_any_element();
        }
        let Some(naming) = naming else {
            return name
                .child(self.cards[index].title().to_string())
                .on_click(cx.listener(move |this, event, window, cx| {
                    this.click_name(card.clone(), event, window, cx);
                }))
                .into_any_element();
        };
        let paper = cx.theme().background;
        let edge = BoxShadow::new(px(0.), px(0.), paper).spread_radius(scaled(3.0));
        let field = Input::new(&naming.field)
            .id("board-name")
            .aria_label(if self.cards[index].is_document() {
                tr!("card-document-name")
            } else {
                tr!("card-board-name")
            })
            .appearance(false)
            .p_0()
            .text_center()
            .text_size(scaled(BOARD_NAME_SIZE))
            .line_height(scaled(LINE_HEIGHT));
        keep_presses(name)
            .relative()
            .h(scaled(LINE_HEIGHT))
            .min_w(scaled(LINE_HEIGHT))
            .px(CARET_WIDTH)
            .bg(paper)
            .shadow(vec![edge])
            .child(div().invisible().child(naming.field.read(cx).value()))
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .child(Styled::h(field, scaled(LINE_HEIGHT))),
            )
            .into_any_element()
    }
}

pub(super) fn board_names(contents: &Result<Contents, Error>) -> HashSet<String> {
    let cards = contents.iter().flat_map(|contents| &contents.cards);
    let boards = cards.filter(|card| matches!(card.content, Content::Board(_)));
    boards.map(|card| card.name.clone()).collect()
}

pub(super) struct Naming {
    pub(super) index: usize,
    pub(super) field: Entity<InputState>,
    _enter: Subscription,
}

pub(super) enum Dress {
    Keep,
    First,
    Back(Titled, Option<Box<Shift>>),
}

use board::Height;
use gpui_kit::component::ActiveTheme;
use gpui_kit::component::button::Button;
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::mouse::{Action, Pressed};
use super::naming::Naming;
use super::sheet::Title;
use super::{Canvas, FollowLink};
use crate::boards::is_missing;
use crate::i18n::tr;
use crate::note::Print;
use crate::note::editor::{Editor, Follow};
use crate::saver::File;
use crate::toolbar::format_bar::TextEdit;

const HOME: &str = "Home";
const CARET_MARGIN: Pixels = px(24.);

pub(super) struct Editing {
    pub(super) index: usize,
    pub(super) editor: Entity<Editor>,
    pub(super) moves: usize,
    may_grow: bool,
    pub(super) title: Option<Title>,
    pub(super) _moves: Subscription,
    _follows: Subscription,
}

impl Canvas {
    pub fn finish_editing(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.stop_marking(None, cx);
        self.menu = None;
        self.drop_drag(window, cx);
        self.stop_editing(window, cx);
    }

    pub fn edit_text(&mut self, edit: TextEdit, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(editing) = &self.editing {
            let editor = editing.editor.clone();
            editor.update(cx, |editor, cx| editor.apply(edit, window, cx));
        }
    }

    pub fn link_text(&mut self, typed: &str, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(editing) = &self.editing {
            let editor = editing.editor.clone();
            editor.update(cx, |editor, cx| editor.set_link(typed, window, cx));
        }
    }

    pub fn link_board(&mut self, to: &[String], window: &mut Window, cx: &mut Context<Self>) {
        let url = board::board_link(&self.text_path(), to);
        let titles = board::read_titles(&self.root, to);
        let name = titles.last().map_or(HOME, String::as_str);
        if let Some(editing) = &self.editing {
            let editor = editing.editor.clone();
            editor.update(cx, |editor, cx| editor.link_board(name, &url, window, cx));
        }
    }

    pub fn focus_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(editing) = &self.editing {
            let editor = editing.editor.clone();
            editor.update(cx, |editor, cx| editor.focus(window, cx));
        }
    }

    pub(super) fn write(&mut self, file: &File, text: &str) {
        for index in self.cards_of(file) {
            if self.cards[index].text != text {
                self.cards[index].set_text(text.into());
            }
        }
    }

    fn text_path(&self) -> Vec<String> {
        let editing = self.editing.as_ref();
        editing.map_or_else(
            || self.path(),
            |it| self.path_of_board(&self.file(it.index).folder),
        )
    }

    pub(super) fn is_editing(&self, index: usize) -> bool {
        self.editing
            .as_ref()
            .is_some_and(|editing| editing.index == index)
    }

    pub(super) fn open_note(
        &mut self,
        index: usize,
        at: Option<Point<Pixels>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let edit = move |this: &mut Self, index, window: &mut Window, cx: &mut Context<Self>| {
            this.edit(index, at, window, cx);
        };
        self.opening = self.read_note(index, edit, window, cx);
    }

    pub(super) fn check_task(
        &mut self,
        index: usize,
        at: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let shown = self.cards[index].text.clone();
        let check =
            move |this: &mut Self, index: usize, window: &mut Window, cx: &mut Context<Self>| {
                let mut text = this.cards[index].text.clone();
                if text != shown {
                    return;
                }
                let mark = if &text[at..=at] == " " { "x" } else { " " };
                text.replace_range(at..=at, mark);
                let file = this.file(index);
                this.write(&file, &text);
                this.saver
                    .update(cx, |saver, cx| saver.save_text(&file, text, window, cx));
                cx.notify();
            };
        if let Some(reading) = self.read_note(index, check, window, cx) {
            reading.detach();
        }
    }

    pub(super) fn read_note(
        &mut self,
        index: usize,
        then: impl FnOnce(&mut Self, usize, &mut Window, &mut Context<Self>) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Task<()>> {
        let (file, name) = (self.file(index), self.cards[index].name.clone());
        let work = self
            .saver
            .update(cx, |saver, cx| saver.wait_for_work(window, cx));
        if work.is_none() && self.saver.read(cx).is_busy_with(&file) {
            self.catch_up(cx);
            then(self, index, window, cx);
            return None;
        }
        Some(cx.spawn_in(window, async move |this, cx| {
            if let Some(work) = work {
                let _ = work.recv().await;
            }
            let shown = |this: &Self, cx: &App| {
                let is_busy = this.saver.read(cx).is_busy_with(&file);
                let card = this.index_of(&name).map(|index| &this.cards[index]);
                (is_busy, card.map(|card| card.text.clone()))
            };
            let note = loop {
                let Ok((is_busy, before)) = this.read_with(cx, shown) else {
                    return;
                };
                if is_busy {
                    break None;
                }
                let reading = cx.background_spawn({
                    let file = file.clone();
                    async move { board::read_note(&file.folder, &file.name) }
                });
                let note = reading.await;
                let now = this.read_with(cx, shown);
                if now.is_ok_and(|now| now == (false, before)) {
                    break Some(note);
                }
            };
            let _ = this.update_in(cx, |this, window, cx| {
                let Some(index) = this.index_of(&name) else {
                    this.opening = None;
                    return;
                };
                match note {
                    None => {
                        this.catch_up(cx);
                        then(this, index, window, cx);
                    }
                    Some(Ok(note)) => {
                        this.write(&file, note.text());
                        this.saver.update(cx, |saver, _| saver.opened(file, note));
                        then(this, index, window, cx);
                    }
                    Some(Err(error)) => {
                        let name = file.name;
                        this.notice = Some(tr!(
                            "warn-cant-edit",
                            note = name,
                            error = error.to_string()
                        ));
                    }
                }
                cx.notify();
            });
        }))
    }

    pub(super) fn edit(
        &mut self,
        index: usize,
        at: Option<Point<Pixels>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let card = &self.cards[index];
        let (file, saver) = (self.file(index), self.saver.clone());
        let is_sheet = card.is_document();
        let print = if is_sheet {
            Print::DOCUMENT
        } else {
            card.print()
        };
        let editor = cx.new(|cx| Editor::new(file, &card.text, print, saver, window, cx));
        if at.is_none() && !is_sheet && !editor.read(cx).page().is_only_a_table() {
            editor.update(cx, |editor, cx| editor.select_all(cx));
        }
        let moves = cx.observe_in(&editor, window, |this, editor, window, cx| {
            let moves = editor.read(cx).moves();
            if let Some(editing) = &mut this.editing
                && editing.moves != moves
            {
                editing.moves = moves;
                if editing.title.is_none() {
                    let index = editing.index;
                    this.show_typed(index, editor.read(cx).text());
                }
                cx.notify();
                Self::after_layout(window, cx, |this, window, cx| {
                    if this.grow_note(window, cx) {
                        Self::after_layout(window, cx, Self::show_caret);
                    } else {
                        this.show_caret(window, cx);
                    }
                });
            }
        });
        let follows = cx.subscribe(&editor, |this, _, Follow(url), cx| {
            if let Some(index) = this.editing.as_ref().map(|it| it.index) {
                this.follow(index, url, cx);
            }
        });
        self.editing = Some(Editing {
            index,
            editor,
            moves: 0,
            may_grow: false,
            title: is_sheet.then(|| self.title(index, window, cx)),
            _moves: moves,
            _follows: follows,
        });
        Self::after_layout(window, cx, move |this, window, cx| {
            let fits = !this.is_cut(cx);
            if let Some(editing) = &mut this.editing
                && editing.title.is_none()
            {
                editing.may_grow = fits;
                if let Some(at) = at {
                    let editor = editing.editor.clone();
                    editor.update(cx, |editor, cx| editor.go_to(at, window, cx));
                }
            }
        });
        cx.notify();
    }

    fn show_typed(&mut self, index: usize, text: &str) {
        for other in self.cards_of(&self.file(index)) {
            if other != index && self.cards[other].text != text {
                self.cards[other].set_text(text.into());
            }
        }
    }

    pub(super) fn is_cut(&self, cx: &App) -> bool {
        let Some(editing) = &self.editing else {
            return false;
        };
        let height = self.cards[editing.index].text_height();
        let content = f64::from(editing.editor.read(cx).page().height());
        height.is_some_and(|height| content > height * self.view.zoom + 1.0)
    }

    fn grow_note(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(editing) = &self.editing else {
            return false;
        };
        let (index, editor) = (editing.index, editing.editor.clone());
        let is_changed = editor.read(cx).text() != self.cards[index].text;
        if !editing.may_grow || !is_changed || !self.is_cut(cx) {
            return false;
        }
        self.cards[index].height = None;
        self.resize(index, None, Some(Height::Auto), window, cx);
        cx.notify();
        true
    }

    pub(super) fn stop_editing(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.opening = None;
        self.notice = None;
        self.waits_for_new = false;
        self.naming_soon = None;
        self.link_form = None;
        if let Some(Naming { index, field, .. }) = self.naming.take() {
            let typed = field.read(cx).value();
            self.rename(index, &typed, window, cx);
            self.focus.focus(window, cx);
        }
        self.stop_captioning(window, cx);
        self.stop_commenting(window, cx);
        self.reading = None;
        self.showing_copies = None;
        self.stop_labeling(window, cx);
        self.stop_titling(window, cx);
        if let Some(Editing {
            index,
            editor,
            title,
            ..
        }) = self.editing.take()
        {
            editor.update(cx, |editor, cx| editor.save(window, cx));
            let text = editor.read(cx).text().to_string();
            self.write(&self.file(index), &text);
            self.focus.focus(window, cx);
            if let Some(typed) = title.and_then(|title| self.typed_title(index, &title, cx)) {
                self.send_title(self.file(index), typed, None, window, cx);
            }
        }
        self.release(cx);
        cx.notify();
    }

    fn keep_mine(&mut self, file: &File, window: &mut Window, cx: &mut Context<Self>) {
        match self.sheet_of(file) {
            Some(editor) => editor.update(cx, |editor, cx| editor.save(window, cx)),
            None => self.stop_editing(window, cx),
        }
        self.saver
            .update(cx, |saver, cx| saver.keep_mine(file, window, cx));
    }

    fn use_file(&mut self, file: File, window: &mut Window, cx: &mut Context<Self>) {
        if self.sheet_of(&file).is_none() {
            self.stop_editing(window, cx);
        }
        let reading = cx.background_spawn(async move {
            let note = board::read_note(&file.folder, &file.name);
            (file, note)
        });
        self.opening = Some(cx.spawn_in(window, async move |this, cx| {
            let (file, note) = reading.await;
            let _ = this.update_in(cx, |this, window, cx| {
                match note {
                    Ok(note) => {
                        if let Some(editor) = this.sheet_of(&file) {
                            editor.update(cx, |editor, cx| editor.reload(note.text(), cx));
                        }
                        this.write(&file, note.text());
                        this.saver
                            .update(cx, |saver, cx| saver.use_file(file, note, cx));
                    }
                    Err(error) if is_missing(&error) => {
                        if this.sheet_of(&file).is_some() {
                            this.editing = None;
                            this.focus(window, cx);
                        }
                        this.saver.update(cx, |saver, cx| saver.forget(&file, cx));
                    }
                    Err(error) => {
                        this.notice = Some(tr!(
                            "warn-cant-read",
                            note = file.to_string(),
                            error = error.to_string()
                        ));
                    }
                }
                this.release(cx);
                cx.notify();
            });
        }));
    }

    pub(super) fn render_messages(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let saver = self.saver.read(cx);
        let problem = saver
            .problem()
            .map(|problem| tr!("save-failed", problem = problem.as_ref()));
        let tags = self.tags.read(cx).problem();
        let strip = || {
            div()
                .flex()
                .items_center()
                .gap_3()
                .p_3()
                .bg(cx.theme().danger)
                .text_color(cx.theme().danger_foreground)
        };
        let conflict = saver.conflict().cloned().map(|file| {
            let text = tr!("save-conflict", note = file.to_string());
            let mine = file.clone();
            strip()
                .child(div().flex_1().min_w_0().child(text))
                .child(
                    Button::new("keep-mine")
                        .label(tr!("save-keep-mine"))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.keep_mine(&mine, window, cx)
                        })),
                )
                .child(
                    Button::new("use-file")
                        .label(tr!("save-use-the-file"))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.use_file(file.clone(), window, cx);
                        })),
                )
        });
        div()
            .absolute()
            .bottom_0()
            .w_full()
            .map(|mut messages| {
                messages.interactivity().block_mouse_except_scroll();
                messages
            })
            .children(conflict)
            .children(
                [problem, self.trouble.clone(), tags, self.notice.clone()]
                    .into_iter()
                    .flatten()
                    .map(|message: SharedString| strip().child(message)),
            )
    }

    pub(super) fn after_layout(
        window: &mut Window,
        cx: &mut Context<Self>,
        then: impl FnOnce(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) {
        cx.on_next_frame(window, |_, window, cx| cx.on_next_frame(window, then));
    }

    pub(super) fn show_caret(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let caret = match (&self.editing, &self.captioning) {
            (Some(editing), _) if editing.title.is_some() => {
                let editor = editing.editor.clone();
                return editor.update(cx, |editor, cx| editor.show_caret(window, cx));
            }
            (Some(editing), _) => {
                let is_fixed = self.cards[editing.index].height.is_some();
                editing.editor.clone().update(cx, |editor, cx| {
                    if is_fixed {
                        editor.show_caret(window, cx);
                    }
                    editor.caret()
                })
            }
            (None, Some(captioning)) => {
                let caret = captioning.field.read(cx).prepaint_caret_geometry();
                caret.map(|caret| caret.cursor_bounds())
            }
            (None, None) => return,
        };
        let Some(caret) = caret else { return };
        let room = |start: Pixels, end: Pixels, size: Pixels| {
            if end + CARET_MARGIN > size {
                size - CARET_MARGIN - end
            } else {
                (CARET_MARGIN - start).max(px(0.))
            }
        };
        let Bounds { origin, size } = self.bounds;
        let (left, right) = (caret.left() - origin.x, caret.right() - origin.x);
        let (top, bottom) = (caret.top() - origin.y, caret.bottom() - origin.y);
        let dx = room(left, right, size.width);
        let dy = room(top, bottom, size.height);
        if dx != px(0.) || dy != px(0.) {
            self.view.pan(dx.into(), dy.into());
            cx.notify();
        }
    }

    pub(super) fn clicked_link(&self, at: Point<Pixels>) -> Option<(usize, note::Link)> {
        let drag = self.drag.as_ref().filter(|drag| !drag.is_moving)?;
        let Action::Move {
            pressed: Pressed::Card(index),
            ..
        } = drag.action
        else {
            return None;
        };
        let card = self.cards.get(index).filter(|_| !drag.adds)?;
        let card = Some(card).filter(|card| card.shows_text())?;
        Some((index, card.page.link_at(at)?))
    }

    pub(super) fn follow(&mut self, card: usize, url: &str, cx: &mut Context<Self>) {
        let from = self.path_of_board(&self.file(card).folder);
        if let Some(path) = board::linked_board(&from, url) {
            cx.emit(FollowLink(path));
            return;
        }
        let mail = Some(url).filter(|url| url.to_lowercase().starts_with("mailto:"));
        match board::web_address(url).or(mail.map(String::from)) {
            Some(url) => cx.open_url(&url),
            None => self.warn(tr!("warn-no-address"), cx),
        }
    }
}

use std::ops::Range;

use gpui_kit::base::input::Escape;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::{ActiveTheme, Icon};
use gpui_kit::prelude::*;
use gpui_kit::*;

use board::{Error, Renamed};

use super::card::Placed;
use super::history::{Step, Way};
use super::{Canvas, Released};
use crate::boards::describe_left;
use crate::i18n::{explain, tr};
use crate::note::editor::Editor;
use crate::panels::header_button;
use crate::project::windows::TITLE_BAR;
use crate::saver::File;
use crate::theme::SCRIM;
use crate::toolbar::CardTools;

const WIDTH: Pixels = px(822.);
const SIDE: Pixels = px(20.);
const TOP: Pixels = px(20.);
const BOTTOM: Pixels = px(22.);
const HEADER: Pixels = px(56.);
const RAIL_SIDE: Pixels = px(16.);
pub const RAIL: Pixels = px(72.);
pub const ABOVE_RAIL: Pixels = px(134.);
const NAME_WIDTH: Pixels = px(450.);
const NAME_HEIGHT: Pixels = px(30.);
const CARET: Pixels = px(4.);

pub(super) fn new_name(file: &str, typed: &str) -> Option<String> {
    let (name, typed) = (document_name(file), typed.trim());
    let is_new = !typed.is_empty() && typed != name;
    is_new.then(|| [typed, &file[name.len()..]].concat())
}

pub(super) struct Title {
    field: Entity<InputState>,
    sent: Option<String>,
    _events: Subscription,
}

pub fn document_name(file: &str) -> &str {
    let end = file.len().saturating_sub(3);
    match file.get(end..) {
        Some(extension) if extension.eq_ignore_ascii_case(".md") => &file[..end],
        _ => file,
    }
}

fn width(window: &Window) -> Pixels {
    WIDTH.min(window.viewport_size().width - 2. * SIDE)
}

pub fn rail_edges(window: &Window) -> Range<Pixels> {
    let left = (window.viewport_size().width - width(window)) / 2. + RAIL_SIDE;
    left..left + RAIL
}

impl Canvas {
    pub fn has_sheet(&self) -> bool {
        self.editing.as_ref().is_some_and(|it| it.title.is_some())
    }

    pub fn sheet_tools(&self, cx: &App) -> Option<CardTools> {
        let editing = self.editing.as_ref().filter(|it| it.title.is_some())?;
        Some(CardTools {
            text: Some(editing.editor.read(cx).tools()),
            ..CardTools::default()
        })
    }

    pub(super) fn sheet_of(&self, file: &File) -> Option<Entity<Editor>> {
        let editing = self.editing.as_ref().filter(|it| it.title.is_some())?;
        (self.file(editing.index) == *file).then(|| editing.editor.clone())
    }

    pub(super) fn follow_file(&self, cards: &[Placed], cx: &mut Context<Self>) {
        let Some(editing) = self.editing.as_ref().filter(|it| it.title.is_some()) else {
            return;
        };
        let (file, name) = (self.file(editing.index), &self.cards[editing.index].name);
        let shown = editing.editor.read(cx).text().to_string();
        let is_other = |card: &Placed| card.name == *name && card.text != shown;
        if !cards.iter().any(is_other) || !self.saver.read(cx).is_saved(&file, &shown) {
            return;
        }
        let reading = cx.background_spawn({
            let file = file.clone();
            async move { board::read_note(&file.folder, &file.name) }
        });
        cx.spawn(async move |this, cx| {
            let Ok(note) = reading.await else {
                return;
            };
            let _ = this.update(cx, |this, cx| {
                let Some(editor) = this.sheet_of(&file) else {
                    return;
                };
                let is_untouched = editor.read(cx).text() == shown && note.text() != shown;
                if is_untouched && this.saver.read(cx).is_saved(&file, &shown) {
                    editor.update(cx, |editor, cx| editor.reload(note.text(), cx));
                    this.write(&file, note.text());
                    this.saver.update(cx, |saver, _| saver.opened(file, note));
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub(super) fn is_own_note(&self, name: &str) -> bool {
        let mut cards = self.cards.iter();
        cards.any(|card| card.name == name && card.is_note && card.source.is_none())
    }

    pub(super) fn title(&self, index: usize, window: &mut Window, cx: &mut Context<Self>) -> Title {
        let name = document_name(&self.file(index).name).to_string();
        let field = cx.new(|cx| {
            let mut field = InputState::new(window, cx);
            field.set_value(name, window, cx);
            field
        });
        let events = cx.subscribe_in(&field, window, |this, _, event, window, cx| match event {
            InputEvent::PressEnter { .. } => {
                this.rename_sheet(window, cx);
                this.focus_text(window, cx);
            }
            InputEvent::Blur => this.rename_sheet(window, cx),
            InputEvent::Change => cx.notify(),
            InputEvent::Focus => {}
        });
        Title {
            field,
            sent: None,
            _events: events,
        }
    }

    pub(super) fn typed_title(&self, index: usize, title: &Title, cx: &App) -> Option<String> {
        let typed = new_name(&self.file(index).name, &title.field.read(cx).value())?;
        (title.sent.as_ref() != Some(&typed)).then_some(typed)
    }

    fn show_title(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(index) = self.editing.as_ref().map(|it| it.index) else {
            return;
        };
        let name = document_name(&self.file(index).name).to_string();
        if let Some(title) = self.editing.as_mut().and_then(|it| it.title.as_mut()) {
            title.sent = None;
            title
                .field
                .update(cx, |field, cx| field.set_value(name, window, cx));
        }
    }

    fn rename_sheet(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(editing) = &self.editing else {
            return;
        };
        let (index, editor) = (editing.index, editing.editor.clone());
        let Some(title) = editing.title.as_ref().filter(|it| it.sent.is_none()) else {
            return;
        };
        let Some(typed) = self.typed_title(index, title, cx) else {
            return self.show_title(window, cx);
        };
        self.notice = None;
        if let Some(title) = self.editing.as_mut().and_then(|it| it.title.as_mut()) {
            title.sent = Some(typed.clone());
        }
        editor.update(cx, |editor, cx| editor.save(window, cx));
        self.send_title(self.file(index), typed, None, window, cx);
    }

    pub(super) fn send_title(
        &mut self,
        file: File,
        typed: String,
        way: Option<Way>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (root, path) = (self.root.clone(), self.path_of_board(&file.folder));
        let (this, to) = (cx.weak_entity(), typed.clone());
        let name = file.name.clone();
        let work = move || board::rename_card(&root, &path, &name, &to);
        let done = move |renamed: Result<Renamed, Error>, window: &mut Window, cx: &mut App| {
            let _ = this.update(cx, |this, cx| {
                let step = match renamed {
                    Ok(Renamed { name, left }) => {
                        if let Some(problem) = describe_left(&left) {
                            this.warn(problem, cx);
                        }
                        this.retitled(&file, &name, &typed, way, cx)
                    }
                    Err(error) => {
                        let typed = document_name(&typed);
                        this.warn(
                            tr!("warn-cant-rename", name = typed, error = explain(&error)),
                            cx,
                        );
                        None
                    }
                };
                this.show_title(window, cx);
                this.finish(way, step, window, cx);
            });
        };
        self.history.start();
        self.saver
            .update(cx, |saver, cx| saver.run(work, done, window, cx));
    }

    fn retitled(
        &mut self,
        file: &File,
        name: &str,
        typed: &str,
        way: Option<Way>,
        cx: &mut Context<Self>,
    ) -> Option<Step> {
        if name == file.name {
            return None;
        }
        let is_here = file.folder == self.folder;
        if is_here {
            self.swap_name(&file.name, name);
        }
        let (before, after) = (file.folder.join(&file.name), file.folder.join(name));
        if let Some(editing) = &self.editing {
            let editor = editing.editor.clone();
            editor.update(cx, |editor, _| editor.file_moved(&before, &after));
        }
        self.file_moved(before, after, false, cx);
        cx.emit(Released);
        if !is_here {
            return Some(Step::RenameElsewhere {
                file: File {
                    folder: file.folder.clone(),
                    name: name.into(),
                },
                to: file.name.clone(),
            });
        }
        if let Some(way) = way.filter(|_| name != typed) {
            self.history.renamed(way, &self.path(), typed, name);
        }
        Some(Step::Rename {
            from: name.into(),
            to: file.name.clone(),
        })
    }

    fn close_sheet(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.stop_editing(window, cx);
        self.focus(window, cx);
    }

    fn render_title(
        &self,
        field: &Entity<InputState>,
        window: &Window,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let is_focused = field.focus_handle(cx).is_focused(window);
        let input = Input::new(field)
            .id("document-name")
            .aria_label(tr!("card-document-name"))
            .appearance(false)
            .p_0()
            .text_center()
            .text_size(px(15.))
            .line_height(NAME_HEIGHT);
        let ring = BoxShadow::new(px(0.), px(0.), cx.theme().input).spread_radius(px(1.));
        div()
            .relative()
            .h(NAME_HEIGHT)
            .min_w(NAME_HEIGHT)
            .max_w(NAME_WIDTH)
            .px(px(4.))
            .rounded(px(2.))
            .text_size(px(15.))
            .line_height(NAME_HEIGHT)
            .font_weight(FontWeight::SEMIBOLD)
            .when(is_focused, |title| title.shadow(vec![ring]))
            .on_action(cx.listener(|this, _: &Escape, window, cx| {
                cx.stop_propagation();
                this.show_title(window, cx);
                this.focus_text(window, cx);
            }))
            .child(
                div()
                    .invisible()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .pr(CARET)
                    .child(field.read(cx).value()),
            )
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .px(px(4.))
                    .child(Styled::h(input, NAME_HEIGHT)),
            )
    }

    pub fn render_sheet(
        &self,
        rail: Option<Div>,
        window: &Window,
        cx: &Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        let editing = self.editing.as_ref()?;
        let title = &editing.title.as_ref()?.field;
        let name = SharedString::from(document_name(&self.file(editing.index).name).to_string());
        let scrim = div()
            .id("behind-sheet")
            .test_support()
            .absolute()
            .inset_0()
            .occlude()
            .bg(SCRIM.opacity(0.7))
            .on_click(cx.listener(|this, _, window, cx| this.close_sheet(window, cx)));
        let close = header_button("close-sheet", tr!("panel-close"), cx)
            .test_support()
            .right(px(16.))
            .size(px(32.))
            .flex()
            .items_center()
            .justify_center()
            .on_click(cx.listener(|this, _, window, cx| this.close_sheet(window, cx)))
            .child(Icon::default().path("icons/x.svg").size(px(20.)));
        let header = div()
            .relative()
            .flex_none()
            .h(HEADER)
            .px(px(128.))
            .flex()
            .items_center()
            .justify_center()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(self.render_title(title, window, cx))
            .child(close);
        let sheet = div()
            .id("sheet")
            .test_support()
            .role(Role::Dialog)
            .aria_label(name)
            .occlude()
            .relative()
            .w(width(window))
            .h_full()
            .flex()
            .flex_col()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .on_action(cx.listener(|this, _: &Escape, window, cx| {
                cx.stop_propagation();
                this.close_sheet(window, cx);
            }))
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "escape" {
                    cx.stop_propagation();
                    this.close_sheet(window, cx);
                }
            }))
            .child(header)
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .child(div().flex_none().mx(RAIL_SIDE).w(RAIL).children(rail))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .child(Editor::draw_sheet(&editing.editor, cx)),
                    ),
            )
            .child(self.render_messages(cx));
        Some(
            div().absolute().inset_0().child(scrim).child(
                div()
                    .absolute()
                    .inset_0()
                    .pt(TITLE_BAR + TOP)
                    .pb(BOTTOM)
                    .flex()
                    .justify_center()
                    .child(sheet),
            ),
        )
    }
}

#[cfg(test)]
impl Canvas {
    pub fn sheet_title(&self, cx: &App) -> Option<String> {
        let title = self.editing.as_ref()?.title.as_ref()?;
        Some(title.field.read(cx).value().to_string())
    }

    pub fn sheet_text(&self, cx: &App) -> Option<String> {
        Some(self.editing.as_ref()?.editor.read(cx).text().into())
    }

    pub fn sheet_caret(&self, cx: &App) -> Option<Bounds<Pixels>> {
        self.editing.as_ref()?.editor.read(cx).caret()
    }
}

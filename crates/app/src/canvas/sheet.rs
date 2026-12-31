use std::ops::Range;

use gpui_kit::base::input::Escape;
use gpui_kit::component::{ActiveTheme, Icon};
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::{Canvas, Placed};
use crate::editor::Editor;
use crate::saver::File;
use crate::side_panel::header_button;
use crate::theme::SCRIM;
use crate::toolbar::CardTools;
use crate::windows::TITLE_BAR;

const WIDTH: Pixels = px(822.);
const SIDE: Pixels = px(20.);
const TOP: Pixels = px(20.);
const BOTTOM: Pixels = px(22.);
const HEADER: Pixels = px(56.);
const RAIL_SIDE: Pixels = px(16.);
pub const RAIL: Pixels = px(72.);
pub const ABOVE_RAIL: Pixels = px(134.);
const NAME_WIDTH: Pixels = px(450.);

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
        self.editing.as_ref().is_some_and(|it| it.is_sheet)
    }

    pub fn sheet_tools(&self, cx: &App) -> Option<CardTools> {
        let editing = self.editing.as_ref().filter(|it| it.is_sheet)?;
        Some(CardTools {
            text: Some(editing.editor.read(cx).tools()),
            ..CardTools::default()
        })
    }

    pub(super) fn sheet_of(&self, file: &File) -> Option<Entity<Editor>> {
        let editing = self.editing.as_ref().filter(|it| it.is_sheet)?;
        (self.file(editing.index) == *file).then(|| editing.editor.clone())
    }

    pub(super) fn follow_file(&self, cards: &[Placed], cx: &mut Context<Self>) {
        let Some(editing) = self.editing.as_ref().filter(|it| it.is_sheet) else {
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
                let is_same = editor.read(cx).text() == shown;
                if is_same && this.saver.read(cx).is_saved(&file, &shown) {
                    editor.update(cx, |editor, cx| editor.reload(note.text(), cx));
                    this.write(&file, note.text());
                    this.saver.update(cx, |saver, _| saver.opened(file, note));
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn close_sheet(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.stop_editing(window, cx);
        self.focus(window, cx);
    }

    pub fn render_sheet(
        &self,
        rail: Option<Div>,
        window: &Window,
        cx: &Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        let editing = self.editing.as_ref().filter(|it| it.is_sheet)?;
        let file = self.file(editing.index);
        let name = SharedString::from(document_name(&file.name).to_string());
        let scrim = div()
            .id("behind-sheet")
            .test_support()
            .absolute()
            .inset_0()
            .occlude()
            .bg(SCRIM.opacity(0.7))
            .on_click(cx.listener(|this, _, window, cx| this.close_sheet(window, cx)));
        let close = header_button("close-sheet", "Close", cx)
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
            .child(
                div()
                    .max_w(NAME_WIDTH)
                    .truncate()
                    .text_size(px(15.))
                    .line_height(px(30.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(name.clone()),
            )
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
    pub fn sheet_text(&self, cx: &App) -> Option<String> {
        Some(self.editing.as_ref()?.editor.read(cx).text().into())
    }

    pub fn sheet_caret(&self, cx: &App) -> Option<Bounds<Pixels>> {
        self.editing.as_ref()?.editor.read(cx).caret()
    }
}

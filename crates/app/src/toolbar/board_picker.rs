use std::path::PathBuf;

use board::search::{About, Texts};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::{ActiveTheme, Icon, IconName};
use gpui_kit::prelude::*;
use gpui_kit::*;

use crate::boards::home;
use crate::i18n::tr;
use crate::images::Images;
use crate::panels::search::{crumb_of, draw_board};

const WIDTH: Pixels = px(288.);
const LIST_HEIGHT: Pixels = px(320.);

pub struct PickBoard(pub Vec<String>);

pub struct BoardPicker {
    root: PathBuf,
    field: Entity<InputState>,
    texts: Option<Texts>,
    images: Entity<Images>,
    _reading: Task<()>,
    _typing: Subscription,
}

impl EventEmitter<PickBoard> for BoardPicker {}

impl BoardPicker {
    pub fn new(root: PathBuf, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let field = cx.new(|cx| {
            let field = InputState::new(window, cx).placeholder(tr!("board-picker-search-boards"));
            field.focus(window, cx);
            field
        });
        let typing = cx.subscribe(&field, |this, _, event, cx| match event {
            InputEvent::Change => cx.notify(),
            InputEvent::PressEnter { .. } => {
                let first = this.found(cx).first().map(|about| about.path.clone());
                if let Some(path) = first {
                    cx.emit(PickBoard(path));
                }
            }
            _ => {}
        });
        let images = cx.new(|_| Images::default());
        cx.observe(&images, |_, _, cx| cx.notify()).detach();
        let folder = root.clone();
        let reading = cx.background_spawn(async move { Texts::read_names(&folder) });
        let reading = cx.spawn(async move |this, cx| {
            let texts = reading.await;
            let _ = this.update(cx, |this, cx| {
                this.texts = Some(texts);
                cx.notify();
            });
        });
        Self {
            root,
            field,
            texts: None,
            images,
            _reading: reading,
            _typing: typing,
        }
    }

    fn found(&self, cx: &App) -> Vec<&About> {
        let typed = self.field.read(cx).value();
        let texts = self.texts.as_ref();
        texts.map_or(Vec::new(), |texts| texts.named(&typed, &home()))
    }
}

impl Render for BoardPicker {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let scale = window.scale_factor().into();
        let found = self.found(cx);
        let wants = found.iter();
        let wants = wants.filter_map(|about| crumb_of(&self.root, about, scale).want);
        let wants = wants.collect();
        let hover = cx.theme().accent;
        let images = self.images.read(cx);
        let rows: Vec<_> = found
            .into_iter()
            .map(|about| {
                let path = about.path.clone();
                draw_board(&self.root, about, false, images, cx)
                    .test_support()
                    .role(Role::ListBoxOption)
                    .cursor_pointer()
                    .hover(move |row| row.bg(hover))
                    .on_click(cx.listener(move |_, _, _, cx| cx.emit(PickBoard(path.clone()))))
            })
            .collect();
        let notice = rows.is_empty().then(|| {
            let text = match &self.texts {
                Some(_) => tr!("board-picker-no-results"),
                None => tr!("board-picker-loading"),
            };
            div()
                .px(px(12.))
                .py(px(8.))
                .text_size(px(14.))
                .text_color(cx.theme().muted_foreground)
                .child(text)
        });
        self.images
            .update(cx, |images, cx| images.show(wants, false, cx));
        let search = Icon::new(IconName::Search)
            .size(px(16.))
            .text_color(cx.theme().muted_foreground);
        div()
            .w(WIDTH)
            .flex()
            .flex_col()
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(8.))
                    .h(px(44.))
                    .px(px(12.))
                    .border_b_1()
                    .border_color(cx.theme().border)
                    .child(search)
                    .child(
                        Input::new(&self.field)
                            .id("board-search")
                            .appearance(false)
                            .aria_label(tr!("board-picker-search-boards")),
                    ),
            )
            .child(
                div()
                    .id("board-list")
                    .role(Role::ListBox)
                    .aria_label(tr!("board-picker-boards"))
                    .max_h(LIST_HEIGHT)
                    .overflow_y_scroll()
                    .py(px(4.))
                    .children(notice)
                    .children(rows),
            )
    }
}

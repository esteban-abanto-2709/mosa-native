use std::mem;
use std::path::PathBuf;

use board::search::{Group, Place, Texts};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::{ActiveTheme, Icon, IconName};
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::search::crumb_of;
use super::{
    Chosen, PanelEvent, draw_group, draw_header, draw_list, draw_message, draw_panel,
    header_button, title,
};
use crate::i18n::tr;
use crate::images::Images;
use crate::tags::TagList;
use crate::theme::palette;

pub struct CommentPanel {
    root: PathBuf,
    tags: Entity<TagList>,
    field: Entity<InputState>,
    texts: Option<Texts>,
    found: Vec<Group>,
    chosen: Chosen,
    reading: Option<Task<()>>,
    is_stale: bool,
    list: ScrollHandle,
    images: Entity<Images>,
    _typing: Subscription,
}

impl EventEmitter<PanelEvent> for CommentPanel {}

impl CommentPanel {
    pub fn new(
        root: PathBuf,
        tags: Entity<TagList>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let field =
            cx.new(|cx| InputState::new(window, cx).placeholder(tr!("comments-search-comments")));
        let typing = cx.subscribe(&field, |this, _, event, cx| {
            if matches!(event, InputEvent::Change) {
                this.list.set_offset(Point::default());
                this.filter(cx);
            }
        });
        let images = cx.new(|_| Images::default());
        cx.observe(&images, |_, _, cx| cx.notify()).detach();
        let mut this = Self {
            root,
            tags,
            field,
            texts: None,
            found: Vec::new(),
            chosen: None,
            reading: None,
            is_stale: false,
            list: ScrollHandle::new(),
            images,
            _typing: typing,
        };
        this.read(cx);
        this
    }

    pub fn read(&mut self, cx: &mut Context<Self>) {
        if self.reading.is_some() {
            self.is_stale = true;
            return;
        }
        let root = self.root.clone();
        let reading = cx.background_spawn(async move { Texts::read_names(&root) });
        self.reading = Some(cx.spawn(async move |this, cx| {
            let texts = reading.await;
            let _ = this.update(cx, |this, cx| {
                this.reading = None;
                this.texts = Some(texts);
                this.filter(cx);
                if mem::take(&mut this.is_stale) {
                    this.read(cx);
                }
            });
        }));
    }

    fn filter(&mut self, cx: &mut Context<Self>) {
        let typed = self.field.read(cx).value();
        let texts = self.texts.as_ref();
        self.found = texts.map_or_else(Vec::new, |texts| texts.commented(&typed));
        cx.notify();
    }

    fn pick(&mut self, path: Vec<String>, place: Option<Place>, cx: &mut Context<Self>) {
        if let Some(place) = &place {
            self.chosen = Some((path.clone(), place.clone()));
        }
        cx.emit(PanelEvent::Pick(path, place));
        cx.notify();
    }
}

impl Render for CommentPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let scale = window.scale_factor().into();
        let wants = self.found.iter();
        let wants = wants.filter_map(|group| crumb_of(&self.root, &group.about, scale).want);
        let wants = wants.collect();
        self.images
            .update(cx, |images, cx| images.show(wants, false, cx));
        let is_empty = self.texts.is_some() && self.found.is_empty();
        let message = is_empty.then(|| {
            let message = if self.field.read(cx).value().trim().is_empty() {
                tr!("comments-empty")
            } else {
                tr!("search-none")
            };
            draw_message(message, cx)
        });
        let this = cx.weak_entity();
        let on_pick = move |path, place, cx: &mut App| {
            let _ = this.update(cx, |this, cx| this.pick(path, place, cx));
        };
        let shared = (self.images.read(cx), self.tags.read(cx));
        let groups = self.found.iter().map(|group| {
            let on_pick = on_pick.clone();
            draw_group(&self.root, group, &self.chosen, shared, on_pick, cx)
        });
        let groups: Vec<_> = groups.collect();
        let close = header_button("close-comments", tr!("panel-close"), cx)
            .on_click(cx.listener(|_, _, _, cx| cx.emit(PanelEvent::Close)));
        let glass = Icon::new(IconName::Search)
            .size(px(16.))
            .text_color(palette(cx).subtle);
        let field = Input::new(&self.field)
            .id("search-comments")
            .aria_label(tr!("comments-search-comments"))
            .appearance(false)
            .cleanable(true)
            .h_full()
            .text_size(px(14.))
            .prefix(glass);
        draw_panel("comment-panel", tr!("comments"), cx)
            .child(draw_header(None::<Div>, title(tr!("comments")), close, cx))
            .child(
                div()
                    .flex_none()
                    .h(px(44.))
                    .border_b_1()
                    .border_color(cx.theme().secondary)
                    .child(field),
            )
            .child(
                draw_list("commented", &self.list)
                    .children(groups)
                    .children(message),
            )
    }
}

#[cfg(test)]
use crate::panels::search::label_of;

#[cfg(test)]
impl CommentPanel {
    pub fn rows(&self) -> Vec<String> {
        let rows = self.found.iter().flat_map(|group| {
            let path = group.about.path.join("/");
            group.hits.iter().map(move |hit| {
                let comment = hit.comment.as_ref().map_or("", |it| &it.text);
                format!("{path}:{}: {comment}", label_of(hit).text)
            })
        });
        rows.collect()
    }

    pub fn type_text(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.field
            .update(cx, |field, cx| field.set_value(text, window, cx));
        self.filter(cx);
    }
}

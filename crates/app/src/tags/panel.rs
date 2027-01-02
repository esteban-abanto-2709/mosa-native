use std::mem;
use std::path::PathBuf;

use board::search::{Group, Place, Texts};
use board::{Tag, find_tag};
use gpui_kit::component::{ActiveTheme, Icon};
use gpui_kit::prelude::*;
use gpui_kit::*;

use crate::i18n::tr;
use crate::images::Images;
use crate::panels::search::crumb_of;
use crate::panels::{
    Chosen, PanelEvent, draw_group, draw_header, draw_list, draw_message, draw_panel,
    header_button, title,
};
use crate::tags::{TagList, chip};
use crate::theme::palette;

pub struct TagPanel {
    root: PathBuf,
    tags: Entity<TagList>,
    tag: Option<String>,
    found: Option<Vec<Group>>,
    chosen: Chosen,
    reading: Option<Task<()>>,
    is_stale: bool,
    list: ScrollHandle,
    images: Entity<Images>,
}

impl EventEmitter<PanelEvent> for TagPanel {}

impl TagPanel {
    pub fn new(
        root: PathBuf,
        tags: Entity<TagList>,
        tag: Option<String>,
        cx: &mut Context<Self>,
    ) -> Self {
        let images = cx.new(|_| Images::default());
        cx.observe(&images, |_, _, cx| cx.notify()).detach();
        cx.observe(&tags, |this, _, cx| this.read(cx)).detach();
        let mut this = Self {
            root,
            tags,
            tag: None,
            found: None,
            chosen: None,
            reading: None,
            is_stale: false,
            list: ScrollHandle::new(),
            images,
        };
        this.show(tag, cx);
        this
    }

    pub fn show(&mut self, tag: Option<String>, cx: &mut Context<Self>) {
        self.tag = tag;
        self.found = None;
        self.chosen = None;
        self.list.set_offset(Point::default());
        self.read(cx);
    }

    pub fn read(&mut self, cx: &mut Context<Self>) {
        cx.notify();
        let Some(tag) = self.tag.clone() else {
            return;
        };
        if self.reading.is_some() {
            self.is_stale = true;
            return;
        }
        let root = self.root.clone();
        let read = {
            let tag = tag.clone();
            async move { Texts::read(&root).tagged(&tag) }
        };
        let reading = cx.background_spawn(read);
        self.reading = Some(cx.spawn(async move |this, cx| {
            let groups = reading.await;
            let _ = this.update(cx, |this, cx| {
                this.reading = None;
                if this.tag.as_ref() == Some(&tag) {
                    this.found = Some(groups);
                }
                if mem::take(&mut this.is_stale) {
                    this.read(cx);
                }
                cx.notify();
            });
        }));
    }

    fn current(&self, cx: &App) -> Option<Tag> {
        find_tag(self.tags.read(cx).all(), self.tag.as_ref()?).cloned()
    }

    fn pick(&mut self, path: Vec<String>, place: Option<Place>, cx: &mut Context<Self>) {
        if let Some(place) = &place {
            self.chosen = Some((path.clone(), place.clone()));
        }
        cx.emit(PanelEvent::Pick(path, place));
        cx.notify();
    }

    fn render_header(&self, tag: Option<&Tag>, cx: &Context<Self>) -> Div {
        let back = tag.map(|_| {
            header_button("all-tags", tr!("tags-all-tags"), cx)
                .test_support()
                .left(px(12.))
                .p(px(3.))
                .on_click(cx.listener(|this, _, _, cx| this.show(None, cx)))
                .child(Icon::default().path("icons/chevron-left.svg").size(px(20.)))
        });
        let close = header_button("close-tags", tr!("panel-close"), cx)
            .on_click(cx.listener(|_, _, _, cx| cx.emit(PanelEvent::Close)));
        let title = tag.map_or_else(
            || title(tr!("tags")),
            |tag| chip(&tag.name, tag.color, true),
        );
        draw_header(back, title, close, cx)
    }

    fn render_tag(&self, tag: &Tag, cx: &Context<Self>) -> impl IntoElement + use<> {
        let (colors, hover) = (palette(cx), cx.theme().accent);
        let name = tag.name.clone();
        div()
            .id(SharedString::from(format!("show {name}")))
            .test_support()
            .role(Role::Button)
            .aria_label(format!("{name}, {}", tag.count))
            .tab_index(0)
            .flex()
            .flex_none()
            .items_center()
            .justify_between()
            .gap(px(12.))
            .h(px(40.))
            .px(px(15.))
            .border_1()
            .border_color(transparent_black())
            .focus_visible(move |row| row.border_color(colors.focus))
            .hover(move |row| row.bg(hover))
            .cursor_pointer()
            .on_click(cx.listener(move |this, _, _, cx| this.show(Some(name.clone()), cx)))
            .child(div().min_w_0().child(chip(&tag.name, tag.color, true)))
            .child(
                div()
                    .flex_none()
                    .text_size(px(14.))
                    .text_color(colors.subtle)
                    .child(tag.count.to_string()),
            )
    }
}

impl Render for TagPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tag = self.current(cx);
        let groups = self.found.as_ref().filter(|_| tag.is_some());
        let scale = window.scale_factor().into();
        let wants = groups.into_iter().flatten();
        let wants = wants.filter_map(|group| crumb_of(&self.root, &group.about, scale).want);
        let wants = wants.collect();
        self.images
            .update(cx, |images, cx| images.show(wants, false, cx));
        let groups = self.found.as_ref().filter(|_| tag.is_some());
        let all = self.tags.read(cx).all().to_vec();
        let message = match (&tag, groups) {
            (None, _) if all.is_empty() => Some(tr!("tags-empty")),
            (Some(_), Some(groups)) if groups.is_empty() => Some(tr!("tags-none")),
            _ => None,
        };
        let message = message.map(|message| draw_message(message, cx));
        let this = cx.weak_entity();
        let on_pick = move |path, place, cx: &mut App| {
            let _ = this.update(cx, |this, cx| this.pick(path, place, cx));
        };
        let shared = (self.images.read(cx), self.tags.read(cx));
        let rows: Vec<AnyElement> = match &tag {
            None => all
                .iter()
                .map(|tag| self.render_tag(tag, cx).into_any_element())
                .collect(),
            Some(_) => groups
                .into_iter()
                .flatten()
                .map(|group| {
                    let on_pick = on_pick.clone();
                    draw_group(&self.root, group, &self.chosen, shared, on_pick, cx)
                        .into_any_element()
                })
                .collect(),
        };
        draw_panel("tag-panel", tr!("tags"), cx)
            .child(self.render_header(tag.as_ref(), cx))
            .child(
                draw_list("tagged", &self.list)
                    .children(rows)
                    .children(message),
            )
    }
}

#[cfg(test)]
use crate::panels::search::label_of;

#[cfg(test)]
impl TagPanel {
    pub fn rows(&self, cx: &App) -> Vec<String> {
        if self.current(cx).is_none() {
            let all = self.tags.read(cx).all().iter();
            return all
                .map(|tag| format!("{} {}", tag.name, tag.count))
                .collect();
        }
        let groups = self.found.iter().flatten();
        let hits = groups.flat_map(|group| {
            let path = group.about.path.join("/");
            group
                .hits
                .iter()
                .map(move |hit| format!("{path}:{}", label_of(hit).text))
        });
        hits.collect()
    }
}

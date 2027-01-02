pub mod menu;
pub mod panel;

use std::mem;
use std::path::PathBuf;
use std::time::Duration;

use board::{Tag, Tags, find_tag, next_tag_color, tag_key};
use gpui_kit::component::ActiveTheme;
use gpui_kit::prelude::*;
use gpui_kit::*;

use crate::i18n::{explain, tr};
use crate::theme::tag_ink;

const PAUSE: Duration = Duration::from_millis(100);
const NAMES_WIDTH: Pixels = px(256.);

#[derive(Default)]
pub struct TagList {
    root: PathBuf,
    tags: Tags,
    reading: Option<Task<()>>,
    is_stale: bool,
}

impl TagList {
    pub fn new(root: PathBuf) -> Self {
        Self {
            root,
            ..Self::default()
        }
    }

    pub fn all(&self) -> &[Tag] {
        &self.tags.list
    }

    pub fn problem(&self) -> Option<SharedString> {
        let problem = self.tags.problem.as_ref()?;
        Some(tr!("tags-unsaved", error = explain(problem)))
    }

    pub fn look(&self, name: &str) -> (String, u32) {
        match find_tag(self.all(), name) {
            Some(tag) => (tag.name.clone(), tag.color),
            None => (name.into(), next_tag_color(self.all())),
        }
    }

    pub fn with<'a>(&self, names: impl Iterator<Item = &'a String>) -> Vec<Tag> {
        let mut tags = self.all().to_vec();
        for name in names {
            if find_tag(&tags, name).is_none() {
                let (color, count) = (next_tag_color(&tags), 0);
                let name = name.clone();
                tags.push(Tag { name, color, count });
            }
        }
        tags.sort_by_cached_key(|tag| tag_key(&tag.name));
        tags
    }

    pub fn show(&mut self, tags: Tags, cx: &mut Context<Self>) {
        let told = |tags: &Tags| tags.problem.as_deref().map(explain);
        if self.tags.list != tags.list || told(&self.tags) != told(&tags) {
            self.tags = tags;
            cx.notify();
        }
    }

    pub fn read(&mut self, cx: &mut Context<Self>) {
        if self.reading.is_some() {
            self.is_stale = true;
            return;
        }
        let root = self.root.clone();
        self.reading = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(PAUSE).await;
            let _ = this.update(cx, |this, _| this.is_stale = false);
            let tags = cx.background_spawn(async move { board::list_tags(&root) });
            let tags = tags.await;
            let _ = this.update(cx, |this, cx| {
                this.reading = None;
                this.show(tags, cx);
                if mem::take(&mut this.is_stale) {
                    this.read(cx);
                }
            });
        }));
    }
}

pub fn chip(name: &str, color: u32, is_large: bool) -> Div {
    div()
        .max_w_full()
        .truncate()
        .rounded(px(4.))
        .bg(rgb(color))
        .text_color(tag_ink(color))
        .font_weight(FontWeight::MEDIUM)
        .line_height(px(20.))
        .map(|chip| {
            if is_large {
                chip.px(px(9.)).py(px(2.)).text_size(px(14.))
            } else {
                chip.px(px(6.)).text_size(px(12.))
            }
        })
        .child(name.to_string())
}

pub struct TagNames {
    pub names: Vec<String>,
    pub tags: Entity<TagList>,
}

impl Render for TagNames {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tags = self.tags.read(cx);
        let chips = self.names.iter().map(|name| {
            let (name, color) = tags.look(name);
            chip(&name, color, false)
        });
        div()
            .max_w(NAMES_WIDTH)
            .flex()
            .flex_wrap()
            .gap(px(4.))
            .p(px(12.))
            .rounded(px(6.))
            .bg(cx.theme().popover)
            .shadow_lg()
            .children(chips)
    }
}

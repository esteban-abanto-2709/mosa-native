use board::search::Place;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::{Icon, IconName, Selectable};
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::{Boards, Page};
use crate::i18n::tr;
use crate::panels::PanelEvent;
use crate::panels::comments::CommentPanel;
use crate::panels::search::{SearchEvent, SearchPanel};
use crate::panels::trash::{TrashEvent, TrashPanel};
use crate::tags::panel::TagPanel;

pub(super) enum SidePanel {
    Tags(Entity<TagPanel>),
    Comments(Entity<CommentPanel>),
}

impl Boards {
    pub(super) fn toggle_trash(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.leave(window, cx);
        if self.trash.take().is_some() {
            self.focus_page(window, cx);
            return;
        }
        let (root, saver) = (self.root.clone(), self.saver.clone());
        let trash = cx.new(|cx| TrashPanel::new(root, saver, window, cx));
        cx.subscribe_in(&trash, window, |this, _, event, window, cx| match event {
            TrashEvent::Close => {
                this.trash = None;
                this.focus_page(window, cx);
                cx.notify();
            }
            TrashEvent::Restored => this.go(this.path.clone(), window, cx),
            TrashEvent::Press(card, at) => {
                if let Page::Board(canvas) = &this.page {
                    canvas.update(cx, |canvas, cx| canvas.press_guest(card, *at, cx));
                }
            }
        })
        .detach();
        self.trash = Some(trash);
    }

    pub(super) fn open_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(search) = &self.search {
            search.update(cx, |search, cx| search.focus(window, cx));
            return;
        }
        if self.image_editor.is_some() {
            return;
        }
        self.finish_editing(window, cx);
        self.open = None;
        self.trash = None;
        self.viewer = None;
        let (root, viewed) = (self.root.clone(), self.viewed.clone());
        let tags = self.tags.clone();
        let search = cx.new(|cx| SearchPanel::new(root, viewed, tags, window, cx));
        cx.subscribe_in(&search, window, |this, _, event, window, cx| match event {
            SearchEvent::Pick(path, place) => {
                this.visit_place(path.clone(), place.clone(), window, cx);
            }
            SearchEvent::Close => this.close_search(window, cx),
        })
        .detach();
        self.search = Some(search);
        cx.notify();
    }

    pub(super) fn visit_place(
        &mut self,
        path: Vec<String>,
        place: Option<Place>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.wanted = place.map(|place| (path.clone(), place));
        self.go(path, window, cx);
        self.reveal(false, window, cx);
    }

    pub(super) fn read_panel(&self, cx: &mut App) {
        match &self.side_panel {
            Some(SidePanel::Tags(panel)) => panel.update(cx, |panel, cx| panel.read(cx)),
            Some(SidePanel::Comments(panel)) => panel.update(cx, |panel, cx| panel.read(cx)),
            None => {}
        }
    }

    fn on_panel<T>(
        &mut self,
        _: &Entity<T>,
        event: &PanelEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            PanelEvent::Pick(path, place) => {
                self.visit_place(path.clone(), place.clone(), window, cx);
                self.focus_page(window, cx);
            }
            PanelEvent::Close => self.close_panel(window, cx),
        }
    }

    pub(super) fn browse_tags(
        &mut self,
        tag: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(SidePanel::Tags(panel)) = &self.side_panel {
            panel.update(cx, |panel, cx| panel.show(tag, cx));
            return;
        }
        let (root, tags) = (self.root.clone(), self.tags.clone());
        let panel = cx.new(|cx| TagPanel::new(root, tags, tag, cx));
        cx.subscribe_in(&panel, window, Self::on_panel).detach();
        self.side_panel = Some(SidePanel::Tags(panel));
        cx.notify();
    }

    fn browse_comments(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (root, tags) = (self.root.clone(), self.tags.clone());
        let panel = cx.new(|cx| CommentPanel::new(root, tags, window, cx));
        cx.subscribe_in(&panel, window, Self::on_panel).detach();
        self.side_panel = Some(SidePanel::Comments(panel));
        cx.notify();
    }

    fn close_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.side_panel = None;
        self.focus_page(window, cx);
        cx.notify();
    }

    pub(super) fn render_tags_button(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let is_open = matches!(self.side_panel, Some(SidePanel::Tags(_)));
        Button::new("browse-tags")
            .ghost()
            .size(px(28.))
            .selected(is_open)
            .icon(Icon::default().path("icons/tag.svg").size_4())
            .accessibility_label(tr!("board-tags"))
            .tooltip(tr!("board-tags"))
            .on_click(cx.listener(move |this, _, window, cx| {
                if is_open {
                    this.close_panel(window, cx);
                } else {
                    this.browse_tags(None, window, cx);
                }
            }))
    }

    pub(super) fn render_comments_button(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let is_open = matches!(self.side_panel, Some(SidePanel::Comments(_)));
        Button::new("browse-comments")
            .ghost()
            .size(px(28.))
            .selected(is_open)
            .icon(Icon::default().path("icons/message-square.svg").size_4())
            .accessibility_label(tr!("board-comments"))
            .tooltip(tr!("board-comments"))
            .on_click(cx.listener(move |this, _, window, cx| {
                if is_open {
                    this.close_panel(window, cx);
                } else {
                    this.browse_comments(window, cx);
                }
            }))
    }

    pub(super) fn reveal(&mut self, is_fresh: bool, window: &mut Window, cx: &mut Context<Self>) {
        let (Some((path, place)), Page::Board(canvas)) = (&self.wanted, &self.page) else {
            return;
        };
        if *path != self.path {
            return;
        }
        let is_done = canvas.update(cx, |canvas, cx| {
            let is_found = canvas.reveal(place, window, cx);
            if is_fresh && !is_found {
                canvas.warn(tr!("board-card-gone"), cx);
            }
            is_fresh || is_found
        });
        if is_done {
            self.wanted = None;
        }
    }

    fn close_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.search = None;
        self.focus_page(window, cx);
        cx.notify();
    }

    pub(super) fn render_search(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let (is_open, place) = (self.search.is_some(), self.search_button.clone());
        let button = Button::new("search")
            .ghost()
            .size(px(28.))
            .selected(is_open)
            .icon(Icon::new(IconName::Search).size_4())
            .accessibility_label(tr!("board-search"))
            .tooltip(tr!("board-search-hint"))
            .on_click(cx.listener(|this, _, window, cx| {
                if this.search.is_some() {
                    this.close_search(window, cx);
                } else {
                    this.open_search(window, cx);
                }
            }));
        let panel = self.search.clone().map(|search| {
            let panel = div()
                .absolute()
                .top(px(32.))
                .right_0()
                .on_mouse_down_out(cx.listener(|this, event: &MouseDownEvent, window, cx| {
                    if !this.search_button.get().contains(&event.position) {
                        this.close_search(window, cx);
                    }
                }))
                .child(search);
            deferred(panel).with_priority(1)
        });
        div()
            .id("search-box")
            .relative()
            .child(button)
            .child(
                canvas(move |bounds, _, _| place.set(bounds), |_, _, _, _| {})
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full(),
            )
            .children(panel)
    }
}

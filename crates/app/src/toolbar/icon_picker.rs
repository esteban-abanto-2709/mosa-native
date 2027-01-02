use gpui_kit::accesskit::Toggled;
use gpui_kit::base::input::Escape;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{ActiveTheme, Icon, IconName};
use gpui_kit::prelude::*;
use gpui_kit::*;

use crate::i18n::tr;
use crate::icons::{self, Glyph};
use crate::theme::palette;

const WIDTH: Pixels = px(440.);
const HEIGHT: Pixels = px(224.);
const PADDING: Pixels = px(16.);
const RECOMMENDED: usize = 24;
const MOST_FOUND: usize = 96;

#[derive(Clone, Debug, PartialEq)]
pub struct Choice {
    pub name: String,
    pub icon: Option<String>,
    pub has_cover: bool,
}

pub enum IconEvent {
    Pick(String),
    Upload,
    RemoveCover,
    Close,
}

#[derive(Clone, Copy, PartialEq)]
enum Tab {
    Recommended,
    Letters,
    Upload,
}

impl Tab {
    const ALL: [Tab; 3] = [Tab::Recommended, Tab::Letters, Tab::Upload];

    fn id(self) -> &'static str {
        match self {
            Tab::Recommended => "Recommended",
            Tab::Letters => "Letters & numbers",
            Tab::Upload => "Upload an image",
        }
    }

    fn label(self) -> SharedString {
        match self {
            Tab::Recommended => tr!("icon-recommended"),
            Tab::Letters => tr!("icon-letters-numbers"),
            Tab::Upload => tr!("icon-upload-an-image"),
        }
    }
}

pub struct IconPicker {
    choice: Choice,
    tab: Tab,
    field: Entity<InputState>,
    shown: Vec<(SharedString, Glyph)>,
    list: ScrollHandle,
    _typing: Subscription,
}

impl EventEmitter<IconEvent> for IconPicker {}

impl IconPicker {
    pub fn new(choice: Choice, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let field = cx.new(|cx| {
            let field = InputState::new(window, cx).placeholder(tr!("icon-search-placeholder"));
            field.focus(window, cx);
            field
        });
        let typing = cx.subscribe(&field, |this, _, event, cx| {
            if let InputEvent::Change = event {
                this.list_icons(cx);
            }
        });
        let mut this = Self {
            choice,
            tab: Tab::Recommended,
            field,
            shown: Vec::new(),
            list: ScrollHandle::new(),
            _typing: typing,
        };
        this.list_icons(cx);
        this
    }

    pub fn show(&mut self, choice: Choice, cx: &mut Context<Self>) {
        if self.choice != choice {
            self.choice = choice;
            self.list_icons(cx);
        }
    }

    fn is_searching(&self, cx: &App) -> bool {
        !self.field.read(cx).value().trim().is_empty()
    }

    fn list_icons(&mut self, cx: &mut Context<Self>) {
        let typed = self.field.read(cx).value();
        let owned = |names: Vec<&str>, most| {
            let names = names.into_iter().take(most);
            names.map(String::from).collect::<Vec<_>>()
        };
        let icons = if self.is_searching(cx) {
            let mut icons = Vec::from_iter(icons::typed_letters(&typed));
            icons.extend(owned(icons::search(&typed, true), MOST_FOUND));
            icons
        } else {
            match self.tab {
                Tab::Recommended => {
                    let name = &self.choice.name;
                    let mut icons = owned(icons::search(name, false), RECOMMENDED);
                    icons.extend(icons::letters_of(name));
                    icons
                }
                Tab::Letters => icons::all_letters().collect(),
                Tab::Upload => Vec::new(),
            }
        };
        let with_glyph = |icon: String| {
            let glyph = Glyph::new(Some(&icon));
            (icon.into(), glyph)
        };
        let shown: Vec<_> = icons.into_iter().map(with_glyph).collect();
        if self.shown != shown {
            self.shown = shown;
            self.list.set_offset(point(px(0.), px(0.)));
        }
        cx.notify();
    }

    fn open_tab(&mut self, tab: Tab, window: &mut Window, cx: &mut Context<Self>) {
        self.tab = tab;
        self.field
            .update(cx, |field, cx| field.set_value("", window, cx));
        self.list_icons(cx);
    }

    fn render_tab(&self, tab: Tab, cx: &Context<Self>) -> impl IntoElement + use<> {
        let is_open = self.tab == tab && !self.is_searching(cx);
        let (colors, hover) = (palette(cx), cx.theme().accent);
        let label = tab.label();
        div()
            .id(tab.id())
            .test_support()
            .role(Role::Tab)
            .aria_label(label.clone())
            .aria_selected(is_open)
            .tab_index(0)
            .px(px(8.))
            .py(px(6.))
            .rounded(px(6.))
            .border_1()
            .border_color(transparent_black())
            .focus_visible(move |tab| tab.border_color(colors.focus))
            .cursor_pointer()
            .text_size(px(12.))
            .line_height(px(16.))
            .map(|tab| {
                if is_open {
                    tab.bg(colors.tool_tile_open).text_color(colors.text)
                } else {
                    tab.text_color(colors.muted).hover(move |tab| tab.bg(hover))
                }
            })
            .on_click(cx.listener(move |this, _, window, cx| this.open_tab(tab, window, cx)))
            .child(label)
    }

    fn render_icon(
        &self,
        icon: &SharedString,
        glyph: &Glyph,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let is_current = self.choice.icon.as_deref() == Some(icon);
        let (colors, hover) = (palette(cx), cx.theme().accent);
        let label = SharedString::from(icons::label(icon).to_string());
        let picked = icon.to_string();
        div()
            .id(icon.clone())
            .test_support()
            .role(Role::Button)
            .aria_label(label.clone())
            .aria_toggled(if is_current {
                Toggled::True
            } else {
                Toggled::False
            })
            .tab_index(0)
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .size(px(36.))
            .rounded(px(6.))
            .border_1()
            .border_color(transparent_black())
            .focus_visible(move |cell| cell.border_color(colors.focus))
            .cursor_pointer()
            .map(|cell| {
                if is_current {
                    cell.bg(colors.tool_tile_open)
                } else {
                    cell.hover(move |cell| cell.bg(hover))
                }
            })
            .tooltip(move |window, cx| Tooltip::new(label.clone()).build(window, cx))
            .on_click(cx.listener(move |_, _, _, cx| cx.emit(IconEvent::Pick(picked.clone()))))
            .child(glyph.draw(px(24.), colors.text))
    }

    fn render_upload(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let action = |id: &'static str,
                      label: SharedString,
                      icon: &'static str,
                      event: fn() -> IconEvent| {
            let (colors, hover) = (palette(cx), cx.theme().accent);
            div()
                .id(id)
                .test_support()
                .role(Role::Button)
                .aria_label(label.clone())
                .tab_index(0)
                .flex()
                .items_center()
                .gap(px(6.))
                .px(px(8.))
                .py(px(4.))
                .rounded(px(6.))
                .border_1()
                .border_color(transparent_black())
                .focus_visible(move |button| button.border_color(colors.focus))
                .cursor_pointer()
                .hover(move |button| button.bg(hover))
                .text_size(px(12.))
                .line_height(px(16.))
                .text_color(colors.muted)
                .on_click(cx.listener(move |_, _, _, cx| cx.emit(event())))
                .child(Icon::default().path(icon).size(px(16.)))
                .child(label)
        };
        let remove = self.choice.has_cover.then(|| {
            action(
                "Remove image",
                tr!("icon-remove-image"),
                "icons/image-off.svg",
                || IconEvent::RemoveCover,
            )
        });
        div()
            .flex_1()
            .flex()
            .flex_col()
            .items_start()
            .gap(px(4.))
            .child(action(
                "Upload image",
                tr!("icon-upload-image"),
                "icons/image-up.svg",
                || IconEvent::Upload,
            ))
            .children(remove)
    }

    fn render_icons(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let shown = self.shown.iter();
        let cells = shown.map(|(icon, glyph)| self.render_icon(icon, glyph, cx));
        let none = self.shown.is_empty().then(|| {
            div()
                .w_full()
                .py(px(24.))
                .text_center()
                .text_size(px(12.))
                .text_color(palette(cx).subtle)
                .child(tr!("icon-no-icons-found"))
        });
        div()
            .id("icons")
            .role(Role::Group)
            .aria_label(tr!("icon-group"))
            .flex_1()
            .h_full()
            .overflow_y_scroll()
            .track_scroll(&self.list)
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(4.))
                    .children(cells)
                    .children(none),
            )
    }
}

impl Render for IconPicker {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tabs = Tab::ALL.map(|tab| self.render_tab(tab, cx));
        let content = if self.tab == Tab::Upload && !self.is_searching(cx) {
            self.render_upload(cx).into_any_element()
        } else {
            self.render_icons(cx).into_any_element()
        };
        let glass = Icon::new(IconName::Search)
            .size(px(16.))
            .text_color(palette(cx).subtle);
        let field = Input::new(&self.field)
            .id("search-icons")
            .aria_label(tr!("icon-search"))
            .h(px(32.))
            .text_size(px(12.))
            .prefix(glass);
        div()
            .id("icon-picker")
            .role(Role::Group)
            .aria_label(tr!("tool-icon"))
            .on_action(cx.listener(|_, _: &Escape, _, cx| cx.emit(IconEvent::Close)))
            .flex()
            .flex_col()
            .gap(px(12.))
            .w(WIDTH + PADDING * 2.)
            .p(PADDING)
            .child(
                div()
                    .flex()
                    .gap(px(12.))
                    .h(HEIGHT)
                    .child(
                        div()
                            .id("icon-tabs")
                            .role(Role::TabList)
                            .flex()
                            .flex_none()
                            .flex_col()
                            .gap(px(2.))
                            .w(px(144.))
                            .children(tabs),
                    )
                    .child(content),
            )
            .child(field)
    }
}

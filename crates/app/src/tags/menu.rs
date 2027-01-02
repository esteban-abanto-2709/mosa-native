use board::{Tag, clean_tag, find_tag, tag_key};
use gpui_kit::accesskit::Toggled;
use gpui_kit::base::input::Escape;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{ActiveTheme, Icon, IconName};
use gpui_kit::prelude::*;
use gpui_kit::*;

use crate::canvas::history::TagChange;
use crate::i18n::tr;
use crate::tags::{TagList, chip};
use crate::theme::palette;
use crate::toolbar::colors::{ColorEvent, ColorPanel};

const LINK: &str = "\u{1}";
const WIDTH: Pixels = px(300.);
const ROW: Pixels = px(36.);

pub enum TagEvent {
    Add(String),
    TakeOff(String),
    Edit(TagChange),
    Browse(String),
    Close,
}

struct Editing {
    name: String,
    field: Entity<InputState>,
    colors: Entity<ColorPanel>,
    is_taken: bool,
    _typing: Subscription,
    _picking: Subscription,
}

pub struct TagMenu {
    chosen: Vec<Vec<String>>,
    tags: Entity<TagList>,
    field: Entity<InputState>,
    editing: Option<Editing>,
    _typing: Subscription,
}

impl EventEmitter<TagEvent> for TagMenu {}

impl TagMenu {
    pub fn new(
        chosen: Vec<Vec<String>>,
        tags: Entity<TagList>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let field = cx.new(|cx| {
            let field = InputState::new(window, cx).placeholder(tr!("tags-placeholder"));
            field.focus(window, cx);
            field
        });
        let typing = cx.subscribe_in(&field, window, |this, _, event, window, cx| match event {
            InputEvent::Change => cx.notify(),
            InputEvent::PressEnter { .. } => this.enter(window, cx),
            _ => {}
        });
        cx.observe_in(&tags, window, |this, _, window, cx| {
            this.follow_list(window, cx)
        })
        .detach();
        Self {
            chosen,
            tags,
            field,
            editing: None,
            _typing: typing,
        }
    }

    fn edit(&mut self, tag: &Tag, window: &mut Window, cx: &mut Context<Self>) {
        let colors = cx.new(|cx| ColorPanel::new(Some(tag.color), false, window, cx));
        let field = cx.new(|cx| {
            let mut field = InputState::new(window, cx);
            field.set_value(tag.name.clone(), window, cx);
            field.focus(window, cx);
            field.select_all(window, cx);
            field
        });
        let typing = cx.subscribe_in(&field, window, |this, _, event, window, cx| match event {
            InputEvent::Change => {
                if let Some(editing) = &mut this.editing {
                    editing.is_taken = false;
                    cx.notify();
                }
            }
            InputEvent::PressEnter { .. } => this.rename(window, cx),
            _ => {}
        });
        let picking = cx.subscribe_in(&colors, window, |this, _, event, window, cx| match event {
            ColorEvent::Pick(Some(color)) => this.recolor(*color, cx),
            ColorEvent::Pick(None) => {}
            ColorEvent::Close => this.go_back(window, cx),
        });
        self.editing = Some(Editing {
            name: tag.name.clone(),
            field,
            colors,
            is_taken: false,
            _typing: typing,
            _picking: picking,
        });
        cx.notify();
    }

    fn go_back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.editing = None;
        self.field.update(cx, |field, cx| field.focus(window, cx));
        cx.notify();
    }

    fn rename(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let all = self.all(cx);
        let Some(editing) = &mut self.editing else {
            return;
        };
        let (from, to) = (
            editing.name.clone(),
            clean_tag(&editing.field.read(cx).value()),
        );
        let is_other = tag_key(&from) != tag_key(&to);
        if is_other && find_tag(&all, &to).is_some() {
            editing.is_taken = true;
            cx.notify();
            return;
        }
        if !to.is_empty() && to != from {
            cx.emit(TagEvent::Edit(TagChange::Rename { from, to }));
        }
        self.go_back(window, cx);
    }

    fn recolor(&mut self, to: u32, cx: &mut Context<Self>) {
        let Some(editing) = &self.editing else {
            return;
        };
        let (name, from) = self.tags.read(cx).look(&editing.name);
        if from != to {
            cx.emit(TagEvent::Edit(TagChange::Recolor { name, from, to }));
        }
    }

    fn escape(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.editing.is_some() {
            self.go_back(window, cx);
        } else {
            cx.emit(TagEvent::Close);
        }
    }

    fn follow_list(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(editing) = &self.editing {
            let (_, color) = self.tags.read(cx).look(&editing.name);
            let colors = editing.colors.clone();
            colors.update(cx, |colors, cx| colors.show(Some(color), window, cx));
        }
        cx.notify();
    }

    pub fn show(&mut self, chosen: Vec<Vec<String>>, cx: &mut Context<Self>) {
        if self.chosen != chosen {
            self.chosen = chosen;
            cx.notify();
        }
    }

    fn all(&self, cx: &App) -> Vec<Tag> {
        self.tags.read(cx).with(self.chosen.iter().flatten())
    }

    fn typed(&self, cx: &App) -> String {
        clean_tag(&self.field.read(cx).value())
    }

    fn state(&self, name: &str) -> Toggled {
        let key = tag_key(name);
        let has_it = |tags: &&Vec<String>| tags.iter().any(|tag| tag_key(tag) == key);
        match self.chosen.iter().filter(has_it).count() {
            0 => Toggled::False,
            count if count == self.chosen.len() => Toggled::True,
            _ => Toggled::Mixed,
        }
    }

    fn enter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let typed = self.typed(cx);
        if typed.is_empty() {
            return;
        }
        let known = find_tag(&self.all(cx), &typed).map(|tag| tag.name.clone());
        cx.emit(TagEvent::Add(known.unwrap_or(typed)));
        self.field.update(cx, |field, cx| {
            field.set_value("", window, cx);
            field.focus(window, cx);
        });
        cx.notify();
    }

    fn toggle(&mut self, name: String, cx: &mut Context<Self>) {
        cx.emit(match self.state(&name) {
            Toggled::True => TagEvent::TakeOff(name),
            _ => TagEvent::Add(name),
        });
    }

    fn render_row(&self, tag: &Tag, cx: &Context<Self>) -> impl IntoElement + use<> {
        let (colors, hover) = (palette(cx), cx.theme().accent);
        let state = self.state(&tag.name);
        let mark = match state {
            Toggled::True => Some("icons/check.svg"),
            Toggled::Mixed => Some("icons/minus.svg"),
            Toggled::False => None,
        };
        let mark = mark.map(|icon| {
            Icon::default()
                .path(icon)
                .size(px(12.))
                .text_color(cx.theme().popover)
        });
        let check = div()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .size(px(16.))
            .rounded(px(2.))
            .map(|check| match state {
                Toggled::False => check.border_1().border_color(colors.subtle),
                _ => check.bg(colors.text),
            })
            .children(mark);
        let name = tag.name.clone();
        div()
            .flex()
            .flex_none()
            .items_center()
            .h(ROW)
            .pr(px(8.))
            .rounded(px(6.))
            .hover(move |row| row.bg(hover))
            .child(
                div()
                    .id(SharedString::from(format!("tag {name}")))
                    .test_support()
                    .role(Role::CheckBox)
                    .aria_label(name.clone())
                    .aria_toggled(state)
                    .tab_index(0)
                    .flex()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .items_center()
                    .gap(px(10.))
                    .pl(px(15.))
                    .rounded(px(6.))
                    .border_1()
                    .border_color(transparent_black())
                    .focus_visible(move |row| row.border_color(colors.focus))
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                        this.toggle(name.clone(), cx);
                        if !event.is_keyboard() {
                            this.field.update(cx, |field, cx| field.focus(window, cx));
                        }
                    }))
                    .child(check)
                    .child(div().min_w_0().child(chip(&tag.name, tag.color, true))),
            )
            .child(self.render_dots(tag, cx))
    }

    fn render_dots(&self, tag: &Tag, cx: &Context<Self>) -> impl IntoElement + use<> {
        let colors = palette(cx);
        let edited = tag.clone();
        div()
            .id(SharedString::from(format!("edit {}", tag.name)))
            .test_support()
            .role(Role::Button)
            .aria_label(tr!("tags-edit-named", tag = tag.name.as_str()))
            .tab_index(0)
            .flex_none()
            .p(px(3.))
            .rounded(px(4.))
            .border_1()
            .border_color(transparent_black())
            .focus_visible(move |dots| dots.border_color(colors.focus))
            .hover(move |dots| dots.bg(colors.tool_tile_open))
            .cursor_pointer()
            .tooltip(|window, cx| Tooltip::new(tr!("tags-edit-tag")).build(window, cx))
            .on_click(cx.listener(move |this, _, window, cx| this.edit(&edited, window, cx)))
            .child(
                Icon::default()
                    .path("icons/ellipsis.svg")
                    .size(px(16.))
                    .text_color(colors.subtle),
            )
    }

    fn render_editor(&self, editing: &Editing, cx: &Context<Self>) -> Stateful<Div> {
        let (colors, hover) = (palette(cx), cx.theme().accent);
        let (name, color) = self.tags.read(cx).look(&editing.name);
        let count = find_tag(self.tags.read(cx).all(), &name).map_or(0, |tag| tag.count);
        let label = tr!("tags-cards", count = count);
        let (text, focus, browsed) = (colors.text, colors.focus, name.clone());
        let browse = div()
            .id("browse-tag")
            .test_support()
            .role(Role::Link)
            .aria_label(tr!("tags-show-cards", count = count))
            .tab_index(0)
            .underline()
            .cursor_pointer()
            .hover(move |link| link.text_color(text))
            .focus_visible(move |link| link.text_color(focus))
            .on_click(cx.listener(move |_, _, _, cx| {
                cx.emit(TagEvent::Browse(browsed.clone()));
            }))
            .child(label);
        let back = div()
            .id("back-to-tags")
            .test_support()
            .role(Role::Button)
            .aria_label(tr!("tags-back-to-tags"))
            .tab_index(0)
            .flex_none()
            .p(px(3.))
            .rounded(px(6.))
            .border_1()
            .border_color(transparent_black())
            .focus_visible(move |back| back.border_color(colors.focus))
            .hover(move |back| back.bg(hover))
            .cursor_pointer()
            .on_click(cx.listener(|this, _, window, cx| this.go_back(window, cx)))
            .child(
                Icon::default()
                    .path("icons/chevron-left.svg")
                    .size(px(16.))
                    .text_color(colors.muted),
            );
        let field = Input::new(&editing.field)
            .id("rename-tag")
            .aria_label(tr!("tags-rename-tag"))
            .h(px(40.))
            .text_size(px(14.))
            .when(editing.is_taken, |field| {
                field.border_color(cx.theme().danger)
            });
        let used = tr!("tags-used-on", cards = LINK);
        let (before, after) = used.split_once(LINK).unwrap_or((&used, ""));
        let around = |text: &str| SharedString::from(text.trim().to_string());
        let (before, after) = (around(before), around(after));
        let small = || div().text_size(px(12.)).line_height(px(16.));
        let taken = editing
            .is_taken
            .then(|| small().text_color(colors.error).child(tr!("tags-taken")));
        let removed = name.clone();
        let delete = div()
            .id("delete-tag")
            .test_support()
            .role(Role::Button)
            .aria_label(tr!("tags-delete-tag"))
            .tab_index(0)
            .flex()
            .items_center()
            .gap(px(8.))
            .h(ROW)
            .px(px(7.))
            .rounded(px(6.))
            .border_1()
            .border_color(transparent_black())
            .focus_visible(move |row| row.border_color(colors.focus))
            .hover(move |row| row.bg(hover))
            .cursor_pointer()
            .text_size(px(14.))
            .text_color(colors.error)
            .on_click(cx.listener(move |this, _, window, cx| {
                cx.emit(TagEvent::Edit(TagChange::Remove(removed.clone())));
                this.go_back(window, cx);
            }))
            .child(Icon::default().path("icons/trash.svg").size(px(16.)))
            .child(tr!("tags-delete-tag"));
        div()
            .id("tag-editor")
            .role(Role::Group)
            .aria_label(tr!("tags-edit-tag"))
            .w(WIDTH)
            .p(px(12.))
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(4.))
                    .child(back)
                    .child(div().min_w_0().child(chip(&name, color, true))),
            )
            .child(field)
            .children(taken)
            .child(div().m(px(-16.)).my(px(-12.)).child(editing.colors.clone()))
            .child(delete)
            .child(
                small()
                    .flex()
                    .gap(px(3.))
                    .pt(px(10.))
                    .border_t_1()
                    .border_color(cx.theme().border)
                    .text_color(colors.subtle)
                    .child(before)
                    .child(browse)
                    .children((!after.is_empty()).then_some(after)),
            )
    }

    fn render_create(&self, name: &str, cx: &Context<Self>) -> impl IntoElement + use<> {
        let (colors, hover) = (palette(cx), cx.theme().accent);
        let label = tr!("tags-create", tag = name);
        div()
            .id("create-tag")
            .test_support()
            .role(Role::Button)
            .aria_label(label.clone())
            .tab_index(0)
            .mx(px(6.))
            .mb(px(6.))
            .flex()
            .flex_none()
            .items_center()
            .gap(px(10.))
            .h(ROW)
            .px(px(15.))
            .rounded(px(6.))
            .border_1()
            .border_color(transparent_black())
            .focus_visible(move |row| row.border_color(colors.focus))
            .hover(move |row| row.bg(hover))
            .cursor_pointer()
            .text_size(px(14.))
            .text_color(colors.muted)
            .on_click(cx.listener(|this, _, window, cx| this.enter(window, cx)))
            .child(Icon::new(IconName::Plus).flex_none().size(px(16.)))
            .child(div().min_w_0().truncate().child(label))
    }
}

impl Render for TagMenu {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let escape = cx.listener(|this, _: &Escape, window, cx| this.escape(window, cx));
        if let Some(editing) = &self.editing {
            return self.render_editor(editing, cx).on_action(escape);
        }
        let (all, typed) = (self.all(cx), self.typed(cx));
        let key = tag_key(&typed);
        let is_new = !typed.is_empty() && find_tag(&all, &typed).is_none();
        let create = is_new.then(|| self.render_create(&typed, cx));
        let hint = (all.is_empty() && typed.is_empty()).then(|| {
            div()
                .px(px(24.))
                .pt(px(8.))
                .pb(px(20.))
                .text_center()
                .text_size(px(14.))
                .line_height(px(20.))
                .text_color(palette(cx).subtle)
                .child(tr!("tags-hint"))
        });
        let shown = all.iter().filter(|tag| tag_key(&tag.name).contains(&key));
        let rows: Vec<_> = shown.map(|tag| self.render_row(tag, cx)).collect();
        let list = (!rows.is_empty()).then(|| {
            div()
                .id("tag-list")
                .role(Role::Group)
                .aria_label(tr!("tags"))
                .max_h(window.viewport_size().height * 0.5)
                .flex()
                .flex_col()
                .overflow_y_scroll()
                .px(px(6.))
                .pb(px(6.))
                .children(rows)
        });
        let field = Input::new(&self.field)
            .id("tag-name")
            .aria_label(tr!("tags-tag-name"))
            .h(px(40.))
            .text_size(px(14.));
        div()
            .id("tag-menu")
            .role(Role::Group)
            .aria_label(tr!("tags"))
            .on_action(escape)
            .w(WIDTH)
            .flex()
            .flex_col()
            .child(div().p(px(8.)).child(field))
            .children(create)
            .children(hint)
            .children(list)
    }
}

#[cfg(test)]
impl TagMenu {
    pub fn states(&self, cx: &App) -> Vec<(String, Toggled)> {
        let all = self.all(cx).into_iter();
        all.map(|tag| (tag.name.clone(), self.state(&tag.name)))
            .collect()
    }
}

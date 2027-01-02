use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{ActiveTheme, Icon, IconName};
use gpui_kit::prelude::*;
use gpui_kit::*;
use note::{Block, Format, List};

use crate::i18n::tr;
use crate::theme::{HEADING_FONT, Paper, palette};
use crate::toolbar::ToolEvent;

const SECONDARY: &str = if cfg!(target_os = "macos") {
    "Cmd"
} else {
    "Ctrl"
};

fn blocks() -> [(Block, &'static str, SharedString, &'static str); 6] {
    [
        (
            Block::Heading(1),
            "Large heading",
            tr!("format-large-heading"),
            "Alt+1",
        ),
        (Block::Heading(2), "Heading", tr!("format-heading"), "Alt+2"),
        (
            Block::Normal,
            "Normal text",
            tr!("format-normal-text"),
            "Alt+0",
        ),
        (Block::Code, "Code block", tr!("format-code-block"), "Alt+C"),
        (Block::Callout, "Callout", tr!("format-callout"), "Alt+N"),
        (Block::Quote, "Quote", tr!("format-quote"), "Shift+B"),
    ]
}

fn inks() -> [(&'static str, SharedString, u32); 5] {
    [
        ("Blue", tr!("color-blue"), 0x4ebafd),
        ("Green", tr!("color-green"), 0x4eb85a),
        ("Orange", tr!("color-orange"), 0xff8d22),
        ("Red", tr!("color-red"), 0xf52929),
        ("Gray", tr!("color-gray"), GRAY),
    ]
}
const GRAY: u32 = 0x5f6672;

fn highlights() -> [(&'static str, SharedString, u32); 6] {
    [
        ("Black", tr!("color-black"), 0x000000),
        ("Blue", tr!("color-blue"), 0x8ae0ff),
        ("Lime", tr!("color-lime"), 0xc9f201),
        ("Yellow", tr!("color-yellow"), 0xffce26),
        ("Pink", tr!("color-pink"), 0xffa4de),
        ("Gray", tr!("color-gray"), 0xe8e9eb),
    ]
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TextEdit {
    Format(Format),
    Color(Option<u32>),
    List(List),
    Block(Block),
    Rule,
    AddRow,
    AddColumn,
    DeleteRow,
    DeleteColumn,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TextTools {
    pub block: Block,
    pub list: Option<List>,
    pub is_bold: bool,
    pub is_italic: bool,
    pub is_strike: bool,
    pub is_code: bool,
    pub color: Option<u32>,
    pub highlight: Option<u32>,
    pub link: Option<String>,
    pub takes_rule: bool,
    pub is_in_table: bool,
}

impl TextTools {
    fn takes_color(&self) -> bool {
        !self.is_code && self.block != Block::Code
    }
}

pub fn style_menu(
    tools: &TextTools,
    on_event: impl Fn(ToolEvent, &mut Window, &mut App) + Clone + 'static,
    cx: &App,
) -> Stateful<Div> {
    let (hover, colors) = (cx.theme().accent, palette(cx));
    let (focus, subtle) = (colors.focus, colors.subtle);
    let blocks = blocks().map(|(block, id, label, keys)| {
        let is_current = block == tools.block;
        let on_event = on_event.clone();
        let name = div().flex_1().map(|name| match block {
            Block::Heading(1) => name
                .font_family(HEADING_FONT)
                .font_weight(FontWeight::SEMIBOLD)
                .text_size(px(20.)),
            Block::Heading(_) => name
                .font_family(HEADING_FONT)
                .font_weight(FontWeight::SEMIBOLD)
                .text_size(px(15.)),
            Block::Code => name.font_family(cx.theme().mono_font_family.clone()),
            _ => name,
        });
        let check = is_current.then(|| Icon::new(IconName::Check).size(px(16.)));
        div()
            .id(id)
            .test_support()
            .role(Role::MenuItemRadio)
            .aria_label(label.clone())
            .aria_toggled(Toggled::from(is_current))
            .tab_index(0)
            .flex()
            .items_center()
            .gap(px(8.))
            .py(px(6.))
            .pl(px(8.))
            .pr(px(12.))
            .rounded(px(6.))
            .border_1()
            .border_color(transparent_black())
            .focus_visible(move |item| item.border_color(focus))
            .hover(move |item| item.bg(hover))
            .cursor_pointer()
            .text_size(px(14.))
            .line_height(px(20.))
            .on_click(move |_, window, cx| {
                on_event(ToolEvent::Text(TextEdit::Block(block)), window, cx);
            })
            .child(div().size(px(16.)).flex_none().children(check))
            .child(name.child(label))
            .child(
                div()
                    .ml(px(24.))
                    .text_size(px(12.))
                    .text_color(subtle)
                    .child(format!("{SECONDARY}+{keys}")),
            )
    });
    let can_color = tools.takes_color();
    let swatch = |group: &'static str,
                  group_name: SharedString,
                  id: &'static str,
                  label: SharedString,
                  is_on: bool,
                  edit| {
        let on_event = on_event.clone();
        let edge = if is_on {
            colors.text
        } else {
            transparent_black()
        };
        let hover = colors.text.opacity(0.5);
        div()
            .id(SharedString::from(format!("{group} {id}")))
            .test_support()
            .role(Role::Button)
            .aria_label(tr!(
                "format-swatch",
                group = group_name.as_ref(),
                color = label.as_ref()
            ))
            .aria_toggled(Toggled::from(is_on))
            .rounded(px(4.))
            .border(px(1.5))
            .border_color(edge)
            .p(px(2.))
            .tooltip(move |window, cx| Tooltip::new(label.clone()).build(window, cx))
            .map(|swatch| {
                if !can_color {
                    return swatch.opacity(0.4);
                }
                swatch
                    .tab_index(0)
                    .focus_visible(move |swatch| swatch.border_color(focus))
                    .when(!is_on, |swatch| {
                        swatch.hover(move |swatch| swatch.border_color(hover))
                    })
                    .cursor_pointer()
                    .on_click(move |_, window, cx| on_event(ToolEvent::Text(edit), window, cx))
            })
    };
    let letter = || {
        div()
            .flex()
            .justify_center()
            .w(px(24.))
            .h(px(20.))
            .rounded(px(2.))
            .text_size(px(14.))
            .line_height(px(20.))
            .font_weight(FontWeight::SEMIBOLD)
            .child("A")
    };
    let has_none = tools.color.is_none() && tools.highlight.is_none();
    let plain = swatch(
        "Color",
        tr!("format-color"),
        "Default",
        tr!("format-default"),
        has_none,
        TextEdit::Color(None),
    )
    .child(letter())
    .into_any_element();
    let inks = inks().map(|(id, label, color)| {
        let shown = if color == GRAY {
            colors.muted
        } else {
            rgb(color).into()
        };
        let is_on = tools.color == Some(color);
        swatch(
            "Color",
            tr!("format-color"),
            id,
            label,
            is_on,
            TextEdit::Color(Some(color)),
        )
        .child(letter().text_color(shown))
        .into_any_element()
    });
    let highlights = highlights().map(|(id, label, color)| {
        let paper = Paper::new(color);
        let is_on = tools.highlight == Some(color);
        let edit = TextEdit::Format(Format::Highlight(color));
        swatch("Highlight", tr!("format-highlight"), id, label, is_on, edit)
            .child(letter().bg(paper.color).text_color(paper.ink))
            .into_any_element()
    });
    let group = |id: &'static str, label: SharedString, swatches: Vec<AnyElement>| {
        div()
            .id(id)
            .role(Role::Group)
            .aria_label(label.clone())
            .border_t_1()
            .border_color(cx.theme().border)
            .px(px(12.))
            .pt(px(12.))
            .pb(px(12.))
            .child(
                div()
                    .mb(px(8.))
                    .text_size(px(11.))
                    .line_height(px(16.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(cx.theme().muted_foreground)
                    .child(label),
            )
            .child(div().flex().justify_between().children(swatches))
    };
    div()
        .id("text-style-menu")
        .role(Role::Menu)
        .aria_label(tr!("tool-text-style"))
        .min_w(px(256.))
        .child(div().p(px(8.)).children(blocks))
        .child(group(
            "Color",
            tr!("format-color"),
            [plain].into_iter().chain(inks).collect(),
        ))
        .child(group(
            "Highlight",
            tr!("format-highlight"),
            highlights.into(),
        ))
}

pub fn insert_menu(
    tools: &TextTools,
    on_event: impl Fn(ToolEvent, &mut Window, &mut App) + Clone + 'static,
    cx: &App,
) -> Stateful<Div> {
    let (hover, focus) = (cx.theme().accent, palette(cx).focus);
    let item = |id: &'static str,
                label: SharedString,
                icon: &'static str,
                is_ready: bool,
                event: fn() -> ToolEvent| {
        let on_event = on_event.clone();
        let icon = Icon::default()
            .path(icon)
            .size(px(16.))
            .text_color(cx.theme().muted_foreground);
        div()
            .id(id)
            .test_support()
            .role(Role::MenuItem)
            .aria_label(label.clone())
            .flex()
            .items_center()
            .gap(px(8.))
            .py(px(6.))
            .pl(px(8.))
            .pr(px(12.))
            .rounded(px(6.))
            .border_1()
            .border_color(transparent_black())
            .text_size(px(14.))
            .line_height(px(20.))
            .map(|item| {
                if !is_ready {
                    return item.opacity(0.4);
                }
                item.tab_index(0)
                    .focus_visible(move |item| item.border_color(focus))
                    .hover(move |item| item.bg(hover))
                    .cursor_pointer()
                    .on_click(move |_, window, cx| on_event(event(), window, cx))
            })
            .child(icon)
            .child(label)
    };
    let takes_link = tools.block != Block::Code;
    div()
        .id("insert-menu")
        .role(Role::Menu)
        .aria_label(tr!("tool-insert"))
        .min_w(px(176.))
        .p(px(8.))
        .child(item(
            "Divider line",
            tr!("format-divider-line"),
            "icons/minus.svg",
            tools.takes_rule,
            || ToolEvent::Text(TextEdit::Rule),
        ))
        .child(item(
            "Link to board",
            tr!("format-link-to-board"),
            "icons/layout-dashboard.svg",
            takes_link,
            || ToolEvent::PickBoard,
        ))
}

pub fn link_form(field: &Entity<InputState>, cx: &App) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(px(8.))
        .w(px(272.))
        .p(px(16.))
        .child(
            div()
                .text_size(px(12.))
                .line_height(px(16.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(cx.theme().muted_foreground)
                .child(tr!("format-link-url")),
        )
        .child(
            Input::new(field)
                .id("link-url")
                .aria_label(tr!("format-link-url")),
        )
}

pub fn more_menu(
    tools: &TextTools,
    on_event: impl Fn(ToolEvent, &mut Window, &mut App) + 'static,
    cx: &App,
) -> Div {
    let (hover, colors) = (cx.theme().accent, palette(cx));
    let (focus, is_on) = (colors.focus, tools.is_code);
    let ink = if is_on { colors.text } else { colors.muted };
    let icon = Icon::default().path("icons/code-xml.svg").size(px(20.));
    let code = div()
        .id("Inline code")
        .test_support()
        .role(Role::Button)
        .aria_label(tr!("format-inline-code"))
        .aria_toggled(Toggled::from(is_on))
        .flex()
        .items_center()
        .justify_center()
        .size(px(36.))
        .rounded(px(6.))
        .border_1()
        .border_color(transparent_black())
        .when(is_on, |code| code.bg(hover))
        .tooltip(|window, cx| {
            let text = tr!("format-inline-code-hint", key = SECONDARY);
            Tooltip::new(text).build(window, cx)
        })
        .map(|code| {
            if tools.block == Block::Code {
                return code.opacity(0.4);
            }
            code.tab_index(0)
                .focus_visible(move |code| code.border_color(focus))
                .hover(move |code| code.bg(hover))
                .cursor_pointer()
                .on_click(move |_, window, cx| {
                    let edit = TextEdit::Format(Format::Code);
                    on_event(ToolEvent::Text(edit), window, cx);
                })
        })
        .child(icon.text_color(ink));
    div().p(px(8.)).child(code)
}

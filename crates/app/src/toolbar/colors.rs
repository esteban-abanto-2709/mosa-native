use gpui_kit::base::input::Escape;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{ActiveTheme, Icon};
use gpui_kit::prelude::*;
use gpui_kit::*;

use crate::theme::palette;

const COLORS: [(&str, u32); 12] = [
    ("Light grey", 0xbbbec3),
    ("Grey", 0x5f6672),
    ("Teal", 0x62dbc8),
    ("Green", 0x7cd651),
    ("Brown", 0xd58558),
    ("Yellow", 0xffd14d),
    ("Orange", 0xff8d48),
    ("Red", 0xff5757),
    ("Pink", 0xff6ed4),
    ("Purple", 0xad6fff),
    ("Blue", 0x4ebafd),
    ("Dark blue", 0x5882f8),
];
const CELL: Pixels = px(24.);
const GAP: Pixels = px(8.);
const PADDING: Pixels = px(16.);
const COLUMNS: f32 = 5.0;

pub enum ColorEvent {
    Pick(Option<u32>),
    Close,
}

pub struct ColorPanel {
    current: Option<u32>,
    can_clear: bool,
    field: Entity<InputState>,
    is_wrong: bool,
    _typing: Subscription,
}

impl EventEmitter<ColorEvent> for ColorPanel {}

impl ColorPanel {
    pub fn new(
        current: Option<u32>,
        can_clear: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let field = cx.new(|cx| {
            let mut field = InputState::new(window, cx).placeholder("#RRGGBB");
            field.set_value(shown(current), window, cx);
            field.focus(window, cx);
            field.select_all(window, cx);
            field
        });
        let typing = cx.subscribe_in(&field, window, |this, _, event, _, cx| match event {
            InputEvent::Change => {
                this.is_wrong = false;
                cx.notify();
            }
            InputEvent::PressEnter { .. } => match this.typed(cx) {
                Some(color) => {
                    cx.emit(ColorEvent::Pick(Some(color)));
                    cx.emit(ColorEvent::Close);
                }
                None => {
                    this.is_wrong = true;
                    cx.notify();
                }
            },
            _ => {}
        });
        Self {
            current,
            can_clear,
            field,
            is_wrong: false,
            _typing: typing,
        }
    }

    pub fn show(&mut self, current: Option<u32>, window: &mut Window, cx: &mut Context<Self>) {
        if self.current != current {
            self.current = current;
            self.field.update(cx, |field, cx| {
                field.set_value(shown(current), window, cx);
            });
            cx.notify();
        }
    }

    #[cfg(test)]
    pub fn current(&self) -> Option<u32> {
        self.current
    }

    fn typed(&self, cx: &App) -> Option<u32> {
        read_hex(&self.field.read(cx).value())
    }

    fn render_cell(
        &self,
        name: &'static str,
        color: Option<u32>,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let (colors, popover) = (palette(cx), cx.theme().popover);
        let ring = |width: f32| {
            vec![
                BoxShadow::new(px(0.), px(0.), colors.text).spread_radius(px(width + 1.)),
                BoxShadow::new(px(0.), px(0.), popover).spread_radius(px(1.)),
            ]
        };
        let cell = div()
            .id(name)
            .test_support()
            .role(Role::Button)
            .aria_label(name)
            .tab_index(0)
            .size(CELL)
            .rounded(px(3.))
            .cursor_pointer()
            .focus_visible({
                let ring = ring(2.);
                move |cell| cell.shadow(ring)
            })
            .tooltip(move |window, cx| Tooltip::new(name).build(window, cx))
            .on_click(cx.listener(move |_, _, _, cx| cx.emit(ColorEvent::Pick(color))));
        match color {
            Some(color) if self.current == Some(color) => cell.bg(rgb(color)).shadow(ring(2.)),
            Some(color) => cell.bg(rgb(color)).hover(move |cell| cell.shadow(ring(1.))),
            None => cell
                .flex()
                .items_center()
                .justify_center()
                .border_1()
                .border_color(cx.theme().input)
                .hover(move |cell| cell.bg(colors.hover))
                .child(
                    Icon::default()
                        .path("icons/ban.svg")
                        .size(px(14.))
                        .text_color(colors.subtle),
                ),
        }
    }
}

fn shown(color: Option<u32>) -> String {
    color
        .map(|color| board::write_color(color).to_uppercase())
        .unwrap_or_default()
}

fn read_hex(typed: &str) -> Option<u32> {
    let digits = typed.trim().trim_start_matches('#');
    let digits = if digits.chars().count() == 3 {
        digits.chars().flat_map(|digit| [digit, digit]).collect()
    } else {
        digits.to_string()
    };
    board::parse_color(&format!("#{digits}"))
}

impl Render for ColorPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let sample = self.typed(cx).or(self.current);
        let clear = self.can_clear.then_some(("No color", None));
        let cells = clear
            .into_iter()
            .chain(COLORS.map(|(name, color)| (name, Some(color))));
        let field = Input::new(&self.field)
            .id("hex")
            .aria_label("Hex code of the color")
            .h(px(28.))
            .text_size(px(12.))
            .font_family(cx.theme().mono_font_family.clone())
            .when(self.is_wrong, |field| field.border_color(cx.theme().danger));
        div()
            .id("colors")
            .role(Role::Group)
            .aria_label("Colors")
            .on_action(cx.listener(|_, _: &Escape, _, cx| cx.emit(ColorEvent::Close)))
            .flex()
            .flex_col()
            .gap(px(12.))
            .w(CELL * COLUMNS + GAP * (COLUMNS - 1.0) + PADDING * 2.)
            .p(PADDING)
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(GAP)
                    .children(cells.map(|(name, color)| self.render_cell(name, color, cx))),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(GAP)
                    .child(
                        div()
                            .flex_none()
                            .size(px(20.))
                            .rounded_full()
                            .border_1()
                            .border_color(cx.theme().input)
                            .when_some(sample, |circle, color| circle.bg(rgb(color))),
                    )
                    .child(div().flex_1().min_w_0().child(field)),
            )
            .when(self.is_wrong, |panel| {
                panel.child(
                    div()
                        .text_size(px(12.))
                        .line_height(px(16.))
                        .text_color(palette(cx).error)
                        .child("Write a hex code, such as #5882F8."),
                )
            })
    }
}

#[cfg(test)]
mod tests {
    use std::prelude::v1::test;

    use super::*;

    #[test]
    fn a_hex_code_is_read_as_people_write_it() {
        for typed in ["#A9CDF0", "a9cdf0", "  #a9CDf0 "] {
            assert_eq!(read_hex(typed), Some(0xa9cdf0), "{typed}");
        }
        assert_eq!(read_hex("#fa0"), Some(0xffaa00));
        for typed in ["", "#", "red", "#12345", "#1234567", "#ñññ", "+12345"] {
            assert_eq!(read_hex(typed), None, "{typed}");
        }
    }
}

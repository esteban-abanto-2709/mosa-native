use gpui_kit::accesskit::Toggled;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::popover::Popover;
use gpui_kit::component::slider::{Slider, SliderEvent, SliderState};
use gpui_kit::component::{ActiveTheme, Icon, IconName};
use gpui_kit::prelude::*;
use gpui_kit::*;

use crate::canvas::Canvas;
use crate::canvas::geometry::{MAX_ZOOM, MIN_ZOOM};
use crate::i18n::{self, tr};
use crate::theme::{self, Choice, palette};
use crate::toolbar;

const ZOOM_STEP: f64 = 1.2;
const SLIDER_STEP: f32 = 5.0;

struct Zoom {
    canvas: Entity<Canvas>,
    slider: Entity<SliderState>,
    _follow: [Subscription; 2],
}

impl Zoom {
    fn new(canvas: Entity<Canvas>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let percent = percent(&canvas, cx);
        let slider = cx.new(|_| {
            SliderState::new()
                .max((MAX_ZOOM * 100.0) as f32)
                .min((MIN_ZOOM * 100.0) as f32)
                .step(SLIDER_STEP)
                .default_value(percent)
        });
        let slid = cx.subscribe(&slider, |this, _, event, cx| {
            if let SliderEvent::Change(value) = event {
                let zoom = f64::from(value.end()) / 100.0;
                this.canvas
                    .update(cx, |canvas, cx| canvas.zoom_to(zoom, cx));
            }
        });
        let zoomed = cx.observe_in(&canvas, window, |this, canvas, window, cx| {
            let percent = self::percent(&canvas, cx);
            if this.slider.read(cx).value().end() != percent {
                let slider = this.slider.clone();
                slider.update(cx, |slider, cx| slider.set_value(percent, window, cx));
                cx.notify();
            }
        });
        Self {
            canvas,
            slider,
            _follow: [slid, zoomed],
        }
    }

    fn zoom_by(&self, factor: f64, cx: &mut Context<Self>) {
        self.canvas
            .update(cx, |canvas, cx| canvas.zoom_to(canvas.zoom() * factor, cx));
    }
}

impl Render for Zoom {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (muted, text) = (cx.theme().muted_foreground, cx.theme().foreground);
        let step = |id: &'static str, label: SharedString, icon: &'static str| {
            Button::new(id)
                .ghost()
                .flex_none()
                .size(px(28.))
                .icon(Icon::empty().path(icon).size_4().text_color(muted))
                .accessibility_label(label.clone())
                .tooltip(label)
        };
        let percent = format!("{:.0}%", percent(&self.canvas, cx));
        div()
            .child(title(tr!("view-zoom")))
            .child(note(tr!("view-zoom-hint"), cx))
            .child(
                div()
                    .mt_3()
                    .flex()
                    .items_center()
                    .gap_1()
                    .child(
                        step("zoom-out", tr!("view-zoom-out"), "icons/minus.svg").on_click(
                            cx.listener(|this, _, _, cx| this.zoom_by(1.0 / ZOOM_STEP, cx)),
                        ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w_0()
                            .items_center()
                            .child(
                                Button::new("full-size")
                                    .ghost()
                                    .h(px(16.))
                                    .px_1()
                                    .accessibility_label(tr!(
                                        "view-zoom-level",
                                        percent = percent.to_string()
                                    ))
                                    .tooltip(tr!("view-zoom-reset"))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.canvas
                                            .update(cx, |canvas, cx| canvas.zoom_to(1.0, cx));
                                    }))
                                    .child(div().text_xs().text_color(muted).child(percent)),
                            )
                            .child(
                                Slider::new(&self.slider)
                                    .accessibility_label(tr!("view-zoom"))
                                    .bg(text)
                                    .text_color(text),
                            ),
                    )
                    .child(
                        step("zoom-in", tr!("view-zoom-in"), "icons/plus.svg")
                            .on_click(cx.listener(|this, _, _, cx| this.zoom_by(ZOOM_STEP, cx))),
                    ),
            )
            .child(
                Button::new("scale-to-fit")
                    .ghost()
                    .mt_3()
                    .w_full()
                    .h(px(34.))
                    .border_1()
                    .border_color(cx.theme().border)
                    .tooltip(tr!("view-fit-hint"))
                    .accessibility_label(tr!("view-fit"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.canvas.update(cx, |canvas, cx| canvas.scale_to_fit(cx));
                    }))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .text_sm()
                            .child(
                                Icon::empty()
                                    .path("icons/maximize.svg")
                                    .size_4()
                                    .text_color(muted),
                            )
                            .child(tr!("view-fit")),
                    ),
            )
    }
}

fn percent(canvas: &Entity<Canvas>, cx: &App) -> f32 {
    (canvas.read(cx).zoom() * 100.0) as f32
}

fn title(text: impl Into<SharedString>) -> Div {
    div()
        .text_sm()
        .font_weight(FontWeight::SEMIBOLD)
        .child(text.into())
}

fn note(text: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .mt(px(2.))
        .text_xs()
        .text_color(palette(cx).subtle)
        .child(text.into())
}

pub fn draw(canvas: Option<Entity<Canvas>>, cx: &App) -> impl IntoElement + use<> {
    let muted = cx.theme().muted_foreground;
    let button = Button::new("view")
        .ghost()
        .h(px(30.))
        .px_2()
        .accessibility_label(tr!("view"))
        .child(
            div()
                .flex()
                .items_center()
                .gap_1()
                .text_sm()
                .text_color(muted)
                .child(tr!("view"))
                .child(Icon::new(IconName::ChevronDown).size(px(14.))),
        );
    Popover::new("view-menu")
        .anchor(Anchor::TopRight)
        .offset(px(4.))
        .appearance(false)
        .trigger(button)
        .content(move |_, window, cx| {
            let zoom = canvas.clone().map(|canvas| {
                let key = ("zoom", canvas.entity_id());
                window.use_keyed_state(key, cx, |window, cx| Zoom::new(canvas, window, cx))
            });
            draw_panel(zoom, cx)
        })
}

fn draw_panel(zoom: Option<Entity<Zoom>>, cx: &App) -> Div {
    let key = if cfg!(target_os = "macos") {
        "Cmd+Shift+D"
    } else {
        "Ctrl+Shift+D"
    };
    let hint = tr!("view-theme-hint", key = key);
    let line = cx.theme().border;
    toolbar::popover(false, cx)
        .w(px(256.))
        .p_4()
        .children(zoom.map(|zoom| {
            let rule = div().mt_4().mb_3().h(px(1.)).bg(line);
            div().child(zoom).child(rule)
        }))
        .child(title(tr!("view-theme")))
        .child(note(hint, cx))
        .child(
            div()
                .id("themes")
                .role(Role::RadioGroup)
                .aria_label(tr!("view-theme"))
                .mt_3()
                .flex()
                .gap_1()
                .rounded(px(8.))
                .bg(cx.theme().secondary)
                .p_1()
                .children(Choice::ALL.map(|choice| draw_choice(choice, cx))),
        )
        .when(i18n::has_choice(), |panel| {
            let button = Button::new("language").outline().w_full().mt_2();
            panel
                .child(div().mt_4().mb_3().h(px(1.)).bg(line))
                .child(title(tr!("language")))
                .child(i18n::draw_choice(button, false, Anchor::TopLeft, cx))
        })
}

fn draw_choice(choice: Choice, cx: &App) -> impl IntoElement + use<> {
    let is_on = theme::choice(cx) == choice;
    let (theme, focus) = (cx.theme(), palette(cx).focus);
    div()
        .id(choice.key())
        .test_support()
        .role(Role::RadioButton)
        .aria_label(choice.label())
        .aria_toggled(Toggled::from(is_on))
        .tab_index(0)
        .flex_1()
        .py(px(2.))
        .rounded(px(6.))
        .border_2()
        .border_color(transparent_black())
        .focus_visible(move |choice| choice.border_color(focus))
        .cursor_pointer()
        .text_center()
        .text_xs()
        .text_color(theme.muted_foreground)
        .when(is_on, |choice| {
            choice
                .bg(theme.popover)
                .text_color(theme.foreground)
                .shadow_sm()
        })
        .on_click(move |_, _, cx| theme::choose(choice, cx))
        .child(choice.label())
}

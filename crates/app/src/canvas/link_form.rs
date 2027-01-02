use gpui_kit::component::ActiveTheme;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::Canvas;
use super::create::Source;

use crate::i18n::tr;

const WIDTH: Pixels = px(320.);

pub(super) struct LinkForm {
    at: Point<Pixels>,
    field: Entity<InputState>,
    _events: Subscription,
}

impl Canvas {
    pub(super) fn ask_link(
        &mut self,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let field = cx.new(|cx| {
            let field = InputState::new(window, cx).placeholder("https://");
            field.focus(window, cx);
            field
        });
        let events = cx.subscribe_in(&field, window, |this, _, event, window, cx| match event {
            InputEvent::PressEnter { .. } => this.send_link(window, cx),
            InputEvent::Blur => {
                this.link_form = None;
                cx.notify();
            }
            _ => {}
        });
        self.link_form = Some(LinkForm {
            at,
            field,
            _events: events,
        });
        cx.notify();
    }

    fn send_link(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(LinkForm { at, field, .. }) = &self.link_form else {
            return;
        };
        let at = *at;
        match board::web_address(&field.read(cx).value()) {
            Some(url) => self.add_sources(vec![Source::Address(url)], None, at, window, cx),
            None => {
                let problem =
                    "That link isn't valid. Use an address that starts with http:// or https://.";
                self.warn(problem, cx);
            }
        }
    }

    pub(super) fn render_link_form(&self, cx: &App) -> Option<impl IntoElement + use<>> {
        let LinkForm { at, field, .. } = self.link_form.as_ref()?;
        let corner = *at - self.bounds.origin;
        let form = div()
            .id("link-form")
            .absolute()
            .left(corner.x - WIDTH / 2.)
            .top(corner.y - px(40.))
            .w(WIDTH)
            .flex()
            .flex_col()
            .gap(px(8.))
            .p(px(12.))
            .rounded(px(8.))
            .bg(cx.theme().popover)
            .text_color(cx.theme().popover_foreground)
            .shadow_lg()
            .occlude()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                div()
                    .text_size(px(12.))
                    .line_height(px(16.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(cx.theme().muted_foreground)
                    .child(tr!("card-paste-a-link")),
            )
            .child(
                Input::new(field)
                    .id("link-address")
                    .aria_label(tr!("card-link-address")),
            );
        Some(deferred(form))
    }
}

#[cfg(test)]
mod tests {
    use std::prelude::v1::test;

    use super::*;
    use crate::images::Images;
    use crate::saver::Saver;
    use crate::toolbar::Kind;

    #[gpui_kit::test]
    fn the_form_adds_only_web_addresses(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().to_path_buf();
        let (canvas, cx) = cx.add_window_view(|window, cx| {
            let saver = cx.new(|_| Saver::default());
            let images = cx.new(|_| Images::default());
            let cards = Vec::<board::Card>::new();
            Canvas::new(folder.clone(), folder, cards, saver, images, window, cx)
        });
        cx.run_until_parked();
        let ask = |cx: &mut VisualTestContext| {
            cx.update(|window, cx| {
                canvas.update(cx, |canvas, cx| {
                    canvas.create(Kind::Link, canvas.center(), window, cx);
                });
            });
            cx.run_until_parked();
        };
        let is_open = |cx: &mut VisualTestContext| {
            cx.run_until_parked();
            canvas.read_with(cx, |canvas, _| canvas.link_form.is_some())
        };
        ask(cx);
        cx.simulate_input("example.com");
        cx.simulate_keystrokes("enter");
        assert!(is_open(cx));
        assert!(canvas.read_with(cx, |canvas, _| canvas.notice()).is_some());
        cx.simulate_keystrokes("escape");
        assert!(!is_open(cx) && board::read(dir.path()).unwrap().is_empty());

        ask(cx);
        cx.simulate_input("https://example.com/a");
        cx.simulate_keystrokes("enter");
        assert!(!is_open(cx));
        assert_eq!(board::read(dir.path()).unwrap()[0].name, "example.com.link");
    }
}

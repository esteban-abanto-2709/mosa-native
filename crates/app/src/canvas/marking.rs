use std::mem;

use gpui_kit::prelude::*;
use gpui_kit::*;

use super::Canvas;
use super::geometry::Area;
use super::mouse::Action;

pub struct Marked(pub Option<Area>);

impl EventEmitter<Marked> for Canvas {}

impl Canvas {
    pub fn start_marking(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.is_marking = false;
        self.finish_editing(window, cx);
        self.focus(window, cx);
        self.is_marking = true;
        cx.notify();
    }

    pub(super) fn stop_marking(&mut self, area: Option<Area>, cx: &mut Context<Self>) {
        if mem::take(&mut self.is_marking) {
            self.drag
                .take_if(|drag| matches!(drag.action, Action::Mark));
            cx.emit(Marked(area));
            cx.notify();
        }
    }

    pub(super) fn render_marking(&self, cx: &Context<Self>) -> Option<impl IntoElement + use<>> {
        if !self.is_marking {
            return None;
        }
        let mut cover = div()
            .id("marking")
            .absolute()
            .size_full()
            .cursor(CursorStyle::Crosshair)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event, _, cx| {
                    cx.stop_propagation();
                    this.start_drag(event, Action::Mark);
                }),
            )
            .on_mouse_down(MouseButton::Middle, cx.listener(Self::press_pan))
            .on_mouse_down(MouseButton::Right, cx.listener(Self::press_pan));
        cover.interactivity().block_mouse_except_scroll();
        Some(cover)
    }
}

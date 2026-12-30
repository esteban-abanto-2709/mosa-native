use board::search::Place;
use gpui_kit::*;

use super::{CLICK_DISTANCE, Canvas};

pub(super) struct Pan {
    button: MouseButton,
    pressed_at: Point<Pixels>,
    cursor: Point<Pixels>,
    is_moving: bool,
    place: Option<Place>,
}

impl Canvas {
    pub(super) fn press_pan(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        cx.stop_propagation();
        window.prevent_default();
        if self.drag.is_some() {
            return;
        }
        self.pan = Some(Pan {
            button: event.button,
            pressed_at: event.position,
            cursor: event.position,
            is_moving: false,
            place: None,
        });
    }

    pub(super) fn press_place(
        &mut self,
        place: Place,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.press_pan(event, window, cx);
        if let Some(pan) = &mut self.pan {
            pan.place = Some(place);
        }
    }

    pub(super) fn pan_to(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) -> bool {
        let Some(pan) = &self.pan else {
            return false;
        };
        if event.pressed_button != Some(pan.button) {
            self.pan = None;
            cx.notify();
            return false;
        }
        self.pull_board(event.position, cx);
        true
    }

    fn pull_board(&mut self, to: Point<Pixels>, cx: &mut Context<Self>) {
        let Some(pan) = &mut self.pan else {
            return;
        };
        pan.is_moving |= (to - pan.pressed_at).magnitude() > CLICK_DISTANCE;
        if pan.is_moving && pan.cursor != to {
            let by = to - pan.cursor;
            pan.cursor = to;
            self.view.pan(by.x.into(), by.y.into());
            cx.notify();
        }
    }

    pub(super) fn release_pan(
        &mut self,
        event: &MouseUpEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.pan.as_ref().map(|pan| pan.button) != Some(event.button) {
            return;
        }
        self.pull_board(event.position, cx);
        let Some(pan) = self.pan.take() else {
            return;
        };
        cx.notify();
        if let Some(place) = pan.place.filter(|_| !pan.is_moving) {
            self.open_menu(place, event.position, window, cx);
        }
    }

    pub(super) fn is_panning(&self) -> bool {
        self.pan.as_ref().is_some_and(|pan| pan.is_moving)
    }
}

pub(super) fn keep_presses<E: InteractiveElement>(field: E) -> E {
    field
        .on_mouse_down(MouseButton::Middle, |_, _, cx| cx.stop_propagation())
        .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
}

use gpui_kit::prelude::*;
use gpui_kit::*;

use super::Canvas;
use super::history::Way;

const NUDGE: f64 = 5.0;
const BIG_NUDGE: f64 = 20.0;

impl Canvas {
    pub(super) fn press_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Keystroke { modifiers, key, .. } = &event.keystroke;
        if self.is_occupied() || self.menu.is_some() {
            return;
        }
        if self.is_marking {
            if key == "escape" {
                self.stop_marking(None, cx);
            }
            return;
        }
        let secondary = Modifiers::secondary_key(cx);
        let shifted = Modifiers {
            shift: true,
            ..secondary
        };
        match key.as_str() {
            "a" if *modifiers == secondary => {
                let shown = self.cards.iter().filter(|card| !card.is_hidden());
                self.selected = shown.map(|card| card.name.clone()).collect();
                let columns = self.columns.iter();
                self.selected_columns = columns.map(|column| column.id.clone()).collect();
                self.selected_lines = self.shown_lines().map(|line| line.id.clone()).collect();
                cx.notify();
            }
            "c" if *modifiers == secondary => self.copy(false, window, cx),
            "x" if *modifiers == secondary => self.copy(true, window, cx),
            "d" if *modifiers == secondary => self.duplicate(window, cx),
            "v" if *modifiers == secondary => self.paste(window, cx),
            "z" if *modifiers == secondary => self.travel(Way::Undo, window, cx),
            "z" if *modifiers == shifted => self.travel(Way::Redo, window, cx),
            "y" if *modifiers == secondary => self.travel(Way::Redo, window, cx),
            "0" if *modifiers == secondary => self.zoom_to(1.0, cx),
            "1" if *modifiers == Modifiers::shift() => self.scale_to_fit(cx),
            "!" if !modifiers.modified() => self.scale_to_fit(cx),
            _ => {}
        }
        let is_shifted = *modifiers == Modifiers::shift();
        if modifiers.modified() && !is_shifted {
            return;
        }
        let step = if is_shifted { BIG_NUDGE } else { NUDGE };
        match key.as_str() {
            "left" => self.nudge(-step, 0.0, window, cx),
            "right" => self.nudge(step, 0.0, window, cx),
            "up" => self.nudge(0.0, -step, window, cx),
            "down" => self.nudge(0.0, step, window, cx),
            _ if is_shifted => {}
            "delete" | "backspace" => self.trash_selected(window, cx),
            "escape" => {
                let is_idle = self.has_only_lines() && self.selected_lines.is_empty();
                self.tray.is_open &= !is_idle || self.drag.is_some();
                self.drop_drag(window, cx);
                self.showing_copies = None;
                self.clear_selection();
                self.cancel_cut(cx);
                cx.notify();
            }
            _ => {}
        }
    }

    fn nudge(&mut self, dx: f64, dy: f64, window: &mut Window, cx: &mut Context<Self>) {
        if self.drag.is_some() {
            return;
        }
        let grabbed = self.grabbed();
        self.move_all(&grabbed, dx, dy);
        self.save_all(grabbed, window, cx);
        cx.notify();
    }

    pub(super) fn escape(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.naming.take().is_some() {
            self.unnamed = None;
        }
        self.titling = None;
        self.stop_editing(window, cx);
        self.focus(window, cx);
    }
}

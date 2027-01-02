use std::mem;
use std::ops::Range;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use gpui_kit::base::input::{Copy, Cut, Escape, Paste, SelectAll};
use gpui_kit::component::ActiveTheme;
use gpui_kit::component::scroll::ScrollableElement;
use gpui_kit::prelude::*;
use gpui_kit::*;
use note::{Block, Char, Edit, Format, Kind, Link, List, Pos, Strip};

use super::{Marks, Page, PageView, Print};
use crate::saver::{File, Saver};
use crate::toolbar::format_bar::{TextEdit, TextTools};

const PAUSE: Duration = Duration::from_millis(500);
const BLINK: Duration = Duration::from_millis(500);
const SCROLL_MARGIN: Pixels = px(8.);
const CONTEXT: &str = "Note";
const DOCUMENT_WIDTH: Pixels = px(685.);
const DOCUMENT_TOP: Pixels = px(36.);
const DOCUMENT_BOTTOM: Pixels = px(80.);

pub struct Follow(pub String);

actions!(
    note,
    [NextCell, PreviousCell, Bullets, Numbers, Tasks, PastePlain]
);

#[cfg(target_os = "macos")]
macro_rules! with {
    ($key:literal) => {
        concat!("cmd-", $key)
    };
}

#[cfg(not(target_os = "macos"))]
macro_rules! with {
    ($key:literal) => {
        concat!("ctrl-", $key)
    };
}

pub fn init(cx: &mut App) {
    let here = Some(CONTEXT);
    cx.bind_keys([
        KeyBinding::new("tab", NextCell, here),
        KeyBinding::new("shift-tab", PreviousCell, here),
        KeyBinding::new("escape", Escape, here),
        KeyBinding::new(with!("c"), Copy, here),
        KeyBinding::new(with!("x"), Cut, here),
        KeyBinding::new(with!("v"), Paste, here),
        KeyBinding::new(with!("shift-v"), PastePlain, here),
        KeyBinding::new(with!("a"), SelectAll, here),
        KeyBinding::new(with!("shift-7"), Numbers, here),
        KeyBinding::new(with!("shift-8"), Bullets, here),
        KeyBinding::new(with!("shift-9"), Tasks, here),
    ]);
}

pub struct Editor {
    file: File,
    edit: Edit,
    page: Arc<Page>,
    print: Print,
    focus: FocusHandle,
    scroll: ScrollHandle,
    goal: Option<Pixels>,
    composed: Option<(Pos, Pos)>,
    is_selecting: bool,
    is_lit: bool,
    moves: usize,
    saver: Entity<Saver>,
    pause: Option<Task<()>>,
    blink: Task<()>,
}

impl Editor {
    pub fn new(
        file: File,
        text: &str,
        print: Print,
        saver: Entity<Saver>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        let edit = Edit::new(text.into());
        let page = Arc::new(Page::new("").next(edit.document()));
        let mut this = Self {
            file,
            edit,
            page,
            print,
            focus,
            scroll: ScrollHandle::new(),
            goal: None,
            composed: None,
            is_selecting: false,
            is_lit: true,
            moves: 0,
            saver,
            pause: None,
            blink: Task::ready(()),
        };
        this.light(cx);
        this
    }

    pub fn page(&self) -> &Page {
        &self.page
    }

    pub fn text(&self) -> &str {
        self.edit.document().source()
    }

    pub fn moves(&self) -> usize {
        self.moves
    }

    pub fn caret(&self) -> Option<Bounds<Pixels>> {
        self.page.caret(self.edit.head())
    }

    pub fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.pause = None;
        let text = self.text().to_string();
        self.saver.update(cx, |saver, cx| {
            saver.save_text(&self.file, text, window, cx);
        });
    }

    pub fn select_all(&mut self, cx: &mut Context<Self>) {
        self.edit.select_all();
        self.moved(cx);
    }

    pub fn file_moved(&mut self, before: &Path, after: &Path) {
        self.file.follow(before, after);
    }

    pub fn reload(&mut self, text: &str, cx: &mut Context<Self>) {
        let (anchor, head) = (self.edit.anchor(), self.edit.head());
        self.edit = Edit::new(text.into());
        let strips = self.edit.document().strips();
        let near = |pos: Pos| {
            let strip = pos.strip.min(strips.len().saturating_sub(1));
            let end = strips.get(strip).map_or(0, |strip| strip.chars.len());
            Pos::new(strip, pos.at.min(end))
        };
        let (anchor, head) = (near(anchor), near(head));
        self.edit.move_to(anchor, false);
        self.edit.move_to(head, true);
        self.page = Arc::new(self.page.next(self.edit.document()));
        self.composed = None;
        self.goal = None;
        self.pause = None;
        cx.notify();
    }

    pub fn go_to(&mut self, at: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        self.page.refresh(self.print, window, cx);
        self.edit.move_to(self.page.hit(at), false);
        self.moved(cx);
    }

    fn light(&mut self, cx: &mut Context<Self>) {
        self.is_lit = true;
        self.blink = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(BLINK).await;
                let blinked = this.update(cx, |this, cx| {
                    this.is_lit = !this.is_lit;
                    cx.notify();
                });
                if blinked.is_err() {
                    return;
                }
            }
        });
    }

    fn moved(&mut self, cx: &mut Context<Self>) {
        self.moves += 1;
        self.goal = None;
        self.light(cx);
        cx.notify();
    }

    pub fn change(
        &mut self,
        change: impl FnOnce(&mut Edit),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let before = self.edit.document().clone();
        self.composed = None;
        change(&mut self.edit);
        self.moved(cx);
        window.notify_text_input_changed(&self.focus);
        if Arc::ptr_eq(&before, self.edit.document()) {
            return;
        }
        self.page = Arc::new(self.page.next(self.edit.document()));
        if before.source() == self.text() {
            return;
        }
        self.pause = Some(cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(PAUSE).await;
            let _ = this.update_in(cx, |this, window, cx| this.save(window, cx));
        }));
    }

    pub fn focus(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.focus.focus(window, cx);
    }

    pub fn tools(&self) -> TextTools {
        let edit = &self.edit;
        let strip = &edit.document().strips()[edit.selection().0.strip];
        let look = edit.look();
        let lists = [List::Bullet, List::Number, List::Task];
        TextTools {
            block: Block::of(strip),
            list: lists.into_iter().find(|list| list.is_on(strip)),
            is_bold: edit.is_on(Format::Bold),
            is_italic: edit.is_on(Format::Italic),
            is_strike: edit.is_on(Format::Strike),
            is_code: edit.is_on(Format::Code),
            color: look.color,
            highlight: look.highlight,
            is_in_table: strip.cell().is_some(),
            takes_rule: edit.can_insert_rule(),
            link: edit.link().map(|link| link.url().into()),
        }
    }

    pub fn apply(&mut self, edit: TextEdit, window: &mut Window, cx: &mut Context<Self>) {
        let change = |it: &mut Edit| match edit {
            TextEdit::Color(None) => it.clear_color(),
            TextEdit::Color(Some(color)) if it.is_on(Format::Color(color)) => {}
            TextEdit::Color(Some(color)) => it.toggle(Format::Color(color)),
            TextEdit::Format(format) => it.toggle(format),
            TextEdit::List(list) => it.toggle_list(list),
            TextEdit::Block(block) => it.set_block(block),
            TextEdit::Rule => it.insert_rule(),
            TextEdit::AddRow => it.add_row(),
            TextEdit::AddColumn => it.add_column(),
            TextEdit::DeleteRow => it.delete_row(),
            TextEdit::DeleteColumn => it.delete_column(),
        };
        self.change(change, window, cx);
    }

    pub fn set_link(&mut self, typed: &str, window: &mut Window, cx: &mut Context<Self>) {
        let typed = typed.trim();
        let old = self.edit.link();
        if old.as_ref().is_some_and(|old| old.url() == typed) {
            return;
        }
        let link = (!typed.is_empty()).then(|| Link::new(&full_address(typed)));
        let change = |edit: &mut Edit| match link {
            Some(link) if old.is_none() => edit.insert_link(typed, link),
            link => edit.set_link(link),
        };
        self.change(change, window, cx);
    }

    pub fn link_board(
        &mut self,
        name: &str,
        url: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let link = Link::new(url);
        self.change(|edit| edit.insert_link(name, link), window, cx);
    }

    fn reveal(&mut self) {
        let Some(caret) = self.caret() else { return };
        let seen = self.scroll.bounds();
        let over = (caret.bottom() + SCROLL_MARGIN - seen.bottom()).max(px(0.));
        let under = (seen.top() + SCROLL_MARGIN - caret.top()).max(px(0.));
        let offset = self.scroll.offset();
        let y = (offset.y - over + under).min(px(0.));
        self.scroll.set_offset(point(offset.x, y));
    }

    fn roll(&mut self, event: &ScrollEvent, window: &mut Window, cx: &mut Context<Self>) {
        let most = self.scroll.max_offset().y;
        if event.modifiers.control || most <= px(0.) {
            return;
        }
        let offset = self.scroll.offset();
        let y = offset.y + event.delta.pixel_delta(window.line_height()).y;
        self.scroll
            .set_offset(point(offset.x, y.clamp(-most, px(0.))));
        cx.stop_propagation();
        cx.notify();
    }

    pub fn show_caret(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.page.refresh(self.print, window, cx);
        self.reveal();
        cx.notify();
    }

    fn walk(&mut self, to: Pos, keeps_anchor: bool, cx: &mut Context<Self>) {
        self.composed = None;
        self.edit.move_to(to, keeps_anchor);
        self.moved(cx);
    }

    fn up_or_down(
        &mut self,
        is_down: bool,
        keeps_anchor: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let head = self.edit.head();
        let found = self.page.row_above_or_below(head, self.goal, is_down);
        let Some((to, goal)) = found else { return };
        if to.is_none() && is_down && !keeps_anchor {
            let mut has_left = false;
            self.change(|edit| has_left = edit.leave_end(), window, cx);
            if has_left {
                return;
            }
        }
        let edge = if is_down {
            self.edit.end()
        } else {
            Pos::default()
        };
        self.walk(to.unwrap_or(edge), keeps_anchor, cx);
        self.goal = Some(goal);
    }

    fn press_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Keystroke {
            key,
            modifiers,
            key_char,
        } = &event.keystroke;
        let (shift, secondary) = (modifiers.shift, modifiers.secondary(cx));
        let by_word = if cfg!(target_os = "macos") {
            modifiers.alt
        } else {
            secondary
        };
        self.page.refresh(self.print, window, cx);
        let (from, to) = self.edit.selection();
        let head = self.edit.head();
        match key.as_str() {
            "left" | "right" => {
                let is_back = key == "left";
                let to = match (shift || self.edit.is_empty(), is_back) {
                    (true, _) => self.edit.step(head, is_back, by_word),
                    (false, true) => from,
                    (false, false) => to,
                };
                self.walk(to, shift, cx);
            }
            "up" | "down" => self.up_or_down(key == "down", shift, window, cx),
            "home" if secondary => self.walk(Pos::default(), shift, cx),
            "end" if secondary => self.walk(self.edit.end(), shift, cx),
            "home" | "end" => {
                let to = self.page.row_edge(head, key == "end");
                self.walk(to.unwrap_or(head), shift, cx);
            }
            "backspace" => self.change(|edit| edit.delete(true, by_word), window, cx),
            "delete" => self.change(|edit| edit.delete(false, by_word), window, cx),
            "enter" if shift => self.change(Edit::soft_break, window, cx),
            "enter" => self.change(Edit::enter, window, cx),
            key if secondary && modifiers.alt && key_char.is_none() => {
                let block = match key {
                    "0" => Block::Normal,
                    "1" => Block::Heading(1),
                    "2" => Block::Heading(2),
                    "c" => Block::Code,
                    "n" => Block::Callout,
                    _ => return,
                };
                self.change(|edit| edit.set_block(block), window, cx);
            }
            key if secondary && !modifiers.alt => {
                let change: fn(&mut Edit) = match (key, shift) {
                    ("b", false) => |edit| edit.toggle(Format::Bold),
                    ("i", false) => |edit| edit.toggle(Format::Italic),
                    ("e", false) => |edit| edit.toggle(Format::Code),
                    ("s", true) => |edit| edit.toggle(Format::Strike),
                    ("b", true) => |edit| edit.set_block(Block::Quote),
                    ("z", false) => Edit::undo,
                    ("z", true) | ("y", false) => Edit::redo,
                    _ => return,
                };
                self.change(change, window, cx);
            }
            _ => return,
        }
        cx.stop_propagation();
    }

    fn tab(&mut self, is_back: bool, window: &mut Window, cx: &mut Context<Self>) {
        let change = move |edit: &mut Edit| {
            let strip = &edit.document().strips()[edit.head().strip];
            match (strip.cell().is_some(), is_back) {
                (true, true) => edit.previous_cell(),
                (true, false) => edit.next_cell(),
                (false, true) => drop(edit.outdent()),
                (false, false) => drop(edit.indent()),
            }
        };
        self.change(change, window, cx);
    }

    fn copy(&self, cx: &mut Context<Self>) {
        if !self.edit.is_empty() {
            cx.write_to_clipboard(ClipboardItem::new_string(self.edit.copy()));
        }
    }

    fn paste(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let document = self.edit.document().clone();
        let strip = &document.strips()[self.edit.selection().0.strip];
        let is_cell = strip.cell().is_some();
        let takes_formats = is_cell || strip.kind == Kind::Text;
        let written = takes_formats
            .then(copied_formats)
            .flatten()
            .filter(|written| !is_cell || !written.contains(['\n', '|']));
        match written {
            Some(written) => self.change(|edit| edit.paste(&written), window, cx),
            None => self.paste_plain(window, cx),
        }
    }

    fn paste_plain(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = cx.read_from_clipboard().and_then(|item| item.text());
        if let Some(text) = text {
            self.change(|edit| edit.insert(&text), window, cx);
        }
    }

    fn press(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        self.focus.focus(window, cx);
        self.page.refresh(self.print, window, cx);
        if let Some(strip) = self.page.task_strip_at(event.position) {
            self.change(|edit| edit.check(strip), window, cx);
            return;
        }
        let pos = self.page.hit(event.position);
        let (from, to) = match event.click_count {
            1 => (pos, pos),
            2 => self.edit.word_at(pos),
            _ => (Pos::new(pos.strip, 0), self.edit.end_of(pos.strip)),
        };
        self.is_selecting = event.click_count == 1;
        self.walk(from, event.modifiers.shift && self.is_selecting, cx);
        if from != to {
            self.walk(to, true, cx);
        }
    }

    fn drag(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        if !self.is_selecting || event.pressed_button != Some(MouseButton::Left) {
            return;
        }
        let to = self.page.hit(event.position);
        if to != self.edit.head() {
            self.walk(to, true, cx);
        }
    }

    pub fn draw(this: &Entity<Self>, height: Option<f64>, zoom: f64, cx: &App) -> AnyElement {
        let wheel = this.clone();
        Self::draw_field(this, cx)
            .when_some(height, |field, height| {
                field
                    .h(px((height * zoom) as f32))
                    .overflow_hidden()
                    .track_scroll(&this.read(cx).scroll)
                    .on_scroll(move |event, window, cx| {
                        wheel.update(cx, |this, cx| this.roll(event, window, cx));
                    })
            })
            .child(Self::field(this, zoom, cx))
            .into_any_element()
    }

    pub fn draw_sheet(this: &Entity<Self>, cx: &App) -> AnyElement {
        let scroll = &this.read(cx).scroll;
        let text = div()
            .max_w(DOCUMENT_WIDTH)
            .pt(DOCUMENT_TOP)
            .pb(DOCUMENT_BOTTOM)
            .child(Self::field(this, 1.0, cx));
        div()
            .relative()
            .size_full()
            .child(
                Self::draw_field(this, cx)
                    .size_full()
                    .overflow_y_scroll()
                    .track_scroll(scroll)
                    .pr(px(16.))
                    .child(text)
                    .test_support(),
            )
            .vertical_scrollbar(scroll)
            .into_any_element()
    }

    fn field(this: &Entity<Self>, zoom: f64, cx: &App) -> Field {
        let editor = this.read(cx);
        let view = PageView::new(&editor.page, editor.print, zoom);
        Field {
            view: if editor.print.is_document {
                view
            } else {
                view.for_editing()
            },
            editor: this.clone(),
        }
    }

    fn draw_field(this: &Entity<Self>, cx: &App) -> Stateful<Div> {
        let editor = this.read(cx);
        let on = |act: fn(&mut Self, &mut Window, &mut Context<Self>)| {
            let this = this.clone();
            move |window: &mut Window, cx: &mut App| {
                this.update(cx, |this, cx| act(this, window, cx));
            }
        };
        let next = on(|this, window, cx| this.tab(false, window, cx));
        let previous = on(|this, window, cx| this.tab(true, window, cx));
        let copy = on(|this, _, cx| this.copy(cx));
        let cut = on(|this, window, cx| {
            this.copy(cx);
            this.change(Edit::delete_selection, window, cx);
        });
        let paste = on(Self::paste);
        let paste_plain = on(Self::paste_plain);
        let select_all = on(|this, _, cx| this.select_all(cx));
        let list = |list: List| {
            let this = this.clone();
            move |window: &mut Window, cx: &mut App| {
                this.update(cx, |this, cx| {
                    this.change(|edit| edit.toggle_list(list), window, cx);
                });
            }
        };
        let (bullets, numbers, tasks) = (list(List::Bullet), list(List::Number), list(List::Task));
        let (keys, mouse) = (this.clone(), this.clone());
        div()
            .id("note")
            .key_context(CONTEXT)
            .track_focus(&editor.focus)
            .cursor_text()
            .on_action(move |_: &NextCell, window, cx| next(window, cx))
            .on_action(move |_: &PreviousCell, window, cx| previous(window, cx))
            .on_action(move |_: &Copy, window, cx| copy(window, cx))
            .on_action(move |_: &Cut, window, cx| cut(window, cx))
            .on_action(move |_: &Paste, window, cx| paste(window, cx))
            .on_action(move |_: &PastePlain, window, cx| paste_plain(window, cx))
            .on_action(move |_: &SelectAll, window, cx| select_all(window, cx))
            .on_action(move |_: &Bullets, window, cx| bullets(window, cx))
            .on_action(move |_: &Numbers, window, cx| numbers(window, cx))
            .on_action(move |_: &Tasks, window, cx| tasks(window, cx))
            .on_key_down(move |event, window, cx| {
                keys.update(cx, |this, cx| this.press_key(event, window, cx));
            })
            .on_mouse_down(MouseButton::Left, move |event, window, cx| {
                cx.stop_propagation();
                window.prevent_default();
                mouse.update(cx, |this, cx| this.press(event, window, cx));
            })
    }

    fn release(&mut self, at: Point<Pixels>, cx: &mut Context<Self>) {
        let is_click = mem::take(&mut self.is_selecting) && self.edit.is_empty();
        if is_click
            && self.print.is_document
            && let Some(link) = self.page.link_at(at)
        {
            cx.emit(Follow(link.url().into()));
        }
    }

    fn marks(&self, window: &Window, cx: &App) -> Marks {
        let (from, to) = self.edit.selection();
        let is_shown = self.is_lit && from == to && self.focus.is_focused(window);
        Marks {
            from,
            to,
            caret: is_shown.then_some(self.edit.head()),
            composed: self.composed,
            selection: self.print.paper.is_none().then(|| cx.theme().selection),
        }
    }

    fn unit_of(&self, pos: Pos) -> usize {
        let strips = self.edit.document().strips();
        let before = strips[..pos.strip].iter();
        let before: usize = before.map(|strip| units(&strip.chars) + 1).sum();
        before + units(&strips[pos.strip].chars[..pos.at])
    }

    fn pos_of(&self, mut unit: usize) -> Pos {
        for (index, strip) in self.edit.document().strips().iter().enumerate() {
            let whole = units(&strip.chars);
            if unit > whole {
                unit -= whole + 1;
                continue;
            }
            let mut seen = 0;
            let at = strip.chars.iter().position(|char| {
                seen += char.shown.len_utf16();
                seen > unit
            });
            return Pos::new(index, at.unwrap_or(strip.chars.len()));
        }
        self.edit.end()
    }

    fn aim(&mut self, range: Option<Range<usize>>) {
        let range = range.map(|range| (self.pos_of(range.start), self.pos_of(range.end)));
        if let Some((from, to)) = range.or(self.composed.take()) {
            self.edit.move_to(from, false);
            self.edit.move_to(to, true);
        }
    }
}

pub fn copied_note(text: &str) -> Option<String> {
    if text.trim().is_empty() {
        return None;
    }
    let mut edit = Edit::new(String::new());
    match copied_formats() {
        Some(written) => edit.paste(&written),
        None => edit.insert(text),
    }
    Some(edit.document().source().to_string())
}

fn copied_formats() -> Option<String> {
    copied_html().and_then(|html| note::from_html(&html))
}

#[cfg(not(test))]
fn copied_html() -> Option<String> {
    arboard::Clipboard::new().ok()?.get().html().ok()
}

#[cfg(test)]
thread_local! {
    pub static COPIED: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
}

#[cfg(test)]
fn copied_html() -> Option<String> {
    COPIED.with_borrow(Clone::clone)
}

fn full_address(typed: &str) -> String {
    let scheme = typed.split_once(':').map_or("", |(scheme, _)| scheme);
    let mut letters = scheme.chars();
    let has_scheme = letters
        .next()
        .is_some_and(|first| first.is_ascii_alphabetic())
        && letters.all(|letter| letter.is_ascii_alphanumeric() || "_+.-".contains(letter));
    let is_relative = [".", ".."].contains(&typed.split('/').next().unwrap_or_default());
    if has_scheme || is_relative {
        typed.into()
    } else {
        format!("https://{typed}")
    }
}

fn units(chars: &[Char]) -> usize {
    chars.iter().map(|char| char.shown.len_utf16()).sum()
}

impl EventEmitter<Follow> for Editor {}

impl EntityInputHandler for Editor {
    fn text_for_range(
        &mut self,
        range: Range<usize>,
        actual: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        let strips = self.edit.document().strips().iter();
        let text: Vec<String> = strips.map(Strip::text).collect();
        let units: Vec<u16> = text.join("\n").encode_utf16().collect();
        let end = range.end.min(units.len());
        let range = range.start.min(end)..end;
        actual.replace(range.clone());
        Some(String::from_utf16_lossy(&units[range]))
    }

    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        let (from, to) = self.edit.selection();
        Some(UTF16Selection {
            range: self.unit_of(from)..self.unit_of(to),
            reversed: self.edit.head() < self.edit.anchor(),
        })
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        let (from, to) = self.composed?;
        Some(self.unit_of(from)..self.unit_of(to))
    }

    fn unmark_text(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.composed = None;
        cx.notify();
    }

    fn replace_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.aim(range);
        match text {
            "\n" | "\r" | "\r\n" => self.change(Edit::enter, window, cx),
            _ => self.change(|edit| edit.insert(text), window, cx),
        }
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        _: Option<Range<usize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.aim(range);
        self.change(|edit| edit.insert(text), window, cx);
        let head = self.edit.head();
        let from = Pos::new(head.strip, head.at.saturating_sub(text.chars().count()));
        self.composed = (!text.is_empty()).then_some((from, head));
    }

    fn bounds_for_range(
        &mut self,
        range: Range<usize>,
        _: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        self.page.refresh(self.print, window, cx);
        self.page.caret(self.pos_of(range.start))
    }

    fn character_index_for_point(
        &mut self,
        at: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        Some(self.unit_of(self.page.hit(at)))
    }
}

struct Field {
    view: PageView,
    editor: Entity<Editor>,
}

impl Element for Field {
    type RequestLayoutState = <PageView as Element>::RequestLayoutState;
    type PrepaintState = <PageView as Element>::PrepaintState;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        id: Option<&GlobalElementId>,
        inspector: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        self.view.request_layout(id, inspector, window, cx)
    }

    fn prepaint(
        &mut self,
        id: Option<&GlobalElementId>,
        inspector: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        state: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        self.view.prepaint(id, inspector, bounds, state, window, cx)
    }

    fn paint(
        &mut self,
        id: Option<&GlobalElementId>,
        inspector: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        state: &mut Self::RequestLayoutState,
        boxes: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        let editor = self.editor.read(cx);
        self.view.mark(editor.marks(window, cx));
        let focus = editor.focus.clone();
        let input = ElementInputHandler::new(bounds, self.editor.clone());
        window.handle_input(&focus, input, cx);
        let (dragged, released) = (self.editor.clone(), self.editor.clone());
        window.on_mouse_event(move |event: &MouseMoveEvent, _, _, cx| {
            dragged.update(cx, |editor, cx| editor.drag(event, cx));
        });
        window.on_mouse_event(move |event: &MouseUpEvent, _, _, cx| {
            released.update(cx, |editor, cx| editor.release(event.position, cx));
        });
        self.view
            .paint(id, inspector, bounds, state, boxes, window, cx);
    }
}

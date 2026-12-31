use std::ops::Range;
use std::sync::Arc;

use unicode_segmentation::UnicodeSegmentation;

use crate::document::{Document, Kind, Marker, Strip};
use crate::look::{Char, Link, Look, reads_the_same};
use crate::read::blank;
use crate::write::compose;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Pos {
    pub strip: usize,
    pub at: usize,
}

impl Pos {
    pub fn new(strip: usize, at: usize) -> Self {
        Self { strip, at }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Format {
    Bold,
    Italic,
    Strike,
    Code,
    Color(u32),
    Highlight(u32),
}

impl Format {
    fn is_on(self, look: &Look) -> bool {
        match self {
            Self::Bold => look.bold,
            Self::Italic => look.italic,
            Self::Strike => look.strike,
            Self::Code => look.code,
            Self::Color(color) => look.color == Some(color),
            Self::Highlight(color) => look.highlight == Some(color),
        }
    }

    fn set(self, look: &mut Look, is_on: bool) {
        if look.code && self != Self::Code {
            return;
        }
        match self {
            Self::Bold => look.bold = is_on,
            Self::Italic => look.italic = is_on,
            Self::Strike => look.strike = is_on,
            Self::Code => {
                *look = Look {
                    code: is_on,
                    ..Look::default()
                }
            }
            Self::Color(color) => {
                look.color = is_on.then_some(color);
                look.highlight = None;
            }
            Self::Highlight(color) => {
                look.highlight = is_on.then_some(color);
                look.color = None;
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Did {
    Typed { space: bool },
    Other,
}

struct Moment {
    source: String,
    anchor: Pos,
    head: Pos,
}

pub struct Edit {
    pub(crate) document: Arc<Document>,
    pub(crate) anchor: Pos,
    pub(crate) head: Pos,
    typing: Option<Look>,
    undo: Vec<Moment>,
    redo: Vec<Moment>,
    did: Did,
}

pub(crate) type Part = (Range<usize>, String);

pub(crate) fn replaced(source: &str, mut parts: Vec<Part>) -> String {
    parts.sort_by_key(|(at, _)| (at.start, at.end));
    let mut out = String::with_capacity(source.len() + 64);
    let mut from = 0;
    for (at, text) in parts {
        out.push_str(&source[from..at.start]);
        out.push_str(&text);
        from = at.end;
    }
    out.push_str(&source[from..]);
    out
}

fn trailing_spaces(chars: &[Char]) -> usize {
    let spaces = chars.iter().rev().take_while(|char| char.shown == ' ');
    spaces.count()
}

fn escaped(char: &Char) -> Char {
    Char {
        written: Some(format!("\\{}", char.shown).into()),
        ..char.clone()
    }
}

impl Edit {
    pub fn new(source: String) -> Self {
        Self {
            document: Arc::new(Document::new(source)),
            anchor: Pos::default(),
            head: Pos::default(),
            typing: None,
            undo: Vec::new(),
            redo: Vec::new(),
            did: Did::Other,
        }
    }

    pub fn document(&self) -> &Arc<Document> {
        &self.document
    }

    pub fn anchor(&self) -> Pos {
        self.anchor
    }

    pub fn head(&self) -> Pos {
        self.head
    }

    pub fn selection(&self) -> (Pos, Pos) {
        (self.anchor.min(self.head), self.anchor.max(self.head))
    }

    pub fn is_empty(&self) -> bool {
        self.anchor == self.head
    }

    pub fn end(&self) -> Pos {
        self.end_of(self.document.strips.len() - 1)
    }

    pub fn end_of(&self, strip: usize) -> Pos {
        Pos::new(strip, self.document.strips[strip].chars.len())
    }

    pub(crate) fn strip(&self) -> &Strip {
        &self.document.strips[self.head.strip]
    }

    fn clamp(&self, pos: Pos) -> Pos {
        let strip = pos.strip.min(self.document.strips.len() - 1);
        Pos::new(strip, pos.at.min(self.document.strips[strip].chars.len()))
    }

    pub(crate) fn show(&mut self, document: Document) {
        self.document = Arc::new(document);
        self.anchor = self.clamp(self.anchor);
        self.head = self.clamp(self.head);
    }

    pub(crate) fn replace(&mut self, parts: Vec<Part>) {
        self.show(Document::new(replaced(&self.document.source, parts)));
    }

    pub(crate) fn replace_and_go(&mut self, parts: Vec<Part>, caret: usize) {
        self.replace(parts);
        self.go_to_source(caret);
    }

    fn go_to_source(&mut self, at: usize) {
        let (strip, at) = self.document.place_of(at);
        self.go_to(Pos::new(strip, at));
    }

    pub(crate) fn go_to(&mut self, pos: Pos) {
        self.head = self.clamp(pos);
        self.anchor = self.head;
        self.typing = None;
    }

    pub fn move_to(&mut self, to: Pos, keeps_anchor: bool) {
        self.head = self.clamp(to);
        if !keeps_anchor {
            self.anchor = self.head;
        }
        self.typing = None;
        self.did = Did::Other;
    }

    pub fn select_all(&mut self) {
        self.move_to(Pos::default(), false);
        self.move_to(self.end(), true);
    }

    fn moment(&self) -> Moment {
        Moment {
            source: self.document.source.clone(),
            anchor: self.anchor,
            head: self.head,
        }
    }

    pub(crate) fn remember(&mut self) {
        self.remember_as(Did::Other);
    }

    fn remember_as(&mut self, did: Did) {
        let goes_on = match (self.did, did) {
            (Did::Typed { space: before }, Did::Typed { space }) => before || !space,
            _ => false,
        };
        if !goes_on {
            self.undo.push(self.moment());
        }
        self.redo.clear();
        self.did = did;
    }

    fn restore(&mut self, moment: Moment) -> Moment {
        let now = self.moment();
        self.document = Arc::new(Document::new(moment.source));
        self.anchor = self.clamp(moment.anchor);
        self.head = self.clamp(moment.head);
        self.typing = None;
        self.did = Did::Other;
        now
    }

    pub fn undo(&mut self) {
        if let Some(moment) = self.undo.pop() {
            let now = self.restore(moment);
            self.redo.push(now);
        }
    }

    pub fn redo(&mut self) {
        if let Some(moment) = self.redo.pop() {
            let now = self.restore(moment);
            self.undo.push(now);
        }
    }

    pub fn step(&self, from: Pos, back: bool, by_word: bool) -> Pos {
        let strip = &self.document.strips[from.strip];
        if back && from.at == 0 {
            let before = from.strip.checked_sub(1);
            return before.map_or(from, |strip| self.end_of(strip));
        }
        if !back && from.at == strip.chars.len() {
            let has_more = from.strip + 1 < self.document.strips.len();
            return if has_more {
                Pos::new(from.strip + 1, 0)
            } else {
                from
            };
        }
        let text = strip.text();
        let mut stops = vec![0];
        let mut count = 0;
        if by_word {
            for piece in text.split_word_bounds() {
                let start = count;
                count += piece.chars().count();
                if !piece.trim().is_empty() {
                    stops.push(if back { start } else { count });
                }
            }
            stops.push(count);
        } else {
            for piece in text.graphemes(true) {
                count += piece.chars().count();
                stops.push(count);
            }
        }
        let at = if back {
            stops.iter().rev().find(|stop| **stop < from.at)
        } else {
            stops.iter().find(|stop| **stop > from.at)
        };
        Pos::new(from.strip, at.copied().unwrap_or(from.at))
    }

    pub fn word_at(&self, pos: Pos) -> (Pos, Pos) {
        let mut start = 0;
        let len = self.document.strips[pos.strip].chars.len();
        for piece in self.document.strips[pos.strip].text().split_word_bounds() {
            let end = start + piece.chars().count();
            if pos.at < end || end == len {
                return (Pos::new(pos.strip, start), Pos::new(pos.strip, end));
            }
            start = end;
        }
        (pos, pos)
    }

    pub fn look(&self) -> Look {
        if let Some(look) = &self.typing {
            return look.clone();
        }
        let (from, _) = self.selection();
        let chars = &self.document.strips[from.strip].chars;
        let after = chars.get(from.at).map(|char| char.look.clone());
        if !self.is_empty() {
            return after.unwrap_or_default();
        }
        let before = from.at.checked_sub(1).map(|at| chars[at].look.clone());
        let is_first = before.is_none();
        let link = after.as_ref().and_then(|look| look.link.clone());
        let mut look = before.or(after).unwrap_or_default();
        if is_first || look.link != link {
            look.link = None;
        }
        look.without_bare_link()
    }

    pub(crate) fn rewrite(&mut self, wanted: Vec<(usize, Vec<Char>)>) {
        let mut all = wanted;
        for index in 0..all.len() {
            for other in self.document.joined(all[index].0) {
                if !all.iter().any(|(strip, _)| *strip == other) {
                    all.push((other, self.document.strips[other].chars.clone()));
                }
            }
        }
        let parts = all.iter().map(|(strip, chars)| {
            let content = self.document.strips[*strip].content.clone();
            (content, compose(chars))
        });
        let source = replaced(&self.document.source, parts.collect());
        let mut document = Document::new(source);
        for (strip, chars) in &all {
            document.keep_spaces(*strip, trailing_spaces(chars));
        }
        self.show(document);
    }

    pub(crate) fn rewrite_around(&self, strips: Range<usize>, skip: Range<usize>) -> Vec<Part> {
        let first = self.document.joined(strips.start).start;
        let last = self.document.joined(strips.end - 1).end;
        let others = (first..last).filter(|strip| !skip.contains(strip));
        others
            .map(|strip| &self.document.strips[strip])
            .map(|strip| (strip.content.clone(), compose(&strip.chars)))
            .collect()
    }

    pub fn paste(&mut self, written: &str) {
        let pasted = Document::new(written.to_string());
        let strip = self.strip();
        let is_fresh = strip.chars.is_empty() && strip.is_plain() && strip.item.is_none();
        match &pasted.strips[..] {
            [only] if only.kind == Kind::Text && !is_fresh => self.insert(&compose(&only.chars)),
            _ => self.insert(written),
        }
    }

    pub fn insert(&mut self, text: &str) {
        let text = text.replace("\r\n", "\n").replace('\r', "\n");
        if text.is_empty() {
            self.delete_selection();
            return;
        }
        let look = self.look();
        let mut chars = text.chars();
        let typed = chars.next().filter(|_| chars.next().is_none());
        let did = typed
            .filter(|_| self.is_empty())
            .map(|typed| Did::Typed {
                space: typed.is_whitespace(),
            })
            .unwrap_or(Did::Other);
        self.remember_as(did);
        self.cut_selection();
        if self.strip().kind == Kind::Rule {
            self.add_paragraph_below();
        }
        if text.contains('\n') {
            self.insert_lines(&text);
        } else {
            self.insert_text(&text, look);
        }
    }

    pub(crate) fn insert_text(&mut self, text: &str, look: Look) {
        let Pos { strip: index, at } = self.head;
        let strip = &self.document.strips[index];
        let line = strip.text();
        if text == "`" && line == "``" && at == 2 && strip.is_plain() && strip.depth == 0 {
            self.rewrite(vec![(index, Vec::new())]);
            self.go_to(Pos::new(index, 0));
            self.make_code();
            return;
        }
        let is_cell = strip.cell().is_some();
        let is_code = strip.kind == Kind::Code;
        let look = if is_code { Look::default() } else { look };
        let typed: Vec<Char> = text
            .chars()
            .map(|shown| Char::new(shown, look.clone()))
            .map(|char| {
                if is_cell && char.shown == '|' {
                    escaped(&char)
                } else {
                    char
                }
            })
            .collect();
        let raw = if is_cell {
            text.replace('|', "\\|")
        } else {
            text.to_string()
        };
        let before = at.checked_sub(1).map(|before| &strip.chars[before]);
        let left = before.map_or(strip.content.start, Char::end);
        let right = strip
            .chars
            .get(at)
            .map_or(strip.content.end, |char| char.at);
        let mut places = [left, right];
        if before.is_some_and(|char| char.look.without_bare_link() != look) {
            places.reverse();
        }
        let mut chars = strip.chars.clone();
        chars.splice(at..at, typed.iter().cloned());
        let next = Pos::new(index, at + typed.len());
        let count = self.document.strips.len();
        let keeps_look = text.ends_with(char::is_whitespace) && look != Look::default();
        for place in places {
            let source = replaced(&self.document.source, vec![(place..place, raw.clone())]);
            let mut document = Document::new(source);
            document.keep_spaces(index, trailing_spaces(&chars));
            if document.strips.len() != count {
                continue;
            }
            let shown = &document.strips[index];
            if shown.is_like(strip) && reads_the_same(&shown.chars, &chars) {
                self.show(document);
                self.go_to(next);
                self.typing = keeps_look.then_some(look);
                return;
            }
            if shown.chars.len() < chars.len() && !is_code {
                self.show(document);
                self.go_to_source(place + raw.len());
                self.typing = Some(Look::default());
                if self.strip().kind == Kind::Rule {
                    self.go_below();
                }
                return;
            }
        }
        if is_code {
            self.insert_code(&raw);
            return;
        }
        let old = self.document.clone();
        self.rewrite(vec![(index, chars.clone())]);
        let is_right = |document: &Document| {
            document.strips.len() == count && reads_the_same(&document.strips[index].chars, &chars)
        };
        if !is_right(&self.document) {
            self.document = old;
            let mut safe = chars.clone();
            for char in &mut safe[at..next.at] {
                if char.shown.is_ascii_punctuation() {
                    *char = escaped(char);
                }
            }
            self.rewrite(vec![(index, safe)]);
        }
        self.go_to(next);
        self.typing = keeps_look.then_some(look);
    }

    fn insert_code(&mut self, text: &str) {
        let strip = self.strip();
        let quote = strip.quote_mark();
        let text = text.replace('\n', &format!("\n{quote}"));
        let at = strip
            .chars
            .get(self.head.at)
            .map_or(strip.content.end, |char| char.at);
        let block = strip.block.clone();
        let source = &self.document.source;
        let fence = source[block.clone()].lines().next().unwrap_or_default();
        let fence = fence.trim_start();
        let mark = fence.chars().next().unwrap_or('`');
        let size = fence.len() - fence.trim_start_matches(mark).len();
        let longest = |text: &str| {
            let runs = text.split(|char| char != mark);
            runs.map(str::len).max().unwrap_or(0)
        };
        let mut parts = vec![(at..at, text.clone())];
        let mut shift = 0;
        let body = replaced(source, parts.clone());
        let lines = &body[block.start + fence.len()..block.end + text.len()];
        let last = lines.lines().last().unwrap_or_default();
        let inside = &lines[..lines.len() - last.len()];
        if longest(inside) >= size {
            let more = mark.to_string().repeat(longest(inside) + 1 - size);
            shift = more.len();
            parts.push((block.start..block.start, more.clone()));
            parts.push((block.end..block.end, more));
        }
        self.replace_and_go(parts, at + text.len() + shift);
    }

    fn insert_lines(&mut self, text: &str) {
        let strip = self.strip();
        match strip.kind {
            Kind::Code => return self.insert_code(text),
            Kind::Cell(_) => {
                let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
                let look = self.look();
                return self.insert_text(&line, look);
            }
            _ => {}
        }
        let mut text = text.trim_matches('\n').to_string();
        let fences = text
            .lines()
            .filter(|line| line.trim_start().starts_with("```"));
        if fences.count() % 2 == 1 {
            text.push_str("\n```");
        }
        let pasted = Document::new(text.clone());
        let (first, last) = (&pasted.strips[0], &pasted.strips[pasted.strips.len() - 1]);
        let left = compose(&strip.chars[..self.head.at]);
        let right = compose(&strip.chars[self.head.at..]);
        let mark = strip.quote_mark();
        let mut at = strip.content.clone();
        let mut lead = String::new();
        if let Some(item) = &strip.item {
            let start = item.start.max(strip.lead);
            let is_item = strip.marker.is_some() && left.is_empty() && first.marker.is_some();
            if is_item {
                at.start = start;
                lead = self.document.source[strip.lead..start].to_string();
            } else {
                lead = blank(mark.len(), strip.indent, self.has_tabs(strip));
            }
        }
        let gap = format!("\n{}\n{mark}{lead}", mark.trim_end());
        let starts_apart = !left.is_empty() && !(first.is_plain() && first.quote.is_none());
        let ends_apart = !right.is_empty() && !(last.is_plain() && last.quote.is_none());
        let mut body = left;
        if starts_apart {
            body.push_str(&gap);
        }
        for (index, line) in text.split('\n').enumerate() {
            if index > 0 {
                body.push('\n');
                let blank = if line.is_empty() {
                    mark.trim_end()
                } else {
                    mark
                };
                body.push_str(blank);
                if !line.is_empty() {
                    body.push_str(&lead);
                }
            }
            body.push_str(line);
        }
        let caret = at.start + body.len();
        if ends_apart {
            body.push_str(&gap);
        }
        body.push_str(&right);
        let index = self.head.strip;
        let mut parts = self.rewrite_around(index..index + 1, index..index + 1);
        let shift: isize = parts
            .iter()
            .filter(|(other, _)| other.start < at.start)
            .map(|(other, text)| text.len() as isize - other.len() as isize)
            .sum();
        parts.push((at, body));
        self.replace_and_go(parts, caret.saturating_add_signed(shift));
    }

    pub fn delete_selection(&mut self) {
        if !self.is_empty() {
            self.remember();
            self.cut_selection();
        }
    }

    pub fn delete(&mut self, back: bool, by_word: bool) {
        if !self.is_empty() {
            self.delete_selection();
            return;
        }
        let index = self.head.strip;
        let strip = self.strip();
        let is_edge = if back {
            self.head.at == 0
        } else {
            self.head.at == strip.chars.len()
        };
        if !is_edge {
            self.head = self.step(self.head, back, by_word);
            self.delete_selection();
            return;
        }
        if strip.cell().is_some() {
            return;
        }
        if strip.kind == Kind::Rule {
            self.remember();
            self.delete_rule(index);
            return;
        }
        if back && self.leave_block() {
            return;
        }
        let other = if back {
            index.checked_sub(1)
        } else {
            Some(index + 1).filter(|next| *next < self.document.strips.len())
        };
        let Some(other) = other else { return };
        let found = &self.document.strips[other];
        let is_apart = |a: &Strip, b: &Strip| {
            a.cell().is_some() || (a.kind == Kind::Code) != (b.kind == Kind::Code)
        };
        if found.kind == Kind::Rule {
            self.remember();
            self.delete_rule(other);
        } else if is_apart(found, self.strip()) {
            let to = if back {
                self.end_of(other)
            } else {
                Pos::new(other, 0)
            };
            self.move_to(to, false);
        } else {
            self.head = if back {
                self.end_of(other)
            } else {
                Pos::new(other, 0)
            };
            self.delete_selection();
        }
    }

    fn cut_selection(&mut self) {
        let (from, to) = self.selection();
        (self.anchor, self.head) = (from, from);
        if from == to {
            return;
        }
        if from.strip == to.strip {
            self.cut_inside(from, to);
            return;
        }
        let strips = &self.document.strips;
        let (first, last) = (&strips[from.strip], &strips[to.strip]);
        let table = |strip: &Strip| strip.cell().map(|place| place.table);
        let covers_first = first.cell().is_some_and(|place| {
            let table = &self.document.tables[place.table];
            from == Pos::new(table.strips.start, 0) && to.strip + 1 >= table.strips.end
        });
        let covers_last = last.cell().is_some_and(|place| {
            let table = &self.document.tables[place.table];
            to == self.end_of(table.strips.end - 1) && from.strip <= table.strips.start
        });
        let ends_inside = last.cell().is_some() && !covers_last;
        let starts_inside = first.cell().is_some() && (!covers_first || ends_inside);
        if starts_inside
            || ends_inside
            || table(first) != table(last) && first.cell().is_some() && !covers_first
        {
            let wanted = (from.strip..=to.strip).filter(|strip| strips[*strip].kind != Kind::Rule);
            let wanted = wanted.map(|strip| {
                let chars = &strips[strip].chars;
                let start = if strip == from.strip { from.at } else { 0 };
                let end = if strip == to.strip {
                    to.at
                } else {
                    chars.len()
                };
                (strip, [&chars[..start], &chars[end..]].concat())
            });
            self.rewrite(wanted.collect());
            return;
        }
        let whole = |strip: &Strip| strip.cell().is_some() || strip.kind == Kind::Rule;
        let (left, start) = if whole(first) {
            (&[][..], first.block.start)
        } else {
            (&first.chars[..from.at], first.content.start)
        };
        let (right, end) = if whole(last) {
            (&[][..], last.block.end)
        } else {
            (&last.chars[to.at..], last.content.end)
        };
        let chars = [left, right].concat();
        let is_code = |strip: &Strip| strip.kind == Kind::Code;
        let is_same = first.block == last.block;
        let source = &self.document.source;
        let mark = first.quote_mark();
        let mut end = end;
        let mut text = if is_code(first) {
            chars.iter().map(|char| char.shown).collect()
        } else {
            compose(&chars)
        };
        let line_of = |at: usize| source[at..].lines().next().unwrap_or_default();
        if is_code(first) && !(is_same && is_code(last)) {
            text.push_str(&format!("\n{mark}{}", fence_of(line_of(first.block.start))));
        }
        if is_code(last) && !is_same {
            let has_more = strips
                .get(to.strip + 1)
                .is_some_and(|next| next.block == last.block);
            if has_more {
                let open = line_of(last.block.start);
                text.push_str(&format!("\n{}\n{mark}{open}", mark.trim_end()));
            } else {
                end = last.block.end;
            }
        }
        let mut parts = self.rewrite_around(from.strip..to.strip + 1, from.strip..to.strip + 1);
        parts.push((start..end, text));
        self.replace(parts);
    }

    fn cut_inside(&mut self, from: Pos, to: Pos) {
        let strip = &self.document.strips[from.strip];
        let mut chars = strip.chars.clone();
        let gone: Vec<Char> = chars.drain(from.at..to.at).collect();
        let parts = gone.iter().map(|char| (char.at..char.end(), String::new()));
        let mut document = Document::new(replaced(&self.document.source, parts.collect()));
        document.keep_spaces(from.strip, trailing_spaces(&chars));
        let is_right = document.strips.len() == self.document.strips.len()
            && document.strips[from.strip].is_like(strip)
            && reads_the_same(&document.strips[from.strip].chars, &chars);
        if is_right {
            self.show(document);
        } else {
            self.rewrite(vec![(from.strip, chars)]);
        }
    }

    fn chosen(&self) -> Vec<(usize, Range<usize>)> {
        let (from, to) = self.selection();
        let strips = (from.strip..=to.strip).map(|strip| {
            let start = if strip == from.strip { from.at } else { 0 };
            let end = if strip == to.strip {
                to.at
            } else {
                self.document.strips[strip].chars.len()
            };
            (strip, start..end)
        });
        let is_text = |strip: usize| {
            let kind = self.document.strips[strip].kind;
            matches!(kind, Kind::Text | Kind::Cell(_))
        };
        strips.filter(|(strip, _)| is_text(*strip)).collect()
    }

    pub fn is_on(&self, format: Format) -> bool {
        if self.is_empty() {
            return format.is_on(&self.look());
        }
        let mut chars = self
            .chosen()
            .into_iter()
            .flat_map(|(strip, at)| &self.document.strips[strip].chars[at])
            .filter(|char| !char.shown.is_whitespace())
            .filter(|char| format == Format::Code || !char.look.code)
            .peekable();
        chars.peek().is_some() && chars.all(|char| format.is_on(&char.look))
    }

    pub fn toggle(&mut self, format: Format) {
        let is_on = !self.is_on(format);
        self.change_look(|look| format.set(look, is_on));
    }

    pub fn clear_color(&mut self) {
        self.change_look(|look| (look.color, look.highlight) = (None, None));
    }

    fn change_look(&mut self, change: impl Fn(&mut Look)) {
        if self.is_empty() {
            if matches!(self.strip().kind, Kind::Text | Kind::Cell(_)) {
                let mut look = self.look();
                change(&mut look);
                self.typing = Some(look);
            }
            return;
        }
        let wanted = self.chosen().into_iter().map(|(strip, at)| {
            let mut chars = self.document.strips[strip].chars.clone();
            for char in &mut chars[at] {
                let was_code = char.look.code;
                change(&mut char.look);
                if char.look.code && !was_code {
                    char.written = None;
                }
            }
            (strip, chars)
        });
        let wanted: Vec<_> = wanted.collect();
        if !wanted.is_empty() {
            self.remember();
            self.rewrite(wanted);
        }
    }

    fn link_around(&self) -> Option<Range<usize>> {
        let chars = &self.strip().chars;
        let link = |at: usize| chars.get(at).and_then(|char| char.look.link.as_ref());
        let before = self.head.at.checked_sub(1);
        let at = [Some(self.head.at), before]
            .into_iter()
            .flatten()
            .find(|at| link(*at).is_some())?;
        let is_same = |other: &usize| link(*other) == link(at);
        let start = (0..at).rev().take_while(is_same).last().unwrap_or(at);
        let end = (at..chars.len()).take_while(is_same).last().unwrap_or(at);
        Some(start..end + 1)
    }

    pub fn link(&self) -> Option<Link> {
        let (from, _) = self.selection();
        let at = if self.is_empty() {
            self.link_around()?.start
        } else {
            from.at
        };
        let char = self.document.strips[from.strip].chars.get(at)?;
        char.look.link.clone()
    }

    pub fn set_link(&mut self, link: Option<Link>) {
        if self.is_empty() {
            let Some(around) = self.link_around() else {
                if let Some(link) = link {
                    let text = link.url().to_string();
                    self.insert_link(&text, link);
                }
                return;
            };
            let head = self.head;
            self.anchor.at = around.start;
            self.head.at = around.end;
            self.change_look(|look| look.link = link.clone());
            self.go_to(head);
            return;
        }
        self.change_look(|look| look.link = link.clone());
    }

    pub fn insert_link(&mut self, text: &str, link: Link) {
        if !self.is_empty() {
            self.set_link(Some(link));
            return;
        }
        if !matches!(self.strip().kind, Kind::Text | Kind::Cell(_)) {
            return;
        }
        self.remember();
        let mut look = self.look();
        look.link = Some(link);
        let Pos { strip, at } = self.head;
        let mut chars = self.strip().chars.clone();
        let typed: Vec<Char> = text
            .chars()
            .map(|shown| Char::new(shown, look.clone()))
            .collect();
        let next = Pos::new(strip, at + typed.len());
        chars.splice(at..at, typed);
        self.rewrite(vec![(strip, chars)]);
        self.go_to(next);
    }

    pub fn check(&mut self, strip: usize) {
        let Some(at) = self.document.strips[strip].check else {
            return;
        };
        self.remember();
        let is_done = &self.document.source[at..at + 1] != " ";
        let mark = if is_done { " " } else { "x" };
        self.replace(vec![(at..at + 1, mark.into())]);
    }

    pub fn copy(&self) -> String {
        let (from, to) = self.selection();
        let strips = &self.document.strips;
        let (first, last) = (&strips[from.strip], &strips[to.strip]);
        if from.strip == to.strip {
            return compose(&first.chars[from.at..to.at]);
        }
        let source = &self.document.source;
        let is_whole = |strip: &Strip| strip.cell().is_some();
        if is_whole(first)
            || is_whole(last)
            || first.kind == Kind::Code && first.block == last.block
        {
            let lines = (from.strip..=to.strip).map(|strip| {
                let chars = &strips[strip].chars;
                let start = if strip == from.strip { from.at } else { 0 };
                let end = if strip == to.strip {
                    to.at
                } else {
                    chars.len()
                };
                let text: String = chars[start..end].iter().map(|char| char.shown).collect();
                let next = strips.get(strip + 1).filter(|_| strip < to.strip);
                let is_row = next.is_some_and(|next| next.line == strips[strip].line);
                text + if is_row { "\t" } else { "\n" }
            });
            return lines.collect::<String>().trim_end_matches('\n').into();
        }
        let start = if from.at == 0 {
            source[first.line.start..first.line.end].to_string()
        } else {
            compose(&first.chars[from.at..])
        };
        let end = &source[last.line.start..last.content.start];
        let middle = &source[first.line.end..last.line.start];
        start + middle + end + &compose(&last.chars[..to.at])
    }

    pub(crate) fn marker_before(&self, index: usize) -> Option<Marker> {
        let item = self.document.strips[index].item.as_ref()?;
        let before = self.document.strips[..=index].iter().rev();
        before
            .take_while(|strip| strip.line.end >= item.start)
            .find(|strip| strip.item.as_ref() == Some(item) && strip.marker.is_some())?
            .marker
    }
}

fn fence_of(line: &str) -> String {
    let line = line.trim_start();
    let mark = line.chars().next().unwrap_or('`');
    line.chars().take_while(|char| *char == mark).collect()
}

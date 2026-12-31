use std::ops::Range;

use crate::document::{Document, Kind, Marker, Strip};
use crate::edit::{Edit, Part, Pos, replaced};
use crate::read::{blank, columns};
use crate::write::compose;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum List {
    Bullet,
    Number,
    Task,
}

impl List {
    pub fn is_on(self, strip: &Strip) -> bool {
        matches!(
            (self, strip.marker),
            (Self::Bullet, Some(Marker::Bullet))
                | (Self::Number, Some(Marker::Number(_)))
                | (Self::Task, Some(Marker::Task(_)))
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Block {
    Normal,
    Heading(u8),
    Code,
    Callout,
    Quote,
}

impl Block {
    pub fn of(strip: &Strip) -> Self {
        match (&strip.quote, strip.kind) {
            (Some(quote), _) if quote.is_callout => Self::Callout,
            (Some(_), _) => Self::Quote,
            (None, Kind::Code) => Self::Code,
            _ if strip.heading > 0 => Self::Heading(strip.heading),
            _ => Self::Normal,
        }
    }
}

impl Strip {
    pub(crate) fn quote_mark(&self) -> &'static str {
        if self.quote.is_some() { "> " } else { "" }
    }

    fn is_blank(&self) -> bool {
        self.is_plain() && self.depth == 0 && self.chars.is_empty()
    }

    fn marker_start(&self) -> usize {
        let item = self.item.as_ref();
        item.map_or(self.lead, |item| item.start.max(self.lead))
    }
}

fn write_marker(marker: Marker) -> String {
    match marker {
        Marker::Bullet => "- ".into(),
        Marker::Number(number) => format!("{number}. "),
        Marker::Task(true) => "- [x] ".into(),
        Marker::Task(false) => "- [ ] ".into(),
    }
}

fn width(marker: Marker) -> usize {
    match marker {
        Marker::Number(number) => number.to_string().len() + 2,
        _ => 2,
    }
}

fn next(marker: Marker) -> Marker {
    match marker {
        Marker::Number(number) => Marker::Number(number.saturating_add(1)),
        Marker::Task(_) => Marker::Task(false),
        Marker::Bullet => Marker::Bullet,
    }
}

impl Edit {
    fn lines_in(&self, range: Range<usize>, is_quoted: bool) -> Vec<(Range<usize>, usize)> {
        let source = &self.document.source;
        let mut lines = Vec::new();
        let mut start = source[..range.start].rfind('\n').map_or(0, |at| at + 1);
        while start <= range.end && start <= source.len() {
            let end = source[start..]
                .find('\n')
                .map_or(source.len(), |at| start + at);
            let line = &source[start..end];
            let mark = line.trim_start_matches(' ');
            let lead = match mark.strip_prefix('>') {
                Some(rest) if is_quoted => {
                    line.len() - rest.len() + usize::from(rest.starts_with(' '))
                }
                _ => 0,
            };
            lines.push((start..end, start + lead));
            start = end + 1;
        }
        lines
    }

    fn is_blank_line(&self, at: usize) -> bool {
        let source = &self.document.source;
        let line = source[at..].lines().next().unwrap_or_default();
        line.trim_matches([' ', '\t', '>']).is_empty()
    }

    pub(crate) fn has_tabs(&self, strip: &Strip) -> bool {
        let start = strip.item.as_ref().map_or(strip.lead, |item| item.start);
        let line = self.document.source[..start].rsplit('\n').next();
        line.is_some_and(|line| line.contains('\t'))
    }

    fn move_lines(
        &self,
        lines: Vec<(Range<usize>, usize)>,
        column: impl Fn(usize, usize) -> usize,
    ) -> Vec<Part> {
        let source = &self.document.source;
        let lines = lines
            .into_iter()
            .filter(|(line, _)| !self.is_blank_line(line.start));
        let parts = lines.filter_map(|(line, lead)| {
            let text = &source[lead..line.end];
            let spaces = &text[..text.len() - text.trim_start_matches([' ', '\t']).len()];
            let from = columns(&source[line.start..lead], 0);
            let old = columns(spaces, from);
            let new = column(from, old);
            let text = blank(from, new, spaces.contains('\t'));
            (new != old).then_some((lead..lead + spaces.len(), text))
        });
        parts.collect()
    }

    fn settle_heading(&mut self, index: usize) {
        let strip = &self.document.strips[index];
        let source = &self.document.source;
        let start = strip.marker_start();
        let is_marked = source[start..strip.content.start].contains('#');
        if strip.heading == 0 || is_marked {
            return;
        }
        let mark = "#".repeat(strip.heading.into()) + " ";
        let rule = source[strip.block.clone()].rfind('\n');
        let rule = strip.block.start + rule.unwrap_or(strip.block.len());
        let at = strip.content.start;
        let parts = vec![(at..at, mark), (rule..strip.block.end, String::new())];
        self.replace(parts);
    }

    pub fn enter(&mut self) {
        self.remember();
        let (from, to) = self.selection();
        if from != to {
            self.delete_selection();
        }
        self.settle_heading(self.head.strip);
        let Pos { strip: index, at } = self.head;
        let strip = self.strip().clone();
        let mark = strip.quote_mark();
        match strip.kind {
            Kind::Cell(place) => {
                let table = &self.document.tables[place.table];
                if index + table.cols < table.strips.end {
                    self.go_to(Pos::new(index + table.cols, 0));
                } else {
                    self.add_row();
                }
                return;
            }
            Kind::Rule => return self.add_paragraph_below(),
            Kind::Code | Kind::Raw => {
                if strip.kind == Kind::Code && self.leaves_code(index) {
                    return;
                }
                let place = strip.chars.get(at).map_or(strip.content.end, |c| c.at);
                let text = format!("\n{mark}");
                let caret = place + text.len();
                return self.replace_and_go(vec![(place..place, text)], caret);
            }
            Kind::Text => {}
        }
        if strip.chars.is_empty() && strip.marker.is_some() {
            if strip.depth > 1 {
                self.outdent_strip(index);
            } else {
                self.set_marker(index, None);
            }
            return;
        }
        let quote = strip.quote.as_ref().filter(|_| strip.is_blank());
        if let Some(quote) = quote.map(|quote| quote.range.clone())
            && strip.line.end >= quote.end
        {
            let strips = &self.document.strips;
            let before = index.checked_sub(1).map(|before| &strips[before]);
            let before = before.filter(|before| before.line.start >= quote.start);
            match before.map(|before| before.block.end.max(before.line.end)) {
                Some(end) => {
                    self.replace_and_go(vec![(end..strip.line.end, "\n\n".into())], end + 2);
                }
                None => self.unquote(index),
            }
            return;
        }
        let left = compose(&strip.chars[..at]);
        let right = compose(&strip.chars[at..]);
        let mut place = strip.content.clone();
        let separator = match self.marker_before(index) {
            Some(marker) => {
                let spaces = blank(mark.len(), strip.column, self.has_tabs(&strip));
                format!("\n{mark}{spaces}{}", write_marker(next(marker)))
            }
            None => {
                let strips = &self.document.strips;
                let before = index.checked_sub(1).map(|before| &strips[before]);
                let is_joined = |other: &&Strip| other.block == strip.block;
                if let Some(before) = before.filter(is_joined)
                    && left.is_empty()
                {
                    place.start = before.content.end;
                }
                if let Some(after) = strips.get(index + 1).filter(is_joined)
                    && right.is_empty()
                {
                    place.end = after.content.start;
                }
                format!("\n{}\n{mark}", mark.trim_end())
            }
        };
        let mut parts = self.rewrite_around(index..index + 1, index..index + 1);
        let shift: isize = parts
            .iter()
            .filter(|(other, _)| other.start < place.start)
            .map(|(other, text)| text.len() as isize - other.len() as isize)
            .sum();
        parts.retain(|(other, _)| other.end <= place.start || other.start >= place.end);
        let caret = place.start + left.len() + separator.len();
        parts.push((place, left + &separator + &right));
        self.replace_and_go(parts, caret.saturating_add_signed(shift));
    }

    pub fn soft_break(&mut self) {
        let strip = self.strip();
        if strip.kind != Kind::Text || strip.heading > 0 || strip.chars.is_empty() {
            if strip.cell().is_none() {
                self.enter();
            }
            return;
        }
        self.remember();
        if !self.is_empty() {
            self.delete_selection();
        }
        let Pos { strip: index, at } = self.head;
        let strip = self.strip();
        let mark = strip.quote_mark();
        let inside = blank(mark.len(), strip.indent, self.has_tabs(strip));
        let lead = format!("\n{mark}{inside}");
        let left = compose(&strip.chars[..at]);
        let right = compose(&strip.chars[at..]);
        let mut parts = self.rewrite_around(index..index + 1, index..index + 1);
        let before = parts
            .iter()
            .filter(|(other, _)| other.start < strip.content.start)
            .map(|(other, text)| text.len() as isize - other.len() as isize)
            .sum();
        let caret = strip.content.start + left.len() + lead.len();
        let caret = caret.saturating_add_signed(before);
        parts.push((strip.content.clone(), left + &lead + &right));
        let source = replaced(&self.document.source, parts);
        self.show(Document::with_open_line(source, caret));
        self.go_to(Pos::new(index + 1, 0));
    }

    fn leaves_code(&mut self, index: usize) -> bool {
        let strips = &self.document.strips;
        let strip = &strips[index];
        let is_same = |other: &&Strip| other.block == strip.block;
        let before = index.checked_sub(1).map(|index| &strips[index]);
        let before = before.filter(is_same).filter(|it| it.chars.is_empty());
        let is_last = strips.get(index + 1).filter(is_same).is_none();
        let Some(before) = before.filter(|_| is_last && strip.chars.is_empty()) else {
            return false;
        };
        let start = before.line.start - 1;
        let is_whole = index < 2 || strips[index - 2].block != strip.block;
        if is_whole {
            return false;
        }
        self.replace(vec![(start..strip.line.end, String::new())]);
        self.go_to(Pos::new(index - 2, 0));
        self.add_paragraph_below();
        true
    }

    pub(crate) fn add_paragraph_below(&mut self) {
        let strip = self.strip();
        let mark = strip.quote_mark();
        let at = strip.top.end.max(strip.line.end);
        let text = format!("\n{}\n{mark}", mark.trim_end());
        let caret = at + text.len();
        self.replace_and_go(vec![(at..at, text)], caret);
        if !self.strip().is_blank() {
            let text = format!("\n{mark}");
            self.replace_and_go(vec![(caret..caret, text)], caret);
        }
    }

    pub(crate) fn go_below(&mut self) {
        let below = self.head.strip + 1;
        if below < self.document.strips.len() {
            self.go_to(Pos::new(below, 0));
        } else {
            self.add_paragraph_below();
        }
    }

    pub fn leave_end(&mut self) -> bool {
        let last = self.document.strips.len() - 1;
        let strip = self.strip();
        let is_text = strip.kind == Kind::Text && strip.quote.is_none();
        let is_last = match strip.cell() {
            Some(place) => {
                let table = &self.document.tables[place.table];
                table.strips.end > last && self.head.strip + table.cols > last
            }
            None => self.head.strip == last,
        };
        if is_text || !is_last {
            return false;
        }
        let end = strip
            .quote
            .as_ref()
            .map_or(strip.top.end, |quote| quote.range.end);
        let end = end.max(strip.line.end);
        self.remember();
        self.replace_and_go(vec![(end..end, "\n\n".into())], end + 2);
        true
    }

    pub(crate) fn delete_rule(&mut self, index: usize) {
        let strip = &self.document.strips[index];
        let is_below = self.head.strip > index;
        let head = self.head;
        let source = &self.document.source;
        let mut end = strip.line.end;
        if end < source.len() && self.is_blank_line(end + 1) {
            end = source[end + 1..]
                .find('\n')
                .map_or(source.len(), |at| end + 1 + at + 1);
        } else if end < source.len() {
            end += 1;
        }
        let start = strip.line.start;
        if head.strip == index || self.document.strips.len() == 1 {
            let at = strip.lead..strip.line.end;
            self.replace_and_go(vec![(at, String::new())], strip.lead);
            return;
        }
        self.replace(vec![(start..end, String::new())]);
        self.go_to(Pos::new(head.strip - usize::from(is_below), head.at));
    }

    pub(crate) fn leave_block(&mut self) -> bool {
        let index = self.head.strip;
        let strip = self.strip().clone();
        let before = index
            .checked_sub(1)
            .map(|index| &self.document.strips[index]);
        if strip.kind == Kind::Code {
            if before.is_some_and(|before| before.block == strip.block) {
                return false;
            }
            self.remember();
            self.unmake_code(index);
        } else if strip.marker.is_some() {
            self.remember();
            if strip.depth > 1 {
                self.outdent_strip(index);
            } else {
                self.set_marker(index, None);
            }
        } else if strip.heading > 0 {
            self.remember();
            self.set_heading(index, 0);
        } else if let Some(quote) = &strip.quote {
            if before.is_some_and(|before| before.quote.as_ref() == Some(quote)) {
                return false;
            }
            self.remember();
            self.unquote(index);
        } else {
            return false;
        }
        true
    }

    fn set_heading(&mut self, index: usize, level: u8) {
        self.settle_heading(index);
        if self.document.strips[index].marker.is_some() {
            self.set_marker(index, None);
        }
        let strip = &self.document.strips[index];
        let mark = if level > 0 {
            "#".repeat(level.into()) + " "
        } else {
            String::new()
        };
        let place = strip.content.start;
        let start = self.document.source[..place]
            .trim_end_matches([' ', '#'])
            .len();
        let start = start.max(strip.lead);
        self.replace(vec![(start..place, mark)]);
    }

    pub(crate) fn set_marker(&mut self, index: usize, marker: Option<Marker>) {
        self.settle_heading(index);
        let strip = self.document.strips[index].clone();
        let is_quoted = strip.quote.is_some();
        let text = marker.map(write_marker).unwrap_or_default();
        let is_item = strip.marker.is_some();
        let lead = columns(&self.document.source[strip.line.start..strip.lead], 0);
        let (start, column) = if is_item && marker.is_some() {
            (strip.marker_start(), strip.column)
        } else {
            (strip.lead, lead)
        };
        let old = if is_item { strip.indent } else { lead };
        let new = column + marker.map_or(0, width);
        let mut parts: Vec<Part> = Vec::new();
        let mark = strip.quote_mark();
        let mut text = text;
        if marker.is_none() && index > 0 && strip.line.start > 0 {
            let above = &self.document.strips[index - 1];
            let is_joined = above.line.end + 1 == strip.line.start && above.quote == strip.quote;
            if is_joined && above.depth > 0 {
                text = format!("\n{mark}");
            }
        }
        parts.push((start..strip.content.start, text));
        let inside = if is_item {
            strip.item.clone().unwrap_or_default()
        } else {
            strip.block.clone()
        };
        let mut lines = self.lines_in(inside, is_quoted);
        lines.retain(|(line, _)| line.start > strip.line.start);
        parts.extend(self.move_lines(lines, |_, at| new + at.saturating_sub(old)));
        if marker.is_none() {
            let below = self.document.strips.get(index + 1);
            let is_joined = below.is_some_and(|below| {
                strip.line.end + 1 == below.line.start
                    && below.depth > 0
                    && below.marker.is_some()
                    && below.quote == strip.quote
            });
            if is_joined {
                let text = format!("\n{}", mark.trim_end());
                parts.push((strip.line.end..strip.line.end, text));
            }
        }
        self.replace(parts);
    }

    fn chosen_strips(&self) -> Vec<usize> {
        let (from, to) = self.selection();
        let strips = &self.document.strips;
        let is_one = from.strip == to.strip;
        (from.strip..=to.strip)
            .filter(|strip| strips[*strip].kind == Kind::Text)
            .filter(|strip| is_one || !strips[*strip].chars.is_empty())
            .collect()
    }

    pub fn toggle_list(&mut self, list: List) {
        let strips = &self.document.strips;
        let mut chosen: Vec<usize> = Vec::new();
        for strip in self.chosen_strips() {
            let block = &strips[strip].block;
            let first = (0..=strip)
                .rev()
                .take_while(|index| strips[*index].block == *block)
                .last();
            let first = first.unwrap_or(strip);
            if !chosen.contains(&first) {
                chosen.push(first);
            }
        }
        if chosen.is_empty() {
            return;
        }
        let is_on = chosen.iter().all(|strip| list.is_on(&strips[*strip]));
        self.remember();
        let top = chosen[0];
        for index in chosen {
            let is_new = !is_on && self.document.strips[index].marker.is_none();
            let marker = (!is_on).then(|| match list {
                List::Bullet => Marker::Bullet,
                List::Task => Marker::Task(false),
                List::Number => self.number_for(index),
            });
            self.set_marker(index, marker);
            if is_new && index > top {
                self.join_items(index);
            }
        }
    }

    fn join_items(&mut self, index: usize) {
        let end = self.document.strips[index - 1].line.end;
        let start = self.document.strips[index].line.start;
        let gap = &self.document.source[end..start];
        if gap.len() > 1 && gap.trim().is_empty() {
            self.replace(vec![(end..start, "\n".to_string())]);
        }
    }

    fn number_for(&self, index: usize) -> Marker {
        let strips = &self.document.strips;
        let depth = strips[index].depth.max(1);
        let above = strips[..index]
            .iter()
            .rev()
            .take_while(|strip| strip.depth >= depth)
            .find(|strip| strip.depth == depth && strip.marker.is_some());
        match above.and_then(|strip| strip.marker) {
            Some(Marker::Number(number)) => Marker::Number(number.saturating_add(1)),
            _ => Marker::Number(1),
        }
    }

    pub fn indent(&mut self) -> bool {
        self.shift_items(false)
    }

    pub fn outdent(&mut self) -> bool {
        self.shift_items(true)
    }

    fn shift_items(&mut self, is_out: bool) -> bool {
        let strips = &self.document.strips;
        let chosen: Vec<usize> = self
            .chosen_strips()
            .into_iter()
            .filter(|strip| strips[*strip].marker.is_some())
            .collect();
        let Some(first) = chosen.first() else {
            return false;
        };
        let depth = strips[*first].depth;
        let roots: Vec<usize> = chosen
            .into_iter()
            .filter(|strip| strips[*strip].depth <= depth)
            .collect();
        self.remember();
        for index in roots {
            if is_out {
                self.outdent_strip(index);
            } else {
                self.indent_strip(index);
            }
        }
        true
    }

    fn shift_lines(&mut self, index: usize, by: isize) {
        let strip = &self.document.strips[index];
        let item = strip.item.clone().unwrap_or(strip.line.clone());
        let lines = self.lines_in(item, strip.quote.is_some());
        let parts = self.move_lines(lines, |from, at| at.saturating_add_signed(by).max(from));
        self.replace(parts);
    }

    fn indent_strip(&mut self, index: usize) {
        let strips = &self.document.strips;
        let strip = &strips[index];
        let above = strips[..index]
            .iter()
            .rev()
            .take_while(|other| other.depth >= strip.depth)
            .find(|other| other.depth == strip.depth && other.marker.is_some());
        let Some(above) = above else { return };
        let by = above.indent.saturating_sub(strip.column);
        if let Some(Marker::Number(_)) = strip.marker {
            self.set_marker(index, Some(Marker::Number(1)));
        }
        self.shift_lines(index, by as isize);
    }

    fn outdent_strip(&mut self, index: usize) {
        let strips = &self.document.strips;
        let strip = &strips[index];
        let above = strips[..index]
            .iter()
            .rev()
            .find(|other| other.depth + 1 == strip.depth && other.marker.is_some());
        let Some(above) = above else { return };
        let by = strip.column.saturating_sub(above.column);
        let marker = match (above.marker, strip.marker) {
            (Some(Marker::Task(_)), Some(Marker::Task(done))) => Marker::Task(done),
            (Some(marker), _) => next(marker),
            (None, _) => return,
        };
        self.shift_lines(index, -(by as isize));
        self.set_marker(index, Some(marker));
    }

    pub fn set_block(&mut self, block: Block) {
        if self.strip().cell().is_some() {
            return;
        }
        let was = Block::of(self.strip());
        self.remember();
        if was == Block::Code || self.strip().kind == Kind::Code {
            self.unmake_code(self.head.strip);
        }
        let (from, to) = self.selection();
        let is_wrap = matches!(block, Block::Normal | Block::Quote | Block::Callout);
        if is_wrap {
            for strip in (from.strip..=to.strip).rev() {
                if self
                    .document
                    .strips
                    .get(strip)
                    .is_some_and(|it| it.quote.is_some())
                {
                    self.unquote(strip);
                }
            }
        }
        match block {
            Block::Normal | Block::Heading(_) => {
                let level = match block {
                    Block::Heading(level) => level,
                    _ => 0,
                };
                for strip in self.chosen_strips() {
                    let is_heading = self.document.strips[strip].heading > 0;
                    if level > 0 || is_heading {
                        self.set_heading(strip, level);
                    }
                }
            }
            Block::Code => self.make_code(),
            Block::Quote => self.quote(false),
            Block::Callout => self.quote(true),
        }
    }

    fn quote(&mut self, is_callout: bool) {
        for strip in self.chosen_strips() {
            if self.document.strips[strip].heading > 0 {
                self.set_heading(strip, 0);
            }
        }
        let (from, to) = self.selection();
        let (first, last) = (
            &self.document.strips[from.strip],
            &self.document.strips[to.strip],
        );
        let range = first.top.start..last.top.end.max(last.line.end);
        let mut parts = Vec::new();
        for (index, (line, _)) in self.lines_in(range, false).into_iter().enumerate() {
            let mut mark = if line.is_empty() && index > 0 {
                ">"
            } else {
                "> "
            }
            .to_string();
            if is_callout && index == 0 {
                mark.insert_str(0, "> [!NOTE]\n");
            }
            parts.push((line.start..line.start, mark));
        }
        self.replace(parts);
    }

    pub(crate) fn unquote(&mut self, index: usize) {
        let Some(quote) = self.document.strips[index].quote.clone() else {
            return;
        };
        let mut parts = Vec::new();
        for (index, (line, lead)) in self.lines_in(quote.range, true).into_iter().enumerate() {
            if index == 0 && quote.is_callout {
                parts.push((line.start..line.end + 1, String::new()));
            } else {
                parts.push((line.start..lead, String::new()));
            }
        }
        self.replace(parts);
    }

    pub(crate) fn make_code(&mut self) {
        let (from, to) = self.selection();
        let strips = &self.document.strips;
        if strips[from.strip..=to.strip]
            .iter()
            .any(|it| it.kind != Kind::Text)
        {
            return;
        }
        self.settle_heading(from.strip);
        let strips = &self.document.strips;
        let (first, last) = (strips[from.strip].line.start, strips[to.strip].line.end);
        let mark = strips[from.strip].quote_mark();
        let lines: Vec<String> = strips[from.strip..=to.strip]
            .iter()
            .map(Strip::text)
            .collect();
        let longest = lines.iter().flat_map(|line| line.split(|c| c != '`'));
        let fence = "`".repeat(longest.map(str::len).max().unwrap_or(0).max(2) + 1);
        let body = lines.join(&format!("\n{mark}"));
        let text = format!("{mark}{fence}\n{mark}{body}\n{mark}{fence}");
        let (anchor, head) = (self.anchor, self.head);
        self.replace(vec![(first..last, text)]);
        self.go_to(anchor);
        self.move_to(head, true);
    }

    pub(crate) fn unmake_code(&mut self, index: usize) {
        let strips = &self.document.strips;
        let strip = &strips[index];
        if strip.kind != Kind::Code {
            return;
        }
        let lines = strips.iter().filter(|other| other.block == strip.block);
        let mark = strip.quote_mark();
        let lines: Vec<String> = lines.map(Strip::text).collect();
        let start = self.document.source[..strip.block.start].rfind('\n');
        let start = start.map_or(0, |at| at + 1);
        let text = mark.to_string() + &lines.join(&format!("\n{mark}"));
        self.replace(vec![(start..strip.block.end, text)]);
    }

    pub(crate) fn can_insert_block(&self) -> bool {
        let strip = self.strip();
        strip.kind == Kind::Text && strip.depth == 0
    }

    pub(crate) fn insert_block(&mut self, lines: &[&str]) -> usize {
        let strip = self.strip();
        let mark = strip.quote_mark();
        let body = lines.join(&format!("\n{mark}"));
        let source = &self.document.source;
        let (at, before) = if strip.is_blank() {
            (strip.lead..strip.line.end, String::new())
        } else {
            let end = strip.top.end.max(strip.line.end);
            (end..end, format!("\n{}\n{mark}", mark.trim_end()))
        };
        let needs_gap = at.end < source.len() && !self.is_blank_line(at.end + 1);
        let after = if needs_gap {
            format!("\n{}", mark.trim_end())
        } else {
            String::new()
        };
        let start = at.start + before.len();
        self.replace(vec![(at, before + &body + &after)]);
        start
    }

    pub fn can_insert_rule(&self) -> bool {
        self.can_insert_block()
    }

    pub fn insert_rule(&mut self) {
        if !self.can_insert_block() {
            return;
        }
        self.remember();
        let head = self.selection().1;
        self.go_to(head);
        let start = self.insert_block(&["---"]);
        let (strip, _) = self.document.place_of(start + 3);
        self.go_to(Pos::new(strip, 0));
        self.go_below();
    }
}

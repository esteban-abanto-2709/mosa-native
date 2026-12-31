use std::ops::Range;

use crate::look::{Char, Link, Look};
use crate::read::{Item, Leaf, LeafKind, Reader, Show, columns};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Marker {
    Bullet,
    Number(u32),
    Task(bool),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    pub table: usize,
    pub row: usize,
    pub col: usize,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Kind {
    #[default]
    Text,
    Raw,
    Code,
    Rule,
    Cell(Place),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Quote {
    pub range: Range<usize>,
    pub is_callout: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Strip {
    pub chars: Vec<Char>,
    pub kind: Kind,
    pub heading: u8,
    pub depth: usize,
    pub marker: Option<Marker>,
    pub quote: Option<Quote>,
    pub block: Range<usize>,
    pub(crate) line: Range<usize>,
    pub(crate) lead: usize,
    pub(crate) content: Range<usize>,
    pub(crate) top: Range<usize>,
    pub(crate) item: Option<Range<usize>>,
    pub(crate) column: usize,
    pub(crate) indent: usize,
    pub check: Option<usize>,
    pub(crate) segment: Range<usize>,
}

impl Strip {
    pub fn text(&self) -> String {
        self.chars.iter().map(|char| char.shown).collect()
    }

    pub fn cell(&self) -> Option<Place> {
        match self.kind {
            Kind::Cell(place) => Some(place),
            _ => None,
        }
    }

    pub fn is_task(&self) -> bool {
        matches!(self.marker, Some(Marker::Task(_)))
    }

    pub(crate) fn is_like(&self, other: &Self) -> bool {
        self.kind == other.kind && self.heading == other.heading && self.marker == other.marker
    }

    pub(crate) fn is_plain(&self) -> bool {
        self.kind == Kind::Text && self.marker.is_none() && self.heading == 0
    }
}

#[derive(Clone, Debug)]
pub struct Table {
    pub strips: Range<usize>,
    pub cols: usize,
    pub(crate) rule: Range<usize>,
    pub(crate) range: Range<usize>,
}

#[derive(Clone, Debug, Default)]
pub struct Document {
    pub(crate) source: String,
    pub(crate) strips: Vec<Strip>,
    pub(crate) tables: Vec<Table>,
    crossing: Vec<Range<usize>>,
}

struct Line {
    at: Range<usize>,
    lead: usize,
    quote: Option<usize>,
    is_header: bool,
}

fn after_quote_mark(line: &str) -> usize {
    let spaces = line.len() - line.trim_start_matches(' ').len();
    match line[spaces..].strip_prefix('>') {
        Some(rest) if spaces < 4 => spaces + 1 + usize::from(rest.starts_with(' ')),
        _ => 0,
    }
}

fn is_header(line: &str) -> bool {
    line.trim().eq_ignore_ascii_case("[!NOTE]")
}

fn is_fence(line: &str) -> bool {
    let line = line.trim();
    line.len() > 2 && (line.bytes().all(|b| b == b'`') || line.bytes().all(|b| b == b'~'))
}

pub(crate) fn segments(line: &str, start: usize) -> Vec<Range<usize>> {
    let mut found = Vec::new();
    let mut from = None;
    let mut is_escaped = false;
    for (index, byte) in line.bytes().enumerate() {
        if is_escaped {
            is_escaped = false;
        } else if byte == b'\\' {
            is_escaped = true;
        } else if byte == b'|' {
            if from.is_some() || !line[..index].trim().is_empty() {
                found.push(start + from.unwrap_or(0)..start + index);
            }
            from = Some(index + 1);
        }
    }
    let from = from.unwrap_or(0);
    if !line[from..].trim().is_empty() {
        found.push(start + from..start + line.len());
    }
    found
}

struct Builder<'a> {
    source: &'a str,
    reader: Reader,
    span: usize,
    leaf: usize,
    first_item: usize,
    open: Option<usize>,
    strips: Vec<Strip>,
    tables: Vec<Table>,
}

impl Document {
    pub fn new(source: String) -> Self {
        Self::read(source, None)
    }

    pub(crate) fn with_open_line(source: String, at: usize) -> Self {
        Self::read(source, Some(at))
    }

    fn read(source: String, open: Option<usize>) -> Self {
        let reader = Reader::new(&source);
        let lines = read_lines(&source, &reader);
        let mut builder = Builder {
            source: &source,
            reader,
            span: 0,
            leaf: 0,
            first_item: 0,
            open,
            strips: Vec::new(),
            tables: Vec::new(),
        };
        builder.build(&lines);
        let Builder {
            reader,
            strips,
            tables,
            ..
        } = builder;
        let mut document = Self {
            strips,
            tables,
            crossing: reader.crossing,
            source: String::new(),
        };
        document.source = source;
        document
    }

    pub fn source(&self) -> &str {
        &self.source
    }

    pub fn strips(&self) -> &[Strip] {
        &self.strips
    }

    pub fn words(&self) -> usize {
        let words = |strip: &Strip| strip.text().split_whitespace().count();
        self.strips.iter().map(words).sum()
    }

    pub fn table(&self, place: Place) -> &Table {
        &self.tables[place.table]
    }

    pub(crate) fn joined(&self, strip: usize) -> Range<usize> {
        let mut group = strip..strip + 1;
        loop {
            let from = self.strips[group.start].content.start;
            let to = self.strips[group.end - 1].content.end;
            let mut wider = group.clone();
            for mark in &self.crossing {
                if mark.start < to && from < mark.end {
                    while wider.start > 0 && self.strips[wider.start].content.start > mark.start {
                        wider.start -= 1;
                    }
                    while wider.end < self.strips.len()
                        && self.strips[wider.end - 1].content.end < mark.end
                    {
                        wider.end += 1;
                    }
                }
            }
            if wider == group {
                return group;
            }
            group = wider;
        }
    }

    pub(crate) fn place_of(&self, at: usize) -> (usize, usize) {
        let after = self
            .strips
            .partition_point(|strip| strip.content.start <= at);
        let strip = after.saturating_sub(1);
        let chars = &self.strips[strip].chars;
        (strip, chars.partition_point(|char| char.at < at))
    }

    pub(crate) fn keep_spaces(&mut self, strip: usize, count: usize) {
        let Some(found) = self.strips.get_mut(strip) else {
            return;
        };
        let from = found.content.end;
        if found.cell().is_none() || from + count > found.segment.end {
            return;
        }
        let look = found.chars.last().map(|char| char.look.clone());
        for at in from..from + count {
            let mut space = Char::new(' ', look.clone().unwrap_or_default());
            space.at = at;
            found.chars.push(space);
        }
        found.content.end += count;
    }
}

fn read_lines(source: &str, reader: &Reader) -> Vec<Line> {
    let mut lines: Vec<Line> = Vec::new();
    let mut start = 0;
    let mut quote = 0;
    for text in source.split('\n') {
        let at = start..start + text.len();
        start = at.end + 1;
        while reader.quotes.get(quote).is_some_and(|it| it.end < at.start) {
            quote += 1;
        }
        let found = reader.quotes.get(quote);
        let found = found
            .filter(|it| it.start <= at.end && (it.end > at.start || after_quote_mark(text) > 0));
        let lead = at.start + found.map_or(0, |_| after_quote_mark(text));
        let is_first = found.is_some() && lines.last().is_none_or(|last| last.quote != Some(quote));
        lines.push(Line {
            quote: found.map(|_| quote),
            is_header: is_first && is_header(&source[lead..at.end]),
            at,
            lead,
        });
    }
    for index in 0..lines.len() {
        let next = lines.get(index + 1);
        let has_body = next.is_some_and(|next| next.quote == lines[index].quote);
        lines[index].is_header &= has_body;
    }
    lines
}

impl Builder<'_> {
    fn build(&mut self, lines: &[Line]) {
        let headers: Vec<usize> = lines
            .iter()
            .filter(|line| line.is_header)
            .filter_map(|line| line.quote)
            .collect();
        let quotes: Vec<Quote> = self
            .reader
            .quotes
            .iter()
            .enumerate()
            .map(|(index, range)| Quote {
                range: range.clone(),
                is_callout: headers.contains(&index),
            })
            .collect();
        let mut index = 0;
        while let Some(line) = lines.get(index) {
            if line.is_header {
                index += 1;
                continue;
            }
            let run = self.blank_run(lines, index);
            if run > 0 {
                let open = lines[index..index + run].iter().find(|line| {
                    self.open
                        .is_some_and(|at| line.at.start <= at && at <= line.at.end)
                });
                if let (Some(line), Some(above)) = (open, self.strips.last()) {
                    let end = line.at.end;
                    self.strips.push(Strip {
                        chars: Vec::new(),
                        marker: None,
                        check: None,
                        line: line.at.clone(),
                        lead: line.lead,
                        content: end..end,
                        ..above.clone()
                    });
                    index += run;
                    continue;
                }
                for blank in blanks_shown(lines, index, run) {
                    let line = &lines[index + blank];
                    self.strips.push(Strip {
                        line: line.at.clone(),
                        lead: line.lead,
                        content: line.lead..line.at.end,
                        chars: read_chars(
                            self.source,
                            line.lead..line.at.end,
                            &self.reader,
                            &mut self.span,
                            false,
                        ),
                        block: line.at.clone(),
                        top: line.at.clone(),
                        quote: line.quote.map(|quote| quotes[quote].clone()),
                        ..Strip::default()
                    });
                }
                index += run;
                continue;
            }
            let quote = line.quote.map(|quote| quotes[quote].clone());
            self.read_line(line, quote);
            index += 1;
        }
    }

    fn leaf_at(&mut self, at: &Range<usize>) -> Option<usize> {
        let leaves = &self.reader.leaves;
        while leaves
            .get(self.leaf)
            .is_some_and(|it| it.range.end <= at.start && it.range.end < at.end.max(at.start + 1))
        {
            self.leaf += 1;
        }
        let leaf = leaves.get(self.leaf)?;
        let is_inside = leaf.range.start < at.end.max(at.start + 1);
        is_inside.then_some(self.leaf)
    }

    fn blank_run(&mut self, lines: &[Line], from: usize) -> usize {
        let quote = lines[from].quote;
        let mut count = 0;
        for line in &lines[from..] {
            let is_blank = self.source[line.lead..line.at.end].trim().is_empty();
            if !is_blank || line.quote != quote || count == 0 && self.leaf_at(&line.at).is_some() {
                break;
            }
            count += 1;
        }
        count
    }

    fn read_line(&mut self, line: &Line, quote: Option<Quote>) {
        let source = self.source;
        let at = line.at.clone();
        let text = &source[line.lead..at.end];
        let mut strip = Strip {
            line: at.clone(),
            lead: line.lead,
            block: at.clone(),
            top: at.clone(),
            quote,
            ..Strip::default()
        };
        let mut heading = None;
        let leaf = self.leaf_at(&at);
        if let Some(leaf) = leaf.map(|leaf| &self.reader.leaves[leaf]) {
            let Leaf { range, top, kind } = leaf;
            strip.block = range.clone();
            strip.top = top.clone();
            let is_last = range.end <= at.end;
            let is_first = range.start >= at.start;
            match *kind {
                LeafKind::Paragraph => {}
                LeafKind::Raw => strip.kind = Kind::Raw,
                LeafKind::Rule => strip.kind = Kind::Rule,
                LeafKind::Table => {
                    self.read_row(strip);
                    return;
                }
                LeafKind::Fence => {
                    let is_code = source[range.clone()].matches('\n').count() > 1
                        || !is_first && !is_fence(text);
                    if is_code && (is_first || is_last && is_fence(text)) {
                        return;
                    }
                    strip.kind = if is_code { Kind::Code } else { Kind::Raw };
                }
                LeafKind::Heading { level, first } => {
                    let is_rule = is_last && !is_first && first < at.start;
                    if is_rule {
                        return;
                    }
                    strip.heading = level;
                    heading = Some(first);
                }
            }
        }
        let mut from = line.lead;
        let spaces = text.len() - text.trim_start_matches([' ', '\t']).len();
        if let Some(item) = self.item_at(&at) {
            strip.depth = item.depth;
            strip.column = item.column;
            strip.indent = item.indent;
            strip.item = Some(item.range.clone());
            if at.contains(&item.range.start) {
                strip.marker = Some(item.marker);
                from = item.first.min(at.end);
                if let Marker::Task(_) = item.marker {
                    let check = source[item.range.start..].find('[');
                    strip.check = check.map(|check| item.range.start + check + 1);
                }
            } else {
                let is_before =
                    |end: &usize| columns(&source[at.start..line.lead + end], 0) < item.indent;
                from += (0..spaces).take_while(is_before).count();
            }
        }
        if let Some(first) = heading
            && first >= from
            && first <= at.end
        {
            from = first;
        }
        if strip.kind == Kind::Rule {
            from = at.end;
        }
        strip.content = from..at.end;
        let is_raw = matches!(strip.kind, Kind::Raw | Kind::Code);
        strip.chars = read_chars(
            self.source,
            from..at.end,
            &self.reader,
            &mut self.span,
            is_raw,
        );
        if !is_raw {
            find_links(&mut strip.chars);
        }
        self.strips.push(strip);
    }

    fn item_at(&mut self, at: &Range<usize>) -> Option<&Item> {
        let items = &self.reader.items;
        while let Some(first) = items.get(self.first_item)
            && first.range.end <= at.start
        {
            self.first_item += 1;
            while items.get(self.first_item).is_some_and(|it| it.depth > 1) {
                self.first_item += 1;
            }
        }
        items[self.first_item..]
            .iter()
            .take_while(|item| item.range.start < at.end.max(at.start + 1))
            .filter(|item| at.start < item.range.end)
            .last()
    }

    fn read_row(&mut self, base: Strip) {
        let source = self.source;
        let (start, end) = (base.lead, base.line.end);
        let is_new = self.tables.last().is_none_or(|it| it.range != base.block);
        if is_new {
            self.tables.push(Table {
                strips: self.strips.len()..self.strips.len(),
                cols: segments(&source[start..end], start).len(),
                rule: 0..0,
                range: base.block.clone(),
            });
        }
        let index = self.tables.len() - 1;
        let table = &mut self.tables[index];
        let lines = source[table.range.start..start.max(table.range.start)]
            .matches('\n')
            .count();
        if lines == 1 {
            table.rule = start..end;
            return;
        }
        let row = lines.saturating_sub(1);
        let cells = segments(&source[start..end], start);
        for (col, segment) in cells.into_iter().take(table.cols).enumerate() {
            let inside = &source[segment.clone()];
            let content = if inside.trim().is_empty() {
                let at = segment.start + usize::from(!inside.is_empty());
                at..at
            } else {
                let lead = inside.len() - inside.trim_start().len();
                segment.start + lead..segment.start + inside.trim_end().len()
            };
            let mut chars =
                read_chars(source, content.clone(), &self.reader, &mut self.span, false);
            find_links(&mut chars);
            self.strips.push(Strip {
                chars,
                content,
                segment,
                kind: Kind::Cell(Place {
                    table: index,
                    row,
                    col,
                }),
                ..base.clone()
            });
        }
        table.strips.end = self.strips.len();
    }
}

fn blanks_shown(lines: &[Line], from: usize, count: usize) -> impl Iterator<Item = usize> {
    let quote = lines[from].quote;
    let is_out = |line: Option<&Line>| {
        line.is_none_or(|line| line.is_header || quote.is_some() && line.quote != quote)
    };
    let is_start = is_out(from.checked_sub(1).and_then(|index| lines.get(index)));
    let is_end = is_out(lines.get(from + count));
    let (first, shown) = match (is_start, is_end) {
        (true, true) => (0, count.div_ceil(2)),
        (true, false) => (0, count / 2),
        (false, true) => (1, count / 2),
        (false, false) => (1, (count - 1) / 2),
    };
    (0..shown).map(move |index| first + index * 2)
}

fn read_chars(
    source: &str,
    at: Range<usize>,
    reader: &Reader,
    span: &mut usize,
    is_raw: bool,
) -> Vec<Char> {
    let spans = &reader.spans;
    let plain = Look::default();
    let base = if is_raw { Show::Raw } else { Show::Text };
    let mut chars = Vec::with_capacity(at.len());
    let mut index = at.start;
    while index < at.end {
        while spans.get(*span).is_some_and(|(span, ..)| span.end <= index) {
            *span += 1;
        }
        let (look, show) = match spans.get(*span) {
            Some((range, look, show)) if range.start <= index => (look, *show),
            Some((range, look, Show::Text))
                if range.start == index + 1 && source[index..].starts_with('\\') =>
            {
                (look, Show::Text)
            }
            _ => (&plain, base),
        };
        let mut rest = source[index..].chars();
        let Some(mut shown) = rest.next() else { break };
        let mut written = None;
        match show {
            Show::Entity(entity) => {
                let end = spans[*span].0.end.min(at.end);
                (shown, written) = (entity, Some(source[index..end].into()));
            }
            Show::Text if shown == '\\' => {
                if let Some(next) = rest.next().filter(char::is_ascii_punctuation) {
                    (shown, written) = (next, Some(source[index..index + 2].into()));
                }
            }
            _ => {}
        }
        let char = Char {
            shown,
            look: look.clone(),
            written,
            at: index,
        };
        index = char.end();
        if show != Show::Hidden {
            chars.push(char);
        }
    }
    chars
}

fn find_links(chars: &mut [Char]) {
    let mut from = 0;
    while from < chars.len() {
        let starts = |text: &str| {
            let mut found = chars[from..].iter().map(|char| char.shown);
            text.chars().all(|char| found.next() == Some(char))
        };
        let is_edge = from == 0 || !chars[from - 1].shown.is_alphanumeric();
        let lead = ["https://", "http://", "www."]
            .into_iter()
            .find(|lead| is_edge && starts(lead));
        let Some(lead) = lead else {
            from += 1;
            continue;
        };
        let is_plain = |char: &Char| {
            let look = &char.look;
            !look.code && look.link.is_none() && !char.shown.is_whitespace() && char.shown != '<'
        };
        let count = chars[from..]
            .iter()
            .take_while(|char| is_plain(char))
            .count();
        let mut url: String = chars[from..from + count].iter().map(|c| c.shown).collect();
        while let Some(last) = url.chars().last() {
            let is_open = url.matches('(').count() >= url.matches(')').count();
            if "?!.,:;*_~'\"".contains(last) || last == ')' && !is_open {
                url.pop();
            } else {
                break;
            }
        }
        let count = url.chars().count();
        if count > lead.len() {
            let link = Link::bare(&url);
            for char in &mut chars[from..from + count] {
                char.look.link = Some(link.clone());
            }
        }
        from += count.max(1);
    }
}

use std::ops::Range;

use pulldown_cmark::{CodeBlockKind, Event, Options, Parser, Tag};

use crate::document::Marker;
use crate::look::{Link, Look};

#[derive(Clone, PartialEq)]
enum What {
    Root,
    Text(Option<char>),
    Paragraph,
    Heading(u8),
    List(Option<u64>),
    Item,
    Quote,
    Fence,
    Rule,
    Table,
    Cells,
    Strong,
    Emphasis,
    Strike,
    Code,
    Link(String),
    Html,
    Break,
    Check(bool),
    Other,
}

impl What {
    fn is_block(&self) -> bool {
        matches!(
            self,
            Self::Paragraph
                | Self::Heading(_)
                | Self::List(_)
                | Self::Item
                | Self::Quote
                | Self::Fence
                | Self::Rule
                | Self::Table
                | Self::Other
        )
    }
}

struct Node {
    what: What,
    range: Range<usize>,
    children: Vec<Node>,
}

pub(crate) fn columns(text: &str, from: usize) -> usize {
    text.chars().fold(from, |column, char| match char {
        '\t' => column + 4 - column % 4,
        _ => column + 1,
    })
}

pub(crate) fn blank(from: usize, to: usize, has_tabs: bool) -> String {
    let mut column = from;
    let mut out = String::new();
    while column < to {
        let stop = columns("\t", column);
        if has_tabs && stop <= to {
            out.push('\t');
            column = stop;
        } else {
            out.push(' ');
            column += 1;
        }
    }
    out
}

fn is_typed_dash(source: &str) -> bool {
    let last = source.trim_end().lines().last().unwrap_or_default();
    let last = last.trim_start_matches(['>', ' ', '\t']);
    last.len() == 1
}

fn empty_items(source: &str) -> Vec<usize> {
    let mut found = Vec::new();
    let mut start = 0;
    for line in source.split('\n') {
        let mark = line.trim_start_matches(['>', ' ', '\t']);
        let at = start + line.len() - mark.len();
        let bare = mark.trim_end_matches([' ', '\t']);
        let digits = bare.trim_start_matches(|char: char| char.is_ascii_digit());
        let is_mark = matches!(bare, "-" | "*" | "+")
            || digits.len() < bare.len() && matches!(digits, "." | ")");
        let next = source[start + line.len()..]
            .lines()
            .nth(1)
            .unwrap_or_default();
        let text = next.trim_start_matches(['>', ' ', '\t']);
        let is_text =
            text.starts_with(|char: char| !"-*+".contains(char) && !char.is_ascii_digit());
        let lead = |line: &str, rest: &str| columns(&line[..line.len() - rest.len()], 0);
        let is_inside = lead(next, text) > lead(line, mark);
        if is_mark && bare.len() < mark.len() && (is_inside || !is_text) {
            found.push(at + bare.len() + 1);
        }
        start += line.len() + 1;
    }
    found
}

fn read_tree(source: &str) -> Node {
    let fills = empty_items(source);
    let mut filled = source.to_string();
    for at in fills.iter().rev() {
        filled.insert(*at, 'x');
    }
    let fills: Vec<usize> = fills.iter().enumerate().map(|(n, at)| at + n).collect();
    let back = |at: usize| at - fills.partition_point(|fill| *fill < at);
    let node = |what, range| Node {
        what,
        range,
        children: Vec::new(),
    };
    let options =
        Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS;
    let mut open = vec![node(What::Root, 0..source.len())];
    for (event, at) in Parser::new_ext(&filled, options).into_offset_iter() {
        let at = back(at.start)..back(at.end);
        let what = match event {
            Event::Start(tag) => {
                let what = match tag {
                    Tag::Paragraph => What::Paragraph,
                    Tag::Heading { .. }
                        if !source[at.clone()].starts_with('#')
                            && is_typed_dash(&source[at.clone()]) =>
                    {
                        What::Paragraph
                    }
                    Tag::Heading { level, .. } => What::Heading(level as u8),
                    Tag::List(start) => What::List(start),
                    Tag::Item => What::Item,
                    Tag::BlockQuote(_) => What::Quote,
                    Tag::CodeBlock(CodeBlockKind::Fenced(_)) => What::Fence,
                    Tag::Table(_) => What::Table,
                    Tag::TableHead | Tag::TableRow | Tag::TableCell => What::Cells,
                    Tag::Strong => What::Strong,
                    Tag::Emphasis => What::Emphasis,
                    Tag::Strikethrough => What::Strike,
                    Tag::Link { dest_url, .. } => What::Link(dest_url.to_string()),
                    _ => What::Other,
                };
                open.push(node(what, at));
                continue;
            }
            Event::End(_) => {
                if let Some(mut done) = open.pop() {
                    while done.what.is_block() && source[done.range.clone()].ends_with('\n') {
                        done.range.end -= 1;
                    }
                    let is_fill = done.what == What::Paragraph && done.range.is_empty();
                    if let Some(parent) = open.last_mut().filter(|_| !is_fill) {
                        parent.children.push(done);
                    }
                }
                continue;
            }
            Event::Text(_) if at.is_empty() => continue,
            Event::Text(text) => {
                let mut chars = text.chars();
                let is_entity = source[at.clone()].starts_with('&') && *text != source[at.clone()];
                let only = chars.next().filter(|_| is_entity && chars.next().is_none());
                What::Text(only)
            }
            Event::Code(_) => What::Code,
            Event::InlineHtml(_) => What::Html,
            Event::HardBreak => What::Break,
            Event::SoftBreak => continue,
            Event::Rule => What::Rule,
            Event::TaskListMarker(done) => What::Check(done),
            _ => What::Other,
        };
        if let Some(parent) = open.last_mut() {
            let mut child = node(what, at);
            while child.what == What::Rule && source[child.range.clone()].ends_with('\n') {
                child.range.end -= 1;
            }
            parent.children.push(child);
        }
    }
    open.swap_remove(0)
}

#[derive(Clone, Copy, PartialEq)]
pub enum Show {
    Hidden,
    Text,
    Raw,
    Entity(char),
}

#[derive(Clone, Copy, PartialEq)]
pub enum LeafKind {
    Paragraph,
    Heading { level: u8, first: usize },
    Fence,
    Rule,
    Table,
    Raw,
}

pub struct Leaf {
    pub range: Range<usize>,
    pub top: Range<usize>,
    pub kind: LeafKind,
}

pub struct Item {
    pub range: Range<usize>,
    pub first: usize,
    pub depth: usize,
    pub column: usize,
    pub indent: usize,
    pub marker: Marker,
}

#[derive(Default)]
pub struct Reader {
    pub spans: Vec<(Range<usize>, Look, Show)>,
    pub leaves: Vec<Leaf>,
    pub items: Vec<Item>,
    pub quotes: Vec<Range<usize>>,
    pub crossing: Vec<Range<usize>>,
}

fn hex(text: &str) -> Option<u32> {
    let text = text.trim().trim_end_matches(';').trim().strip_prefix('#')?;
    let is_color = text.len() == 6 && text.bytes().all(|byte| byte.is_ascii_hexdigit());
    is_color
        .then(|| u32::from_str_radix(text, 16).ok())
        .flatten()
}

fn open_tag(tag: &str, look: &Look) -> Option<(&'static str, Look)> {
    let mut look = look.clone();
    let lower = tag.to_ascii_lowercase();
    let close = match lower.as_str() {
        "<strong>" | "<b>" => {
            look.bold = true;
            if lower == "<b>" { "</b>" } else { "</strong>" }
        }
        "<em>" | "<i>" => {
            look.italic = true;
            if lower == "<i>" { "</i>" } else { "</em>" }
        }
        "<del>" | "<s>" => {
            look.strike = true;
            if lower == "<s>" { "</s>" } else { "</del>" }
        }
        _ => {
            if let Some(rest) = lower.strip_prefix("<span style=\"color:") {
                (look.color, look.highlight) = (Some(hex(rest.strip_suffix("\">")?)?), None);
                "</span>"
            } else {
                let rest = lower.strip_prefix("<mark style=\"background:")?;
                (look.highlight, look.color) = (Some(hex(rest.strip_suffix("\">")?)?), None);
                "</mark>"
            }
        }
    };
    Some((close, look))
}

fn line_end(text: &str, from: usize) -> usize {
    text[from..].find('\n').map_or(text.len(), |end| from + end)
}

impl Reader {
    pub fn new(source: &str) -> Self {
        let mut reader = Self::default();
        for child in &read_tree(source).children {
            reader.block(child, source, 0, &child.range);
        }
        reader.spans.sort_by_key(|(at, ..)| at.start);
        reader
    }

    fn show(&mut self, at: Range<usize>, look: &Look, show: Show) {
        if !at.is_empty() {
            self.spans.push((at, look.clone(), show));
        }
    }

    fn note_crossing(&mut self, at: Range<usize>, text: &str) {
        if text[at.clone()].contains('\n') {
            self.crossing.push(at);
        }
    }

    fn wrapped(&mut self, node: &Node, look: &Look, text: &str) {
        let at = node.range.clone();
        let first = node.children.first().map_or(at.end, |it| it.range.start);
        let last = node.children.last().map_or(at.end, |it| it.range.end);
        self.show(at.start..first, look, Show::Hidden);
        self.inline(&node.children, look, text);
        self.show(last..at.end, look, Show::Hidden);
        self.note_crossing(at, text);
    }

    fn inline(&mut self, nodes: &[Node], look: &Look, text: &str) {
        let mut index = 0;
        while let Some(node) = nodes.get(index) {
            let at = node.range.clone();
            let mut look = look.clone();
            index += 1;
            match &node.what {
                What::Text(entity) => self.show(at, &look, entity.map_or(Show::Text, Show::Entity)),
                What::Strong => {
                    look.bold = true;
                    self.wrapped(node, &look, text);
                }
                What::Emphasis => {
                    look.italic = true;
                    self.wrapped(node, &look, text);
                }
                What::Strike => {
                    look.strike = true;
                    self.wrapped(node, &look, text);
                }
                What::Code => {
                    let raw = &text[at.clone()];
                    let ticks = raw.len() - raw.trim_start_matches('`').len();
                    let inside = &raw[ticks..raw.len() - ticks];
                    let is_padded = inside.len() > 2
                        && inside.starts_with(' ')
                        && inside.ends_with(' ')
                        && !inside.trim().is_empty();
                    let edge = ticks + usize::from(is_padded);
                    look.code = true;
                    self.show(at.start..at.start + edge, &look, Show::Hidden);
                    self.show(at.start + edge..at.end - edge, &look, Show::Raw);
                    self.show(at.end - edge..at.end, &look, Show::Hidden);
                    self.note_crossing(at, text);
                }
                What::Link(url) if text[at.clone()].starts_with('[') => {
                    let end = node.children.last().map_or(at.start + 1, |it| it.range.end);
                    look.link = Some(Link::read(&text[end..at.end], url));
                    self.wrapped(node, &look, text);
                }
                What::Html => {
                    let pair = open_tag(&text[at.clone()], &look).and_then(|(close, look)| {
                        let end = nodes[index..].iter().position(|node| {
                            node.what == What::Html
                                && text[node.range.clone()].eq_ignore_ascii_case(close)
                        })?;
                        Some((index + end, look))
                    });
                    match pair {
                        Some((end, inner)) => {
                            let last = nodes[end].range.clone();
                            self.show(at.clone(), &inner, Show::Hidden);
                            self.inline(&nodes[index..end], &inner, text);
                            self.show(last.clone(), &inner, Show::Hidden);
                            self.note_crossing(at.start..last.end, text);
                            index = end + 1;
                        }
                        None => self.show(at, &look, Show::Raw),
                    }
                }
                What::Break if text[at.clone()].starts_with('\\') => {
                    self.show(at.start..at.start + 1, &look, Show::Hidden);
                }
                What::Break | What::Check(_) => {}
                _ => self.show(at, &look, Show::Raw),
            }
        }
    }

    fn leaf(&mut self, range: Range<usize>, top: &Range<usize>, kind: LeafKind) {
        self.leaves.push(Leaf {
            range,
            top: top.clone(),
            kind,
        });
    }

    fn inside_item(&mut self, children: &[Node], text: &str, depth: usize, top: &Range<usize>) {
        let mut rest = children;
        while let Some(first) = rest.first() {
            if first.what.is_block() {
                self.block(first, text, depth, top);
                rest = &rest[1..];
            } else {
                let end = rest.iter().position(|node| node.what.is_block());
                let (tight, more) = rest.split_at(end.unwrap_or(rest.len()));
                let last = tight.last().map_or(first.range.end, |it| it.range.end);
                self.leaf(first.range.start..last, top, LeafKind::Paragraph);
                self.inline(tight, &Look::default(), text);
                rest = more;
            }
        }
    }

    fn block(&mut self, node: &Node, text: &str, depth: usize, top: &Range<usize>) {
        let at = node.range.clone();
        match node.what {
            What::Paragraph => {
                self.leaf(at, top, LeafKind::Paragraph);
                self.inline(&node.children, &Look::default(), text);
            }
            What::Heading(_) if text[at.clone()].bytes().all(|byte| byte == b'#') => {
                self.leaf(at, top, LeafKind::Paragraph);
            }
            What::Heading(level) => self.heading(node, level, text, top),
            What::List(begin) => {
                for (index, child) in node.children.iter().enumerate() {
                    self.item(child, begin, index, text, depth, top);
                }
            }
            What::Quote if depth == 0 && !self.is_quoted(&at) => {
                self.quotes.push(at);
                for child in &node.children {
                    self.block(child, text, 0, &child.range);
                }
            }
            What::Fence if depth == 0 => self.leaf(at, top, LeafKind::Fence),
            What::Rule if depth == 0 => self.leaf(at, top, LeafKind::Rule),
            What::Table if depth == 0 => {
                self.leaf(at, top, LeafKind::Table);
                for cell in node.children.iter().flat_map(|row| &row.children) {
                    self.inline(&cell.children, &Look::default(), text);
                }
            }
            _ => self.leaf(at, top, LeafKind::Raw),
        }
    }

    fn is_quoted(&self, at: &Range<usize>) -> bool {
        self.quotes.last().is_some_and(|last| at.start < last.end)
    }

    fn heading(&mut self, node: &Node, level: u8, text: &str, top: &Range<usize>) {
        let at = node.range.clone();
        let line = &text[at.start..line_end(text, at.start).min(at.end)];
        let marks = line.len() - line.trim_start_matches('#').len();
        let rest = &line[marks..];
        let spaces = rest.len() - rest.trim_start().len();
        let first = node.children.first();
        let first = first.map_or(at.start + marks + spaces, |child| child.range.start);
        self.leaf(at.clone(), top, LeafKind::Heading { level, first });
        self.inline(&node.children, &Look::default(), text);
        if let Some(last) = node.children.last()
            && marks > 0
            && text[last.range.end..at.end].contains('#')
        {
            self.show(last.range.end..at.end, &Look::default(), Show::Hidden);
        }
    }

    fn item(
        &mut self,
        node: &Node,
        begin: Option<u64>,
        index: usize,
        text: &str,
        depth: usize,
        top: &Range<usize>,
    ) {
        let mut at = node.range.clone();
        let above = self.items.last().map_or(0, |item| item.first);
        at.start = at.start.max(above).min(at.end);
        let inside = &text[at.clone()];
        let is_before = |char: char| char == '>' || char.is_whitespace();
        at.start += inside.len() - inside.trim_start_matches(is_before).len();
        let end = line_end(text, at.start);
        let line = &text[at.start..end];
        let is_mark = |char: char| char.is_ascii_digit() || "-*+.)".contains(char);
        let digits = line.len() - line.trim_start_matches(|c: char| c.is_ascii_digit()).len();
        let mark = (digits + 1).min(line.find(|c| !is_mark(c)).unwrap_or(line.len()));
        let rest = &line[mark..];
        let gap = rest.len() - rest.trim_start_matches([' ', '\t']).len();
        if gap == 0 && mark == line.len() {
            return;
        }
        let start = text[..at.start].rfind('\n').map_or(0, |end| end + 1);
        let column = columns(&text[start..at.start], 0);
        let after = column + mark;
        let is_wide = columns(&rest[..gap], after) > after + 4;
        let gap = if is_wide { 1 } else { gap };
        let indent = columns(&rest[..gap], after);
        let mut first = at.start + mark + gap;
        let rest = text[first..end].trim_end();
        let is_empty_task = ["[ ]", "[x]", "[X]"].contains(&rest);
        let is_check = |node: &Node| match node.what {
            What::Check(done) => Some(done),
            _ => None,
        };
        let task = node.children.iter().find_map(|node| {
            let nested = node
                .children
                .first()
                .filter(|_| node.what == What::Paragraph);
            is_check(node).or(nested.and_then(is_check))
        });
        let marker = match (task.or(is_empty_task.then_some(rest != "[ ]")), begin) {
            (Some(done), _) => {
                first = (first + 4).min(end);
                Marker::Task(done)
            }
            (None, Some(begin)) => Marker::Number(begin as u32 + index as u32),
            (None, None) => Marker::Bullet,
        };
        self.items.push(Item {
            range: at,
            first,
            depth: depth + 1,
            column,
            indent,
            marker,
        });
        let children = &node.children[..];
        let children = match children.first() {
            Some(first) if is_empty_task => {
                let is_label = |node: &&Node| {
                    !node.what.is_block()
                        || first.what == What::Paragraph && node.range == first.range
                };
                &children[children.iter().take_while(is_label).count()..]
            }
            _ => children,
        };
        self.inside_item(children, text, depth + 1, top);
    }
}

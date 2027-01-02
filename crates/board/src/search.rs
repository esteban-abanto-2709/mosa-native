use std::collections::HashMap;
use std::fs;
use std::ops::Range;
use std::path::Path;
use std::sync::LazyLock;
use std::thread;
use std::time::SystemTime;

use regex::Regex;
use serde_json::Value;
use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

use crate::column::Names;
use crate::image::read_text;
use crate::references::read_shortcut;
use crate::shortcut::is_shortcut;
use crate::synced::is_synced;
use crate::tags::{read_tags, tag_key};
use crate::title::read_titles;
use crate::{
    Cover, Layout, Link, entry_name, is_card, is_image, is_link, normalized, read_color,
    read_cover, takes_tags,
};

const READERS: usize = 16;
const SHORTEST: usize = 2;
const BEFORE: usize = 40;
const AFTER: usize = 90;

static STYLE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?i)(\\?)<(?:span style="color: ?#[0-9a-f]{6};?"|mark style="background: ?#[0-9a-f]{6};?"|/(?:span|mark)|/?(?:strong|em))>"#).unwrap()
});
static MARKDOWN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"- \[[ xX]\] |[#*_`>\[\]]").unwrap());

#[derive(Clone, Debug, PartialEq)]
pub enum Place {
    Card(String),
    Column(String),
    Line(String),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Note,
    Board,
    Shortcut,
    Image,
    Link,
    File,
    Column,
    Line,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Marked {
    pub text: String,
    pub marks: Vec<Range<usize>>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Hit {
    pub place: Place,
    pub kind: Kind,
    pub label: Marked,
    pub around: Option<Marked>,
    pub tags: Vec<String>,
    pub comment: Option<Marked>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct About {
    pub path: Vec<String>,
    pub titles: Vec<String>,
    pub color: Option<u32>,
    pub cover: Option<Cover>,
    pub boards: usize,
    pub cards: usize,
    pub modified: Option<SystemTime>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Group {
    pub about: About,
    pub hits: Vec<Hit>,
}

struct Text {
    shown: String,
    folded: String,
}

struct Entry {
    place: Place,
    kind: Kind,
    label: Text,
    body: Option<Text>,
    tags: Vec<String>,
    comment: Option<Text>,
}

#[derive(Default)]
pub struct Texts {
    boards: Vec<(About, Vec<Entry>)>,
}

impl Text {
    fn new(shown: String) -> Self {
        let folded = fold(&shown).0;
        Self { shown, folded }
    }

    fn mark(&self, wanted: &str) -> Marked {
        Marked {
            marks: find(&self.shown, wanted),
            text: self.shown.clone(),
        }
    }

    fn around(&self, wanted: &str) -> Option<Marked> {
        if wanted.is_empty() || !self.folded.contains(wanted) {
            return None;
        }
        let at = find(&self.shown, wanted).first()?.start;
        let (before, after) = self.shown.split_at(at);
        let start = before.char_indices().rev().take(BEFORE).last();
        let start = start.map_or(at, |(start, _)| start);
        let end = after.char_indices().nth(AFTER);
        let end = end.map_or(self.shown.len(), |(end, _)| at + end);
        let dots = |is_cut| if is_cut { "…" } else { "" };
        let text = [
            dots(start > 0),
            &self.shown[start..end],
            dots(end < self.shown.len()),
        ]
        .concat();
        Some(Marked {
            marks: find(&text, wanted),
            text,
        })
    }
}

impl Texts {
    pub fn read(root: &Path) -> Self {
        let mut texts = Self::read_names(root);
        texts.read_files(root);
        texts
    }

    pub fn read_names(root: &Path) -> Self {
        let mut texts = Self::default();
        let layout = Layout::read(root).unwrap_or_default();
        texts.read_board(root, root, layout, About::default());
        texts
    }

    fn read_files(&mut self, root: &Path) {
        let mut files = Vec::new();
        for (about, entries) in &mut self.boards {
            let mut dir = root.to_path_buf();
            dir.extend(&about.path);
            for entry in entries {
                if entry.is_copy() {
                    continue;
                }
                if let (Kind::Note | Kind::Link, Place::Card(name)) = (entry.kind, &entry.place) {
                    files.push((dir.join(name), entry));
                }
            }
        }
        let share = files.len().div_ceil(READERS).max(1);
        thread::scope(|scope| {
            for files in files.chunks_mut(share) {
                scope.spawn(|| {
                    for (file, entry) in files {
                        entry.body = read_body(file, entry.kind);
                    }
                });
            }
        });
    }

    fn read_board(&mut self, root: &Path, dir: &Path, layout: Layout, mut about: About) {
        let Ok(files) = fs::read_dir(dir) else {
            return;
        };
        let mut files: Vec<_> = files
            .flatten()
            .map(|file| (file.file_name().to_string_lossy().into_owned(), file))
            .filter(|(name, _)| is_card(name))
            .collect();
        files.sort_by(|(a, _), (b, _)| a.cmp(b));
        let mut saved = HashMap::new();
        for card in layout.cards() {
            if let Some(name) = entry_name(card) {
                saved.entry(name).or_insert(card);
            }
        }
        let (mut entries, mut inside) = (Vec::new(), Vec::new());
        let mut names = Names::new();
        for (name, file) in files {
            let id = normalized(&name);
            let card = saved.get(&id).copied();
            let path = file.path();
            let modified = file.metadata().and_then(|file| file.modified()).ok();
            about.modified = about.modified.max(modified);
            let mut title = None;
            if path.is_dir() {
                about.boards += 1;
                let layout = Layout::read(&path).unwrap_or_default();
                title = Some(layout.title().unwrap_or_else(|| name.clone()));
                if file.file_type().is_ok_and(|kind| kind.is_dir()) {
                    let board = About {
                        path: [&about.path[..], std::slice::from_ref(&name)].concat(),
                        titles: { about.titles.iter().chain(&title) }.cloned().collect(),
                        color: card.and_then(read_color),
                        ..About::default()
                    };
                    inside.push((path.clone(), layout, board));
                }
            } else if is_shortcut(&name) {
                title = read_shortcut(&path)
                    .ok()
                    .and_then(|path| read_titles(root, &path).pop());
                about.boards += 1;
            } else {
                about.cards += 1;
            }
            entries.push(read_card(&path, &name, title, card));
            names.insert(id, name);
        }
        let columns = layout.columns(&names).into_iter();
        entries.extend(columns.map(|column| Entry {
            place: Place::Column(column.id),
            kind: Kind::Column,
            label: Text::new(one_line(&column.title)),
            body: None,
            tags: column.tags,
            comment: column.comment.map(Text::new),
        }));
        let lines = layout.lines(&names).into_iter();
        entries.extend(
            lines.filter_map(|line| Entry::written(Place::Line(line.id), Kind::Line, &line.label?)),
        );
        if !about.path.is_empty() {
            about.cover = read_cover(dir);
        }
        self.boards.push((about, entries));
        for (dir, layout, about) in inside {
            self.read_board(root, &dir, layout, about);
        }
    }

    pub(crate) fn synced(&self) -> impl Iterator<Item = (&About, &str)> {
        self.boards.iter().flat_map(|(about, entries)| {
            entries.iter().filter_map(move |entry| match &entry.place {
                Place::Card(name) if is_synced(name) => Some((about, name.as_str())),
                _ => None,
            })
        })
    }

    pub fn board(&self, path: &[String]) -> Option<&About> {
        let mut boards = self.boards.iter().map(|(about, _)| about);
        boards.find(|about| about.path == path)
    }

    pub fn named(&self, typed: &str, home: &str) -> Vec<&About> {
        let wanted = fold(typed.trim()).0;
        let boards = self.boards.iter().map(|(about, _)| about);
        boards
            .filter(|about| {
                let name = about.titles.last().map_or(home, String::as_str);
                fold(name).0.contains(&wanted)
            })
            .collect()
    }

    pub fn tagged(&self, tag: &str) -> Vec<Group> {
        let key = tag_key(tag);
        let has_it = |entry: &&Entry| entry.tags.iter().any(|tag| tag_key(tag) == key);
        self.groups(|entries| {
            let tagged = entries.iter().filter(has_it);
            tagged.map(Entry::with_start).collect()
        })
    }

    pub fn commented(&self, typed: &str) -> Vec<Group> {
        let wanted = fold(typed.trim()).0;
        self.groups(|entries| {
            let hits = entries.iter();
            hits.filter_map(|entry| entry.with_comment(&wanted))
                .collect()
        })
    }

    fn groups(&self, find: impl Fn(&[Entry]) -> Vec<Hit>) -> Vec<Group> {
        let groups = self.boards.iter().map(|(about, entries)| Group {
            about: about.clone(),
            hits: find(entries),
        });
        groups.filter(|group| !group.hits.is_empty()).collect()
    }

    pub fn search(&self, typed: &str) -> Vec<Group> {
        if !is_long_enough(typed) {
            return Vec::new();
        }
        let wanted = fold(typed.trim()).0;
        let in_body = fold(&plain(typed)).0;
        self.groups(|entries| {
            let hits = entries.iter().filter(|entry| !entry.is_copy());
            hits.filter_map(|entry| entry.find(&wanted, &in_body))
                .collect()
        })
    }
}

impl Entry {
    fn is_copy(&self) -> bool {
        matches!(&self.place, Place::Card(name) if is_synced(name))
    }

    fn label(&self, wanted: &str) -> Marked {
        if self.label.shown.is_empty() {
            return Marked {
                text: String::new(),
                marks: Vec::new(),
            };
        }
        self.label.mark(wanted)
    }

    fn with_start(&self) -> Hit {
        let start = |text: &Text| {
            let end = text.shown.char_indices().nth(AFTER);
            match end {
                Some((end, _)) => format!("{}…", &text.shown[..end]),
                None => text.shown.clone(),
            }
        };
        let plain = |text| Marked {
            text,
            marks: Vec::new(),
        };
        Hit {
            place: self.place.clone(),
            kind: self.kind,
            label: self.label(""),
            around: self.body.as_ref().map(start).map(plain),
            tags: Vec::new(),
            comment: None,
        }
    }

    fn with_comment(&self, wanted: &str) -> Option<Hit> {
        let comment = self.comment.as_ref()?;
        let mut texts = [comment, &self.label].into_iter();
        let is_found = texts.any(|text| text.folded.contains(wanted));
        is_found.then(|| Hit {
            place: self.place.clone(),
            kind: self.kind,
            label: self.label(wanted),
            around: None,
            tags: Vec::new(),
            comment: Some(comment.mark(wanted)),
        })
    }

    fn written(place: Place, kind: Kind, text: &str) -> Option<Self> {
        let text = one_line(text);
        (!text.is_empty()).then(|| Self {
            place,
            kind,
            label: Text::new(text),
            body: None,
            tags: Vec::new(),
            comment: None,
        })
    }

    fn find(&self, wanted: &str, in_body: &str) -> Option<Hit> {
        let around = self.body.as_ref().and_then(|body| body.around(in_body));
        let tags = self.tags.iter().filter(|tag| fold(tag).0.contains(wanted));
        let tags: Vec<_> = tags.cloned().collect();
        let is_found = around.is_some() || !tags.is_empty() || self.label.folded.contains(wanted);
        is_found.then(|| Hit {
            place: self.place.clone(),
            kind: self.kind,
            label: self.label(wanted),
            around,
            tags,
            comment: None,
        })
    }
}

pub fn is_long_enough(typed: &str) -> bool {
    fold(typed.trim()).0.chars().count() >= SHORTEST
}

fn read_card(path: &Path, name: &str, title: Option<String>, card: Option<&Value>) -> Entry {
    let kind = if path.is_dir() {
        Kind::Board
    } else if is_shortcut(name) {
        Kind::Shortcut
    } else if is_image(name) {
        Kind::Image
    } else if is_link(name) {
        Kind::Link
    } else if name.to_lowercase().ends_with(".md") || is_synced(name) {
        Kind::Note
    } else {
        Kind::File
    };
    let label = title.unwrap_or_else(|| {
        let stem = Path::new(name).file_stem();
        stem.map_or(name.into(), |stem| stem.to_string_lossy())
            .into_owned()
    });
    let title = card
        .and_then(|card| read_text(card, "title"))
        .filter(|_| kind == Kind::Image);
    Entry {
        place: Place::Card(name.into()),
        kind,
        label: Text::new(label),
        body: title.map(|title| Text::new(one_line(&title))),
        tags: card
            .filter(|_| takes_tags(name))
            .map_or_else(Vec::new, read_tags),
        comment: card
            .and_then(|card| read_text(card, "comment"))
            .map(Text::new),
    }
}

fn read_body(file: &Path, kind: Kind) -> Option<Text> {
    let bytes = fs::read(file).ok()?;
    let text = String::from_utf8_lossy(&bytes);
    let body = if kind == Kind::Link {
        let link = Link::read(&text);
        let parts = [link.title, link.description, link.url];
        let parts: Vec<_> = parts.into_iter().flatten().collect();
        one_line(&parts.join(" · "))
    } else {
        plain(&text)
    };
    (!body.is_empty()).then(|| Text::new(body))
}

fn plain(text: &str) -> String {
    let text = text.trim_start_matches('\u{feff}');
    let text = STYLE.replace_all(text, |tag: &regex::Captures| {
        if tag[1].is_empty() { "" } else { &tag[0] }.to_string()
    });
    one_line(&MARKDOWN.replace_all(&text, ""))
}

fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub(crate) fn fold(text: &str) -> (String, Vec<usize>) {
    let (mut folded, mut starts) = (String::new(), Vec::new());
    for (start, letter) in text.char_indices() {
        let letters = letter.to_lowercase().nfd();
        folded.extend(letters.filter(|letter| !is_combining_mark(*letter)));
        starts.resize(folded.len(), start);
    }
    starts.push(text.len());
    (folded, starts)
}

fn find(text: &str, wanted: &str) -> Vec<Range<usize>> {
    let (folded, starts) = fold(text);
    let (mut found, mut from) = (Vec::new(), 0);
    if wanted.is_empty() {
        return found;
    }
    while let Some(at) = folded.get(from..).and_then(|rest| rest.find(wanted)) {
        let (first, last) = (from + at, from + at + wanted.len() - 1);
        let is_after = |start: &usize| *start > starts[last];
        from = last + starts[last..].iter().position(is_after).unwrap_or(1);
        found.push(starts[first]..starts[from]);
    }
    found
}

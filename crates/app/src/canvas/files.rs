use board::{File, Link};
use gpui_kit::component::{ActiveTheme, Icon};
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::Canvas;
use super::card::{PADDING, Placed};
use super::draw::BORDER;
use super::previews::SHAPE;
use crate::images::{self, Picture};
use crate::note::{LINE_HEIGHT, TEXT_SIZE};
use crate::theme::palette;

const GAP: f64 = 12.0;
const TILE: f64 = 44.0;
const TILE_ICON: f64 = 24.0;
const SMALL_SIZE: f64 = 12.0;
const SMALL_HEIGHT: f64 = 16.0;
const LINK_GAP: f64 = 4.0;
const LINK_ICON: f64 = 14.0;
const MOST_LINES: usize = 2;
pub(super) const FILE_HEIGHT: f64 = TILE + 2.0 * PADDING;
const PROGRAMS: &[&str] = &[
    "action",
    "ade",
    "adp",
    "app",
    "appimage",
    "appinstaller",
    "application",
    "appref-ms",
    "appx",
    "appxbundle",
    "bas",
    "bat",
    "chm",
    "cmd",
    "com",
    "command",
    "cpl",
    "crt",
    "csh",
    "desktop",
    "diagcab",
    "dll",
    "docm",
    "dotm",
    "exe",
    "fxp",
    "gadget",
    "hlp",
    "hta",
    "img",
    "inf",
    "ins",
    "iqy",
    "iso",
    "isp",
    "jar",
    "jnlp",
    "js",
    "jse",
    "ksh",
    "library-ms",
    "lnk",
    "mam",
    "mde",
    "msc",
    "msh",
    "msi",
    "msix",
    "msixbundle",
    "msp",
    "mst",
    "ops",
    "pcd",
    "pif",
    "pl",
    "potm",
    "ppam",
    "ppsm",
    "pptm",
    "prg",
    "ps1",
    "ps1xml",
    "ps2",
    "psc1",
    "psd1",
    "psm1",
    "py",
    "pyc",
    "pyo",
    "pyw",
    "pyz",
    "rb",
    "rdp",
    "reg",
    "run",
    "scf",
    "scpt",
    "scr",
    "sct",
    "search-ms",
    "settingcontent-ms",
    "sh",
    "shb",
    "shs",
    "slk",
    "url",
    "vb",
    "vbe",
    "vbs",
    "vhd",
    "vhdx",
    "website",
    "workflow",
    "ws",
    "wsc",
    "wsf",
    "wsh",
    "xbap",
    "xla",
    "xlam",
    "xll",
    "xlsm",
    "xltm",
];
const UNITS: [&str; 4] = ["B", "KB", "MB", "GB"];

fn extension(name: &str) -> Option<&str> {
    name.rsplit_once('.').map(|(_, extension)| extension)
}

fn runs_programs(name: &str) -> bool {
    let name = name.trim_end_matches(['.', ' ']).to_lowercase();
    extension(&name).is_some_and(|extension| PROGRAMS.contains(&extension))
}

impl Canvas {
    pub(super) fn opens_outside(&self, index: usize) -> bool {
        let card = &self.cards[index];
        card.link.is_some() || card.file.is_some()
    }

    pub(super) fn open_outside(
        &mut self,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let card = &self.cards[index];
        if let Some(link) = &card.link {
            match &link.url {
                Some(url) => cx.open_url(url),
                None => self.warn(
                    "This link has no web address that can be opened.".into(),
                    cx,
                ),
            }
            return;
        }
        let (name, file) = (card.name.clone(), self.folder.join(&card.name));
        if !file.is_file() {
            self.warn(format!("{name} is no longer in the folder."), cx);
            return;
        }
        if !runs_programs(&name) {
            cx.open_with_system(&file);
            return;
        }
        let answer = window.prompt(
            PromptLevel::Warning,
            &format!("{name} can run a program"),
            Some("Open it only if you trust where it came from."),
            &["Cancel", "Open"],
            cx,
        );
        cx.spawn(async move |_, cx| {
            if answer.await == Ok(1) {
                cx.update(|cx| cx.open_with_system(&file));
            }
        })
        .detach();
    }
}

fn icon(name: &str) -> &'static str {
    let extension = extension(name).unwrap_or_default().to_lowercase();
    match extension.as_str() {
        "txt" | "pdf" | "doc" | "docx" | "odt" | "rtf" | "md" | "csv" | "xls" | "xlsx" | "ppt"
        | "pptx" => "icons/file-text.svg",
        "mp3" | "wav" | "ogg" | "flac" | "m4a" => "icons/file-music.svg",
        "mp4" | "mov" | "webm" | "mkv" | "avi" => "icons/file-play.svg",
        "zip" | "rar" | "7z" | "tar" | "gz" => "icons/file-archive.svg",
        _ => "icons/file.svg",
    }
}

pub(super) fn size_label(bytes: u64) -> String {
    let (mut size, mut unit) = (bytes as f64, 0);
    while size >= 1024.0 && unit < UNITS.len() - 1 {
        size /= 1024.0;
        unit += 1;
    }
    let size = (size * 10.0).round() / 10.0;
    format!("{size} {}", UNITS[unit])
}

pub(super) fn about(name: &str, file: &File) -> String {
    let size = size_label(file.size);
    match extension(name) {
        Some(extension) => format!("{} · {size}", extension.to_uppercase()),
        None => size,
    }
}

pub(super) fn paper_box(card: &Placed, zoom: f64, cx: &App) -> Div {
    let scaled = |length: f64| px((length * zoom) as f32);
    let paper = card.paper();
    div()
        .w(scaled(card.width))
        .text_size(scaled(TEXT_SIZE))
        .line_height(scaled(LINE_HEIGHT))
        .rounded(scaled(4.0))
        .border(BORDER)
        .border_color(paper.map_or(cx.theme().border, |paper| paper.color))
        .bg(paper.map_or(cx.theme().background, |paper| paper.color))
        .when_some(paper, |paper_box, paper| paper_box.text_color(paper.ink))
}

pub(super) fn inks(card: &Placed, cx: &App) -> (Hsla, Hsla) {
    match card.paper() {
        Some(paper) => (paper.ink.opacity(0.85), paper.ink.opacity(0.7)),
        None => (cx.theme().muted_foreground, palette(cx).subtle),
    }
}

pub(super) fn draw_file(card: &Placed, file: &File, zoom: f64, cx: &App) -> Div {
    let scaled = |length: f64| px((length * zoom) as f32);
    let (muted, subtle) = inks(card, cx);
    let tile = div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(scaled(TILE))
        .rounded(scaled(5.0))
        .bg(match card.paper() {
            Some(paper) => paper.ink.opacity(0.08),
            None => cx.theme().secondary,
        })
        .child(
            Icon::default()
                .path(icon(&card.name))
                .size(scaled(TILE_ICON))
                .text_color(muted),
        );
    paper_box(card, zoom, cx)
        .flex()
        .items_center()
        .gap(scaled(GAP))
        .p(scaled(PADDING) - BORDER)
        .child(tile)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(
                    div()
                        .truncate()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(card.name.clone()),
                )
                .child(
                    div()
                        .truncate()
                        .text_size(scaled(SMALL_SIZE))
                        .line_height(scaled(SMALL_HEIGHT))
                        .text_color(subtle)
                        .child(about(&card.name, file)),
                ),
        )
}

fn link_title(name: &str, link: &Link) -> String {
    let file = || name.rsplit_once('.').map_or(name, |(base, _)| base).into();
    link.title
        .clone()
        .or_else(|| link.site())
        .unwrap_or_else(file)
}

pub(super) fn draw_link(
    card: &Placed,
    link: &Link,
    picture: Option<Picture>,
    zoom: f64,
    cx: &App,
) -> Div {
    let scaled = |length: f64| px((length * zoom) as f32);
    let (muted, subtle) = inks(card, cx);
    let small = || {
        div()
            .text_size(scaled(SMALL_SIZE))
            .line_height(scaled(SMALL_HEIGHT))
    };
    let title = div()
        .line_clamp(MOST_LINES)
        .text_ellipsis()
        .font_weight(FontWeight::SEMIBOLD)
        .child(link_title(&card.name, link));
    let description = link.description.clone().map(|description| {
        small()
            .line_clamp(MOST_LINES)
            .text_ellipsis()
            .text_color(muted)
            .child(description)
    });
    let site = small()
        .flex()
        .items_center()
        .gap(scaled(LINK_GAP))
        .text_color(subtle)
        .child(
            Icon::default()
                .path("icons/link-2.svg")
                .flex_none()
                .size(scaled(LINK_ICON)),
        )
        .child(
            div()
                .min_w_0()
                .truncate()
                .child(link.site().unwrap_or_else(|| "Invalid link".into())),
        );
    let picture = picture.map(|picture| {
        let shown = div()
            .w_full()
            .h(scaled(card.width / SHAPE))
            .rounded_t(scaled(4.0) - BORDER)
            .bg(cx.theme().secondary);
        match picture {
            Picture::Ready(data) => {
                let image = images::draw_cover(data, scaled(4.0) - BORDER);
                shown.child(image.rounded_b(px(0.)).aspect_ratio(SHAPE as f32))
            }
            _ => shown,
        }
    });
    paper_box(card, zoom, cx)
        .when_some(card.height, |link, height| link.min_h(scaled(height)))
        .overflow_hidden()
        .children(picture)
        .child(
            div()
                .flex()
                .flex_col()
                .gap(scaled(LINK_GAP))
                .p(scaled(PADDING) - BORDER)
                .child(title)
                .children(description)
                .child(site),
        )
}

pub(super) fn guessed_link_height(
    name: &str,
    link: &Link,
    rows: impl Fn(&str, f64) -> usize,
) -> f64 {
    let lines = |text: &str, size| rows(text, size).min(MOST_LINES) as f64;
    let title = lines(&link_title(name, link), TEXT_SIZE) * LINE_HEIGHT;
    let description = link.description.as_ref().map_or(0.0, |description| {
        lines(description, SMALL_SIZE) * SMALL_HEIGHT + LINK_GAP
    });
    title + description + LINK_GAP + SMALL_HEIGHT + 2.0 * PADDING
}

#[cfg(test)]
mod tests {
    use std::prelude::v1::test;

    use super::*;

    #[test]
    fn a_program_hides_behind_no_name() {
        for name in ["a.exe", "a.BAT", "a.pdf.lnk", "a.exe.", "a.ps1 ."] {
            assert!(runs_programs(name), "{name}");
        }
        for name in ["a.pdf", "exe", "a.exe.pdf", "a.mp4", "LICENSE"] {
            assert!(!runs_programs(name), "{name}");
        }
    }

    #[test]
    fn sizes_and_names_are_short() {
        let label = |name: &str, size| about(name, &File { size, loops: false });
        assert_eq!(label("Plan.v2.pdf", 0), "PDF · 0 B");
        assert_eq!(label("LICENSE", 1023), "1023 B");
        assert_eq!(label("a.zip", 1536), "ZIP · 1.5 KB");
        assert_eq!(label("a.mp4", 5 << 40), "MP4 · 5120 GB");
        let mut link = Link::default();
        assert_eq!(link_title("My site.link", &link), "My site");
        link.url = Some("https://www.example.com/a".into());
        assert_eq!(link_title("My site.link", &link), "example.com");
    }
}

use std::borrow::Cow;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use std::{fs, io, mem};

use gpui_kit::component::{ActiveTheme, Theme, ThemeMode};
use gpui_kit::*;
use serde_json::{Value, json};

use crate::i18n::tr;

const SWITCH_KEY: &str = if cfg!(target_os = "macos") {
    "cmd-shift-d"
} else {
    "ctrl-shift-d"
};
const HELD_KEY: Duration = Duration::from_millis(100);

actions!(mosa, [SwitchTheme]);

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Choice {
    Light,
    Dark,
    #[default]
    System,
}

impl Choice {
    pub const ALL: [Self; 3] = [Self::Light, Self::Dark, Self::System];

    pub fn label(self) -> SharedString {
        match self {
            Self::Light => tr!("theme-light"),
            Self::Dark => tr!("theme-dark"),
            Self::System => tr!("theme-system"),
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Self::Light => "light",
            Self::Dark => "dark",
            Self::System => "system",
        }
    }
}

struct Chosen {
    choice: Choice,
    file: Option<PathBuf>,
    saving: Task<()>,
    pressed_at: Option<Instant>,
}

impl Global for Chosen {}

pub struct Palette {
    pub page: Hsla,
    pub side: Hsla,
    pub panel: Hsla,
    pub text: Hsla,
    pub muted: Hsla,
    pub rule: Hsla,
    pub button: Hsla,
    pub button_edge: Hsla,
    pub hover: Hsla,
    pub accent: Hsla,
    pub error: Hsla,
    pub canvas: Hsla,
    pub canvas_dot: Hsla,
    pub focus: Hsla,
    pub shade: Hsla,
    pub subtle: Hsla,
    pub placeholder: Hsla,
    pub tool_paper: Hsla,
    pub tool_strip: Hsla,
    pub tool_head: Hsla,
    pub tool_grid: Hsla,
    pub tool_mark: Hsla,
    pub tool_name: Hsla,
    pub tool_tile: Hsla,
    pub tool_tile_open: Hsla,
    pub tool_rule: Hsla,
    pub tool_shadow: Hsla,
    pub tool_lift: Hsla,
    pub tint: Hsla,
    pub track: Hsla,
    pub can: Hsla,
    pub can_shade: Hsla,
    pub box_fill: Hsla,
    pub box_edge: Hsla,
    pub line: Hsla,
    pub line_ink: Hsla,
    pub found: Hsla,
    pub note_rule: Hsla,
    pub link: Hsla,
    pub callout: Hsla,
    pub callout_icon: Hsla,
    pub checkbox: Hsla,
    pub checked: Hsla,
}

pub const HEADING_FONT: &str = "Source Serif 4";
const HEADING_FILE: &[u8] = include_bytes!("../assets/SourceSerif4-Semibold.ttf");
pub const BOARD: u32 = 0xa6dba0;
const BOARD_INK: u32 = 0x25402a;
const DARK: f32 = 0.179;
const DARK_TAG: f32 = 0.32;
const SLATE: u32 = 0x323b4a;
const READABLE: f32 = 4.5;
pub const LOGO: u32 = 0x5882f8;
pub const LOGO_MARK: Hsla = white();
pub const KNOB: Hsla = white();
pub const KNOB_INK: u32 = SLATE;
pub const SCRIM: Hsla = black();
pub const EMPTY_SWATCH: u32 = 0xd5d9de;
pub const TOOL_TEAL: u32 = 0x318295;
pub const TOOL_PINK: u32 = 0xe15678;
pub const TOOL_NONE: u32 = 0xc8161d;
pub const CLOSE: u32 = 0xc42b1c;
const PRIMARY: u32 = 0x4169e1;
const PRIMARY_HOVER: u32 = 0x3559c7;
const FOCUS: u32 = 0x4b9cf5;
const DANGER: u32 = 0xe04a4a;
const DANGER_HOVER: u32 = 0xc93d3d;

pub fn palette(cx: &App) -> Palette {
    if cx.theme().is_dark() {
        Palette {
            page: rgb(0x1d1d1d).into(),
            side: rgb(0x282828).into(),
            panel: rgb(0x282828).into(),
            text: rgb(0xf2f2f2).into(),
            muted: rgb(0xbcbcbc).into(),
            rule: rgb(0x3d3d3d).into(),
            button: rgb(0x3d3d3d).into(),
            button_edge: rgb(0x4e4e4e).into(),
            hover: rgba(0xffffff14).into(),
            accent: rgb(0x333333).into(),
            error: rgb(0xfb7051).into(),
            canvas: rgb(0x1d1d1d).into(),
            canvas_dot: rgb(0x333333).into(),
            focus: rgb(FOCUS).into(),
            shade: black(),
            subtle: rgb(0x808080).into(),
            placeholder: rgb(0xa3a3a3).into(),
            tool_paper: rgb(0x3d3d3d).into(),
            tool_strip: rgb(0x333333).into(),
            tool_head: rgb(0x4d4d4d).into(),
            tool_grid: white().opacity(0.1),
            tool_mark: rgb(0xe6e6e6).into(),
            tool_name: rgba(0xffffff80).into(),
            tool_tile: rgba(0xffffff1a).into(),
            tool_tile_open: rgba(0xffffff26).into(),
            tool_rule: rgba(0xffffff14).into(),
            tool_shadow: rgba(0x00000040).into(),
            tool_lift: rgba(0x00000033).into(),
            tint: rgba(0x0000001f).into(),
            track: rgb(0x414141).into(),
            can: rgb(0x4d4d4d).into(),
            can_shade: rgb(0x333333).into(),
            box_fill: rgba(0xc8c8dc14).into(),
            box_edge: rgba(0xc8c8dccc).into(),
            line: rgb(0xcccccc).into(),
            line_ink: rgb(0x282828).into(),
            found: rgb(0x6b5900).into(),
            note_rule: rgb(0x4e4e4e).into(),
            link: rgb(0xfb7051).into(),
            callout: rgb(0x3d3d3d).into(),
            callout_icon: rgb(0xe0a030).into(),
            checkbox: rgb(0xf2f2f2).into(),
            checked: rgb(0x4e4e4e).into(),
        }
    } else {
        Palette {
            page: rgb(0xffffff).into(),
            side: rgb(0xebedee).into(),
            panel: rgb(0xf7f8f9).into(),
            text: rgb(0x323b4a).into(),
            muted: rgb(0x5f6672).into(),
            rule: rgb(0xe3e5e8).into(),
            button: rgb(0xffffff).into(),
            button_edge: rgb(0xd5d9de).into(),
            hover: rgba(0x0000000f).into(),
            accent: rgb(0xf1f2f4).into(),
            error: rgb(0xc2410c).into(),
            canvas: rgb(0xebedee).into(),
            canvas_dot: rgb(0xc4c8ce).into(),
            focus: rgb(FOCUS).into(),
            shade: rgb(0x1b2536).into(),
            subtle: rgb(0x8d929a).into(),
            placeholder: rgb(0xa3a9b2).into(),
            tool_paper: white(),
            tool_strip: rgb(0xf3f3f4).into(),
            tool_head: rgb(0xd1d3d6).into(),
            tool_grid: rgba(0x1b25361a).into(),
            tool_mark: rgb(0x48505e).into(),
            tool_name: rgba(0x00000099).into(),
            tool_tile: rgba(0x0000000d).into(),
            tool_tile_open: rgba(0x0000001c).into(),
            tool_rule: rgba(0x00000014).into(),
            tool_shadow: rgba(0x333d4e4d).into(),
            tool_lift: rgba(0x333d4e33).into(),
            tint: rgba(0x0000000a).into(),
            track: rgb(0xe6e8eb).into(),
            can: rgb(0xbbbec3).into(),
            can_shade: rgb(0xa3a7ae).into(),
            box_fill: rgba(0x0059dc14).into(),
            box_edge: rgba(0x0059dccc).into(),
            line: rgb(0x323b4a).into(),
            line_ink: white(),
            found: rgb(0xffe270).into(),
            note_rule: rgb(0xd5d9de).into(),
            link: rgb(0xe85d1f).into(),
            callout: rgb(0xfff4d6).into(),
            callout_icon: rgb(0xc98a00).into(),
            checkbox: rgb(0x4b5059).into(),
            checked: rgb(0xc5c9cf).into(),
        }
    }
}

#[derive(Clone, Copy)]
pub struct Paper {
    pub color: Hsla,
    pub ink: Hsla,
}

impl Paper {
    pub fn new(color: u32) -> Self {
        Self {
            color: rgb(color).into(),
            ink: rgb(readable_on(color)).into(),
        }
    }
}

fn readable_on(color: u32) -> u32 {
    let light = luminance(color) + 0.05;
    let is_readable = |ink: &u32| {
        let ink = luminance(*ink) + 0.05;
        light.max(ink) / light.min(ink) >= READABLE
    };
    [SLATE, 0xffffff]
        .into_iter()
        .find(is_readable)
        .unwrap_or(0x000000)
}

pub fn ink_on(color: u32) -> Hsla {
    if luminance(color) < DARK {
        white()
    } else {
        rgb(BOARD_INK).into()
    }
}

pub fn tag_ink(color: u32) -> Hsla {
    if luminance(color) < DARK_TAG {
        white()
    } else {
        rgb(SLATE).into()
    }
}

fn luminance(color: u32) -> f32 {
    let light = |shift: u32| {
        let part = ((color >> shift) & 0xff) as f32 / 255.;
        if part <= 0.04045 {
            part / 12.92
        } else {
            ((part + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * light(16) + 0.7152 * light(8) + 0.0722 * light(0)
}

pub fn add_fonts(cx: &App) {
    let fonts = vec![Cow::Borrowed(HEADING_FILE)];
    if let Err(error) = cx.text_system().add_fonts(fonts) {
        eprintln!("The font of the headings could not be loaded: {error}");
    }
}

pub fn default_file() -> Option<PathBuf> {
    Some(dirs::data_local_dir()?.join("mosa-native/theme.json"))
}

fn read(file: &Path) -> Choice {
    let bytes = fs::read(file).unwrap_or_default();
    let saved: Value = serde_json::from_slice(&bytes).unwrap_or_default();
    let is_saved = |choice: &Choice| saved["theme"] == choice.key();
    Choice::ALL.into_iter().find(is_saved).unwrap_or_default()
}

fn save(file: &Path, choice: Choice) -> io::Result<()> {
    if let Some(dir) = file.parent() {
        fs::create_dir_all(dir)?;
    }
    let bytes = serde_json::to_vec_pretty(&json!({ "theme": choice.key() }))?;
    board::write_file(file, &bytes)
}

pub fn init(file: Option<PathBuf>, cx: &mut App) {
    cx.set_global(Chosen {
        choice: file.as_deref().map(read).unwrap_or_default(),
        file,
        saving: Task::ready(()),
        pressed_at: None,
    });
    cx.bind_keys([KeyBinding::new(SWITCH_KEY, SwitchTheme, None)]);
    cx.on_action(|_: &SwitchTheme, cx| switch(cx));
    cx.on_app_quit(|cx| mem::replace(&mut cx.global_mut::<Chosen>().saving, Task::ready(())))
        .detach();
}

pub fn choice(cx: &App) -> Choice {
    cx.try_global::<Chosen>()
        .map_or(Choice::default(), |chosen| chosen.choice)
}

fn switch(cx: &mut App) {
    let now = cx.background_executor().now();
    let before = cx.global_mut::<Chosen>().pressed_at.replace(now);
    if before.is_some_and(|before| now - before < HELD_KEY) {
        return;
    }
    let choice = if cx.theme().is_dark() {
        Choice::Light
    } else {
        Choice::Dark
    };
    choose(choice, cx);
}

pub fn choose(choice: Choice, cx: &mut App) {
    let executor = cx.background_executor().clone();
    let chosen = cx.global_mut::<Chosen>();
    chosen.choice = choice;
    if let Some(file) = chosen.file.clone() {
        let before = mem::replace(&mut chosen.saving, Task::ready(()));
        chosen.saving = executor.spawn(async move {
            before.await;
            if let Err(error) = save(&file, choice) {
                eprintln!("The theme could not be saved: {error}");
            }
        });
    }
    apply(None, cx);
}

pub fn follow(window: &mut Window, cx: &mut App) {
    apply(Some(window), cx);
    window
        .observe_window_appearance(|window, cx| apply(Some(window), cx))
        .detach();
}

fn apply(window: Option<&mut Window>, cx: &mut App) {
    let (mode, forced) = match choice(cx) {
        Choice::Light => (Some(ThemeMode::Light), Some(WindowAppearance::Light)),
        Choice::Dark => (Some(ThemeMode::Dark), Some(WindowAppearance::Dark)),
        Choice::System => (None, None),
    };
    cx.set_window_appearance(forced);
    match mode {
        Some(mode) => Theme::change(mode, window, cx),
        None => Theme::sync_system_appearance(window, cx),
    }
    let palette = palette(cx);
    let is_dark = cx.theme().is_dark();
    Theme::update(cx, |theme| {
        theme.radius = px(5.);
        let (surface, canvas) = if is_dark {
            (palette.side, palette.page)
        } else {
            (palette.page, palette.side)
        };
        let colors = &mut theme.colors;
        colors.background = surface;
        colors.popover = surface;
        colors.muted = canvas;
        colors.foreground = palette.text;
        colors.popover_foreground = palette.text;
        colors.caret = palette.text;
        colors.muted_foreground = palette.muted;
        colors.border = palette.rule;
        colors.input = palette.button_edge;
        colors.secondary = if is_dark {
            palette.button
        } else {
            palette.accent
        };
        colors.secondary_foreground = palette.text;
        colors.accent = palette.accent;
        colors.accent_foreground = palette.text;
        colors.ring = rgb(FOCUS).into();
        colors.danger = rgb(DANGER).into();
        colors.danger_foreground = white();
        colors.button = palette.button;
        colors.button_foreground = palette.text;
        colors.button_hover = palette.button.blend(palette.hover);
        colors.button_active = colors.button_hover;
        colors.button_danger = rgb(DANGER).into();
        colors.button_danger_foreground = white();
        colors.button_danger_hover = rgb(DANGER_HOVER).into();
        colors.button_danger_active = rgb(DANGER_HOVER).into();
        colors.button_primary = rgb(PRIMARY).into();
        colors.button_primary_foreground = white();
        colors.button_primary_hover = rgb(PRIMARY_HOVER).into();
        colors.button_primary_active = rgb(PRIMARY_HOVER).into();
    });
}

#[cfg(test)]
mod tests {
    use std::prelude::v1::test;

    use super::*;

    #[test]
    fn the_choice_is_read_as_it_was_saved() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("data/theme.json");
        assert_eq!(read(&file), Choice::System);
        for choice in Choice::ALL {
            save(&file, choice).unwrap();
            assert_eq!(read(&file), choice);
        }
        for damaged in ["{", "[]", "{\"theme\": 3}", "{\"theme\": \"red\"}", ""] {
            fs::write(&file, damaged).unwrap();
            assert_eq!(read(&file), Choice::System, "{damaged}");
        }
    }

    #[test]
    fn text_is_readable_on_every_color() {
        let steps = || (0..=255).step_by(5);
        for (r, g, b) in
            steps().flat_map(|r| steps().flat_map(move |g| steps().map(move |b| (r, g, b))))
        {
            let color = r << 16 | g << 8 | b;
            let (paper, ink) = (
                luminance(color) + 0.05,
                luminance(readable_on(color)) + 0.05,
            );
            assert!(paper.max(ink) / paper.min(ink) >= READABLE, "{color:06x}");
        }
        assert_eq!(readable_on(0xffe08a), SLATE);
        assert_eq!(readable_on(0x5f6672), 0xffffff);
    }
}

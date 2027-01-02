mod audio;

use std::collections::HashMap;
use std::time::Duration;

use board::File;
use gpui_kit::component::ActiveTheme;
use gpui_kit::prelude::*;
use gpui_kit::*;

use self::audio::{Sound, Speaker, clock};
use super::Canvas;
use super::card::Placed;
use super::files::{about, inks, paper_box};
use super::mouse::Action;
use crate::i18n::tr;
use crate::theme::palette;

pub(super) const WIDTH: f64 = 338.0;
pub(super) const MIN_WIDTH: f64 = 240.0;
pub(super) const HEIGHT: f64 = BAR_HEIGHT + STRIP_HEIGHT;
const BAR_HEIGHT: f64 = 50.0;
const STRIP_HEIGHT: f64 = 90.0;
const BUTTON: f64 = 32.0;
const ICON: f64 = 16.0;
const TRACK: f64 = 4.0;
const TICK: Duration = Duration::from_millis(100);

const PLAY: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 256 256"><path d="M240,128a15.74,15.74,0,0,1-7.6,13.51L88.32,229.65a16,16,0,0,1-16.2.3A15.86,15.86,0,0,1,64,216.13V39.87a15.86,15.86,0,0,1,8.12-13.82,16,16,0,0,1,16.2.3L232.4,114.49A15.74,15.74,0,0,1,240,128Z"/></svg>"##;
const PAUSE: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 256 256"><path d="M216,48V208a16,16,0,0,1-16,16H160a16,16,0,0,1-16-16V48a16,16,0,0,1,16-16h40A16,16,0,0,1,216,48ZM96,32H56A16,16,0,0,0,40,48V208a16,16,0,0,0,16,16H96a16,16,0,0,0,16-16V48A16,16,0,0,0,96,32Z"/></svg>"##;
const LOUD: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 256 256"><path d="M160,32.25V223.69a8.29,8.29,0,0,1-3.91,7.18,8,8,0,0,1-9-.56l-65.57-51A4,4,0,0,1,80,176.16V79.84a4,4,0,0,1,1.55-3.15l65.57-51a8,8,0,0,1,10,.16A8.27,8.27,0,0,1,160,32.25ZM60,80H32A16,16,0,0,0,16,96v64a16,16,0,0,0,16,16H60a4,4,0,0,0,4-4V84A4,4,0,0,0,60,80Zm126.77,20.84a8,8,0,0,0-.72,11.3,24,24,0,0,1,0,31.72,8,8,0,1,0,12,10.58,40,40,0,0,0,0-52.88A8,8,0,0,0,186.74,100.84Zm40.89-26.17a8,8,0,1,0-11.92,10.66,64,64,0,0,1,0,85.34,8,8,0,1,0,11.92,10.66,80,80,0,0,0,0-106.66Z"/></svg>"##;
const SILENT: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 256 256"><path d="M245.66,146.34a8,8,0,0,1-11.32,11.32L216,139.31l-18.34,18.35a8,8,0,0,1-11.32-11.32L204.69,128l-18.35-18.34a8,8,0,0,1,11.32-11.32L216,116.69l18.34-18.35a8,8,0,0,1,11.32,11.32L227.31,128ZM60,80H32A16,16,0,0,0,16,96v64a16,16,0,0,0,16,16H60a4,4,0,0,0,4-4V84A4,4,0,0,0,60,80Zm97.15-54.15a8,8,0,0,0-10-.16l-65.57,51A4,4,0,0,0,80,79.84v96.32a4,4,0,0,0,1.55,3.15l65.57,51a8,8,0,0,0,9,.56,8.29,8.29,0,0,0,3.91-7.18V32.25A8.27,8.27,0,0,0,157.12,25.85Z"/></svg>"##;
const NOTE: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 256 256"><path d="M210.3,56.34l-80-24A8,8,0,0,0,120,40V148.26A48,48,0,1,0,136,184V98.75l69.7,20.91A8,8,0,0,0,216,112V64A8,8,0,0,0,210.3,56.34Z"/></svg>"##;
const PAGE: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 40" fill="none" stroke="#000" stroke-width="1.5" stroke-linejoin="round"><path d="M1 1h21l9 9v29H1zM22 1v9h9"/></svg>"##;

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Slider {
    Position,
    Volume,
}

struct Track {
    size: u64,
    length: Option<Duration>,
    is_broken: bool,
    position: Duration,
    volume: f32,
    is_muted: bool,
    slid: Option<f64>,
    sound: Option<Sound>,
    starting: Option<Task<()>>,
    bar: Bounds<Pixels>,
    volume_bar: Bounds<Pixels>,
    shows_volume: bool,
    _reading: Task<()>,
}

impl Track {
    fn is_playing(&self) -> bool {
        self.sound.is_some() || self.starting.is_some()
    }

    fn stop(&mut self) {
        self.starting = None;
        if let Some(sound) = self.sound.take() {
            self.position = sound.position();
        }
    }

    fn loudness(&self) -> f32 {
        if self.is_muted { 0.0 } else { self.volume }
    }

    fn shown_position(&self) -> Duration {
        let length = self.length.unwrap_or_default();
        match self.slid {
            Some(part) => length.mul_f64(part),
            None if length.is_zero() => self.position,
            None => self.position.min(length),
        }
    }

    fn part(&self) -> f64 {
        let length = self.length.unwrap_or_default().as_secs_f64();
        if length > 0.0 {
            self.shown_position().as_secs_f64() / length
        } else {
            0.0
        }
    }
}

#[derive(Default)]
pub(super) struct Players {
    tracks: HashMap<String, Track>,
    speakers: Vec<Speaker>,
    ticking: Option<Task<()>>,
}

impl Players {
    pub(super) fn is_settled(&self) -> bool {
        let mut tracks = self.tracks.values();
        tracks.all(|track| track.is_broken || track.length.is_some())
    }

    pub(super) fn forget(&mut self, name: &str) {
        self.tracks.remove(name);
    }
}

impl Canvas {
    pub fn silence(&mut self) {
        self.players = Players::default();
    }

    pub(super) fn is_player(&self, card: &Placed) -> bool {
        let track = self.players.tracks.get(&card.name);
        card.is_audio() && track.is_none_or(|track| !track.is_broken)
    }

    pub(super) fn read_tracks(&mut self, cx: &mut Context<Self>) {
        let sizes = self.cards.iter().filter(|card| card.is_audio());
        let sizes = sizes.filter_map(|card| Some((&card.name, card.file?.size)));
        let sizes: HashMap<_, _> = sizes.collect();
        let is_same = |name: &String, track: &mut Track| sizes.get(name) == Some(&track.size);
        self.players.tracks.retain(is_same);
        let is_new = |card: &&Placed| {
            let is_seen = !card.is_hidden() && self.is_near(&card.drawn_or_guessed_area());
            is_seen && card.is_audio() && !self.players.tracks.contains_key(&card.name)
        };
        let new = self.cards.iter().filter(is_new);
        let new: Vec<_> = new
            .filter_map(|card| Some((card.name.clone(), card.file?.size)))
            .collect();
        for (name, size) in new {
            let (file, read) = (self.folder.join(&name), name.clone());
            let reading = cx.background_spawn(async move { audio::length(&file) });
            let reading = cx.spawn(async move |this, cx| {
                let length = reading.await;
                let _ = this.update(cx, |this, cx| {
                    if let Some(track) = this.players.tracks.get_mut(&read) {
                        (track.length, track.is_broken) = (length, length.is_none());
                    }
                    cx.notify();
                });
            });
            let track = Track {
                size,
                length: None,
                is_broken: false,
                position: Duration::ZERO,
                volume: 1.0,
                is_muted: false,
                slid: None,
                sound: None,
                starting: None,
                bar: Bounds::default(),
                volume_bar: Bounds::default(),
                shows_volume: false,
                _reading: reading,
            };
            self.players.tracks.insert(name, track);
        }
    }

    fn toggle_play(&mut self, name: &str, cx: &mut Context<Self>) {
        let Some(track) = self.players.tracks.get_mut(name) else {
            return;
        };
        if track.is_playing() {
            track.stop();
        } else {
            self.start_sound(name, cx);
        }
        cx.notify();
    }

    fn start_sound(&mut self, name: &str, cx: &mut Context<Self>) {
        let mixer = self.players.speakers.last().map(Speaker::mixer);
        let Some(track) = self.players.tracks.get_mut(name) else {
            return;
        };
        track.sound = None;
        let (file, from) = (self.folder.join(name), track.position);
        let (name, volume) = (name.to_string(), track.loudness());
        let starting = cx.background_spawn(async move {
            let (speaker, mixer) = match mixer {
                Some(mixer) => (None, mixer),
                None => {
                    let speaker = Speaker::open().map_err(|error| {
                        String::from(tr!("player-failed", error = error.to_string()))
                    })?;
                    let mixer = speaker.mixer();
                    (Some(speaker), mixer)
                }
            };
            let sound = audio::play(&mixer, &file, from, volume);
            Ok::<_, String>((speaker, sound))
        });
        track.starting = Some(cx.spawn(async move |this, cx| {
            let started = starting.await;
            let _ = this.update(cx, |this, cx| {
                let Some(track) = this.players.tracks.get_mut(&name) else {
                    return;
                };
                track.starting = None;
                match started {
                    Ok((speaker, Ok(sound))) => {
                        sound.set_volume(track.loudness());
                        track.sound = Some(sound);
                        this.players.speakers.extend(speaker);
                        this.tick(cx);
                    }
                    Ok((_, Err(error))) => {
                        this.warn(
                            tr!("player-file-failed", file = name, error = error.to_string()),
                            cx,
                        );
                    }
                    Err(problem) => this.warn(problem, cx),
                }
                cx.notify();
            });
        }));
    }

    fn tick(&mut self, cx: &mut Context<Self>) {
        if self.players.ticking.is_some() {
            return;
        }
        self.players.ticking = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(TICK).await;
                let goes_on = this.update(cx, Self::follow_sounds);
                if !goes_on.unwrap_or(false) {
                    return;
                }
            }
        }));
    }

    fn follow_sounds(&mut self, cx: &mut Context<Self>) -> bool {
        let is_lost = self.players.speakers.iter().any(Speaker::is_lost);
        let mut again = Vec::new();
        for (name, track) in &mut self.players.tracks {
            if is_lost {
                track.stop();
            }
            let Some(sound) = &track.sound else {
                continue;
            };
            if sound.is_over() {
                (track.sound, track.position) = (None, Duration::ZERO);
                again.push(name.clone());
            } else {
                track.position = sound.position();
            }
        }
        again.retain(|name| {
            let card = self.index_of(name).map(|index| &self.cards[index]);
            card.is_some_and(|card| card.place.loops)
        });
        for name in again {
            self.start_sound(&name, cx);
        }
        if is_lost {
            self.warn(tr!("player-lost"), cx);
        }
        let goes_on = self.players.tracks.values().any(Track::is_playing);
        if !goes_on || is_lost {
            self.players.speakers.clear();
        }
        if !goes_on {
            self.players.ticking = None;
        }
        cx.notify();
        goes_on
    }

    fn slide(
        &mut self,
        name: &str,
        slider: Slider,
        event: &MouseDownEvent,
        cx: &mut Context<Self>,
    ) {
        let action = Action::Slide(name.into(), slider);
        self.start_drag(event, action);
        self.follow_slider(name, slider, event.position);
        cx.notify();
    }

    pub(super) fn follow_slider(&mut self, name: &str, slider: Slider, at: Point<Pixels>) {
        let Some(track) = self.players.tracks.get_mut(name) else {
            return;
        };
        let part = |from: Pixels, size: Pixels| {
            let part = f64::from(from) / f64::from(size).max(1.0);
            part.clamp(0.0, 1.0)
        };
        match slider {
            Slider::Position => {
                let has_length = track.length.is_some_and(|length| !length.is_zero());
                let part = part(at.x - track.bar.left(), track.bar.size.width);
                track.slid = has_length.then_some(part);
            }
            Slider::Volume => {
                let bar = track.volume_bar;
                track.volume = part(bar.bottom() - at.y, bar.size.height) as f32;
                track.is_muted = false;
                if let Some(sound) = &track.sound {
                    sound.set_volume(track.volume);
                }
            }
        }
    }

    pub(super) fn drop_slider(&mut self, name: &str, cx: &mut Context<Self>) {
        let Some(track) = self.players.tracks.get_mut(name) else {
            return;
        };
        if track.slid.is_some() {
            let position = track.shown_position();
            (track.slid, track.position) = (None, position);
            if track.is_playing() {
                self.start_sound(name, cx);
            }
        }
        cx.notify();
    }

    fn toggle_mute(&mut self, name: &str, cx: &mut Context<Self>) {
        let Some(track) = self.players.tracks.get_mut(name) else {
            return;
        };
        if track.loudness() > 0.0 {
            track.is_muted = true;
        } else {
            track.is_muted = false;
            if track.volume == 0.0 {
                track.volume = 1.0;
            }
        }
        if let Some(sound) = &track.sound {
            sound.set_volume(track.loudness());
        }
        cx.notify();
    }

    fn show_volume(&mut self, name: &str, shows: bool, cx: &mut Context<Self>) {
        let is_sliding = self
            .drag
            .as_ref()
            .is_some_and(|drag| matches!(drag.action, Action::Slide(..)));
        if let Some(track) = self.players.tracks.get_mut(name)
            && (shows || !is_sliding)
        {
            track.shows_volume = shows;
            cx.notify();
        }
    }

    fn measure_slider(
        &self,
        name: &str,
        slider: Slider,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let (this, name) = (cx.entity(), name.to_string());
        let measure = move |bounds, _: &mut Window, cx: &mut App| {
            this.update(cx, |this, _| {
                if let Some(track) = this.players.tracks.get_mut(&name) {
                    match slider {
                        Slider::Position => track.bar = bounds,
                        Slider::Volume => track.volume_bar = bounds,
                    }
                }
            });
        };
        canvas(measure, |_, _, _, _| {}).absolute().size_full()
    }

    fn render_mute(&self, name: &str, is_silent: bool, cx: &Context<Self>) -> Stateful<Div> {
        let zoom = self.view.zoom;
        let scaled = |length: f64| px((length * zoom) as f32);
        let (muted, name) = (cx.theme().muted_foreground, name.to_string());
        div()
            .id("mute")
            .role(Role::Button)
            .aria_label(if is_silent {
                tr!("player-unmute")
            } else {
                tr!("player-mute")
            })
            .flex_none()
            .py(scaled(8.0))
            .cursor_pointer()
            .on_click(cx.listener(move |this, _, _, cx| this.toggle_mute(&name, cx)))
            .child(
                svg()
                    .data(if is_silent { SILENT } else { LOUD })
                    .size(scaled(ICON))
                    .text_color(muted),
            )
    }

    fn render_volume(
        &self,
        name: &str,
        track: &Track,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let zoom = self.view.zoom;
        let scaled = |length: f64| px((length * zoom) as f32);
        let is_silent = track.loudness() == 0.0;
        let open = track.shows_volume.then(|| {
            let (slid, left) = (name.to_string(), name.to_string());
            let colors = palette(cx);
            let shadow = BoxShadow::new(px(0.), px(1.), colors.shade.opacity(0.25));
            let slider = div()
                .id("volume")
                .role(Role::Slider)
                .aria_label(tr!("player-volume"))
                .relative()
                .flex()
                .justify_center()
                .w(scaled(24.0))
                .h(scaled(80.0))
                .cursor_pointer()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, event, _, cx| {
                        cx.stop_propagation();
                        this.slide(&slid, Slider::Volume, event, cx);
                    }),
                )
                .child(self.measure_slider(name, Slider::Volume, cx))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .justify_end()
                        .w(scaled(TRACK))
                        .h_full()
                        .rounded_full()
                        .bg(colors.track)
                        .child(
                            div()
                                .w_full()
                                .h(relative(track.loudness()))
                                .rounded_full()
                                .bg(cx.theme().muted_foreground),
                        ),
                );
            let popover = div()
                .id("volume-popover")
                .absolute()
                .bottom_0()
                .left(scaled(-8.0))
                .w(scaled(32.0))
                .flex()
                .flex_col()
                .items_center()
                .occlude()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_hover(cx.listener(move |this, is_over: &bool, _, cx| {
                    if !is_over {
                        this.show_volume(&left, false, cx);
                    }
                }))
                .child(
                    div()
                        .px(scaled(4.0))
                        .py(scaled(12.0))
                        .rounded(scaled(3.0))
                        .bg(cx.theme().background)
                        .shadow(vec![shadow.blur_radius(px(6.))])
                        .child(slider),
                )
                .child(self.render_mute(name, is_silent, cx));
            deferred(popover)
        });
        let entered = name.to_string();
        div()
            .id("volume-button")
            .relative()
            .flex_none()
            .on_hover(cx.listener(move |this, is_over: &bool, _, cx| {
                if *is_over {
                    this.show_volume(&entered, true, cx);
                }
            }))
            .child(self.render_mute(name, is_silent, cx))
            .children(open)
    }

    fn render_position(
        &self,
        name: &str,
        track: &Track,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let zoom = self.view.zoom;
        let scaled = |length: f64| px((length * zoom) as f32);
        let slid = name.to_string();
        div()
            .id("position")
            .role(Role::Slider)
            .aria_label(tr!("player-position"))
            .relative()
            .flex()
            .flex_1()
            .min_w_0()
            .items_center()
            .h(scaled(24.0))
            .cursor_pointer()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event, _, cx| {
                    cx.stop_propagation();
                    this.slide(&slid, Slider::Position, event, cx);
                }),
            )
            .child(self.measure_slider(name, Slider::Position, cx))
            .child(
                div()
                    .w_full()
                    .h(scaled(TRACK))
                    .rounded_full()
                    .bg(palette(cx).track)
                    .child(
                        div()
                            .h_full()
                            .w(relative(track.part() as f32))
                            .rounded_full()
                            .bg(cx.theme().muted_foreground),
                    ),
            )
    }

    pub(super) fn render_player(&self, card: &Placed, file: &File, cx: &Context<Self>) -> Div {
        let zoom = self.view.zoom;
        let scaled = |length: f64| px((length * zoom) as f32);
        let (muted, subtle) = inks(card, cx);
        let track = self.players.tracks.get(&card.name);
        let controls = track.map(|track| {
            let (is_playing, name) = (track.is_playing(), card.name.clone());
            let length = track.length.unwrap_or_default();
            let button = div()
                .id("play")
                .role(Role::Button)
                .aria_label(if is_playing {
                    tr!("player-pause")
                } else {
                    tr!("player-play")
                })
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .size(scaled(BUTTON))
                .rounded_full()
                .cursor_pointer()
                .bg(cx.theme().muted_foreground)
                .hover(|button| button.bg(cx.theme().foreground))
                .on_click(cx.listener(move |this, _, _, cx| this.toggle_play(&name, cx)))
                .child(
                    svg()
                        .data(if is_playing { PAUSE } else { PLAY })
                        .size(scaled(ICON))
                        .text_color(cx.theme().background),
                );
            let time = div()
                .flex_none()
                .font_family(cx.theme().mono_font_family.clone())
                .text_size(scaled(11.0))
                .text_color(match card.paper() {
                    Some(_) => muted,
                    None => cx.theme().muted_foreground,
                })
                .child(format!(
                    "{} / {}",
                    clock(track.shown_position()),
                    clock(length)
                ));
            [
                button.into_any_element(),
                self.render_volume(&card.name, track, cx).into_any_element(),
                self.render_position(&card.name, track, cx)
                    .into_any_element(),
                time.into_any_element(),
            ]
        });
        let bar = div()
            .id("controls")
            .flex()
            .items_center()
            .gap(scaled(12.0))
            .h(scaled(BAR_HEIGHT))
            .px(scaled(12.0))
            .bg(palette(cx).tint)
            .cursor_default()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    cx.stop_propagation();
                    this.stop_editing(window, cx);
                    this.focus(window, cx);
                }),
            )
            .children(controls.into_iter().flatten());
        let page = div()
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .w(scaled(32.0))
            .h(scaled(40.0))
            .child(svg().data(PAGE).absolute().size_full().text_color(muted))
            .child(
                svg()
                    .data(NOTE)
                    .mt(scaled(8.0))
                    .size(scaled(ICON))
                    .text_color(muted),
            );
        let strip = div()
            .flex()
            .items_center()
            .gap(scaled(16.0))
            .h(scaled(STRIP_HEIGHT) - 2. * super::draw::BORDER)
            .px(scaled(24.0))
            .child(page)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .truncate()
                            .text_size(scaled(15.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(card.name.clone()),
                    )
                    .child(
                        div()
                            .truncate()
                            .text_size(scaled(12.0))
                            .line_height(scaled(16.0))
                            .text_color(subtle)
                            .child(about(&card.name, file)),
                    ),
            );
        paper_box(card, zoom, cx).child(bar).child(strip)
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::Path;
    use std::prelude::v1::test;

    use gpui_kit::test::TestWindowExt;

    use super::*;
    use crate::images::Images;
    use crate::saver::Saver;

    fn open<'a>(
        dir: &tempfile::TempDir,
        cx: &'a mut TestAppContext,
    ) -> (Entity<Canvas>, &'a mut VisualTestContext) {
        cx.update(gpui_kit::init);
        let tone = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/audio/tone.wav");
        fs::copy(tone, dir.path().join("Tone.wav")).unwrap();
        fs::write(dir.path().join("Broken.mp3"), "no sound").unwrap();
        let layout = r#"{ "cards": [
            { "name": "Tone.wav", "x": 0, "y": 0 },
            { "name": "Broken.mp3", "x": 0, "y": 300 }
        ] }"#;
        fs::write(dir.path().join("board.json"), layout).unwrap();
        let folder = dir.path().to_path_buf();
        let cards = board::read(&folder).unwrap();
        let (canvas, cx) = cx.add_window_view(|window, cx| {
            let saver = cx.new(|_| Saver::default());
            let images = cx.new(|_| Images::default());
            Canvas::new(folder.clone(), folder, cards, saver, images, window, cx)
        });
        draw(cx);
        (canvas, cx)
    }

    fn draw(cx: &mut VisualTestContext) {
        for _ in 0..3 {
            cx.update(|window, cx| window.render_frame(cx));
            cx.run_until_parked();
        }
    }

    fn at(canvas: &Entity<Canvas>, x: f32, y: f32, cx: &mut VisualTestContext) -> Point<Pixels> {
        let grip = canvas.read_with(cx, |canvas, _| canvas.grip("Tone.wav"));
        grip + point(px(x - 10.), px(y - 10.))
    }

    fn state(canvas: &Entity<Canvas>, cx: &mut VisualTestContext) -> (bool, f64) {
        canvas.read_with(cx, |canvas, _| {
            let track = &canvas.players.tracks["Tone.wav"];
            let position = track.shown_position().as_secs_f64();
            (track.is_playing(), (position * 10.0).round() / 10.0)
        })
    }

    #[gpui_kit::test]
    fn an_audio_plays_and_jumps_in_its_card(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let (canvas, cx) = open(&dir, cx);
        let (heights, spots) = canvas.read_with(cx, |canvas, _| {
            let heights = ["Tone.wav", "Broken.mp3"]
                .map(|name| canvas.cards[canvas.index_of(name).unwrap()].drawn_height);
            (heights, canvas.shown().1)
        });
        assert_eq!(heights, [HEIGHT, super::super::files::FILE_HEIGHT]);

        let bar = canvas.read_with(cx, |canvas, _| canvas.players.tracks["Tone.wav"].bar);
        cx.simulate_click(bar.center(), Modifiers::default());
        draw(cx);
        assert_eq!(state(&canvas, cx), (false, 1.0));
        let button = at(&canvas, 28., 25., cx);
        cx.simulate_click(button, Modifiers::default());
        draw(cx);
        assert_eq!(state(&canvas, cx), (true, 1.0));
        let end = bar.center() + point(bar.size.width / 4., px(40.));
        cx.update(|window, cx| window.drag(bar.center(), end, cx));
        draw(cx);
        assert_eq!(state(&canvas, cx), (true, 1.5));
        cx.simulate_click(button, Modifiers::default());
        draw(cx);
        assert_eq!(state(&canvas, cx), (false, 1.5));
        assert_eq!(canvas.read_with(cx, |canvas, _| canvas.shown().1), spots);

        cx.simulate_click(button, Modifiers::default());
        draw(cx);
        canvas.update(cx, |canvas, cx| {
            canvas.view.corner.x = 9000.0;
            cx.notify();
        });
        draw(cx);
        assert_eq!(state(&canvas, cx), (true, 1.5));
        canvas.update(cx, |canvas, _| canvas.silence());
        draw(cx);
        assert!(canvas.read_with(cx, |canvas, _| canvas.players.tracks.is_empty()));
    }

    #[gpui_kit::test]
    fn loop_is_saved_and_undone(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let (canvas, cx) = open(&dir, cx);
        let loops = |cx: &mut VisualTestContext| {
            cx.run_until_parked();
            let cards = board::read(dir.path()).unwrap();
            let on_disk = board::Place::of(&cards[0]).loops;
            let shown = canvas.read_with(cx, |canvas, cx| canvas.card_tools(cx).unwrap().loops);
            assert_eq!(shown, Some(on_disk));
            on_disk
        };
        let name = at(&canvas, 200., 95., cx);
        cx.simulate_click(name, Modifiers::default());
        assert!(!loops(cx));
        cx.update(|window, cx| canvas.update(cx, |canvas, cx| canvas.toggle_loop(window, cx)));
        assert!(loops(cx));
        cx.simulate_keystrokes("secondary-z");
        assert!(!loops(cx));
    }

    #[gpui_kit::test]
    fn only_the_name_of_an_audio_opens_its_file(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let (canvas, cx) = open(&dir, cx);
        let double_click = |y, cx: &mut VisualTestContext| {
            let position = at(&canvas, 200., y, cx);
            for click_count in [1, 2] {
                cx.simulate_event(MouseDownEvent {
                    position,
                    button: MouseButton::Left,
                    click_count,
                    ..Default::default()
                });
                cx.simulate_event(MouseUpEvent {
                    position,
                    button: MouseButton::Left,
                    click_count,
                    ..Default::default()
                });
            }
            cx.run_until_parked();
        };
        double_click(5., cx);
        assert_eq!(cx.opened_path(), None);
        double_click(95., cx);
        assert_eq!(cx.opened_path(), Some(dir.path().join("Tone.wav")));
    }
}

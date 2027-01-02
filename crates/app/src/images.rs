pub mod editor;
pub mod viewer;

use std::collections::HashMap;
use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use async_channel::{Receiver, Sender};
use board::{Crop, Edit, Image, Stamp};
use gpui_kit::prelude::*;
use gpui_kit::*;
use image::codecs::gif::GifDecoder;
use image::metadata::Orientation;
use image::{
    AnimationDecoder, DynamicImage, Frame, ImageDecoder, ImageReader, RgbaImage, imageops,
};

use crate::i18n::tr;

const LOADERS: usize = 3;
const CACHE: usize = if cfg!(test) { 1 << 20 } else { 64 << 20 };
const MAX_SIDE: f64 = 8192.0;
const COPIED_VECTOR: f64 = 2048.0;
const SHORTEST_DELAY: Duration = Duration::from_millis(20);
const USUAL_DELAY: Duration = Duration::from_millis(100);

#[derive(Clone)]
pub struct Want {
    path: PathBuf,
    stamp: Stamp,
    size: (f64, f64),
    is_vector: bool,
    turn: Turn,
    level: u32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Turn {
    degrees: u16,
    flip: bool,
}

impl Turn {
    fn of(edit: &Edit) -> Self {
        Self {
            degrees: edit.rotate,
            flip: edit.flip,
        }
    }

    fn after(self, shown: Self) -> Self {
        let back = if self.flip == shown.flip {
            360 - shown.degrees
        } else {
            shown.degrees
        };
        Self {
            degrees: (self.degrees + back) % 360,
            flip: self.flip != shown.flip,
        }
    }

    fn apply(self, mut pixels: RgbaImage) -> RgbaImage {
        if self.flip {
            imageops::flip_horizontal_in_place(&mut pixels);
        }
        match self.degrees {
            90 => imageops::rotate90(&pixels),
            180 => imageops::rotate180(&pixels),
            270 => imageops::rotate270(&pixels),
            _ => pixels,
        }
    }

    fn draw(self, image: Arc<RenderImage>) -> Arc<RenderImage> {
        if self == Self::default() {
            return image;
        }
        let size = image.size(0);
        let (width, height) = (i32::from(size.width), i32::from(size.height));
        let bytes = image.as_bytes(0).map(<[u8]>::to_vec);
        let pixels =
            bytes.and_then(|bytes| RgbaImage::from_raw(width as u32, height as u32, bytes));
        pixels.map_or(image, |pixels| {
            Arc::new(RenderImage::new(vec![Frame::new(self.apply(pixels))]))
        })
    }
}

impl Want {
    pub fn new(path: PathBuf, image: &Image, width: f64) -> Self {
        Self {
            path,
            stamp: image.stamp,
            size: (image.width, image.height),
            is_vector: image.is_vector,
            turn: Turn::of(&image.edit),
            level: level(image, whole_width(image, width)),
        }
    }
}

fn whole_width(image: &Image, seen: f64) -> f64 {
    seen * image.width / image.seen_size().0
}

pub fn draw(data: Arc<RenderImage>, edit: &Edit) -> Div {
    let Crop { x, y, w, h } = edit.seen();
    let share = |part: f64, whole: f64| relative((part / whole) as f32);
    let image = img(ImageSource::Render(data))
        .absolute()
        .left(share(-x, w))
        .top(share(-y, h))
        .w(share(1.0, w))
        .h(share(1.0, h))
        .object_fit(ObjectFit::Fill);
    div().relative().size_full().overflow_hidden().child(image)
}

pub fn draw_cover(data: Arc<RenderImage>, radius: Pixels) -> Img {
    img(ImageSource::Render(data))
        .size_full()
        .rounded(radius)
        .object_fit(ObjectFit::Cover)
}

fn level(image: &Image, width: f64) -> u32 {
    if image.is_vector {
        let largest = image.width * MAX_SIDE / image.width.max(image.height);
        return width.min(largest).ceil().max(1.0) as u32;
    }
    let mut level = image.width;
    while level / 2.0 >= width.max(1.0) {
        level /= 2.0;
    }
    level.ceil() as u32
}

#[derive(Clone)]
pub enum Picture {
    Loading,
    Ready(Arc<RenderImage>),
    Failed,
}

type Shot = (Arc<RenderImage>, Duration);

struct Player {
    shots: Receiver<Shot>,
    level: Arc<AtomicU32>,
    playing: Option<Task<()>>,
}

struct Slot {
    want: Want,
    is_wanted: bool,
    last_wanted: u64,
    picture: Picture,
    level: u32,
    loading: Option<Task<()>>,
    player: Option<Player>,
    is_still: bool,
}

impl Slot {
    fn is_settled(&self) -> bool {
        let wanted = self.want.level;
        match self.picture {
            Picture::Failed => true,
            _ if self.want.is_vector => self.level == wanted,
            _ => self.level >= wanted && self.level / 4 < wanted,
        }
    }

    fn bytes(&self) -> usize {
        match &self.picture {
            Picture::Ready(image) => image.as_bytes(0).map_or(0, <[u8]>::len),
            _ => 0,
        }
    }
}

#[derive(Default)]
pub struct Images {
    slots: HashMap<PathBuf, Slot>,
    order: Vec<PathBuf>,
    turn: u64,
    plays: bool,
}

impl Images {
    pub fn picture(&self, path: &Path) -> Picture {
        let slot = self.slots.get(path);
        slot.map_or(Picture::Loading, |slot| slot.picture.clone())
    }

    pub fn is_settled(&self) -> bool {
        let mut wanted = self.slots.values().filter(|slot| slot.is_wanted);
        wanted.all(Slot::is_settled)
    }

    pub fn show(&mut self, wants: Vec<Want>, plays: bool, cx: &mut Context<Self>) {
        self.turn += 1;
        self.plays = plays;
        for slot in self.slots.values_mut() {
            slot.is_wanted = false;
        }
        self.order.clear();
        for want in wants {
            self.order.push(want.path.clone());
            let slot = self.slots.entry(want.path.clone()).or_insert_with(|| Slot {
                want: want.clone(),
                is_wanted: true,
                last_wanted: 0,
                picture: Picture::Loading,
                level: 0,
                loading: None,
                player: None,
                is_still: !is_gif(&want.path),
            });
            if slot.want.stamp != want.stamp {
                slot.loading = None;
                slot.player = None;
                slot.is_still = !is_gif(&want.path);
                slot.level = 0;
                if let Picture::Failed = slot.picture {
                    slot.picture = Picture::Loading;
                }
            }
            if slot.want.turn != want.turn {
                slot.loading = None;
                slot.player = None;
                if let Picture::Ready(image) = &slot.picture {
                    let turn = want.turn.after(slot.want.turn);
                    slot.picture = Picture::Ready(turn.draw(image.clone()));
                }
            }
            slot.want = want;
            slot.is_wanted = true;
            slot.last_wanted = self.turn;
        }
        self.play(cx);
        self.start(cx);
        self.forget();
    }

    fn play(&mut self, cx: &mut Context<Self>) {
        for (path, slot) in &mut self.slots {
            if !slot.is_wanted {
                slot.player = None;
                continue;
            }
            if !self.plays {
                if let Some(player) = &mut slot.player {
                    player.playing = None;
                }
                continue;
            }
            let is_ready = matches!(slot.picture, Picture::Ready(_));
            if slot.is_still || slot.loading.is_some() || !is_ready {
                continue;
            }
            let want = &slot.want;
            let player = slot.player.get_or_insert_with(|| {
                let (sender, shots) = async_channel::bounded(1);
                let level = Arc::new(AtomicU32::new(want.level));
                let (want, asked) = (want.clone(), level.clone());
                thread::spawn(move || read_shots(&want, &asked, &sender));
                Player {
                    shots,
                    level,
                    playing: None,
                }
            });
            player.level.store(want.level, Ordering::Relaxed);
            slot.level = want.level;
            if player.playing.is_none() {
                let (path, shots) = (path.clone(), player.shots.clone());
                player.playing = Some(cx.spawn(async move |this, cx| {
                    let mut next = Instant::now();
                    while let Ok((image, delay)) = shots.recv().await {
                        let wait = next.saturating_duration_since(Instant::now());
                        cx.background_executor().timer(wait).await;
                        next = next.max(Instant::now()) + delay;
                        let _ = this.update(cx, |this, cx| {
                            if let Some(slot) = this.slots.get_mut(&path) {
                                slot.picture = Picture::Ready(image);
                            }
                            cx.notify();
                        });
                    }
                    let _ = this.update(cx, |this, _| {
                        if let Some(slot) = this.slots.get_mut(&path) {
                            slot.is_still = true;
                            slot.player = None;
                        }
                    });
                }));
            }
        }
    }

    fn start(&mut self, cx: &mut Context<Self>) {
        let busy = |slot: &&Slot| slot.loading.is_some();
        let mut free = LOADERS.saturating_sub(self.slots.values().filter(busy).count());
        for path in &self.order {
            if free == 0 {
                return;
            }
            let Some(slot) = self.slots.get_mut(path) else {
                continue;
            };
            if slot.loading.is_some() || slot.player.is_some() || slot.is_settled() {
                continue;
            }
            free -= 1;
            let Want {
                size,
                is_vector,
                turn,
                level,
                ..
            } = slot.want;
            let (path, renderer) = (path.clone(), cx.svg_renderer());
            slot.loading = Some(cx.spawn(async move |this, cx| {
                let file = path.clone();
                let loading = cx.background_spawn(async move {
                    let loaded = if is_vector {
                        draw_vector(&file, level, &renderer)
                    } else {
                        read_pixels(&file, size, level)
                    };
                    loaded.map(|image| turn.draw(image))
                });
                let loaded = loading.await;
                let _ = this.update(cx, |this, cx| {
                    if let Some(slot) = this.slots.get_mut(&path) {
                        slot.loading = None;
                        slot.level = level;
                        slot.picture = loaded.map_or(Picture::Failed, Picture::Ready);
                    }
                    this.play(cx);
                    this.start(cx);
                    this.forget();
                    cx.notify();
                });
            }));
        }
    }

    fn forget(&mut self) {
        let idle = |slot: &Slot| !slot.is_wanted && slot.loading.is_none();
        let mut kept: Vec<_> = self
            .slots
            .iter()
            .filter(|(_, slot)| idle(slot))
            .map(|(path, slot)| (slot.last_wanted, slot.bytes(), path.clone()))
            .collect();
        kept.sort_by(|a, b| b.cmp(a));
        let mut total = 0;
        for (_, bytes, path) in kept {
            total += bytes;
            if total > CACHE {
                self.slots.remove(&path);
            }
        }
    }
}

pub fn pasted(image: gpui_kit::Image) -> Option<(String, Vec<u8>)> {
    let extension = image.format.extension();
    let (extension, bytes) = if board::is_image(&format!("image.{extension}")) {
        (extension, image.bytes)
    } else {
        let mut png = Cursor::new(Vec::new());
        let picture = image::load_from_memory(&image.bytes).ok()?;
        picture.write_to(&mut png, image::ImageFormat::Png).ok()?;
        ("png", png.into_inner())
    };
    Some((format!("Pasted image.{extension}"), bytes))
}

pub fn copy(path: &Path, image: &Image, renderer: &SvgRenderer) -> Result<(), String> {
    copy_pixels(whole(path, image, renderer).ok_or_else(|| String::from(tr!("image-unread")))?)
}

pub fn copy_pixels(pixels: RgbaImage) -> Result<(), String> {
    let data = arboard::ImageData {
        width: pixels.width() as usize,
        height: pixels.height() as usize,
        bytes: pixels.into_raw().into(),
    };
    arboard::Clipboard::new()
        .and_then(|mut clipboard| clipboard.set_image(data))
        .map_err(|error| error.to_string())
}

fn whole(path: &Path, image: &Image, renderer: &SvgRenderer) -> Option<RgbaImage> {
    let pixels = Turn::of(&image.edit).apply(original(path, image, renderer)?);
    let Some(_) = image.edit.crop else {
        return Some(pixels);
    };
    let Crop { x, y, w, h } = image.edit.seen();
    let cut = |start: f64, size: f64, whole: u32| {
        let at = |share: f64| (share * f64::from(whole)).round() as u32;
        let start = at(start).min(whole - 1);
        (start, at(size).clamp(1, whole - start))
    };
    let ((x, width), (y, height)) = (cut(x, w, pixels.width()), cut(y, h, pixels.height()));
    Some(imageops::crop_imm(&pixels, x, y, width, height).to_image())
}

fn original(path: &Path, image: &Image, renderer: &SvgRenderer) -> Option<RgbaImage> {
    if !image.is_vector {
        let (mut pixels, orientation) = decode(path)?;
        pixels.apply_orientation(orientation);
        return Some(pixels.into_rgba8());
    }
    let (seen_width, seen_height) = image.seen_size();
    let growth = COPIED_VECTOR / seen_width.max(seen_height);
    let width = level(image, image.width * growth.max(1.0));
    let drawing = draw_vector(path, width, renderer)?;
    let size = drawing.size(0);
    let (width, height) = (i32::from(size.width), i32::from(size.height));
    let bytes = drawing.as_bytes(0)?.to_vec();
    let mut pixels = RgbaImage::from_raw(width as u32, height as u32, bytes)?;
    for pixel in pixels.pixels_mut() {
        pixel.0.swap(0, 2);
    }
    Some(pixels)
}

fn is_gif(path: &Path) -> bool {
    path.extension()
        .is_some_and(|end| end.eq_ignore_ascii_case("gif"))
}

fn read_shots(want: &Want, level: &AtomicU32, shots: &Sender<Shot>) {
    let Ok(bytes) = fs::read(&want.path) else {
        return;
    };
    loop {
        let Ok(gif) = GifDecoder::new(Cursor::new(&bytes)) else {
            return;
        };
        let mut count = 0;
        for frame in gif.into_frames().map_while(Result::ok) {
            let mut delay = Duration::from(frame.delay());
            if delay < SHORTEST_DELAY {
                delay = USUAL_DELAY;
            }
            let scale = scale(want.size, level.load(Ordering::Relaxed));
            let image = shrink(frame.into_buffer().into(), scale);
            let shot = (want.turn.draw(render_image(image.into_rgba8())), delay);
            if shots.send_blocking(shot).is_err() {
                return;
            }
            count += 1;
        }
        if count < 2 {
            return;
        }
    }
}

fn draw_vector(path: &Path, width: u32, renderer: &SvgRenderer) -> Option<Arc<RenderImage>> {
    let drawing = renderer.parse_svg(&fs::read(path).ok()?).ok()?;
    let width = DevicePixels(width as i32);
    let size = SvgSize::Size(size(width, width));
    renderer.render_parsed(&drawing, size).ok()
}

fn decode(path: &Path) -> Option<(DynamicImage, Orientation)> {
    let bytes = Cursor::new(fs::read(path).ok()?);
    let reader = ImageReader::new(bytes).with_guessed_format().ok()?;
    let mut decoder = reader.into_decoder().ok()?;
    let orientation = decoder.orientation().ok()?;
    Some((DynamicImage::from_decoder(decoder).ok()?, orientation))
}

fn read_pixels(path: &Path, natural: (f64, f64), width: u32) -> Option<Arc<RenderImage>> {
    let (image, orientation) = decode(path)?;
    let mut image = shrink(image, scale(natural, width));
    image.apply_orientation(orientation);
    Some(render_image(image.into_rgba8()))
}

fn scale((natural_width, natural_height): (f64, f64), width: u32) -> f64 {
    let largest = MAX_SIDE / natural_width.max(natural_height);
    (f64::from(width) / natural_width).min(largest).min(1.0)
}

fn shrink(image: DynamicImage, scale: f64) -> DynamicImage {
    if scale >= 1.0 {
        return image;
    }
    let side = |length: u32| (f64::from(length) * scale).round().max(1.0) as u32;
    let (width, height) = (side(image.width()), side(image.height()));
    if !image.color().has_alpha() {
        return image.thumbnail_exact(width, height);
    }
    let mut pixels = image.into_rgba8();
    for pixel in pixels.pixels_mut() {
        let alpha = u16::from(pixel[3]);
        for part in &mut pixel.0[..3] {
            *part = (u16::from(*part) * alpha / 255) as u8;
        }
    }
    let mut pixels = image::imageops::thumbnail(&pixels, width, height);
    for pixel in pixels.pixels_mut() {
        swap_rgba_pa_to_bgra(&mut pixel.0);
        pixel.0.swap(0, 2);
    }
    pixels.into()
}

fn render_image(mut pixels: RgbaImage) -> Arc<RenderImage> {
    for pixel in pixels.pixels_mut() {
        pixel.0.swap(0, 2);
    }
    Arc::new(RenderImage::new(vec![Frame::new(pixels)]))
}

#[cfg(test)]
mod tests {
    use std::prelude::v1::test;

    use image::codecs::gif::GifEncoder;
    use image::{Delay, Rgb, RgbImage, Rgba};

    use super::*;

    fn want(dir: &Path, name: &str, width: f64) -> Want {
        let cards = board::read(dir).unwrap();
        let card = cards.into_iter().find(|card| card.name == name).unwrap();
        let board::Content::Image(image) = card.content else {
            panic!("{name} is not an image");
        };
        Want::new(dir.join(name), &image, width)
    }

    #[gpui_kit::test]
    fn a_copy_has_every_pixel_of_the_original(cx: &mut TestAppContext) {
        let renderer = cx.update(|cx| cx.svg_renderer());
        let dir = tempfile::tempdir().unwrap();
        let copied = |name: &str| {
            let path = dir.path().join(name);
            let image = board::read(dir.path())
                .unwrap()
                .into_iter()
                .find_map(|card| match card.content {
                    board::Content::Image(image) if card.name == name => Some(image),
                    _ => None,
                });
            whole(&path, &image.unwrap(), &renderer).unwrap()
        };
        let photo = RgbaImage::from_fn(9000, 3, |x, y| Rgba([x as u8, y as u8, 9, 200]));
        photo.save(dir.path().join("photo.png")).unwrap();
        assert_eq!(copied("photo.png"), photo);

        write_gif(&dir.path().join("wave.gif"), &[50, 150]);
        let still = copied("wave.gif");
        assert_eq!(still.dimensions(), (40, 20));
        assert_eq!(still.get_pixel(5, 5).0, [50, 0, 0, 255]);

        let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="50"><rect width="50" height="50" fill="#ff8000" fill-opacity="0.5"/></svg>"##;
        fs::write(dir.path().join("half.svg"), svg).unwrap();
        let drawing = copied("half.svg");
        assert_eq!(drawing.dimensions(), (2048, 1024));
        let [red, green, blue, alpha] = drawing.get_pixel(100, 100).0;
        assert!(red > 250 && green.abs_diff(128) < 3 && blue < 3 && alpha.abs_diff(128) < 3);
        assert_eq!(drawing.get_pixel(2000, 100).0[3], 0);
    }

    #[test]
    fn a_vector_never_outgrows_a_texture() {
        let image = Image {
            width: 200.0,
            height: 400.0,
            title: None,
            edit: board::Edit::default(),
            is_vector: true,
            stamp: (None, 0),
        };
        assert_eq!(level(&image, 3000.0), 3000);
        assert_eq!(level(&image, 9000.0), 4096);
    }

    fn corners() -> RgbaImage {
        RgbaImage::from_fn(4, 2, |x, y| Rgba([x as u8 * 50, y as u8 * 100, 7, 255]))
    }

    fn edits() -> impl Iterator<Item = Edit> {
        [0, 90, 180, 270].into_iter().flat_map(|rotate| {
            [false, true].map(|flip| Edit {
                rotate,
                flip,
                crop: None,
            })
        })
    }

    #[test]
    fn a_turned_picture_can_be_turned_again() {
        for shown in edits() {
            for wanted in edits() {
                let (shown, wanted) = (Turn::of(&shown), Turn::of(&wanted));
                let again = wanted.after(shown).apply(shown.apply(corners()));
                assert_eq!(again, wanted.apply(corners()), "{shown:?} {wanted:?}");
            }
        }
        let turn = Turn {
            degrees: 90,
            flip: true,
        };
        let turned = turn.apply(corners());
        assert_eq!(turned.dimensions(), (2, 4));
        assert_eq!(turned.get_pixel(1, 0), corners().get_pixel(3, 0));
        assert_eq!(turned.get_pixel(0, 3), corners().get_pixel(0, 1));
    }

    #[gpui_kit::test]
    fn an_edited_image_is_copied_as_it_is_seen(cx: &mut TestAppContext) {
        let renderer = cx.update(|cx| cx.svg_renderer());
        let dir = tempfile::tempdir().unwrap();
        let photo = RgbaImage::from_fn(40, 20, |x, y| Rgba([x as u8, y as u8, 9, 255]));
        photo.save(dir.path().join("photo.png")).unwrap();
        let layout = r#"{ "cards": [{ "name": "photo.png", "rotate": 90, "flip": true,
            "crop": { "x": 0.25, "y": 0.5, "w": 0.5, "h": 0.25 } }] }"#;
        fs::write(dir.path().join("board.json"), layout).unwrap();
        let cards = board::read(dir.path()).unwrap();
        let board::Content::Image(image) = &cards[0].content else {
            panic!("it is an image");
        };
        let copied = whole(&dir.path().join("photo.png"), image, &renderer).unwrap();
        assert_eq!(copied.dimensions(), (5, 20));
        assert_eq!(copied.get_pixel(4, 0).0, [29, 10, 9, 255]);
        assert_eq!(copied.get_pixel(0, 19).0, [10, 14, 9, 255]);
    }

    fn width(images: &Entity<Images>, path: &Path, cx: &TestAppContext) -> i32 {
        images.read_with(cx, |images, _| match images.picture(path) {
            Picture::Ready(image) => image.size(0).width.into(),
            _ => 0,
        })
    }

    #[gpui_kit::test]
    fn an_image_takes_the_memory_of_what_is_shown(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("photo.png");
        RgbImage::new(1600, 800).save(&path).unwrap();
        let images = cx.new(|_| Images::default());
        for (asked, shown) in [
            (150.0, 200),
            (90.0, 200),
            (300.0, 400),
            (5000.0, 1600),
            (60.0, 100),
        ] {
            let wants = vec![want(dir.path(), "photo.png", asked)];
            images.update(cx, |images, cx| images.show(wants, false, cx));
            cx.run_until_parked();
            assert_eq!(width(&images, &path, cx), shown, "{asked}");
            assert!(images.read_with(cx, |images, _| images.is_settled()));
        }

        RgbImage::new(500, 500).save(&path).unwrap();
        let wants = vec![want(dir.path(), "photo.png", 500.0)];
        images.update(cx, |images, cx| images.show(wants, false, cx));
        cx.run_until_parked();
        assert_eq!(width(&images, &path, cx), 500);

        fs::write(&path, &fs::read(&path).unwrap()[..60]).unwrap();
        let wants = vec![want(dir.path(), "photo.png", 500.0)];
        images.update(cx, |images, cx| images.show(wants, false, cx));
        cx.run_until_parked();
        images.read_with(cx, |images, _| {
            assert!(matches!(images.picture(&path), Picture::Failed));
            assert!(images.is_settled());
        });
    }

    #[gpui_kit::test]
    fn an_edited_image_loads_the_detail_it_shows(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("photo.png");
        RgbImage::new(1600, 800).save(&path).unwrap();
        let images = cx.new(|_| Images::default());
        let show = |edit: &str, cx: &mut TestAppContext| {
            let layout = format!(r#"{{ "cards": [{{ "name": "photo.png"{edit} }}] }}"#);
            fs::write(dir.path().join("board.json"), layout).unwrap();
            let wants = vec![want(dir.path(), "photo.png", 200.0)];
            images.update(cx, |images, cx| images.show(wants, false, cx));
        };
        show("", cx);
        cx.run_until_parked();
        assert_eq!(width(&images, &path, cx), 200);
        show(r#", "rotate": 90"#, cx);
        assert_eq!(width(&images, &path, cx), 100);
        cx.run_until_parked();
        assert_eq!(width(&images, &path, cx), 200);
        show(r#", "crop": { "x": 0, "y": 0, "w": 0.25, "h": 1 }"#, cx);
        cx.run_until_parked();
        assert_eq!(width(&images, &path, cx), 800);
    }

    #[gpui_kit::test]
    fn images_out_of_view_are_forgotten_when_they_take_too_much(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        for index in 0..6 {
            let photo = RgbImage::new(300, 300);
            photo.save(dir.path().join(format!("{index}.png"))).unwrap();
        }
        let images = cx.new(|_| Images::default());
        for index in 0..6 {
            let wants = vec![want(dir.path(), &format!("{index}.png"), 300.0)];
            images.update(cx, |images, cx| images.show(wants, false, cx));
            cx.run_until_parked();
        }
        images.update(cx, |images, cx| images.show(Vec::new(), false, cx));
        images.read_with(cx, |images, _| {
            let kept: usize = images.slots.values().map(Slot::bytes).sum();
            assert!(kept > 0 && kept <= CACHE, "{kept}");
            assert!(images.slots.contains_key(&dir.path().join("5.png")));
        });
    }

    fn write_gif(path: &Path, shades: &[u8]) {
        let mut gif = GifEncoder::new(fs::File::create(path).unwrap());
        for shade in shades {
            let pixels = RgbaImage::from_pixel(40, 20, Rgba([*shade, 0, 0, 255]));
            let delay = Delay::from_numer_denom_ms(50, 1);
            let frame = Frame::from_parts(pixels, 0, 0, delay);
            gif.encode_frame(frame).unwrap();
        }
    }

    #[gpui_kit::test]
    fn a_gif_plays_in_a_loop_only_while_it_is_shown(cx: &mut TestAppContext) {
        cx.executor().allow_parking();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("wave.gif");
        write_gif(&path, &[50, 150, 250]);
        let images = cx.new(|_| Images::default());
        let show = |plays, cx: &mut TestAppContext| {
            let wants = vec![want(dir.path(), "wave.gif", 40.0)];
            images.update(cx, |images, cx| images.show(wants, plays, cx));
        };
        let watch = |cx: &mut TestAppContext| {
            let mut seen = Vec::new();
            for _ in 0..60 {
                cx.executor().advance_clock(Duration::from_millis(50));
                cx.run_until_parked();
                thread::sleep(Duration::from_millis(5));
                let picture = images.read_with(cx, |images, _| images.picture(&path));
                if let Picture::Ready(image) = picture {
                    let shade = image.as_bytes(0).unwrap()[2];
                    if seen.last() != Some(&shade) {
                        seen.push(shade);
                    }
                }
            }
            seen
        };
        show(true, cx);
        let seen = watch(cx);
        assert!(seen.len() > 6, "{seen:?}");
        for shades in seen.windows(2) {
            assert_eq!(
                shades[1],
                if shades[0] == 250 {
                    50
                } else {
                    shades[0] + 100
                }
            );
        }
        show(false, cx);
        assert_eq!(watch(cx).len(), 1);
        show(true, cx);
        assert!(watch(cx).len() > 6);
        images.update(cx, |images, cx| images.show(Vec::new(), true, cx));
        assert_eq!(watch(cx).len(), 1);
        images.read_with(cx, |images, _| {
            assert!(images.slots[&path].player.is_none())
        });

        write_gif(&path, &[70]);
        show(true, cx);
        assert_eq!(watch(cx).last(), Some(&70));
        images.read_with(cx, |images, _| assert!(images.slots[&path].is_still));
    }

    #[test]
    fn a_long_image_fits_in_a_texture_and_edges_stay_clean() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("long.png");
        RgbImage::from_pixel(100, 20_000, Rgb([10, 20, 30]))
            .save(&path)
            .unwrap();
        let image = read_pixels(&path, (100.0, 20_000.0), 100).unwrap();
        assert_eq!(i32::from(image.size(0).height), 8192);
        assert_eq!(image.as_bytes(0).unwrap()[..4], [30, 20, 10, 255]);

        let half = RgbaImage::from_fn(200, 200, |x, _| {
            if x < 101 {
                Rgba([200, 100, 50, 255])
            } else {
                Rgba([0; 4])
            }
        });
        let small = shrink(half.into(), 0.5).into_rgba8();
        let edge = small.get_pixel(50, 50).0;
        assert!(edge[3] > 0 && edge[3] < 255);
        assert!(
            edge[0].abs_diff(200) < 5 && edge[2].abs_diff(50) < 5,
            "{edge:?}"
        );
    }
}

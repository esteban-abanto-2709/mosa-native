use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::thread;

use board::{Edit, Image, Link};
use gpui_kit::*;

use super::{Canvas, Placed};
use crate::images::{Picture, Want};
use crate::previews;

pub(super) const SHAPE: f64 = 1.91;
const MOST_AT_ONCE: usize = 4;

type Seen = (String, Link);

#[derive(Default)]
pub(super) struct Previews {
    pub(super) may_look_up: bool,
    seen: HashSet<Seen>,
    checking: usize,
    waiting: Vec<Seen>,
    looking_up: usize,
    images: HashMap<PathBuf, Image>,
}

impl Previews {
    pub(super) fn is_settled(&self) -> bool {
        self.checking == 0
    }
}

impl Canvas {
    pub fn look_up_links(&mut self) {
        self.previews.may_look_up = true;
    }

    fn preview(&self, card: &Placed) -> Option<(PathBuf, &Image)> {
        let file = previews::picture_file(&self.root, card.link.as_ref()?)?;
        let image = self.previews.images.get(&file)?;
        Some((file, image))
    }

    pub(super) fn want_preview(&self, card: &Placed, scale: f64) -> Option<Want> {
        let (file, image) = self.preview(card)?;
        let growth = (image.width / image.height / SHAPE).max(1.0);
        Some(Want::new(file, image, card.width * growth * scale))
    }

    pub(super) fn preview_picture(&self, card: &Placed, cx: &App) -> Option<Picture> {
        let (file, _) = self.preview(card)?;
        let picture = self.images.read(cx).picture(&file);
        (!matches!(picture, Picture::Failed)).then_some(picture)
    }

    pub(super) fn check_links(&mut self, cx: &mut Context<Self>) {
        let is_seen = |card: &&Placed| {
            let is_near = || !card.is_hidden() && self.is_near(&card.drawn_area());
            self.is_in_open_tray(card) || is_near()
        };
        let links = self.cards.iter().filter(is_seen);
        let links = links.filter_map(|card| Some((card.name.clone(), card.link.clone()?)));
        let new: Vec<_> = links
            .filter(|(name, link)| {
                let key = (name.clone(), link.clone());
                link.url.is_some() && !self.previews.seen.contains(&key)
            })
            .collect();
        for (name, link) in new {
            self.previews.seen.insert((name.clone(), link.clone()));
            self.previews.checking += 1;
            let (root, checked) = (self.root.clone(), link.clone());
            let checking = cx.background_spawn(async move {
                let is_complete = previews::is_complete(&root, &checked);
                (is_complete, read_image(&root, &checked))
            });
            cx.spawn(async move |this, cx| {
                let (is_complete, image) = checking.await;
                let _ = this.update(cx, |this, cx| {
                    this.previews.checking -= 1;
                    this.previews.images.extend(image);
                    if !is_complete && this.previews.may_look_up {
                        this.previews.waiting.push((name, link));
                        this.look_up_next(cx);
                    }
                    cx.notify();
                });
            })
            .detach();
        }
    }

    pub(super) fn read_preview(&mut self, link: Link, cx: &mut Context<Self>) {
        let root = self.root.clone();
        let reading = cx.background_spawn(async move { read_image(&root, &link) });
        cx.spawn(async move |this, cx| {
            let image = reading.await;
            let _ = this.update(cx, |this, cx| {
                this.previews.images.extend(image);
                cx.notify();
            });
        })
        .detach();
    }

    fn look_up_next(&mut self, cx: &mut Context<Self>) {
        while self.previews.looking_up < MOST_AT_ONCE
            && let Some((name, link)) = self.previews.waiting.pop()
        {
            self.previews.looking_up += 1;
            let (root, file) = (self.root.clone(), self.folder.join(&name));
            let (sender, found) = async_channel::bounded(1);
            let asked = link.clone();
            thread::spawn(move || {
                let link = previews::complete(&root, &file, &asked);
                let image = read_image(&root, &link);
                let _ = sender.send_blocking((link, image));
            });
            cx.spawn(async move |this, cx| {
                let found = found.recv().await;
                let _ = this.update(cx, |this, cx| {
                    this.previews.looking_up -= 1;
                    if let Ok((filled, image)) = found {
                        this.previews.images.extend(image);
                        this.previews.seen.insert((name.clone(), filled.clone()));
                        let mut cards = this.cards.iter_mut();
                        if let Some(card) = cards.find(|card| card.name == name)
                            && card.link.as_ref() == Some(&link)
                        {
                            card.link = Some(filled);
                        }
                    }
                    this.look_up_next(cx);
                    cx.notify();
                });
            })
            .detach();
        }
    }
}

fn read_image(root: &Path, link: &Link) -> Option<(PathBuf, Image)> {
    let file = previews::picture_file(root, link)?;
    let image = board::read_image(&file, None, Edit::default())?;
    Some((file, image))
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::prelude::v1::test;

    use gpui_kit::test::TestWindowExt;

    use super::*;
    use crate::images::Images;
    use crate::saver::Saver;

    #[gpui_kit::test]
    fn a_saved_image_is_shown_in_a_board_inside_and_nothing_is_asked(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        let dir = tempfile::tempdir().unwrap();
        let (root, folder) = (dir.path().to_path_buf(), dir.path().join("Trip"));
        fs::create_dir(&folder).unwrap();
        let link = Link {
            image: Some("https://a.com/i.png".into()),
            ..Link::default()
        };
        let text = "URL=https://a.com/\nImage=https://a.com/i.png\n";
        fs::write(folder.join("Saved.link"), text).unwrap();
        fs::write(folder.join("Alone.link"), "URL=https://b.com/").unwrap();
        let layout = r#"{ "cards": [{ "name": "Saved.link", "x": 0, "y": 0 }, { "name": "Alone.link", "x": 400, "y": 0 }] }"#;
        fs::write(folder.join("board.json"), layout).unwrap();
        let saved = previews::picture_file(&root, &link).unwrap();
        fs::create_dir_all(saved.parent().unwrap()).unwrap();
        image::RgbImage::new(400, 100).save(&saved).unwrap();

        let cards = board::read(&folder).unwrap();
        let (canvas, cx) = cx.add_window_view(|window, cx| {
            let saver = cx.new(|_| Saver::default());
            let images = cx.new(|_| Images::default());
            Canvas::new(root, folder, cards, saver, images, window, cx)
        });
        for _ in 0..3 {
            cx.update(|window, cx| window.render_frame(cx));
            cx.run_until_parked();
        }
        canvas.read_with(cx, |canvas, cx| {
            let card = |name| &canvas.cards[canvas.index_of(name).unwrap()];
            let picture = |name| canvas.preview_picture(card(name), cx);
            assert!(matches!(picture("Saved.link"), Some(Picture::Ready(_))));
            assert!(picture("Alone.link").is_none());
            assert!(canvas.is_settled() && canvas.previews.waiting.is_empty());
            assert!(card("Saved.link").drawn_height > 150.0);
        });
    }
}

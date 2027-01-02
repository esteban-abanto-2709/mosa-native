use std::path::{Path, PathBuf};
use std::time::Duration;

use board::Image;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::menu::{ContextMenuExt, PopupMenuItem};
use gpui_kit::component::{ActiveTheme, Disableable, Icon};
use gpui_kit::prelude::*;
use gpui_kit::*;

use crate::canvas::Canvas;
use crate::canvas::geometry::{Area, Spot};
use crate::i18n::tr;
use crate::images::{self, Images, Picture, Want};
use crate::theme::SCRIM;

const SIDE: f64 = 60.0;
const TOP: f64 = 48.0;
const BOTTOM: f64 = 80.0;
const MAX_ZOOM: f64 = 5.0;
const ZOOM_STEP: f64 = 1.5;
const ZOOM_SPEED: f64 = 0.003;
const WHEEL_LINE: Pixels = px(20.);
const NOTICE_TIME: Duration = Duration::from_secs(2);
const FAILURE_TIME: Duration = Duration::from_secs(8);

pub struct CloseViewer;

pub struct EditShown(pub String);

struct Frame {
    size: (f64, f64),
    window: Size<Pixels>,
    fit: f64,
    real: f64,
}

#[derive(Clone, Copy)]
struct Zoomed {
    scale: f64,
    corner: Spot,
}

pub struct Viewer {
    canvas: Entity<Canvas>,
    name: String,
    images: Entity<Images>,
    focus: FocusHandle,
    zoomed: Option<Zoomed>,
    held: Option<Point<Pixels>>,
    notice: Option<SharedString>,
    hiding: Option<Task<()>>,
}

impl Viewer {
    pub fn new(
        canvas: Entity<Canvas>,
        name: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let images = cx.new(|_| Images::default());
        cx.observe(&images, |_, _, cx| cx.notify()).detach();
        cx.observe(&canvas, |this, _, cx| {
            if this.image(cx).is_none() {
                cx.emit(CloseViewer);
            }
            cx.notify();
        })
        .detach();
        cx.observe_window_activation(window, |_, _, cx| cx.notify())
            .detach();
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        Self {
            canvas,
            name,
            images,
            focus,
            zoomed: None,
            held: None,
            notice: None,
            hiding: None,
        }
    }

    pub fn focus(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.focus.focus(window, cx);
    }

    fn image(&self, cx: &App) -> Option<(PathBuf, Image)> {
        self.canvas.read(cx).image(&self.name)
    }

    fn picture(&self, path: &Path, cx: &App) -> Picture {
        match self.images.read(cx).picture(path) {
            Picture::Ready(picture) => Picture::Ready(picture),
            _ => self.canvas.read(cx).picture(path, cx),
        }
    }

    fn frame(&self, window: &Window, cx: &App) -> Option<Frame> {
        let (_, image) = self.image(cx)?;
        let pixel = 1.0 / f64::from(window.scale_factor());
        Some(Frame::new(&image, window.viewport_size(), pixel))
    }

    fn zoom_to(
        &mut self,
        scale: f64,
        at: Option<Point<Pixels>>,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(frame) = self.frame(window, cx) {
            self.zoomed = frame.zoom(self.zoomed, scale, at.map(spot));
            cx.notify();
        }
    }

    fn zoom_by(
        &mut self,
        factor: f64,
        at: Option<Point<Pixels>>,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(frame) = self.frame(window, cx) {
            let scale = self.zoomed.map_or(frame.fit, |zoomed| zoomed.scale);
            self.zoom_to(scale * factor, at, window, cx);
        }
    }

    fn scroll(&mut self, event: &ScrollEvent, window: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        let turned = f64::from(event.delta.pixel_delta(WHEEL_LINE).y);
        let factor = (turned * ZOOM_SPEED).exp();
        self.zoom_by(factor, Some(event.position), window, cx);
    }

    fn drag_to(&mut self, at: Point<Pixels>, cx: &mut Context<Self>) {
        if let (Some(held), Some(zoomed)) = (&mut self.held, &mut self.zoomed) {
            zoomed.corner.x += f64::from(at.x - held.x);
            zoomed.corner.y += f64::from(at.y - held.y);
            *held = at;
            cx.notify();
        }
    }

    fn drop(&mut self, cx: &mut Context<Self>) {
        if self.held.take().is_some() {
            cx.notify();
        }
    }

    fn listen_to_mouse(this: &Entity<Self>, window: &mut Window) {
        let entity = this.clone();
        window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
            if phase == DispatchPhase::Capture {
                entity.update(cx, |this, cx| {
                    if event.dragging() {
                        this.drag_to(event.position, cx);
                    } else {
                        this.drop(cx);
                    }
                });
            }
        });
        let entity = this.clone();
        window.on_mouse_event(move |event: &MouseUpEvent, phase, _, cx| {
            if phase == DispatchPhase::Capture && event.button == MouseButton::Left {
                entity.update(cx, |this, cx| this.drop(cx));
            }
        });
    }

    fn press_key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let Keystroke { modifiers, key, .. } = &event.keystroke;
        if modifiers.modified() {
            return;
        }
        match key.as_str() {
            "escape" => cx.emit(CloseViewer),
            "left" => self.step(-1, cx),
            "right" => self.step(1, cx),
            _ => {}
        }
    }

    fn step(&mut self, step: isize, cx: &mut Context<Self>) {
        if let Some(name) = self.canvas.read(cx).next_image(&self.name, step, cx) {
            self.name = name;
            self.zoomed = None;
            self.held = None;
            cx.notify();
        }
    }

    fn copy(&mut self, cx: &mut Context<Self>) {
        let Some((path, image)) = self.image(cx) else {
            return;
        };
        self.notice = Some(tr!("image-copying"));
        self.hiding = None;
        cx.notify();
        let renderer = cx.svg_renderer();
        let copying = cx.background_spawn(async move { images::copy(&path, &image, &renderer) });
        let canvas = self.canvas.downgrade();
        cx.spawn(async move |this, cx| {
            let failure = copying.await.err();
            let failure = failure.map(|error| tr!("image-uncopied", error = error.to_string()));
            let shown = this.update(cx, |this, cx| this.copied(failure.clone(), cx));
            if let (Err(_), Some(failure)) = (shown, failure) {
                let _ = canvas.update(cx, |canvas, cx| canvas.warn(failure, cx));
            }
        })
        .detach();
    }

    fn copied(&mut self, failure: Option<SharedString>, cx: &mut Context<Self>) {
        let shown_for = if failure.is_none() {
            NOTICE_TIME
        } else {
            FAILURE_TIME
        };
        self.notice = Some(failure.unwrap_or_else(|| tr!("image-copied")));
        self.hiding = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(shown_for).await;
            let _ = this.update(cx, |this, cx| {
                this.notice = None;
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn render_image(
        &self,
        path: &Path,
        image: &Image,
        area: Area,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let shown = match self.picture(path, cx) {
            Picture::Ready(data) => Some(images::draw(data, &image.edit)),
            _ => None,
        };
        let viewer = cx.weak_entity();
        div()
            .id("large-image")
            .test_support()
            .role(Role::Image)
            .aria_label(self.name.clone())
            .block_mouse_except_scroll()
            .absolute()
            .left(px(area.x as f32))
            .top(px(area.y as f32))
            .w(px(area.w as f32))
            .h(px(area.h as f32))
            .bg(self.canvas.read(cx).image_background(&self.name, cx))
            .map(|image| match (self.zoomed, self.held) {
                (None, _) => image,
                (_, None) => image.cursor_grab(),
                (_, Some(_)) => image.cursor_grabbing(),
            })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &MouseDownEvent, _, cx| {
                    this.held = Some(event.position);
                    cx.notify();
                }),
            )
            .child(
                div()
                    .id("image-menu")
                    .size_full()
                    .children(shown)
                    .context_menu(move |menu, _, _| {
                        let viewer = viewer.clone();
                        let copy = PopupMenuItem::new(tr!("image-copy-image"))
                            .icon(Icon::default().path("icons/copy.svg"))
                            .on_click(move |_, _, cx| {
                                let _ = viewer.update(cx, |viewer, cx| viewer.copy(cx));
                            });
                        menu.item(copy)
                    })
                    .occlude(true),
            )
    }

    fn render_tools(&self, frame: &Frame, cx: &Context<Self>) -> impl IntoElement + use<> {
        let scale = self.zoomed.map_or(frame.fit, |zoomed| zoomed.scale);
        let tool = |id: &'static str, label: SharedString, icon: &'static str| {
            Button::new(id)
                .ghost()
                .size(px(32.))
                .icon(Icon::default().path(icon).size_5())
                .accessibility_label(label.clone())
                .tooltip(label)
        };
        let real = frame.real;
        let tools = div()
            .id("viewer-tools")
            .role(Role::Toolbar)
            .aria_label(tr!("image-large-image"))
            .block_mouse_except_scroll()
            .flex()
            .items_center()
            .gap(px(4.))
            .h(px(48.))
            .px(px(8.))
            .rounded(px(8.))
            .bg(cx.theme().popover)
            .text_color(cx.theme().popover_foreground)
            .shadow_lg()
            .child(
                tool("zoom-out", tr!("image-zoom-out"), "icons/minus.svg")
                    .disabled(scale <= frame.fit)
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.zoom_by(1.0 / ZOOM_STEP, None, window, cx);
                    })),
            )
            .child(
                Button::new("real-size")
                    .ghost()
                    .h(px(32.))
                    .w(px(56.))
                    .label(format!("{:.0}%", scale / real * 100.0))
                    .tooltip(tr!("image-real-size"))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.zoom_to(real, None, window, cx);
                    })),
            )
            .child(
                tool("zoom-in", tr!("image-zoom-in"), "icons/plus.svg")
                    .disabled(scale >= frame.largest())
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.zoom_by(ZOOM_STEP, None, window, cx);
                    })),
            )
            .child(
                tool("fit", tr!("image-fit-to-the-window"), "icons/maximize.svg")
                    .disabled(self.zoomed.is_none())
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.zoomed = None;
                        cx.notify();
                    })),
            )
            .child(
                Button::new("edit-shown")
                    .ml(px(20.))
                    .h(px(32.))
                    .label(tr!("image-edit"))
                    .tooltip(tr!("image-edit-hint"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.held = None;
                        cx.emit(EditShown(this.name.clone()));
                    })),
            );
        let notice = self.notice.clone().map(|notice| {
            div()
                .id("viewer-notice")
                .role(Role::Status)
                .px(px(12.))
                .py(px(6.))
                .rounded(px(8.))
                .bg(cx.theme().popover)
                .text_color(cx.theme().popover_foreground)
                .text_size(px(13.))
                .shadow_lg()
                .child(notice)
        });
        div()
            .absolute()
            .left_0()
            .bottom(px(16.))
            .w_full()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(8.))
            .children(notice)
            .child(tools)
    }
}

fn spot(at: Point<Pixels>) -> Spot {
    Spot {
        x: at.x.into(),
        y: at.y.into(),
    }
}

impl Frame {
    fn new(image: &Image, window: Size<Pixels>, pixel: f64) -> Self {
        let size = image.seen_size();
        let (width, height) = (f64::from(window.width), f64::from(window.height));
        let across = (width - 2.0 * SIDE).max(1.0) / size.0;
        let down = (height - TOP - BOTTOM).max(1.0) / size.1;
        let room = across.min(down);
        let (fit, real) = if image.is_vector {
            (room, room)
        } else {
            (room.min(pixel), pixel)
        };
        Self {
            size,
            window,
            fit,
            real,
        }
    }

    fn largest(&self) -> f64 {
        self.real * MAX_ZOOM
    }

    fn center(&self) -> Spot {
        let (width, height) = (f64::from(self.window.width), f64::from(self.window.height));
        Spot {
            x: width / 2.0,
            y: TOP + (height - TOP - BOTTOM) / 2.0,
        }
    }

    fn area(&self, zoomed: Option<Zoomed>) -> Area {
        let scale = zoomed.map_or(self.fit, |zoomed| zoomed.scale);
        let (w, h) = (self.size.0 * scale, self.size.1 * scale);
        let center = self.center();
        let middle = Spot {
            x: center.x - w / 2.0,
            y: center.y - h / 2.0,
        };
        let corner = zoomed.map_or(middle, |zoomed| zoomed.corner);
        let place = |corner: f64, middle: f64, size: f64| {
            let reach = (size * (1.0 - self.fit / scale) / 2.0).max(0.0);
            corner.clamp(middle - reach, middle + reach)
        };
        Area {
            x: place(corner.x, middle.x, w),
            y: place(corner.y, middle.y, h),
            w,
            h,
        }
    }

    fn settle(&self, zoomed: Zoomed) -> Option<Zoomed> {
        let scale = zoomed.scale.min(self.largest());
        let Area { x, y, .. } = self.area(Some(Zoomed { scale, ..zoomed }));
        (scale > self.fit).then_some(Zoomed {
            scale,
            corner: Spot { x, y },
        })
    }

    fn zoom(&self, from: Option<Zoomed>, scale: f64, at: Option<Spot>) -> Option<Zoomed> {
        let scale = scale.min(self.largest());
        let area = self.area(from);
        let at = at.unwrap_or_else(|| self.center());
        let factor = scale * self.size.0 / area.w;
        let corner = Spot {
            x: at.x - (at.x - area.x) * factor,
            y: at.y - (at.y - area.y) * factor,
        };
        self.settle(Zoomed { scale, corner })
    }
}

impl EventEmitter<CloseViewer> for Viewer {}
impl EventEmitter<EditShown> for Viewer {}

impl Render for Viewer {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let pixels = f64::from(window.scale_factor());
        let shown = self.image(cx).map(|(path, image)| {
            let frame = Frame::new(&image, window.viewport_size(), 1.0 / pixels);
            self.zoomed = self.zoomed.and_then(|zoomed| frame.settle(zoomed));
            let area = frame.area(self.zoomed);
            let want = Want::new(path.clone(), &image, area.w * pixels);
            let plays = window.is_window_active();
            self.images
                .update(cx, |images, cx| images.show(vec![want], plays, cx));
            div()
                .size_full()
                .child(self.render_image(&path, &image, area, cx))
                .child(self.render_tools(&frame, cx))
        });
        let listening = cx.entity();
        let listener = canvas(
            |_, _, _| {},
            move |_, _, window, _| Self::listen_to_mouse(&listening, window),
        );
        div()
            .id("viewer")
            .test_support()
            .role(Role::Dialog)
            .aria_label(self.name.clone())
            .occlude()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::press_key))
            .on_click(cx.listener(|_, event: &ClickEvent, _, cx| {
                if event.click_count() == 1 {
                    cx.emit(CloseViewer);
                }
            }))
            .on_scroll(cx.listener(Self::scroll))
            .absolute()
            .inset_0()
            .overflow_hidden()
            .bg(SCRIM.opacity(0.7))
            .child(listener.absolute().size_full())
            .children(shown)
    }
}

#[cfg(test)]
impl Viewer {
    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn is_zoomed(&self) -> bool {
        self.zoomed.is_some()
    }
}

#[cfg(test)]
mod tests {
    use std::prelude::v1::test;

    use super::*;

    fn frame(width: f64, height: f64, is_vector: bool) -> Frame {
        let image = Image {
            width,
            height,
            title: None,
            edit: board::Edit::default(),
            is_vector,
            stamp: (None, 0),
        };
        Frame::new(&image, size(px(1120.), px(728.)), 1.0)
    }

    #[test]
    fn an_image_fits_and_only_a_vector_grows() {
        let rounded = |frame: Frame| {
            let Area { x, y, w, h } = frame.area(None);
            [x, y, w, h].map(f64::round)
        };
        assert_eq!(
            rounded(frame(4000.0, 2000.0, false)),
            [60.0, 98.0, 1000.0, 500.0]
        );
        assert_eq!(
            rounded(frame(100.0, 60.0, false)),
            [510.0, 318.0, 100.0, 60.0]
        );
        assert_eq!(
            rounded(frame(100.0, 60.0, true)),
            [60.0, 48.0, 1000.0, 600.0]
        );
    }

    #[test]
    fn zooming_keeps_the_point_under_the_cursor_and_the_image_in_sight() {
        let frame = frame(4000.0, 2400.0, false);
        let at = Spot { x: 400.0, y: 300.0 };
        let point = |zoomed| {
            let area = frame.area(zoomed);
            ((at.x - area.x) / area.w, (at.y - area.y) / area.h)
        };
        let before = point(None);
        let mut zoomed = None;
        for scale in [0.4, 1.0, 3.0, 99.0, 2.0] {
            zoomed = frame.zoom(zoomed, scale, Some(at));
            let after = point(zoomed);
            assert!((before.0 - after.0).abs() < 1e-9 && (before.1 - after.1).abs() < 1e-9);
            assert!(zoomed.unwrap().scale <= MAX_ZOOM);
        }
        for width in 1..3000 {
            let frame = self::frame(f64::from(width), 700.0, true);
            let scale = frame.fit;
            frame.area(Some(Zoomed { scale, corner: at }));
        }
        let tall = self::frame(300.0, 600.0, false);
        let corner = tall.area(None);
        let at = Spot {
            x: corner.x,
            y: corner.y + corner.h,
        };
        let zoomed = tall.zoom(None, tall.fit * 2.0, Some(at));
        let Area { x, y, w, h } = tall.area(zoomed);
        assert!(w < 1000.0 && (x - at.x).abs() < 1e-9 && (y + h - at.y).abs() < 1e-9);

        let far = Zoomed {
            scale: 1.0,
            corner: Spot { x: 9e9, y: -9e9 },
        };
        let area = frame.area(Some(far));
        assert_eq!((area.x, area.y), (60.0, 648.0 - 2400.0));
        assert!(frame.zoom(zoomed, 0.01, Some(at)).is_none());
    }
}

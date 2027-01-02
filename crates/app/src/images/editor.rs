use std::path::{Path, PathBuf};

use board::{Crop, Edit, Image};
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::{ActiveTheme, Disableable, Icon};
use gpui_kit::prelude::*;
use gpui_kit::*;

use crate::canvas::Canvas;
use crate::canvas::geometry::{Area, Spot};
use crate::i18n::tr;
use crate::images::{self, Images, Picture, Want};
use crate::theme::{KNOB, SCRIM, palette};

const SIDE: f64 = 60.0;
const TOP: f64 = 48.0;
const BOTTOM: f64 = 80.0;
const MIN_SIDE: f64 = 20.0;
const HANDLE: f64 = 8.0;
const HANDLE_HIT: f64 = 16.0;
const BAR: f64 = 6.0;
const DRAG_START: f64 = 3.0;
const NUDGE: f64 = 1.0;
const BIG_NUDGE: f64 = 10.0;

pub struct CloseImageEditor;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Side {
    Start,
    Middle,
    End,
}

#[derive(Clone, Copy)]
enum Grip {
    New,
    Move,
    Edge(Side, Side),
}

#[derive(Clone, Copy, Debug)]
enum Tool {
    Crop,
    RotateLeft,
    FlipHorizontal,
    FlipVertical,
}

impl Tool {
    const ALL: [Tool; 4] = [
        Tool::Crop,
        Tool::RotateLeft,
        Tool::FlipHorizontal,
        Tool::FlipVertical,
    ];

    fn id(self) -> &'static str {
        match self {
            Tool::Crop => "crop",
            Tool::RotateLeft => "rotate-left",
            Tool::FlipHorizontal => "flip-horizontal",
            Tool::FlipVertical => "flip-vertical",
        }
    }

    fn label(self) -> SharedString {
        match self {
            Tool::Crop => tr!("image-crop"),
            Tool::RotateLeft => tr!("image-rotate-left"),
            Tool::FlipHorizontal => tr!("image-flip-horizontal"),
            Tool::FlipVertical => tr!("image-flip-vertical"),
        }
    }

    fn icon(self) -> &'static str {
        match self {
            Tool::Crop => "icons/crop.svg",
            Tool::RotateLeft => "icons/rotate-ccw-square.svg",
            Tool::FlipHorizontal => "icons/square-centerline-dashed-horizontal.svg",
            Tool::FlipVertical => "icons/square-centerline-dashed-vertical.svg",
        }
    }
}

struct Held {
    grip: Grip,
    from: Spot,
    crop: Crop,
    is_moved: bool,
}

pub struct ImageEditor {
    canvas: Entity<Canvas>,
    name: String,
    images: Entity<Images>,
    focus: FocusHandle,
    saved: Edit,
    edit: Edit,
    is_cropping: bool,
    held: Option<Held>,
}

impl ImageEditor {
    pub fn new(
        canvas: Entity<Canvas>,
        name: String,
        edit: Edit,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let images = cx.new(|_| Images::default());
        cx.observe(&images, |_, _, cx| cx.notify()).detach();
        cx.observe(&canvas, |this, _, cx| {
            match this.image(cx) {
                None => cx.emit(CloseImageEditor),
                Some((_, image)) if image.edit != this.saved => {
                    if this.edit == this.saved {
                        this.edit = image.edit;
                        this.held = None;
                    }
                    this.saved = image.edit;
                }
                Some(_) => {}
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
            saved: edit,
            edit,
            is_cropping: false,
            held: None,
        }
    }

    fn image(&self, cx: &App) -> Option<(PathBuf, Image)> {
        self.canvas.read(cx).image(&self.name)
    }

    fn shown(&self, cx: &App) -> Option<(PathBuf, Image)> {
        let (path, mut image) = self.image(cx)?;
        image.edit = self.edit;
        if self.is_cropping {
            image.edit.crop = None;
        }
        Some((path, image))
    }

    fn picture(&self, path: &Path, cx: &App) -> Picture {
        let is_turned = (self.edit.rotate, self.edit.flip) != (self.saved.rotate, self.saved.flip);
        match self.images.read(cx).picture(path) {
            Picture::Ready(picture) => Picture::Ready(picture),
            loading if is_turned => loading,
            _ => self.canvas.read(cx).picture(path, cx),
        }
    }

    fn area(&self, window: &Window, cx: &App) -> Option<Area> {
        let (_, image) = self.shown(cx)?;
        Some(fit(&image, window.viewport_size()))
    }

    fn use_tool(&mut self, tool: Tool, cx: &mut Context<Self>) {
        self.held = None;
        match tool {
            Tool::Crop => self.is_cropping = !self.is_cropping,
            Tool::RotateLeft => self.edit = self.edit.rotated_left(),
            Tool::FlipHorizontal => self.edit = self.edit.flipped_across(),
            Tool::FlipVertical => self.edit = self.edit.flipped_down(),
        }
        cx.notify();
    }

    fn press(&mut self, grip: Grip, at: Point<Pixels>, cx: &mut Context<Self>) {
        cx.stop_propagation();
        self.held = Some(Held {
            grip,
            from: spot(at),
            crop: self.edit.seen(),
            is_moved: false,
        });
        cx.notify();
    }

    fn drag_to(&mut self, at: Point<Pixels>, window: &Window, cx: &mut Context<Self>) {
        let area = self.area(window, cx);
        let (Some(held), Some(area)) = (&mut self.held, area) else {
            return;
        };
        let at = spot(at);
        held.is_moved |= (at.x - held.from.x).hypot(at.y - held.from.y) >= DRAG_START;
        if held.is_moved {
            let crop = dragged(held.crop, held.grip, held.from, at, area);
            self.edit = self.edit.cropped(crop);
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
        window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
            if phase == DispatchPhase::Capture {
                entity.update(cx, |this, cx| {
                    if event.dragging() {
                        this.drag_to(event.position, window, cx);
                    } else {
                        this.drop(cx);
                    }
                });
            }
        });
        let entity = this.clone();
        window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
            if phase == DispatchPhase::Capture && event.button == MouseButton::Left {
                entity.update(cx, |this, cx| {
                    this.drag_to(event.position, window, cx);
                    this.drop(cx);
                });
            }
        });
    }

    fn press_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Keystroke { modifiers, key, .. } = &event.keystroke;
        if modifiers.modified() && *modifiers != Modifiers::shift() {
            return;
        }
        let step = if modifiers.shift { BIG_NUDGE } else { NUDGE };
        match key.as_str() {
            "escape" => cx.emit(CloseImageEditor),
            "left" => self.nudge(-step, 0.0, window, cx),
            "right" => self.nudge(step, 0.0, window, cx),
            "up" => self.nudge(0.0, -step, window, cx),
            "down" => self.nudge(0.0, step, window, cx),
            _ => {}
        }
    }

    fn nudge(&mut self, dx: f64, dy: f64, window: &Window, cx: &mut Context<Self>) {
        if let Some(area) = self.area(window, cx)
            && self.is_cropping
            && self.held.is_none()
        {
            let to = Spot { x: dx, y: dy };
            let crop = dragged(self.edit.seen(), Grip::Move, Spot::default(), to, area);
            self.edit = self.edit.cropped(crop);
            cx.notify();
        }
    }

    fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.canvas.update(cx, |canvas, cx| {
            canvas.edit_image(&self.name, self.edit, window, cx);
        });
        cx.emit(CloseImageEditor);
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
        div()
            .id("edited-image")
            .test_support()
            .role(Role::Image)
            .aria_label(self.name.clone())
            .absolute()
            .left(px(area.x as f32))
            .top(px(area.y as f32))
            .w(px(area.w as f32))
            .h(px(area.h as f32))
            .bg(self.canvas.read(cx).image_background(&self.name, cx))
            .children(shown)
            .when(self.is_cropping, |image| {
                image
                    .cursor_crosshair()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, event: &MouseDownEvent, _, cx| {
                            this.press(Grip::New, event.position, cx);
                        }),
                    )
                    .children(self.render_crop(area, cx))
            })
    }

    fn render_crop(&self, area: Area, cx: &Context<Self>) -> [AnyElement; 5] {
        let Crop { x, y, w, h } = self.edit.seen();
        let (left, top) = (x * area.w, y * area.h);
        let (right, bottom) = (left + w * area.w, top + h * area.h);
        let shade = |x: f64, y: f64, right: f64, bottom: f64| {
            let shade = place(x, y, right - x, bottom - y);
            shade.bg(SCRIM.opacity(0.5)).into_any_element()
        };
        let selection = place(left, top, right - left, bottom - top);
        [
            shade(0.0, 0.0, area.w, top),
            shade(0.0, bottom, area.w, area.h),
            shade(0.0, top, left, bottom),
            shade(right, top, area.w, bottom),
            self.render_selection(selection, cx).into_any_element(),
        ]
    }

    fn render_selection(&self, selection: Div, cx: &Context<Self>) -> impl IntoElement + use<> {
        let focus = palette(cx).focus;
        let line = || div().absolute().bg(KNOB.opacity(0.4));
        let thirds = [1.0, 2.0].into_iter().flat_map(|part| {
            let at = relative(part / 3.0);
            [
                line().left(at).top_0().w(px(1.)).h_full(),
                line().top(at).left_0().h(px(1.)).w_full(),
            ]
        });
        let sides = [Side::Start, Side::Middle, Side::End];
        let grips = sides.into_iter().flat_map(|across| {
            let down = sides.into_iter();
            down.filter(move |down| (across, *down) != (Side::Middle, Side::Middle))
                .map(move |down| (across, down))
        });
        let (corners, edges): (Vec<_>, Vec<_>) =
            grips.partition(|(across, down)| *across != Side::Middle && *down != Side::Middle);
        let grips = edges.into_iter().chain(corners);
        let grips = grips.map(|(across, down)| self.render_grip(across, down, cx));
        selection
            .id("crop-selection")
            .test_support()
            .cursor_move()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &MouseDownEvent, _, cx| {
                    this.press(Grip::Move, event.position, cx);
                }),
            )
            .children(thirds)
            .child(
                div()
                    .absolute()
                    .inset(px(-1.))
                    .border_1()
                    .border_color(focus),
            )
            .children(grips)
    }

    fn render_grip(
        &self,
        across: Side,
        down: Side,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let size = |side: Side, other: Side| match (side, other) {
            (Side::Middle, _) => relative(1.0),
            (_, Side::Middle) => px(BAR as f32).into(),
            _ => px(HANDLE_HIT as f32).into(),
        };
        let half = |other: Side| {
            let size = if other == Side::Middle {
                BAR
            } else {
                HANDLE_HIT
            };
            px(-size as f32 / 2.)
        };
        let dot = div()
            .flex_none()
            .size(px(HANDLE as f32))
            .rounded_full()
            .bg(palette(cx).focus)
            .border_1()
            .border_color(KNOB.opacity(0.7));
        div()
            .id(format!("crop-{}", grip_name(across, down)))
            .test_support()
            .absolute()
            .flex()
            .items_center()
            .justify_center()
            .w(size(across, down))
            .h(size(down, across))
            .map(|grip| match across {
                Side::End => grip.right(half(down)),
                Side::Start => grip.left(half(down)),
                Side::Middle => grip.left_0(),
            })
            .map(|grip| match down {
                Side::End => grip.bottom(half(across)),
                Side::Start => grip.top(half(across)),
                Side::Middle => grip.top_0(),
            })
            .map(|grip| match (across, down) {
                (_, Side::Middle) => grip.cursor_ew_resize(),
                (Side::Middle, _) => grip.cursor_ns_resize(),
                _ if across == down => grip.cursor_nwse_resize(),
                _ => grip.cursor_nesw_resize(),
            })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                    this.press(Grip::Edge(across, down), event.position, cx);
                }),
            )
            .child(dot)
    }

    fn render_tools(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let is_changed = self.edit != self.saved;
        let edits = Tool::ALL.map(|tool| {
            let is_on = matches!(tool, Tool::Crop) && self.is_cropping;
            let edge = cx.theme().popover_foreground;
            Button::new(tool.id())
                .ghost()
                .size(px(32.))
                .border(px(1.5))
                .border_color(if is_on { edge } else { transparent_black() })
                .icon(Icon::default().path(tool.icon()).size_5())
                .accessibility_label(tool.label())
                .tooltip(tool.label())
                .on_click(cx.listener(move |this, _, _, cx| this.use_tool(tool, cx)))
        });
        let tools = div()
            .id("image-edit-tools")
            .role(Role::Toolbar)
            .aria_label(tr!("image-edit-image"))
            .flex()
            .items_center()
            .gap(px(4.))
            .h(px(48.))
            .px(px(8.))
            .rounded(px(8.))
            .bg(cx.theme().popover)
            .text_color(cx.theme().popover_foreground)
            .shadow_lg()
            .children(edits)
            .child(
                Button::new("edit-cancel")
                    .ml(px(20.))
                    .h(px(32.))
                    .label(if is_changed {
                        tr!("image-discard")
                    } else {
                        tr!("image-cancel")
                    })
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(CloseImageEditor))),
            )
            .child(
                Button::new("edit-save")
                    .primary()
                    .h(px(32.))
                    .label(tr!("image-save"))
                    .disabled(!is_changed)
                    .on_click(cx.listener(|this, _, window, cx| this.save(window, cx))),
            );
        div()
            .absolute()
            .left_0()
            .bottom(px(16.))
            .w_full()
            .flex()
            .justify_center()
            .child(tools)
    }
}

fn spot(at: Point<Pixels>) -> Spot {
    Spot {
        x: at.x.into(),
        y: at.y.into(),
    }
}

fn place(x: f64, y: f64, w: f64, h: f64) -> Div {
    div()
        .absolute()
        .left(px(x as f32))
        .top(px(y as f32))
        .w(px(w as f32))
        .h(px(h as f32))
}

fn grip_name(across: Side, down: Side) -> &'static str {
    match (down, across) {
        (Side::Start, Side::Start) => "top-left",
        (Side::Start, Side::Middle) => "top",
        (Side::Start, Side::End) => "top-right",
        (Side::Middle, Side::Start) => "left",
        (Side::Middle, _) => "right",
        (Side::End, Side::Start) => "bottom-left",
        (Side::End, Side::Middle) => "bottom",
        (Side::End, Side::End) => "bottom-right",
    }
}

fn fit(image: &Image, window: Size<Pixels>) -> Area {
    let (width, height) = image.seen_size();
    let across = (f64::from(window.width) - 2.0 * SIDE).max(1.0);
    let down = (f64::from(window.height) - TOP - BOTTOM).max(1.0);
    let scale = (across / width).min(down / height);
    let (w, h) = (width * scale, height * scale);
    Area {
        x: SIDE + (across - w) / 2.0,
        y: TOP + (down - h) / 2.0,
        w,
        h,
    }
}

fn dragged(crop: Crop, grip: Grip, from: Spot, to: Spot, area: Area) -> Crop {
    let (dx, dy) = ((to.x - from.x) / area.w, (to.y - from.y) / area.h);
    let least = |size: f64| (MIN_SIDE / size).min(1.0);
    let edge = |side: Side, start: f64, size: f64, by: f64, least: f64| match side {
        Side::Start => span(start + size, start + by, least),
        Side::Middle => (start, size),
        Side::End => span(start, start + size + by, least),
    };
    let ((x, w), (y, h)) = match grip {
        Grip::New => {
            let (x, y) = ((from.x - area.x) / area.w, (from.y - area.y) / area.h);
            (
                span(x, x + dx, least(area.w)),
                span(y, y + dy, least(area.h)),
            )
        }
        Grip::Move => (
            ((crop.x + dx).min(1.0 - crop.w).max(0.0), crop.w),
            ((crop.y + dy).min(1.0 - crop.h).max(0.0), crop.h),
        ),
        Grip::Edge(across, down) => (
            edge(across, crop.x, crop.w, dx, least(area.w)),
            edge(down, crop.y, crop.h, dy, least(area.h)),
        ),
    };
    Crop { x, y, w, h }
}

fn span(anchor: f64, to: f64, least: f64) -> (f64, f64) {
    let to = to.clamp(0.0, 1.0);
    let size = (to - anchor).abs().max(least);
    let start = if to >= anchor { anchor } else { anchor - size };
    (start.min(1.0 - size).max(0.0), size)
}

impl EventEmitter<CloseImageEditor> for ImageEditor {}

impl Render for ImageEditor {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let shown = self.shown(cx).map(|(path, image)| {
            let area = fit(&image, window.viewport_size());
            let pixels = area.w * f64::from(window.scale_factor());
            let want = Want::new(path.clone(), &image, pixels);
            let plays = window.is_window_active();
            self.images
                .update(cx, |images, cx| images.show(vec![want], plays, cx));
            self.render_image(&path, &image, area, cx)
        });
        let listening = cx.entity();
        let listener = canvas(
            |_, _, _| {},
            move |_, _, window, _| Self::listen_to_mouse(&listening, window),
        );
        div()
            .id("image-editor")
            .test_support()
            .role(Role::Dialog)
            .aria_label(tr!("image-edit-named", image = self.name.as_str()))
            .occlude()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::press_key))
            .absolute()
            .inset_0()
            .overflow_hidden()
            .bg(SCRIM.opacity(0.7))
            .child(listener.absolute().size_full())
            .children(shown)
            .child(self.render_tools(cx))
    }
}

#[cfg(test)]
mod tests {
    use std::prelude::v1::test;

    use super::*;
    use crate::icons::Assets;

    const AREA: Area = Area {
        x: 100.0,
        y: 50.0,
        w: 400.0,
        h: 200.0,
    };

    fn drag(crop: [f64; 4], grip: Grip, from: (f64, f64), to: (f64, f64)) -> [f64; 4] {
        let [x, y, w, h] = crop;
        let at = |(x, y)| Spot { x, y };
        let crop = dragged(Crop { x, y, w, h }, grip, at(from), at(to), AREA);
        [crop.x, crop.y, crop.w, crop.h].map(|n| (n * 1000.0).round() / 1000.0)
    }

    #[test]
    fn every_tool_has_its_icon() {
        for tool in Tool::ALL {
            let icon = Assets.load(tool.icon()).ok().flatten();
            assert!(icon.is_some(), "{tool:?}");
        }
    }

    #[test]
    fn each_grip_moves_only_its_sides() {
        let half = [0.25, 0.25, 0.5, 0.5];
        let by = |grip, dx, dy| drag(half, grip, (0.0, 0.0), (dx, dy));
        let (start, middle, end) = (Side::Start, Side::Middle, Side::End);
        assert_eq!(by(Grip::Edge(end, end), 40.0, 20.0), [0.25, 0.25, 0.6, 0.6]);
        assert_eq!(
            by(Grip::Edge(start, middle), 40.0, 20.0),
            [0.35, 0.25, 0.4, 0.5]
        );
        assert_eq!(
            by(Grip::Edge(middle, start), 40.0, -20.0),
            [0.25, 0.15, 0.5, 0.6]
        );
        assert_eq!(by(Grip::Move, 40.0, -900.0), [0.35, 0.0, 0.5, 0.5]);
        assert_eq!(by(Grip::Move, 900.0, 900.0), [0.5, 0.5, 0.5, 0.5]);
    }

    #[test]
    fn a_crop_is_never_too_small_nor_outside() {
        let half = [0.25, 0.25, 0.5, 0.5];
        let corner = Grip::Edge(Side::End, Side::End);
        let far = drag(half, corner, (0.0, 0.0), (900.0, 900.0));
        assert_eq!(far, [0.25, 0.25, 0.75, 0.75]);
        let small = drag(half, corner, (0.0, 0.0), (-195.0, -95.0));
        assert_eq!(small, [0.25, 0.25, 0.05, 0.1]);
        let crossed = drag(half, corner, (0.0, 0.0), (-280.0, -140.0));
        assert_eq!(crossed, [0.05, 0.05, 0.2, 0.2]);
        let tiny = [0.98, 0.0, 0.02, 1.0];
        let kept = drag(
            tiny,
            Grip::Edge(Side::End, Side::Middle),
            (0.0, 0.0),
            (1.0, 0.0),
        );
        assert_eq!(kept, [0.95, 0.0, 0.05, 1.0]);
    }

    #[test]
    fn a_new_crop_goes_from_the_press_to_the_cursor() {
        let new = drag(
            [0.0, 0.0, 1.0, 1.0],
            Grip::New,
            (300.0, 150.0),
            (200.0, 200.0),
        );
        assert_eq!(new, [0.25, 0.5, 0.25, 0.25]);
    }
}

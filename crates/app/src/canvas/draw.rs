use std::path::PathBuf;

use board::{Board, Card, Content, Style, search};
use gpui_kit::component::ActiveTheme;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::caption::draw_caption;
use super::card::{
    BOARD_NAME_SIZE, BOARD_TILE, BOARD_WIDTH, BoardLook, HEADING_PADDING, Leads, PADDING,
    PAGE_WIDTH, Placed, ROW_HEIGHT, ROW_TILE, SWATCH_COLOR, SWATCH_NAME,
};
use super::clip::FADED;
use super::create::drop_offset;
use super::files::{draw_file, draw_link, paper_box};
use super::geometry::Area;
use super::mouse::{Action, Side};
use super::pan::keep_presses;
use super::{Canvas, SAME_HEIGHT, columns};
use crate::i18n::tr;
use crate::images::{self, Picture, Want};
use crate::note::editor::Editor;
use crate::note::{HEADING_SIZE, LINE_HEIGHT, PageView};
use crate::theme::{self, HEADING_FONT, ink_on, palette};
use crate::toolbar::Kind;

const PAGE_MARGIN: f64 = 8.0;
const HEADING_WIDTH: f64 = 400.0;
const PREVIEW_WIDTH: f64 = 200.0;
pub(super) const BORDER: Pixels = px(1.);
pub(super) const SELECTION_WIDTH: Pixels = px(2.);
pub(super) const EDGE: Pixels = px(6.);
pub(super) const GRIP_SIZE: f64 = 14.0;
pub(super) const MIN_GRIP: Pixels = px(10.);
pub(super) const GRIP: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 12 12" fill="none" stroke="#000" stroke-width="1.2" stroke-linecap="round"><path d="M11 3 3 11M11 7 7 11"/></svg>"##;
const ARROW: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#000" stroke-width="3" stroke-linecap="round" stroke-linejoin="round"><path d="M7 7h10v10M7 17 17 7"/></svg>"##;
pub(super) const LINE_HALF: f64 = 60.0;
const LINE_DRAFT: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 120 120"><path d="M0 120 114 6" stroke="#000" stroke-width="2"/><path d="M120 0 116 11 109 4z"/></svg>"##;
const PAGE_SHADOW: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="-8 -8 72 88"><filter id="soft" x="-20%" y="-20%" width="140%" height="140%"><feGaussianBlur stdDeviation="2"/></filter><path d="M0 1h40l16 16v56H0z" filter="url(#soft)"/></svg>"##;
const PAGE_SHEET: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="-8 -8 72 88"><path d="M0 0h40l16 16v56H0z"/></svg>"##;
const PAGE_EDGE: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="-8 -8 72 88"><path d="M0 0h40l16 16v56H0z" fill="none" stroke="#000" stroke-width="2"/></svg>"##;
const PAGE_FOLD: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="-8 -8 72 88"><path d="M40 0v16h16z"/></svg>"##;
const PAGE_MARKS: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="-8 -8 72 88"><path d="M13 33v-3h12v3M19 30v13M16.5 43h5M31 32h12M31 40h12M13 51h30" fill="none" stroke="#000" stroke-width="2.4"/></svg>"##;
const AIM_GAP: f64 = 6.0;
const AIM_RADIUS: f64 = 14.0;

impl Canvas {
    pub(super) fn render_card(&self, index: usize, cx: &Context<Self>) -> impl IntoElement + use<> {
        let card = &self.cards[index];
        let at = self.view.to_screen(card.spot);
        let editor = self
            .editing
            .as_ref()
            .filter(|editing| editing.index == index && editing.title.is_none())
            .map(|editing| &editing.editor);
        let is_selected = self.selected.contains(&card.name) && editor.is_none();
        let ring = BoxShadow::new(px(0.), px(0.), palette(cx).text).spread_radius(SELECTION_WIDTH);
        let is_cut_out = self.is_cut_out(&card.name, cx);
        let shadow = if is_selected && !is_cut_out {
            vec![ring]
        } else {
            Vec::new()
        };
        let zoom = self.view.zoom;
        let has_shadow = !card.is_compact() && card.image.is_none() && !card.is_heading();
        let cut_ring = (is_selected && is_cut_out && has_shadow)
            .then(|| selection_ring(cx).rounded(px((4.0 * zoom) as f32)));
        let drawn = match &card.look {
            _ if card.is_compact() => {
                let file = card.picture_file(self.folder.join(&card.name));
                let picture = self.picture(&file, cx);
                let name = self.render_name(index, cx);
                let row = card.slot.map(|_| card.width);
                draw_compact(
                    card,
                    picture,
                    name,
                    row,
                    is_selected && !is_cut_out,
                    zoom,
                    cx,
                )
            }
            _ if card.image.is_some() => {
                let picture = self.images.read(cx).picture(&self.folder.join(&card.name));
                draw_picture(
                    card,
                    picture,
                    self.render_caption(card, cx),
                    is_selected,
                    zoom,
                    cx,
                )
            }
            _ if card.is_heading() => {
                let ring = is_selected.then(|| selection_ring(cx));
                card_box(card, editor, zoom, cx).relative().children(ring)
            }
            _ => match &card.link {
                _ if let Some(file) = &card.file
                    && self.is_player(card) =>
                {
                    self.render_player(card, file, cx)
                }
                Some(link) => draw_link(card, link, self.preview_picture(card, cx), zoom, cx),
                None => card_box(card, editor, zoom, cx),
            }
            .shadow(shadow),
        };
        let (this, name) = (cx.entity(), card.name.clone());
        let measure = canvas(
            move |bounds, window, cx| {
                this.update(cx, |this, cx| {
                    if let Some(card) = this.cards.get_mut(index) {
                        let height = f64::from(bounds.size.height) / zoom;
                        let is_other = (card.drawn_height - height).abs() > SAME_HEIGHT;
                        card.drawn_height = height;
                        let is_stacked = card.slot.is_some();
                        if is_other && (is_stacked || card.has_copies) {
                            this.is_unsettled |= is_stacked;
                            cx.on_next_frame(window, |_, _, cx| cx.notify());
                        }
                    }
                });
            },
            |_, _, _, _| {},
        );
        let press = |name: String| {
            cx.listener(move |this, event, window, cx| this.press(&name, event, window, cx))
        };
        let padlock = self.render_padlock(card.padlock(), cx);
        let is_fixed = card.is_compact() || card.is_swatch() || card.slot.is_some();
        let is_fixed = is_fixed || card.is_lost || card.place.is_locked;
        let sides = (!is_fixed).then(|| self.render_sides(index, cx));
        let aim = (self.drop_board.as_ref() == Some(&card.name)).then(|| {
            div()
                .absolute()
                .inset(px(-(AIM_GAP * zoom) as f32) - SELECTION_WIDTH)
                .border(SELECTION_WIDTH)
                .border_color(palette(cx).focus)
                .rounded(px((AIM_RADIUS * zoom) as f32))
        });
        div()
            .id(format!("card-{name}"))
            .when(is_cut_out, |card| card.opacity(FADED))
            .when(self.is_editing(index), keep_presses)
            .group("card")
            .child(drawn)
            .children(cut_ring)
            .children(aim)
            .children(sides.into_iter().flatten())
            .children(self.render_copies(card, cx))
            .children(self.render_badge(
                search::Place::Card(card.name.clone()),
                card.badge_area(),
                &card.place.tags,
                cx,
            ))
            .children(self.render_bubble(
                search::Place::Card(card.name.clone()),
                card.comment_bubble(),
                card.place.comment.as_ref(),
                cx,
            ))
            .children(padlock.map(|it| it.on_mouse_down(MouseButton::Left, press(name.clone()))))
            .child(measure.absolute().size_full())
            .absolute()
            .left(px(at.x as f32))
            .top(px(at.y as f32))
            .on_mouse_down(MouseButton::Left, press(name.clone()))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                    let index = this.index_of(&name);
                    let is_written =
                        |at| this.is_editing(at) || this.is_naming(at) || this.is_captioning(&name);
                    if !index.is_some_and(is_written) {
                        let place = search::Place::Card(name.clone());
                        this.press_place(place, event, window, cx);
                    }
                }),
            )
    }

    fn render_sides(&self, index: usize, cx: &Context<Self>) -> Vec<Stateful<Div>> {
        let card = &self.cards[index].name;
        let is_selected = self.selected.contains(card);
        let side = |id: &'static str, side: Side| {
            let name = card.clone();
            div().id(id).absolute().on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event, window, cx| {
                    this.press_side(&name, side, event, window, cx);
                }),
            )
        };
        let size = px((GRIP_SIZE * self.view.zoom) as f32);
        let hit = size.max(MIN_GRIP);
        let is_flat = self.cards[index].is_heading() || self.cards[index].file.is_some();
        let corner = if is_flat {
            side("corner", Side::Right).cursor_ew_resize()
        } else {
            side("corner", Side::Corner).cursor_nwse_resize()
        };
        let mut sides = vec![
            side("right", Side::Right)
                .top_0()
                .bottom_0()
                .right(-EDGE / 2.)
                .w(EDGE)
                .cursor_ew_resize(),
            corner
                .right_0()
                .bottom_0()
                .size(hit)
                .flex()
                .items_end()
                .justify_end()
                .child(
                    svg()
                        .data(GRIP)
                        .size(size)
                        .text_color(palette(cx).subtle)
                        .when(!is_selected, |grip| {
                            grip.opacity(0.)
                                .group_hover("card", |grip| grip.opacity(1.))
                        }),
                ),
        ];
        if !is_flat {
            let bottom = side("bottom", Side::Bottom)
                .left_0()
                .right_0()
                .bottom(-EDGE / 2.)
                .h(EDGE)
                .cursor_ns_resize();
            sides.insert(1, bottom);
        }
        sides
    }

    pub(super) fn render_box(&self, cx: &App) -> Option<impl IntoElement + use<>> {
        let drag = self.drag.as_ref()?;
        if !matches!(drag.action, Action::Select { .. } | Action::Mark) {
            return None;
        }
        let Area { x, y, w, h } =
            Area::between(self.view.to_screen(drag.from), self.on_canvas(drag.cursor));
        let colors = palette(cx);
        Some(
            div()
                .absolute()
                .left(px(x as f32))
                .top(px(y as f32))
                .w(px(w as f32))
                .h(px(h as f32))
                .border_1()
                .border_dashed()
                .border_color(colors.box_edge)
                .bg(colors.box_fill),
        )
    }
}

pub(super) fn selection_ring(cx: &App) -> Div {
    div()
        .absolute()
        .inset(-SELECTION_WIDTH)
        .border(SELECTION_WIDTH)
        .border_color(palette(cx).text)
}

fn draw_heading(card: &Placed, editor: Option<&Entity<Editor>>, zoom: f64, cx: &App) -> Div {
    let scaled = |length: f64| px((length * zoom) as f32);
    let ((side, top), (text_size, line_height)) = (HEADING_PADDING, HEADING_SIZE);
    div()
        .w(scaled(card.width))
        .min_h(scaled(line_height + 2.0 * top))
        .py(scaled(top))
        .px(scaled(side))
        .font_family(HEADING_FONT)
        .font_weight(FontWeight::SEMIBOLD)
        .text_size(scaled(text_size))
        .line_height(scaled(line_height))
        .map(|heading| match editor {
            Some(editor) => heading.child(Editor::draw(editor, None, zoom, cx)),
            None => heading.child(PageView::new(&card.page, card.print(), zoom)),
        })
}

fn draw_swatch(card: &Placed, zoom: f64, cx: &App) -> Div {
    let scaled = |length: f64| px((length * zoom) as f32);
    let color = board::parse_color(card.text.trim()).unwrap_or(theme::EMPTY_SWATCH);
    div()
        .w(scaled(card.width))
        .rounded(scaled(4.0))
        .border(BORDER)
        .border_color(cx.theme().border)
        .bg(cx.theme().background)
        .child(
            div()
                .h(scaled(SWATCH_COLOR) - BORDER)
                .rounded_t(scaled(4.0) - BORDER)
                .bg(rgb(color)),
        )
        .child(
            div()
                .h(scaled(SWATCH_NAME) - BORDER)
                .flex()
                .items_center()
                .px(scaled(PADDING))
                .font_family(cx.theme().mono_font_family.clone())
                .text_size(scaled(12.0))
                .line_height(scaled(16.0))
                .text_color(cx.theme().muted_foreground)
                .child(board::write_color(color).to_uppercase()),
        )
}

pub(super) fn card_box(card: &Placed, editor: Option<&Entity<Editor>>, zoom: f64, cx: &App) -> Div {
    match card.style() {
        Some(Style::Heading) => return draw_heading(card, editor, zoom, cx),
        Some(Style::Swatch) => return draw_swatch(card, zoom, cx),
        _ => {}
    }
    if let Some(link) = &card.link {
        return draw_link(card, link, None, zoom, cx);
    }
    if let Some(file) = &card.file {
        return draw_file(card, file, zoom, cx);
    }
    let scaled = |length: f64| px((length * zoom) as f32);
    let page = editor.map_or(&*card.page, |editor| editor.read(cx).page());
    let padding = if card.is_note && page.is_only_a_table() {
        px(0.)
    } else {
        scaled(PADDING) - BORDER
    };
    paper_box(card, zoom, cx)
        .map(|card_box| match card.height {
            Some(height) if card.is_note => card_box.h(scaled(height)).overflow_hidden(),
            Some(height) => card_box.min_h(scaled(height)),
            None => card_box,
        })
        .p(padding)
        .when(editor.is_some(), |card_box| {
            card_box.border_color(cx.theme().ring)
        })
        .when(card.is_lost, |card_box| {
            card_box.text_color(palette(cx).subtle)
        })
        .when(
            !card.is_note && !card.is_lost && card.paper().is_none(),
            |card_box| card_box.bg(cx.theme().secondary),
        )
        .map(|card_box| {
            if let Some(editor) = editor {
                card_box.child(Editor::draw(editor, card.text_height(), zoom, cx))
            } else if card.is_note {
                card_box.child(PageView::new(&card.page, card.print(), zoom))
            } else {
                card_box.child(card.text.clone())
            }
        })
}

pub(super) fn draw_picture(
    card: &Placed,
    picture: Picture,
    caption: Option<impl IntoElement>,
    is_selected: bool,
    zoom: f64,
    cx: &App,
) -> Div {
    let scaled = |length: f64| px((length * zoom) as f32);
    let ring = is_selected.then(|| selection_ring(cx));
    let Some(image) = card.image.as_ref() else {
        return div();
    };
    let size = |element: Div| {
        let (width, height) = image.seen_size();
        let height = card.width * height / width;
        element.w(scaled(card.width)).h(scaled(height))
    };
    let shown = match picture {
        Picture::Failed => {
            return card_box(card, None, zoom, cx).relative().children(ring);
        }
        Picture::Loading => size(div()).bg(cx.theme().secondary),
        Picture::Ready(data) => size(div())
            .when_some(card.paper(), |shown, paper| shown.bg(paper.color))
            .child(images::draw(data, &image.edit)),
    };
    div()
        .relative()
        .w(scaled(card.width))
        .child(shown)
        .children(caption)
        .children(ring)
}

fn draw_tile(look: &BoardLook, picture: Picture, size: Pixels, radius: Pixels, cx: &App) -> Div {
    let has_image = look.cover.as_ref().is_some_and(|it| it.image.is_some());
    let tile = div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(size)
        .rounded(radius);
    match picture {
        Picture::Loading if has_image => tile.bg(cx.theme().secondary),
        Picture::Ready(data) if has_image => tile.child(images::draw_cover(data, radius)),
        _ if look.leads == Leads::Nowhere => tile
            .bg(palette(cx).track)
            .child(look.glyph.draw(size / 2., ink_on(look.color))),
        _ => tile
            .bg(rgb(look.color))
            .child(look.glyph.draw(size / 2., ink_on(look.color))),
    }
}

fn draw_icon(
    look: &BoardLook,
    picture: Picture,
    (size, radius): (Pixels, Pixels),
    shadow: Vec<BoxShadow>,
    zoom: f64,
    cx: &App,
) -> Div {
    let tile = draw_tile(look, picture, size, radius, cx).shadow(shadow);
    if look.leads == Leads::Inside {
        return tile;
    }
    let scaled = |length: f64| px((length * zoom) as f32);
    let shade = black().opacity(0.1);
    let arrow = div()
        .id("shortcut")
        .role(Role::Image)
        .aria_label(tr!("card-shortcut"))
        .tooltip(|window, cx| Tooltip::new(tr!("card-shortcut")).build(window, cx))
        .absolute()
        .left(scaled(-4.0))
        .bottom(scaled(-4.0))
        .flex()
        .items_center()
        .justify_center()
        .size(scaled(20.0))
        .rounded(scaled(5.0))
        .bg(cx.theme().background)
        .shadow(vec![
            BoxShadow::new(px(0.), scaled(1.0), shade).blur_radius(scaled(3.0)),
            BoxShadow::new(px(0.), scaled(1.0), shade)
                .blur_radius(scaled(2.0))
                .spread_radius(scaled(-1.0)),
        ])
        .child(
            svg()
                .data(ARROW)
                .size(scaled(14.0))
                .text_color(palette(cx).text),
        );
    div().relative().flex_none().child(tile).child(arrow)
}

fn draw_page(card: &Placed, height: f64, is_selected: bool, zoom: f64, cx: &App) -> Div {
    let scale = height / BOARD_TILE * zoom;
    let scaled = |length: f64| px((length * scale) as f32);
    let colors = palette(cx);
    let paper = card.paper();
    let sheet = if cx.theme().is_dark() {
        colors.button_edge
    } else {
        colors.page
    };
    let layer = |drawing: &'static [u8], color: Hsla| {
        svg()
            .data(drawing)
            .absolute()
            .left(scaled(-PAGE_MARGIN))
            .top(scaled(-PAGE_MARGIN))
            .w(scaled(PAGE_WIDTH + 2.0 * PAGE_MARGIN))
            .h(scaled(BOARD_TILE + 2.0 * PAGE_MARGIN))
            .text_color(color)
    };
    let ink = paper.as_ref().map_or(colors.text, |paper| paper.ink);
    div()
        .relative()
        .flex_none()
        .w(scaled(PAGE_WIDTH))
        .h(scaled(BOARD_TILE))
        .child(layer(PAGE_SHADOW, colors.shade.opacity(0.2)))
        .child(layer(PAGE_SHEET, paper.map_or(sheet, |paper| paper.color)))
        .child(layer(PAGE_FOLD, colors.shade.opacity(0.12)))
        .child(layer(PAGE_MARKS, ink))
        .children(is_selected.then(|| layer(PAGE_EDGE, colors.text)))
}

pub(super) fn draw_compact(
    card: &Placed,
    picture: Picture,
    name: AnyElement,
    row: Option<f64>,
    is_selected: bool,
    zoom: f64,
    cx: &App,
) -> Div {
    let scaled = |length: f64| px((length * zoom) as f32);
    let (side, radius) = match row {
        Some(_) => (ROW_TILE, 13.0),
        None => (BOARD_TILE, 14.0),
    };
    let icon = match &card.look {
        Some(look) => {
            let ring =
                BoxShadow::new(px(0.), px(0.), palette(cx).text).spread_radius(SELECTION_WIDTH);
            let shadow = is_selected.then_some(ring).into_iter().collect();
            draw_icon(
                look,
                picture,
                (scaled(side), scaled(radius)),
                shadow,
                zoom,
                cx,
            )
        }
        None => div()
            .flex()
            .flex_none()
            .justify_center()
            .w(scaled(side))
            .child(draw_page(card, side, is_selected, zoom, cx)),
    };
    match row {
        Some(width) => draw_row(icon, name, card.detail(), width, zoom, cx),
        None => draw_board(icon, name, card.detail(), zoom, cx),
    }
}

fn draw_board(icon: Div, name: AnyElement, detail: SharedString, zoom: f64, cx: &App) -> Div {
    let scaled = |length: f64| px((length * zoom) as f32);
    div()
        .flex()
        .flex_col()
        .items_center()
        .gap(scaled(8.0))
        .w(scaled(BOARD_WIDTH))
        .p(scaled(4.0))
        .child(icon)
        .child(
            div()
                .flex()
                .flex_col()
                .items_center()
                .w_full()
                .text_center()
                .child(
                    div()
                        .flex()
                        .justify_center()
                        .w_full()
                        .text_size(scaled(BOARD_NAME_SIZE))
                        .line_height(scaled(LINE_HEIGHT))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(name),
                )
                .child(
                    div()
                        .text_size(scaled(12.0))
                        .line_height(scaled(16.0))
                        .text_color(palette(cx).subtle)
                        .child(detail),
                ),
        )
}

fn draw_row(
    icon: Div,
    name: AnyElement,
    detail: SharedString,
    width: f64,
    zoom: f64,
    cx: &App,
) -> Div {
    let scaled = |length: f64| px((length * zoom) as f32);
    div()
        .flex()
        .gap(scaled(15.0))
        .w(scaled(width))
        .min_h(scaled(ROW_HEIGHT))
        .py(scaled(16.0))
        .pr(scaled(16.0))
        .pl(scaled(24.0))
        .bg(palette(cx).tint)
        .child(icon)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .pt(scaled(11.0))
                .child(
                    div()
                        .truncate()
                        .text_size(scaled(BOARD_NAME_SIZE))
                        .line_height(scaled(LINE_HEIGHT))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(name),
                )
                .child(
                    div()
                        .text_size(scaled(12.0))
                        .line_height(scaled(16.0))
                        .text_color(palette(cx).subtle)
                        .child(detail),
                ),
        )
}

pub struct Preview(Placed);

impl Preview {
    pub fn new(card: &Card) -> Self {
        Self(Placed::new(Card {
            position: None,
            width: Some(PREVIEW_WIDTH),
            height: None,
            tags: Vec::new(),
            comment: None,
            is_locked: false,
            ..card.clone()
        }))
    }

    pub fn want(&self, path: PathBuf, scale: f64) -> Option<Want> {
        self.0.want(path, ROW_TILE, scale)
    }

    pub fn picture_file(&self, path: PathBuf) -> PathBuf {
        self.0.picture_file(path)
    }

    pub fn draw(&self, picture: Picture, cx: &App) -> Div {
        draw_still(&self.0, picture, PREVIEW_WIDTH, cx)
    }
}

pub(super) fn draw_still(card: &Placed, picture: Picture, width: f64, cx: &App) -> Div {
    if card.image.is_some() {
        let caption = draw_caption(card, 1.0, cx);
        return draw_picture(card, picture, caption, false, 1.0, cx);
    }
    if !card.is_compact() {
        return card_box(card, None, 1.0, cx);
    }
    let name = card.title().to_string().into_any_element();
    draw_compact(card, picture, name, Some(width), false, 1.0, cx)
}

pub fn draw_draft(kind: Kind, zoom: f64, cx: &App) -> Div {
    let scaled = |length: f64| px((length * zoom) as f32);
    if kind == Kind::Line {
        let line = svg().data(LINE_DRAFT).size_full();
        return div()
            .absolute()
            .left(scaled(-LINE_HALF))
            .top(scaled(-LINE_HALF))
            .size(scaled(2.0 * LINE_HALF))
            .child(line.text_color(palette(cx).line));
    }
    let shade = palette(cx).shade.opacity(0.22);
    let shadow = vec![BoxShadow::new(px(0.), scaled(12.), shade).blur_radius(scaled(28.))];
    let (left, top) = drop_offset(kind);
    if kind == Kind::Column {
        let drawn = columns::draw_draft(zoom, cx).shadow(shadow);
        return drawn.absolute().left(scaled(-left)).top(scaled(-top));
    }
    let card = Placed::new(draft(kind));
    let drawn = if card.is_compact() {
        let name = card.title().to_string().into_any_element();
        draw_compact(&card, Picture::Loading, name, None, false, zoom, cx)
    } else {
        let is_flat = card.is_heading();
        card_box(&card, None, zoom, cx).when(!is_flat, |drawn| drawn.shadow(shadow))
    };
    drawn.absolute().left(scaled(-left)).top(scaled(-top))
}

fn draft(kind: Kind) -> Card {
    let note = |text: &str| Content::Note(text.into());
    let (content, name, style) = match kind {
        Kind::Note | Kind::Link | Kind::Line | Kind::Column => (note(""), "Note.md", None),
        Kind::Todo => (note(board::TODO), "To-do.md", None),
        Kind::Table => (note(board::TABLE), "Table.md", None),
        Kind::Board => (Content::Board(Board::default()), "Untitled", None),
        Kind::Swatch => (note("#A9CDF0"), "Color.md", Some(Style::Swatch)),
        Kind::Document => (note(""), "Document.md", Some(Style::Document)),
        Kind::Heading => (note("Heading"), "Heading.md", Some(Style::Heading)),
    };
    Card {
        name: name.into(),
        content,
        position: None,
        width: (kind == Kind::Heading).then_some(HEADING_WIDTH),
        height: None,
        color: None,
        style,
        tags: Vec::new(),
        comment: None,
        is_locked: false,
    }
}

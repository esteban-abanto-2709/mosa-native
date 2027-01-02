pub mod comments;
pub mod search;
pub mod trash;

use std::path::Path;

use board::search::{Group, Place};
use gpui_kit::component::ActiveTheme;
use gpui_kit::prelude::*;
use gpui_kit::*;

use self::search::{draw_board, draw_hit, hit_id};
use crate::i18n::tr;
use crate::images::Images;
use crate::tags::TagList;
use crate::theme::{HEADING_FONT, palette};

const WIDTH: Pixels = px(320.);

pub type Chosen = Option<(Vec<String>, Place)>;

pub enum PanelEvent {
    Pick(Vec<String>, Option<Place>),
    Close,
}

pub fn title(text: SharedString) -> Div {
    div()
        .font_family(HEADING_FONT)
        .font_weight(FontWeight::SEMIBOLD)
        .text_size(px(17.))
        .child(text)
}

pub fn header_button(id: &'static str, label: SharedString, cx: &App) -> Stateful<Div> {
    let (colors, hover) = (palette(cx), cx.theme().accent);
    div()
        .id(id)
        .role(Role::Button)
        .aria_label(label)
        .tab_index(0)
        .absolute()
        .rounded(px(6.))
        .border_1()
        .border_color(transparent_black())
        .focus_visible(move |button| button.border_color(colors.focus))
        .hover(move |button| button.bg(hover))
        .cursor_pointer()
        .text_color(colors.muted)
}

pub fn draw_header(
    back: Option<impl IntoElement>,
    title: Div,
    close: Stateful<Div>,
    cx: &App,
) -> Div {
    let close = close
        .right(px(12.))
        .px(px(7.))
        .py(px(3.))
        .text_size(px(14.))
        .line_height(px(20.))
        .child(tr!("panel-close"));
    div()
        .relative()
        .flex_none()
        .h(px(48.))
        .px(px(64.))
        .flex()
        .items_center()
        .justify_center()
        .border_b_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().background)
        .children(back)
        .child(div().min_w_0().child(title))
        .child(close.test_support())
}

pub fn draw_group(
    root: &Path,
    group: &Group,
    chosen: &Chosen,
    (images, tags): (&Images, &TagList),
    on_pick: impl Fn(Vec<String>, Option<Place>, &mut App) + Clone + 'static,
    cx: &App,
) -> Div {
    let (path, hover) = (&group.about.path, cx.theme().accent);
    let label = tr!("panel-open-board", board = group.about.titles.join(" / "));
    let board = draw_board(root, &group.about, true, images, cx);
    let board = board.when(!path.is_empty(), |board| {
        let (path, on_pick) = (path.clone(), on_pick.clone());
        board
            .role(Role::Button)
            .aria_label(label)
            .cursor_pointer()
            .hover(move |board| board.bg(hover))
            .on_click(move |_, _, cx| on_pick(path.clone(), None, cx))
    });
    let focus = palette(cx).focus;
    let hits = group.hits.iter().map(|hit| {
        let (path, place, on_pick) = (path.clone(), hit.place.clone(), on_pick.clone());
        let mut chosen = chosen.iter();
        let is_chosen = chosen.any(|(board, it)| *board == path && *it == place);
        draw_hit(hit_id(&path, &place), hit, is_chosen, tags, cx)
            .test_support()
            .role(Role::Button)
            .tab_index(0)
            .border_1()
            .border_color(transparent_black())
            .focus_visible(move |row| row.border_color(focus))
            .on_click(move |_, _, cx| on_pick(path.clone(), Some(place.clone()), cx))
    });
    div()
        .flex_none()
        .pb(px(4.))
        .border_b_1()
        .border_color(cx.theme().secondary)
        .child(board)
        .children(hits)
}

pub fn draw_message(message: SharedString, cx: &App) -> Div {
    div()
        .px(px(40.))
        .py(px(24.))
        .text_center()
        .text_size(px(14.))
        .line_height(px(20.))
        .text_color(palette(cx).subtle)
        .child(message)
}

pub fn draw_list(id: &'static str, scroll: &ScrollHandle) -> Stateful<Div> {
    div()
        .id(id)
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        .py(px(8.))
        .overflow_y_scroll()
        .track_scroll(scroll)
}

pub fn draw_panel(id: &'static str, label: SharedString, cx: &App) -> Stateful<Div> {
    div()
        .id(id)
        .role(Role::Complementary)
        .aria_label(label)
        .occlude()
        .flex_none()
        .w(WIDTH)
        .h_full()
        .flex()
        .flex_col()
        .border_l_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().popover)
        .text_color(cx.theme().popover_foreground)
}

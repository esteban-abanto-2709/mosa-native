use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::{ActiveTheme, Disableable, Icon, IconName};
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::trail::Level;
use super::{Boards, CRUMB, PATH_HEIGHT, Page, home, view_menu};
use crate::canvas::Crumb;
use crate::canvas::history::Way;
use crate::i18n::tr;
use crate::project::windows;
use crate::theme::palette;

impl Boards {
    fn render_travel(&self, cx: &App) -> Option<impl IntoElement + use<>> {
        let Page::Board(canvas) = &self.page else {
            return None;
        };
        let button =
            |way, id: &'static str, label: SharedString, keys: &str, icon: &'static str| {
                let page = canvas.clone();
                Button::new(id)
                    .ghost()
                    .size(px(28.))
                    .icon(Icon::default().path(icon).size_4())
                    .accessibility_label(label.clone())
                    .tooltip(tr!("board-tool-hint", tool = label.as_ref(), keys = keys))
                    .disabled(!canvas.read(cx).can_travel(way))
                    .on_click(move |_, window, cx| {
                        page.update(cx, |canvas, cx| canvas.click_travel(way, window, cx));
                    })
            };
        let undo = button(
            Way::Undo,
            "undo",
            tr!("board-undo"),
            "Ctrl+Z",
            "icons/undo-2.svg",
        );
        let redo = button(
            Way::Redo,
            "redo",
            tr!("board-redo"),
            "Ctrl+Shift+Z",
            "icons/redo-2.svg",
        );
        let buttons = div().flex().flex_none().items_center().gap_1();
        Some(buttons.child(undo).child(redo))
    }

    pub(super) fn crumbs(&self, scale: f64, cx: &App) -> Vec<Option<Crumb>> {
        let canvas = |path: &[String]| {
            let mut folder = self.root.clone();
            folder.extend(path);
            self.visited.get(&folder)
        };
        let mut before = Vec::new();
        let look = |Level { path, .. }: Level| {
            let above = path.split_last().map(|(_, above)| above);
            let boards = [Some(&before[..]), above].into_iter().flatten();
            let look = |board| canvas(board)?.read(cx).crumb(&path, CRUMB, scale);
            let found = { boards }.find_map(look);
            before = path;
            found
        };
        self.level().trail().into_iter().map(look).collect()
    }

    pub(super) fn title(&self, path: &[String], cx: &App) -> String {
        let Some((name, above)) = path.split_last() else {
            return home().into();
        };
        let mut folder = self.root.clone();
        folder.extend(above);
        let page = match &self.page {
            Page::Board(canvas) => canvas.read(cx).title_above(path),
            Page::Problem(_) => None,
        };
        let visited = || self.visited.values().map(|canvas| canvas.read(cx));
        let parent = || self.visited.get(&folder)?.read(cx).title_inside(path);
        page.or_else(parent)
            .or_else(|| visited().find_map(|canvas| canvas.title_above(path)))
            .or_else(|| visited().find_map(|canvas| canvas.title_inside(path)))
            .unwrap_or(name)
            .into()
    }

    pub(super) fn render_path(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let crumbs = self.crumbs(window.scale_factor().into(), cx);
        let wants = crumbs.iter().flatten();
        let wants = wants.filter_map(|crumb| crumb.want.clone()).collect();
        self.crumbs
            .update(cx, |images, cx| images.show(wants, false, cx));
        let levels = [Level::home()].into_iter().chain(self.level().trail());
        let last = crumbs.len();
        let looks = [None].into_iter().chain(crumbs);
        let items = levels.zip(looks).enumerate().map(|(level, (board, look))| {
            let is_last = level == last;
            let colors = palette(cx);
            let name = self.title(&board.path, cx);
            let separator = (level > 0).then(|| {
                Icon::new(IconName::ChevronRight)
                    .flex_none()
                    .size(px(14.))
                    .text_color(colors.muted)
            });
            let item = div()
                .id(level)
                .role(if is_last { Role::ListItem } else { Role::Link })
                .aria_label(name.clone())
                .flex()
                .items_center()
                .gap(px(6.))
                .map(|item| {
                    if level > 0 {
                        item.min_w_0()
                    } else {
                        item.flex_none()
                    }
                })
                .text_color(if is_last { colors.text } else { colors.muted })
                .when(!is_last, |item| {
                    item.cursor_pointer()
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.travel(board.clone(), window, cx);
                        }))
                })
                .children(look.map(|look| look.draw(self.crumbs.read(cx), CRUMB)))
                .child(div().min_w_0().truncate().child(name));
            div()
                .flex()
                .items_center()
                .gap(px(6.))
                .map(|step| {
                    if level > 0 {
                        step.min_w_0()
                    } else {
                        step.flex_none()
                    }
                })
                .children(separator)
                .child(item)
        });
        let items: Vec<_> = items.collect();
        let canvas = match &self.page {
            Page::Board(canvas) => Some(canvas.clone()),
            Page::Problem(_) => None,
        };
        let another = Button::new("open-another")
            .ghost()
            .flex_none()
            .size(px(28.))
            .ml(px(-6.))
            .icon(Icon::new(IconName::FolderOpen).size_4())
            .accessibility_label(tr!("board-open-another-project"))
            .tooltip(tr!("board-open-another-hint"))
            .on_click(|_, _, cx| windows::open_start(None, cx));
        div()
            .flex_none()
            .h(PATH_HEIGHT)
            .flex()
            .items_center()
            .gap_2()
            .px_4()
            .bg(cx.theme().background)
            .border_b_1()
            .border_color(cx.theme().border)
            .child(another)
            .child(
                div()
                    .id("path")
                    .role(Role::Navigation)
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .min_w_0()
                    .text_sm()
                    .children(items),
            )
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap_1()
                    .ml_auto()
                    .child(self.render_search(cx))
                    .child(self.render_tags_button(cx))
                    .child(self.render_comments_button(cx))
                    .children(self.render_travel(cx))
                    .child(self.render_export(cx))
                    .child(view_menu::draw(canvas, cx)),
            )
    }
}

use board::search::Place;
use gpui_kit::component::ActiveTheme;
use gpui_kit::component::menu::{PopupMenu, PopupMenuItem};
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::Canvas;
use crate::i18n::tr;
use crate::theme::palette;
use crate::toolbar::CardAction;

const WIDTH: Pixels = px(256.);
const BOARDS_WIDTH: Pixels = px(224.);
const BOARDS_HEIGHT: Pixels = px(320.);

pub(super) struct CardMenu {
    at: Point<Pixels>,
    menu: Entity<PopupMenu>,
    _closes: Subscription,
}

impl Canvas {
    pub(super) fn open_menu(
        &mut self,
        place: Place,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.drag.is_some() {
            return;
        }
        self.stop_editing(window, cx);
        self.naming_soon = None;
        self.may_name = false;
        self.waits_for_new = false;
        match place {
            Place::Card(name) if !self.selected.contains(&name) => {
                self.clear_selection();
                self.selected.insert(name);
            }
            Place::Column(id) if !self.selected_columns.contains(&id) => {
                self.select_only_column(id);
            }
            Place::Line(id) if !self.selected_lines.contains(&id) => self.select_only_line(id),
            _ => {}
        }
        let this = cx.weak_entity();
        let menu = PopupMenu::build(window, cx, |menu, window, cx| {
            self.fill_menu(menu, this, window, cx)
        });
        let closes = cx.subscribe(&menu, |this, _, _: &DismissEvent, cx| {
            this.menu = None;
            cx.notify();
        });
        menu.focus_handle(cx).focus(window, cx);
        self.menu = Some(CardMenu {
            at,
            menu,
            _closes: closes,
        });
        cx.notify();
    }

    fn fill_menu(
        &self,
        menu: PopupMenu,
        this: WeakEntity<Self>,
        window: &mut Window,
        cx: &mut Context<PopupMenu>,
    ) -> PopupMenu {
        let mut menu = menu
            .accessibility_label(tr!("card-card-options"))
            .action_context(self.focus.clone())
            .min_w(WIDTH)
            .max_w(WIDTH);
        if !self.selected.is_empty() || !self.selected_lines.is_empty() {
            let control = if cfg!(target_os = "macos") {
                "Cmd"
            } else {
                "Ctrl"
            };
            menu = menu
                .item(
                    with_keys(tr!("card-cut"), format!("{control} X"))
                        .on_click(run(&this, |this, window, cx| this.copy(true, window, cx))),
                )
                .item(
                    with_keys(tr!("card-copy"), format!("{control} C"))
                        .on_click(run(&this, |this, window, cx| this.copy(false, window, cx))),
                )
                .item(
                    with_keys(tr!("card-duplicate"), format!("{control} D"))
                        .on_click(run(&this, Self::duplicate)),
                );
            if self.can_sync() {
                let label = CardAction::CreateSynced.label();
                menu =
                    menu.item(PopupMenuItem::new(label).on_click(run(&this, Self::create_synced)));
            }
            let boards = self.boards_to_go();
            if !self.selected.is_empty() && !boards.is_empty() {
                let (this, focus) = (this.clone(), self.focus.clone());
                menu = menu.submenu(tr!("card-move-to-board"), window, cx, move |menu, _, _| {
                    let menu = menu
                        .action_context(focus.clone())
                        .min_w(BOARDS_WIDTH)
                        .max_w(BOARDS_WIDTH)
                        .max_h(BOARDS_HEIGHT)
                        .scrollable(true);
                    boards.iter().cloned().fold(menu, |menu, (name, path)| {
                        let click = run(&this, move |this, window, cx| {
                            this.send_selected(path.clone(), window, cx);
                        });
                        menu.item(PopupMenuItem::new(name).on_click(click))
                    })
                });
            }
            menu = menu
                .item(
                    with_keys(tr!("card-move-to-trash"), tr!("card-key-delete"))
                        .on_click(run(&this, Self::trash_selected)),
                )
                .separator();
        }
        if self.can_restack() {
            let restack = |to_front| {
                run(&this, move |this, window, cx| {
                    this.restack(to_front, window, cx);
                })
            };
            menu = menu
                .item(PopupMenuItem::new(tr!("card-bring-to-front")).on_click(restack(true)))
                .item(PopupMenuItem::new(tr!("card-send-to-back")).on_click(restack(false)))
                .separator();
        }
        let actions = self.card_actions();
        let has_actions = !actions.is_empty();
        for action in actions {
            let click = run(&this, move |this, window, cx| {
                this.act(action, window, cx);
            });
            menu = menu.item(PopupMenuItem::new(action.label()).on_click(click));
        }
        if has_actions {
            menu = menu.separator();
        }
        let label = if self.locks() == Some(true) {
            tr!("card-unlock-position")
        } else {
            tr!("card-lock-position")
        };
        menu.item(PopupMenuItem::new(label).on_click(run(&this, Self::toggle_lock)))
    }

    pub(super) fn render_menu(&self, window: &Window) -> Option<impl IntoElement + use<>> {
        let CardMenu { at, menu, .. } = self.menu.as_ref()?;
        let Size { width, height } = window.viewport_size();
        let behind = div().id("behind-menu").w(width).h(height).occlude();
        let layers = div()
            .child(anchored().position(Point::default()).child(behind))
            .child(anchored().position(*at).child(menu.clone()));
        Some(deferred(layers).with_priority(1))
    }
}

fn run(
    this: &WeakEntity<Canvas>,
    action: impl Fn(&mut Canvas, &mut Window, &mut Context<Canvas>) + 'static,
) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    let this = this.clone();
    move |_, window, cx| {
        let _ = this.update(cx, |this, cx| {
            this.focus(window, cx);
            action(this, window, cx);
        });
    }
}

fn with_keys(label: SharedString, keys: impl Into<SharedString>) -> PopupMenuItem {
    let (keys, name) = (keys.into(), label.clone());
    let draw = move |_: &mut Window, cx: &mut App| {
        let keys = div()
            .flex_none()
            .px(px(6.))
            .py(px(2.))
            .rounded(px(4.))
            .bg(cx.theme().secondary)
            .text_size(px(12.))
            .line_height(px(16.))
            .text_color(palette(cx).subtle)
            .child(keys.clone());
        div()
            .flex_1()
            .flex()
            .items_center()
            .justify_between()
            .child(label.clone())
            .child(keys)
    };
    PopupMenuItem::element(draw).accessibility_label(name)
}

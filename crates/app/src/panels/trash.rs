use std::path::PathBuf;

use board::{Error, Restored, Trashed};
use gpui_kit::component::button::{Button, ButtonVariant, ButtonVariants};
use gpui_kit::component::{ActiveTheme, Disableable, Sizable, WindowExt};
use gpui_kit::prelude::*;
use gpui_kit::*;
use jiff::ZonedDateTime;
use jiff::tz::TimeZone;

use crate::boards::{describe_left, home};
use crate::canvas::Preview;
use crate::i18n::{explain, tr};
use crate::images::Images;
use crate::saver::Saver;
use crate::theme::palette;
use crate::toolbar;

pub enum TrashEvent {
    Close,
    Restored,
    Press(Box<Trashed>, Point<Pixels>),
}

pub struct TrashPanel {
    root: PathBuf,
    saver: Entity<Saver>,
    images: Entity<Images>,
    focus: FocusHandle,
    cards: Option<Vec<(Trashed, Preview)>>,
    notice: Option<SharedString>,
    problem: Option<SharedString>,
    reading: Option<Task<()>>,
    area: Bounds<Pixels>,
}

impl EventEmitter<TrashEvent> for TrashPanel {}

impl TrashPanel {
    pub fn new(
        root: PathBuf,
        saver: Entity<Saver>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        let images = cx.new(|_| Images::default());
        cx.observe(&images, |_, _, cx| cx.notify()).detach();
        let mut this = Self {
            root,
            saver,
            images,
            focus,
            cards: None,
            notice: None,
            problem: None,
            reading: None,
            area: Bounds::default(),
        };
        this.read(cx);
        this
    }

    pub fn read(&mut self, cx: &mut Context<Self>) {
        let root = self.root.clone();
        let reading = cx.background_spawn(async move { board::read_trash(&root) });
        self.reading = Some(cx.spawn(async move |this, cx| {
            let cards = reading.await;
            let _ = this.update(cx, |this, cx| {
                match cards {
                    Ok(cards) => {
                        let with_preview = |card: Trashed| {
                            let preview = Preview::new(&card.card);
                            (card, preview)
                        };
                        this.cards = Some(cards.into_iter().map(with_preview).collect());
                    }
                    Err(error) => {
                        this.cards = None;
                        this.problem = Some(tr!("trash-unread", error = explain(&error)));
                    }
                }
                cx.notify();
            });
        }));
    }

    fn change<T: Send + 'static>(
        &mut self,
        work: impl FnOnce(PathBuf) -> Result<T, Error> + Send + 'static,
        failed: fn(&Error) -> SharedString,
        done: impl FnOnce(&mut Self, T, &mut Context<Self>) + Send + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.notice = None;
        self.problem = None;
        let (root, this) = (self.root.clone(), cx.weak_entity());
        let done = move |result: Result<T, Error>, _: &mut Window, cx: &mut App| {
            let _ = this.update(cx, |this, cx| {
                match result {
                    Ok(result) => done(this, result, cx),
                    Err(error) => this.problem = Some(failed(&error)),
                }
                this.read(cx);
            });
        };
        self.saver.update(cx, |saver, cx| {
            saver.run(move || work(root), done, window, cx)
        });
        cx.notify();
    }

    pub fn covers(&self, at: Point<Pixels>) -> bool {
        at.x < self.area.right()
    }

    pub fn untrashed(&mut self, problem: Option<SharedString>, cx: &mut Context<Self>) {
        self.notice = None;
        self.problem = problem;
        self.read(cx);
        cx.notify();
    }

    pub fn hide(&mut self, id: &str) {
        self.reading = None;
        if let Some(cards) = &mut self.cards {
            cards.retain(|(card, _)| card.id != id);
        }
    }

    fn restore(&mut self, card: &Trashed, window: &mut Window, cx: &mut Context<Self>) {
        self.hide(&card.id);
        type Done = (Restored, Vec<String>);
        let is_board = matches!(card.card.content, board::Content::Board(_));
        let (id, name, path) = (card.id.clone(), card.card.name.clone(), card.path.clone());
        let done = move |this: &mut Self, (restored, titles): Done, cx: &mut Context<Self>| {
            let place = place(&titles);
            let has_moved = restored.path != path;
            let restored_to = if is_board || restored.name == name {
                tr!("trash-restored", place = place.as_str())
            } else {
                let name = restored.name.as_str();
                tr!("trash-restored-as", place = place.as_str(), name = name)
            };
            this.problem = describe_left(&restored.left);
            this.notice = Some(if has_moved {
                tr!("trash-board-gone", restored = restored_to.as_ref())
            } else {
                restored_to
            });
            cx.emit(TrashEvent::Restored);
        };
        let work = move |root: PathBuf| {
            let restored = board::restore(&root, &id)?;
            let titles = board::read_titles(&root, &restored.path);
            Ok((restored, titles))
        };
        self.change(
            work,
            |error| tr!("trash-cant-restore", error = explain(error)),
            done,
            window,
            cx,
        );
    }

    fn ask(
        title: SharedString,
        text: SharedString,
        ok: SharedString,
        accepted: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let accepted = std::rc::Rc::new(accepted);
        let this = cx.weak_entity();
        window.open_alert_dialog(cx, move |dialog, _, _| {
            let (accepted, this) = (accepted.clone(), this.clone());
            dialog
                .confirm()
                .width(px(320.))
                .centered()
                .title(title.clone())
                .description(text.clone())
                .ok_text(ok.clone())
                .ok_variant(ButtonVariant::Danger)
                .cancel_text(tr!("trash-cancel"))
                .on_ok(move |_, window, cx| {
                    let _ = this.update(cx, |this, cx| accepted(this, window, cx));
                    true
                })
        });
    }

    fn ask_to_delete(&mut self, card: &Trashed, window: &mut Window, cx: &mut Context<Self>) {
        let name = card.card.title();
        let text = match card.card.content {
            board::Content::Board(_) => tr!("trash-delete-board", name = name.to_string()),
            _ => tr!("trash-delete-card", name = name.to_string()),
        };
        let id = card.id.clone();
        let accepted = move |this: &mut Self, window: &mut Window, cx: &mut Context<Self>| {
            this.hide(&id);
            let id = id.clone();
            let work = move |root: PathBuf| board::delete_forever(&root, &id);
            this.change(
                work,
                |error| tr!("trash-cant-delete", error = explain(error)),
                |_, (), _| {},
                window,
                cx,
            );
        };
        Self::ask(
            tr!("trash-delete-title"),
            text,
            tr!("trash-delete-forever"),
            accepted,
            window,
            cx,
        );
    }

    fn ask_to_empty(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = tr!("trash-empty-detail");
        let accepted = |this: &mut Self, window: &mut Window, cx: &mut Context<Self>| {
            let work = |root: PathBuf| board::empty_trash(&root);
            this.change(
                work,
                |error| tr!("trash-cant-empty", error = explain(error)),
                |_, (), _| {},
                window,
                cx,
            );
        };
        Self::ask(
            tr!("trash-empty-title"),
            text,
            tr!("trash-empty-trash"),
            accepted,
            window,
            cx,
        );
    }

    fn render_card(
        &self,
        index: usize,
        card: &Trashed,
        preview: &Preview,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let (restored, deleted, pressed) = (card.clone(), card.clone(), card.clone());
        let file = preview.picture_file(card.file(&self.root));
        div()
            .flex()
            .flex_col()
            .gap(px(4.))
            .child(
                div()
                    .id(("trashed", index))
                    .test_support()
                    .cursor_grab()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |_, event: &MouseDownEvent, _, cx| {
                            let pressed = Box::new(pressed.clone());
                            cx.emit(TrashEvent::Press(pressed, event.position));
                        }),
                    )
                    .child(preview.draw(self.images.read(cx).picture(&file), cx)),
            )
            .child(
                div()
                    .text_size(px(11.))
                    .text_color(palette(cx).subtle)
                    .child(tr!("trash-from", place = place(&card.titles))),
            )
            .child(
                div()
                    .flex()
                    .justify_between()
                    .child(
                        Button::new(("restore", index))
                            .label(tr!("trash-restore"))
                            .xsmall()
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.restore(&restored, window, cx);
                            })),
                    )
                    .child(
                        Button::new(("delete-forever", index))
                            .label(tr!("trash-delete-forever"))
                            .xsmall()
                            .ghost()
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.ask_to_delete(&deleted, window, cx);
                            })),
                    ),
            )
    }

    fn render_list(&self, cx: &Context<Self>) -> Vec<AnyElement> {
        let colors = palette(cx);
        let mut rows = Vec::new();
        let mut last_day = None;
        for (index, (card, preview)) in self.cards.iter().flatten().enumerate() {
            let day = day(card);
            if last_day.as_ref() != Some(&day) {
                rows.push(
                    div()
                        .pt(px(4.))
                        .text_size(px(12.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(colors.subtle)
                        .child(day.clone())
                        .into_any_element(),
                );
                last_day = Some(day);
            }
            rows.push(
                self.render_card(index, card, preview, cx)
                    .into_any_element(),
            );
        }
        rows
    }
}

fn place(titles: &[String]) -> String {
    let home = home();
    let names = [home.as_ref()]
        .into_iter()
        .chain(titles.iter().map(String::as_str));
    names.collect::<Vec<_>>().join(" / ")
}

fn day(card: &Trashed) -> SharedString {
    let Some(deleted_at) = card.deleted_at else {
        return tr!("trash-unknown-date");
    };
    let now = ZonedDateTime::now();
    let deleted = deleted_at.to_zoned_datetime(TimeZone::system());
    if deleted.date() == now.date() {
        tr!("trash-today")
    } else if now.date().yesterday().ok() == Some(deleted.date()) {
        tr!("trash-yesterday")
    } else {
        tr!(
            "trash-date",
            month = deleted.month(),
            day = deleted.day(),
            year = deleted.year()
        )
    }
}

impl Render for TrashPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let scale = window.scale_factor().into();
        let cards = self.cards.iter().flatten();
        let wants = cards.filter_map(|(card, preview)| preview.want(card.file(&self.root), scale));
        let wants = wants.collect();
        self.images
            .update(cx, |images, cx| images.show(wants, false, cx));
        let colors = palette(cx);
        let is_empty = self.cards.as_ref().is_some_and(Vec::is_empty);
        let message = |text: SharedString, color| {
            div()
                .px(px(16.))
                .pt(px(8.))
                .text_size(px(13.))
                .text_color(color)
                .child(text)
        };
        let empty = is_empty.then(|| {
            div()
                .py(px(24.))
                .text_center()
                .text_size(px(14.))
                .text_color(colors.subtle)
                .child(tr!("trash-is-empty"))
        });
        let this = cx.entity();
        div()
            .id("trash-panel")
            .occlude()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|_, event: &KeyDownEvent, _, cx| {
                if event.keystroke.key == "escape" {
                    cx.emit(TrashEvent::Close);
                }
            }))
            .on_mouse_down_out(cx.listener(|_, event: &MouseDownEvent, window, cx| {
                let on_toolbar = event.position.x < toolbar::WIDTH;
                if !on_toolbar && !window.has_active_dialog(cx) {
                    cx.emit(TrashEvent::Close);
                }
            }))
            .absolute()
            .top(px(12.))
            .bottom(px(12.))
            .left(px(8.))
            .w(px(240.))
            .flex()
            .flex_col()
            .rounded(px(6.))
            .border_1()
            .border_color(colors.rule)
            .bg(if cx.theme().is_dark() {
                colors.canvas
            } else {
                colors.panel
            })
            .text_color(colors.text)
            .shadow_lg()
            .child(
                canvas(
                    move |bounds, _, cx| this.update(cx, |this, _| this.area = bounds),
                    |_, _, _, _| {},
                )
                .absolute()
                .size_full(),
            )
            .child(
                div()
                    .px(px(16.))
                    .py(px(12.))
                    .border_b_1()
                    .border_color(colors.rule)
                    .text_center()
                    .text_size(px(17.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(tr!("trash")),
            )
            .children(self.problem.clone().map(|text| message(text, colors.error)))
            .children(self.notice.clone().map(|text| message(text, colors.muted)))
            .child(
                div()
                    .id("trashed")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .py(px(12.))
                    .pl(px(15.))
                    .pr(px(23.))
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .children(empty)
                    .children(self.render_list(cx)),
            )
            .child(
                div()
                    .p(px(12.))
                    .border_t_1()
                    .border_color(colors.rule)
                    .child(
                        Button::new("empty-trash")
                            .label(tr!("trash-empty-trash"))
                            .w_full()
                            .disabled(self.cards.as_ref().is_none_or(Vec::is_empty))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.ask_to_empty(window, cx);
                            })),
                    ),
            )
    }
}

#[cfg(test)]
impl TrashPanel {
    pub fn problem(&self) -> Option<SharedString> {
        self.problem.clone()
    }
}

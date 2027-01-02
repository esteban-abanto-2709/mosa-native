use std::path::PathBuf;

use board::{Export, Outside};
use gpui_kit::accesskit::Toggled;
use gpui_kit::component::button::ButtonVariant;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{ActiveTheme, WindowExt};
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::export::{wait_until_saved, with_ending};
use super::picture;
use super::{Boards, Page};
use crate::saver::{Saver, board_name};
use crate::theme::palette;

const WIDTH: Pixels = px(380.);
const ENDING: &str = "zip";
const WORKING: &str = "Exporting the ZIP...";

struct ZipForm {
    project: SharedString,
    title: SharedString,
    path: Vec<String>,
    is_whole: bool,
    has_tags: bool,
    has_comments: bool,
    outside: Outside,
}

impl ZipForm {
    fn export(&self) -> Export {
        Export {
            path: if self.is_whole {
                Vec::new()
            } else {
                self.path.clone()
            },
            has_tags: self.has_tags,
            has_comments: self.has_comments,
        }
    }

    fn render_choice(
        &self,
        id: &'static str,
        label: &'static str,
        is_whole: bool,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let is_on = self.is_whole == is_whole;
        let (theme, focus) = (cx.theme(), palette(cx).focus);
        div()
            .id(id)
            .test_support()
            .role(Role::RadioButton)
            .aria_label(label)
            .aria_toggled(Toggled::from(is_on))
            .tab_index(0)
            .flex_1()
            .py(px(2.))
            .rounded(px(6.))
            .border_2()
            .border_color(transparent_black())
            .focus_visible(move |choice| choice.border_color(focus))
            .cursor_pointer()
            .text_center()
            .text_xs()
            .text_color(theme.muted_foreground)
            .when(is_on, |choice| {
                choice
                    .bg(theme.popover)
                    .text_color(theme.foreground)
                    .shadow_sm()
            })
            .on_click(cx.listener(move |this, _, _, cx| {
                this.is_whole = is_whole;
                cx.notify();
            }))
            .child(label)
    }

    fn render_switch(
        id: &'static str,
        label: &'static str,
        detail: &'static str,
        is_on: bool,
        change: fn(&mut Self, bool),
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let this = cx.entity();
        let switch = Switch::new(id)
            .checked(is_on)
            .accessibility_label(label)
            .on_change(move |is_on, _, cx| {
                this.update(cx, |this, cx| {
                    change(this, *is_on);
                    cx.notify();
                });
            });
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap_4()
            .py(px(10.))
            .child(
                div().child(label).child(
                    div()
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child(detail),
                ),
            )
            .child(switch)
    }
}

impl Render for ZipForm {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let choices = (!self.path.is_empty()).then(|| {
            div()
                .id("zip-part")
                .role(Role::RadioGroup)
                .aria_label("What to export")
                .mb_2()
                .flex()
                .gap_1()
                .rounded(px(8.))
                .bg(cx.theme().secondary)
                .p_1()
                .child(self.render_choice("zip-board", "This board", false, cx))
                .child(self.render_choice("zip-project", "Whole project", true, cx))
        });
        let about = if self.is_whole {
            format!("{}, with all its boards.", self.project)
        } else {
            format!("{}, with the boards inside it.", self.title)
        };
        let warning = { (!self.is_whole).then(|| describe(self.outside)).flatten() };
        let (tags, comments) = (self.has_tags, self.has_comments);
        div()
            .text_sm()
            .children(choices)
            .child(
                div()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(about),
            )
            .child(Self::render_switch(
                "zip-tags",
                "Tags",
                "With their names and colors",
                tags,
                |this, is_on| this.has_tags = is_on,
                cx,
            ))
            .child(Self::render_switch(
                "zip-comments",
                "Comments",
                "The ones on cards and columns",
                comments,
                |this, is_on| this.has_comments = is_on,
                cx,
            ))
            .children(warning.map(|warning| {
                div()
                    .mt_1()
                    .px(px(10.))
                    .py_2()
                    .rounded(px(6.))
                    .bg(palette(cx).callout)
                    .text_xs()
                    .child(warning)
            }))
    }
}

fn describe(outside: Outside) -> Option<String> {
    let count = |count: usize, one: &str, many: &str| match count {
        0 => None,
        1 => Some(format!("1 {one}")),
        count => Some(format!("{count} {many}")),
    };
    let all = [
        count(outside.shortcuts, "shortcut", "shortcuts"),
        count(outside.copies, "synced copy", "synced copies"),
    ];
    let all: Vec<_> = all.into_iter().flatten().collect();
    let end = match outside.shortcuts + outside.copies {
        0 => return None,
        1 => "leads outside this board. It goes in as a note.",
        _ => "lead outside this board. They go in as notes.",
    };
    Some(format!("{} {end}", all.join(" and ")))
}

impl Boards {
    pub(super) fn ask_to_export(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.leave(window, cx);
        let form = ZipForm {
            project: board_name(&self.root).into_owned().into(),
            title: self.title(&self.path, cx).into(),
            path: self.path.clone(),
            is_whole: self.path.is_empty(),
            has_tags: true,
            has_comments: true,
            outside: Outside::default(),
        };
        let form = cx.new(|cx: &mut Context<ZipForm>| {
            let (root, path) = (self.root.clone(), self.path.clone());
            let finding = cx.background_spawn(async move { board::find_outside(&root, &path) });
            cx.spawn(async move |this, cx| {
                let outside = finding.await;
                let _ = this.update(cx, |this: &mut ZipForm, cx| {
                    this.outside = outside;
                    cx.notify();
                });
            })
            .detach();
            form
        });
        let this = cx.weak_entity();
        window.open_alert_dialog(cx, move |dialog, _, _| {
            let (this, chosen) = (this.clone(), form.clone());
            dialog
                .confirm()
                .width(WIDTH)
                .centered()
                .title("Export as ZIP")
                .child(form.clone())
                .ok_text("Export")
                .ok_variant(ButtonVariant::Primary)
                .cancel_text("Cancel")
                .on_ok(move |_, window, cx| {
                    let export = chosen.read(cx).export();
                    let _ = this.update(cx, |this, cx| this.export_zip(export, window, cx));
                    true
                })
        });
    }

    fn export_zip(&mut self, export: Export, window: &mut Window, cx: &mut Context<Self>) {
        let Page::Board(canvas) = &self.page else {
            return;
        };
        let canvas = canvas.downgrade();
        self.finish_editing(window, cx);
        let name = if export.path.is_empty() {
            board_name(&self.root).into_owned()
        } else {
            self.image_name(cx)
        };
        let folder = dirs::document_dir().or_else(dirs::home_dir);
        let name = format!("{name}.{ENDING}");
        let asked = cx.prompt_for_new_path(&folder.unwrap_or_default(), Some(&name));
        let (root, saver) = (self.root.clone(), self.saver.clone());
        cx.spawn(async move |this, cx| {
            let done = async {
                let file: PathBuf = match asked.await {
                    Ok(Ok(Some(file))) => with_ending(file, ENDING, "a ZIP")?,
                    Ok(Err(error)) => return Err(error.to_string()),
                    _ => return Ok(None),
                };
                picture::check_outside(&file, &root, "ZIP")?;
                let _ = this.update(cx, |this, cx| this.show_working(WORKING, cx));
                wait_until_saved(&saver, Saver::is_idle, cx).await?;
                let packing =
                    cx.background_spawn(async move { board::export_zip(&root, &export, &file) });
                packing.await.map_err(|error| format!("{error}."))?;
                Ok(Some("ZIP saved".into()))
            };
            let done = done.await;
            let done = done.map_err(|problem| format!("The ZIP was not exported. {problem}"));
            let _ = this.update(cx, |this, cx| this.end_export(&canvas, done, cx));
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use std::prelude::v1::test;

    use super::*;

    #[test]
    fn what_leads_outside_is_counted() {
        let told = |shortcuts, copies| describe(Outside { shortcuts, copies });
        assert_eq!(told(0, 0), None);
        assert!(told(0, 1).unwrap().starts_with("1 synced copy leads"));
        assert!(
            told(2, 1)
                .unwrap()
                .starts_with("2 shortcuts and 1 synced copy lead ")
        );
    }
}

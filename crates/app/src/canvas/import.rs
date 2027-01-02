use std::path::{Path, PathBuf};
use std::rc::Rc;

use gpui_kit::component::WindowExt;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::dialog::DialogFooter;
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::create::Source;
use super::{Canvas, file_name};

const WIDTH: Pixels = px(380.);

pub(super) fn is_zip(file: &Path) -> bool {
    let extension = file.extension().unwrap_or_default();
    extension.eq_ignore_ascii_case("zip")
}

impl Canvas {
    pub fn import_zips(
        &mut self,
        zips: Vec<PathBuf>,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let zips = zips.into_iter().map(Source::Zip).collect();
        self.add_sources(zips, None, at, window, cx);
    }

    fn keep_zips(
        &mut self,
        zips: Vec<PathBuf>,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let zips = zips.into_iter().map(Source::File).collect();
        self.add_sources(zips, None, at, window, cx);
    }

    pub(super) fn sort_zips(
        &mut self,
        zips: Vec<PathBuf>,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let looking = cx.background_spawn(async move {
            let parts: (Vec<_>, Vec<_>) = zips.into_iter().partition(|zip| board::is_exported(zip));
            parts
        });
        cx.spawn_in(window, async move |this, cx| {
            let (boards, files) = looking.await;
            let _ = this.update_in(cx, |this, window, cx| {
                if !files.is_empty() {
                    this.keep_zips(files, at, window, cx);
                }
                if !boards.is_empty() {
                    this.ask_to_import(boards, at, window, cx);
                }
            });
        })
        .detach();
    }

    fn ask_to_import(
        &mut self,
        zips: Vec<PathBuf>,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (title, text, keep, import) = match &zips[..] {
            [zip] => (
                "Import this ZIP?",
                format!(
                    "{} has a board of Mosa Native. It can be added here as one more board, or kept as a file.",
                    file_name(zip)
                ),
                "Add as a file",
                "Import board",
            ),
            _ => (
                "Import these ZIPs?",
                format!(
                    "{} of these files have boards of Mosa Native. They can be added here as more boards, or kept as files.",
                    zips.len()
                ),
                "Add as files",
                "Import boards",
            ),
        };
        let this = cx.weak_entity();
        let run = move |action: fn(
            &mut Self,
            Vec<PathBuf>,
            Point<Pixels>,
            &mut Window,
            &mut Context<Self>,
        ),
                        window: &mut Window,
                        cx: &mut App| {
            let _ = this.update(cx, |this, cx| action(this, zips.clone(), at, window, cx));
        };
        let run = Rc::new(run);
        let focus = cx.focus_handle();
        let import_focus = focus.clone();
        window.open_alert_dialog(cx, move |dialog, _, _| {
            let (kept, imported, confirmed) = (run.clone(), run.clone(), run.clone());
            let cancel = Button::new("cancel")
                .label("Cancel")
                .on_click(|_, window, cx| window.close_dialog(cx));
            let keep = Button::new("keep-zip")
                .label(keep)
                .on_click(move |_, window, cx| {
                    window.close_dialog(cx);
                    kept(Self::keep_zips, window, cx);
                });
            let import = Button::new("import-board")
                .primary()
                .track_focus(&import_focus)
                .label(import)
                .on_click(move |_, window, cx| {
                    window.close_dialog(cx);
                    imported(Self::import_zips, window, cx);
                });
            dialog
                .width(WIDTH)
                .centered()
                .title(title)
                .description(text.clone())
                .footer(DialogFooter::new().child(cancel).child(keep).child(import))
                .on_ok(move |_, window, cx| {
                    confirmed(Self::import_zips, window, cx);
                    true
                })
        });
        focus.focus(window, cx);
    }
}

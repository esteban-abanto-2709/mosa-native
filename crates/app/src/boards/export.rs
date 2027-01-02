use std::path::{Path, PathBuf};
use std::time::Duration;

use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::popover::{Popover, PopoverState};
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{ActiveTheme, Disableable, Icon, IconName, Sizable};
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::picture::{self, Options};
use super::{Boards, Page};
use crate::canvas::Canvas;
use crate::canvas::geometry::Area;
use crate::i18n::tr;
use crate::saver::{Saver, board_name};
use crate::theme::palette;
use crate::{images, toolbar};

const SCALE: f64 = 2.0;
const MAX_SIDE: f64 = 16_384.0;
const MAX_PIXELS: f64 = 100_000_000.0;
const SAVE_CHECK: Duration = Duration::from_millis(20);
const NOTE_PAINT: Duration = Duration::from_millis(50);
const NOTE_TIME: Duration = Duration::from_secs(3);
const LONG_NOTE_TIME: Duration = Duration::from_secs(8);
const IMAGE: &str = "png";
const FORBIDDEN: &str = r#"\/:*?"<>|"#;

#[derive(Default)]
pub(super) struct Exporting {
    is_clear: bool,
    is_busy: bool,
    marking: Option<Goal>,
    note: Option<SharedString>,
    hiding: Option<Task<()>>,
}

#[derive(Clone, Copy)]
enum Goal {
    Save,
    Copy,
}

struct Order {
    root: PathBuf,
    path: Vec<String>,
    area: Option<Area>,
    is_clear: bool,
}

#[cfg(test)]
impl Exporting {
    pub(super) fn is_busy(&self) -> bool {
        self.is_busy
    }

    pub(super) fn note(&self) -> Option<SharedString> {
        self.note.clone()
    }

    pub(super) fn is_marking(&self) -> bool {
        self.marking.is_some()
    }

    pub(super) fn is_clear(&self) -> bool {
        self.is_clear
    }
}

impl Boards {
    fn start_marking(&mut self, goal: Goal, window: &mut Window, cx: &mut Context<Self>) {
        let Page::Board(canvas) = &self.page else {
            return;
        };
        canvas.update(cx, |canvas, cx| canvas.start_marking(window, cx));
        self.exporting.marking = Some(goal);
        self.exporting.hiding = None;
        self.exporting.note = Some(tr!("export-mark-hint"));
        cx.notify();
    }

    pub(super) fn marked(
        &mut self,
        canvas: &Entity<Canvas>,
        area: Option<Area>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let goal = self.exporting.marking.take();
        self.exporting.note = None;
        cx.notify();
        let (Some(goal), Some(area)) = (goal, area) else {
            return;
        };
        let areas = canvas.read(cx).areas();
        if areas.iter().any(|shown| shown.overlaps(&area)) {
            self.export(goal, Some(area), window, cx);
        } else {
            self.tell(tr!("export-empty"), cx);
        }
    }

    fn export(
        &mut self,
        goal: Goal,
        area: Option<Area>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Page::Board(canvas) = &self.page else {
            return;
        };
        let canvas = canvas.downgrade();
        self.finish_editing(window, cx);
        let asked = matches!(goal, Goal::Save).then(|| {
            let folder = dirs::picture_dir().or_else(dirs::home_dir);
            let name = format!("{}.png", self.image_name(cx));
            cx.prompt_for_new_path(&folder.unwrap_or_default(), Some(&name))
        });
        let order = Order {
            root: self.root.clone(),
            path: self.path.clone(),
            area,
            is_clear: self.exporting.is_clear,
        };
        let saver = self.saver.clone();
        self.exporting.is_busy = true;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let done = async {
                let file = match asked {
                    None => None,
                    Some(asked) => match asked.await {
                        Ok(Ok(Some(file))) => Some(choose_image(file, &order.root)?),
                        Ok(Err(error)) => return Err(error.to_string()),
                        _ => return Ok(None),
                    },
                };
                let _ = this.update(cx, |this, cx| this.show_working(tr!("export-working"), cx));
                cx.background_executor().timer(NOTE_PAINT).await;
                let mut folder = order.root.clone();
                folder.extend(&order.path);
                let is_saved = |saver: &Saver| saver.settled(&folder).is_some();
                wait_until_saved(&saver, is_saved, cx).await?;
                order.fill(file, cx).await.map(Some)
            };
            let done = done.await;
            let done = done.map_err(|problem| tr!("export-failed", problem = problem));
            let _ = this.update(cx, |this, cx| this.end_export(&canvas, done, cx));
        })
        .detach();
    }

    pub(super) fn show_working(&mut self, note: SharedString, cx: &mut Context<Self>) {
        self.exporting.is_busy = true;
        self.exporting.hiding = None;
        self.exporting.note = Some(note);
        cx.notify();
    }

    pub(super) fn end_export(
        &mut self,
        canvas: &WeakEntity<Canvas>,
        done: Result<Option<SharedString>, SharedString>,
        cx: &mut Context<Self>,
    ) {
        self.exporting.is_busy = false;
        self.exporting.note = None;
        match done {
            Ok(Some(note)) => self.tell(note, cx),
            Ok(None) => {}
            Err(problem) => {
                let _ = canvas.update(cx, |canvas, cx| canvas.warn(problem, cx));
            }
        }
        cx.notify();
    }

    pub(super) fn image_name(&self, cx: &App) -> String {
        let mut folder = self.root.clone();
        folder.extend(&self.path);
        let folder = board_name(&folder).into_owned();
        if self.path.is_empty() {
            return folder;
        }
        let title = self.title(&self.path, cx);
        board::clean_name(&title.replace(|c| FORBIDDEN.contains(c), "")).unwrap_or(folder)
    }

    fn tell(&mut self, note: SharedString, cx: &mut Context<Self>) {
        let is_long = note.len() > 20;
        let shown_for = if is_long { LONG_NOTE_TIME } else { NOTE_TIME };
        self.exporting.note = Some(note);
        self.exporting.hiding = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(shown_for).await;
            let _ = this.update(cx, |this, cx| {
                this.exporting.note = None;
                cx.notify();
            });
        }));
    }

    pub(super) fn render_export_note(&self, cx: &App) -> Option<impl IntoElement + use<>> {
        let note = self.exporting.note.clone()?;
        let note = div()
            .id("export-note")
            .role(Role::Status)
            .aria_label(note.clone())
            .px(px(12.))
            .py(px(6.))
            .rounded(px(8.))
            .bg(cx.theme().popover)
            .text_color(cx.theme().popover_foreground)
            .text_size(px(13.))
            .shadow_lg()
            .child(note);
        let place = div().absolute().left_0().bottom(px(16.)).w_full();
        Some(place.flex().justify_center().child(note))
    }

    pub(super) fn render_export(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let muted = cx.theme().muted_foreground;
        let button = Button::new("export")
            .ghost()
            .h(px(30.))
            .px_2()
            .accessibility_label(tr!("export"))
            .disabled(self.exporting.is_busy || matches!(self.page, Page::Problem(_)))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .text_sm()
                    .text_color(muted)
                    .child(tr!("export"))
                    .child(Icon::new(IconName::ChevronDown).size(px(14.))),
            );
        let boards = cx.entity();
        Popover::new("export-menu")
            .anchor(Anchor::TopRight)
            .offset(px(4.))
            .appearance(false)
            .trigger(button)
            .content(move |_, _, cx| draw_menu(&boards, cx))
    }
}

fn draw_menu(boards: &Entity<Boards>, cx: &mut Context<PopoverState>) -> impl IntoElement + use<> {
    let (is_clear, is_empty) = {
        let boards = boards.read(cx);
        let is_empty = match &boards.page {
            Page::Board(canvas) => canvas.read(cx).areas().is_empty(),
            Page::Problem(_) => true,
        };
        (boards.exporting.is_clear, is_empty)
    };
    let popover = cx.entity();
    let item = |id, label, icon, goal, is_part: bool| {
        let (popover, boards) = (popover.clone(), boards.clone());
        let on_click = move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
            popover.update(cx, |popover, cx| popover.dismiss(window, cx));
            boards.update(cx, |boards, cx| match is_part {
                true => boards.start_marking(goal, window, cx),
                false => boards.export(goal, None, window, cx),
            });
        };
        draw_item(id, label, icon, is_empty, on_click, cx)
    };
    type Act = fn(&mut Boards, &mut Window, &mut Context<Boards>);
    let zip = |id, label, icon, act: Act| {
        let (popover, boards) = (popover.clone(), boards.clone());
        let on_click = move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
            popover.update(cx, |popover, cx| popover.dismiss(window, cx));
            boards.update(cx, |boards, cx| act(boards, window, cx));
        };
        draw_item(id, label, icon, false, on_click, cx)
    };
    let zips = [
        zip(
            "export-zip",
            tr!("export-as-zip"),
            "icons/file-archive.svg",
            Boards::ask_to_export,
        ),
        zip(
            "import-zip",
            tr!("import-a-zip"),
            "icons/import.svg",
            Boards::choose_zip,
        ),
    ];
    let items = |ids: [&'static str; 2], is_part| {
        let (image, copy) = ("icons/file-image.svg", "icons/copy.svg");
        [
            item(
                ids[0],
                tr!("export-save-as-png"),
                image,
                Goal::Save,
                is_part,
            ),
            item(ids[1], tr!("export-copy-image"), copy, Goal::Copy, is_part),
        ]
    };
    let whole = items(["save-board", "copy-board"], false);
    let part = items(["save-part", "copy-part"], true);
    let boards = boards.clone();
    let switch = Switch::new("clear-background")
        .small()
        .checked(is_clear)
        .accessibility_label(tr!("export-transparent"))
        .on_change(move |is_clear, _, cx| {
            boards.update(cx, |boards, cx| {
                boards.exporting.is_clear = *is_clear;
                cx.notify();
            });
        });
    toolbar::popover(false, cx)
        .id("export-formats")
        .role(Role::Menu)
        .aria_label(tr!("export"))
        .w(px(290.))
        .child(draw_section(tr!("export-whole"), whole))
        .child(
            draw_section(tr!("export-part"), part)
                .border_t_1()
                .border_color(cx.theme().border),
        )
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .px_6()
                .py(px(13.))
                .border_t_1()
                .border_color(cx.theme().border)
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child(tr!("export-transparent"))
                .child(switch),
        )
        .child(
            draw_section(tr!("export-share"), zips)
                .border_t_1()
                .border_color(cx.theme().border),
        )
}

fn draw_section<const N: usize>(title: SharedString, items: [AnyElement; N]) -> Div {
    div()
        .pt_6()
        .pb(px(13.))
        .child(
            div()
                .px_6()
                .pb_2()
                .text_sm()
                .line_height(px(18.))
                .font_weight(FontWeight::SEMIBOLD)
                .child(title),
        )
        .children(items)
}

fn draw_item(
    id: &'static str,
    label: SharedString,
    icon: &'static str,
    is_disabled: bool,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    cx: &App,
) -> AnyElement {
    let (hover, focus) = (cx.theme().accent, palette(cx).focus);
    let icon = Icon::empty()
        .path(icon)
        .size_4()
        .text_color(cx.theme().muted_foreground);
    div()
        .id(id)
        .test_support()
        .role(Role::MenuItem)
        .aria_label(label.clone())
        .flex()
        .items_center()
        .gap(px(10.))
        .h(px(32.))
        .px(px(23.))
        .border_1()
        .border_color(transparent_black())
        .text_xs()
        .map(|item| {
            if is_disabled {
                return item.opacity(0.5);
            }
            item.tab_index(0)
                .focus_visible(move |item| item.border_color(focus))
                .hover(move |item| item.bg(hover))
                .cursor_pointer()
                .on_click(on_click)
        })
        .child(icon)
        .child(label)
        .into_any_element()
}

fn choose_image(chosen: PathBuf, root: &Path) -> Result<PathBuf, String> {
    let file = with_ending(chosen, IMAGE)?;
    picture::check_image(&file, root)?;
    Ok(file)
}

pub(super) fn with_ending(chosen: PathBuf, ending: &str) -> Result<PathBuf, String> {
    let has_ending = chosen
        .extension()
        .is_some_and(|end| end.eq_ignore_ascii_case(ending));
    if has_ending {
        return Ok(chosen);
    }
    let name = board_name(&chosen);
    let file = chosen.with_file_name(format!("{name}.{ending}"));
    if file.exists() {
        return Err(tr!(
            "export-taken",
            kind = ending,
            file = format!("{name}.{ending}")
        )
        .into());
    }
    Ok(file)
}

pub(super) async fn wait_until_saved(
    saver: &Entity<Saver>,
    is_saved: impl Fn(&Saver) -> bool,
    cx: &mut AsyncApp,
) -> Result<(), String> {
    loop {
        let (is_stuck, is_saved) = saver.read_with(cx, |saver, _| {
            let is_stuck = saver.problem().is_some() || saver.conflict().is_some();
            (is_stuck, is_saved(saver))
        });
        if is_stuck {
            return Err(tr!("export-unsaved").into());
        }
        if is_saved {
            return Ok(());
        }
        cx.background_executor().timer(SAVE_CHECK).await;
    }
}

impl Order {
    async fn fill(self, file: Option<PathBuf>, cx: &mut AsyncApp) -> Result<SharedString, String> {
        let options = Options {
            scale: SCALE,
            side: MAX_SIDE,
            pixels: MAX_PIXELS,
            is_clear: self.is_clear,
        };
        let drawn = picture::draw_board(self.root, self.path, self.area, &options, cx).await?;
        let (pixels, share) = (drawn.pixels, drawn.frame.scale / SCALE);
        let is_saved = file.is_some();
        let working = cx.background_spawn(async move {
            match file {
                Some(file) => picture::save(&pixels, &file),
                None => images::copy_pixels(pixels)
                    .map_err(|error| tr!("export-uncopied", error = error.to_string()).into()),
            }
        });
        working.await?;
        Ok(describe(is_saved, share))
    }
}

fn describe(is_saved: bool, share: f64) -> SharedString {
    let percent = (share * 100.0).floor().max(1.0);
    match (is_saved, share < 1.0) {
        (true, false) => tr!("export-saved"),
        (false, false) => tr!("export-copied"),
        (true, true) => tr!("export-saved-smaller", percent = percent),
        (false, true) => tr!("export-copied-smaller", percent = percent),
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::prelude::v1::test;

    use super::*;

    #[test]
    fn an_image_gets_its_ending_and_never_replaces_one_by_surprise() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("Story");
        fs::create_dir(&root).unwrap();
        let choose = |name: &str| choose_image(dir.path().join(name), &root);
        let found = |name: &str| Ok(dir.path().join(name));
        assert_eq!(choose("Act 1.5"), found("Act 1.5.png"));
        assert_eq!(choose("a.PNG"), found("a.PNG"));
        fs::write(dir.path().join("a.png"), "").unwrap();
        assert_eq!(choose("a.png"), found("a.png"));
        assert!(choose("a").unwrap_err().contains("already"));
        assert!(choose("Story/b").unwrap_err().contains("outside"));
    }

    #[test]
    fn a_smaller_image_says_so() {
        assert_eq!(describe(true, 1.0), "Image saved");
        assert!(describe(false, 0.625).ends_with("its size is 62%."));
    }
}

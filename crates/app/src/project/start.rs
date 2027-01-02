use std::fs;
use std::path::{Path, PathBuf};

use gpui_kit::base::input::{MoveDown, MoveUp};
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::menu::{DropdownMenu, PopupMenuItem};
use gpui_kit::component::{Icon, IconName, Sizable};
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::create_folder::{create_folder, new_folder};
use super::{recent, windows};
use crate::i18n::{self, explain, tr};
use crate::icons::logo;
use crate::saver::board_name;
use crate::theme::{self, Palette, palette};

const NO_BREAK_COLON: &str = ":\u{2060}";

struct Project {
    folder: PathBuf,
    is_missing: bool,
}

pub struct Start {
    projects: Vec<Project>,
    chosen: Option<PathBuf>,
    search: Entity<InputState>,
    list: ScrollHandle,
    is_creating: bool,
    name: Entity<InputState>,
    parent: PathBuf,
    recent_file: Option<PathBuf>,
    opening: Option<(PathBuf, Task<()>)>,
    creating: Option<Task<()>>,
    zip: Option<PathBuf>,
    pub problem: Option<SharedString>,
}

impl Start {
    pub fn new(
        recent_file: Option<PathBuf>,
        problem: Option<SharedString>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let folders = recent_file.as_deref().map(recent::read);
        let (folders, unread) = match folders.unwrap_or(Ok(Vec::new())) {
            Ok(folders) => (folders, None),
            Err(error) => {
                let problem = tr!("start-list-unread", error = error.to_string());
                (Vec::new(), Some(problem))
            }
        };
        let projects = folders.into_iter().map(|folder| Project {
            folder,
            is_missing: false,
        });
        let search = cx.new(|cx| i18n::field(|| tr!("start-search-projects"), window, cx));
        let name = cx.new(|cx| i18n::field(|| tr!("start-project-name"), window, cx));
        search.update(cx, |search, cx| search.focus(window, cx));
        cx.subscribe_in(&search, window, |this, _, event, window, cx| match event {
            InputEvent::Change => {
                this.chosen = None;
                this.list.scroll_to_item(0);
                cx.notify();
            }
            InputEvent::PressEnter { .. } => {
                if let Some(folder) = this.chosen(&this.found(cx)) {
                    this.open(folder, window, cx);
                }
            }
            _ => {}
        })
        .detach();
        cx.subscribe_in(&name, window, |this, _, event, window, cx| match event {
            InputEvent::Change => cx.notify(),
            InputEvent::PressEnter { .. } => this.create(window, cx),
            _ => {}
        })
        .detach();
        cx.observe_window_activation(window, |this, window, cx| {
            if window.is_window_active() {
                this.find_missing(cx);
            }
        })
        .detach();
        let this = Self {
            projects: projects.collect(),
            chosen: None,
            search,
            list: ScrollHandle::new(),
            is_creating: false,
            name,
            parent: dirs::document_dir()
                .or_else(dirs::home_dir)
                .unwrap_or_default(),
            recent_file,
            opening: None,
            creating: None,
            zip: None,
            problem: problem.or(unread),
        };
        this.find_missing(cx);
        this
    }

    fn found(&self, cx: &App) -> Vec<&Project> {
        let typed = self.search.read(cx).value();
        recent::search(&self.projects, &typed, |project| &project.folder)
            .into_iter()
            .map(|index| &self.projects[index])
            .collect()
    }

    fn chosen(&self, found: &[&Project]) -> Option<PathBuf> {
        let mut present = found.iter().filter(|project| !project.is_missing);
        let first = present.clone().next();
        present
            .find(|project| Some(&project.folder) == self.chosen.as_ref())
            .or(first)
            .map(|project| project.folder.clone())
    }

    fn choose(&mut self, step: isize, cx: &mut Context<Self>) {
        let found = self.found(cx);
        let chosen = self.chosen(&found);
        let rows = found.iter().enumerate();
        let present: Vec<_> = rows.filter(|(_, project)| !project.is_missing).collect();
        let next = present
            .iter()
            .position(|(_, project)| Some(&project.folder) == chosen.as_ref())
            .and_then(|at| present.get(at.checked_add_signed(step)?));
        if let Some((row, project)) = next {
            let (row, folder) = (*row, project.folder.clone());
            self.list.scroll_to_item(row);
            self.chosen = Some(folder);
            cx.notify();
        }
    }

    fn find_missing(&self, cx: &mut Context<Self>) {
        for project in &self.projects {
            let folder = project.folder.clone();
            let looking = cx.background_spawn(async move {
                let is_missing = !folder.is_dir();
                (folder, is_missing)
            });
            cx.spawn(async move |this, cx| {
                let (folder, is_missing) = looking.await;
                let _ = this.update(cx, |this, cx| {
                    for project in &mut this.projects {
                        if project.folder == folder {
                            project.is_missing = is_missing;
                        }
                    }
                    cx.notify();
                });
            })
            .detach();
        }
    }

    fn forget(&mut self, folder: &Path, window: &mut Window, cx: &mut Context<Self>) {
        self.projects.retain(|project| project.folder != folder);
        self.search
            .update(cx, |search, cx| search.focus(window, cx));
        cx.notify();
        let Some(file) = self.recent_file.clone() else {
            return;
        };
        let folder = folder.to_path_buf();
        let removing = cx.background_spawn(async move { recent::remove(&file, &folder) });
        cx.spawn(async move |this, cx| {
            if let Err(error) = removing.await {
                let problem = tr!("start-list-unsaved", error = error.to_string());
                let _ = this.update(cx, |this, cx| this.fail(problem, cx));
            }
        })
        .detach();
    }

    pub fn fail(&mut self, problem: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.problem = Some(problem.into());
        cx.notify();
    }

    fn open(&mut self, folder: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let same = |(opening, _): &(PathBuf, Task<()>)| *opening == folder;
        if self.opening.as_ref().is_some_and(same) {
            return;
        }
        self.problem = None;
        let opening = cx.spawn_in(window, {
            let folder = folder.clone();
            async move |this, cx| {
                let opened = windows::open_folder(folder, cx).await;
                let _ = this.update_in(cx, |this, window, cx| match opened {
                    Ok(()) => window.remove_window(),
                    Err(problem) => {
                        this.opening = None;
                        this.find_missing(cx);
                        this.fail(problem, cx);
                    }
                });
            }
        });
        self.opening = Some((folder, opening));
        cx.notify();
    }

    fn create(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.creating.is_some() {
            return;
        }
        let (parent, name) = (self.parent.clone(), self.name.read(cx).value());
        let zip = self.zip.clone();
        self.problem = None;
        let creating = cx.background_spawn(async move {
            let folder = create_folder(&parent, &name)?;
            if let Some(zip) = zip {
                board::open_zip(&zip, &folder).map_err(|error| {
                    let _ = fs::remove_dir(&folder);
                    tr!("start-zip-unopened", error = explain(&error))
                })?;
            }
            match board::prepare_project(&folder) {
                Ok(()) => Ok(folder),
                Err(_) => Err(tr!("start-cant-create")),
            }
        });
        self.creating = Some(cx.spawn_in(window, async move |this, cx| {
            let created = creating.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.creating = None;
                match created {
                    Ok(folder) => this.open(folder, window, cx),
                    Err(problem) => this.fail(problem, cx),
                }
            });
        }));
        cx.notify();
    }

    fn choose_zip(&mut self, zip: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let looking = cx.background_spawn({
            let zip = zip.clone();
            async move { board::is_exported(&zip) }
        });
        cx.spawn_in(window, async move |this, cx| {
            let is_exported = looking.await;
            let _ = this.update_in(cx, |this, window, cx| {
                if !is_exported {
                    let name = zip.file_name().unwrap_or_default().to_string_lossy();
                    return this.fail(tr!("start-zip-foreign", name = name.as_ref()), cx);
                }
                let name = zip.file_stem().unwrap_or_default().to_string_lossy();
                let name = name.into_owned();
                this.zip = Some(zip);
                this.show_form(true, window, cx);
                this.name
                    .update(cx, |field, cx| field.set_value(name, window, cx));
            });
        })
        .detach();
    }

    fn pick(
        &mut self,
        is_file: bool,
        picked: fn(&mut Self, PathBuf, &mut Window, &mut Context<Self>),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let answer = cx.prompt_for_paths(PathPromptOptions {
            files: is_file,
            directories: !is_file,
            multiple: false,
            prompt: Some(tr!("start-choose")),
        });
        self.problem = None;
        cx.spawn_in(window, async move |this, cx| {
            let answer = answer.await;
            let _ = this.update_in(cx, |this, window, cx| match answer {
                Ok(Ok(Some(folders))) => {
                    if let Some(folder) = folders.into_iter().next() {
                        picked(this, folder, window, cx);
                    }
                }
                Ok(Err(error)) => {
                    this.fail(tr!("start-picker-failed", error = error.to_string()), cx)
                }
                _ => {}
            });
        })
        .detach();
        cx.notify();
    }

    fn show_form(&mut self, shown: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.is_creating = shown;
        self.problem = None;
        let field = if shown { &self.name } else { &self.search };
        field.update(cx, |field, cx| field.focus(window, cx));
        cx.notify();
    }

    fn render_side(&self, colors: &Palette, cx: &Context<Self>) -> impl IntoElement + use<> {
        let found = self.found(cx);
        let chosen = self.chosen(&found);
        let rows: Vec<_> = found
            .iter()
            .enumerate()
            .map(|(row, project)| {
                let is_chosen = Some(&project.folder) == chosen.as_ref();
                Self::render_project(row, project, is_chosen, colors, cx)
            })
            .collect();
        let none = rows.is_empty().then(|| {
            div()
                .px(px(14.))
                .text_color(colors.muted)
                .child(tr!("start-no-projects-found"))
        });
        div()
            .id("side")
            .occlude()
            .flex_none()
            .w(px(280.))
            .h_full()
            .flex()
            .flex_col()
            .gap(px(8.))
            .pt(px(12.))
            .px(px(8.))
            .pb(px(8.))
            .border_r_1()
            .border_color(colors.rule)
            .bg(colors.side)
            .capture_action(cx.listener(|this, _: &MoveUp, _, cx| this.choose(-1, cx)))
            .capture_action(cx.listener(|this, _: &MoveDown, _, cx| this.choose(1, cx)))
            .child(
                div().px(px(2.)).child(
                    Input::new(&self.search)
                        .id("search")
                        .aria_label(tr!("start-search-projects"))
                        .h(px(30.))
                        .bg(colors.button)
                        .text_size(px(13.))
                        .prefix(Icon::new(IconName::Search).small().text_color(colors.muted)),
                ),
            )
            .child(
                div()
                    .id("projects")
                    .min_h_0()
                    .p(px(2.))
                    .flex()
                    .flex_col()
                    .overflow_y_scroll()
                    .track_scroll(&self.list)
                    .children(rows),
            )
            .children(none)
    }

    fn render_project(
        row: usize,
        project: &Project,
        is_chosen: bool,
        colors: &Palette,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let Project { folder, is_missing } = project;
        let name = board_name(folder).into_owned();
        let shown = if *is_missing {
            tr!("project-not-found", folder = folder.display().to_string())
        } else {
            folder.display().to_string().into()
        };
        let hover = colors.hover;
        let label = div()
            .id("open")
            .test_support()
            .role(Role::Button)
            .aria_label(format!("{name}, {shown}"))
            .flex_1()
            .min_w_0()
            .py(px(10.))
            .pl(px(12.))
            .pr(px(4.))
            .child(div().text_size(px(15.)).child(name.clone()))
            .child(
                div()
                    .text_size(px(12.))
                    .text_color(colors.muted)
                    .child(shown.replace(':', NO_BREAK_COLON)),
            )
            .map(|label| {
                if *is_missing {
                    return label.opacity(0.55);
                }
                let folder = folder.clone();
                label.on_click(cx.listener(move |this, _, window, cx| {
                    this.open(folder.clone(), window, cx);
                }))
            });
        let (start, folder, is_missing) = (cx.weak_entity(), folder.clone(), *is_missing);
        let more = Button::new("more")
            .ghost()
            .size(px(28.))
            .icon(Icon::new(IconName::EllipsisVertical).text_color(colors.muted))
            .accessibility_label(tr!("start-more-options", name = name.as_str()))
            .dropdown_menu(move |menu, _, _| {
                let (start, shown, removed) = (start.clone(), folder.clone(), folder.clone());
                let show = PopupMenuItem::new(tr!("start-show-in-file-explorer"))
                    .on_click(move |_, _, cx| cx.reveal_path(&shown));
                let remove = PopupMenuItem::new(tr!("start-remove-from-list")).on_click(
                    move |_, window, cx| {
                        let _ = start.update(cx, |start, cx| start.forget(&removed, window, cx));
                    },
                );
                menu.when(!is_missing, |menu| menu.item(show)).item(remove)
            });
        div()
            .id(("project", row))
            .flex_none()
            .flex()
            .items_center()
            .rounded(px(6.))
            .hover(move |row| row.bg(hover))
            .when(is_chosen, |row| row.bg(hover))
            .child(label)
            .child(div().flex_none().mr(px(6.)).child(more))
    }

    fn render_actions(&self, colors: &Palette, cx: &Context<Self>) -> Div {
        let create = button("new", tr!("start-create"))
            .primary()
            .on_click(cx.listener(|this, _, window, cx| this.show_form(true, window, cx)));
        let open = button("browse", tr!("start-open"))
            .on_click(cx.listener(|this, _, window, cx| this.pick(false, Self::open, window, cx)));
        let open_zip =
            button("browse-zip", tr!("start-open")).on_click(cx.listener(|this, _, window, cx| {
                this.pick(true, Self::choose_zip, window, cx);
            }));
        panel(colors)
            .child(
                row(colors)
                    .child(about(
                        tr!("start-create-new-project"),
                        tr!("start-create-detail"),
                        colors,
                    ))
                    .child(create),
            )
            .child(
                row(colors)
                    .border_t_1()
                    .child(about(
                        tr!("start-open-folder-as-project"),
                        tr!("start-open-detail"),
                        colors,
                    ))
                    .child(open),
            )
            .child(
                row(colors)
                    .border_t_1()
                    .child(about(
                        tr!("start-open-zip-as-project"),
                        tr!("start-zip-detail"),
                        colors,
                    ))
                    .child(open_zip),
            )
    }

    fn render_form(&self, colors: &Palette, cx: &Context<Self>) -> AnyElement {
        let name = Input::new(&self.name)
            .id("name")
            .aria_label(tr!("start-project-name"))
            .h(px(30.))
            .bg(colors.button)
            .text_size(px(13.));
        let browse = button("pick-parent", tr!("start-browse")).on_click(cx.listener(
            |this, _, window, cx| {
                let picked = |this: &mut Self, folder, _: &mut Window, cx: &mut Context<Self>| {
                    this.parent = folder;
                    cx.notify();
                };
                this.pick(false, picked, window, cx);
            },
        ));
        let back =
            button("back", tr!("start-back")).on_click(cx.listener(|this, _, window, cx| {
                this.zip = None;
                this.show_form(false, window, cx);
            }));
        let create = button("create", tr!("start-create"))
            .primary()
            .on_click(cx.listener(|this, _, window, cx| this.create(window, cx)));
        let title = if self.zip.is_some() {
            tr!("start-open-zip-as-project")
        } else {
            tr!("start-create-new-project")
        };
        let parent = SharedString::from(self.parent.display().to_string());
        let location = div()
            .id("location")
            .test_support()
            .role(Role::Group)
            .aria_label(tr!("start-location-label", folder = parent.as_ref()))
            .flex_1()
            .min_w_0()
            .h(px(30.))
            .flex()
            .items_center()
            .gap(px(8.))
            .px(px(10.))
            .rounded(px(6.))
            .border_1()
            .border_color(colors.button_edge)
            .bg(colors.page)
            .child(
                Icon::new(IconName::Folder)
                    .small()
                    .flex_none()
                    .text_color(colors.muted),
            )
            .child(div().min_w_0().truncate().child(parent));
        let result = self.result(cx);
        panel(colors)
            .id("form")
            .test_support()
            .role(Role::Group)
            .aria_label(title.clone())
            .py(px(20.))
            .child(
                div()
                    .text_size(px(16.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(title),
            )
            .child(
                div()
                    .mt(px(16.))
                    .mb(px(6.))
                    .child(tr!("start-project-name")),
            )
            .child(name)
            .child(div().mt(px(16.)).mb(px(6.)).child(tr!("start-location")))
            .child(div().flex().gap(px(8.)).child(location).child(browse))
            .child(
                div()
                    .id("result")
                    .test_support()
                    .role(Role::Status)
                    .aria_label(result.clone())
                    .mt(px(10.))
                    .text_size(px(12.))
                    .text_color(colors.muted)
                    .child(result.replace(':', NO_BREAK_COLON)),
            )
            .child(
                div()
                    .mt(px(20.))
                    .flex()
                    .justify_end()
                    .gap(px(8.))
                    .child(back)
                    .child(create),
            )
            .into_any_element()
    }

    fn result(&self, cx: &App) -> SharedString {
        match new_folder(&self.parent, &self.name.read(cx).value()) {
            Ok(folder) => tr!("start-result", folder = folder.display().to_string()),
            Err(_) => tr!("start-result-unnamed"),
        }
    }
}

fn button(id: &'static str, label: SharedString) -> Button {
    Button::new(id)
        .accessibility_label(label.clone())
        .child(div().text_size(px(13.)).child(label))
        .flex_none()
        .w(px(100.))
        .h(px(30.))
}

fn panel(colors: &Palette) -> Div {
    div()
        .occlude()
        .w_full()
        .max_w(px(468.))
        .mt(px(32.))
        .px(px(20.))
        .rounded(px(10.))
        .bg(colors.panel)
}

fn row(colors: &Palette) -> Div {
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(16.))
        .min_h(px(76.))
        .py(px(14.))
        .border_color(colors.rule)
}

fn about(title: SharedString, detail: impl Into<SharedString>, colors: &Palette) -> Div {
    div().min_w_0().child(title).child(
        div()
            .mt(px(2.))
            .text_size(px(12.))
            .text_color(colors.muted)
            .child(detail.into()),
    )
}

fn window_buttons(colors: &Palette) -> Div {
    let button = |id, label: SharedString, icon, hover: Hsla| {
        div()
            .id(id)
            .role(Role::Button)
            .aria_label(label)
            .occlude()
            .w(px(44.))
            .h(px(30.))
            .flex()
            .items_center()
            .justify_center()
            .hover(move |button| button.bg(hover))
            .child(Icon::new(icon).small())
    };
    div()
        .absolute()
        .top_0()
        .right_0()
        .flex()
        .child(
            button(
                "minimize",
                tr!("start-minimize"),
                IconName::WindowMinimize,
                colors.hover,
            )
            .on_click(|_, window, _| window.minimize_window()),
        )
        .child(
            button(
                "close",
                tr!("start-close"),
                IconName::WindowClose,
                rgb(theme::CLOSE).into(),
            )
            .on_click(|_, window, _| window.remove_window()),
        )
}

impl Render for Start {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = palette(cx);
        let side = (!self.projects.is_empty()).then(|| self.render_side(&colors, cx));
        let panel = if self.is_creating {
            self.render_form(&colors, cx)
        } else {
            self.render_actions(&colors, cx).into_any_element()
        };
        let problem = self.problem.clone().map(|problem| {
            div()
                .mt(px(16.))
                .text_center()
                .text_color(colors.error)
                .child(problem)
        });
        let opens_zip = self.zip.is_some() && self.creating.is_some();
        let working = opens_zip.then(|| {
            div()
                .mt(px(16.))
                .text_color(colors.muted)
                .child(tr!("start-opening-zip"))
        });
        let main = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .items_center()
            .pt(px(54.))
            .px(px(36.))
            .child(logo(92.))
            .child(
                div()
                    .mt(px(16.))
                    .text_size(px(28.))
                    .line_height(px(36.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("Mosa Native"),
            )
            .child(
                div()
                    .mt(px(4.))
                    .text_color(colors.muted)
                    .child(tr!("start-version", version = env!("CARGO_PKG_VERSION"))),
            )
            .child(panel)
            .children(working)
            .children(problem);
        let handle = div()
            .absolute()
            .inset_0()
            .window_control_area(WindowControlArea::Drag)
            .when(!cfg!(windows), |handle| {
                handle.on_mouse_down(MouseButton::Left, |_, window, _| window.start_window_move())
            });
        div()
            .relative()
            .size_full()
            .flex()
            .bg(colors.page)
            .text_color(colors.text)
            .text_size(px(13.))
            .line_height(relative(1.4))
            .child(handle)
            .children(side)
            .child(main)
            .when(i18n::has_choice(), |start| {
                let button = Button::new("language").ghost().small();
                start.child(
                    div()
                        .absolute()
                        .right(px(12.))
                        .bottom(px(12.))
                        .child(i18n::draw_choice(button, true, Anchor::BottomRight, cx)),
                )
            })
            .when(!cfg!(target_os = "macos"), |start| {
                start.child(window_buttons(&colors))
            })
    }
}

#[cfg(test)]
mod tests {
    use std::prelude::v1::test;

    use gpui_kit::component::Root;
    use gpui_kit::test::{TestQueryExt, TestWindowExt};
    use tempfile::TempDir;

    use super::*;

    const NAMES: [&str; 3] = ["Año 1", "Garden Party", "Story"];

    fn prepare() -> (TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("data/recent.json");
        for name in NAMES.iter().rev() {
            let folder = dir.path().join(name);
            fs::create_dir(&folder).unwrap();
            fs::write(folder.join("Note.md"), "text").unwrap();
            recent::add(&file, &folder, None).unwrap();
        }
        (dir, file)
    }

    fn start<'a>(
        file: &Path,
        cx: &'a mut TestAppContext,
    ) -> (Entity<Start>, &'a mut VisualTestContext) {
        cx.update(gpui_kit::init);
        let file = file.to_path_buf();
        cx.update(|cx| windows::init(Some(file.clone()), cx));
        let mut start = None;
        let (_, cx) = cx.add_window_view(|window, cx| {
            theme::follow(window, cx);
            let view = cx.new(|cx| Start::new(Some(file), None, window, cx));
            start = Some(view.clone());
            Root::new(view, window, cx)
        });
        settle(cx);
        (start.unwrap(), cx)
    }

    fn is_open(cx: &mut VisualTestContext) -> bool {
        let start = cx.window_handle();
        let windows = cx.windows();
        assert_eq!(windows.len(), 1);
        !windows.contains(&start)
    }

    fn settle(cx: &mut VisualTestContext) {
        cx.run_until_parked();
        if !is_open(cx) {
            cx.update(|window, cx| window.render_frame(cx));
        }
    }

    fn press(key: &str, cx: &mut VisualTestContext) {
        cx.update(|window, cx| window.press(key, cx));
        settle(cx);
    }

    fn write(text: &str, cx: &mut VisualTestContext) {
        cx.simulate_input(text);
        settle(cx);
    }

    fn click(id: &'static str, cx: &mut VisualTestContext) {
        cx.update(|window, cx| window.click(id, cx));
        settle(cx);
    }

    fn shows(label: &str, cx: &mut VisualTestContext) {
        cx.update(|window, _| window.find_by_label(label));
    }

    fn options(row: usize, cx: &mut VisualTestContext) -> [bool; 2] {
        cx.update(|window, cx| window.within(("project", row)).click("more", cx));
        settle(cx);
        let shown = ["Show in File Explorer", "Remove from list"]
            .map(|label| cx.update(|window, _| window.try_find_by_label(label).is_some()));
        press("escape", cx);
        shown
    }

    fn will_create(folder: &Path) -> String {
        format!("Your project will be created in {}", folder.display())
    }

    fn chosen(start: &Entity<Start>, cx: &mut VisualTestContext) -> Option<String> {
        start.read_with(cx, |start, cx| {
            let folder = start.chosen(&start.found(cx))?;
            Some(board_name(&folder).into_owned())
        })
    }

    fn rows(start: &Entity<Start>, cx: &mut VisualTestContext) -> usize {
        start.read_with(cx, |start, cx| start.found(cx).len())
    }

    #[gpui_kit::test]
    fn the_last_project_is_chosen_and_enter_opens_it(cx: &mut TestAppContext) {
        let (dir, file) = prepare();
        let (start, cx) = start(&file, cx);
        assert_eq!(chosen(&start, cx).unwrap(), "Año 1");
        for (key, name) in [("up", 0), ("down", 1), ("down", 2), ("down", 2), ("up", 1)] {
            press(key, cx);
            assert_eq!(chosen(&start, cx).unwrap(), NAMES[name]);
        }
        press("enter", cx);
        assert!(is_open(cx));
        assert_eq!(recent::read(&file).unwrap()[0], dir.path().join(NAMES[1]));
    }

    #[gpui_kit::test]
    fn typing_filters_and_a_click_opens(cx: &mut TestAppContext) {
        let (_dir, file) = prepare();
        let (start, cx) = start(&file, cx);
        press("down", cx);
        write("ANO", cx);
        assert_eq!(rows(&start, cx), 1);
        assert_eq!(chosen(&start, cx).unwrap(), "Año 1");
        write("x", cx);
        assert_eq!((rows(&start, cx), chosen(&start, cx)), (0, None));
        press("enter", cx);
        assert!(!is_open(cx));
        press("backspace", cx);
        cx.update(|window, cx| window.within(("project", 0usize)).click("open", cx));
        cx.run_until_parked();
        assert!(is_open(cx));
    }

    #[gpui_kit::test]
    fn removing_a_project_leaves_its_files(cx: &mut TestAppContext) {
        let (dir, file) = prepare();
        let (start, cx) = start(&file, cx);
        for left in [2, 1, 0] {
            cx.update(|window, cx| window.within(("project", 0usize)).click("more", cx));
            settle(cx);
            press("down", cx);
            press("down", cx);
            press("enter", cx);
            assert!(!is_open(cx));
            assert_eq!(rows(&start, cx), left);
            assert_eq!(recent::read(&file).unwrap().len(), left);
        }
        assert!(cx.update(|window, _| window.try_find("search").is_none()));
        for name in NAMES {
            let note = dir.path().join(name).join("Note.md");
            assert_eq!(fs::read_to_string(note).unwrap(), "text");
        }
    }

    #[gpui_kit::test]
    fn a_missing_project_is_skipped_until_it_comes_back(cx: &mut TestAppContext) {
        let (dir, file) = prepare();
        let folder = dir.path().join(NAMES[0]);
        let (start, cx) = start(&file, cx);
        fs::rename(&folder, dir.path().join("Moved")).unwrap();
        press("enter", cx);
        assert!(!is_open(cx));
        let problem = start.read_with(cx, |start, _| start.problem.clone().unwrap());
        assert!(problem.contains("not found"));
        assert_eq!(rows(&start, cx), 3);
        assert_eq!(chosen(&start, cx).unwrap(), "Garden Party");
        let label = format!("Año 1, Folder not found: {}", folder.display());
        shows(&label, cx);
        assert_eq!(options(0, cx), [false, true]);

        fs::rename(dir.path().join("Moved"), &folder).unwrap();
        start.update(cx, |start, cx| start.find_missing(cx));
        settle(cx);
        assert_eq!(options(0, cx), [true, true]);
        assert_eq!(chosen(&start, cx).unwrap(), "Año 1");
        press("enter", cx);
        assert!(is_open(cx));
    }

    #[gpui_kit::test]
    fn a_missing_project_can_be_removed(cx: &mut TestAppContext) {
        let (dir, file) = prepare();
        fs::remove_dir_all(dir.path().join(NAMES[0])).unwrap();
        let (start, cx) = start(&file, cx);
        cx.update(|window, cx| window.within(("project", 0usize)).click("more", cx));
        settle(cx);
        press("down", cx);
        press("enter", cx);
        assert_eq!(rows(&start, cx), 2);
        let left = NAMES[1..].iter().map(|name| dir.path().join(name));
        assert_eq!(recent::read(&file).unwrap(), left.collect::<Vec<_>>());
    }

    #[gpui_kit::test]
    fn a_new_project_is_created_where_it_was_chosen(cx: &mut TestAppContext) {
        let (dir, file) = prepare();
        let (_, cx) = start(&file, cx);
        click("new", cx);
        click("back", cx);
        click("new", cx);
        shows("Create new project", cx);
        write("Story", cx);
        click("pick-parent", cx);
        let parent = dir.path().to_path_buf();
        cx.simulate_path_prompt_response(|_| Some(vec![parent]));
        settle(cx);
        shows(&format!("Location: {}", dir.path().display()), cx);
        shows(&will_create(&dir.path().join("Story")), cx);
        press("enter", cx);
        assert!(!is_open(cx));
        write("/", cx);
        shows("A new folder with this name will be created there.", cx);
        press("backspace", cx);
        write(" two ", cx);
        let folder = dir.path().join("Story two");
        shows(&will_create(&folder), cx);
        click("create", cx);
        assert!(is_open(cx));
        assert!(board::read(&folder).unwrap().is_empty());
        assert_eq!(recent::read(&file).unwrap()[0], folder);
    }

    #[gpui_kit::test]
    fn a_project_created_inside_another_one_is_its_own(cx: &mut TestAppContext) {
        let (dir, file) = prepare();
        fs::create_dir(dir.path().join(".mosa")).unwrap();
        let (_, cx) = start(&file, cx);
        click("new", cx);
        click("pick-parent", cx);
        let parent = dir.path().to_path_buf();
        cx.simulate_path_prompt_response(|_| Some(vec![parent]));
        settle(cx);
        write("New", cx);
        press("enter", cx);
        assert!(is_open(cx));
        assert_eq!(recent::read(&file).unwrap()[0], dir.path().join("New"));
    }

    #[gpui_kit::test]
    fn a_folder_that_is_not_listed_opens_too(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("data/recent.json");
        let folder = dir.path().join("Ideas");
        fs::create_dir(&folder).unwrap();
        let (_, cx) = start(&file, cx);
        click("browse", cx);
        let picked = folder.clone();
        cx.simulate_path_prompt_response(|_| Some(vec![picked]));
        settle(cx);
        assert!(is_open(cx));
        assert_eq!(recent::read(&file).unwrap(), [folder]);
    }

    #[gpui_kit::test]
    fn a_zip_opens_as_a_project(cx: &mut TestAppContext) {
        let (dir, file) = prepare();
        let story = dir.path().join("Story");
        let [zip, other] = ["Shared.zip", "Other.zip"].map(|name| dir.path().join(name));
        board::export_zip(&story, &board::Export::default(), &zip).unwrap();
        fs::write(&other, "not a ZIP").unwrap();
        let (start, cx) = start(&file, cx);
        for (chosen, is_shown) in [(other, false), (zip, true)] {
            click("browse-zip", cx);
            cx.simulate_path_prompt_response(|_| Some(vec![chosen]));
            settle(cx);
            assert_eq!(start.read_with(cx, |start, _| start.is_creating), is_shown);
            assert_eq!(
                start.read_with(cx, |start, _| start.problem.is_some()),
                !is_shown
            );
        }
        shows("Open ZIP as project", cx);
        click("pick-parent", cx);
        let parent = dir.path().to_path_buf();
        cx.simulate_path_prompt_response(|_| Some(vec![parent]));
        settle(cx);
        let folder = dir.path().join("Shared");
        shows(&will_create(&folder), cx);
        click("create", cx);
        assert!(is_open(cx));
        assert_eq!(fs::read_to_string(folder.join("Note.md")).unwrap(), "text");
        assert_eq!(recent::read(&file).unwrap()[0], folder);
    }
}

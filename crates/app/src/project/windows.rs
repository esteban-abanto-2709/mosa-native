use std::path::{Path, PathBuf};

use board::Contents;
use gpui_kit::base::input::Redo;
use gpui_kit::component::TitleBar;
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::start::Start;
use super::{instructions, mcp_config, recent};
use crate::boards::viewed;
use crate::boards::{Boards, is_missing, read_patiently};
use crate::i18n::{explain, tr};
use crate::icons::logo;
use crate::saver::board_name;
use crate::theme;

const START_SIZE: Size<Pixels> = size(px(800.), px(650.));
const BOARD_SIZE: Size<Pixels> = size(px(1440.), px(900.));
pub const TITLE_BAR: Pixels = px(36.);

pub const OPEN_ANOTHER_KEY: &str = if cfg!(target_os = "macos") {
    "cmd-o"
} else {
    "ctrl-o"
};

actions!(mosa, [OpenAnother]);

enum StartWindow {
    Closed,
    Opening,
    Open(AnyWindowHandle, WeakEntity<Start>),
}

struct Project {
    folder: PathBuf,
    window: AnyWindowHandle,
    boards: WeakEntity<Boards>,
}

struct Windows {
    recent_file: Option<PathBuf>,
    projects: Vec<Project>,
    start: StartWindow,
}

impl Global for Windows {}

pub fn init(recent_file: Option<PathBuf>, cx: &mut App) {
    cx.set_global(Windows {
        recent_file,
        projects: Vec::new(),
        start: StartWindow::Closed,
    });
    cx.bind_keys([
        KeyBinding::new(OPEN_ANOTHER_KEY, OpenAnother, None),
        KeyBinding::new("ctrl-shift-z", Redo, Some("Input")),
    ]);
    cx.on_action(|_: &OpenAnother, cx| open_start(None, cx));
}

pub fn title_bar(
    project: &Path,
    on_close: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    cx: &App,
) -> Div {
    let colors = theme::palette(cx);
    let name = div()
        .flex()
        .items_center()
        .min_w_0()
        .gap_2()
        .text_size(px(12.))
        .child(logo(16.))
        .child(
            div()
                .min_w_0()
                .truncate()
                .child(board_name(project).into_owned()),
        );
    let bar = TitleBar::new()
        .h(TITLE_BAR)
        .when(!cfg!(target_os = "macos"), |bar| bar.pl_4())
        .border_b_0()
        .bg(colors.canvas)
        .text_color(colors.text)
        .on_close_window(on_close)
        .child(name);
    div()
        .absolute()
        .top_0()
        .left_0()
        .w_full()
        .occlude()
        .child(bar)
}

fn show_open(folder: &Path, path: Vec<String>, cx: &mut App) -> bool {
    let projects = &cx.global::<Windows>().projects;
    let open = projects.iter().rev().find(|open| open.folder == folder);
    let Some((window, boards)) = open.map(|open| (open.window, open.boards.clone())) else {
        return false;
    };
    let is_open = bring_to_front(window, cx);
    if is_open && !path.is_empty() {
        let _ = window.update(cx, |_, window, cx| {
            boards.update(cx, |boards, cx| boards.go(path, window, cx))
        });
    }
    is_open
}

fn bring_to_front(window: AnyWindowHandle, cx: &mut App) -> bool {
    let is_open = cx.windows().contains(&window);
    if is_open {
        cx.defer(move |cx| {
            let _ = window.update(cx, |_, window, _| window.activate_window());
        });
    }
    is_open
}

pub fn open_start(problem: Option<SharedString>, cx: &mut App) {
    let shown = match &cx.global::<Windows>().start {
        StartWindow::Closed => None,
        StartWindow::Opening => return,
        StartWindow::Open(window, start) => Some((*window, start.clone())),
    };
    if let Some((window, start)) = shown
        && bring_to_front(window, cx)
    {
        if let Some(problem) = problem {
            let _ = start.update(cx, |start, cx| start.fail(problem, cx));
        }
        return;
    }
    let windows = cx.global_mut::<Windows>();
    windows.start = StartWindow::Opening;
    let recent_file = windows.recent_file.clone();
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::centered(None, START_SIZE, cx)),
        titlebar: Some(TitlebarOptions {
            title: Some("Mosa Native".into()),
            appears_transparent: true,
            ..Default::default()
        }),
        app_owns_titlebar_drag: true,
        is_resizable: false,
        ..Default::default()
    };
    let opening = gpui_kit::open_window(options, cx, move |window, cx| {
        theme::follow(window, cx);
        cx.new(|cx| Start::new(recent_file, problem, window, cx))
    });
    cx.spawn(async move |cx| {
        let opened = opening.await;
        cx.update(|cx| {
            cx.global_mut::<Windows>().start = match &opened {
                Ok((window, start)) => StartWindow::Open(*window, start.downgrade()),
                Err(_) => StartWindow::Closed,
            };
            if let Ok((window, _)) = &opened {
                bring_to_front(*window, cx);
            }
        });
        opened.map(|_| ())
    })
    .detach_and_log_err(cx);
}

pub async fn open_folder(folder: PathBuf, cx: &mut AsyncApp) -> Result<(), SharedString> {
    let finding = cx.background_spawn({
        let folder = folder.clone();
        async move {
            let found = board::find_project(&folder);
            let (root, path) = found.unwrap_or((folder, Vec::new()));
            (root.canonicalize().unwrap_or(root.clone()), root, path)
        }
    });
    let (real, root, path) = finding.await;
    let inside = (!path.is_empty()).then(|| folder.clone());
    if cx.update(|cx| show_open(&real, path.clone(), cx)) {
        remember(root, inside, cx);
        return Ok(());
    }
    let reading = cx.update(|cx| read_patiently(root.clone(), Vec::new(), cx));
    let shown = root.display();
    let contents = reading.await.map_err(|error| {
        if is_missing(&error) {
            tr!("project-not-found", folder = shown.to_string())
        } else {
            tr!(
                "project-unopened",
                folder = shown.to_string(),
                error = explain(&error)
            )
        }
    })?;
    let preparing = cx.background_spawn({
        let root = root.clone();
        async move { board::prepare_project(&root) }
    });
    let prepared = preparing.await;
    let chosen = if path.is_empty() {
        None
    } else {
        let reading = cx.update(|cx| read_patiently(root.clone(), path.clone(), cx));
        Some((path, reading.await))
    };
    let (window, boards) = cx
        .update(|cx| open_board(root.clone(), real, contents, chosen, cx))
        .await
        .map_err(|error| tr!("project-no-window", error = error.to_string()))?;
    cx.update(|cx| bring_to_front(window, cx));
    if let Err(error) = prepared {
        let problem = tr!("project-unprepared", error = explain(&error));
        boards.update(cx, |boards, cx| boards.warn(problem, cx));
    }
    cx.background_spawn({
        let root = root.clone();
        async move {
            if let Err(error) = instructions::write(&root) {
                eprintln!("Could not write the instructions for the AI: {error}");
            }
            if let Err(error) = mcp_config::write(&root) {
                eprintln!("Could not set up the MCP server: {error}");
            }
        }
    })
    .detach();
    remember(root, inside, cx);
    Ok(())
}

fn remember(root: PathBuf, board: Option<PathBuf>, cx: &mut AsyncApp) {
    let recent_file = cx.update(|cx| cx.global::<Windows>().recent_file.clone());
    if let Some(file) = recent_file {
        cx.background_spawn(async move { recent::add(&file, &root, board.as_deref()) })
            .detach();
    }
}

fn open_board(
    folder: PathBuf,
    real: PathBuf,
    contents: Contents,
    chosen: Option<(Vec<String>, Result<Contents, board::Error>)>,
    cx: &mut App,
) -> Task<Result<(AnyWindowHandle, Entity<Boards>)>> {
    let bounds = Bounds::centered(None, BOARD_SIZE, cx);
    let bounds = if cfg!(test) {
        WindowBounds::Windowed(bounds)
    } else {
        WindowBounds::Maximized(bounds)
    };
    let options = WindowOptions {
        window_bounds: Some(bounds),
        titlebar: Some(TitlebarOptions {
            title: Some(board_name(&folder).into_owned().into()),
            ..TitleBar::title_bar_options()
        }),
        app_owns_titlebar_drag: true,
        ..Default::default()
    };
    gpui_kit::open_window(options, cx, move |window, cx| {
        theme::follow(window, cx);
        let open = cx.windows();
        let projects = &mut cx.global_mut::<Windows>().projects;
        projects.retain(|project| open.contains(&project.window));
        let boards = cx.new(|cx| {
            let recent_file = cx.global::<Windows>().recent_file.as_ref();
            let viewed_file = recent_file.map(|file| file.with_file_name(viewed::FILE));
            let mut boards = Boards::new(folder, contents, window, cx);
            if let Some((path, contents)) = chosen {
                boards.start_at(path, contents, window, cx);
            }
            if let Some(file) = viewed_file {
                boards.remember(file, cx);
            }
            if !cfg!(test) {
                boards.watch(window, cx);
            }
            boards
        });
        cx.global_mut::<Windows>().projects.push(Project {
            folder: real,
            window: window.window_handle(),
            boards: boards.downgrade(),
        });
        boards
    })
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::prelude::v1::test;
    use std::time::Duration;

    use gpui_kit::component::ActiveTheme;
    use tempfile::TempDir;

    use super::*;
    use crate::theme::Choice;

    fn prepare(cx: &mut TestAppContext) -> TempDir {
        cx.update(gpui_kit::init);
        let dir = tempfile::tempdir().unwrap();
        for name in ["Año 1", "Story"] {
            fs::create_dir(dir.path().join(name)).unwrap();
        }
        cx.update(|cx| init(Some(dir.path().join("data/recent.json")), cx));
        dir
    }

    fn open(folder: PathBuf, cx: &mut TestAppContext) {
        cx.update(|cx| {
            cx.spawn(async move |cx| open_folder(folder, cx).await.unwrap())
                .detach();
        });
        cx.run_until_parked();
    }

    fn front(cx: &mut TestAppContext) -> AnyWindowHandle {
        cx.update(|cx| cx.active_window()).unwrap()
    }

    #[gpui_kit::test]
    fn a_project_opens_once_in_its_own_window(cx: &mut TestAppContext) {
        let dir = prepare(cx);
        let [one, two] = ["Año 1", "Story"].map(|name| dir.path().join(name));
        open(one.clone(), cx);
        let first = cx.windows()[0];
        open(two, cx);
        assert_eq!(cx.windows().len(), 2);

        open(one.join("../Año 1/"), cx);
        assert_eq!(cx.windows().len(), 2);
        assert_eq!(front(cx), first);

        first
            .update(cx, |_, window, _| window.remove_window())
            .unwrap();
        cx.run_until_parked();
        assert_eq!(cx.windows().len(), 1);
        open(one, cx);
        assert_eq!(cx.windows().len(), 2);
        assert!(!cx.windows().contains(&first));
    }

    #[gpui_kit::test]
    fn a_project_opens_with_its_instructions_if_they_can_be_written(cx: &mut TestAppContext) {
        let dir = prepare(cx);
        let [one, two] = ["Año 1", "Story"].map(|name| dir.path().join(name));
        fs::write(two.join(".claude"), "not a folder").unwrap();
        open(one.clone(), cx);
        assert!(one.join(".claude/rules/mosa-native.md").is_file());
        open(two, cx);
        assert_eq!(cx.windows().len(), 2);
    }

    #[gpui_kit::test]
    fn a_board_opens_its_project_at_that_board(cx: &mut TestAppContext) {
        let dir = prepare(cx);
        let root = dir.path().join("Story");
        fs::create_dir_all(root.join("Cast/Crew")).unwrap();
        fs::create_dir(root.join(".mosa")).unwrap();
        let recent_file = dir.path().join("data/recent.json");
        recent::add(&recent_file, &root.join("Cast"), None).unwrap();
        let shown = || viewed::read(&dir.path().join("data/viewed.json"), &root)[0].join("/");

        open(root.join("Cast"), cx);
        assert_eq!(shown(), "Cast");
        assert_eq!(
            recent::read(&recent_file).unwrap(),
            std::slice::from_ref(&root)
        );
        assert!(root.join(".claude").exists() && !root.join("Cast/.claude").exists());

        for (folder, board) in [
            ("Cast/Crew", "Cast/Crew"),
            ("", "Cast/Crew"),
            ("Cast", "Cast"),
        ] {
            open(root.join(folder), cx);
            assert_eq!((cx.windows().len(), &*shown()), (1, board));
        }
        assert_eq!(
            recent::read(&recent_file).unwrap(),
            std::slice::from_ref(&root)
        );
    }

    #[gpui_kit::test]
    fn an_older_project_opens_with_its_trash(cx: &mut TestAppContext) {
        let dir = prepare(cx);
        let root = dir.path().join("Story");
        fs::write(root.join("Note.md"), "text").unwrap();
        board::trash(&root, &[], "Note.md", &[]).unwrap();
        fs::rename(root.join(".mosa/trash"), root.join(".trash")).unwrap();
        fs::remove_dir(root.join(".mosa")).unwrap();
        open(root.clone(), cx);
        assert_eq!(board::read_trash(&root).unwrap().len(), 1);
        assert!(root.join(".mosa/tags.json").is_file() && !root.join(".trash").exists());
    }

    fn press_open_another(window: AnyWindowHandle, cx: &mut TestAppContext) {
        cx.simulate_keystrokes(window, OPEN_ANOTHER_KEY);
        cx.run_until_parked();
    }

    #[gpui_kit::test]
    fn the_start_screen_opens_once_over_a_project(cx: &mut TestAppContext) {
        let dir = prepare(cx);
        open(dir.path().join("Story"), cx);
        let project = cx.windows()[0];
        cx.simulate_keystrokes(project, &[OPEN_ANOTHER_KEY; 2].join(" "));
        cx.run_until_parked();
        assert_eq!(cx.windows().len(), 2);
        let start = *cx.windows().iter().find(|w| **w != project).unwrap();

        project
            .update(cx, |_, window, _| window.activate_window())
            .unwrap();
        press_open_another(project, cx);
        assert_eq!((cx.windows().len(), front(cx)), (2, start));

        press_open_another(start, cx);
        assert_eq!((cx.windows().len(), front(cx)), (2, start));

        cx.simulate_keystrokes(start, "enter");
        cx.run_until_parked();
        assert_eq!(cx.windows(), [project]);
        assert_eq!(front(cx), project);

        press_open_another(project, cx);
        assert_eq!(cx.windows().len(), 2);
    }

    #[gpui_kit::test]
    fn the_theme_changes_in_every_window_and_is_remembered(cx: &mut TestAppContext) {
        let dir = prepare(cx);
        let file = dir.path().join("data/theme.json");
        cx.update(|cx| theme::init(Some(file.clone()), cx));
        open(dir.path().join("Story"), cx);
        cx.update(|cx| open_start(None, cx));
        cx.run_until_parked();
        let is_dark = |cx: &mut TestAppContext| cx.update(|cx| cx.theme().is_dark());
        assert!(!is_dark(cx));
        for (window, dark) in cx.windows().into_iter().zip([true, false]) {
            cx.simulate_keystrokes(window, "secondary-shift-d secondary-shift-d");
            cx.run_until_parked();
            assert_eq!(is_dark(cx), dark);
            cx.executor().advance_clock(Duration::from_secs(1));
        }
        let saved = |cx: &mut TestAppContext| {
            cx.update(|cx| theme::init(Some(file.clone()), cx));
            cx.update(|cx| theme::choice(cx))
        };
        assert_eq!(saved(cx), Choice::Light);
        cx.update(|cx| theme::choose(Choice::Dark, cx));
        cx.run_until_parked();
        assert_eq!(saved(cx), Choice::Dark);
        open(dir.path().join("Año 1"), cx);
        assert!(is_dark(cx));
    }

    #[gpui_kit::test]
    fn a_problem_reaches_the_start_screen_that_is_open(cx: &mut TestAppContext) {
        let _dir = prepare(cx);
        cx.update(|cx| open_start(None, cx));
        cx.run_until_parked();
        for (problem, shown) in [(Some("Not found"), "Not found"), (None, "Not found")] {
            cx.update(|cx| open_start(problem.map(Into::into), cx));
            cx.run_until_parked();
            assert_eq!(cx.windows().len(), 1);
            cx.update(|cx| {
                let StartWindow::Open(_, start) = &cx.global::<Windows>().start else {
                    panic!("the start screen is not open");
                };
                let start = start.upgrade().unwrap();
                assert_eq!(start.read(cx).problem.as_deref(), Some(shown));
            });
        }
    }
}

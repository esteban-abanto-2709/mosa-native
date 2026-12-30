#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod audio;
mod board_picker;
mod boards;
mod canvas;
mod colors;
mod comment_panel;
mod create;
mod editor;
mod format_bar;
mod geometry;
mod grid;
mod history;
mod icon_picker;
mod icons;
mod image_editor;
mod images;
mod instructions;
mod lines;
mod note;
mod picture;
mod previews;
mod recent;
mod saver;
mod search;
mod side_panel;
mod single;
mod start;
mod tag_menu;
mod tag_panel;
mod tags;
mod theme;
mod toolbar;
mod trail;
mod trash;
mod view_menu;
mod viewed;
mod viewer;
mod watcher;
mod windows;

use std::env;
use std::path::{PathBuf, absolute};

use gpui_kit::*;

use crate::single::Copy;

fn main() {
    if env::args_os()
        .nth(1)
        .is_some_and(|arg| arg == picture::COMMAND)
    {
        return picture::run();
    }
    let folder = env::args_os().nth(1).map(PathBuf::from);
    let folder = folder.map(|folder| absolute(&folder).unwrap_or(folder));
    let requests = match single::default_name().map(|name| single::start(&name, folder.as_deref()))
    {
        Some(Ok(Copy::Second)) => return,
        Some(Ok(Copy::First(requests))) => Some(requests),
        Some(Err(error)) => {
            eprintln!("Could not check if Mosa Native is already open: {error}");
            None
        }
        None => None,
    };
    gpui_kit::application()
        .with_assets(icons::Assets)
        .with_quit_mode(QuitMode::LastWindowClosed)
        .run(move |cx| {
            gpui_kit::init(cx);
            theme::add_fonts(cx);
            theme::init(theme::default_file(), cx);
            editor::init(cx);
            windows::init(recent::default_file(), cx);
            cx.spawn(async move |cx| {
                show(folder, cx).await;
                let Some(requests) = requests else {
                    return;
                };
                while let Ok(mut request) = requests.recv().await {
                    show(request.folder.take(), cx).await;
                    request.answer();
                }
            })
            .detach();
        });
}

async fn show(folder: Option<PathBuf>, cx: &mut AsyncApp) {
    let problem = match folder {
        Some(folder) => match windows::open_folder(folder, cx).await {
            Ok(()) => return,
            Err(problem) => Some(problem),
        },
        None => None,
    };
    cx.update(|cx| windows::open_start(problem, cx));
}

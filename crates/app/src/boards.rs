mod archive;
mod export;
mod menus;
mod path;
pub mod picture;
mod sides;
mod sync;
mod trail;
mod travel;
mod view_menu;
pub mod viewed;
mod watcher;

use std::cell::Cell;
use std::collections::HashMap;
use std::io::ErrorKind;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use board::search::Place;
use board::{Contents, Error, Where};
use gpui_kit::base::input::Escape;
use gpui_kit::component::button::Button;
use gpui_kit::component::{ActiveTheme, WindowExt};
use gpui_kit::prelude::*;
use gpui_kit::*;

use self::menus::Open;
use self::sides::SidePanel;
use self::sync::Settling;
pub use self::sync::read_patiently;
use self::trail::Hop;
use self::viewed::Viewed;
use crate::canvas::{
    Canvas, Clip, Commented, CopyList, FindCard, FollowLink, Importing, Marked, OpenBoard,
    OpenImage, OpenSwatch, OpenTags, Released, TrashedCard, Untrashed, sheet,
};
use crate::i18n::{locate, tr};
use crate::images::Images;
use crate::images::editor::{CloseImageEditor, ImageEditor};
use crate::images::viewer::{CloseViewer, EditShown, Viewer};
use crate::panels::search::SearchPanel;
use crate::panels::trash::TrashPanel;
use crate::project::windows;
use crate::saver::Saver;
use crate::tags::TagList;
use crate::toolbar::{self, Bar, CardTools, Kind, Tool};

const PATH_HEIGHT: Pixels = px(44.);
pub const CRUMB: f64 = 14.0;
pub const DRAG_START: f64 = 3.0;
const PAUSE: Duration = Duration::from_millis(150);
const READ_AGAIN: Duration = Duration::from_millis(200);

pub fn home() -> SharedString {
    tr!("board-home")
}

enum Page {
    Board(Entity<Canvas>),
    Problem(SharedString),
}

type Shared<'a> = (
    &'a Entity<Saver>,
    &'a Entity<Images>,
    &'a Entity<TagList>,
    &'a Entity<Clip>,
    &'a Entity<CopyList>,
);

pub struct Boards {
    root: PathBuf,
    path: Vec<String>,
    way: Vec<Hop>,
    page: Page,
    visited: HashMap<PathBuf, Entity<Canvas>>,
    reading: Option<Task<()>>,
    is_looking: bool,
    look_after: Option<Duration>,
    settling: Settling,
    watching: Option<Task<()>>,
    unwatched: Option<SharedString>,
    saver: Entity<Saver>,
    images: Entity<Images>,
    crumbs: Entity<Images>,
    tags: Entity<TagList>,
    clip: Entity<Clip>,
    copies: Entity<CopyList>,
    tool: Option<Tool>,
    hovered: Option<Kind>,
    card_tools: CardTools,
    open: Option<Open>,
    trash: Option<Entity<TrashPanel>>,
    search: Option<Entity<SearchPanel>>,
    side_panel: Option<SidePanel>,
    viewed: Viewed,
    viewed_file: Option<PathBuf>,
    wanted: Option<(Vec<String>, Place)>,
    search_button: Rc<Cell<Bounds<Pixels>>>,
    viewer: Option<Entity<Viewer>>,
    image_editor: Option<Entity<ImageEditor>>,
    exporting: export::Exporting,
    _quit: Subscription,
    _keys: Subscription,
}

impl Boards {
    pub fn new(
        root: PathBuf,
        contents: Contents,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let this = cx.weak_entity();
        window.on_window_should_close(cx, move |window, cx| {
            this.update(cx, |this, cx| this.close(window, cx))
                .unwrap_or(true)
        });
        let (this, open) = (cx.weak_entity(), window.window_handle());
        let quit = App::on_app_quit(cx, move |cx| {
            let _ = open.update(cx, |_, window, cx| {
                this.update(cx, |this, cx| this.save_now(window, cx))
            });
            async {}
        });
        let (this, here) = (cx.weak_entity(), window.window_handle());
        let keys = cx.intercept_keystrokes(move |event, window, cx| {
            let Keystroke { modifiers, key, .. } = &event.keystroke;
            let is_search = key == "k" && *modifiers == Modifiers::secondary_key(cx);
            if is_search && window.window_handle() == here && !window.has_active_dialog(cx) {
                cx.stop_propagation();
                let _ = this.update(cx, |this, cx| this.open_search(window, cx));
            }
        });
        let saver = cx.new(|_| Saver::new(root.clone()));
        let images = cx.new(|_| Images::default());
        let crumbs = cx.new(|_| Images::default());
        cx.observe(&crumbs, |_, _, cx| cx.notify()).detach();
        let tags = cx.new(|_| TagList::new(root.clone()));
        let clip = cx.new(|_| Clip::default());
        let copies = cx.new(|_| CopyList::new(root.clone()));
        let shared = (&saver, &images, &tags, &clip, &copies);
        let home = Self::canvas(root.clone(), root.clone(), contents, shared, window, cx);
        home.update(cx, |home, cx| home.focus(window, cx));
        Self {
            visited: HashMap::from([(root.clone(), home.clone())]),
            root,
            path: Vec::new(),
            way: Vec::new(),
            page: Page::Board(home),
            reading: None,
            is_looking: false,
            look_after: None,
            settling: Settling::default(),
            watching: None,
            unwatched: None,
            saver,
            images,
            crumbs,
            tags,
            clip,
            copies,
            tool: None,
            hovered: None,
            card_tools: CardTools::default(),
            open: None,
            trash: None,
            search: None,
            side_panel: None,
            viewed: vec![Vec::new()],
            viewed_file: None,
            wanted: None,
            search_button: Rc::default(),
            viewer: None,
            image_editor: None,
            exporting: export::Exporting::default(),
            _quit: quit,
            _keys: keys,
        }
    }

    fn canvas(
        root: PathBuf,
        folder: PathBuf,
        contents: Contents,
        (saver, images, tags, clip, copies): Shared,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<Canvas> {
        let (saver, images) = (saver.clone(), images.clone());
        let (tags, clip, copies) = (tags.clone(), clip.clone(), copies.clone());
        let canvas = cx.new(|cx| {
            let mut canvas = Canvas::new(root, folder, contents, saver, images, window, cx);
            canvas.share_tags(tags, cx);
            canvas.share_clip(clip, cx);
            canvas.share_copies(copies, cx);
            if !cfg!(test) {
                canvas.look_up_links();
            }
            canvas
        });
        cx.subscribe_in(&canvas, window, |this, _, event, window, cx| {
            let OpenBoard { path, by_shortcut } = event;
            let level = this.level().enter(path.clone(), *by_shortcut);
            this.travel(level, window, cx);
        })
        .detach();
        cx.subscribe_in(&canvas, window, |this, _, event, window, cx| {
            let FindCard(path, name) = event;
            let place = Some(Place::Card(name.clone()));
            this.visit_place(path.clone(), place, window, cx);
        })
        .detach();
        cx.subscribe_in(&canvas, window, |this, canvas, event, window, cx| {
            let FollowLink(path) = event;
            this.follow_link(canvas, path.clone(), window, cx);
        })
        .detach();
        cx.subscribe_in(&canvas, window, |this, canvas, event, window, cx| {
            let OpenImage(name) = event;
            this.open_image(canvas, name.clone(), window, cx);
        })
        .detach();
        cx.observe_in(&canvas, window, Self::sync_panel).detach();
        cx.subscribe_in(&canvas, window, |this, canvas, Marked(area), window, cx| {
            this.marked(canvas, *area, window, cx);
        })
        .detach();
        cx.subscribe_in(&canvas, window, |this, canvas, event, window, cx| {
            let OpenSwatch(name) = event;
            this.open_swatch(canvas, name.clone(), window, cx);
        })
        .detach();
        cx.subscribe_in(&canvas, window, |this, canvas, _: &OpenTags, window, cx| {
            let is_shown = matches!(&this.page, Page::Board(page) if page == canvas);
            let is_open = matches!(this.open, Some(Open::Tags { at_badge: true, .. }));
            this.open = None;
            if is_shown && !is_open {
                this.open_tags(true, window, cx);
            }
            cx.notify();
        })
        .detach();
        cx.subscribe(&canvas, |this, _, _: &Commented, cx| this.read_panel(cx))
            .detach();
        cx.subscribe(&canvas, |this, _, event, cx| this.follow(event, cx))
            .detach();
        cx.subscribe_in(&canvas, window, |this, _, _: &Released, window, cx| {
            this.read_copies(cx);
            this.look(PAUSE, window, cx);
        })
        .detach();
        cx.subscribe(&canvas, |this, canvas, Untrashed(problem), cx| {
            let problem = problem.clone();
            if let Some(trash) = &this.trash {
                trash.update(cx, |trash, cx| trash.untrashed(problem, cx));
            } else if let Some(problem) = problem {
                canvas.update(cx, |canvas, cx| canvas.warn(problem, cx));
            }
        })
        .detach();
        cx.subscribe(&canvas, |this, canvas, Importing(is_on), cx| match is_on {
            true => this.show_working(tr!("import-working"), cx),
            false => this.end_export(&canvas.downgrade(), Ok(None), cx),
        })
        .detach();
        cx.subscribe(&canvas, |this, _, TrashedCard(file), cx| {
            this.read_copies(cx);
            this.visited.retain(|folder, _| !folder.starts_with(file));
            if let Some(trash) = &this.trash {
                trash.update(cx, |trash, cx| trash.read(cx));
            }
        })
        .detach();
        canvas
    }

    pub fn remember(&mut self, file: PathBuf, cx: &mut Context<Self>) {
        self.viewed = viewed::read(&file, &self.root);
        self.viewed_file = Some(file);
        self.note_view(cx);
    }

    fn note_view(&mut self, cx: &mut Context<Self>) {
        if let Page::Board(_) = self.page
            && self.viewed.first() != Some(&self.path)
        {
            viewed::add(&mut self.viewed, &self.path);
            self.save_viewed(cx);
        }
    }

    pub fn warn(&self, problem: impl Into<SharedString>, cx: &mut Context<Self>) {
        if let Page::Board(canvas) = &self.page {
            canvas.update(cx, |canvas, cx| canvas.warn(problem, cx));
        }
    }

    fn save_viewed(&self, cx: &Context<Self>) {
        let Some(file) = self.viewed_file.clone() else {
            return;
        };
        let (root, viewed) = (self.root.clone(), self.viewed.clone());
        cx.background_spawn(async move {
            if let Err(error) = viewed::save(&file, &root, &viewed) {
                eprintln!("Could not save the boards viewed: {error}");
            }
        })
        .detach();
    }

    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        self.leave(window, cx);
        self.saver.update(cx, |saver, cx| saver.close(window, cx))
    }

    fn save_now(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.leave(window, cx);
        Saver::save_now(&self.saver, window, cx);
    }

    fn leave(&self, window: &mut Window, cx: &mut Context<Self>) {
        if let Page::Board(canvas) = &self.page {
            canvas.update(cx, |canvas, cx| canvas.leave(window, cx));
        }
    }

    fn finish_editing(&self, window: &mut Window, cx: &mut Context<Self>) {
        if let Page::Board(canvas) = &self.page {
            canvas.update(cx, |canvas, cx| canvas.finish_editing(window, cx));
        }
    }

    fn edit_image(&mut self, name: String, window: &mut Window, cx: &mut Context<Self>) {
        let Page::Board(canvas) = &self.page else {
            return;
        };
        let Some((_, image)) = canvas.read(cx).image(&name) else {
            return;
        };
        let editor = cx.new(|cx| ImageEditor::new(canvas.clone(), name, image.edit, window, cx));
        cx.subscribe_in(
            &editor,
            window,
            |this, _, _: &CloseImageEditor, window, cx| {
                this.image_editor = None;
                match this.viewer.clone() {
                    Some(viewer) => viewer.update(cx, |viewer, cx| viewer.focus(window, cx)),
                    None => this.focus_page(window, cx),
                }
                cx.notify();
            },
        )
        .detach();
        self.image_editor = Some(editor);
        cx.notify();
    }

    fn open_image(
        &mut self,
        canvas: &Entity<Canvas>,
        name: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let viewer = cx.new(|cx| Viewer::new(canvas.clone(), name, window, cx));
        cx.subscribe_in(&viewer, window, |this, _, _: &CloseViewer, window, cx| {
            this.viewer = None;
            this.focus_page(window, cx);
            cx.notify();
        })
        .detach();
        cx.subscribe_in(&viewer, window, |this, _, EditShown(name), window, cx| {
            this.edit_image(name.clone(), window, cx);
        })
        .detach();
        self.viewer = Some(viewer);
        cx.notify();
    }

    fn focus_page(&self, window: &mut Window, cx: &mut Context<Self>) {
        if let Page::Board(canvas) = &self.page {
            canvas.update(cx, |canvas, cx| canvas.focus(window, cx));
        }
    }

    fn render_problem(
        &self,
        problem: SharedString,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let back = self.level().above().map(|above| {
            let name = self.title(&above.path, cx);
            Button::new("go-back")
                .label(tr!("board-back-to", board = name))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.travel(above.clone(), window, cx);
                }))
        });
        div()
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap_4()
            .p_8()
            .bg(cx.theme().muted)
            .text_color(cx.theme().foreground)
            .child(div().max_w(px(560.)).text_center().child(problem))
            .children(back)
    }
}

pub fn describe_left(left: &[Where]) -> Option<SharedString> {
    let (first, others) = left.split_first()?;
    Some(tr!(
        "board-links-left",
        board = locate(first),
        more = others.len()
    ))
}

pub fn is_missing(error: &Error) -> bool {
    matches!(error, Error::Io(error) if error.kind() == ErrorKind::NotFound)
}

impl Render for Boards {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (page, toolbar, draft, sheet) = match &self.page {
            Page::Board(canvas) => {
                let this = cx.weak_entity();
                let on_event = move |event, window: &mut Window, cx: &mut App| {
                    let _ = this.update(cx, |this, cx| this.on_tool(event, window, cx));
                };
                let draft = self.render_draft(canvas, cx);
                let page = canvas.clone().into_any_element();
                let behind = canvas.read(cx).card_tools(cx);
                let written = canvas.read(cx).sheet_tools(cx);
                let is_sheet = written.is_some();
                let cards = written.or_else(|| behind.clone());
                if let Some(cards) = &cards {
                    self.card_tools = cards.clone();
                }
                let fits = match &self.open {
                    Some(Open::Colors(_) | Open::CardMore) => cards.is_some(),
                    Some(Open::Icons(_)) => {
                        let mut cards = cards.iter();
                        cards.any(|cards| cards.board_icon.is_some())
                    }
                    Some(Open::Tags { .. }) => {
                        let mut cards = cards.iter();
                        cards.any(|cards| cards.takes_tags)
                    }
                    Some(Open::Weight) => {
                        let mut cards = cards.iter();
                        cards.any(|cards| cards.line.is_some())
                    }
                    Some(
                        Open::TextStyle
                        | Open::TextLink(_)
                        | Open::TextMore
                        | Open::Insert
                        | Open::PickBoard(_),
                    ) => {
                        let mut cards = cards.iter();
                        cards.any(|cards| cards.text.is_some())
                    }
                    Some(Open::CreateMore) => cards.is_none(),
                    Some(Open::Swatch(name, _)) => canvas.read(cx).swatch(name).is_some(),
                    None => true,
                };
                if !fits {
                    self.open = None;
                }
                let mut open = self.render_menu(window, cx);
                let sheet = is_sheet.then(|| {
                    let bar = Bar {
                        top: sheet::ABOVE_RAIL,
                        cards,
                        last_cards: self.card_tools.clone(),
                        hovered: None,
                        open: open.take(),
                        is_sheet: true,
                    };
                    let tools = toolbar::draw_sheet_tools(bar, on_event.clone(), window, cx);
                    canvas.update(cx, |canvas, cx| {
                        let sheet = canvas.render_sheet(tools, window, cx);
                        sheet.map(IntoElement::into_any_element)
                    })
                });
                let bar = Bar {
                    top: windows::TITLE_BAR + PATH_HEIGHT,
                    cards: behind,
                    last_cards: self.card_tools.clone(),
                    hovered: self.hovered,
                    open,
                    is_sheet: false,
                };
                let toolbar = toolbar::draw(bar, on_event, window, cx);
                (page, Some(toolbar), draft, sheet.flatten())
            }
            Page::Problem(problem) => {
                let page = self.render_problem(problem.clone(), cx);
                self.images
                    .update(cx, |images, cx| images.show(Vec::new(), false, cx));
                (page.into_any_element(), None, None, None)
            }
        };
        let guest = match &self.page {
            Page::Board(canvas) => canvas.update(cx, |canvas, cx| canvas.render_guest(cx)),
            Page::Problem(_) => None,
        };
        let listening = cx.entity();
        let listener = canvas(
            |_, _, _| {},
            move |_, _, window, _| Self::listen_to_mouse(&listening, window),
        );
        div()
            .size_full()
            .relative()
            .overflow_hidden()
            .flex()
            .flex_col()
            .capture_action(cx.listener(|this, _: &Escape, window, cx| {
                let is_text = this.open.as_ref().is_some_and(Open::is_for_text);
                if this.open.take_if(|_| is_text).is_some() {
                    cx.stop_propagation();
                    this.focus_text(window, cx);
                    cx.notify();
                }
            }))
            .capture_key_down(cx.listener(Self::close_menu))
            .child(listener.absolute().size_full())
            .child(div().flex_none().h(windows::TITLE_BAR))
            .child(self.render_path(window, cx))
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .children(toolbar)
                    .child(
                        div()
                            .relative()
                            .flex_1()
                            .min_w_0()
                            .child(page)
                            .children(self.render_export_note(cx))
                            .children(self.trash.clone()),
                    )
                    .children(self.side_panel.as_ref().map(|panel| match panel {
                        SidePanel::Tags(panel) => panel.clone().into_any_element(),
                        SidePanel::Comments(panel) => panel.clone().into_any_element(),
                    })),
            )
            .children(draft)
            .children(guest)
            .children(self.render_swatch_panel(cx))
            .children(self.render_badge_menu(cx))
            .children(self.render_comment(cx))
            .children(sheet)
            .children(self.viewer.clone().filter(|_| self.image_editor.is_none()))
            .children(self.image_editor.clone())
            .child(windows::title_bar(
                &self.root,
                cx.listener(|this, _, window, cx| {
                    if this.close(window, cx) {
                        window.remove_window();
                    }
                }),
                cx,
            ))
    }
}

#[cfg(test)]
mod tests;

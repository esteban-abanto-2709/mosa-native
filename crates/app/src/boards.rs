use std::cell::Cell;
use std::collections::HashMap;
use std::io::ErrorKind;
use std::mem;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use board::search::Place;
use board::{Contents, Error, Settled};
use gpui_kit::base::input::Escape;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::{ActiveTheme, Disableable, Icon, IconName, Selectable, WindowExt};
use gpui_kit::prelude::*;
use gpui_kit::*;
use note::Format;

use self::trail::{Hop, Level};
use self::viewed::Viewed;
use self::watcher::Change;
use crate::canvas::history::Way;
use crate::canvas::{
    Canvas, Clip, Commented, CopyList, Crumb, FindCard, FollowLink, Importing, Marked, OpenBoard,
    OpenImage, OpenSwatch, OpenTags, Released, RenamedBoard, TrashedCard, Untrashed, draw_draft,
    sheet,
};
use crate::images::Images;
use crate::images::editor::{CloseImageEditor, ImageEditor};
use crate::images::viewer::{CloseViewer, EditShown, Viewer};
use crate::panels::PanelEvent;
use crate::panels::comments::CommentPanel;
use crate::panels::search::{SearchEvent, SearchPanel};
use crate::panels::trash::{TrashEvent, TrashPanel};
use crate::project::windows;
use crate::saver::{Saver, moved_path};
use crate::tags::TagList;
use crate::tags::menu::{TagEvent, TagMenu};
use crate::tags::panel::TagPanel;
use crate::theme::palette;
use crate::toolbar::board_picker::{BoardPicker, PickBoard};
use crate::toolbar::colors::{ColorEvent, ColorPanel};
use crate::toolbar::format_bar::{self, TextEdit};
use crate::toolbar::icon_picker::{IconEvent, IconPicker};
use crate::toolbar::{self, Bar, CardTools, Kind, Menu, Tool, ToolEvent};

mod archive;
mod export;
pub mod picture;
mod trail;
mod view_menu;
pub mod viewed;
mod watcher;

const PATH_HEIGHT: Pixels = px(44.);
pub const HOME: &str = "Home";
pub const CRUMB: f64 = 14.0;
pub const DRAG_START: f64 = 3.0;
const PAUSE: Duration = Duration::from_millis(150);
const RETRY: Duration = Duration::from_millis(500);
const READ_AGAIN: Duration = Duration::from_millis(200);
const EXTRA_READS: usize = 5;

enum Page {
    Board(Entity<Canvas>),
    Problem(SharedString),
}

#[derive(Default)]
struct Settling {
    is_checking: bool,
    is_queued: bool,
    again: bool,
    looks: bool,
    has_failed: bool,
}

struct Visit {
    level: Level,
    folder: PathBuf,
    settled: Option<u64>,
}

enum Open {
    Colors(Entity<ColorPanel>),
    Icons(Entity<IconPicker>),
    Tags {
        menu: Entity<TagMenu>,
        at_badge: bool,
    },
    CardMore,
    Weight,
    CreateMore,
    TextStyle,
    TextLink(Entity<InputState>),
    TextMore,
    Insert,
    PickBoard(Entity<BoardPicker>),
    Swatch(String, Entity<ColorPanel>),
}

impl Open {
    fn is_for_text(&self) -> bool {
        matches!(
            self,
            Self::TextStyle
                | Self::TextLink(_)
                | Self::TextMore
                | Self::Insert
                | Self::PickBoard(_)
        )
    }
}

enum SidePanel {
    Tags(Entity<TagPanel>),
    Comments(Entity<CommentPanel>),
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
        let saver = cx.new(|_| Saver::default());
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
            true => this.show_working(export::IMPORTING, cx),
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

    pub fn warn(&self, problem: String, cx: &mut Context<Self>) {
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

    fn follow(&mut self, RenamedBoard { before, after }: &RenamedBoard, cx: &mut Context<Self>) {
        self.track(before, after, cx);
        self.save_viewed(cx);
    }

    fn track(&mut self, before: &Path, after: &Path, cx: &mut Context<Self>) {
        self.visited = mem::take(&mut self.visited)
            .into_iter()
            .map(
                |(folder, canvas)| match moved_path(&folder, before, after) {
                    Some(folder) => {
                        canvas.update(cx, |canvas, _| canvas.folder_moved(&folder));
                        (folder, canvas)
                    }
                    None => (folder, canvas),
                },
            )
            .collect();
        let mut level = self.level();
        let mut here = self.path.clone();
        let paths = self.viewed.iter_mut().chain(level.paths_mut());
        for path in paths.chain([&mut here]) {
            let mut folder = self.root.clone();
            folder.extend(&*path);
            let moved = moved_path(&folder, before, after);
            let inside = moved.as_deref().map(|moved| moved.strip_prefix(&self.root));
            if let Some(Ok(inside)) = inside {
                let names = inside.iter().map(|name| name.to_string_lossy().into());
                *path = names.collect();
            }
        }
        self.way = level.way;
        self.path = here;
    }

    fn follow_moved(
        &mut self,
        moved: &[(Vec<String>, Vec<String>)],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let folder = |path: &[String]| {
            let mut folder = self.root.clone();
            folder.extend(path);
            folder
        };
        let moved: Vec<_> = { moved.iter().enumerate() }
            .map(|(at, (from, to))| {
                let from = folder(from);
                let between = from.with_file_name(format!(".moving-{at}"));
                (from, between, folder(to))
            })
            .collect();
        let leaving = moved.iter().map(|(from, between, _)| (from, between));
        let arriving = moved.iter().map(|(_, between, to)| (between, to));
        for (before, after) in leaving.chain(arriving) {
            for canvas in self.visited.values() {
                canvas.update(cx, |canvas, cx| canvas.board_moved(before, after, cx));
            }
            self.saver.update(cx, |saver, _| saver.moved(before, after));
            self.clip.update(cx, |clip, cx| clip.forget(before, cx));
            self.track(before, after, cx);
        }
        if !moved.is_empty() {
            self.saver
                .update(cx, |saver, cx| saver.try_conflicts_again(window, cx));
            self.save_viewed(cx);
        }
    }

    fn settle(
        &mut self,
        looks: bool,
        after: Duration,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.settling.looks |= looks;
        self.settling.again = true;
        if mem::replace(&mut self.settling.is_checking, true) {
            return;
        }
        cx.spawn_in(window, async move |this, cx| {
            let mut after = after;
            loop {
                cx.background_executor().timer(after).await;
                after = PAUSE;
                let root = this.update(cx, |this, _| {
                    this.settling.again = false;
                    this.root.clone()
                });
                let Ok(root) = root else {
                    return;
                };
                let check = cx.background_spawn(async move { board::is_settled(&root) });
                let is_settled = check.await;
                let goes_on = this.update_in(cx, |this, window, cx| {
                    if !is_settled {
                        this.queue_settle(window, cx);
                    }
                    let waits = this.settling.is_queued && this.saver.read(cx).problem().is_none();
                    if !waits && mem::take(&mut this.settling.looks) {
                        this.look(Duration::ZERO, window, cx);
                    }
                    this.settling.is_checking = this.settling.again;
                    this.settling.again
                });
                if !goes_on.unwrap_or(false) {
                    return;
                }
            }
        })
        .detach();
    }

    fn queue_settle(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if mem::replace(&mut self.settling.is_queued, true) {
            return;
        }
        let (root, this) = (self.root.clone(), cx.weak_entity());
        let work = move || board::settle(&root);
        let done = move |settled: Result<Settled, Error>, window: &mut Window, cx: &mut App| {
            let _ = this.update(cx, |this, cx| {
                this.settling.is_queued = false;
                this.settling.looks = false;
                this.settling.has_failed = settled.is_err();
                match settled {
                    Ok(Settled { moved, left }) => {
                        this.follow_moved(&moved, window, cx);
                        if let Some(problem) = describe_left(&left) {
                            this.warn(problem, cx);
                        }
                        if let Some(trash) = &this.trash {
                            trash.update(cx, |trash, cx| trash.read(cx));
                        }
                    }
                    Err(Error::Changed) => this.settle(true, PAUSE, window, cx),
                    Err(error) => eprintln!("Could not follow the boards: {error}"),
                }
                this.look(Duration::ZERO, window, cx);
                cx.notify();
            });
        };
        self.saver
            .update(cx, |saver, cx| saver.run(work, done, window, cx));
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

    fn level(&self) -> Level {
        Level {
            path: self.path.clone(),
            way: self.way.clone(),
        }
    }

    fn show(&mut self, level: Level, page: Page, window: &mut Window, cx: &mut Context<Self>) {
        let Level { path, way } = level;
        self.leave(window, cx);
        if let Page::Board(old) = &self.page
            && !matches!(&page, Page::Board(new) if new == old)
        {
            old.update(cx, |canvas, _| canvas.silence());
        }
        let is_another = self.path != path;
        if is_another {
            self.wanted.take_if(|(wanted, _)| *wanted != path);
            self.trash = None;
            if let Page::Board(canvas) = &page {
                canvas.update(cx, |canvas, _| canvas.forget());
            }
        }
        if let Page::Board(canvas) = &page {
            canvas.update(cx, |canvas, cx| canvas.catch_up(cx));
        }
        self.path = path;
        self.way = way;
        self.page = page;
        self.open = None;
        self.note_view(cx);
        let had_search = self.search.take().is_some();
        if self.viewer.take().is_some()
            | self.image_editor.take().is_some()
            | had_search
            | is_another
        {
            self.focus_page(window, cx);
        }
        cx.notify();
    }

    fn follow_link(
        &mut self,
        canvas: &Entity<Canvas>,
        path: Vec<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut folder = self.root.clone();
        folder.extend(&path);
        let canvas = canvas.downgrade();
        let exists = cx.background_spawn(async move { folder.is_dir() });
        cx.spawn_in(window, async move |this, cx| {
            if exists.await {
                let _ = this.update_in(cx, |this, window, cx| this.go(path, window, cx));
            } else {
                let _ = canvas.update(cx, |canvas, cx| {
                    canvas.warn("This board no longer exists.".into(), cx);
                });
            }
        })
        .detach();
    }

    pub fn start_at(
        &mut self,
        path: Vec<String>,
        contents: Result<Contents, Error>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let way = Vec::new();
        let visit = self.visit(Level { path, way }, cx);
        self.arrive(visit, contents, window, cx);
    }

    pub fn go(&mut self, path: Vec<String>, window: &mut Window, cx: &mut Context<Self>) {
        let way = if path == self.path {
            self.way.clone()
        } else {
            Vec::new()
        };
        self.travel(Level { path, way }, window, cx);
    }

    fn travel(&mut self, level: Level, window: &mut Window, cx: &mut Context<Self>) {
        let mut folder = self.root.clone();
        folder.extend(&level.path);
        if let Some(canvas) = self.visited.get(&folder) {
            let page = Page::Board(canvas.clone());
            self.show(level.clone(), page, window, cx);
        }
        let reading = read_patiently(self.root.clone(), level.path.clone(), cx);
        let visit = self.visit(level, cx);
        self.reading = Some(cx.spawn_in(window, async move |this, cx| {
            let contents = reading.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.arrive(visit, contents, window, cx)
            });
        }));
    }

    fn visit(&self, level: Level, cx: &App) -> Visit {
        let mut folder = self.root.clone();
        folder.extend(&level.path);
        Visit {
            settled: self.saver.read(cx).settled(&folder),
            folder,
            level,
        }
    }

    fn shows_other_boards(&self, cx: &App) -> bool {
        matches!(&self.page, Page::Board(canvas) if canvas.read(cx).shows_other_boards())
    }

    fn read_copies(&self, cx: &mut Context<Self>) {
        self.copies.update(cx, |copies, cx| copies.read(cx));
    }

    pub fn watch(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (sender, changes) = async_channel::unbounded();
        let root = self.root.clone();
        let starting = cx.background_spawn(async move { watcher::start(root, sender) });
        self.watching = Some(cx.spawn_in(window, async move |this, cx| {
            let started = starting.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.unwatched = started.as_ref().err().map(|error| {
                    format!("Changes made by other programs won't show up: {error}").into()
                });
                this.settle(true, Duration::ZERO, window, cx);
                this.tags.update(cx, |tags, cx| tags.read(cx));
                this.read_copies(cx);
            });
            while let Ok(change) = changes.recv().await {
                let _ = this.update_in(cx, |this, window, cx| {
                    this.tags.update(cx, |tags, cx| tags.read(cx));
                    this.read_copies(cx);
                    if let Some(search) = &this.search {
                        search.update(cx, |search, cx| search.read(cx));
                    }
                    this.read_panel(cx);
                    if change == Change::Root {
                        this.watch(window, cx);
                    } else {
                        let looks = this.shows_other_boards(cx)
                            || change.concerns(&this.visit(this.level(), cx).folder);
                        this.settle(looks, PAUSE, window, cx);
                    }
                });
            }
        }));
    }

    fn look(&mut self, after: Duration, window: &mut Window, cx: &mut Context<Self>) {
        self.look_after = Some(self.look_after.map_or(after, |wait| wait.min(after)));
        if mem::replace(&mut self.is_looking, true) {
            return;
        }
        cx.spawn_in(window, async move |this, cx| {
            while let Ok(Some(wait)) = this.read_with(cx, |this, _| this.look_after) {
                cx.background_executor().timer(wait).await;
                let Ok((visit, reading)) = this.update(cx, |this, cx| {
                    this.look_after = None;
                    let visit = this.visit(this.level(), cx);
                    let reading = read_patiently(this.root.clone(), this.path.clone(), cx);
                    (visit, reading)
                }) else {
                    return;
                };
                let contents = reading.await;
                let mut may_have_moved = false;
                if contents.as_ref().is_err_and(is_missing)
                    && let Ok(root) = this.read_with(cx, |this, _| this.root.clone())
                {
                    let check = cx.background_spawn(async move { board::is_settled(&root) });
                    may_have_moved = !check.await;
                }
                let _ = this.update_in(cx, |this, window, cx| {
                    if may_have_moved && !this.settling.has_failed {
                        this.queue_settle(window, cx);
                    } else if this.path == visit.level.path {
                        this.arrive(visit, contents, window, cx);
                    }
                    this.is_looking = this.look_after.is_some();
                });
            }
        })
        .detach();
    }

    fn arrive(
        &mut self,
        visit: Visit,
        contents: Result<Contents, Error>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Visit {
            level,
            folder,
            settled,
        } = visit;
        let visited = self.visited.get(&folder).cloned();
        let mut is_fresh = true;
        let (canvas, trouble) = match (contents, visited) {
            (Err(error), None) => {
                if !is_missing(&error) {
                    self.look(RETRY, window, cx);
                }
                let problem = describe(&folder, &error);
                return self.show(level, Page::Problem(problem), window, cx);
            }
            (Err(error), Some(_)) if is_missing(&error) => {
                let problem = describe(&folder, &error);
                return self.show(level, Page::Problem(problem), window, cx);
            }
            (Ok(contents), None) => {
                let root = self.root.clone();
                let shared = (
                    &self.saver,
                    &self.images,
                    &self.tags,
                    &self.clip,
                    &self.copies,
                );
                let canvas = Self::canvas(root, folder.clone(), contents, shared, window, cx);
                self.visited.insert(folder, canvas.clone());
                self.look(PAUSE, window, cx);
                (canvas, self.unwatched.clone())
            }
            (Ok(contents), Some(canvas)) => {
                if settled.is_some() && self.saver.read(cx).settled(&folder) == settled {
                    canvas.update(cx, |canvas, cx| canvas.refresh(contents, cx));
                } else {
                    is_fresh = false;
                    self.look(RETRY, window, cx);
                }
                (canvas, self.unwatched.clone())
            }
            (Err(error), Some(canvas)) => {
                is_fresh = false;
                self.look(RETRY, window, cx);
                let trouble = format!("This is the last version that could be read. {error}");
                (canvas, Some(trouble.into()))
            }
        };
        canvas.update(cx, |canvas, cx| canvas.set_trouble(trouble, cx));
        let is_shown = matches!(&self.page, Page::Board(page) if *page == canvas);
        if !is_shown || self.path != level.path {
            self.show(level, Page::Board(canvas), window, cx);
        }
        self.reveal(is_fresh, window, cx);
    }

    fn on_tool(&mut self, event: ToolEvent, window: &mut Window, cx: &mut Context<Self>) {
        let is_hover = matches!(event, ToolEvent::Hover(..));
        let was_open = if is_hover { None } else { self.open.take() };
        let was_commenting = !is_hover && self.stop_commenting(window, cx);
        match event {
            ToolEvent::Color => match was_open {
                Some(Open::Colors(_)) => self.focus_page(window, cx),
                _ => self.open_colors(window, cx),
            },
            ToolEvent::Icon => match was_open {
                Some(Open::Icons(_)) => self.focus_page(window, cx),
                _ => self.open_icons(window, cx),
            },
            ToolEvent::Tags => match was_open {
                Some(Open::Tags { .. }) => self.focus_page(window, cx),
                _ => self.open_tags(false, window, cx),
            },
            ToolEvent::Comment => {
                if let Page::Board(canvas) = &self.page
                    && !was_commenting
                {
                    canvas.update(cx, |canvas, cx| canvas.write_comment(window, cx));
                }
            }
            ToolEvent::CreateMore => {
                let was_open = matches!(was_open, Some(Open::CreateMore));
                self.finish_editing(window, cx);
                self.open = (!was_open).then_some(Open::CreateMore);
            }
            ToolEvent::CardMore => {
                let was_open = matches!(was_open, Some(Open::CardMore));
                self.finish_editing(window, cx);
                self.focus_page(window, cx);
                self.open = (!was_open).then_some(Open::CardMore);
            }
            ToolEvent::Weight => {
                let was_open = matches!(was_open, Some(Open::Weight));
                self.finish_editing(window, cx);
                self.focus_page(window, cx);
                self.open = (!was_open).then_some(Open::Weight);
            }
            ToolEvent::TextStyle => {
                let was_open = matches!(was_open, Some(Open::TextStyle));
                self.open = (!was_open).then_some(Open::TextStyle);
                self.focus_text(window, cx);
            }
            ToolEvent::Insert => {
                let was_open = matches!(was_open, Some(Open::Insert | Open::PickBoard(_)));
                self.open = (!was_open).then_some(Open::Insert);
                self.focus_text(window, cx);
            }
            ToolEvent::PickBoard => self.pick_board(window, cx),
            ToolEvent::TextLink => match was_open {
                Some(Open::TextLink(..)) => self.focus_text(window, cx),
                _ => self.open_link(window, cx),
            },
            ToolEvent::TextMore => {
                let was_open = matches!(was_open, Some(Open::TextMore));
                self.open = (!was_open).then_some(Open::TextMore);
                self.focus_text(window, cx);
            }
            ToolEvent::Text(edit) => {
                let is_color = matches!(
                    edit,
                    TextEdit::Color(_) | TextEdit::Format(Format::Highlight(_))
                );
                self.open = was_open.filter(|_| is_color);
                if let Page::Board(canvas) = &self.page {
                    canvas.update(cx, |canvas, cx| canvas.edit_text(edit, window, cx));
                }
                self.focus_text(window, cx);
            }
            ToolEvent::Line(edit) => {
                if let Page::Board(canvas) = &self.page {
                    canvas.update(cx, |canvas, cx| canvas.edit_line(edit, window, cx));
                }
            }
            ToolEvent::BringToFront | ToolEvent::SendToBack => {
                let to_front = matches!(event, ToolEvent::BringToFront);
                if let Page::Board(canvas) = &self.page {
                    canvas.update(cx, |canvas, cx| canvas.restack(to_front, window, cx));
                }
            }
            ToolEvent::Lock => {
                if let Page::Board(canvas) = &self.page {
                    canvas.update(cx, |canvas, cx| canvas.toggle_lock(window, cx));
                }
            }
            ToolEvent::Loop => {
                if let Page::Board(canvas) = &self.page {
                    canvas.update(cx, |canvas, cx| canvas.toggle_loop(window, cx));
                }
            }
            ToolEvent::Act(action) => {
                if let Page::Board(canvas) = &self.page {
                    canvas.update(cx, |canvas, cx| canvas.act(action, window, cx));
                }
            }
            ToolEvent::Hover(kind, true) => self.hovered = Some(kind),
            ToolEvent::Hover(kind, false) if self.hovered == Some(kind) => self.hovered = None,
            ToolEvent::Hover(..) => {}
            ToolEvent::Press(kind, at) => {
                self.leave(window, cx);
                self.trash = None;
                self.tool = Some(Tool {
                    kind,
                    pressed_at: at,
                    cursor: at,
                    is_dragged: false,
                });
            }
            ToolEvent::Create(kind) => {
                self.trash = None;
                self.create(kind, None, window, cx);
            }
            ToolEvent::Upload => self.choose_files(window, cx),
            ToolEvent::EditImage => {
                self.finish_editing(window, cx);
                if let Page::Board(canvas) = &self.page
                    && let Some(name) = canvas.read(cx).selected_image(cx)
                {
                    self.edit_image(name, window, cx);
                }
            }
            ToolEvent::Caption => {
                if let Page::Board(canvas) = &self.page {
                    canvas.update(cx, |canvas, cx| canvas.write_caption(window, cx));
                }
            }
            ToolEvent::Back => {
                self.leave(window, cx);
                self.focus_page(window, cx);
            }
            ToolEvent::Trash => self.toggle_trash(window, cx),
        }
        cx.notify();
    }

    fn finish_editing(&self, window: &mut Window, cx: &mut Context<Self>) {
        if let Page::Board(canvas) = &self.page {
            canvas.update(cx, |canvas, cx| canvas.finish_editing(window, cx));
        }
    }

    fn stop_commenting(&self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Page::Board(canvas) = &self.page else {
            return false;
        };
        canvas.update(cx, |canvas, cx| canvas.stop_commenting(window, cx))
    }

    fn comment_field(&self, cx: &mut App) -> Option<AnyElement> {
        let Page::Board(canvas) = &self.page else {
            return None;
        };
        canvas.update(cx, |canvas, cx| {
            let field = canvas.render_comment_field(cx)?;
            Some(field.into_any_element())
        })
    }

    fn pick_board(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let picker = cx.new(|cx| BoardPicker::new(self.root.clone(), window, cx));
        cx.subscribe_in(&picker, window, |this, _, PickBoard(path), window, cx| {
            if let Page::Board(canvas) = &this.page {
                canvas.update(cx, |canvas, cx| canvas.link_board(path, window, cx));
            }
            this.open = None;
            this.focus_text(window, cx);
            cx.notify();
        })
        .detach();
        self.open = Some(Open::PickBoard(picker));
    }

    fn open_link(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let link = self.card_tools.text.as_ref();
        let link = link.and_then(|text| text.link.clone()).unwrap_or_default();
        let field = cx.new(|cx| {
            let mut field = InputState::new(window, cx).placeholder("https://");
            field.set_value(link, window, cx);
            field.focus(window, cx);
            field
        });
        cx.subscribe_in(&field, window, |this, field, event, window, cx| {
            if let InputEvent::PressEnter { .. } = event {
                let typed = field.read(cx).value();
                if let Page::Board(canvas) = &this.page {
                    canvas.update(cx, |canvas, cx| canvas.link_text(&typed, window, cx));
                }
                this.open = None;
                this.focus_text(window, cx);
                cx.notify();
            }
        })
        .detach();
        self.open = Some(Open::TextLink(field));
    }

    fn focus_text(&self, window: &mut Window, cx: &mut Context<Self>) {
        if let Page::Board(canvas) = &self.page {
            canvas.update(cx, |canvas, cx| canvas.focus_text(window, cx));
        }
    }

    fn render_comment(&self, cx: &mut App) -> Option<Deferred> {
        let Page::Board(canvas) = &self.page else {
            return None;
        };
        canvas.update(cx, |canvas, cx| canvas.render_over_bubble(cx))
    }

    fn open_colors(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.finish_editing(window, cx);
        let Page::Board(canvas) = &self.page else {
            return;
        };
        let canvas = canvas.clone();
        let Some(tools) = canvas.read(cx).card_tools(cx) else {
            return;
        };
        let panel = cx.new(|cx| ColorPanel::new(tools.color, true, window, cx));
        cx.subscribe_in(&panel, window, move |this, _, event, window, cx| {
            match event {
                ColorEvent::Pick(color) => {
                    canvas.update(cx, |canvas, cx| canvas.recolor(*color, window, cx));
                }
                ColorEvent::Close => {
                    this.open = None;
                    this.focus_page(window, cx);
                }
            }
            cx.notify();
        })
        .detach();
        self.open = Some(Open::Colors(panel));
    }

    fn open_icons(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.finish_editing(window, cx);
        let Page::Board(canvas) = &self.page else {
            return;
        };
        let canvas = canvas.clone();
        let Some(choice) = canvas.read(cx).board_choice() else {
            return;
        };
        let picker = cx.new(|cx| IconPicker::new(choice, window, cx));
        cx.subscribe_in(&picker, window, move |this, _, event, window, cx| {
            match event {
                IconEvent::Pick(icon) => {
                    canvas.update(cx, |canvas, cx| canvas.change_icon(icon, window, cx));
                }
                IconEvent::Upload => this.choose_cover(window, cx),
                IconEvent::RemoveCover => {
                    canvas.update(cx, |canvas, cx| canvas.remove_cover(window, cx));
                }
                IconEvent::Close => {
                    this.open = None;
                    this.focus_page(window, cx);
                }
            }
            cx.notify();
        })
        .detach();
        self.open = Some(Open::Icons(picker));
    }

    fn open_tags(&mut self, at_badge: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.finish_editing(window, cx);
        let Page::Board(canvas) = &self.page else {
            return;
        };
        let (canvas, tags) = (canvas.clone(), self.tags.clone());
        let chosen = canvas.read(cx).chosen_tags();
        let menu = cx.new(|cx| TagMenu::new(chosen, tags, window, cx));
        cx.subscribe_in(&menu, window, move |this, _, event, window, cx| {
            match event {
                TagEvent::Add(name) => {
                    canvas.update(cx, |canvas, cx| canvas.add_tag(name, window, cx));
                }
                TagEvent::TakeOff(name) => {
                    canvas.update(cx, |canvas, cx| canvas.take_tag_off(name, window, cx));
                }
                TagEvent::Edit(change) => {
                    let change = change.clone();
                    canvas.update(cx, |canvas, cx| canvas.edit_tag(change, None, window, cx));
                }
                TagEvent::Browse(name) => {
                    this.open = None;
                    this.browse_tags(Some(name.clone()), window, cx);
                }
                TagEvent::Close => {
                    this.open = None;
                    this.focus_page(window, cx);
                }
            }
            cx.notify();
        })
        .detach();
        self.open = Some(Open::Tags { menu, at_badge });
    }

    fn render_badge_menu(&self, cx: &Context<Self>) -> Option<impl IntoElement + use<>> {
        let (Some(Open::Tags { menu, at_badge }), Page::Board(canvas)) = (&self.open, &self.page)
        else {
            return None;
        };
        let badge = canvas.read(cx).chosen_badge();
        let badge = badge.filter(|_| *at_badge)?;
        let popover = toolbar::popover(false, cx)
            .on_mouse_down_out(cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                if !badge.contains(&event.position) {
                    this.open = None;
                    cx.notify();
                }
            }))
            .child(menu.clone());
        let popover = anchored()
            .position(badge.bottom_left() + point(px(0.), px(8.)))
            .snap_to_window_with_margin(px(8.))
            .child(popover);
        Some(deferred(popover))
    }

    fn sync_panel(&mut self, canvas: Entity<Canvas>, window: &mut Window, cx: &mut Context<Self>) {
        if !matches!(&self.page, Page::Board(page) if *page == canvas) {
            return;
        }
        let (panel, color) = match &self.open {
            Some(Open::Icons(picker)) => {
                if let Some(choice) = canvas.read(cx).board_choice() {
                    picker.update(cx, |picker, cx| picker.show(choice, cx));
                }
                return;
            }
            Some(Open::Tags { menu, .. }) => {
                let chosen = canvas.read(cx).chosen_tags();
                menu.update(cx, |menu, cx| menu.show(chosen, cx));
                return;
            }
            Some(Open::Colors(panel)) => {
                let tools = canvas.read(cx).card_tools(cx);
                (panel, tools.map(|tools| tools.color))
            }
            Some(Open::Swatch(name, panel)) => {
                let swatch = canvas.read(cx).swatch(name);
                (panel, swatch.map(|(color, _)| color))
            }
            _ => return,
        };
        if let Some(color) = color {
            panel.update(cx, |panel, cx| panel.show(color, window, cx));
        }
    }

    fn open_swatch(
        &mut self,
        canvas: &Entity<Canvas>,
        name: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let is_shown = matches!(&self.page, Page::Board(page) if page == canvas);
        let Some((color, _)) = canvas.read(cx).swatch(&name).filter(|_| is_shown) else {
            return;
        };
        let panel = cx.new(|cx| ColorPanel::new(color, false, window, cx));
        let (canvas, dyed) = (canvas.clone(), name.clone());
        cx.subscribe_in(&panel, window, move |this, _, event, window, cx| {
            match event {
                ColorEvent::Pick(Some(color)) => {
                    canvas.update(cx, |canvas, cx| {
                        canvas.dye_swatch(&dyed, *color, window, cx)
                    });
                }
                ColorEvent::Pick(None) => {}
                ColorEvent::Close => {
                    this.open = None;
                    this.focus_page(window, cx);
                }
            }
            cx.notify();
        })
        .detach();
        self.open = Some(Open::Swatch(name, panel));
        cx.notify();
    }

    fn render_swatch_panel(&self, cx: &Context<Self>) -> Option<impl IntoElement + use<>> {
        let (Some(Open::Swatch(name, panel)), Page::Board(canvas)) = (&self.open, &self.page)
        else {
            return None;
        };
        let (_, corner) = canvas.read(cx).swatch(name)?;
        let popover = toolbar::popover(false, cx)
            .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                this.open = None;
                cx.notify();
            }))
            .child(panel.clone());
        let popover = anchored()
            .position(corner + point(px(12.), px(0.)))
            .snap_to_window_with_margin(px(8.))
            .child(popover);
        Some(deferred(popover))
    }

    fn close_menu(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if event.keystroke.key != "escape" {
            return;
        }
        if let Page::Board(canvas) = &self.page
            && canvas.update(cx, |canvas, cx| canvas.drop_guest(cx))
        {
            cx.stop_propagation();
        } else if self.open.take().is_some() {
            cx.stop_propagation();
            self.focus_page(window, cx);
            cx.notify();
        }
    }

    fn render_menu(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<(Menu, AnyElement)> {
        let this = cx.weak_entity();
        let on_event = move |event, window: &mut Window, cx: &mut App| {
            let _ = this.update(cx, |this, cx| this.on_tool(event, window, cx));
        };
        let is_commenting = matches!(&self.page, Page::Board(canvas)
            if canvas.read(cx).is_commenting_from_the_bar());
        let (menu, content) = if is_commenting {
            (Menu::Comment, self.comment_field(cx)?)
        } else {
            match self.open.as_ref()? {
                Open::Swatch(..) | Open::Tags { at_badge: true, .. } => return None,
                Open::Tags { menu, .. } => (Menu::Tags, menu.clone().into_any_element()),
                Open::CreateMore => {
                    let menu = toolbar::create_menu(self.hovered, on_event, window, cx);
                    (Menu::CreateMore, menu)
                }
                Open::Colors(panel) => (Menu::Color, panel.clone().into_any_element()),
                Open::Icons(picker) => (Menu::Icon, picker.clone().into_any_element()),
                Open::Weight => {
                    let weight = self.card_tools.line?.weight;
                    let menu = toolbar::weight_menu(weight, on_event, cx);
                    (Menu::Weight, menu.into_any_element())
                }
                Open::TextStyle => {
                    let menu = format_bar::style_menu(self.card_tools.text.as_ref()?, on_event, cx);
                    (Menu::TextStyle, menu.into_any_element())
                }
                Open::Insert => {
                    let tools = self.card_tools.text.as_ref()?;
                    let menu = format_bar::insert_menu(tools, on_event, cx);
                    (Menu::Insert, menu.into_any_element())
                }
                Open::PickBoard(picker) => (Menu::Insert, picker.clone().into_any_element()),
                Open::TextLink(field) => {
                    let form = format_bar::link_form(field, cx);
                    (Menu::TextLink, form.into_any_element())
                }
                Open::TextMore => {
                    let menu = format_bar::more_menu(self.card_tools.text.as_ref()?, on_event, cx);
                    (Menu::TextMore, menu.into_any_element())
                }
                Open::CardMore => {
                    let menu = toolbar::card_menu(&self.card_tools, on_event, cx)?;
                    (Menu::CardMore, menu.into_any_element())
                }
            }
        };
        let has_sheet = matches!(&self.page, Page::Board(canvas) if canvas.read(cx).has_sheet());
        let rail = if has_sheet {
            sheet::rail_edges(window)
        } else {
            px(0.)..toolbar::WIDTH
        };
        Some((
            menu,
            div()
                .absolute()
                .left(toolbar::WIDTH - px(5.))
                .top_0()
                .on_mouse_down_out(
                    cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                        if !rail.contains(&event.position.x) {
                            this.open = None;
                            this.stop_commenting(window, cx);
                            cx.notify();
                        }
                    }),
                )
                .child(toolbar::popover(true, cx).child(content))
                .into_any_element(),
        ))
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

    fn choose_files(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.pick_files("Upload", Canvas::add_files, window, cx);
    }

    fn choose_zip(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.pick_files("Import", Canvas::import_zips, window, cx);
    }

    fn pick_files(
        &mut self,
        prompt: &'static str,
        add: fn(&mut Canvas, Vec<PathBuf>, Point<Pixels>, &mut Window, &mut Context<Canvas>),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.leave(window, cx);
        self.trash = None;
        let Page::Board(canvas) = &self.page else {
            return;
        };
        let canvas = canvas.downgrade();
        let answer = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some(prompt.into()),
        });
        cx.spawn_in(window, async move |_, cx| {
            let answer = answer.await;
            let _ = canvas.update_in(cx, |canvas, window, cx| match answer {
                Ok(Ok(Some(files))) => add(canvas, files, canvas.center(), window, cx),
                Ok(Err(error)) => canvas.warn(format!("Could not choose a file: {error}"), cx),
                _ => {}
            });
        })
        .detach();
    }

    fn choose_cover(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Page::Board(canvas) = &self.page else {
            return;
        };
        let names = canvas.read(cx).selected_boards();
        let canvas = canvas.downgrade();
        let answer = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Upload".into()),
        });
        cx.spawn_in(window, async move |_, cx| {
            let answer = answer.await;
            let _ = canvas.update_in(cx, |canvas, window, cx| match answer {
                Ok(Ok(Some(mut files))) => {
                    if let Some(file) = files.pop() {
                        canvas.choose_cover(names, file, window, cx);
                    }
                }
                Ok(Err(error)) => canvas.warn(format!("Could not choose an image: {error}"), cx),
                _ => {}
            });
        })
        .detach();
    }

    fn toggle_trash(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.leave(window, cx);
        if self.trash.take().is_some() {
            self.focus_page(window, cx);
            return;
        }
        let (root, saver) = (self.root.clone(), self.saver.clone());
        let trash = cx.new(|cx| TrashPanel::new(root, saver, window, cx));
        cx.subscribe_in(&trash, window, |this, _, event, window, cx| match event {
            TrashEvent::Close => {
                this.trash = None;
                this.focus_page(window, cx);
                cx.notify();
            }
            TrashEvent::Restored => this.go(this.path.clone(), window, cx),
            TrashEvent::Press(card, at) => {
                if let Page::Board(canvas) = &this.page {
                    canvas.update(cx, |canvas, cx| canvas.press_guest(card, *at, cx));
                }
            }
        })
        .detach();
        self.trash = Some(trash);
    }

    fn open_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(search) = &self.search {
            search.update(cx, |search, cx| search.focus(window, cx));
            return;
        }
        if self.image_editor.is_some() {
            return;
        }
        self.finish_editing(window, cx);
        self.open = None;
        self.trash = None;
        self.viewer = None;
        let (root, viewed) = (self.root.clone(), self.viewed.clone());
        let tags = self.tags.clone();
        let search = cx.new(|cx| SearchPanel::new(root, viewed, tags, window, cx));
        cx.subscribe_in(&search, window, |this, _, event, window, cx| match event {
            SearchEvent::Pick(path, place) => {
                this.visit_place(path.clone(), place.clone(), window, cx);
            }
            SearchEvent::Close => this.close_search(window, cx),
        })
        .detach();
        self.search = Some(search);
        cx.notify();
    }

    fn visit_place(
        &mut self,
        path: Vec<String>,
        place: Option<Place>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.wanted = place.map(|place| (path.clone(), place));
        self.go(path, window, cx);
        self.reveal(false, window, cx);
    }

    fn read_panel(&self, cx: &mut App) {
        match &self.side_panel {
            Some(SidePanel::Tags(panel)) => panel.update(cx, |panel, cx| panel.read(cx)),
            Some(SidePanel::Comments(panel)) => panel.update(cx, |panel, cx| panel.read(cx)),
            None => {}
        }
    }

    fn on_panel<T>(
        &mut self,
        _: &Entity<T>,
        event: &PanelEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            PanelEvent::Pick(path, place) => {
                self.visit_place(path.clone(), place.clone(), window, cx);
                self.focus_page(window, cx);
            }
            PanelEvent::Close => self.close_panel(window, cx),
        }
    }

    fn browse_tags(&mut self, tag: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(SidePanel::Tags(panel)) = &self.side_panel {
            panel.update(cx, |panel, cx| panel.show(tag, cx));
            return;
        }
        let (root, tags) = (self.root.clone(), self.tags.clone());
        let panel = cx.new(|cx| TagPanel::new(root, tags, tag, cx));
        cx.subscribe_in(&panel, window, Self::on_panel).detach();
        self.side_panel = Some(SidePanel::Tags(panel));
        cx.notify();
    }

    fn browse_comments(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (root, tags) = (self.root.clone(), self.tags.clone());
        let panel = cx.new(|cx| CommentPanel::new(root, tags, window, cx));
        cx.subscribe_in(&panel, window, Self::on_panel).detach();
        self.side_panel = Some(SidePanel::Comments(panel));
        cx.notify();
    }

    fn close_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.side_panel = None;
        self.focus_page(window, cx);
        cx.notify();
    }

    fn render_tags_button(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let is_open = matches!(self.side_panel, Some(SidePanel::Tags(_)));
        Button::new("browse-tags")
            .ghost()
            .size(px(28.))
            .selected(is_open)
            .icon(Icon::default().path("icons/tag.svg").size_4())
            .accessibility_label("Tags")
            .tooltip("Tags")
            .on_click(cx.listener(move |this, _, window, cx| {
                if is_open {
                    this.close_panel(window, cx);
                } else {
                    this.browse_tags(None, window, cx);
                }
            }))
    }

    fn render_comments_button(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let is_open = matches!(self.side_panel, Some(SidePanel::Comments(_)));
        Button::new("browse-comments")
            .ghost()
            .size(px(28.))
            .selected(is_open)
            .icon(Icon::default().path("icons/message-square.svg").size_4())
            .accessibility_label("Comments")
            .tooltip("Comments")
            .on_click(cx.listener(move |this, _, window, cx| {
                if is_open {
                    this.close_panel(window, cx);
                } else {
                    this.browse_comments(window, cx);
                }
            }))
    }

    fn reveal(&mut self, is_fresh: bool, window: &mut Window, cx: &mut Context<Self>) {
        let (Some((path, place)), Page::Board(canvas)) = (&self.wanted, &self.page) else {
            return;
        };
        if *path != self.path {
            return;
        }
        let is_done = canvas.update(cx, |canvas, cx| {
            let is_found = canvas.reveal(place, window, cx);
            if is_fresh && !is_found {
                canvas.warn("It is no longer on this board.".into(), cx);
            }
            is_fresh || is_found
        });
        if is_done {
            self.wanted = None;
        }
    }

    fn close_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.search = None;
        self.focus_page(window, cx);
        cx.notify();
    }

    fn render_search(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let (is_open, place) = (self.search.is_some(), self.search_button.clone());
        let button = Button::new("search")
            .ghost()
            .size(px(28.))
            .selected(is_open)
            .icon(Icon::new(IconName::Search).size_4())
            .accessibility_label("Search")
            .tooltip("Search (Ctrl+K)")
            .on_click(cx.listener(|this, _, window, cx| {
                if this.search.is_some() {
                    this.close_search(window, cx);
                } else {
                    this.open_search(window, cx);
                }
            }));
        let panel = self.search.clone().map(|search| {
            let panel = div()
                .absolute()
                .top(px(32.))
                .right_0()
                .on_mouse_down_out(cx.listener(|this, event: &MouseDownEvent, window, cx| {
                    if !this.search_button.get().contains(&event.position) {
                        this.close_search(window, cx);
                    }
                }))
                .child(search);
            deferred(panel).with_priority(1)
        });
        div()
            .id("search-box")
            .relative()
            .child(button)
            .child(
                canvas(move |bounds, _, _| place.set(bounds), |_, _, _, _| {})
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full(),
            )
            .children(panel)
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

    fn create(
        &mut self,
        kind: Kind,
        at: Option<Point<Pixels>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Page::Board(canvas) = &self.page {
            canvas.update(cx, |canvas, cx| {
                let at = at.unwrap_or_else(|| canvas.center());
                canvas.create(kind, at, window, cx);
            });
        }
    }

    fn drag_tool(&mut self, at: Point<Pixels>, cx: &mut Context<Self>) {
        if let Some(tool) = &mut self.tool {
            tool.cursor = at;
            tool.is_dragged |= (at - tool.pressed_at).magnitude() > DRAG_START;
            cx.notify();
        }
    }

    fn drop_tool(&mut self, at: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        self.drag_tool(at, cx);
        if let Some(tool) = self.tool.take() {
            let at = tool.is_dragged.then_some(at);
            self.create(tool.kind, at, window, cx);
        }
    }

    fn land_guest(&mut self, at: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let Page::Board(canvas) = &self.page else {
            return;
        };
        let trash = self.trash.clone();
        canvas.update(cx, |canvas, cx| {
            if trash.as_ref().is_none_or(|trash| trash.read(cx).covers(at)) {
                canvas.drop_guest(cx);
            } else if let Some(id) = canvas.land_guest(at, window, cx)
                && let Some(trash) = trash
            {
                trash.update(cx, |trash, _| trash.hide(&id));
            }
        });
    }

    fn listen_to_mouse(this: &Entity<Self>, window: &mut Window) {
        let entity = this.clone();
        window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
            if phase == DispatchPhase::Capture {
                entity.update(cx, |this, cx| {
                    if let Page::Board(canvas) = &this.page
                        && canvas.read(cx).has_guest()
                    {
                        canvas.update(cx, |canvas, cx| match event.dragging() {
                            true => canvas.drag_guest(event.position, cx),
                            false => {
                                canvas.drop_guest(cx);
                            }
                        });
                    }
                    if event.dragging() {
                        this.drag_tool(event.position, cx);
                    } else if this.tool.take().is_some() {
                        cx.notify();
                    }
                });
            }
        });
        let entity = this.clone();
        window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
            if phase == DispatchPhase::Capture && event.button == MouseButton::Left {
                entity.update(cx, |this, cx| {
                    this.drop_tool(event.position, window, cx);
                    this.land_guest(event.position, window, cx);
                });
            }
        });
    }

    fn render_draft(&self, canvas: &Entity<Canvas>, cx: &App) -> Option<impl IntoElement + use<>> {
        let tool = self.tool.as_ref().filter(|tool| tool.is_dragged)?;
        let draft = draw_draft(tool.kind, canvas.read(cx).zoom(), cx);
        let place = div().absolute().left(tool.cursor.x).top(tool.cursor.y);
        Some(place.child(draft))
    }

    fn render_travel(&self, cx: &App) -> Option<impl IntoElement + use<>> {
        let Page::Board(canvas) = &self.page else {
            return None;
        };
        let button =
            |way, id: &'static str, label: &'static str, keys: &str, icon: &'static str| {
                let page = canvas.clone();
                Button::new(id)
                    .ghost()
                    .size(px(28.))
                    .icon(Icon::default().path(icon).size_4())
                    .accessibility_label(label)
                    .tooltip(format!("{label} ({keys})"))
                    .disabled(!canvas.read(cx).can_travel(way))
                    .on_click(move |_, window, cx| {
                        page.update(cx, |canvas, cx| canvas.click_travel(way, window, cx));
                    })
            };
        let undo = button(Way::Undo, "undo", "Undo", "Ctrl+Z", "icons/undo-2.svg");
        let redo = button(
            Way::Redo,
            "redo",
            "Redo",
            "Ctrl+Shift+Z",
            "icons/redo-2.svg",
        );
        let buttons = div().flex().flex_none().items_center().gap_1();
        Some(buttons.child(undo).child(redo))
    }

    fn crumbs(&self, scale: f64, cx: &App) -> Vec<Option<Crumb>> {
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

    fn title(&self, path: &[String], cx: &App) -> String {
        let Some((name, above)) = path.split_last() else {
            return HOME.into();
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

    fn render_path(&self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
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
            .accessibility_label("Open another project")
            .tooltip("Open another project (Ctrl+O)")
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

    fn render_problem(
        &self,
        problem: SharedString,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let back = self.level().above().map(|above| {
            let name = self.title(&above.path, cx);
            Button::new("go-back")
                .label(format!("Back to {name}"))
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

pub fn read_patiently(root: PathBuf, path: Vec<String>, cx: &App) -> Task<Result<Contents, Error>> {
    let executor = cx.background_executor().clone();
    cx.background_spawn(async move {
        for _ in 0..EXTRA_READS {
            match board::open(&root, &path) {
                Err(error) if !is_missing(&error) => executor.timer(READ_AGAIN).await,
                result => return result,
            }
        }
        board::open(&root, &path)
    })
}

pub fn describe_left(left: &[String]) -> Option<String> {
    let (first, others) = left.split_first()?;
    let more = match others.len() {
        0 => String::new(),
        count => format!(" and {count} more"),
    };
    Some(format!("Couldn't correct the links in {first}{more}"))
}

pub fn is_missing(error: &Error) -> bool {
    matches!(error, Error::Io(error) if error.kind() == ErrorKind::NotFound)
}

fn describe(folder: &Path, error: &Error) -> SharedString {
    if is_missing(error) {
        "The folder of this board is gone. It may have been renamed, moved or deleted.".into()
    } else {
        format!("Could not open {}: {error}", folder.display()).into()
    }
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
mod tests {
    mod archive;
    mod card_menu;
    mod clip;
    mod convert;
    mod documents;
    mod export;
    mod guest;
    mod pan;
    mod screen_reader;
    mod shortcuts;
    mod synced;
    mod titles;

    use std::fs;
    use std::prelude::v1::test;

    use gpui_kit::accesskit::Toggled;
    use gpui_kit::base::Root;
    use gpui_kit::test::TestWindowExt;
    use tempfile::TempDir;

    use super::*;
    use crate::canvas::geometry::{Spot, View};
    use crate::canvas::grid::snap;
    use crate::theme::{self, Choice};

    fn copy(from: &Path, to: &Path) {
        fs::create_dir_all(to).unwrap();
        for file in fs::read_dir(from).unwrap() {
            let file = file.unwrap();
            let target = to.join(file.file_name());
            if file.path().is_dir() {
                copy(&file.path(), &target);
            } else {
                fs::copy(file.path(), target).unwrap();
            }
        }
    }

    fn open(cx: &mut TestAppContext) -> (TempDir, Entity<Boards>, &mut VisualTestContext) {
        cx.update(gpui_kit::init);
        cx.update(crate::note::editor::init);
        let dir = tempfile::tempdir().unwrap();
        let example = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/Garden Party");
        copy(&example, dir.path());
        let root = dir.path().to_path_buf();
        let contents = board::open(&root, &[]).unwrap();
        let mut boards = None;
        let (_, cx) = cx.add_window_view(|window, cx| {
            let view = cx.new(|cx| Boards::new(root, contents, window, cx));
            boards = Some(view.clone());
            Root::new(view, window, cx)
        });
        let boards = boards.unwrap();
        cx.update(|window, cx| window.render_frame(cx));
        (dir, boards, cx)
    }

    fn grip(boards: &Entity<Boards>, name: &str, cx: &mut VisualTestContext) -> Point<Pixels> {
        cx.update(|window, cx| window.render_frame(cx));
        boards.read_with(cx, |boards, cx| match &boards.page {
            Page::Board(canvas) => canvas.read(cx).grip(name),
            Page::Problem(problem) => panic!("{problem}"),
        })
    }

    fn double_click(boards: &Entity<Boards>, name: &str, cx: &mut VisualTestContext) {
        let position = grip(boards, name, cx);
        for click_count in [1, 2] {
            cx.simulate_event(MouseDownEvent {
                position,
                button: MouseButton::Left,
                click_count,
                ..Default::default()
            });
            cx.simulate_event(MouseUpEvent {
                position,
                button: MouseButton::Left,
                click_count,
                ..Default::default()
            });
        }
    }

    fn enter(boards: &Entity<Boards>, name: &str, cx: &mut VisualTestContext) {
        double_click(boards, name, cx);
        settle(cx);
    }

    fn click_path(x: f32, cx: &mut VisualTestContext) {
        cx.update(|window, cx| window.render_frame(cx));
        cx.simulate_click(
            point(px(x), windows::TITLE_BAR + px(22.)),
            Modifiers::default(),
        );
    }

    fn go_home(cx: &mut VisualTestContext) {
        click_path(54., cx);
    }

    fn settle(cx: &mut VisualTestContext) {
        cx.run_until_parked();
        cx.update(|window, cx| window.render_frame(cx));
    }

    fn drag(boards: &Entity<Boards>, name: &str, by: (f32, f32), cx: &mut VisualTestContext) {
        let from = grip(boards, name, cx);
        let to = from + point(px(by.0), px(by.1));
        cx.update(|window, cx| window.drag(from, to, cx));
    }

    fn path(boards: &Entity<Boards>, cx: &mut VisualTestContext) -> String {
        boards.read_with(cx, |boards, _| boards.path.join("/"))
    }

    fn problem(boards: &Entity<Boards>, cx: &mut VisualTestContext) -> Option<SharedString> {
        boards.read_with(cx, |boards, _| match &boards.page {
            Page::Problem(problem) => Some(problem.clone()),
            Page::Board(_) => None,
        })
    }

    fn shown(boards: &Entity<Boards>, cx: &mut VisualTestContext) -> (View, Vec<(String, Spot)>) {
        boards.read_with(cx, |boards, cx| match &boards.page {
            Page::Board(canvas) => canvas.read(cx).shown(),
            Page::Problem(problem) => panic!("{problem}"),
        })
    }

    fn spot(boards: &Entity<Boards>, name: &str, cx: &mut VisualTestContext) -> (f64, f64) {
        let (_, cards) = shown(boards, cx);
        let (_, spot) = cards.iter().find(|(card, _)| card == name).unwrap();
        (spot.x, spot.y)
    }

    fn names(boards: &Entity<Boards>, cx: &mut VisualTestContext) -> Vec<String> {
        let (_, cards) = shown(boards, cx);
        cards.into_iter().map(|(name, _)| name).collect()
    }

    fn write_position(folder: &Path, name: &str, x: i64) {
        let name = name.into();
        let moved = board::Move {
            name,
            x,
            ..Default::default()
        };
        board::save_moves(folder, &[moved]).unwrap();
    }

    fn open_lantern(boards: &Entity<Boards>, cx: &mut VisualTestContext) {
        enter(boards, "Lantern.svg", cx);
        settle(cx);
    }

    fn add_photo(
        dir: &TempDir,
        name: &str,
        (width, height): (u32, u32),
        (x, y): (i64, i64),
        boards: &Entity<Boards>,
        cx: &mut VisualTestContext,
    ) {
        let photo = image::RgbImage::new(width, height);
        photo.save(dir.path().join(name)).unwrap();
        let moved = board::Move {
            name: name.into(),
            x,
            y,
            ..Default::default()
        };
        board::save_moves(dir.path(), &[moved]).unwrap();
        look(boards, cx);
        wait(cx);
    }

    fn is_viewing(boards: &Entity<Boards>, cx: &mut VisualTestContext) -> bool {
        settle(cx);
        boards.read_with(cx, |boards, _| boards.viewer.is_some())
    }

    fn scroll(at: Point<Pixels>, y: f32, control: bool, cx: &mut VisualTestContext) {
        cx.simulate_event(ScrollEvent {
            position: at,
            delta: ScrollDelta::Pixels(point(px(0.), px(y))),
            modifiers: Modifiers {
                control,
                ..Default::default()
            },
            ..Default::default()
        });
        settle(cx);
    }

    #[gpui_kit::test]
    fn an_image_opens_large_and_the_board_stays_as_it_was(cx: &mut TestAppContext) {
        let (_dir, boards, cx) = open(cx);
        scroll(point(px(300.), px(300.)), -40., true, cx);
        let at = grip(&boards, "Lantern.svg", cx);
        cx.simulate_click(at, Modifiers::default());
        assert!(!is_viewing(&boards, cx));
        drag(&boards, "Lantern.svg", (30., 10.), cx);
        assert!(!is_viewing(&boards, cx));
        let before = shown(&boards, cx);

        open_lantern(&boards, cx);
        assert!(is_viewing(&boards, cx));
        let area = cx.update(|window, _| window.find("large-image").bounds());
        let size = cx.update(|window, _| window.viewport_size());
        assert!(area.size.width > px(300.) || area.size.height > px(300.));
        assert!((area.center().x - size.width / 2.).abs() < px(1.));
        assert!(area.top() >= px(47.) && area.bottom() <= size.height - px(79.));
        for control in [true, false] {
            scroll(point(px(200.), px(200.)), -60., control, cx);
        }
        cx.simulate_keystrokes("delete right");
        cx.simulate_click(area.center(), Modifiers::default());
        assert!(is_viewing(&boards, cx));
        assert_eq!(shown(&boards, cx), before);

        cx.simulate_keystrokes("escape");
        assert!(!is_viewing(&boards, cx));
        assert_eq!(shown(&boards, cx), before);
        open_lantern(&boards, cx);
        cx.simulate_click(point(px(10.), px(300.)), Modifiers::default());
        assert!(!is_viewing(&boards, cx));
        assert_eq!(shown(&boards, cx), before);
        cx.simulate_keystrokes("right");
        assert_ne!(shown(&boards, cx), before);
    }

    #[gpui_kit::test]
    fn the_large_image_zooms_and_moves(cx: &mut TestAppContext) {
        let (dir, boards, cx) = open(cx);
        add_photo(&dir, "photo.png", (1200, 900), (300, 600), &boards, cx);
        enter(&boards, "photo.png", cx);
        let before = shown(&boards, cx);
        let area =
            |cx: &mut VisualTestContext| cx.update(|window, _| window.find("large-image").bounds());
        let click = |id: &'static str, cx: &mut VisualTestContext| {
            cx.update(|window, cx| window.click(id, cx));
            settle(cx);
        };
        let fitted = area(cx);
        let middle = fitted.center();
        let pull = |cx: &mut VisualTestContext| {
            let to = middle + point(px(40.), px(30.));
            cx.update(|window, cx| window.drag(middle, to, cx));
            settle(cx);
        };
        pull(cx);
        assert_eq!(area(cx), fitted);

        for _ in 0..4 {
            scroll(middle, 200., false, cx);
        }
        let zoomed = area(cx);
        assert!(zoomed.size.width > fitted.size.width * 4.);
        pull(cx);
        let moved = area(cx);
        assert!((moved.left() - zoomed.left() - px(40.)).abs() < px(1.));
        assert!((moved.top() - zoomed.top() - px(30.)).abs() < px(1.));
        assert!(is_viewing(&boards, cx));

        click("fit", cx);
        assert_eq!(area(cx), fitted);
        click("zoom-in", cx);
        assert!(area(cx).size.width > fitted.size.width * 1.4);
        click("zoom-out", cx);
        assert_eq!(area(cx), fitted);
        scroll(middle, 200., true, cx);
        assert!(area(cx).size.width > fitted.size.width);
        click("real-size", cx);
        assert_eq!(area(cx), fitted);
        assert_eq!(shown(&boards, cx), before);
    }

    #[gpui_kit::test]
    fn the_arrows_go_through_the_images(cx: &mut TestAppContext) {
        let (dir, boards, cx) = open(cx);
        add_photo(&dir, "last.png", (40, 30), (100, 700), &boards, cx);
        add_photo(&dir, "first.png", (40, 30), (100, -9000), &boards, cx);
        fs::write(dir.path().join("Broken.png"), "not an image").unwrap();
        look(&boards, cx);
        wait(cx);
        let before = shown(&boards, cx);
        enter(&boards, "last.png", cx);
        let name = |cx: &mut VisualTestContext| {
            settle(cx);
            boards.read_with(cx, |boards, cx| {
                boards.viewer.as_ref().unwrap().read(cx).name().to_string()
            })
        };
        assert_eq!(name(cx), "last.png");
        let steps = [
            ("right", "last.png"),
            ("left", "Lantern.svg"),
            ("left", "first.png"),
            ("left", "first.png"),
            ("right", "Lantern.svg"),
        ];
        cx.update(|window, cx| window.click("zoom-in", cx));
        for (key, shown) in steps {
            cx.simulate_keystrokes(key);
            assert_eq!(name(cx), shown);
        }
        boards.read_with(cx, |boards, cx| {
            assert!(!boards.viewer.as_ref().unwrap().read(cx).is_zoomed());
        });
        cx.simulate_keystrokes("escape");
        assert_eq!(shown(&boards, cx), before);
    }

    #[gpui_kit::test]
    fn the_large_image_closes_when_its_file_is_gone(cx: &mut TestAppContext) {
        let (dir, boards, cx) = open(cx);
        settle(cx);
        open_lantern(&boards, cx);
        fs::remove_file(dir.path().join("Lantern.svg")).unwrap();
        look(&boards, cx);
        wait(cx);
        assert!(!is_viewing(&boards, cx));
    }

    #[gpui_kit::test]
    fn a_small_image_keeps_its_size(cx: &mut TestAppContext) {
        let (dir, boards, cx) = open(cx);
        add_photo(&dir, "icon.png", (60, 40), (300, 600), &boards, cx);
        enter(&boards, "icon.png", cx);
        settle(cx);
        let (area, pixels) = cx.update(|window, _| {
            let area = window.find("large-image").bounds();
            (area, window.scale_factor())
        });
        assert_eq!(area.size.width * pixels, px(60.));
        assert_eq!(area.size.height * pixels, px(40.));
    }

    #[gpui_kit::test]
    fn a_board_opens_and_home_is_as_it_was_left(cx: &mut TestAppContext) {
        let (_dir, boards, cx) = open(cx);
        let at = point(px(300.), px(300.));
        for control in [true, false] {
            cx.simulate_event(ScrollEvent {
                position: at,
                delta: ScrollDelta::Pixels(point(px(15.), px(-40.))),
                modifiers: Modifiers {
                    control,
                    ..Default::default()
                },
                ..Default::default()
            });
        }
        let left = shown(&boards, cx);
        assert_ne!(left.0.zoom, 1.0);

        enter(&boards, "Menu", cx);
        assert_eq!(path(&boards, cx), "Menu");
        assert_eq!(names(&boards, cx), ["Drinks.md"]);

        go_home(cx);
        assert_eq!(path(&boards, cx), "");
        assert_eq!(shown(&boards, cx), left);
        settle(cx);
        assert_eq!(shown(&boards, cx), left);
    }

    #[gpui_kit::test]
    fn a_move_survives_leaving_at_once(cx: &mut TestAppContext) {
        let (dir, boards, cx) = open(cx);
        let before = spot(&boards, "Welcome.md", cx);
        let moved = (before.0 + 50.0, before.1 + 50.0);
        for _ in 0..5 {
            drag(&boards, "Welcome.md", (12., 8.), cx);
        }
        double_click(&boards, "Menu", cx);
        for _ in 0..3 {
            settle(cx);
            go_home(cx);
            assert_eq!(spot(&boards, "Welcome.md", cx), moved);
            settle(cx);
            assert_eq!(spot(&boards, "Welcome.md", cx), moved);
            double_click(&boards, "Menu", cx);
        }
        assert_eq!(board::read(dir.path()).unwrap()[0].position, Some(moved));
    }

    fn arrive_late(
        dir: &TempDir,
        boards: &Entity<Boards>,
        between: impl FnOnce(&mut VisualTestContext),
        cx: &mut VisualTestContext,
    ) {
        let visit = boards.read_with(cx, |boards, cx| Visit {
            level: Level::home(),
            folder: dir.path().into(),
            settled: boards.saver.read(cx).settled(dir.path()),
        });
        let contents = board::open(dir.path(), &[]);
        between(cx);
        boards.update_in(cx, |boards, window, cx| {
            boards.arrive(visit, contents, window, cx);
        });
    }

    #[gpui_kit::test]
    fn an_older_read_never_moves_a_card_back(cx: &mut TestAppContext) {
        let (dir, boards, cx) = open(cx);
        let before = spot(&boards, "Welcome.md", cx);
        let moved = |times: f64| (before.0 + 30.0 * times, before.1);
        let move_card = |cx: &mut VisualTestContext| {
            drag(&boards, "Welcome.md", (30., 0.), cx);
        };

        arrive_late(&dir, &boards, move_card, cx);
        assert_eq!(spot(&boards, "Welcome.md", cx), moved(1.0));

        let move_and_save = |cx: &mut VisualTestContext| {
            move_card(cx);
            settle(cx);
        };
        settle(cx);
        arrive_late(&dir, &boards, move_and_save, cx);
        assert_eq!(spot(&boards, "Welcome.md", cx), moved(2.0));

        move_card(cx);
        arrive_late(&dir, &boards, settle, cx);
        assert_eq!(spot(&boards, "Welcome.md", cx), moved(3.0));
    }

    #[gpui_kit::test]
    fn coming_back_shows_what_changed_on_disk(cx: &mut TestAppContext) {
        let (dir, boards, cx) = open(cx);
        fs::write(dir.path().join("Loose.md"), "").unwrap();
        enter(&boards, "Menu", cx);
        write_position(dir.path(), "Welcome.md", 700);
        fs::remove_file(dir.path().join("Rain plan.md")).unwrap();
        go_home(cx);
        let view = shown(&boards, cx).0;
        settle(cx);

        assert_eq!(spot(&boards, "Welcome.md", cx), (700.0, 0.0));
        let names = names(&boards, cx);
        assert!(names.contains(&"Loose.md".into()) && !names.contains(&"Rain plan.md".into()));
        assert_eq!(shown(&boards, cx).0, view);

        let loose = spot(&boards, "Loose.md", cx);
        cx.simulate_event(ScrollEvent {
            position: point(px(300.), px(300.)),
            delta: ScrollDelta::Pixels(point(px(-90.), px(-30.))),
            ..Default::default()
        });
        enter(&boards, "Menu", cx);
        go_home(cx);
        settle(cx);
        assert_eq!(spot(&boards, "Loose.md", cx), loose);
    }

    #[gpui_kit::test]
    fn typing_is_saved_in_its_own_board(cx: &mut TestAppContext) {
        let (dir, boards, cx) = open(cx);
        let menu = dir.path().join("Menu");
        fs::write(menu.join("Welcome.md"), "inner").unwrap();
        write_position(&menu, "Welcome.md", 400);
        let outer = fs::read_to_string(dir.path().join("Welcome.md")).unwrap();
        enter(&boards, "Menu", cx);
        enter(&boards, "Welcome.md", cx);
        cx.simulate_input("new ");
        go_home(cx);
        enter(&boards, "Welcome.md", cx);
        cx.simulate_input("more ");
        assert!(!cx.simulate_close());
        cx.run_until_parked();

        let read = |folder: &Path| fs::read_to_string(folder.join("Welcome.md")).unwrap();
        let (typed_inside, typed_outside) = (read(&menu), read(dir.path()));
        assert!(typed_inside.contains("new ") && !typed_inside.contains("more "));
        assert!(typed_outside.contains("more ") && !typed_outside.contains("new "));
        assert_eq!(typed_inside.replace("new ", ""), "inner");
        assert_eq!(
            typed_outside.replace("more ", ""),
            outer.replace("\r\n", "\n")
        );
        assert!(cx.windows().is_empty());
    }

    #[gpui_kit::test]
    fn the_path_goes_back_to_any_level(cx: &mut TestAppContext) {
        let (dir, boards, cx) = open(cx);
        let deep = dir.path().join("Menu/Música y luces/Año 1");
        fs::create_dir_all(&deep).unwrap();
        fs::write(deep.join("Last.md"), "").unwrap();
        write_position(&dir.path().join("Menu"), "Música y luces", 400);
        write_position(&dir.path().join("Menu/Música y luces"), "Año 1", 0);
        enter(&boards, "Menu", cx);
        enter(&boards, "Música y luces", cx);
        enter(&boards, "Año 1", cx);
        assert_eq!(path(&boards, cx), "Menu/Música y luces/Año 1");
        assert_eq!(names(&boards, cx), ["Last.md"]);

        click_path(120., cx);
        assert_eq!(path(&boards, cx), "Menu");
        go_home(cx);
        assert_eq!(path(&boards, cx), "");
    }

    #[gpui_kit::test]
    fn a_missing_board_offers_the_way_back(cx: &mut TestAppContext) {
        let (dir, boards, cx) = open(cx);
        fs::remove_dir_all(dir.path().join("Menu")).unwrap();
        enter(&boards, "Menu", cx);
        assert_eq!(path(&boards, cx), "Menu");
        assert!(problem(&boards, cx).unwrap().contains("is gone"));

        cx.update(|window, cx| window.click("go-back", cx));
        settle(cx);
        assert_eq!(path(&boards, cx), "");
        assert!(!names(&boards, cx).contains(&"Menu".into()));
    }

    #[gpui_kit::test]
    fn a_visited_board_can_disappear_or_be_damaged(cx: &mut TestAppContext) {
        let (dir, boards, cx) = open(cx);
        let layout = dir.path().join("Menu/board.json");
        enter(&boards, "Menu", cx);
        go_home(cx);
        fs::write(&layout, "{").unwrap();
        enter(&boards, "Menu", cx);
        assert_eq!(trouble(&boards, cx), None);
        wait(cx);
        assert!(trouble(&boards, cx).unwrap().contains("damaged"));
        assert_eq!(names(&boards, cx), ["Drinks.md"]);

        fs::write(&layout, "{}").unwrap();
        wait(cx);
        assert_eq!(trouble(&boards, cx), None);

        go_home(cx);
        fs::remove_dir_all(dir.path().join("Menu")).unwrap();
        double_click(&boards, "Menu", cx);
        settle(cx);
        assert!(problem(&boards, cx).unwrap().contains("is gone"));
    }

    fn trouble(boards: &Entity<Boards>, cx: &mut VisualTestContext) -> Option<SharedString> {
        boards.read_with(cx, |boards, cx| match &boards.page {
            Page::Board(canvas) => canvas.read(cx).trouble(),
            Page::Problem(problem) => panic!("{problem}"),
        })
    }

    fn wait(cx: &mut VisualTestContext) {
        for _ in 0..20 {
            cx.executor().advance_clock(READ_AGAIN);
            cx.run_until_parked();
        }
        settle(cx);
    }

    fn look(boards: &Entity<Boards>, cx: &mut VisualTestContext) {
        boards.update_in(cx, |boards, window, cx| boards.look(PAUSE, window, cx));
    }

    fn is_looking(boards: &Entity<Boards>, cx: &mut VisualTestContext) -> bool {
        boards.read_with(cx, |boards, _| boards.is_looking)
    }

    #[gpui_kit::test]
    fn a_layout_caught_half_written_is_read_again(cx: &mut TestAppContext) {
        let (dir, boards, cx) = open(cx);
        let layout = dir.path().join("board.json");
        write_position(dir.path(), "Welcome.md", 700);
        let whole = fs::read_to_string(&layout).unwrap();
        fs::write(&layout, &whole[..whole.len() / 2]).unwrap();
        look(&boards, cx);
        cx.executor().advance_clock(PAUSE + READ_AGAIN);
        cx.run_until_parked();
        assert_eq!(trouble(&boards, cx), None);

        fs::write(&layout, whole).unwrap();
        cx.executor().advance_clock(READ_AGAIN);
        cx.run_until_parked();
        assert_eq!(spot(&boards, "Welcome.md", cx), (700.0, 0.0));
        assert_eq!(trouble(&boards, cx), None);
        assert!(!is_looking(&boards, cx));
    }

    #[gpui_kit::test]
    fn a_board_damaged_from_the_start_opens_when_it_is_fixed(cx: &mut TestAppContext) {
        let (dir, boards, cx) = open(cx);
        let layout = dir.path().join("Menu/board.json");
        fs::write(&layout, "{").unwrap();
        enter(&boards, "Menu", cx);
        wait(cx);
        assert!(problem(&boards, cx).unwrap().contains("damaged"));
        fs::write(&layout, "{}").unwrap();
        wait(cx);
        assert_eq!(names(&boards, cx), ["Drinks.md"]);
        assert!(!is_looking(&boards, cx));
    }

    #[gpui_kit::test]
    fn what_changed_while_editing_is_shown_on_leaving(cx: &mut TestAppContext) {
        let (dir, boards, cx) = open(cx);
        enter(&boards, "Rain plan.md", cx);
        write_position(dir.path(), "Rain plan.md", 900);
        write_position(dir.path(), "Welcome.md", 700);
        let before = spot(&boards, "Rain plan.md", cx);
        look(&boards, cx);
        wait(cx);
        assert_eq!(spot(&boards, "Rain plan.md", cx), before);
        assert_eq!(spot(&boards, "Welcome.md", cx), (700.0, 0.0));

        cx.simulate_keystrokes("escape");
        wait(cx);
        assert_eq!(spot(&boards, "Rain plan.md", cx), (900.0, 0.0));
        assert!(!is_looking(&boards, cx));
    }

    #[gpui_kit::test]
    fn a_change_that_arrives_during_a_save_is_not_lost(cx: &mut TestAppContext) {
        let (dir, boards, cx) = open(cx);
        settle(cx);
        let before = spot(&boards, "Rain plan.md", cx);
        write_position(dir.path(), "Welcome.md", 700);
        let move_card = |cx: &mut VisualTestContext| {
            drag(&boards, "Rain plan.md", (30., 0.), cx);
        };
        arrive_late(&dir, &boards, move_card, cx);
        wait(cx);
        assert_eq!(spot(&boards, "Welcome.md", cx), (700.0, 0.0));
        assert_eq!(
            spot(&boards, "Rain plan.md", cx),
            (before.0 + 30.0, before.1)
        );
    }

    #[gpui_kit::test]
    fn a_change_made_while_a_board_opens_is_not_lost(cx: &mut TestAppContext) {
        let (dir, boards, cx) = open(cx);
        enter(&boards, "Menu", cx);
        fs::write(dir.path().join("Menu/New.md"), "").unwrap();
        assert_eq!(names(&boards, cx).len(), 1);
        wait(cx);
        assert_eq!(names(&boards, cx).len(), 2);
    }

    #[gpui_kit::test]
    fn an_open_board_that_disappears_is_told_and_comes_back(cx: &mut TestAppContext) {
        let (dir, boards, cx) = open(cx);
        enter(&boards, "Menu", cx);
        let (from, to) = (dir.path().join("Menu"), dir.path().join("Food"));
        fs::rename(&from, &to).unwrap();
        look(&boards, cx);
        wait(cx);
        assert!(problem(&boards, cx).unwrap().contains("is gone"));
        assert!(!is_looking(&boards, cx));
        fs::rename(&to, &from).unwrap();
        look(&boards, cx);
        wait(cx);
        assert_eq!(names(&boards, cx), ["Drinks.md"]);
    }

    fn until(
        what: &str,
        cx: &mut VisualTestContext,
        is_done: impl Fn(&mut VisualTestContext) -> bool,
    ) {
        for _ in 0..200 {
            std::thread::sleep(Duration::from_millis(10));
            cx.executor().advance_clock(PAUSE);
            settle(cx);
            if is_done(cx) {
                return;
            }
        }
        panic!("it never happened: {what}");
    }

    #[gpui_kit::test]
    fn what_another_program_does_shows_up_on_its_own(cx: &mut TestAppContext) {
        let (dir, boards, cx) = open(cx);
        cx.executor().allow_parking();
        let root = dir.path().join("Menu");
        boards.update_in(cx, |boards, window, cx| {
            boards.root = root.clone();
            boards.go(Vec::new(), window, cx);
            boards.watch(window, cx);
        });
        until("the board opens", cx, |cx| {
            names(&boards, cx) == ["Drinks.md"]
        });

        fs::write(root.join("New.md"), "").unwrap();
        until("a new note", cx, |cx| names(&boards, cx).len() == 2);
        write_position(&root, "New.md", 700);
        until("a move", cx, |cx| {
            spot(&boards, "New.md", cx) == (700.0, 0.0)
        });

        let away = dir.path().join("Food");
        for _ in 0..2 {
            fs::rename(&root, &away).unwrap();
            until("the project is gone", cx, |cx| {
                problem(&boards, cx).is_some()
            });
            fs::rename(&away, &root).unwrap();
            until("the project is back", cx, |cx| {
                problem(&boards, cx).is_none()
            });
            fs::write(root.join("Last.md"), "").unwrap();
            until("a later note", cx, |cx| names(&boards, cx).len() == 3);
            fs::remove_file(root.join("Last.md")).unwrap();
            until("it is deleted", cx, |cx| names(&boards, cx).len() == 2);
        }
    }

    #[gpui_kit::test]
    fn opening_another_project_loses_nothing(cx: &mut TestAppContext) {
        let (dir, boards, cx) = open(cx);
        cx.update(|_, cx| windows::init(None, cx));
        let before = spot(&boards, "Rain plan.md", cx);
        drag(&boards, "Rain plan.md", (40., 0.), cx);
        enter(&boards, "Welcome.md", cx);
        cx.simulate_input("new ");
        cx.simulate_keystrokes(windows::OPEN_ANOTHER_KEY);
        settle(cx);
        assert_eq!(cx.windows().len(), 2);
        cx.simulate_input("more ");
        assert!(!cx.simulate_close());
        cx.run_until_parked();

        assert_eq!(cx.windows().len(), 1);
        let text = fs::read_to_string(dir.path().join("Welcome.md")).unwrap();
        assert!(text.contains("new more "));
        let cards = board::read(dir.path()).unwrap();
        let moved = cards.iter().find(|card| card.name == "Rain plan.md");
        assert_eq!(moved.unwrap().position, Some((before.0 + 40., before.1)));
    }

    #[gpui_kit::test]
    fn the_folder_button_opens_another_project(cx: &mut TestAppContext) {
        let (_dir, _, cx) = open(cx);
        cx.update(|_, cx| windows::init(None, cx));
        cx.update(|window, cx| window.click("open-another", cx));
        settle(cx);
        assert_eq!(cx.windows().len(), 2);
    }

    fn tool(label: &'static str, cx: &mut VisualTestContext) -> Point<Pixels> {
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.find(label).bounds().center()
        })
    }

    #[gpui_kit::test]
    fn the_image_tool_adds_what_was_chosen_in_the_middle(cx: &mut TestAppContext) {
        let (dir, boards, cx) = open(cx);
        let outside = tempfile::tempdir().unwrap();
        let photo = outside.path().join("photo.png");
        image::RgbImage::new(60, 40).save(&photo).unwrap();
        let at = tool("Upload", cx);
        cx.simulate_click(at, Modifiers::default());
        cx.simulate_path_prompt_response(|options| {
            assert!(options.multiple && options.files && !options.directories);
            Some(vec![photo.clone()])
        });
        settle(cx);
        assert!(dir.path().join("photo.png").exists());
        let center = boards.read_with(cx, |boards, cx| match &boards.page {
            Page::Board(canvas) => {
                let canvas = canvas.read(cx);
                canvas.center() - canvas.grip("photo.png") + point(px(10.), px(10.))
            }
            Page::Problem(problem) => panic!("{problem}"),
        });
        assert!(
            (center - point(px(150.), px(40.))).magnitude() < 1.5,
            "{center:?}"
        );
    }

    fn lantern(dir: &TempDir) -> board::Image {
        let cards = board::read(dir.path()).unwrap();
        let mut images = cards.into_iter().filter_map(|card| match card.content {
            board::Content::Image(image) => Some(image),
            _ => None,
        });
        images.next().unwrap()
    }

    fn has_tool(label: &'static str, cx: &mut VisualTestContext) -> bool {
        slide(cx);
        cx.update(|window, _| window.try_find(label).is_some())
    }

    fn slide(cx: &mut VisualTestContext) {
        settle(cx);
        cx.executor().advance_clock(Duration::from_millis(400));
        settle(cx);
    }

    fn use_tool(label: &'static str, cx: &mut VisualTestContext) {
        slide(cx);
        let at = tool(label, cx);
        cx.simulate_click(at, Modifiers::default());
        settle(cx);
    }

    fn pull(id: &'static str, by: (f32, f32), cx: &mut VisualTestContext) {
        settle(cx);
        cx.update(|window, cx| {
            let from = window.find(id).bounds().center();
            window.drag(from, from + point(px(by.0), px(by.1)), cx);
        });
        settle(cx);
    }

    fn press(id: &'static str, cx: &mut VisualTestContext) {
        settle(cx);
        cx.update(|window, cx| window.click(id, cx));
        settle(cx);
    }

    fn is_editing(boards: &Entity<Boards>, cx: &mut VisualTestContext) -> bool {
        settle(cx);
        boards.read_with(cx, |boards, _| boards.image_editor.is_some())
    }

    #[gpui_kit::test]
    fn the_bar_offers_to_edit_only_one_image(cx: &mut TestAppContext) {
        let (_dir, boards, cx) = open(cx);
        assert!(!has_tool("Edit", cx));
        let at = grip(&boards, "Welcome.md", cx);
        cx.simulate_click(at, Modifiers::default());
        assert!(!has_tool("Edit", cx) && has_tool("Color", cx));
        let at = grip(&boards, "Lantern.svg", cx);
        cx.simulate_click(at, Modifiers::default());
        assert!(has_tool("Edit", cx) && !has_tool("Note", cx));
        use_tool("Back", cx);
        assert!(!has_tool("Edit", cx) && has_tool("Note", cx));
        cx.simulate_keystrokes("secondary-a");
        assert!(!has_tool("Edit", cx));
    }

    fn colors(dir: &TempDir) -> Vec<Option<u32>> {
        let cards = board::read(dir.path()).unwrap();
        let color = |name| cards.iter().find(|card| card.name == name).unwrap().color;
        ["Welcome.md", "Guest list.md", "Lantern.svg", "Menu"]
            .map(color)
            .to_vec()
    }

    fn select(boards: &Entity<Boards>, names: &[&str], cx: &mut VisualTestContext) {
        for (index, name) in names.iter().enumerate() {
            let at = grip(boards, name, cx);
            let modifiers = Modifiers {
                shift: index > 0,
                ..Modifiers::default()
            };
            cx.simulate_click(at, modifiers);
        }
        slide(cx);
    }

    #[gpui_kit::test]
    fn the_selected_cards_change_color_together(cx: &mut TestAppContext) {
        let (dir, boards, cx) = open(cx);
        let before = layout(&dir);
        select(
            &boards,
            &["Welcome.md", "Guest list.md", "Lantern.svg", "Menu"],
            cx,
        );
        use_tool("Color", cx);
        press("Teal", cx);
        let teal = Some(0x62dbc8);
        assert_eq!(colors(&dir), [teal, teal, teal, teal]);
        assert!(has_tool("Teal", cx));

        let shown = |cx: &mut VisualTestContext| {
            boards.read_with(cx, |boards, cx| match &boards.open {
                Some(Open::Colors(panel)) => panel.read(cx).current(),
                _ => panic!("the colors are closed"),
            })
        };
        assert_eq!(shown(cx), teal);
        keys("secondary-z", cx);
        assert_eq!((layout(&dir), shown(cx)), (before, None));
        keys("secondary-y", cx);
        assert_eq!(colors(&dir), [teal, teal, teal, teal]);
        press("No color", cx);
        assert_eq!(colors(&dir), [None, None, None, None]);

        keys("escape", cx);
        assert!(!has_tool("Teal", cx) && has_tool("Color", cx));
        keys("escape", cx);
        assert!(!has_tool("Color", cx));
    }

    #[gpui_kit::test]
    fn a_color_is_written_as_a_hex_code(cx: &mut TestAppContext) {
        let (dir, boards, cx) = open(cx);
        select(&boards, &["Guest list.md"], cx);
        use_tool("Color", cx);
        cx.simulate_input("blue");
        keys("enter", cx);
        assert_eq!(colors(&dir)[1], None);
        assert!(has_tool("Teal", cx));
        keys("secondary-a", cx);
        cx.simulate_input("A9CDF0");
        keys("enter", cx);
        assert_eq!(colors(&dir)[1], Some(0xa9cdf0));
        assert!(!has_tool("Teal", cx) && has_tool("Color", cx));

        use_tool("Color", cx);
        assert!(has_tool("Teal", cx));
        use_tool("Color", cx);
        assert!(!has_tool("Teal", cx));
        use_tool("Color", cx);
        let at = grip(&boards, "Piñata.md", cx);
        cx.simulate_click(at, Modifiers::default());
        assert!(!has_tool("Teal", cx));
    }

    #[gpui_kit::test]
    fn notes_become_headings_and_come_back_the_same(cx: &mut TestAppContext) {
        let (dir, boards, cx) = open(cx);
        let read = |name| fs::read(dir.path().join(name)).unwrap();
        let (before, text) = (layout(&dir), read("Welcome.md"));
        let headings = || {
            let cards = board::read(dir.path()).unwrap();
            let heading = Some(board::Style::Heading);
            cards.iter().filter(|card| card.style == heading).count()
        };
        select(&boards, &["Welcome.md", "Guest list.md"], cx);
        use_tool("More options", cx);
        press("Convert to Heading", cx);
        assert_eq!(headings(), 2);
        assert!(!has_tool("Color", cx) && !has_tool("Convert to Note", cx));
        use_tool("More options", cx);
        press("Convert to Note", cx);
        assert_eq!((layout(&dir), read("Welcome.md")), (before.clone(), text));

        keys("secondary-z", cx);
        assert_eq!(headings(), 2);
        keys("secondary-z", cx);
        assert_eq!(layout(&dir), before);

        select(&boards, &["Welcome.md", "Lantern.svg"], cx);
        use_tool("More options", cx);
        assert!(has_tool("Lock Position", cx) && !has_tool("Convert to Heading", cx));
    }

    #[gpui_kit::test]
    fn the_position_of_the_selected_cards_is_locked_and_unlocked(cx: &mut TestAppContext) {
        let (dir, boards, cx) = open(cx);
        let before = layout(&dir);
        let locked = || {
            let cards = board::read(dir.path()).unwrap().into_iter();
            let locked = cards.filter(|card| card.is_locked);
            locked.map(|card| card.name).collect::<Vec<_>>()
        };
        select(&boards, &["Rain plan.md"], cx);
        use_tool("More options", cx);
        assert!(has_tool("Convert to Heading", cx));
        press("Lock Position", cx);
        assert_eq!(locked(), ["Rain plan.md"]);

        select(&boards, &["Rain plan.md", "Menu", "Lantern.svg"], cx);
        use_tool("More options", cx);
        press("Lock Position", cx);
        assert_eq!(locked(), ["Menu", "Lantern.svg", "Rain plan.md"]);
        use_tool("More options", cx);
        press("Unlock Position", cx);
        assert_eq!(layout(&dir), before);

        keys("secondary-z", cx);
        assert_eq!(locked().len(), 3);
        keys("secondary-z", cx);
        assert_eq!(locked(), ["Rain plan.md"]);
        keys("secondary-z", cx);
        assert_eq!(layout(&dir), before);
        keys("secondary-y", cx);
        assert_eq!(locked(), ["Rain plan.md"]);
    }

    #[gpui_kit::test]
    fn the_selected_cards_change_layer_and_come_back(cx: &mut TestAppContext) {
        let (dir, boards, cx) = open(cx);
        let before = layout(&dir);
        let order = || {
            let cards = board::read(dir.path()).unwrap().into_iter();
            cards.map(|card| card.name).collect::<Vec<_>>()
        };
        let first = order();
        select(&boards, &["Menu", "Welcome.md"], cx);
        use_tool("More options", cx);
        press("Bring to Front", cx);
        let mut front = first.clone();
        front.retain(|name| name != "Welcome.md" && name != "Menu");
        front.extend(["Welcome.md".into(), "Menu".into()]);
        assert_eq!(order(), front);

        let saved = layout(&dir);
        use_tool("More options", cx);
        press("Bring to Front", cx);
        assert_eq!(layout(&dir), saved);

        use_tool("More options", cx);
        press("Send to Back", cx);
        assert_eq!(order()[..2], ["Welcome.md", "Menu"]);
        keys("secondary-z", cx);
        assert_eq!(layout(&dir), saved);
        keys("secondary-z", cx);
        assert_eq!(layout(&dir), before);
        keys("secondary-y", cx);
        assert_eq!(layout(&dir), saved);
        assert_eq!(notice(&boards, cx), None);
    }

    #[gpui_kit::test]
    fn a_heading_is_dropped_and_ready_to_write(cx: &mut TestAppContext) {
        let (dir, boards, cx) = open(cx);
        use_tool("More", cx);
        let to = point(px(400.), px(300.));
        drag_tool("Heading", to, cx);
        settle(cx);
        cx.simulate_input("Plans");
        keys("escape", cx);
        settle(cx);
        let text = fs::read_to_string(dir.path().join("Heading.md")).unwrap();
        assert_eq!(text, "Plans");
        let cards = board::read(dir.path()).unwrap();
        let heading = cards.iter().find(|card| card.name == "Heading.md").unwrap();
        assert_eq!(heading.style, Some(board::Style::Heading));
        assert!(!has_tool("Heading", cx));
        keys("secondary-z", cx);
        assert!(!names(&boards, cx).contains(&"Heading.md".to_string()));
    }

    #[gpui_kit::test]
    fn a_swatch_is_created_from_a_hex_code_and_changed(cx: &mut TestAppContext) {
        let (dir, boards, cx) = open(cx);
        let text = || fs::read_to_string(dir.path().join("Color.md")).unwrap();
        use_tool("More", cx);
        use_tool("Color", cx);
        assert_eq!(text(), "#A9CDF0\n");
        assert!(has_tool("Teal", cx) && !has_tool("No color", cx));
        cx.simulate_input("#ff8800");
        keys("enter", cx);
        assert_eq!(text(), "#FF8800\n");
        assert!(!has_tool("Teal", cx));

        double_click(&boards, "Color.md", cx);
        press("Teal", cx);
        assert_eq!(text(), "#62DBC8\n");
        keys("escape", cx);
        keys("secondary-z secondary-z", cx);
        assert_eq!(text(), "#A9CDF0\n");
        keys("secondary-y", cx);
        assert_eq!(text(), "#FF8800\n");

        fs::write(dir.path().join("Color.md"), "#123456").unwrap();
        keys("secondary-z", cx);
        assert_eq!(text(), "#123456");
        assert!(notice(&boards, cx).unwrap().contains("another program"));
    }

    #[gpui_kit::test]
    fn the_text_being_written_is_saved_before_changing_color(cx: &mut TestAppContext) {
        let (dir, boards, cx) = open(cx);
        double_click(&boards, "Guest list.md", cx);
        cx.simulate_input("New ");
        cx.simulate_keystrokes("escape");
        use_tool("Color", cx);
        press("Red", cx);
        assert_eq!(colors(&dir)[1], Some(0xff5757));
        let text = fs::read_to_string(dir.path().join("Guest list.md")).unwrap();
        assert!(text.contains("New "), "{text}");
    }

    #[gpui_kit::test]
    fn a_link_to_a_board_opens_it(cx: &mut TestAppContext) {
        let (_dir, boards, cx) = open(cx);
        let shown = |boards: &Entity<Boards>, cx: &mut VisualTestContext| {
            boards.read_with(cx, |boards, _| match &boards.page {
                Page::Board(canvas) => canvas.clone(),
                Page::Problem(_) => panic!("no board"),
            })
        };
        let follow = |href: &str, cx: &mut VisualTestContext| {
            let path = board::linked_board(&[], href).unwrap();
            shown(&boards, cx).update(cx, |_, cx| cx.emit(FollowLink(path)));
            settle(cx);
        };
        follow("./Gone", cx);
        assert_eq!(path(&boards, cx), "");
        let notice = shown(&boards, cx).read_with(cx, |canvas, _| canvas.notice());
        assert!(notice.is_some());
        follow("./Menu", cx);
        assert_eq!(path(&boards, cx), "Menu");
    }

    #[gpui_kit::test]
    fn the_tools_fit_in_a_short_window(cx: &mut TestAppContext) {
        let (_dir, boards, cx) = open(cx);
        for is_text in [false, true] {
            if is_text {
                cx.simulate_resize(size(px(1200.), px(1100.)));
                double_click(&boards, "Guest list.md", cx);
            }
            let last = if is_text { "More options" } else { "Upload" };
            let mut heights = Vec::new();
            for height in [1100., 760., 700., 640., 560., 500.] {
                cx.simulate_resize(size(px(1200.), px(height)));
                slide(cx);
                cx.update(|window, cx| {
                    window.render_frame(cx);
                    let (last, trash) = (window.find(last).bounds(), window.find("Trash").bounds());
                    assert!(last.bottom() <= trash.top(), "{height} {last:?} {trash:?}");
                    assert!(trash.bottom() <= px(height), "{height} {trash:?}");
                    heights.push(trash.size.height);
                });
            }
            assert!(heights.is_sorted_by(|a, b| a >= b));
            assert_eq!(heights[0], px(67.));
        }
    }

    #[gpui_kit::test]
    fn tables_and_tasks_are_created_and_filled(cx: &mut TestAppContext) {
        let (dir, _, cx) = open(cx);
        let read = |name: &str| fs::read_to_string(dir.path().join(name)).unwrap();
        for (label, keys) in [("Table", "a tab b tab tab c"), ("To-do", "a enter b")] {
            let at = tool(label, cx);
            cx.simulate_click(at, Modifiers::default());
            settle(cx);
            cx.simulate_keystrokes(keys);
            cx.simulate_keystrokes("escape");
            settle(cx);
            cx.simulate_keystrokes("escape");
            slide(cx);
        }
        let table = read("Table.md").replace([' ', '-'], "");
        assert_eq!(table, "|a|b||\n||||\n|c|||\n||||\n");
        assert_eq!(read("To-do.md"), "- [ ] a\n- [ ] b\n");
    }

    #[gpui_kit::test]
    fn the_bar_changes_a_table(cx: &mut TestAppContext) {
        let (dir, boards, cx) = open(cx);
        double_click(&boards, "Guest list.md", cx);
        settle(cx);
        assert!(!has_tool("Row", cx));
        cx.simulate_keystrokes("secondary-a backspace secondary-alt-0");
        cx.write_to_clipboard(ClipboardItem::new_string("|a|b|\n|-|-|\n|c|d|".into()));
        cx.simulate_keystrokes("secondary-v up up left");
        let text = |cx: &mut VisualTestContext| {
            cx.executor().advance_clock(Duration::from_secs(1));
            settle(cx);
            fs::read_to_string(dir.path().join("Guest list.md")).unwrap()
        };
        let cells = |cx: &mut VisualTestContext| text(cx).replace([' ', '-'], "");
        assert!(has_tool("Row", cx), "{}", text(cx));
        use_tool("Row", cx);
        use_tool("Column", cx);
        assert_eq!(cells(cx).lines().count(), 4, "{}", text(cx));
        assert_eq!(cells(cx).lines().next().unwrap().matches('|').count(), 4);
        use_tool("Delete row", cx);
        use_tool("Delete column", cx);
        assert_eq!(cells(cx).trim(), "|a|b|\n|||\n|c|d|");
    }

    #[gpui_kit::test]
    fn the_bar_changes_the_text_being_edited(cx: &mut TestAppContext) {
        let (dir, boards, cx) = open(cx);
        let path = dir.path().join("Guest list.md");
        double_click(&boards, "Guest list.md", cx);
        let text = |cx: &mut VisualTestContext| {
            cx.executor().advance_clock(Duration::from_secs(1));
            settle(cx);
            fs::read_to_string(&path).unwrap()
        };
        cx.simulate_keystrokes("secondary-a");
        cx.simulate_input("one\ntwo");
        cx.simulate_keystrokes("secondary-a secondary-alt-0");
        use_tool("Bold", cx);
        assert_eq!(text(cx), "**one**\n\n**two**\n");
        use_tool("Bold", cx);
        use_tool("List", cx);
        assert_eq!(text(cx), "- one\n- two\n");
        use_tool("To-do", cx);
        assert_eq!(text(cx), "- [ ] one\n- [ ] two\n");
        use_tool("To-do", cx);
        cx.simulate_keystrokes("secondary-end shift-secondary-left");

        use_tool("Text style", cx);
        press("Highlight Pink", cx);
        let pink = "<mark style=\"background:#FFA4DE\">two</mark>";
        assert!(text(cx).to_lowercase().contains(&pink.to_lowercase()));
        press("Color Blue", cx);
        let blue = "<span style=\"color:#4EBAFD\">two</span>";
        assert!(text(cx).to_lowercase().contains(&blue.to_lowercase()));
        press("Color Blue", cx);
        assert!(text(cx).contains("<span"));
        press("Color Default", cx);
        press("Large heading", cx);
        assert_eq!(text(cx), "one\n\n# two\n");
        assert!(boards.read_with(cx, |boards, _| boards.open.is_none()));

        for (typed, link) in [
            ("a.com", "[two](https://a.com)"),
            ("../b", "[two](../b)"),
            ("", "two"),
        ] {
            use_tool("Link", cx);
            cx.simulate_keystrokes("secondary-a backspace");
            cx.simulate_input(typed);
            cx.simulate_keystrokes("enter");
            assert_eq!(text(cx), format!("one\n\n# {link}\n"));
        }
        use_tool("Link", cx);
        cx.simulate_keystrokes("escape");
        cx.simulate_input("three");
        use_tool("Text style", cx);
        cx.simulate_keystrokes("escape");
        assert!(boards.read_with(cx, |boards, _| boards.open.is_none()));
        use_tool("More options", cx);
        press("Inline code", cx);
        cx.simulate_input("x");
        assert_eq!(text(cx), "one\n\n# three`x`\n");
        cx.simulate_keystrokes("enter");
        use_tool("Insert", cx);
        press("Divider line", cx);
        assert_eq!(text(cx), "one\n\n# three`x`\n\n---\n\n\n");
        use_tool("Insert", cx);
        press("Link to board", cx);
        cx.simulate_input("ménu");
        settle(cx);
        cx.simulate_keystrokes("enter");
        cx.simulate_input("!");
        assert!(text(cx).ends_with("[Menu](./Menu)!\n"), "{}", text(cx));
        use_tool("Back", cx);
        assert!(!has_tool("Bold", cx));
    }

    #[gpui_kit::test]
    fn an_image_is_edited_and_saved_at_once(cx: &mut TestAppContext) {
        let (dir, boards, cx) = open(cx);
        let read = |name: &str| fs::read_to_string(dir.path().join(name)).unwrap();
        let (layout, original) = (read("board.json"), read("Lantern.svg"));
        let bounds = |id: &'static str, cx: &mut VisualTestContext| {
            settle(cx);
            cx.update(|window, _| window.find(id).bounds())
        };
        let at = grip(&boards, "Lantern.svg", cx);
        cx.simulate_click(at, Modifiers::default());

        use_tool("Edit", cx);
        press("rotate-left", cx);
        cx.simulate_keystrokes("delete secondary-z left");
        press("edit-cancel", cx);
        assert!(!is_editing(&boards, cx));
        use_tool("Edit", cx);
        press("flip-vertical", cx);
        cx.simulate_keystrokes("escape");
        assert!(!is_editing(&boards, cx));
        use_tool("Edit", cx);
        press("edit-save", cx);
        assert!(is_editing(&boards, cx));
        assert_eq!(read("board.json"), layout);

        press("crop", cx);
        let whole = bounds("edited-image", cx);
        assert_eq!(bounds("crop-selection", cx), whole);
        let half = |length: Pixels| f32::from(length) / 2.;
        let (across, down) = (half(whole.size.width), half(whole.size.height));
        pull("crop-top-left", (across, down), cx);
        press("rotate-left", cx);
        let (image, selection) = (bounds("edited-image", cx), bounds("crop-selection", cx));
        assert!((selection.right() - image.right()).abs() < px(1.));
        assert!((selection.top() - image.top()).abs() < px(1.));
        press("flip-horizontal", cx);
        press("crop", cx);
        assert!(cx.update(|window, _| window.try_find("crop-selection").is_none()));
        assert_eq!(read("board.json"), layout);

        press("edit-save", cx);
        assert!(!is_editing(&boards, cx));
        let edit = lantern(&dir).edit;
        assert_eq!((edit.rotate, edit.flip), (90, true));
        let crop = edit.crop.unwrap();
        for part in [crop.x, crop.y, crop.w, crop.h] {
            assert!((part - 0.5).abs() < 0.001, "{crop:?}");
        }
        cx.simulate_keystrokes("secondary-z");
        settle(cx);
        assert_eq!(read("board.json"), layout);
        cx.simulate_keystrokes("secondary-y");
        settle(cx);
        assert_eq!(lantern(&dir).edit, edit);
        assert_eq!(read("Lantern.svg"), original);
    }

    #[gpui_kit::test]
    fn the_large_image_is_edited_and_shown_again(cx: &mut TestAppContext) {
        let (dir, boards, cx) = open(cx);
        add_photo(&dir, "photo.png", (120, 80), (300, 600), &boards, cx);
        open_lantern(&boards, cx);
        cx.simulate_keystrokes("right");
        let rotate = |name: &str| {
            let cards = board::read(dir.path()).unwrap();
            let card = cards.into_iter().find(|card| card.name == name).unwrap();
            board::Place::of(&card).edit.rotate
        };
        let is_large = |cx: &mut VisualTestContext| {
            settle(cx);
            cx.update(|window, _| window.try_find("large-image").is_some())
        };
        press("edit-shown", cx);
        assert!(is_editing(&boards, cx) && !is_large(cx));
        press("rotate-left", cx);
        press("edit-save", cx);
        assert!(!is_editing(&boards, cx) && is_large(cx));
        assert_eq!((rotate("photo.png"), rotate("Lantern.svg")), (270, 0));

        press("edit-shown", cx);
        cx.simulate_keystrokes("escape");
        assert!(!is_editing(&boards, cx) && is_large(cx));
        cx.simulate_keystrokes("escape");
        assert!(!is_viewing(&boards, cx));
        cx.simulate_keystrokes("secondary-z");
        settle(cx);
        assert_eq!(rotate("photo.png"), 0);
    }

    #[gpui_kit::test]
    fn editing_an_image_ends_when_the_image_is_gone(cx: &mut TestAppContext) {
        let (dir, boards, cx) = open(cx);
        let at = grip(&boards, "Lantern.svg", cx);
        cx.simulate_click(at, Modifiers::default());
        use_tool("Edit", cx);
        fs::remove_file(dir.path().join("Lantern.svg")).unwrap();
        look(&boards, cx);
        wait(cx);
        settle(cx);
        assert!(boards.read_with(cx, |boards, _| boards.image_editor.is_none()));
    }

    fn drag_tool(label: &'static str, to: Point<Pixels>, cx: &mut VisualTestContext) {
        let from = tool(label, cx);
        cx.update(|window, cx| window.drag(from, to, cx));
        settle(cx);
    }

    #[gpui_kit::test]
    fn a_note_is_dropped_where_it_is_seen_and_ready_to_write(cx: &mut TestAppContext) {
        let (dir, boards, cx) = open(cx);
        let before = shown(&boards, cx);
        let at = point(px(700.), px(620.));
        drag_tool("Note", at, cx);
        cx.simulate_input("Buy ñ");
        cx.simulate_click(point(px(1000.), px(690.)), Modifiers::default());
        settle(cx);

        assert_eq!(
            fs::read_to_string(dir.path().join("Note.md")).unwrap(),
            "Buy ñ"
        );
        let corner = before.0.corner;
        let expected = (corner.x + 700. - 73. - 150., corner.y + 620. - 80. - 30.);
        assert_eq!(spot(&boards, "Note.md", cx), expected);
        let cards = board::read(dir.path()).unwrap();
        let note = cards.iter().find(|card| card.name == "Note.md").unwrap();
        assert_eq!((note.position, note.width), (Some(expected), Some(300.)));

        drag(&boards, "Note.md", (10., 5.), cx);
        settle(cx);
        assert_eq!(
            spot(&boards, "Note.md", cx),
            (snap(expected.0 + 10.), snap(expected.1 + 5.))
        );
        assert_eq!(shown(&boards, cx).1.len(), before.1.len() + 1);
    }

    #[gpui_kit::test]
    fn a_click_creates_in_the_middle_and_a_drop_outside_does_nothing(cx: &mut TestAppContext) {
        let (dir, boards, cx) = open(cx);
        let count = names(&boards, cx).len();
        let at = tool("Board", cx);
        drag_tool("Board", at + point(px(0.), px(200.)), cx);
        drag_tool("Note", point(px(500.), px(20.)), cx);
        assert_eq!(names(&boards, cx).len(), count);

        for _ in 0..2 {
            cx.simulate_click(at, Modifiers::default());
            settle(cx);
        }
        assert_eq!(names(&boards, cx)[count..], ["untitled", "untitled-2"]);
        assert!(dir.path().join("untitled-2").is_dir());
        cx.simulate_keystrokes("enter");
        enter(&boards, "untitled-2", cx);
        assert_eq!(path(&boards, cx), "untitled-2");
    }

    #[gpui_kit::test]
    fn leaving_at_once_does_not_lose_a_new_note(cx: &mut TestAppContext) {
        let (dir, boards, cx) = open(cx);
        let from = tool("Note", cx);
        cx.update(|window, cx| window.drag(from, point(px(700.), px(620.)), cx));
        double_click(&boards, "Menu", cx);
        settle(cx);
        assert_eq!(path(&boards, cx), "Menu");
        cx.simulate_input("lost?");
        settle(cx);
        assert_eq!(fs::read_to_string(dir.path().join("Note.md")).unwrap(), "");
        go_home(cx);
        settle(cx);
        assert_eq!(
            names(&boards, cx)
                .iter()
                .filter(|name| *name == "Note.md")
                .count(),
            1
        );
    }

    fn wait_for_double_click(cx: &mut VisualTestContext) {
        cx.executor()
            .advance_clock(std::time::Duration::from_millis(300));
        settle(cx);
    }

    fn click_board_name(boards: &Entity<Boards>, name: &str, cx: &mut VisualTestContext) {
        let at = grip(boards, name, cx) + point(px(0.), px(54.));
        cx.simulate_click(at, Modifiers::default());
        settle(cx);
    }

    fn click_card(boards: &Entity<Boards>, name: &str, cx: &mut VisualTestContext) {
        let at = grip(boards, name, cx) + point(px(10.), px(10.));
        cx.simulate_click(at, Modifiers::default());
        settle(cx);
    }

    #[gpui_kit::test]
    fn a_new_board_asks_for_its_name(cx: &mut TestAppContext) {
        let (dir, boards, cx) = open(cx);
        drag_tool("Board", point(px(700.), px(620.)), cx);
        cx.simulate_input("Música y luces");
        cx.simulate_keystrokes("enter");
        settle(cx);
        assert!(dir.path().join("musica-y-luces").is_dir());
        assert!(!dir.path().join("untitled").exists());

        enter(&boards, "musica-y-luces", cx);
        assert_eq!(path(&boards, cx), "musica-y-luces");
        go_home(cx);
        settle(cx);

        drag_tool("Board", point(px(700.), px(420.)), cx);
        cx.simulate_input("what");
        cx.simulate_keystrokes("escape");
        settle(cx);
        assert!(dir.path().join("untitled").is_dir() && !dir.path().join("what").exists());
    }

    fn look_of(dir: &TempDir, name: &str) -> (Option<String>, Option<u32>) {
        let mut cards = board::read(dir.path()).unwrap().into_iter();
        let card = cards.find(|card| card.name == name).unwrap();
        let place = board::Place::of(&card);
        (place.icon, place.color)
    }

    fn new_board(typed: &str, key: &str, cx: &mut VisualTestContext) {
        drag_tool("Board", point(px(700.), px(620.)), cx);
        cx.simulate_input(typed);
        keys(key, cx);
    }

    #[gpui_kit::test]
    fn a_new_board_gets_a_look_with_its_first_name(cx: &mut TestAppContext) {
        let (dir, boards, cx) = open(cx);
        new_board("M\u{fa}sica", "enter", cx);
        let look = look_of(&dir, "musica");
        assert_eq!(look.0.as_deref(), Some("music-notes"));
        assert!(look.1.is_some());
        let named = layout(&dir);

        keys("secondary-z", cx);
        assert_eq!(look_of(&dir, "untitled"), (None, None));
        keys("secondary-y", cx);
        assert_eq!(layout(&dir), named);

        click_board_name(&boards, "musica", cx);
        wait_for_double_click(cx);
        cx.simulate_input("Food");
        keys("enter", cx);
        assert_eq!(look_of(&dir, "food"), look);
    }

    #[gpui_kit::test]
    fn only_escape_leaves_a_new_board_without_a_look(cx: &mut TestAppContext) {
        let (dir, boards, cx) = open(cx);
        drag_tool("Board", point(px(700.), px(620.)), cx);
        let created = layout(&dir);
        keys("enter", cx);
        let look = look_of(&dir, "untitled");
        assert!(look.0.is_some() && look.1.is_some());
        keys("secondary-z", cx);
        assert_eq!(layout(&dir), created);
        keys("secondary-z", cx);
        assert!(!dir.path().join("untitled").exists());

        new_board("what", "escape", cx);
        assert_eq!(look_of(&dir, "untitled"), (None, None));
        click_board_name(&boards, "untitled", cx);
        wait_for_double_click(cx);
        cx.simulate_input("Food");
        keys("enter", cx);
        assert_eq!(look_of(&dir, "food"), (None, None));
    }

    #[gpui_kit::test]
    fn a_refused_first_name_can_be_tried_again(cx: &mut TestAppContext) {
        let (dir, boards, cx) = open(cx);
        drag_tool("Board", point(px(700.), px(620.)), cx);
        let inside = dir.path().join("untitled/board.json");
        let whole = fs::read(&inside).unwrap();
        fs::write(&inside, "{").unwrap();
        cx.simulate_input("Menu");
        keys("enter", cx);
        assert!(notice(&boards, cx).unwrap().contains("damaged"));
        assert_eq!(look_of(&dir, "untitled"), (None, None));
        fs::write(&inside, whole).unwrap();
        click_board_name(&boards, "untitled", cx);
        wait_for_double_click(cx);
        cx.simulate_input("Food");
        keys("enter", cx);
        assert_eq!(look_of(&dir, "food").0.as_deref(), Some("fork-knife"));
    }

    #[gpui_kit::test]
    fn a_renamed_board_keeps_what_was_open_inside(cx: &mut TestAppContext) {
        let (dir, boards, cx) = open(cx);
        enter(&boards, "Menu", cx);
        let drinks = spot(&boards, "Drinks.md", cx);
        go_home(cx);
        settle(cx);

        click_board_name(&boards, "Menu", cx);
        wait_for_double_click(cx);
        cx.simulate_input("ignored");
        settle(cx);
        assert!(dir.path().join("Menu").exists());

        click_board_name(&boards, "Menu", cx);
        wait_for_double_click(cx);
        cx.simulate_input("Food");
        cx.simulate_click(point(px(1000.), px(690.)), Modifiers::default());
        settle(cx);
        drag(&boards, "food", (20., 0.), cx);
        settle(cx);
        assert!(names(&boards, cx).contains(&"food".into()));
        assert!(dir.path().join("food/Drinks.md").exists());

        enter(&boards, "food", cx);
        drag(&boards, "Drinks.md", (30., 10.), cx);
        enter(&boards, "Drinks.md", cx);
        cx.simulate_input("cold ");
        go_home(cx);
        settle(cx);
        let inside = dir.path().join("food");
        assert_eq!(
            board::read(&inside).unwrap()[0].position,
            Some((drinks.0 + 30., drinks.1 + 10.))
        );
        let text = fs::read_to_string(inside.join("Drinks.md")).unwrap();
        assert!(text.contains("cold "));
        assert!(!dir.path().join("Menu").exists());
    }

    #[gpui_kit::test]
    fn a_board_takes_any_title(cx: &mut TestAppContext) {
        let (dir, boards, cx) = open(cx);
        fs::write(dir.path().join("Way.shortcut"), "Board=Menu\n").unwrap();
        for (folder, typed, next) in [
            ("Menu", "a/b: ¿what?", "a-b-what"),
            ("a-b-what", "Welcome", "welcome"),
            ("welcome", "???", "board"),
        ] {
            for _ in 0..2 {
                click_board_name(&boards, folder, cx);
            }
            wait_for_double_click(cx);
            cx.simulate_input(typed);
            keys("enter", cx);
            assert_eq!(notice(&boards, cx), None);
            assert!(names(&boards, cx).contains(&next.into()));
            let cards = board::read(dir.path()).unwrap();
            let card = cards.iter().find(|card| card.name == next).unwrap();
            assert_eq!(card.title(), typed);
        }
        let way = || fs::read_to_string(dir.path().join("Way.shortcut")).unwrap();
        assert_eq!(way(), "Board=board\n");
        keys("secondary-z", cx);
        keys("secondary-z", cx);
        keys("secondary-z", cx);
        assert!(dir.path().join("Menu/Drinks.md").exists());
        assert!(names(&boards, cx).contains(&"Menu".into()));
        assert_eq!(way(), "Board=Menu\n");
    }

    #[gpui_kit::test]
    fn the_selected_card_goes_to_the_trash_with_its_last_changes(cx: &mut TestAppContext) {
        let (dir, boards, cx) = open(cx);
        let before = spot(&boards, "Welcome.md", cx);
        enter(&boards, "Welcome.md", cx);
        cx.simulate_input("last ");
        cx.simulate_keystrokes("backspace escape");
        drag(&boards, "Welcome.md", (40., 0.), cx);
        cx.simulate_keystrokes("delete");
        assert!(!names(&boards, cx).contains(&"Welcome.md".into()));
        go_home(cx);
        settle(cx);

        assert!(!names(&boards, cx).contains(&"Welcome.md".into()));
        assert!(!dir.path().join("Welcome.md").exists());
        let trashed = board::read_trash(dir.path()).unwrap();
        assert!(
            matches!(&trashed[0].card.content, board::Content::Note(text) if text.contains("last"))
        );
        board::restore(dir.path(), &trashed[0].id).unwrap();
        let cards = board::read(dir.path()).unwrap();
        let card = cards.iter().find(|card| card.name == "Welcome.md").unwrap();
        assert_eq!(card.position, Some((before.0 + 40., before.1)));
    }

    #[gpui_kit::test]
    fn deleting_needs_a_selected_card(cx: &mut TestAppContext) {
        let (dir, boards, cx) = open(cx);
        let before = names(&boards, cx);
        cx.simulate_keystrokes("delete");
        click_board_name(&boards, "Menu", cx);
        cx.simulate_keystrokes("escape delete");
        click_board_name(&boards, "Menu", cx);
        cx.simulate_click(point(px(1000.), px(690.)), Modifiers::default());
        cx.simulate_keystrokes("backspace");
        settle(cx);
        assert_eq!(names(&boards, cx), before);

        fs::write(dir.path().join(".mosa/trash"), "in the way").unwrap();
        click_board_name(&boards, "Menu", cx);
        cx.simulate_keystrokes("delete");
        settle(cx);
        assert!(names(&boards, cx).contains(&"Menu".into()));
        assert!(dir.path().join("Menu/Drinks.md").exists());
    }

    #[gpui_kit::test]
    fn a_deleted_board_is_not_confused_with_a_new_one(cx: &mut TestAppContext) {
        let (dir, boards, cx) = open(cx);
        enter(&boards, "Menu", cx);
        click_card(&boards, "Drinks.md", cx);
        cx.simulate_keystrokes("delete");
        settle(cx);
        let path = board::read_trash(dir.path()).unwrap()[0].path.clone();
        assert_eq!(path, ["Menu"]);
        go_home(cx);
        settle(cx);
        click_board_name(&boards, "Menu", cx);
        cx.simulate_keystrokes("delete");
        settle(cx);
        boards.read_with(cx, |boards, _| assert_eq!(boards.visited.len(), 1));
    }

    fn delete(boards: &Entity<Boards>, name: &str, cx: &mut VisualTestContext) {
        click_card(boards, name, cx);
        cx.simulate_keystrokes("delete");
        settle(cx);
    }

    fn click(id: impl Into<ElementId>, cx: &mut VisualTestContext) {
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.click(id, cx);
        });
        settle(cx);
    }

    fn menu(dir: &TempDir) -> board::Card {
        let mut cards = board::read(dir.path()).unwrap().into_iter();
        cards.find(|card| card.name == "Menu").unwrap()
    }

    fn look_of_menu(dir: &TempDir) -> (Option<u32>, Option<String>) {
        let place = board::Place::of(&menu(dir));
        (place.color, place.icon)
    }

    #[gpui_kit::test]
    fn a_board_takes_a_color_and_an_icon_and_they_are_undone(cx: &mut TestAppContext) {
        let (dir, boards, cx) = open(cx);
        let before = look_of_menu(&dir);
        select(&boards, &["Menu"], cx);
        use_tool("Color", cx);
        press("Teal", cx);
        assert_eq!(look_of_menu(&dir), (Some(0x62dbc8), before.1.clone()));

        use_tool("Icon", cx);
        press("text:MEN", cx);
        assert_eq!(look_of_menu(&dir).1.as_deref(), Some("text:MEN"));
        press("Letters & numbers", cx);
        press("text:7", cx);
        assert_eq!(look_of_menu(&dir).1.as_deref(), Some("text:7"));
        use_tool("Icon", cx);
        use_tool("Icon", cx);
        cx.simulate_input("stew");
        press("cooking-pot", cx);
        let after = (Some(0x62dbc8), Some("cooking-pot".into()));
        assert_eq!(look_of_menu(&dir), after);

        for _ in 0..4 {
            keys("secondary-z", cx);
        }
        assert_eq!(look_of_menu(&dir), before);
        for _ in 0..4 {
            keys("secondary-y", cx);
        }
        assert_eq!(look_of_menu(&dir), after);
    }

    #[gpui_kit::test]
    fn a_cover_is_set_removed_and_undone(cx: &mut TestAppContext) {
        let (dir, boards, cx) = open(cx);
        let outside = tempfile::tempdir().unwrap();
        let photo = outside.path().join("Photo.PNG");
        image::RgbImage::new(90, 30).save(&photo).unwrap();
        let cover = || match menu(&dir).content {
            board::Content::Board(board) => board.cover.map(|cover| cover.file),
            _ => None,
        };
        let png = Some(".portada.png".to_string());
        let pick = |file: PathBuf, cx: &mut VisualTestContext| {
            use_tool("Icon", cx);
            press("Upload an image", cx);
            press("Upload image", cx);
            cx.simulate_path_prompt_response(|_| Some(vec![file]));
            settle(cx);
        };
        select(&boards, &["Menu"], cx);
        pick(photo.clone(), cx);
        assert_eq!(cover(), png);
        assert!(has_tool("Remove image", cx));
        use_tool("Icon", cx);

        let text = outside.path().join("Text.png");
        fs::write(&text, "text").unwrap();
        let notice = |cx: &mut VisualTestContext| {
            boards.read_with(cx, |boards, cx| match &boards.page {
                Page::Board(canvas) => canvas.read(cx).notice(),
                Page::Problem(_) => None,
            })
        };
        pick(text, cx);
        assert_eq!(cover(), png);
        assert!(notice(cx).unwrap().contains("Text.png"));
        use_tool("Icon", cx);
        pick(photo.clone(), cx);
        assert_eq!(notice(cx), None);

        keys("secondary-z", cx);
        assert_eq!(cover(), None);
        keys("secondary-y", cx);
        assert_eq!(cover(), png);
        press("Remove image", cx);
        assert_eq!(cover(), None);
        assert!(!has_tool("Remove image", cx));
        keys("secondary-z", cx);
        assert_eq!(cover(), png);
        let saved = fs::read(dir.path().join("Menu/.portada.png")).unwrap();
        assert_eq!(saved, fs::read(&photo).unwrap());
        keys("secondary-z", cx);
        assert_eq!(cover(), None);
        keys("secondary-y", cx);
        assert_eq!(cover(), png);

        fs::write(dir.path().join("Menu/.portada.png"), "theirs").unwrap();
        keys("secondary-z", cx);
        let left = fs::read(dir.path().join("Menu/.portada.png")).unwrap();
        assert_eq!(left, b"theirs");
        assert!(fs::exists(&photo).unwrap());
    }

    #[gpui_kit::test]
    fn the_path_shows_the_look_of_each_board(cx: &mut TestAppContext) {
        let (dir, boards, cx) = open(cx);
        let crumbs = |cx: &mut VisualTestContext| {
            boards.read_with(cx, |boards, cx| {
                let crumbs = boards.crumbs(1.0, cx).into_iter().flatten();
                let look = |crumb: Crumb| (crumb.color, crumb.want.is_some());
                crumbs.map(look).collect::<Vec<_>>()
            })
        };
        assert!(crumbs(cx).is_empty());
        select(&boards, &["Menu"], cx);
        use_tool("Color", cx);
        press("Teal", cx);
        fs::create_dir(dir.path().join("Menu/Deep")).unwrap();
        write_position(&dir.path().join("Menu"), "Deep", 400);
        let cover = dir.path().join("Menu/Deep/.portada.png");
        image::RgbImage::new(30, 30).save(cover).unwrap();
        enter(&boards, "Menu", cx);
        assert_eq!(crumbs(cx), [(0x62dbc8, false)]);
        enter(&boards, "Deep", cx);
        assert_eq!(crumbs(cx), [(0x62dbc8, false), (0xa6dba0, true)]);
    }

    #[gpui_kit::test]
    fn the_look_of_a_line_changes_from_the_toolbar(cx: &mut TestAppContext) {
        let (dir, boards, cx) = open(cx);
        let at = boards.read_with(cx, |boards, cx| match &boards.page {
            Page::Board(canvas) => canvas.read(cx).line_middle("line-1"),
            Page::Problem(_) => panic!("the board is not open"),
        });
        cx.simulate_mouse_move(at, None, Modifiers::default());
        cx.simulate_click(at, Modifiers::default());
        settle(cx);
        for tool in ["Start", "End", "Dashed", "Weight"] {
            use_tool(tool, cx);
        }
        press("Thick", cx);
        use_tool("Color", cx);
        press("Red", cx);
        use_tool("More options", cx);
        press("Lock Position", cx);
        let line = || board::open(dir.path(), &[]).unwrap().lines.remove(0);
        let changed = line();
        assert_eq!(changed.arrow, board::Arrow::Start);
        assert_eq!(changed.weight, board::Weight::Thick);
        assert_eq!(changed.color, Some(0xff5757));
        assert!(changed.is_dashed && changed.is_locked);
        use_tool("More options", cx);
        press("Unlock Position", cx);
        assert!(!line().is_locked);
        for _ in 0..7 {
            cx.simulate_keystrokes("secondary-z");
            settle(cx);
        }
        let example = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/Garden Party");
        assert_eq!(line(), board::open(&example, &[]).unwrap().lines[0]);
    }

    #[gpui_kit::test]
    fn only_boards_take_an_icon(cx: &mut TestAppContext) {
        let (_dir, boards, cx) = open(cx);
        select(&boards, &["Menu"], cx);
        use_tool("Icon", cx);
        assert!(has_tool("Recommended", cx));
        keys("escape", cx);
        assert!(!has_tool("Recommended", cx) && has_tool("Icon", cx));
        select(&boards, &["Menu", "Welcome.md"], cx);
        assert!(!has_tool("Icon", cx) && has_tool("Color", cx));
        select(&boards, &["Welcome.md"], cx);
        assert!(!has_tool("Icon", cx));
    }

    #[gpui_kit::test]
    fn the_trash_gives_a_board_back_to_its_place(cx: &mut TestAppContext) {
        let (dir, boards, cx) = open(cx);
        let menu = spot(&boards, "Menu", cx);
        delete(&boards, "Menu", cx);
        click("Trash", cx);
        click(("restore", 0usize), cx);
        assert_eq!(spot(&boards, "Menu", cx), menu);
        assert!(dir.path().join("Menu/Drinks.md").exists());
        assert!(boards.read_with(cx, |boards, _| boards.trash.is_some()));

        cx.simulate_click(point(px(1000.), px(690.)), Modifiers::default());
        assert!(boards.read_with(cx, |boards, _| boards.trash.is_none()));
        enter(&boards, "Menu", cx);
        assert_eq!(names(&boards, cx), ["Drinks.md"]);
    }

    #[gpui_kit::test]
    fn deleting_forever_asks_first(cx: &mut TestAppContext) {
        let (dir, boards, cx) = open(cx);
        for name in ["Rain plan.md", "Welcome.md", "Menu"] {
            delete(&boards, name, cx);
        }
        let count = || board::read_trash(dir.path()).unwrap().len();
        click("Trash", cx);
        click(("delete-forever", 0usize), cx);
        assert_eq!(count(), 3);
        click("cancel", cx);
        assert_eq!(count(), 3);
        click(("delete-forever", 0usize), cx);
        click("ok", cx);
        let left = board::read_trash(dir.path()).unwrap();
        assert!(left.iter().all(|it| it.card.name != "Menu") && left.len() == 2);
        cx.executor()
            .advance_clock(std::time::Duration::from_secs(1));
        settle(cx);
        click("empty-trash", cx);
        assert_eq!(count(), 2);
        click("ok", cx);
        assert_eq!(count(), 0);
        assert!(boards.read_with(cx, |boards, _| boards.trash.is_some()));
    }

    #[gpui_kit::test]
    fn the_view_menu_chooses_the_theme(cx: &mut TestAppContext) {
        let (_dir, boards, cx) = open(cx);
        cx.update(|_, cx| theme::init(None, cx));
        let before = shown(&boards, cx);
        click("view", cx);
        for (id, choice) in [
            ("Dark", Choice::Dark),
            ("Light", Choice::Light),
            ("System", Choice::System),
        ] {
            click(id, cx);
            assert_eq!(cx.update(|_, cx| theme::choice(cx)), choice);
            let is_dark = cx.update(|_, cx| cx.theme().is_dark());
            assert_eq!(is_dark, choice == Choice::Dark);
        }
        cx.simulate_keystrokes("escape");
        settle(cx);
        assert!(cx.update(|window, _| window.try_find("Dark").is_none()));
        assert_eq!(shown(&boards, cx), before);
    }

    #[gpui_kit::test]
    fn the_view_menu_zooms_the_board(cx: &mut TestAppContext) {
        let (dir, boards, cx) = open(cx);
        let layout = || fs::read(dir.path().join("board.json")).ok();
        let before = layout();
        let zoom = |cx: &mut VisualTestContext| (shown(&boards, cx).0.zoom * 100.0).round();
        click("view", cx);
        click("zoom-in", cx);
        assert_eq!(zoom(cx), 120.0);
        click("zoom-out", cx);
        click("zoom-out", cx);
        assert_eq!(zoom(cx), 83.0);
        click("full-size", cx);
        assert_eq!(zoom(cx), 100.0);

        let track = |cx: &mut VisualTestContext| {
            cx.update(|window, cx| {
                window.render_frame(cx);
                let less = window.find("zoom-out").bounds();
                let more = window.find("zoom-in").bounds();
                let label = window.find("full-size").bounds();
                let y = label.bottom() + px(12.);
                (
                    point(less.right() + px(4.), y),
                    point(more.left() - px(4.), y),
                )
            })
        };
        let (from, to) = track(cx);
        let at = |share: f32| from + (to - from) * share;
        cx.simulate_mouse_down(at(0.5), MouseButton::Left, Modifiers::default());
        settle(cx);
        assert!((110.0..=115.0).contains(&zoom(cx)), "{}", zoom(cx));
        cx.simulate_mouse_move(at(0.45), MouseButton::Left, Modifiers::default());
        for (share, percent) in [(0.02, 30.0), (0.98, 195.0), (1.5, 200.0), (-0.5, 25.0)] {
            cx.simulate_mouse_move(at(share), MouseButton::Left, Modifiers::default());
            settle(cx);
            assert!((zoom(cx) - percent).abs() <= 5.0, "{share} {}", zoom(cx));
        }
        cx.simulate_mouse_up(at(-0.5), MouseButton::Left, Modifiers::default());
        settle(cx);
        assert_eq!(zoom(cx), 25.0);
        cx.simulate_keystrokes("right right");
        settle(cx);
        assert_eq!(zoom(cx), 35.0);

        cx.simulate_event(ScrollEvent {
            position: point(px(300.), px(600.)),
            delta: ScrollDelta::Pixels(point(px(0.), px(300.))),
            modifiers: Modifiers::control(),
            ..Default::default()
        });
        cx.simulate_modifiers_change(Modifiers::default());
        settle(cx);
        assert_eq!(zoom(cx), 86.0);
        cx.simulate_keystrokes("right");
        settle(cx);
        assert_eq!(zoom(cx), 90.0);

        click("scale-to-fit", cx);
        let fitted = shown(&boards, cx).0;
        assert_ne!(fitted.zoom, 0.9);
        assert!(cx.update(|window, _| window.try_find("zoom-in").is_some()));
        assert_eq!(layout(), before);
        assert!(!boards.read_with(cx, |boards, cx| match &boards.page {
            Page::Board(canvas) => canvas.read(cx).can_travel(Way::Undo),
            Page::Problem(_) => true,
        }));
        cx.simulate_keystrokes("escape");
        settle(cx);
        assert!(cx.update(|window, _| window.try_find("zoom-in").is_none()));
    }

    #[gpui_kit::test]
    fn switching_the_theme_keeps_what_is_being_written(cx: &mut TestAppContext) {
        let (dir, boards, cx) = open(cx);
        cx.update(|_, cx| theme::init(None, cx));
        double_click(&boards, "Guest list.md", cx);
        settle(cx);
        cx.simulate_input("one ");
        cx.simulate_keystrokes("ctrl-shift-d");
        settle(cx);
        assert!(cx.update(|_, cx| cx.theme().is_dark()));
        cx.simulate_input("two ");
        cx.simulate_click(point(px(1000.), px(690.)), Modifiers::default());
        settle(cx);
        let text = fs::read_to_string(dir.path().join("Guest list.md")).unwrap();
        assert!(text.contains("one two "));
    }

    #[gpui_kit::test]
    fn the_trash_closes_with_its_button_and_escape(cx: &mut TestAppContext) {
        let (_dir, boards, cx) = open(cx);
        let is_open =
            |cx: &mut VisualTestContext| boards.read_with(cx, |boards, _| boards.trash.is_some());
        click("Trash", cx);
        assert!(is_open(cx));
        click("Trash", cx);
        assert!(!is_open(cx));
        click("Trash", cx);
        cx.simulate_keystrokes("escape");
        assert!(!is_open(cx));
        enter(&boards, "Menu", cx);
        click("Trash", cx);
        go_home(cx);
        assert!(!is_open(cx));
    }

    #[gpui_kit::test]
    fn a_zoomed_board_places_and_names_at_its_own_size(cx: &mut TestAppContext) {
        let (_dir, boards, cx) = open(cx);
        cx.simulate_event(ScrollEvent {
            position: point(px(300.), px(300.)),
            delta: ScrollDelta::Pixels(point(px(0.), px(-150.))),
            modifiers: Modifiers {
                control: true,
                ..Default::default()
            },
            ..Default::default()
        });
        let (view, _) = shown(&boards, cx);
        assert!(view.zoom < 0.8);
        drag_tool("Board", point(px(700.), px(620.)), cx);
        let expected = view.to_canvas(Spot {
            x: 700. - 73.,
            y: 620. - 80.,
        });
        let expected = ((expected.x - 72.).round(), (expected.y - 40.).round());
        assert_eq!(spot(&boards, "untitled", cx), expected);

        let height = cx.update(|window, _| window.find("board-name").bounds().size.height);
        let line = 20. * view.zoom as f32;
        assert!((f32::from(height) - line).abs() < 1., "{height:?} {line}");
    }

    #[gpui_kit::test]
    fn a_long_name_is_shown_and_edited_whole(cx: &mut TestAppContext) {
        let (dir, boards, cx) = open(cx);
        let long = "Menu for the summer garden party";
        let folder = long.to_lowercase().replace(' ', "-");
        let start = |boards: &Entity<Boards>, name: &str, x: f32, cx: &mut VisualTestContext| {
            for _ in 0..2 {
                let at = grip(boards, name, cx) + point(px(x - 62.), px(54.));
                cx.simulate_click(at, Modifiers::default());
                settle(cx);
                wait_for_double_click(cx);
            }
        };
        let field = |cx: &mut VisualTestContext| {
            cx.update(|window, cx| {
                window.render_frame(cx);
                window.find("board-name").bounds()
            })
        };
        start(&boards, "Menu", 62., cx);
        let short = field(cx);
        cx.simulate_input(long);
        let whole = field(cx);
        assert!(short.size.width < px(144.) && whole.size.width > px(144.));
        assert!((whole.center().x - short.center().x).abs() < px(1.));
        cx.simulate_keystrokes("enter");
        settle(cx);
        assert!(dir.path().join(&folder).is_dir());

        cx.simulate_click(point(px(1000.), px(690.)), Modifiers::default());
        settle(cx);
        start(&boards, &folder, 144., cx);
        assert_eq!(field(cx).size.width, whole.size.width);
    }

    fn layout(dir: &TempDir) -> String {
        fs::read_to_string(dir.path().join("board.json")).unwrap()
    }

    fn keys(keys: &str, cx: &mut VisualTestContext) {
        cx.simulate_keystrokes(keys);
        settle(cx);
    }

    fn notice(boards: &Entity<Boards>, cx: &mut VisualTestContext) -> Option<SharedString> {
        boards.read_with(cx, |boards, cx| match &boards.page {
            Page::Board(canvas) => canvas.read(cx).notice(),
            Page::Problem(problem) => panic!("{problem}"),
        })
    }

    #[gpui_kit::test]
    fn undoing_leaves_the_board_as_it_was(cx: &mut TestAppContext) {
        let (dir, boards, cx) = open(cx);
        let mut seen = vec![(layout(&dir), shown(&boards, cx))];
        let after = |cx: &mut VisualTestContext| {
            settle(cx);
            (layout(&dir), shown(&boards, cx))
        };
        drag(&boards, "Welcome.md", (40., 15.), cx);
        seen.push(after(cx));
        let corner = grip(&boards, "Guest list.md", cx) + point(px(289.), px(40.));
        cx.update(|window, cx| window.drag(corner, corner + point(px(-50.), px(0.)), cx));
        seen.push(after(cx));
        delete(&boards, "Menu", cx);
        seen.push(after(cx));
        assert!(seen.windows(2).all(|pair| pair[0].0 != pair[1].0));

        for one_by_one in [true, false] {
            if one_by_one {
                for state in seen.iter().rev().skip(1) {
                    keys("secondary-z", cx);
                    assert_eq!(&after(cx), state);
                }
                for state in seen.iter().skip(1) {
                    keys("secondary-shift-z", cx);
                    assert_eq!(&after(cx), state);
                }
            } else {
                keys("secondary-z secondary-z secondary-z", cx);
                assert_eq!(after(cx), seen[0]);
            }
        }
        assert!(dir.path().join("Menu/Drinks.md").exists());
        assert!(board::read_trash(dir.path()).unwrap().is_empty());
        assert_eq!(notice(&boards, cx), None);
    }

    #[gpui_kit::test]
    fn several_deleted_cards_come_back_together(cx: &mut TestAppContext) {
        let (dir, boards, cx) = open(cx);
        let before = (layout(&dir), shown(&boards, cx));
        click_card(&boards, "Rain plan.md", cx);
        keys("secondary-a delete", cx);
        assert!(names(&boards, cx).is_empty());
        keys("secondary-z", cx);
        assert_eq!((layout(&dir), shown(&boards, cx)), before);
        keys("secondary-y", cx);
        assert!(names(&boards, cx).is_empty());
        assert_eq!(board::read_trash(dir.path()).unwrap().len(), 7);
    }

    #[gpui_kit::test]
    fn a_copy_keeps_the_text_of_a_deleted_note_until_it_is_undone(cx: &mut TestAppContext) {
        let (dir, boards, cx) = open(cx);
        fs::write(dir.path().join("Twin.synced"), "Note=Welcome.md\n").unwrap();
        let look_again = |cx: &mut VisualTestContext| {
            enter(&boards, "Menu", cx);
            go_home(cx);
            settle(cx);
        };
        let read = |name: &str| fs::read_to_string(dir.path().join(name)).unwrap();
        let text = read("Welcome.md");
        look_again(cx);
        let before = names(&boards, cx);
        click_card(&boards, "Welcome.md", cx);
        for key in ["delete", "secondary-shift-z"] {
            keys(key, cx);
            assert_eq!(read("Twin.md"), text);
            assert!(!dir.path().join("Welcome.md").exists());

            keys("secondary-z", cx);
            assert_eq!(read("Welcome.md"), text);
            assert_eq!(read("Twin.synced"), "Note=Welcome.md\n");
            assert_eq!(notice(&boards, cx), None);
        }
        look_again(cx);
        assert_eq!(names(&boards, cx), before);

        click_card(&boards, "Welcome.md", cx);
        keys("delete", cx);
        look_again(cx);
        assert!(names(&boards, cx).contains(&"Twin.md".into()));
    }

    #[gpui_kit::test]
    fn the_text_of_an_undone_note_is_in_the_trash(cx: &mut TestAppContext) {
        let (dir, boards, cx) = open(cx);
        let before = layout(&dir);
        drag_tool("Note", point(px(700.), px(620.)), cx);
        cx.simulate_input("Do not lose me");
        keys("escape", cx);
        let created = layout(&dir);
        keys("secondary-z", cx);
        assert_eq!(layout(&dir), before);
        assert!(!names(&boards, cx).contains(&"Note.md".into()));
        let trashed = board::read_trash(dir.path()).unwrap();
        assert_eq!(
            trashed[0].card.content,
            board::Content::Note("Do not lose me".into())
        );
        keys("secondary-shift-z", cx);
        assert_eq!(layout(&dir), created);
        let text = fs::read_to_string(dir.path().join("Note.md")).unwrap();
        assert_eq!(text, "Do not lose me");
        assert!(names(&boards, cx).contains(&"Note.md".into()));
    }

    #[gpui_kit::test]
    fn a_new_board_and_its_name_are_undone_in_order(cx: &mut TestAppContext) {
        let (dir, boards, cx) = open(cx);
        let before = layout(&dir);
        drag_tool("Board", point(px(700.), px(620.)), cx);
        cx.simulate_input("Food");
        keys("enter", cx);
        drag(&boards, "food", (30., 0.), cx);
        settle(cx);
        let after = layout(&dir);
        cx.simulate_keystrokes("secondary-z secondary-z");
        settle(cx);
        assert!(dir.path().join("untitled").is_dir() && !dir.path().join("food").exists());
        keys("secondary-z", cx);
        assert_eq!(layout(&dir), before);
        assert!(!dir.path().join("untitled").exists());
        keys("secondary-y secondary-y secondary-y", cx);
        assert_eq!(layout(&dir), after);
        assert!(names(&boards, cx).contains(&"food".into()));
        enter(&boards, "food", cx);
        assert_eq!(path(&boards, cx), "food");
    }

    #[gpui_kit::test]
    fn what_cannot_be_undone_is_told_and_the_rest_still_can(cx: &mut TestAppContext) {
        let (dir, boards, cx) = open(cx);
        let start = spot(&boards, "Menu", cx);
        drag(&boards, "Menu", (30., 0.), cx);
        click_board_name(&boards, "Menu", cx);
        click_board_name(&boards, "Menu", cx);
        wait_for_double_click(cx);
        cx.simulate_input("Food");
        keys("enter", cx);
        fs::write(dir.path().join("food/board.json"), "{").unwrap();
        keys("secondary-z", cx);
        assert!(notice(&boards, cx).unwrap().contains("damaged"));
        assert!(dir.path().join("food/Drinks.md").exists());
        keys("secondary-z", cx);
        assert_eq!(spot(&boards, "food", cx), start);
        assert_eq!(notice(&boards, cx), None);
    }

    #[gpui_kit::test]
    fn the_keys_reach_the_first_board_without_a_click(cx: &mut TestAppContext) {
        let (_dir, boards, cx) = open(cx);
        cx.simulate_event(ScrollEvent {
            position: point(px(300.), px(300.)),
            delta: ScrollDelta::Pixels(point(px(0.), px(-150.))),
            modifiers: Modifiers::control(),
            ..Default::default()
        });
        cx.simulate_modifiers_change(Modifiers::default());
        assert!(shown(&boards, cx).0.zoom < 0.8);
        keys("secondary-0", cx);
        assert!((shown(&boards, cx).0.zoom - 1.0).abs() < 1e-9);
    }

    #[gpui_kit::test]
    fn the_keys_reach_a_board_that_was_just_opened(cx: &mut TestAppContext) {
        let (_dir, boards, cx) = open(cx);
        enter(&boards, "Menu", cx);
        keys("secondary-a", cx);
        assert_eq!(selected(&boards, cx)[0], ["Drinks.md"]);
    }

    #[gpui_kit::test]
    fn a_card_whose_name_is_taken_comes_back_with_another(cx: &mut TestAppContext) {
        let (dir, boards, cx) = open(cx);
        let start = spot(&boards, "Welcome.md", cx);
        drag(&boards, "Welcome.md", (30., 0.), cx);
        delete(&boards, "Welcome.md", cx);
        fs::write(dir.path().join("Welcome.md"), "theirs").unwrap();
        keys("secondary-z", cx);
        let name = "Welcome (restored).md";
        assert!(notice(&boards, cx).unwrap().contains(name));
        keys("secondary-z", cx);
        assert_eq!(spot(&boards, name, cx), start);
        let text = fs::read_to_string(dir.path().join("Welcome.md")).unwrap();
        assert_eq!(text, "theirs");
    }

    #[gpui_kit::test]
    fn a_card_restored_from_the_trash_is_not_restored_twice(cx: &mut TestAppContext) {
        let (dir, boards, cx) = open(cx);
        delete(&boards, "Menu", cx);
        click("Trash", cx);
        click(("restore", 0usize), cx);
        let restored = board::open(dir.path(), &[]).unwrap();
        assert!(!restored.lines.iter().any(|line| line.touches("Menu")));
        cx.simulate_click(point(px(1000.), px(690.)), Modifiers::default());
        keys("secondary-z", cx);
        assert!(
            notice(&boards, cx)
                .unwrap()
                .contains("no longer in the trash")
        );
        let undone = board::open(dir.path(), &[]).unwrap();
        assert_eq!(undone.cards, restored.cards);
        assert!(undone.lines.iter().any(|line| line.touches("Menu")));
        let menus = names(&boards, cx);
        assert_eq!(menus.iter().filter(|name| *name == "Menu").count(), 1);
    }

    #[gpui_kit::test]
    fn the_history_ends_when_the_board_is_left(cx: &mut TestAppContext) {
        let (dir, boards, cx) = open(cx);
        drag(&boards, "Welcome.md", (30., 0.), cx);
        settle(cx);
        let moved = layout(&dir);
        enter(&boards, "Menu", cx);
        drag(&boards, "Drinks.md", (30., 0.), cx);
        go_home(cx);
        settle(cx);
        click_card(&boards, "Rain plan.md", cx);
        keys("secondary-z", cx);
        assert_eq!(layout(&dir), moved);
    }

    #[gpui_kit::test]
    fn the_buttons_undo_and_redo(cx: &mut TestAppContext) {
        let (dir, boards, cx) = open(cx);
        let before = layout(&dir);
        click("undo", cx);
        assert_eq!(layout(&dir), before);
        click_board_name(&boards, "Menu", cx);
        click_board_name(&boards, "Menu", cx);
        wait_for_double_click(cx);
        cx.simulate_input("Food");
        keys("enter", cx);
        click("undo", cx);
        assert_eq!(layout(&dir), before);
        assert!(dir.path().join("Menu/Drinks.md").exists());
        click("redo", cx);
        assert!(dir.path().join("Food/Drinks.md").exists());
        click("redo", cx);
        keys("secondary-z", cx);
        assert_eq!(layout(&dir), before);
    }

    #[gpui_kit::test]
    fn the_shortcuts_work_after_closing_the_trash(cx: &mut TestAppContext) {
        let (dir, boards, cx) = open(cx);
        let before = layout(&dir);
        for close in ["escape", "button"] {
            delete(&boards, "Menu", cx);
            click("Trash", cx);
            if close == "escape" {
                keys("escape", cx);
            } else {
                click("Trash", cx);
            }
            keys("secondary-z", cx);
            assert_eq!(layout(&dir), before, "{close}");
        }
    }

    #[gpui_kit::test]
    fn both_redo_shortcuts_work_in_a_note(cx: &mut TestAppContext) {
        let (dir, boards, cx) = open(cx);
        cx.update(|_, cx| windows::init(None, cx));
        let read = || fs::read_to_string(dir.path().join("Welcome.md")).unwrap();
        for redo in ["secondary-shift-z", "secondary-y"] {
            enter(&boards, "Welcome.md", cx);
            let before = read();
            cx.simulate_input("#");
            keys("secondary-z escape", cx);
            assert_eq!(read(), before);
            enter(&boards, "Welcome.md", cx);
            cx.simulate_input("#");
            keys("secondary-z", cx);
            keys(redo, cx);
            keys("escape", cx);
            assert_eq!(read().matches('#').count(), before.matches('#').count() + 1);
        }
    }

    #[gpui_kit::test]
    fn quitting_saves_what_was_just_typed_in_every_window(cx: &mut TestAppContext) {
        let (one, boards, cx) = open(cx);
        enter(&boards, "Welcome.md", cx);
        cx.simulate_input("last words");
        let (two, boards, cx) = open(cx);
        enter(&boards, "Rain plan.md", cx);
        cx.simulate_input("more words");
        let read = |dir: &TempDir, name| fs::read_to_string(dir.path().join(name)).unwrap();
        assert!(!read(&one, "Welcome.md").contains("last words"));
        assert!(!read(&two, "Rain plan.md").contains("more words"));

        cx.quit();
        assert!(read(&one, "Welcome.md").contains("last words"));
        assert!(read(&two, "Rain plan.md").contains("more words"));
    }

    #[gpui_kit::test]
    fn quitting_saves_nothing_after_closing_without_saving(cx: &mut TestAppContext) {
        let (dir, boards, cx) = open(cx);
        enter(&boards, "Welcome.md", cx);
        fs::write(dir.path().join("Welcome.md"), "theirs").unwrap();
        cx.simulate_input("mine");
        assert!(!cx.simulate_close());
        cx.run_until_parked();
        cx.simulate_prompt_answer("Close without saving");
        cx.run_until_parked();
        assert!(cx.windows().is_empty());
        let count = || fs::read_dir(dir.path()).unwrap().count();
        let before = count();

        cx.quit();
        let text = fs::read_to_string(dir.path().join("Welcome.md")).unwrap();
        assert_eq!((&*text, count()), ("theirs", before));
    }

    fn is_searching(boards: &Entity<Boards>, cx: &mut VisualTestContext) -> bool {
        boards.read_with(cx, |boards, _| boards.search.is_some())
    }

    fn found(boards: &Entity<Boards>, cx: &mut VisualTestContext) -> Vec<String> {
        settle(cx);
        boards.read_with(cx, |boards, cx| {
            let search = boards.search.as_ref().unwrap().read(cx);
            search.labels()
        })
    }

    #[gpui_kit::test]
    fn a_search_opens_the_board_of_the_result(cx: &mut TestAppContext) {
        let (_dir, boards, cx) = open(cx);
        keys("secondary-k", cx);
        assert!(is_searching(&boards, cx));
        cx.simulate_input("PINATA");
        assert_eq!(found(&boards, cx), ["Piñata"]);
        keys("escape", cx);
        assert!(!is_searching(&boards, cx));

        keys("secondary-k", cx);
        cx.simulate_input("lemonade");
        assert_eq!(found(&boards, cx), ["Drinks"]);
        keys("enter", cx);
        assert_eq!(path(&boards, cx), "Menu");
        assert!(!is_searching(&boards, cx));

        keys("secondary-k", cx);
        cx.simulate_input("nothing like this");
        assert!(found(&boards, cx).is_empty());
        keys("enter", cx);
        assert!(is_searching(&boards, cx));
    }

    #[gpui_kit::test]
    fn results_are_chosen_with_the_arrows(cx: &mut TestAppContext) {
        let (dir, boards, cx) = open(cx);
        for name in 1..=9 {
            fs::create_dir(dir.path().join(format!("Zebra {name}"))).unwrap();
        }
        keys("secondary-k", cx);
        cx.simulate_input("zebra");
        assert_eq!(found(&boards, cx).len(), 5);
        keys("up down down down down down enter", cx);
        assert_eq!(found(&boards, cx).len(), 9);
        keys("down down down down down up enter", cx);
        assert_eq!(path(&boards, cx), "Zebra 8");
    }

    #[gpui_kit::test]
    fn enter_waits_for_the_results(cx: &mut TestAppContext) {
        let (_dir, boards, cx) = open(cx);
        boards.update_in(cx, |boards, window, cx| boards.open_search(window, cx));
        let search = boards.read_with(cx, |boards, _| boards.search.clone().unwrap());
        cx.update(|window, cx| {
            search.update(cx, |search, cx| {
                search.type_and_enter("lemonade", window, cx)
            });
        });
        settle(cx);
        assert_eq!(path(&boards, cx), "Menu");
    }

    #[gpui_kit::test]
    fn the_search_button_opens_and_closes(cx: &mut TestAppContext) {
        let (_dir, boards, cx) = open(cx);
        click("search", cx);
        assert!(is_searching(&boards, cx));
        click("search", cx);
        assert!(!is_searching(&boards, cx));
        click("search", cx);
        cx.simulate_click(point(px(400.), px(500.)), Modifiers::default());
        assert!(!is_searching(&boards, cx));
    }

    #[gpui_kit::test]
    fn searching_while_writing_saves_the_note(cx: &mut TestAppContext) {
        let (dir, boards, cx) = open(cx);
        double_click(&boards, "Rain plan.md", cx);
        cx.simulate_input("umbrellas");
        keys("secondary-k", cx);
        assert!(!is_editing(&boards, cx) && is_searching(&boards, cx));
        let saved = fs::read_to_string(dir.path().join("Rain plan.md")).unwrap();
        assert!(saved.contains("umbrellas"));
    }

    #[gpui_kit::test]
    fn what_was_just_written_on_disk_is_found(cx: &mut TestAppContext) {
        let (dir, boards, cx) = open(cx);
        cx.executor().allow_parking();
        boards.update_in(cx, |boards, window, cx| boards.watch(window, cx));
        settle(cx);
        keys("secondary-k", cx);
        cx.simulate_input("accordion");
        assert!(found(&boards, cx).is_empty());
        until("the search sees the new note", cx, |cx| {
            fs::write(dir.path().join("Menu/Music.md"), "An accordion").unwrap();
            found(&boards, cx) == ["Music"]
        });
    }

    fn search_and_enter(typed: &str, cx: &mut VisualTestContext) {
        keys("secondary-k", cx);
        cx.simulate_input(typed);
        settle(cx);
        keys("enter", cx);
        for _ in 0..12 {
            cx.update(|window, cx| {
                window.simulate_next_frame(cx);
                window.render_frame(cx);
            });
            settle(cx);
        }
    }

    fn selected(boards: &Entity<Boards>, cx: &mut VisualTestContext) -> [Vec<String>; 3] {
        boards.read_with(cx, |boards, cx| match &boards.page {
            Page::Board(canvas) => canvas.read(cx).chosen(),
            Page::Problem(problem) => panic!("{problem}"),
        })
    }

    fn off_center(boards: &Entity<Boards>, cx: &mut VisualTestContext) -> f64 {
        boards.read_with(cx, |boards, cx| match &boards.page {
            Page::Board(canvas) => canvas.read(cx).off_center(),
            Page::Problem(problem) => panic!("{problem}"),
        })
    }

    fn only(card: &str) -> [Vec<String>; 3] {
        [vec![card.into()], vec![], vec![]]
    }

    #[gpui_kit::test]
    fn the_chosen_result_is_selected_and_in_view(cx: &mut TestAppContext) {
        let (_dir, boards, cx) = open(cx);
        search_and_enter("lemonade", cx);
        assert_eq!(path(&boards, cx), "Menu");
        assert_eq!(selected(&boards, cx), only("Drinks.md"));
        assert!(off_center(&boards, cx) < 1.0);

        for (typed, card) in [
            ("pinata", "Piñata.md"),
            ("number 12", "Guest list.md"),
            ("paper lantern", "Lantern.svg"),
        ] {
            scroll(point(px(300.), px(300.)), -4000., false, cx);
            search_and_enter(typed, cx);
            assert_eq!(path(&boards, cx), "");
            assert_eq!(selected(&boards, cx), only(card));
            assert!(off_center(&boards, cx) < 1.0, "{card}");
        }
        let before = spot(&boards, "Lantern.svg", cx);
        keys("right", cx);
        assert_ne!(spot(&boards, "Lantern.svg", cx), before);

        search_and_enter("same table", cx);
        assert_eq!(
            selected(&boards, cx),
            [vec![], vec![], vec!["line-2".to_string()]]
        );
        assert!(off_center(&boards, cx) < 1.0);
    }

    #[gpui_kit::test]
    fn a_folded_column_opens_for_the_result_and_folds_on_undo(cx: &mut TestAppContext) {
        let (dir, boards, cx) = open(cx);
        let menu = dir.path().join("Menu");
        let column = r#"{"columns": [{"id": "c", "title": "Cold ones", "x": 4000, "y": 3000,
            "collapsed": true, "cards": ["Long.md", "Drinks.md"]}]}"#;
        fs::write(menu.join("board.json"), column).unwrap();
        fs::write(menu.join("Long.md"), "Line\n".repeat(40)).unwrap();
        let is_folded = || board::open(&menu, &[]).unwrap().columns[0].is_collapsed;

        search_and_enter("cold ones", cx);
        assert_eq!(
            selected(&boards, cx),
            [vec![], vec!["c".to_string()], vec![]]
        );
        assert!(off_center(&boards, cx) < 1.0 && is_folded());

        search_and_enter("lemonade", cx);
        assert_eq!(selected(&boards, cx), only("Drinks.md"));
        assert!(off_center(&boards, cx) < 1.0);
        assert!(!is_folded());
        keys("secondary-z", cx);
        assert!(is_folded());
    }

    #[gpui_kit::test]
    fn an_unsorted_card_is_reached_in_the_tray(cx: &mut TestAppContext) {
        let (dir, boards, cx) = open(cx);
        for index in 10..40 {
            fs::write(dir.path().join(format!("New {index}.md")), "Text").unwrap();
        }
        fs::write(dir.path().join("New 39.md"), "An accordion").unwrap();
        let (view, _) = shown(&boards, cx);
        search_and_enter("accordion", cx);
        assert_eq!(selected(&boards, cx), only("New 39.md"));
        assert_eq!(shown(&boards, cx).0, view);
        let is_seen = cx.update(|window, _| {
            let panel = window.find("unsorted-panel").bounds();
            let card = window.find("unsorted-New 39.md").bounds();
            panel.top() <= card.top() && card.bottom() <= panel.bottom()
        });
        assert!(is_seen);
    }

    #[gpui_kit::test]
    fn a_card_written_after_the_board_was_open_is_reached(cx: &mut TestAppContext) {
        let (dir, boards, cx) = open(cx);
        fs::write(dir.path().join("Music.md"), "An accordion").unwrap();
        write_position(dir.path(), "Music.md", 2000);
        search_and_enter("accordion", cx);
        assert_eq!(selected(&boards, cx), only("Music.md"));
        assert!(off_center(&boards, cx) < 1.0);

        keys("secondary-k", cx);
        cx.simulate_input("accordion");
        settle(cx);
        fs::remove_file(dir.path().join("Music.md")).unwrap();
        look(&boards, cx);
        wait(cx);
        keys("enter", cx);
        assert!(notice(&boards, cx).unwrap().contains("no longer"));
    }

    fn places(boards: &Entity<Boards>, cx: &mut VisualTestContext) -> Vec<String> {
        settle(cx);
        boards.read_with(cx, |boards, cx| {
            boards.search.as_ref().unwrap().read(cx).places()
        })
    }

    #[gpui_kit::test]
    fn recent_boards_are_listed_and_remembered(cx: &mut TestAppContext) {
        let (dir, boards, cx) = open(cx);
        let data = tempfile::tempdir().unwrap();
        let file = data.path().join(viewed::FILE);
        fs::create_dir(dir.path().join("Music")).unwrap();
        boards.update(cx, |boards, cx| boards.remember(file.clone(), cx));
        look(&boards, cx);
        wait(cx);
        keys("secondary-k", cx);
        assert!(places(&boards, cx).is_empty());
        keys("escape", cx);

        search_and_enter("music", cx);
        go_home(cx);
        enter(&boards, "Menu", cx);
        keys("secondary-k", cx);
        assert_eq!(places(&boards, cx), ["Menu", "Music"]);
        keys("down enter", cx);
        assert_eq!(path(&boards, cx), "Music");
        let music = vec!["Music".to_string()];
        assert_eq!(viewed::read(&file, dir.path())[0], music);

        go_home(cx);
        fs::remove_dir(dir.path().join("Music")).unwrap();
        keys("secondary-k", cx);
        assert_eq!(places(&boards, cx), ["Menu"]);
    }

    #[gpui_kit::test]
    fn results_are_sorted_as_asked(cx: &mut TestAppContext) {
        let (dir, boards, cx) = open(cx);
        let hour = Duration::from_secs(3600);
        for (index, (board, count)) in [("Old", 2), ("Many", 3), ("New", 1)].iter().enumerate() {
            let folder = dir.path().join(board);
            fs::create_dir(&folder).unwrap();
            for number in 0..*count {
                let path = folder.join(format!("{number}.md"));
                fs::write(&path, "zebra").unwrap();
                let file = fs::File::options().write(true).open(path).unwrap();
                let time = std::time::SystemTime::now() + hour * index as u32;
                file.set_modified(time).unwrap();
            }
        }
        let order = |boards: &Entity<Boards>, cx: &mut VisualTestContext| {
            let mut places = places(boards, cx);
            places.dedup();
            places
        };
        boards.update_in(cx, |boards, window, cx| {
            boards.go(vec!["Old".into()], window, cx)
        });
        settle(cx);
        keys("secondary-k", cx);
        cx.simulate_input("zebra");
        assert_eq!(order(&boards, cx), ["Old", "Many", "New"]);
        for (label, expected) in [
            ("Last modified", ["New", "Many", "Old"]),
            ("Relevance", ["Many", "Old", "New"]),
            ("Last viewed", ["Old", "Many", "New"]),
        ] {
            click("order", cx);
            click(label, cx);
            assert_eq!(order(&boards, cx), expected, "{label}");
        }
        click("order", cx);
        keys("escape", cx);
        assert!(is_searching(&boards, cx));
        keys("escape", cx);
        assert!(!is_searching(&boards, cx));
    }

    #[gpui_kit::test]
    fn a_renamed_board_is_still_recent(cx: &mut TestAppContext) {
        let (dir, boards, cx) = open(cx);
        fs::create_dir(dir.path().join("Menu/Wine")).unwrap();
        for path in [vec!["Menu"], vec!["Menu", "Wine"], vec![]] {
            let path = path.into_iter().map(String::from).collect();
            boards.update_in(cx, |boards, window, cx| boards.go(path, window, cx));
            settle(cx);
        }
        fs::rename(dir.path().join("Menu"), dir.path().join("Food")).unwrap();
        let [before, after] = ["Menu", "Food"].map(|name| dir.path().join(name));
        let renamed = RenamedBoard { before, after };
        boards.update(cx, |boards, cx| boards.follow(&renamed, cx));
        keys("secondary-k", cx);
        assert_eq!(places(&boards, cx), ["Food/Wine", "Food"]);
    }

    fn saved_tags(folder: &Path, name: &str) -> Vec<String> {
        let mut cards = board::read(folder).unwrap().into_iter();
        cards.find(|card| card.name == name).unwrap().tags
    }

    fn tag_states(boards: &Entity<Boards>, cx: &mut VisualTestContext) -> Vec<(String, Toggled)> {
        boards.read_with(cx, |boards, cx| match &boards.open {
            Some(Open::Tags { menu, .. }) => menu.read(cx).states(cx),
            _ => Vec::new(),
        })
    }

    fn read_tags(cx: &mut VisualTestContext) {
        for _ in 0..3 {
            cx.executor().advance_clock(PAUSE);
            settle(cx);
        }
    }

    #[gpui_kit::test]
    fn cards_are_tagged_from_the_toolbar_and_undone(cx: &mut TestAppContext) {
        let (dir, boards, cx) = open(cx);
        select(&boards, &["Guest list.md", "Menu"], cx);
        click("Tags", cx);
        let state = |name: &str, state| (name.to_string(), state);
        assert_eq!(tag_states(&boards, cx), [state("People", Toggled::Mixed)]);
        click("tag People", cx);
        assert_eq!(tag_states(&boards, cx), [state("People", Toggled::True)]);
        cx.simulate_input("  por  aprobar");
        keys("enter", cx);
        cx.simulate_input("PÉOPLE");
        keys("enter", cx);
        for name in ["Guest list.md", "Menu"] {
            assert_eq!(saved_tags(dir.path(), name), ["People", "por aprobar"]);
        }
        read_tags(cx);
        let list = board::list_tags(dir.path()).list;
        assert_eq!(list.len(), 2);
        let shown = boards.read_with(cx, |boards, cx| boards.tags.read(cx).all().to_vec());
        assert_eq!(shown, list);

        click("tag People", cx);
        assert_eq!(saved_tags(dir.path(), "Menu"), ["por aprobar"]);
        keys("escape", cx);
        assert!(tag_states(&boards, cx).is_empty());
        keys("secondary-z secondary-z secondary-z", cx);
        assert_eq!(saved_tags(dir.path(), "Guest list.md"), ["People"]);
        assert!(saved_tags(dir.path(), "Menu").is_empty());
    }

    #[gpui_kit::test]
    fn a_click_on_the_badge_opens_the_tags_of_its_card(cx: &mut TestAppContext) {
        let (dir, boards, cx) = open(cx);
        let badge = |cx: &mut VisualTestContext| {
            boards.read_with(cx, |boards, cx| match &boards.page {
                Page::Board(canvas) => canvas.read(cx).chosen_badge().unwrap().center(),
                Page::Problem(problem) => panic!("{problem}"),
            })
        };
        select(&boards, &["Guest list.md"], cx);
        let at = badge(cx);
        select(&boards, &["Menu"], cx);
        cx.simulate_click(at, Modifiers::default());
        settle(cx);
        assert_eq!(selected(&boards, cx)[0], ["Guest list.md"]);
        assert_eq!(tag_states(&boards, cx).len(), 1);
        click("tag People", cx);
        assert!(saved_tags(dir.path(), "Guest list.md").is_empty());
        assert_eq!(tag_states(&boards, cx).len(), 0);
        cx.simulate_input("Late");
        keys("enter", cx);
        assert_eq!(saved_tags(dir.path(), "Guest list.md"), ["Late"]);
        cx.simulate_click(at, Modifiers::default());
        settle(cx);
        assert!(boards.read_with(cx, |boards, _| boards.open.is_none()));
    }

    #[gpui_kit::test]
    fn a_tag_is_renamed_recolored_and_deleted_in_every_board(cx: &mut TestAppContext) {
        let (dir, boards, cx) = open(cx);
        let menu = dir.path().join("Menu");
        let layout =
            r#"{ "cards": [{ "name": "Drinks.md", "x": 0, "y": 0, "tags": ["people"] }] }"#;
        fs::write(menu.join("board.json"), layout).unwrap();
        let both = || {
            let first = saved_tags(dir.path(), "Guest list.md");
            [first, saved_tags(&menu, "Drinks.md")].map(|tags| tags.join(","))
        };
        let color = |name: &str| {
            let list = board::list_tags(dir.path()).list;
            board::find_tag(&list, name).unwrap().color
        };
        select(&boards, &["Guest list.md", "Welcome.md"], cx);
        click("Tags", cx);
        cx.simulate_input("Late");
        keys("enter", cx);

        click("edit People", cx);
        keys("secondary-a", cx);
        cx.simulate_input("LÁTE");
        keys("enter", cx);
        assert_eq!(both(), ["People,Late", "people"]);
        keys("secondary-a", cx);
        cx.simulate_input("Guests");
        keys("enter", cx);
        assert_eq!(both(), ["Guests,Late", "Guests"]);
        assert_eq!(tag_states(&boards, cx).len(), 2);

        let before = color("Guests");
        click("edit Guests", cx);
        click("Teal", cx);
        assert_eq!(color("Guests"), 0x62dbc8);
        click("delete-tag", cx);
        assert_eq!(both(), ["Late", ""]);
        assert_eq!(tag_states(&boards, cx).len(), 1);

        keys("escape", cx);
        keys("secondary-z", cx);
        assert_eq!(both(), ["Guests,Late", "Guests"]);
        assert_eq!(color("Guests"), 0x62dbc8);
        keys("secondary-z secondary-z", cx);
        assert_eq!(
            (both(), color("People")),
            (["People,Late", "People"].map(String::from), before)
        );
        keys("secondary-y", cx);
        assert_eq!(both(), ["Guests,Late", "Guests"]);

        fs::write(menu.join("board.json"), "{ broken").unwrap();
        keys("secondary-y secondary-y", cx);
        let told = notice(&boards, cx).unwrap();
        assert!(told.contains("Menu"), "{told}");
        assert_eq!(saved_tags(dir.path(), "Guest list.md"), ["Guests", "Late"]);
        fs::write(menu.join("board.json"), layout).unwrap();
        keys("secondary-y", cx);
        assert_eq!(saved_tags(dir.path(), "Guest list.md"), ["Late"]);
    }

    fn saved_comment(folder: &Path, name: &str) -> Option<String> {
        let mut cards = board::read(folder).unwrap().into_iter();
        cards.find(|card| card.name == name).unwrap().comment
    }

    fn is_commenting(boards: &Entity<Boards>, cx: &mut VisualTestContext) -> bool {
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.try_find("comment-field").is_some()
        }) && boards.read_with(cx, |boards, _| boards.open.is_none())
    }

    #[gpui_kit::test]
    fn a_comment_is_written_from_the_toolbar_and_undone(cx: &mut TestAppContext) {
        let (dir, boards, cx) = open(cx);
        let saved = |name: &str| saved_comment(dir.path(), name);
        select(&boards, &["Guest list.md"], cx);
        click("Comment", cx);
        cx.simulate_input("Ask");
        keys("enter", cx);
        cx.simulate_input("Olive ");
        assert!(is_commenting(&boards, cx));
        keys("ctrl-enter", cx);
        assert!(!is_commenting(&boards, cx));
        assert_eq!(saved("Guest list.md").unwrap(), "Ask\nOlive");

        click("Comment", cx);
        cx.simulate_input(" and Bruno");
        keys("escape", cx);
        assert!(!is_commenting(&boards, cx));
        assert_eq!(saved("Guest list.md").unwrap(), "Ask\nOlive");
        click("Comment", cx);
        keys("secondary-a backspace", cx);
        click("Comment", cx);
        assert!(!is_commenting(&boards, cx));
        assert_eq!(saved("Guest list.md"), None);
        keys("secondary-z", cx);
        assert_eq!(saved("Guest list.md").unwrap(), "Ask\nOlive");
        keys("secondary-z", cx);
        assert_eq!(saved("Guest list.md"), None);
        keys("secondary-y", cx);
        assert_eq!(saved("Guest list.md").unwrap(), "Ask\nOlive");

        select(&boards, &["Guest list.md", "Menu"], cx);
        assert!(!has_tool("Comment", cx) && has_tool("Tags", cx));
    }

    #[gpui_kit::test]
    fn a_click_on_the_bubble_edits_the_comment_and_leaving_saves_it(cx: &mut TestAppContext) {
        let (dir, boards, cx) = open(cx);
        let saved = |name: &str| saved_comment(dir.path(), name).unwrap();
        select(&boards, &["Menu"], cx);
        let is_read = |cx: &mut VisualTestContext| {
            settle(cx);
            cx.update(|window, _| window.try_find("comment-text").is_some())
        };
        let bubble = tool("comment", cx);
        cx.simulate_mouse_move(bubble, None, Modifiers::default());
        assert!(is_read(cx));
        let text = tool("comment-text", cx);
        assert!(text.y < bubble.y);
        cx.simulate_mouse_move(text, None, Modifiers::default());
        cx.executor().advance_clock(Duration::from_secs(1));
        assert!(is_read(cx));
        cx.simulate_mouse_move(point(px(700.), px(700.)), None, Modifiers::default());
        cx.executor().advance_clock(Duration::from_secs(1));
        assert!(!is_read(cx));
        click("comment", cx);
        assert!(is_commenting(&boards, cx));
        assert_eq!(selected(&boards, cx)[0], ["Rain plan.md"]);
        click("comment", cx);
        assert!(!is_commenting(&boards, cx));
        assert_eq!(saved("Rain plan.md"), "Ask who has the key");

        click("comment", cx);
        cx.simulate_input(" today");
        cx.simulate_click(point(px(700.), px(700.)), Modifiers::default());
        settle(cx);
        assert!(!is_commenting(&boards, cx));
        assert_eq!(saved("Rain plan.md"), "Ask who has the key today");

        select(&boards, &["Menu"], cx);
        click("Comment", cx);
        cx.simulate_input("Too short");
        enter(&boards, "Menu", cx);
        assert_eq!(saved("Menu"), "Too short");
        go_home(cx);
        settle(cx);
        select(&boards, &["Menu"], cx);
        click("Comment", cx);
        cx.simulate_input("!");
        boards.update_in(cx, |boards, window, cx| boards.close(window, cx));
        cx.run_until_parked();
        assert_eq!(saved("Menu"), "Too short!");
    }

    fn panel(boards: &Entity<Boards>, cx: &mut VisualTestContext) -> Vec<String> {
        boards.read_with(cx, |boards, cx| match &boards.side_panel {
            Some(SidePanel::Tags(panel)) => panel.read(cx).rows(cx),
            Some(SidePanel::Comments(panel)) => panel.read(cx).rows(),
            None => Vec::new(),
        })
    }

    #[gpui_kit::test]
    fn the_panel_takes_to_the_tagged_cards_of_every_board(cx: &mut TestAppContext) {
        let (dir, boards, cx) = open(cx);
        let menu = dir.path().join("Menu");
        let layout = r#"{ "cards": [{ "name": "Drinks.md", "x": 0, "y": 0, "tags": ["people"] }],
            "columns": [{ "id": "c", "x": 900, "y": 0, "cards": [], "tags": ["People", "Idea"] }] }"#;
        fs::write(menu.join("board.json"), layout).unwrap();
        boards.update(cx, |boards, cx| {
            boards.tags.update(cx, |it, cx| it.read(cx))
        });
        read_tags(cx);
        click("browse-tags", cx);
        assert_eq!(panel(&boards, cx), ["Idea 1", "People 3"]);
        click("show People", cx);
        let all = [":Guest list", "Menu:Drinks", "Menu:Untitled"];
        assert_eq!(panel(&boards, cx), all);

        click("card Menu/Drinks.md", cx);
        assert_eq!(path(&boards, cx), "Menu");
        assert_eq!(selected(&boards, cx)[0], ["Drinks.md"]);
        assert_eq!(panel(&boards, cx), all);
        click("column Menu/c", cx);
        assert_eq!(selected(&boards, cx)[1], ["c"]);
        click("card /Guest list.md", cx);
        assert_eq!(path(&boards, cx), "");
        assert_eq!(selected(&boards, cx)[0], ["Guest list.md"]);

        select(&boards, &["Guest list.md"], cx);
        click("Tags", cx);
        boards.update(cx, |boards, cx| boards.tags.update(cx, |_, cx| cx.notify()));
        settle(cx);
        let states: Vec<_> = tag_states(&boards, cx).into_iter().map(|it| it.1).collect();
        assert_eq!(states, [Toggled::False, Toggled::True]);
        click("tag People", cx);
        read_tags(cx);
        assert_eq!(panel(&boards, cx), all[1..]);
        click("edit Idea", cx);
        click("browse-tag", cx);
        assert_eq!(panel(&boards, cx), ["Menu:Untitled"]);
        click("all-tags", cx);
        assert_eq!(panel(&boards, cx), ["Idea 1", "People 2"]);
        click("close-tags", cx);
        assert!(boards.read_with(cx, |boards, _| boards.side_panel.is_none()));
    }

    #[gpui_kit::test]
    fn the_panel_lists_and_filters_the_comments_of_every_board(cx: &mut TestAppContext) {
        let (dir, boards, cx) = open(cx);
        cx.executor().allow_parking();
        boards.update_in(cx, |boards, window, cx| boards.watch(window, cx));
        let rain = ":Rain plan: Ask who has the key";
        click("browse-tags", cx);
        click("browse-comments", cx);
        until("the comments are read", cx, |cx| {
            panel(&boards, cx) == [rain]
        });
        let layout = r#"{ "cards": [{ "name": "Drinks.md", "x": 0, "y": 0, "comment": "¿Más té?" }],
            "columns": [{ "id": "c", "x": 900, "y": 0, "cards": [], "comment": "Too\nlong" }] }"#;
        fs::write(dir.path().join("Menu/board.json"), layout).unwrap();
        let all = [rain, "Menu:Drinks: ¿Más té?", "Menu:Untitled: Too\nlong"];
        until("the new comments", cx, |cx| panel(&boards, cx) == all);

        let filter = |text: &str, cx: &mut VisualTestContext| {
            boards.update_in(cx, |boards, window, cx| match &boards.side_panel {
                Some(SidePanel::Comments(panel)) => {
                    panel.update(cx, |panel, cx| panel.type_text(text, window, cx));
                }
                _ => panic!("the panel is closed"),
            });
            settle(cx);
            panel(&boards, cx)
        };
        assert_eq!(filter(" MAS te", cx), all[1..2]);
        assert_eq!(filter("rain", cx), all[..1]);
        assert!(filter("nothing", cx).is_empty());
        assert_eq!(filter("", cx), all);

        click("card Menu/Drinks.md", cx);
        assert_eq!(path(&boards, cx), "Menu");
        assert_eq!(selected(&boards, cx)[0], ["Drinks.md"]);
        click("column Menu/c", cx);
        assert_eq!(selected(&boards, cx)[1], ["c"]);
        click("close-comments", cx);
        assert!(boards.read_with(cx, |boards, _| boards.side_panel.is_none()));
    }

    #[gpui_kit::test]
    fn the_panel_follows_what_is_written_and_undone_here(cx: &mut TestAppContext) {
        let (_dir, boards, cx) = open(cx);
        click("browse-comments", cx);
        assert_eq!(panel(&boards, cx).len(), 1);
        select(&boards, &["Menu"], cx);
        click("Comment", cx);
        cx.simulate_input("Too short");
        keys("ctrl-enter", cx);
        settle(cx);
        assert_eq!(panel(&boards, cx)[0], ":Menu: Too short");
        keys("secondary-z", cx);
        settle(cx);
        assert_eq!(panel(&boards, cx).len(), 1);
    }

    #[gpui_kit::test]
    fn a_tag_written_by_another_program_shows_up_in_the_panel(cx: &mut TestAppContext) {
        let (dir, boards, cx) = open(cx);
        cx.executor().allow_parking();
        boards.update_in(cx, |boards, window, cx| boards.watch(window, cx));
        click("browse-tags", cx);
        until("the tags are read", cx, |cx| {
            panel(&boards, cx) == ["People 1"]
        });
        let file = dir.path().join("board.json");
        let layout = fs::read_to_string(&file).unwrap();
        fs::write(
            &file,
            layout.replace("\"People\"", "\"People\", \"Propuesta\""),
        )
        .unwrap();
        until("the new tag", cx, |cx| {
            panel(&boards, cx) == ["People 1", "Propuesta 1"]
        });
        fs::write(dir.path().join(".mosa/tags.json"), "{ broken").unwrap();
        until("the damaged file is reported", cx, |cx| {
            boards.read_with(cx, |boards, cx| boards.tags.read(cx).problem().is_some())
        });
        let kept = fs::read_to_string(dir.path().join(".mosa/tags.json")).unwrap();
        assert_eq!(kept, "{ broken");
        assert_eq!(panel(&boards, cx), ["People 1", "Propuesta 1"]);
    }
}

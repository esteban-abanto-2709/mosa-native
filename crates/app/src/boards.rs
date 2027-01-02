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
mod tests;

use std::cell::Cell;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::{cmp, mem};

use board::search::{About, Group, Hit, Kind, Marked, Place, Texts, is_long_enough};
use gpui_kit::base::input::{Escape, MoveDown, MoveUp};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::{ActiveTheme, Icon, IconName};
use gpui_kit::prelude::*;
use gpui_kit::*;

use crate::boards::viewed::Viewed;
use crate::boards::{CRUMB, home};
use crate::canvas::{Crumb, count_label};
use crate::i18n::tr;
use crate::images::{Images, Want};
use crate::tags::{TagList, chip};
use crate::theme::{self, palette};
use crate::toolbar;

const WIDTH: Pixels = px(420.);
const SHOWN: usize = 5;
const MOST_ROWS: usize = 200;
const RECENT: usize = 8;

pub enum SearchEvent {
    Pick(Vec<String>, Option<Place>),
    Close,
}

#[derive(Clone, Copy, PartialEq)]
enum Order {
    Viewed,
    Modified,
    Relevance,
}

impl Order {
    const ALL: [Order; 3] = [Order::Viewed, Order::Modified, Order::Relevance];

    fn id(self) -> &'static str {
        match self {
            Order::Viewed => "Last viewed",
            Order::Modified => "Last modified",
            Order::Relevance => "Relevance",
        }
    }

    fn label(self) -> SharedString {
        match self {
            Order::Viewed => tr!("search-last-viewed"),
            Order::Modified => tr!("search-last-modified"),
            Order::Relevance => tr!("search-relevance"),
        }
    }

    fn sort(self, groups: &mut [Group], viewed: &Viewed) {
        groups.sort_by_key(|group| cmp::Reverse(group.hits.len()));
        match self {
            Order::Viewed => groups.sort_by_cached_key(|Group { about, .. }| {
                let place = viewed.iter().position(|path| *path == about.path);
                place.unwrap_or(usize::MAX)
            }),
            Order::Modified => groups.sort_by_key(|group| cmp::Reverse(group.about.modified)),
            Order::Relevance => {}
        }
    }
}

#[derive(Clone, PartialEq)]
enum Row {
    Recent(Vec<String>),
    Hit(Vec<String>, Place),
    More(Vec<String>),
}

pub struct SearchPanel {
    root: PathBuf,
    viewed: Viewed,
    order: Order,
    is_ordering: bool,
    field: Entity<InputState>,
    typed: SharedString,
    texts: Option<Arc<Texts>>,
    reading: Option<Task<()>>,
    is_stale: bool,
    searching: Option<Task<()>>,
    found: Option<Vec<Group>>,
    expanded: HashSet<Vec<String>>,
    chosen: Option<Row>,
    picks_first: bool,
    moved: Rc<Cell<bool>>,
    list: ScrollHandle,
    images: Entity<Images>,
    tags: Entity<TagList>,
    _typing: Subscription,
}

impl EventEmitter<SearchEvent> for SearchPanel {}

impl SearchPanel {
    pub fn new(
        root: PathBuf,
        viewed: Viewed,
        tags: Entity<TagList>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let field = cx.new(|cx| {
            let field = InputState::new(window, cx).placeholder(tr!("search"));
            field.focus(window, cx);
            field
        });
        let typing = cx.subscribe(&field, |this, _, event, cx| match event {
            InputEvent::Change => {
                let typed = this.field.read(cx).value();
                if mem::replace(&mut this.typed, typed.clone()) == typed {
                    return;
                }
                this.found = None;
                this.chosen = None;
                this.picks_first = false;
                this.expanded.clear();
                this.list.set_offset(Point::default());
                this.search(cx);
            }
            InputEvent::PressEnter { .. } => this.enter(cx),
            _ => {}
        });
        let images = cx.new(|_| Images::default());
        cx.observe(&images, |_, _, cx| cx.notify()).detach();
        let mut this = Self {
            root,
            viewed,
            order: Order::Viewed,
            is_ordering: false,
            field,
            typed: SharedString::default(),
            texts: None,
            reading: None,
            is_stale: false,
            searching: None,
            found: None,
            expanded: HashSet::new(),
            chosen: None,
            picks_first: false,
            moved: Rc::default(),
            list: ScrollHandle::new(),
            images,
            tags,
            _typing: typing,
        };
        this.read(cx);
        this
    }

    pub fn focus(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.field.update(cx, |field, cx| field.focus(window, cx));
    }

    pub fn read(&mut self, cx: &mut Context<Self>) {
        if self.reading.is_some() {
            self.is_stale = true;
            return;
        }
        let root = self.root.clone();
        let reading = cx.background_spawn(async move { Texts::read(&root) });
        self.reading = Some(cx.spawn(async move |this, cx| {
            let texts = reading.await;
            let _ = this.update(cx, |this, cx| {
                this.texts = Some(Arc::new(texts));
                this.reading = None;
                this.search(cx);
                if mem::take(&mut this.is_stale) {
                    this.read(cx);
                }
            });
        }));
    }

    fn search(&mut self, cx: &mut Context<Self>) {
        cx.notify();
        let Some(texts) = self.texts.clone() else {
            return;
        };
        let typed = self.typed.clone();
        let searching = cx.background_spawn(async move { texts.search(&typed) });
        self.searching = Some(cx.spawn(async move |this, cx| {
            let mut groups = searching.await;
            let _ = this.update(cx, |this, cx| {
                this.order.sort(&mut groups, &this.viewed);
                this.found = Some(groups);
                if this.picks_first {
                    this.enter(cx);
                }
                cx.notify();
            });
        }));
    }

    fn sort(&mut self, order: Order, window: &mut Window, cx: &mut Context<Self>) {
        self.order = order;
        self.is_ordering = false;
        self.chosen = None;
        self.list.set_offset(Point::default());
        if let Some(groups) = &mut self.found {
            order.sort(groups, &self.viewed);
        }
        self.focus(window, cx);
        cx.notify();
    }

    fn escape(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if mem::take(&mut self.is_ordering) {
            self.focus(window, cx);
            cx.notify();
        } else {
            cx.emit(SearchEvent::Close);
        }
    }

    fn is_ready(&self) -> bool {
        is_long_enough(&self.typed)
    }

    fn recent(&self) -> impl Iterator<Item = &About> {
        let texts = self.texts.iter();
        let boards = texts.flat_map(|texts| self.viewed.iter().filter_map(|it| texts.board(it)));
        boards.filter(|about| !about.path.is_empty()).take(RECENT)
    }

    fn groups(&self) -> impl Iterator<Item = (&Group, &[Hit])> {
        let mut left = MOST_ROWS;
        let groups = self.found.iter().flatten();
        groups.map_while(move |group| {
            let shown = if self.expanded.contains(&group.about.path) {
                group.hits.len()
            } else {
                SHOWN
            };
            let shown = shown.min(group.hits.len()).min(left);
            left -= shown;
            (shown > 0).then(|| (group, &group.hits[..shown]))
        })
    }

    fn rows(&self) -> Vec<Row> {
        if !self.is_ready() {
            let recent = self.recent();
            return recent
                .map(|about| Row::Recent(about.path.clone()))
                .collect();
        }
        let mut rows = Vec::new();
        for (group, hits) in self.groups() {
            let path = &group.about.path;
            let hit = |hit: &Hit| Row::Hit(path.clone(), hit.place.clone());
            rows.extend(hits.iter().map(hit));
            if self.has_more(group) {
                rows.push(Row::More(path.clone()));
            }
        }
        rows
    }

    fn has_more(&self, group: &Group) -> bool {
        group.hits.len() > SHOWN && !self.expanded.contains(&group.about.path)
    }

    fn chosen(&self, rows: &[Row]) -> usize {
        let chosen = self.chosen.as_ref();
        let at = chosen.and_then(|chosen| rows.iter().position(|row| row == chosen));
        at.unwrap_or(0)
    }

    fn choose(&mut self, step: isize, cx: &mut Context<Self>) {
        let rows = self.rows();
        let next = self.chosen(&rows).checked_add_signed(step);
        if let Some(row) = next.and_then(|at| rows.get(at)) {
            self.chosen = Some(row.clone());
            self.moved.set(true);
            cx.notify();
        }
    }

    fn enter(&mut self, cx: &mut Context<Self>) {
        if self.is_ready() && self.found.is_none() {
            self.picks_first = true;
            return;
        }
        self.picks_first = false;
        let rows = self.rows();
        if let Some(row) = rows.get(self.chosen(&rows)) {
            self.pick(row.clone(), cx);
        }
    }

    fn pick(&mut self, row: Row, cx: &mut Context<Self>) {
        match row {
            Row::Recent(path) => cx.emit(SearchEvent::Pick(path, None)),
            Row::Hit(path, place) => {
                let hits = self.found.iter().flatten();
                let mut hits = hits
                    .filter(|group| group.about.path == path)
                    .flat_map(|group| &group.hits);
                let is_board = hits.any(|hit| hit.place == place && hit.kind == Kind::Board);
                let event = match place {
                    Place::Card(name) if is_board => {
                        SearchEvent::Pick([path, vec![name]].concat(), None)
                    }
                    place => SearchEvent::Pick(path, Some(place)),
                };
                cx.emit(event);
            }
            Row::More(path) => {
                let hits = self.found.iter().flatten();
                let mut hits = hits.filter(|group| group.about.path == path);
                let next = hits.next().and_then(|group| group.hits.get(SHOWN));
                self.chosen = next.map(|hit| Row::Hit(path.clone(), hit.place.clone()));
                self.expanded.insert(path);
                cx.notify();
            }
        }
    }

    fn render_board(
        &self,
        about: &About,
        is_chosen: bool,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let (colors, hover) = (palette(cx), cx.theme().accent);
        let path = about.path.clone();
        let label = tr!("panel-open-board", board = about.titles.join(" / "));
        draw_board(&self.root, about, true, self.images.read(cx), cx)
            .test_support()
            .children(self.follow(is_chosen))
            .when(!path.is_empty(), |row| {
                row.role(Role::Button)
                    .aria_label(label)
                    .cursor_pointer()
                    .map(|row| {
                        if is_chosen {
                            row.bg(colors.track)
                        } else {
                            row.hover(move |row| row.bg(hover))
                        }
                    })
                    .on_click(cx.listener(move |_, _, _, cx| {
                        cx.emit(SearchEvent::Pick(path.clone(), None));
                    }))
            })
    }

    fn render_hit(
        &self,
        row: Row,
        hit: &Hit,
        is_chosen: bool,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        draw_hit(row_id(&row), hit, is_chosen, self.tags.read(cx), cx)
            .test_support()
            .role(Role::ListBoxOption)
            .aria_selected(is_chosen)
            .on_click(cx.listener(move |this, _, _, cx| this.pick(row.clone(), cx)))
            .children(self.follow(is_chosen))
    }

    fn render_more(
        &self,
        row: Row,
        hidden: usize,
        is_chosen: bool,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let colors = palette(cx);
        div()
            .id(row_id(&row))
            .test_support()
            .role(Role::Button)
            .aria_label(tr!("search-show-more", count = hidden))
            .relative()
            .py(px(4.))
            .pl(px(24.))
            .cursor_pointer()
            .when(is_chosen, |it| it.bg(colors.track))
            .hover(|it| it.underline())
            .text_size(px(12.))
            .line_height(px(16.))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(colors.muted)
            .on_click(cx.listener(move |this, _, _, cx| this.pick(row.clone(), cx)))
            .child(tr!("search-more", count = hidden))
            .children(self.follow(is_chosen))
    }

    fn render_found(&self, cx: &Context<Self>) -> Vec<AnyElement> {
        let rows = self.rows();
        let chosen = rows.get(self.chosen(&rows));
        let edge = cx.theme().secondary;
        let mut sections: Vec<AnyElement> = Vec::new();
        for (at, (group, hits)) in self.groups().enumerate() {
            let path = &group.about.path;
            let mut section = div()
                .flex_none()
                .pb(px(4.))
                .when(at > 0, |section| section.border_t_1().border_color(edge))
                .child(self.render_board(&group.about, false, cx));
            for hit in hits {
                let row = Row::Hit(path.clone(), hit.place.clone());
                let is_chosen = chosen == Some(&row);
                let drawn = self.render_hit(row, hit, is_chosen, cx);
                section = section.child(drawn);
            }
            if self.has_more(group) {
                let row = Row::More(path.clone());
                let is_chosen = chosen == Some(&row);
                let hidden = group.hits.len() - hits.len();
                let drawn = self.render_more(row, hidden, is_chosen, cx);
                section = section.child(drawn);
            }
            sections.push(section.into_any_element());
        }
        let shown: usize = self.groups().map(|(_, hits)| hits.len()).sum();
        if shown == MOST_ROWS {
            let text = tr!("search-cut", count = MOST_ROWS);
            sections.push(self.render_message(text, cx).into_any_element());
        }
        sections
    }

    fn render_recent(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let rows = self.rows();
        let chosen = self.chosen(&rows);
        let boards = self.recent().enumerate();
        let boards: Vec<_> = boards
            .map(|(at, about)| self.render_board(about, at == chosen, cx))
            .collect();
        let is_empty = self.texts.is_some() && boards.is_empty();
        let none = is_empty.then(|| self.render_message(tr!("search-none-viewed"), cx));
        div()
            .id("recent")
            .min_h_0()
            .py(px(4.))
            .overflow_y_scroll()
            .track_scroll(&self.list)
            .child(
                div()
                    .px(px(12.))
                    .pt(px(4.))
                    .text_size(px(12.))
                    .line_height(px(16.))
                    .text_color(palette(cx).subtle)
                    .child(tr!("search-recently-viewed")),
            )
            .children(boards)
            .children(none)
    }

    fn render_bar(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let (colors, hover) = (palette(cx), cx.theme().accent);
        let choice = |id: &'static str, label: SharedString| {
            div()
                .id(id)
                .test_support()
                .role(Role::Button)
                .aria_label(label.clone())
                .tab_index(0)
                .flex()
                .items_center()
                .gap(px(2.))
                .px(px(4.))
                .py(px(2.))
                .rounded(px(4.))
                .border_1()
                .border_color(transparent_black())
                .focus_visible(move |it| it.border_color(colors.focus))
                .cursor_pointer()
                .hover(move |it| it.bg(hover))
                .child(label)
        };
        let menu = self.is_ordering.then(|| {
            let orders = Order::ALL.map(|order| {
                choice(order.id(), order.label())
                    .when(order == self.order, |it| it.bg(colors.track))
                    .px(px(8.))
                    .py(px(5.))
                    .on_click(cx.listener(move |this, _, window, cx| this.sort(order, window, cx)))
            });
            toolbar::popover(false, cx)
                .absolute()
                .top(px(28.))
                .left(px(8.))
                .p(px(4.))
                .border_1()
                .border_color(cx.theme().border)
                .children(orders)
        });
        let open = choice("order", self.order.label())
            .aria_label(tr!("search-sort", order = self.order.label().to_string()))
            .child(Icon::new(IconName::ChevronDown).size(px(12.)))
            .on_click(cx.listener(|this, _, _, cx| {
                this.is_ordering = !this.is_ordering;
                cx.notify();
            }));
        div()
            .relative()
            .flex_none()
            .flex()
            .items_center()
            .justify_between()
            .pl(px(8.))
            .pr(px(12.))
            .py(px(5.))
            .text_size(px(12.))
            .line_height(px(16.))
            .text_color(colors.subtle)
            .child(open)
            .child(self.count())
            .children(menu.map(|menu| deferred(menu).with_priority(2)))
    }

    fn follow(&self, is_chosen: bool) -> Option<impl IntoElement + use<>> {
        let (list, moved) = (self.list.clone(), self.moved.clone());
        is_chosen.then(|| {
            let look = move |bounds: Bounds<Pixels>, window: &mut Window, _: &mut App| {
                if !moved.take() {
                    return;
                }
                let (seen, mut offset) = (list.bounds(), list.offset());
                if bounds.top() < seen.top() {
                    offset.y += seen.top() - bounds.top();
                } else if bounds.bottom() > seen.bottom() {
                    offset.y -= bounds.bottom() - seen.bottom();
                }
                list.set_offset(offset);
                window.request_animation_frame();
            };
            canvas(look, |_, _, _, _| {})
                .absolute()
                .top_0()
                .left_0()
                .size_full()
        })
    }

    fn render_message(&self, text: SharedString, cx: &App) -> Div {
        div()
            .p(px(12.))
            .text_size(px(14.))
            .text_color(palette(cx).subtle)
            .child(text)
    }

    fn count(&self) -> SharedString {
        match &self.found {
            None => tr!("search-working"),
            Some(groups) => {
                let total: usize = groups.iter().map(|group| group.hits.len()).sum();
                tr!("search-matches", count = total)
            }
        }
    }
}

pub fn draw_board(
    root: &Path,
    about: &About,
    shows_count: bool,
    images: &Images,
    cx: &App,
) -> Stateful<Div> {
    let colors = palette(cx);
    let count = count_label(about.boards, about.cards, 0);
    let home = home();
    let name = about.titles.last().map_or(home.as_ref(), String::as_str);
    let square = (!about.path.is_empty()).then(|| {
        let look = crumb_of(root, about, 1.0);
        look.draw(images, CRUMB)
    });
    let above = about.titles.split_last().map(|(_, above)| {
        let names = [home.as_ref()]
            .into_iter()
            .chain(above.iter().map(String::as_str))
            .collect::<Vec<_>>();
        div()
            .truncate()
            .text_size(px(12.))
            .line_height(px(16.))
            .text_color(colors.subtle)
            .child(names.join(" / "))
    });
    div()
        .id(SharedString::from(format!(
            "board {}",
            about.path.join("/")
        )))
        .relative()
        .px(px(12.))
        .pt(px(8.))
        .pb(px(4.))
        .children(above)
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .children(square)
                .child(
                    div()
                        .truncate()
                        .text_size(px(14.))
                        .line_height(px(20.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(name.to_string()),
                )
                .children(shows_count.then(|| {
                    div()
                        .flex_none()
                        .text_size(px(12.))
                        .text_color(colors.subtle)
                        .child(count)
                })),
        )
}

pub fn label_of(hit: &Hit) -> Marked {
    let mut label = hit.label.clone();
    if label.text.is_empty() {
        label.text = tr!("column-untitled").into();
    }
    label
}

pub fn draw_hit(
    id: SharedString,
    hit: &Hit,
    is_chosen: bool,
    tags: &TagList,
    cx: &App,
) -> Stateful<Div> {
    let colors = palette(cx);
    let hover = cx.theme().accent;
    let label = label_of(hit);
    let icon = match hit.kind {
        Kind::Note => "icons/sticky-note.svg",
        Kind::Board => "icons/layout-dashboard.svg",
        Kind::Shortcut => "icons/square-arrow-out-up-right.svg",
        Kind::Image => "icons/image.svg",
        Kind::Link => "icons/link-2.svg",
        Kind::File => "icons/file.svg",
        Kind::Column => "icons/panel-top.svg",
        Kind::Line => "icons/spline.svg",
    };
    let chips = (!hit.tags.is_empty()).then(|| {
        let chips = hit.tags.iter().map(|name| {
            let (name, color) = tags.look(name);
            chip(&name, color, false)
        });
        div()
            .my(px(2.))
            .flex()
            .flex_wrap()
            .gap(px(4.))
            .children(chips)
    });
    let around = hit.around.as_ref().map(|around| {
        div()
            .mt(px(2.))
            .max_h(px(32.))
            .overflow_hidden()
            .text_size(px(12.))
            .line_height(px(16.))
            .text_color(colors.muted)
            .child(draw_marked(around, colors.found))
    });
    let comment = hit.comment.as_ref().map(|comment| {
        div()
            .mt(px(2.))
            .text_size(px(12.))
            .line_height(px(16.))
            .text_color(colors.muted)
            .child(draw_marked(comment, colors.found))
    });
    div()
        .id(id)
        .aria_label(label.text.clone())
        .relative()
        .flex()
        .gap(px(10.))
        .py(px(6.))
        .pl(px(24.))
        .pr(px(12.))
        .cursor_pointer()
        .map(|it| {
            if is_chosen {
                it.bg(colors.track)
            } else {
                it.hover(move |it| it.bg(hover))
            }
        })
        .child(
            Icon::default()
                .path(icon)
                .flex_none()
                .mt(px(3.))
                .size(px(14.))
                .text_color(colors.subtle),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(
                    div()
                        .truncate()
                        .text_size(px(14.))
                        .line_height(px(20.))
                        .child(draw_marked(&label, colors.found)),
                )
                .children(chips)
                .children(comment)
                .children(around),
        )
}

fn row_id(row: &Row) -> SharedString {
    match row {
        Row::Recent(path) => format!("recent {}", path.join("/")),
        Row::Hit(path, place) => return hit_id(path, place),
        Row::More(path) => format!("more {}", path.join("/")),
    }
    .into()
}

pub fn hit_id(path: &[String], place: &Place) -> SharedString {
    let path = path.join("/");
    match place {
        Place::Card(name) => format!("card {path}/{name}"),
        Place::Column(id) => format!("column {path}/{id}"),
        Place::Line(id) => format!("line {path}/{id}"),
    }
    .into()
}

fn draw_marked(Marked { text, marks }: &Marked, color: Hsla) -> StyledText {
    let look = HighlightStyle {
        background_color: Some(color),
        ..Default::default()
    };
    let marks = marks.iter().map(|mark| (mark.clone(), look));
    StyledText::new(text.clone()).with_highlights(marks)
}

pub fn crumb_of(root: &Path, about: &About, scale: f64) -> Crumb {
    let mut file = root.to_path_buf();
    file.extend(&about.path);
    let mut want = None;
    if let Some(cover) = &about.cover {
        file.push(&cover.file);
        want = cover.image.as_ref().map(|image| {
            let width = CRUMB * (image.width / image.height).max(1.0);
            Want::new(file.clone(), image, width * scale)
        });
    }
    Crumb {
        color: about.color.unwrap_or(theme::BOARD),
        file,
        want,
    }
}

impl Render for SearchPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let scale = window.scale_factor().into();
        let is_ready = self.is_ready();
        let boards: Vec<_> = if is_ready {
            self.groups().map(|(group, _)| &group.about).collect()
        } else {
            self.recent().collect()
        };
        let wants = boards.into_iter();
        let wants = wants.filter_map(|about| crumb_of(&self.root, about, scale).want);
        let wants = wants.collect();
        self.images
            .update(cx, |images, cx| images.show(wants, false, cx));
        let colors = palette(cx);
        let edge = cx.theme().secondary;
        let glass = Icon::new(IconName::Search)
            .size(px(16.))
            .text_color(colors.subtle);
        let field = Input::new(&self.field)
            .id("search-boards")
            .aria_label(tr!("search-all"))
            .appearance(false)
            .cleanable(true)
            .h_full()
            .text_size(px(14.))
            .prefix(glass);
        let results = is_ready.then(|| {
            let is_empty = self.found.as_ref().is_some_and(Vec::is_empty);
            let none = is_empty.then(|| self.render_message(tr!("search-none"), cx));
            div()
                .id("results")
                .role(Role::ListBox)
                .aria_label(tr!("search-results"))
                .min_h_0()
                .flex()
                .flex_col()
                .overflow_y_scroll()
                .track_scroll(&self.list)
                .border_t_1()
                .border_color(edge)
                .children(none)
                .children(self.render_found(cx))
        });
        let bar = is_ready.then(|| self.render_bar(cx));
        toolbar::popover(false, cx)
            .id("search-panel")
            .role(Role::Group)
            .aria_label(tr!("search"))
            .on_action(cx.listener(|this, _: &Escape, window, cx| this.escape(window, cx)))
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "escape" {
                    this.escape(window, cx);
                }
            }))
            .capture_action(cx.listener(|this, _: &MoveUp, _, cx| this.choose(-1, cx)))
            .capture_action(cx.listener(|this, _: &MoveDown, _, cx| this.choose(1, cx)))
            .w(WIDTH)
            .max_h(window.viewport_size().height * 0.8)
            .flex()
            .flex_col()
            .overflow_hidden()
            .when(self.is_ordering, |panel| panel.min_h(px(190.)))
            .child(
                div()
                    .flex_none()
                    .h(px(44.))
                    .border_b_1()
                    .border_color(edge)
                    .child(field),
            )
            .children(bar)
            .children(results)
            .children((!is_ready).then(|| self.render_recent(cx)))
    }
}

#[cfg(test)]
impl SearchPanel {
    pub fn places(&self) -> Vec<String> {
        let place = |row: &Row| match row {
            Row::Recent(path) | Row::Hit(path, _) | Row::More(path) => path.join("/"),
        };
        self.rows().iter().map(place).collect()
    }

    pub fn labels(&self) -> Vec<String> {
        let hits = self.groups().flat_map(|(_, hits)| hits);
        hits.map(|hit| label_of(hit).text).collect()
    }

    pub fn type_and_enter(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.field
            .update(cx, |field, cx| field.set_value(text, window, cx));
        self.typed = text.to_string().into();
        self.found = None;
        self.enter(cx);
        self.search(cx);
    }
}

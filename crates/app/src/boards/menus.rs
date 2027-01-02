use std::path::PathBuf;

use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::prelude::*;
use gpui_kit::*;
use note::Format;

use super::{Boards, DRAG_START, Page};
use crate::canvas::{Canvas, draw_draft, sheet};
use crate::i18n::tr;
use crate::tags::menu::{TagEvent, TagMenu};
use crate::toolbar::board_picker::{BoardPicker, PickBoard};
use crate::toolbar::colors::{ColorEvent, ColorPanel};
use crate::toolbar::format_bar::{self, TextEdit};
use crate::toolbar::icon_picker::{IconEvent, IconPicker};
use crate::toolbar::{self, Kind, Menu, Tool, ToolEvent};

pub(super) enum Open {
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
    pub(super) fn is_for_text(&self) -> bool {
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

impl Boards {
    pub(super) fn on_tool(
        &mut self,
        event: ToolEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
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

    pub(super) fn focus_text(&self, window: &mut Window, cx: &mut Context<Self>) {
        if let Page::Board(canvas) = &self.page {
            canvas.update(cx, |canvas, cx| canvas.focus_text(window, cx));
        }
    }

    pub(super) fn render_comment(&self, cx: &mut App) -> Option<Deferred> {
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

    pub(super) fn open_tags(
        &mut self,
        at_badge: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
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

    pub(super) fn render_badge_menu(&self, cx: &Context<Self>) -> Option<impl IntoElement + use<>> {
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

    pub(super) fn sync_panel(
        &mut self,
        canvas: Entity<Canvas>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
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

    pub(super) fn open_swatch(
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

    pub(super) fn render_swatch_panel(
        &self,
        cx: &Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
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

    pub(super) fn close_menu(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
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

    pub(super) fn render_menu(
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

    fn choose_files(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.pick_files(tr!("board-upload"), Canvas::add_files, window, cx);
    }

    pub(super) fn choose_zip(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.pick_files(tr!("board-import"), Canvas::import_zips, window, cx);
    }

    fn pick_files(
        &mut self,
        prompt: SharedString,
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
            prompt: Some(prompt),
        });
        cx.spawn_in(window, async move |_, cx| {
            let answer = answer.await;
            let _ = canvas.update_in(cx, |canvas, window, cx| match answer {
                Ok(Ok(Some(files))) => add(canvas, files, canvas.center(), window, cx),
                Ok(Err(error)) => {
                    canvas.warn(tr!("board-file-unchosen", error = error.to_string()), cx)
                }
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
            prompt: Some(tr!("board-upload")),
        });
        cx.spawn_in(window, async move |_, cx| {
            let answer = answer.await;
            let _ = canvas.update_in(cx, |canvas, window, cx| match answer {
                Ok(Ok(Some(mut files))) => {
                    if let Some(file) = files.pop() {
                        canvas.choose_cover(names, file, window, cx);
                    }
                }
                Ok(Err(error)) => {
                    canvas.warn(tr!("board-image-unchosen", error = error.to_string()), cx)
                }
                _ => {}
            });
        })
        .detach();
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

    pub(super) fn listen_to_mouse(this: &Entity<Self>, window: &mut Window) {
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

    pub(super) fn render_draft(
        &self,
        canvas: &Entity<Canvas>,
        cx: &App,
    ) -> Option<impl IntoElement + use<>> {
        let tool = self.tool.as_ref().filter(|tool| tool.is_dragged)?;
        let draft = draw_draft(tool.kind, canvas.read(cx).zoom(), cx);
        let place = div().absolute().left(tool.cursor.x).top(tool.cursor.y);
        Some(place.child(draft))
    }
}

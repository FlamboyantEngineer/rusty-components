//! The context menu of a whole surface, which remembers what it was opened for (RC-MENU-6).

use egui::{Context, Id, Popup, Pos2, Rect, Response, SetOpenCommand};
use rusty_theme::Size;

use super::{Menu, Opening, Start, context_menu_shortcut, name_menu, show_context_dyn};
use crate::common::{layer, memory, setters};

/// How the reader asked for a [`ContextMenu`]: where, and by what.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ContextMenuRequest {
    /// The place asked about, in the coordinates of the surface: under the pointer, or for the
    /// keys the center of the menu's anchor.
    pub position: Pos2,
    /// Shift+F10 or the Menu key asked, not the pointer.
    pub keyboard: bool,
    /// Where the menu opens, in the coordinates of the surface.
    anchor: Rect,
}

impl ContextMenuRequest {
    /// The menu opened by something else, such as a button: below `anchor`, a place in the
    /// coordinates of the surface, with the focus on its first row.
    pub fn below(anchor: Rect) -> Self {
        Self {
            position: anchor.center(),
            keyboard: true,
            anchor,
        }
    }
}

/// What an open menu remembers, under its id.
#[derive(Clone)]
struct Opened<T> {
    target: T,
    /// Where it stands on the screen, as it opened.
    anchor: Rect,
    /// The keys opened it, so the focus starts on its first row.
    keyboard: bool,
    /// It opens in the next pass that shows it.
    opening: bool,
}

/// The context menu of a whole surface: a canvas, a list or a grid with many things on it that
/// share one menu (RC-MENU-6). It opens at the pointer by a secondary click, or by Shift+F10 or
/// the Menu key while the surface has the focus; it asks then, once, what it is for, and keeps
/// that target and its place until it closes, whatever the pointer, the selection or the surface
/// do meanwhile. [`context_menu`](super::context_menu) is the shorter one for a widget that is
/// itself the target.
///
/// ```no_run
/// # let ctx = egui::Context::default();
/// # egui::Area::new(egui::Id::unique("a")).show(&ctx, |ui| {
/// # let (_, canvas) = ui.allocate_exact_size(egui::vec2(300.0, 200.0), egui::Sense::click());
/// # let shape_at = |_: egui::Pos2| Some(7_u32);
/// # let selected = Some(3_u32);
/// use rusty_components::ContextMenu;
///
/// let removed = ContextMenu::new(canvas.id.with("shape-menu")).show(
///     &canvas,
///     // What was asked about; `None` opens nothing.
///     |asked| if asked.keyboard { selected } else { shape_at(asked.position) },
///     |menu, shape| menu.item("Remove").clicked().then_some(*shape),
/// );
/// # });
/// ```
#[derive(Clone, Debug)]
#[must_use = "show it with `menu.show(&response, target, content)`"]
pub struct ContextMenu {
    id: Id,
    size: Size,
    label: Option<String>,
    anchor: Option<Rect>,
    parts: bool,
}

impl ContextMenu {
    /// The menu known by `id`, which no other menu has. Where what it is about changes with the
    /// page, such as a canvas that shows one document after another, take that into the id: a menu
    /// left open on one then never shows on the other.
    pub fn new(id: Id) -> Self {
        Self {
            id,
            size: Size::Md,
            label: None,
            anchor: None,
            parts: false,
        }
    }

    setters! {
        /// The size of the menu's rows; `Md` by default.
        size(size: Size) = size;
        /// Names the menu for assistive technology; `Context menu` by default (RC-MENU-4.1).
        label(label: impl Into<String>) = Some(label.into());
        /// Where the keys open it, in the coordinates of the surface: below this place, such as
        /// the selected thing. By default in the middle of the surface, or with
        /// [`Self::with_parts`] below the part that has the focus (RC-MENU-6.2).
        anchor(anchor: Rect) = Some(anchor);
        /// The surface holds widgets of its own, as a grid holds cells: a secondary click on any
        /// of them opens this menu, and so do the keys while any of them has the focus. A part
        /// must then have no context menu of its own (RC-MENU-6.4).
        with_parts(parts: bool) => parts = parts;
    }

    /// Shows the menu of `surface` while it is open. `target` is asked once as it opens, for what
    /// it is for; `None` opens nothing. Returns what `content` returned while the menu is open.
    pub fn show<T: Clone + Send + Sync + 'static, R>(
        &self,
        surface: &Response,
        target: impl FnOnce(ContextMenuRequest) -> Option<T>,
        content: impl FnOnce(&mut Menu<'_>, &T) -> R,
    ) -> Option<R> {
        if let Some(request) = self.request(surface) {
            match target(request) {
                Some(target) => self.open(surface, request, target),
                None => self.close(&surface.ctx),
            }
        }
        self.show_open(surface, content)
    }

    /// Whether the reader asks for the menu of `surface` in this pass, which takes the key. The
    /// first step of [`Self::show`], for a caller whose target and rows need the same state: then
    /// [`Self::open`] and [`Self::show_open`].
    pub fn request(&self, surface: &Response) -> Option<ContextMenuRequest> {
        if !surface.enabled() {
            return None;
        }
        let ctx = &surface.ctx;
        let focused = self.focused(surface);
        if context_menu_shortcut(ctx, focused.is_some()) {
            let part = focused.filter(|_| self.parts);
            let middle = Rect::from_center_size(surface.rect.center(), egui::Vec2::ZERO);
            return Some(ContextMenuRequest::below(
                self.anchor.or(part).unwrap_or(middle),
            ));
        }
        let on_part = self.parts
            && ctx.input(|input| input.pointer.secondary_clicked())
            && surface.container_contains_pointer();
        if !surface.secondary_clicked() && !on_part {
            return None;
        }
        let place = ctx.pointer_interact_pos()?;
        let position = layer::in_layer(ctx, surface.layer_id, place);
        Some(ContextMenuRequest {
            position,
            keyboard: false,
            anchor: Rect::from_pos(position),
        })
    }

    /// The place of what has the focus: `surface`, or a part of it where parts count.
    fn focused(&self, surface: &Response) -> Option<Rect> {
        if surface.has_focus() {
            return Some(surface.rect);
        }
        if !self.parts {
            return None;
        }
        let ctx = &surface.ctx;
        let focused = ctx.memory(egui::Memory::focused)?;
        let part = ctx.read_response(focused)?;
        let inside = part.layer_id == surface.layer_id
            && crate::focus::holds(surface.rect, surface.interact_rect, &part);
        inside.then_some(part.rect)
    }

    /// Opens the menu of `surface` for `target`, where `request` asked for it
    /// ([`ContextMenuRequest::below`] for one the reader did not ask for). Follow with
    /// [`Self::show_open`] in the same pass.
    pub fn open<T: Clone + Send + Sync + 'static>(
        &self,
        surface: &Response,
        request: ContextMenuRequest,
        target: T,
    ) {
        let ctx = &surface.ctx;
        let opened = Opened {
            target,
            anchor: layer::on_screen(ctx, surface.layer_id, request.anchor),
            keyboard: request.keyboard,
            opening: true,
        };
        memory::store(ctx, self.key(), opened);
    }

    /// Shows the menu while it is open, for the target it was opened for: the last step of
    /// [`Self::show`].
    pub fn show_open<T: Clone + Send + Sync + 'static, R>(
        &self,
        surface: &Response,
        content: impl FnOnce(&mut Menu<'_>, &T) -> R,
    ) -> Option<R> {
        let ctx = &surface.ctx;
        let mut opened: Opened<T> = memory::load(ctx, self.key())?;
        // One that closed since it last drew still has its focus to give back.
        let shows = opened.opening || self.is_open(ctx) || Opening::get(ctx, self.id).is_some();
        if !shows {
            self.forget::<T>(ctx);
            return None;
        }
        let command = opened.opening.then_some(SetOpenCommand::Bool(true));
        if opened.opening {
            let start = opened.keyboard.then_some(Start::First);
            Opening::change(ctx, self.id, |opening| opening.start = start);
            opened.opening = false;
            memory::store(ctx, self.key(), opened.clone());
        }
        let popup = Popup::menu(surface)
            .id(self.id)
            .anchor(opened.anchor)
            .open_memory(command);
        let mut content = Some(content);
        let mut inner = None;
        show_context_dyn(surface, popup, self.size, &mut |menu| {
            if let Some(label) = &self.label {
                name_menu(menu, label);
            }
            inner = content.take().map(|content| content(menu, &opened.target));
        });
        if !self.is_open(ctx) {
            self.forget::<T>(ctx);
        }
        inner
    }

    /// Whether the menu is open.
    pub fn is_open(&self, ctx: &Context) -> bool {
        Popup::is_id_open(ctx, self.id)
    }

    /// Closes the menu, as when its target is gone.
    pub fn close(&self, ctx: &Context) {
        Popup::close_id(ctx, self.id);
    }

    /// What the menu is open for, such as to mark it on the surface meanwhile.
    pub fn target<T: Clone + Send + Sync + 'static>(&self, ctx: &Context) -> Option<T> {
        let opened: Opened<T> = memory::load(ctx, self.key())?;
        (opened.opening || self.is_open(ctx)).then_some(opened.target)
    }

    fn forget<T: Clone + Send + Sync + 'static>(&self, ctx: &Context) {
        ctx.data_mut(|data| data.remove::<Opened<T>>(self.key()));
    }

    fn key(&self) -> Id {
        self.id.with("rusty-components/menu-target")
    }
}

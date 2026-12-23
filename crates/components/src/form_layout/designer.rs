//! The form layout designer: a palette of nodes to add, a canvas where nodes are selected, moved
//! and removed, and the host's inspector for the selected node (RC-FORM-LAYOUT-3, after
//! ui-components' `FormLayoutDesigner`).

use std::collections::BTreeSet;
use std::fmt;
use std::sync::Arc;

use egui::{
    Align, CursorIcon, Frame, Id, IdSalt, Key, Margin, Modifiers, Pos2, Rect, Response, RichText,
    Sense, Shape, Stroke, Ui, WidgetInfo, accesskit, text::LayoutJob, vec2,
};
use rusty_theme::{Size, Theme, Weight};

use super::tree::{
    Arrangement, FormLayoutDirection, FormLayoutNode, FormLayoutPlace, FormLayoutTypes,
    can_place_form_layout_node, find_form_layout_node, flatten_form_layout,
    insert_form_layout_node, move_form_layout_node, next_form_layout_place,
    remove_form_layout_node, validate_form_layout,
};
use super::{FormLayoutMode, arrange};
use crate::common::access::{accesskit_node, widget_info};
use crate::{
    Button, Glyph,
    common::{focus_visible, galley, live_region, paint_focus_halo},
    field::dashed_frame,
    layout::Space,
    strings,
};

/// A palette entry: a kind of node the reader can add, made fresh by the host on each add
/// (`FormLayoutPaletteEntry`).
pub struct FormLayoutPaletteEntry<D> {
    id: String,
    label: String,
    kind: String,
    create: Box<dyn Fn() -> FormLayoutNode<D>>,
}

impl<D> fmt::Debug for FormLayoutPaletteEntry<D> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FormLayoutPaletteEntry")
            .field("id", &self.id)
            .field("label", &self.label)
            .field("kind", &self.kind)
            .finish_non_exhaustive()
    }
}

impl<D> FormLayoutPaletteEntry<D> {
    /// An entry `id` read as `label`, adding nodes of type `kind` that `create` makes, each with
    /// an id no other node holds.
    pub fn new(
        id: impl Into<String>,
        label: impl Into<String>,
        kind: impl Into<String>,
        create: impl Fn() -> FormLayoutNode<D> + 'static,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            kind: kind.into(),
            create: Box::new(create),
        }
    }
}

/// What an edit did (`FormLayoutChange`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FormLayoutChange {
    /// The node `id` moved to `place`.
    Move {
        /// The node.
        id: String,
        /// Where it went.
        place: FormLayoutPlace,
    },
    /// The node `id` was added at `place`.
    Insert {
        /// The new node.
        id: String,
        /// Where it went.
        place: FormLayoutPlace,
    },
    /// The node `id` was removed, with its children.
    Remove {
        /// The node.
        id: String,
    },
    /// The inspector changed the node `id`.
    Update {
        /// The node.
        id: String,
    },
}

/// What [`FormLayoutDesigner::show`] reports.
#[derive(Debug)]
pub struct FormLayoutDesignerResponse {
    /// The whole designer.
    pub response: Response,
    /// The edit made this frame (`onChange`).
    pub change: Option<FormLayoutChange>,
    /// The selection changed this frame (`onSelectionChange`).
    pub selection_changed: bool,
}

type Inspector<'a, D> = Box<dyn FnMut(&mut Ui, &mut FormLayoutNode<D>) -> bool + 'a>;

/// Edits a form layout, as ui-components' `FormLayoutDesigner` (RC-FORM-LAYOUT-3): a palette of
/// nodes to add, a canvas of nodes to select, move by drag or Alt+Arrow keys and remove, and the
/// host's inspector for the selected node.
#[must_use = "show it with `.show(ui, |ui, node, mode| …)`"]
pub struct FormLayoutDesigner<'a, D> {
    layout: &'a mut Vec<FormLayoutNode<D>>,
    selected: &'a mut Option<String>,
    types: &'a FormLayoutTypes,
    palette: &'a [FormLayoutPaletteEntry<D>],
    label: Option<String>,
    read_only: bool,
    enabled: bool,
    inspector: Option<Inspector<'a, D>>,
    id_salt: IdSalt,
}

impl<D> fmt::Debug for FormLayoutDesigner<'_, D> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FormLayoutDesigner")
            .field("selected", &self.selected)
            .field("read_only", &self.read_only)
            .field("enabled", &self.enabled)
            .finish_non_exhaustive()
    }
}

/// What can be dragged: a node of the canvas or a palette entry.
#[derive(Clone, Debug, PartialEq, Eq)]
enum DragItem {
    Node(String),
    Entry(String),
}

/// Where a drop over the canvas lands, as drawn.
#[derive(Clone, Debug, PartialEq, Eq)]
enum DropMark {
    Before(String),
    After(String),
    Slot(Option<String>),
}

/// Where focus goes once an edit has drawn.
#[derive(Clone, Debug, PartialEq, Eq)]
enum FocusTarget {
    Node(String),
    Canvas,
}

/// A node as drawn last frame: its place and the arrangement of its container.
#[derive(Clone, Debug)]
struct NodeRect {
    id: String,
    parent: Option<String>,
    index: usize,
    arrangement: Arrangement,
    rect: Rect,
}

/// A container's end slot as drawn last frame.
#[derive(Clone, Debug)]
struct SlotRect {
    parent: Option<String>,
    len: usize,
    rect: Rect,
}

#[derive(Clone, Debug, Default)]
struct Memory {
    announced: String,
    count: usize,
    focus: Option<FocusTarget>,
    drag: Option<DragItem>,
    nodes: Arc<Vec<NodeRect>>,
    slots: Arc<Vec<SlotRect>>,
    canvas: Option<Rect>,
}

/// What the reader asked of the canvas this frame, applied once it is drawn.
#[derive(Clone, Debug)]
enum Action {
    Select(String),
    Along(String, Along),
    Step(String, FormLayoutDirection),
    Remove(String),
    Drag(DragItem),
    Add(String),
}

#[derive(Clone, Copy, Debug)]
enum Along {
    Previous,
    Next,
    First,
    Last,
}

/// What every node of a drawn canvas reads.
struct Canvas<'c> {
    base: Id,
    types: &'c FormLayoutTypes,
    selected: Option<&'c str>,
    tab_stop: Option<&'c str>,
    editable: bool,
    enabled: bool,
    mark: Option<&'c DropMark>,
    dragging: Option<&'c str>,
    focus: Option<&'c FocusTarget>,
    last: &'c [NodeRect],
    nodes: Vec<NodeRect>,
    slots: Vec<SlotRect>,
    actions: Vec<Action>,
}

impl<'a, D: Clone> FormLayoutDesigner<'a, D> {
    /// Edits `layout`, whose nodes name keys of `types`; `selected` holds the selected node's id.
    pub fn new(
        layout: &'a mut Vec<FormLayoutNode<D>>,
        selected: &'a mut Option<String>,
        types: &'a FormLayoutTypes,
    ) -> Self {
        Self {
            layout,
            selected,
            types,
            palette: &[],
            label: None,
            read_only: false,
            enabled: true,
            inspector: None,
            id_salt: IdSalt::new("form-layout-designer"),
        }
    }

    /// The nodes the reader can add.
    pub fn palette(mut self, palette: &'a [FormLayoutPaletteEntry<D>]) -> Self {
        self.palette = palette;
        self
    }

    /// Names the canvas; "Form layout" by default.
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// Refuses every edit, drawing no palette, handles, Remove buttons or end slots; nodes stay
    /// selectable (RC-FORM-LAYOUT-3.6).
    pub fn read_only(mut self, read_only: bool) -> Self {
        self.read_only = read_only;
        self
    }

    /// A disabled designer refuses edits as a read-only one does and disables the previews.
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// Draws the selected node's properties under the canvas. It edits a copy of the node and
    /// returns whether it changed it; the node keeps its id, and a change that breaks a rule the
    /// layout kept changes nothing (RC-FORM-LAYOUT-3.5).
    pub fn inspector(
        mut self,
        inspector: impl FnMut(&mut Ui, &mut FormLayoutNode<D>) -> bool + 'a,
    ) -> Self {
        self.inspector = Some(Box::new(inspector));
        self
    }

    /// Names the designer's kept state, for several on one page.
    pub fn id_salt(mut self, id_salt: impl std::hash::Hash + fmt::Debug) -> Self {
        self.id_salt = IdSalt::new(id_salt);
        self
    }

    /// Draws the designer; `leaf` draws each leaf's preview, in [`FormLayoutMode::Design`].
    pub fn show(
        mut self,
        ui: &mut Ui,
        mut leaf: impl FnMut(&mut Ui, &FormLayoutNode<D>, FormLayoutMode),
    ) -> FormLayoutDesignerResponse {
        let id = ui.make_persistent_id(self.id_salt);
        let mut memory: Memory = ui.data(|data| data.get_temp(id)).unwrap_or_default();
        let editable = !self.read_only && self.enabled;
        // A drag let go while no designer drew is over (RC-FOCUS-3.3).
        if !editable || crate::common::drag::over(ui.ctx()) {
            memory.drag = None;
        }
        // Forget a selection whose node is gone.
        if let Some(key) = self.selected.as_deref()
            && find_form_layout_node(self.layout, key).is_none()
        {
            *self.selected = None;
        }
        let selected_before = self.selected.clone();
        let pointer = ui.input(|input| input.pointer.interact_pos());
        let mark = match (&memory.drag, pointer) {
            (Some(item), Some(pointer)) => self.drop_target(&memory, item, pointer),
            _ => None,
        };
        let mut actions = Vec::new();
        let mut change = None;
        let inner = ui.vertical(|ui| {
            // `.ui-form-layout-designer { display: grid; gap: 10px }`.
            ui.spacing_mut().item_spacing.y = 10.0;
            if editable && !self.palette.is_empty() {
                self.draw_palette(ui, &memory, &mut actions);
            }
            let canvas = self.draw_canvas(ui, id, &memory, mark.as_ref(), &mut leaf);
            memory.nodes = Arc::new(canvas.nodes);
            memory.slots = Arc::new(canvas.slots);
            memory.canvas = Some(canvas.rect);
            actions.extend(canvas.actions);
            // The visually hidden status that reads the last edit.
            let status = ui.interact(
                Rect::from_min_size(canvas.rect.min, egui::Vec2::ZERO),
                id.with("status"),
                Sense::hover(),
            );
            let marked = memory.count > 0 && memory.count.is_multiple_of(2);
            let text = if marked {
                format!("{}{}", memory.announced, strings::REANNOUNCE_MARK)
            } else {
                memory.announced.clone()
            };
            accesskit_node(ui.ctx(), status.id, &mut |node| {
                node.set_label(text.as_str());
            });
            live_region(
                ui,
                status.id,
                accesskit::Role::Status,
                accesskit::Live::Polite,
            );
            if let Some(update) = self.draw_inspector(ui, editable) {
                change = Some(update);
            }
        });
        // The canvas asked for the focus an edit left; a new edit sets the next.
        memory.focus = None;
        // Apply what the reader asked, in order.
        for action in actions {
            if let Some(done) = self.apply(&mut memory, action, editable) {
                change = Some(done);
            }
        }
        if let Some(item) = memory.drag.clone() {
            ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
            let (released, escape) = ui.input(|input| {
                (
                    input.pointer.primary_released(),
                    input.key_pressed(Key::Escape),
                )
            });
            if escape {
                memory.drag = None;
            } else if released {
                memory.drag = None;
                if let Some((_, place)) = mark {
                    let done = match item {
                        DragItem::Node(node) => self.move_to(&mut memory, &node, place, editable),
                        DragItem::Entry(entry) => self.insert(&mut memory, &entry, place, editable),
                    };
                    if done.is_some() {
                        change = done;
                    }
                }
            }
            ui.ctx().request_repaint();
        }
        if memory.focus.is_some() {
            ui.ctx().request_repaint();
        }
        ui.data_mut(|data| data.insert_temp(id, memory));
        FormLayoutDesignerResponse {
            response: inner.response,
            change,
            selection_changed: *self.selected != selected_before,
        }
    }

    /// `.ui-form-layout-designer__palette { display: flex; flex-wrap: wrap; gap: 6px }`.
    fn draw_palette(&self, ui: &mut Ui, memory: &Memory, actions: &mut Vec<Action>) {
        let theme = Theme::of(ui);
        let inner = ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
            for entry in self.palette {
                let dragging = memory.drag == Some(DragItem::Entry(entry.id.clone()));
                let response = ui
                    .scope(|ui| {
                        if dragging {
                            ui.multiply_opacity(theme.tokens.dragging_opacity);
                        }
                        ui.add(Button::new(entry.label.as_str()).size(Size::Sm))
                    })
                    .inner
                    .interact(Sense::CLICK | Sense::DRAG);
                let response = crate::common::drag::primary(response);
                if response.drag_started() {
                    actions.push(Action::Drag(DragItem::Entry(entry.id.clone())));
                } else if response.clicked() {
                    actions.push(Action::Add(entry.id.clone()));
                }
            }
        });
        widget_info(&inner.response, &|| {
            WidgetInfo::labeled(egui::Role::Group, true, strings::FORM_LAYOUT_PALETTE)
        });
    }

    fn draw_canvas(
        &self,
        ui: &mut Ui,
        id: Id,
        memory: &Memory,
        mark: Option<&(DropMark, FormLayoutPlace)>,
        leaf: &mut dyn FnMut(&mut Ui, &FormLayoutNode<D>, FormLayoutMode),
    ) -> DrawnCanvas {
        let theme = Theme::of(ui);
        let tokens = theme.tokens;
        let editable = !self.read_only && self.enabled;
        let empty = self.layout.is_empty();
        let label = self
            .label
            .clone()
            .unwrap_or_else(|| strings::FORM_LAYOUT_CANVAS.to_owned());
        // The canvas takes focus itself only while it is empty.
        let hit = ui.interact(
            memory.canvas.unwrap_or(Rect::NOTHING),
            id.with("canvas"),
            if empty {
                Sense::click()
            } else {
                Sense::hover()
            },
        );
        if memory.focus == Some(FocusTarget::Canvas) && empty {
            hit.request_focus();
        }
        widget_info(&hit, &|| {
            WidgetInfo::labeled(egui::Role::Group, true, &label)
        });
        let tab_stop = self
            .selected
            .as_deref()
            .or_else(|| self.layout.first().map(|node| node.id.as_str()));
        let mut canvas = Canvas {
            base: id,
            types: self.types,
            selected: self.selected.as_deref(),
            tab_stop,
            editable,
            enabled: self.enabled,
            mark: mark.map(|(mark, _)| mark),
            dragging: match &memory.drag {
                Some(DragItem::Node(node)) => Some(node.as_str()),
                _ => None,
            },
            focus: memory.focus.as_ref(),
            last: &memory.nodes,
            nodes: Vec::new(),
            slots: Vec::new(),
            actions: Vec::new(),
        };
        // `.ui-form-layout-designer__canvas { padding: 8px; border: 1px dashed border-strong;
        // min-height: 3em }`.
        let frame = Frame::new().inner_margin(Margin::same(8));
        let response = frame
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.set_min_height(3.0 * tokens.font_size);
                if empty {
                    let note = galley(
                        ui,
                        RichText::new(strings::FORM_LAYOUT_EMPTY).color(theme.muted()),
                        theme.font(tokens.font_size_md, Weight::Regular),
                    );
                    let (rect, _) = ui.allocate_exact_size(note.size(), Sense::hover());
                    ui.painter().galley(rect.min, note, theme.muted());
                }
                canvas.children(
                    ui,
                    self.layout,
                    None,
                    (Arrangement::Stack, None),
                    &label,
                    leaf,
                );
            })
            .response;
        let rect = response.rect;
        let mut shapes = Vec::new();
        dashed_frame(&mut shapes, rect, Stroke::new(1.0, theme.border_strong()));
        ui.painter().extend(shapes);
        if hit.has_focus() && focus_visible(&hit) {
            paint_focus_halo(
                ui.painter(),
                rect,
                rusty_theme::radius(tokens.radius),
                &theme,
            );
        }
        DrawnCanvas {
            rect,
            nodes: canvas.nodes,
            slots: canvas.slots,
            actions: canvas.actions,
        }
    }

    /// `.ui-form-layout-designer__inspector { padding-top: 8px; border-top: 1px solid border }`.
    fn draw_inspector(&mut self, ui: &mut Ui, editable: bool) -> Option<FormLayoutChange> {
        let key = self.selected.clone()?;
        let inspector = self.inspector.as_mut()?;
        let node = find_form_layout_node(self.layout, &key)?.node.clone();
        let theme = Theme::of(ui);
        let mut draft = node;
        let changed = ui
            .vertical(|ui| {
                let top = ui.cursor().min.y;
                let width = ui.available_width();
                ui.painter().hline(
                    ui.cursor().min.x..=ui.cursor().min.x + width,
                    top + 0.5,
                    Stroke::new(1.0, theme.border()),
                );
                ui.add_space(8.0);
                ui.add_enabled_ui(editable, |ui| inspector(ui, &mut draft))
                    .inner
            })
            .inner;
        if !changed || !editable {
            return None;
        }
        // The node keeps its id whatever the inspector did.
        draft.id.clone_from(&key);
        let before: BTreeSet<_> = validate_form_layout(self.layout, self.types)
            .into_iter()
            .collect();
        let mut next = self.layout.clone();
        super::tree::update_form_layout_node(&mut next, &key, |node| *node = draft);
        let adds = validate_form_layout(&next, self.types)
            .into_iter()
            .any(|issue| !before.contains(&issue));
        if adds {
            return None;
        }
        *self.layout = next;
        Some(FormLayoutChange::Update { id: key })
    }

    /// Where a drop at `pointer` lands, from last frame's rects: an end slot, else before or after
    /// the innermost node under the pointer, by its half along its container's arrangement.
    fn drop_target(
        &self,
        memory: &Memory,
        item: &DragItem,
        pointer: Pos2,
    ) -> Option<(DropMark, FormLayoutPlace)> {
        let (kind, moved) = match item {
            DragItem::Node(id) => (
                find_form_layout_node(self.layout, id)?.node.kind.clone(),
                Some(id.as_str()),
            ),
            DragItem::Entry(entry) => (
                self.palette
                    .iter()
                    .find(|candidate| candidate.id == *entry)?
                    .kind
                    .clone(),
                None,
            ),
        };
        let home = moved
            .and_then(|id| find_form_layout_node(self.layout, id))
            .map(|found| (found.parent.map(str::to_owned), found.index));
        let excluded: BTreeSet<&str> = moved
            .and_then(|id| find_form_layout_node(self.layout, id))
            .map(|found| {
                flatten_form_layout(std::slice::from_ref(found.node))
                    .into_iter()
                    .map(|node| node.id.as_str())
                    .collect()
            })
            .unwrap_or_default();
        // A place's index counts the children without the moved node.
        let without_moved = |parent: &Option<String>, index: usize| match &home {
            Some((home_parent, home_index)) if home_parent == parent && *home_index < index => {
                index - 1
            }
            _ => index,
        };
        let allowed = |place: &FormLayoutPlace| {
            can_place_form_layout_node(self.layout, self.types, &kind, moved, place)
        };
        if let Some(slot) = memory.slots.iter().find(|slot| {
            slot.rect.contains(pointer)
                && slot
                    .parent
                    .as_deref()
                    .is_none_or(|parent| !excluded.contains(parent))
        }) {
            let place = FormLayoutPlace {
                parent: slot.parent.clone(),
                index: without_moved(&slot.parent, slot.len),
            };
            return allowed(&place).then(|| (DropMark::Slot(slot.parent.clone()), place));
        }
        let over = memory
            .nodes
            .iter()
            .filter(|node| node.rect.contains(pointer) && !excluded.contains(node.id.as_str()))
            .min_by(|a, b| a.rect.area().total_cmp(&b.rect.area()))?;
        let before = match over.arrangement {
            Arrangement::Stack => pointer.y < over.rect.center().y,
            Arrangement::Row | Arrangement::Grid => pointer.x < over.rect.center().x,
        };
        let index = if before { over.index } else { over.index + 1 };
        let place = FormLayoutPlace {
            parent: over.parent.clone(),
            index: without_moved(&over.parent, index),
        };
        let mark = if before {
            DropMark::Before(over.id.clone())
        } else {
            DropMark::After(over.id.clone())
        };
        allowed(&place).then_some((mark, place))
    }

    fn apply(
        &mut self,
        memory: &mut Memory,
        action: Action,
        editable: bool,
    ) -> Option<FormLayoutChange> {
        match action {
            Action::Select(id) => {
                *self.selected = Some(id);
                None
            }
            Action::Along(id, along) => {
                let ids: Vec<String> = flatten_form_layout(self.layout)
                    .into_iter()
                    .map(|node| node.id.clone())
                    .collect();
                let at = ids.iter().position(|candidate| *candidate == id)?;
                let target = match along {
                    Along::First => ids.first(),
                    Along::Last => ids.last(),
                    Along::Previous => at.checked_sub(1).and_then(|index| ids.get(index)),
                    Along::Next => ids.get(at + 1),
                }?
                .clone();
                *self.selected = Some(target.clone());
                memory.focus = Some(FocusTarget::Node(target));
                None
            }
            Action::Step(id, direction) => {
                let place = next_form_layout_place(self.layout, self.types, &id, direction)?;
                self.move_to(memory, &id, place, editable)
            }
            Action::Remove(id) => self.remove(memory, &id, editable),
            Action::Drag(item) => {
                if editable {
                    if let DragItem::Node(id) = &item {
                        *self.selected = Some(id.clone());
                    }
                    memory.drag = Some(item);
                }
                None
            }
            Action::Add(entry) => {
                let kind = self
                    .palette
                    .iter()
                    .find(|candidate| candidate.id == entry)?
                    .kind
                    .clone();
                let place = self.add_places().into_iter().find(|place| {
                    can_place_form_layout_node(self.layout, self.types, &kind, None, place)
                })?;
                self.insert(memory, &entry, place, editable)
            }
        }
    }

    /// The places a palette entry's node may go, best first: into the selected container, after
    /// the selected node, at the end of the top level.
    fn add_places(&self) -> Vec<FormLayoutPlace> {
        let mut places = Vec::new();
        if let Some(found) = self
            .selected
            .as_deref()
            .and_then(|key| find_form_layout_node(self.layout, key))
        {
            if self.types.arrangement_of(found.node).is_some() {
                places.push(FormLayoutPlace::new(
                    Some(&found.node.id),
                    found.node.children.as_ref().map_or(0, Vec::len),
                ));
            }
            places.push(FormLayoutPlace::new(found.parent, found.index + 1));
        }
        places.push(FormLayoutPlace::new(None, self.layout.len()));
        places
    }

    fn announce(memory: &mut Memory, text: String) {
        memory.announced = text;
        memory.count += 1;
    }

    fn container_name(&self, parent: Option<&str>) -> String {
        parent
            .and_then(|parent| find_form_layout_node(self.layout, parent))
            .map_or_else(
                || strings::FORM_LAYOUT_TOP_LEVEL.to_owned(),
                |found| self.types.label_of(found.node).to_owned(),
            )
    }

    fn move_to(
        &mut self,
        memory: &mut Memory,
        id: &str,
        place: FormLayoutPlace,
        editable: bool,
    ) -> Option<FormLayoutChange> {
        let found = find_form_layout_node(self.layout, id)?;
        if !editable {
            return None;
        }
        if found.parent.map(str::to_owned) == place.parent && found.index == place.index {
            // A drop on the node's own place leaves the layout as it was.
            return None;
        }
        let kind = found.node.kind.clone();
        if !can_place_form_layout_node(self.layout, self.types, &kind, Some(id), &place) {
            return None;
        }
        if !move_form_layout_node(self.layout, id, &place) {
            return None;
        }
        let label = self.label_of(id);
        let text = strings::form_layout_moved(
            &label,
            &self.container_name(place.parent.as_deref()),
            place.index + 1,
        );
        Self::announce(memory, text);
        *self.selected = Some(id.to_owned());
        memory.focus = Some(FocusTarget::Node(id.to_owned()));
        Some(FormLayoutChange::Move {
            id: id.to_owned(),
            place,
        })
    }

    fn insert(
        &mut self,
        memory: &mut Memory,
        entry: &str,
        place: FormLayoutPlace,
        editable: bool,
    ) -> Option<FormLayoutChange> {
        let entry = self
            .palette
            .iter()
            .find(|candidate| candidate.id == entry)?;
        if !editable
            || !can_place_form_layout_node(self.layout, self.types, &entry.kind, None, &place)
        {
            return None;
        }
        let node = (entry.create)();
        // A subtree repeating an id, of the layout or within itself, adds nothing.
        let mut ids: BTreeSet<&str> = flatten_form_layout(self.layout)
            .into_iter()
            .map(|node| node.id.as_str())
            .collect();
        if flatten_form_layout(std::slice::from_ref(&node))
            .into_iter()
            .any(|item| !ids.insert(item.id.as_str()))
        {
            return None;
        }
        let id = node.id.clone();
        if !insert_form_layout_node(self.layout, node, &place) {
            return None;
        }
        let label = self.label_of(&id);
        let text = strings::form_layout_added(
            &label,
            &self.container_name(place.parent.as_deref()),
            place.index + 1,
        );
        Self::announce(memory, text);
        *self.selected = Some(id.clone());
        memory.focus = Some(FocusTarget::Node(id.clone()));
        Some(FormLayoutChange::Insert { id, place })
    }

    fn remove(
        &mut self,
        memory: &mut Memory,
        id: &str,
        editable: bool,
    ) -> Option<FormLayoutChange> {
        let found = find_form_layout_node(self.layout, id)?;
        if !editable || found.node.locked {
            return None;
        }
        // Focus goes to the next sibling, else the one before, else the container, else the
        // canvas.
        let siblings: &[FormLayoutNode<D>] = match found.parent {
            None => self.layout,
            Some(parent) => find_form_layout_node(self.layout, parent)
                .and_then(|parent| parent.node.children.as_deref())
                .unwrap_or_default(),
        };
        let neighbour = siblings
            .get(found.index + 1)
            .or_else(|| {
                found
                    .index
                    .checked_sub(1)
                    .and_then(|index| siblings.get(index))
            })
            .map(|node| node.id.clone())
            .or_else(|| found.parent.map(str::to_owned));
        let label = self.label_of(id);
        remove_form_layout_node(self.layout, id)?;
        Self::announce(memory, strings::form_layout_removed(&label));
        self.selected.clone_from(&neighbour);
        memory.focus = Some(neighbour.map_or(FocusTarget::Canvas, FocusTarget::Node));
        Some(FormLayoutChange::Remove { id: id.to_owned() })
    }

    fn label_of(&self, id: &str) -> String {
        find_form_layout_node(self.layout, id)
            .map(|found| self.types.label_of(found.node).to_owned())
            .unwrap_or_default()
    }
}

/// What drawing the canvas found.
struct DrawnCanvas {
    rect: Rect,
    nodes: Vec<NodeRect>,
    slots: Vec<SlotRect>,
    actions: Vec<Action>,
}

impl Canvas<'_> {
    /// A container's children by its arrangement, `gap` 8 pixels, then its end slot.
    fn children<D>(
        &mut self,
        ui: &mut Ui,
        nodes: &[FormLayoutNode<D>],
        parent: Option<&str>,
        (arrangement, columns): (Arrangement, Option<usize>),
        name: &str,
        leaf: &mut dyn FnMut(&mut Ui, &FormLayoutNode<D>, FormLayoutMode),
    ) {
        let slot = usize::from(self.editable);
        // `.ui-form-layout-designer__children { display: grid; gap: 8px }`.
        arrange(
            ui,
            arrangement,
            columns,
            nodes.len() + slot,
            Space::Md,
            |ui, index| match nodes.get(index) {
                Some(node) => {
                    ui.push_id(&node.id, |ui| {
                        self.node(ui, node, parent, index, arrangement, leaf);
                    });
                }
                None => self.slot(ui, parent, nodes.len(), name),
            },
        );
    }

    /// `.ui-form-layout-designer__slot { min-height: 12px; border: 1px dashed transparent }`.
    fn slot(&mut self, ui: &mut Ui, parent: Option<&str>, len: usize, name: &str) {
        let theme = Theme::of(ui);
        let (rect, response) =
            ui.allocate_exact_size(vec2(ui.available_width(), 12.0), Sense::hover());
        let label = strings::form_layout_drop_at_end(name);
        widget_info(&response, &|| {
            WidgetInfo::labeled(egui::Role::Group, true, &label)
        });
        let parent = parent.map(str::to_owned);
        if self.mark == Some(&DropMark::Slot(parent.clone())) {
            let mut shapes = Vec::new();
            dashed_frame(&mut shapes, rect, Stroke::new(1.0, theme.accent()));
            ui.painter().extend(shapes);
        }
        self.slots.push(SlotRect { parent, len, rect });
    }

    fn node<D>(
        &mut self,
        ui: &mut Ui,
        node: &FormLayoutNode<D>,
        parent: Option<&str>,
        index: usize,
        arrangement: Arrangement,
        leaf: &mut dyn FnMut(&mut Ui, &FormLayoutNode<D>, FormLayoutMode),
    ) {
        let theme = Theme::of(ui);
        let tokens = theme.tokens;
        let id = self.base.with(("node", &node.id));
        let label = self.types.label_of(node).to_owned();
        let selected = self.selected == Some(node.id.as_str());
        let can_edit = self.editable && !node.locked;
        // The node's own hit area goes first, from last frame's rect, so the widgets inside it
        // take their own presses. Only the selected node, else the first, is a Tab stop.
        let last = self
            .last
            .iter()
            .find(|drawn| drawn.id == node.id)
            .map_or(Rect::NOTHING, |drawn| drawn.rect);
        let tab_stop = self.tab_stop == Some(node.id.as_str());
        let hit = ui.interact(
            last,
            id,
            if tab_stop {
                Sense::click()
            } else {
                Sense::CLICK
            },
        );
        if self.focus == Some(&FocusTarget::Node(node.id.clone())) {
            hit.request_focus();
        }
        widget_info(&hit, &|| {
            WidgetInfo::labeled(egui::Role::Group, true, &label)
        });
        accesskit_node(ui.ctx(), hit.id, &mut |builder| {
            builder.set_description(strings::FORM_LAYOUT_KEYS);
            if selected {
                builder.set_selected(true);
            }
        });
        let dragging = self.dragging == Some(node.id.as_str());
        // `.ui-form-layout-designer__node { padding: 4px 6px 6px; border: 1px solid border;
        // background: surface }`, `[data-selected] { border-color: accent; background: selected }`.
        let (fill, border) = if selected {
            (theme.selected(), theme.accent())
        } else {
            (theme.surface(), theme.border())
        };
        let frame = Frame::new()
            .inner_margin(Margin {
                left: 6,
                right: 6,
                top: 4,
                bottom: 6,
            })
            .fill(fill)
            .stroke(if node.locked {
                Stroke::NONE
            } else {
                Stroke::new(1.0, border)
            })
            .corner_radius(rusty_theme::radius(tokens.radius));
        let response = ui
            .scope(|ui| {
                if dragging {
                    ui.multiply_opacity(tokens.dragging_opacity);
                }
                frame
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.spacing_mut().item_spacing.y = 0.0;
                        self.header(ui, node, &label, can_edit, id);
                        // `.ui-form-layout-designer__body { min-width: 0 }`.
                        match self.types.arrangement_of(node) {
                            Some(own) => {
                                self.children(
                                    ui,
                                    node.children.as_deref().unwrap_or_default(),
                                    Some(&node.id),
                                    (own, node.columns),
                                    &label,
                                    leaf,
                                );
                            }
                            None => {
                                ui.add_enabled_ui(self.enabled, |ui| {
                                    leaf(ui, node, FormLayoutMode::Design);
                                });
                            }
                        }
                    })
                    .response
            })
            .inner;
        let rect = response.rect;
        let painter = ui.painter();
        if node.locked {
            // `[data-locked] { border-style: dashed }`.
            let mut shapes = Vec::new();
            dashed_frame(&mut shapes, rect, Stroke::new(1.0, border));
            painter.extend(shapes);
        }
        // `[data-position='before'] { box-shadow: inset 0 3px 0 accent }`, and after at the
        // bottom.
        let line = match self.mark {
            Some(DropMark::Before(target)) if *target == node.id => Some(Rect::from_min_max(
                rect.min,
                egui::pos2(rect.max.x, rect.min.y + 3.0),
            )),
            Some(DropMark::After(target)) if *target == node.id => Some(Rect::from_min_max(
                egui::pos2(rect.min.x, rect.max.y - 3.0),
                rect.max,
            )),
            _ => None,
        };
        if let Some(line) = line {
            painter.add(Shape::rect_filled(line, 0.0, theme.accent()));
        }
        if hit.has_focus() && focus_visible(&hit) {
            paint_focus_halo(painter, rect, rusty_theme::radius(tokens.radius), &theme);
        }
        self.nodes.push(NodeRect {
            id: node.id.clone(),
            parent: parent.map(str::to_owned),
            index,
            arrangement,
            rect,
        });
        if hit.clicked() || hit.gained_focus() {
            self.actions.push(Action::Select(node.id.clone()));
        }
        if hit.has_focus() {
            self.keys(ui, node);
        }
    }

    /// The node's own keys, read while it has focus itself (not a field of its preview).
    fn keys<D>(&mut self, ui: &Ui, node: &FormLayoutNode<D>) {
        let id = node.id.clone();
        let along = [
            (Key::ArrowUp, Along::Previous),
            (Key::ArrowDown, Along::Next),
            (Key::Home, Along::First),
            (Key::End, Along::Last),
        ];
        let mut handled = false;
        // Alt+Arrow first: a plain arrow's pattern would also match it.
        for (key, direction) in [
            (Key::ArrowUp, FormLayoutDirection::Previous),
            (Key::ArrowDown, FormLayoutDirection::Next),
        ] {
            if ui.input_mut(|input| input.consume_key(Modifiers::ALT, key)) {
                self.actions.push(Action::Step(id.clone(), direction));
                handled = true;
            }
        }
        for (key, way) in along {
            if ui.input_mut(|input| input.consume_key(Modifiers::NONE, key)) {
                self.actions.push(Action::Along(id.clone(), way));
                handled = true;
            }
        }
        for key in [Key::Delete, Key::Backspace] {
            if ui.input_mut(|input| input.consume_key(Modifiers::NONE, key)) {
                self.actions.push(Action::Remove(id.clone()));
                handled = true;
            }
        }
        if handled {
            // Arrow keys would also move focus by egui's own directional navigation.
            ui.memory_mut(|memory| memory.move_focus(egui::FocusDirection::None));
        }
    }

    /// `.ui-form-layout-designer__header { display: flex; align-items: center; gap: 4px;
    /// min-height: 28px }`: the handle, the label and the Remove button.
    fn header<D>(
        &mut self,
        ui: &mut Ui,
        node: &FormLayoutNode<D>,
        label: &str,
        can_edit: bool,
        id: Id,
    ) {
        let theme = Theme::of(ui);
        let tokens = theme.tokens;
        let remove_width_id = id.with("remove-width");
        let remove_width: f32 = ui
            .data(|data| data.get_temp(remove_width_id))
            .unwrap_or(28.0);
        ui.horizontal(|ui| {
            ui.set_min_height(28.0);
            ui.spacing_mut().item_spacing.x = 4.0;
            if can_edit {
                let handle = ui
                    .add(
                        Button::icon(Glyph::GripVertical, strings::form_layout_move(label))
                            .size(Size::Sm),
                    )
                    .interact(Sense::CLICK | Sense::DRAG)
                    .on_hover_cursor(CursorIcon::Grab);
                let handle = crate::common::drag::primary(handle);
                if handle.drag_started() {
                    self.actions
                        .push(Action::Drag(DragItem::Node(node.id.clone())));
                } else if handle.clicked() {
                    self.actions.push(Action::Select(node.id.clone()));
                }
            }
            // `.ui-form-layout-designer__title { flex: 1 1 0; color: muted; font-size: sm;
            // text-overflow: ellipsis; white-space: nowrap }`.
            let room = if can_edit { remove_width + 4.0 } else { 0.0 };
            let width = (ui.available_width() - room).max(0.0);
            let font = theme.font(tokens.font_size_sm, Weight::Regular);
            let mut job = LayoutJob::simple_singleline(label.to_owned(), font, theme.muted());
            job.wrap = egui::text::TextWrapping::truncate_at_width(width);
            job.halign = Align::LEFT;
            let title = ui.fonts_mut(|fonts| fonts.layout_job(job));
            let (rect, _) = ui.allocate_exact_size(vec2(width, title.size().y), Sense::hover());
            ui.painter().galley(rect.min, title, theme.muted());
            if can_edit {
                let remove = ui.add(
                    Button::icon(Glyph::XMark, strings::form_layout_remove(label)).size(Size::Sm),
                );
                ui.data_mut(|data| data.insert_temp(remove_width_id, remove.rect.width()));
                if remove.clicked() {
                    self.actions.push(Action::Remove(node.id.clone()));
                }
            }
        });
    }
}

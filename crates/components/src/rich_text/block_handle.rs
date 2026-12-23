//! `BlockHandle` (RC-RICH-TEXT-EDITOR-9): the grip and menu button beside the top-level block
//! under the pointer or holding the selection, as ui-components' `block-handle.tsx`.

use egui::{
    CursorIcon, Key, LayerId, Layout, Order, Pos2, Rect, Sense, Stroke, Ui, UiBuilder, pos2, vec2,
};
use rusty_theme::{Size, Theme};

use super::engine::BlockId;
use super::{BlockDirection, RichTextCommand, RichTextController, block_items, wrap_items};
use crate::button::Button;
use crate::common::drag;
use crate::common::layer::{in_layer, pointer_over};
use crate::glyph::Glyph;
use crate::menu::{DropdownMenu, MenuItem};

/// `blockActions`: labels a block's menu button.
const BLOCK_ACTIONS: &str = "Block actions";
/// `turnInto`: the submenu that changes a block's type.
const TURN_INTO: &str = "Turn into";
const MOVE_UP: &str = "Move up";
const MOVE_DOWN: &str = "Move down";
const DUPLICATE: &str = "Duplicate";
const DELETE: &str = "Delete";

/// `.ui-block-handle { inset-inline-start: 2px }`.
const INSET: f32 = 2.0;
/// `.ui-block-handle__grip`: a 14px glyph column.
const GRIP: f32 = 14.0;

/// A block's drag in progress.
#[derive(Clone, Copy, Debug)]
struct Drag {
    block: BlockId,
    /// The document's version when the drag started: a drag belongs to that document.
    version: u64,
    /// Escape cancelled it; it ends without a drop.
    cancelled: bool,
}

/// What the handle keeps between frames.
#[derive(Clone, Debug, Default)]
struct Memory {
    /// The block the handle stands at.
    block: Option<BlockId>,
    /// Where the handle was drawn.
    rect: Option<Rect>,
    drag: Option<Drag>,
    /// The block menu is open.
    menu_open: bool,
    /// Focus is on the menu button.
    focused: bool,
}

/// The block handle (RC-RICH-TEXT-EDITOR-9): beside the top-level block under the pointer (or,
/// while the document, the handle or its menu has focus, the first block the selection
/// touches), a grip that drags the block between the top-level blocks and a menu button whose
/// menu turns the block into another type, moves, duplicates or deletes it. The surface keeps a
/// gutter for the controls it draws. Draw it in the editor's
/// [`chrome`](super::RichTextEditor::chrome).
///
/// ```no_run
/// # egui::__run_test_ui(|ui| {
/// use rusty_components::{BlockHandle, RichTextDocument, RichTextEditor};
/// let mut notes = RichTextDocument::empty();
/// RichTextEditor::new("Notes", &mut notes)
///     .chrome(|ui, editor| BlockHandle::new().show(ui, editor))
///     .show(ui);
/// # });
/// ```
#[derive(Clone, Copy, Debug)]
#[must_use = "show it with `.show(ui, controller)`"]
pub struct BlockHandle {
    grip: bool,
    menu: bool,
}

impl Default for BlockHandle {
    fn default() -> Self {
        Self::new()
    }
}

impl BlockHandle {
    /// A handle with a grip and a menu button.
    pub fn new() -> Self {
        Self {
            grip: true,
            menu: true,
        }
    }

    /// Whether the handle has the grip, and dragging (RC-RICH-TEXT-EDITOR-9.4); on by default.
    pub fn grip(mut self, grip: bool) -> Self {
        self.grip = grip;
        self
    }

    /// Whether the handle has the menu button; on by default.
    pub fn menu(mut self, menu: bool) -> Self {
        self.menu = menu;
        self
    }

    /// The gutter the surface keeps for these controls (`data-gutter`):
    /// `.ui-rich-text-editor__surface[data-gutter='both'] { padding-inline-start: 36px }`,
    /// `'grip'` 22px, `'menu'` 24px.
    fn gutter(self) -> Option<f32> {
        match (self.grip, self.menu) {
            (true, true) => Some(36.0),
            (true, false) => Some(22.0),
            (false, true) => Some(24.0),
            (false, false) => None,
        }
    }

    /// Shows the handle at its block.
    pub fn show(self, ui: &mut Ui, controller: &mut RichTextController<'_>) {
        let Some(gutter) = self.gutter() else {
            return;
        };
        controller.keep_gutter(gutter);
        let memory_id = controller.content().with("block-handle");
        let mut memory: Memory = ui.data(|data| data.get_temp(memory_id)).unwrap_or_default();
        let surface = controller.surface_rect();
        if !controller.is_editable() || surface.is_none() {
            memory = Memory::default();
            ui.data_mut(|data| data.insert_temp(memory_id, memory));
            return;
        }
        let Some(surface) = surface else {
            return;
        };
        let blocks = controller.visible_blocks();
        memory.block = target(ui, controller, &memory, surface, &blocks);
        let Some(block) = memory.block else {
            memory.rect = None;
            ui.data_mut(|data| data.insert_temp(memory_id, memory));
            return;
        };
        let Some(block_rect) = controller.block_rect(block) else {
            ui.data_mut(|data| data.insert_temp(memory_id, memory));
            return;
        };
        let height = Size::Xs.control_height(Theme::of(ui).tokens);
        let width = if self.grip { GRIP } else { 0.0 } + if self.menu { height } else { 0.0 };
        let rect = Rect::from_min_size(
            pos2(surface.left() + INSET, block_rect.top()),
            vec2(width, height),
        );
        memory.rect = Some(rect);
        if !surface.intersects(rect) {
            ui.data_mut(|data| data.insert_temp(memory_id, memory));
            return;
        }
        let mut child = ui.new_child(
            UiBuilder::new()
                .id_salt(memory_id)
                .max_rect(rect)
                .layout(Layout::left_to_right(egui::Align::Center)),
        );
        child.spacing_mut().item_spacing = vec2(0.0, 0.0);
        if memory.drag.is_some() {
            // `.ui-block-handle[data-dragging] { opacity: var(--ref-dragging-opacity) }`.
            child.set_opacity(Theme::of(ui).tokens.dragging_opacity);
        }
        if self.grip {
            grip(&mut child, controller, &mut memory, block, surface, &blocks);
        }
        if self.menu {
            menu(&mut child, controller, &mut memory, block);
        }
        ui.data_mut(|data| data.insert_temp(memory_id, memory));
    }
}

/// The block the handle stands at: the one beside the pointer (kept while the pointer is over
/// the handle or dragging), else the first selected block while the document, the handle or its
/// menu has focus.
fn target(
    ui: &Ui,
    controller: &RichTextController<'_>,
    memory: &Memory,
    surface: Rect,
    blocks: &[(BlockId, Rect)],
) -> Option<BlockId> {
    if memory.drag.is_some() || memory.menu_open {
        return memory.block;
    }
    let pointer = ui
        .ctx()
        .pointer_hover_pos()
        .map(|at| in_layer(ui.ctx(), ui.layer_id(), at));
    if let (Some(at), Some(rect)) = (pointer, memory.rect)
        && rect.contains(at)
        && memory.block.is_some()
    {
        return memory.block;
    }
    if let Some(at) = pointer
        && pointer_over(ui, surface)
        && let Some(nearest) = nearest(blocks, at)
    {
        return Some(nearest);
    }
    let focused = controller.document_focused() || memory.focused;
    if focused {
        return controller.selected_block();
    }
    None
}

/// The block whose rows hold `at`'s height, or in a gap the nearer one.
fn nearest(blocks: &[(BlockId, Rect)], at: Pos2) -> Option<BlockId> {
    blocks
        .iter()
        .min_by(|(_, a), (_, b)| {
            let distance = |rect: &Rect| {
                if rect.y_range().contains(at.y) {
                    0.0
                } else {
                    (rect.top() - at.y).abs().min((rect.bottom() - at.y).abs())
                }
            };
            distance(a).total_cmp(&distance(b))
        })
        .map(|(id, _)| *id)
}

/// The gap a block dragged to `y` lands in: before the first block whose middle lies below it,
/// or after the last; with the gap's height on screen.
fn gap_at(
    controller: &RichTextController<'_>,
    blocks: &[(BlockId, Rect)],
    y: f32,
) -> Option<(usize, f32)> {
    for (id, rect) in blocks {
        if rect.center().y > y {
            let (index, _) = controller.top_index(*id)?;
            return Some((index, rect.top()));
        }
    }
    let (id, rect) = blocks.last()?;
    let (index, _) = controller.top_index(*id)?;
    Some((index + 1, rect.bottom()))
}

/// The grip (RC-RICH-TEXT-EDITOR-9.2): drags its block into the gap nearest the pointer.
fn grip(
    ui: &mut Ui,
    controller: &mut RichTextController<'_>,
    memory: &mut Memory,
    block: BlockId,
    surface: Rect,
    blocks: &[(BlockId, Rect)],
) {
    let theme = Theme::of(ui);
    let height = ui.max_rect().height();
    let (rect, response) = ui.allocate_exact_size(vec2(GRIP, height), Sense::DRAG);
    let response = drag::primary(response);
    // `.ui-block-handle { color: var(--ref-muted) }`; the glyph at `--ref-icon-size-md`.
    let icon = vec2(GRIP, theme.tokens.icon_size_md);
    Glyph::GripVertical.paint(
        ui.painter(),
        Rect::from_center_size(rect.center(), icon),
        theme.muted(),
    );
    if response.hovered() || response.dragged() {
        ui.ctx().set_cursor_icon(if response.dragged() {
            CursorIcon::Grabbing
        } else {
            CursorIcon::Grab
        });
    }
    if response.drag_started() {
        memory.drag = Some(Drag {
            block,
            version: controller.version(),
            cancelled: false,
        });
    }
    let Some(mut drag) = memory.drag else {
        return;
    };
    if ui.input(|input| input.key_pressed(Key::Escape)) {
        drag.cancelled = true;
    }
    let current = drag.version == controller.version() && !drag.cancelled;
    let latest = ui.ctx().pointer_latest_pos();
    let gap = latest
        .filter(|at| surface.contains(*at) && current)
        .and_then(|at| gap_at(controller, blocks, at.y));
    // The drop indicator: `.ui-block-handle__drop-indicator { inset-inline: 4px; height: 2px;
    // margin-top: -1px; background: var(--ref-accent) }`, shown where the drop would move it.
    let moves = gap.filter(|(gap, _)| {
        controller
            .top_index(drag.block)
            .is_some_and(|(index, _)| *gap != index && *gap != index + 1)
    });
    if let Some((_, y)) = moves {
        let painter = ui.ctx().layer_painter(LayerId::new(
            Order::Foreground,
            controller.content().with("drop-indicator"),
        ));
        painter.hline(
            surface.left() + 4.0..=surface.right() - 4.0,
            y,
            Stroke::new(2.0, theme.accent()),
        );
    }
    if response.drag_stopped() || !response.dragged() && !response.drag_started() {
        if let Some((gap, _)) = moves
            && response.drag_stopped()
        {
            controller.drop_block(drag.block, gap, drag.version);
        }
        memory.drag = None;
        return;
    }
    memory.drag = Some(drag);
}

/// The menu button and its menu (RC-RICH-TEXT-EDITOR-9.3).
fn menu(ui: &mut Ui, controller: &mut RichTextController<'_>, memory: &mut Memory, block: BlockId) {
    // `.ui-block-handle__menu.ui-button[data-content='icon'] { width: 18px; padding: 0 }`; the
    // extra-small icon button is the nearest square.
    let trigger = Button::icon(Glyph::EllipsisVertical, BLOCK_ACTIONS)
        .size(Size::Xs)
        .tooltip(BLOCK_ACTIONS);
    let (response, chosen) = DropdownMenu::from_button(trigger)
        .chevron(false)
        .size(Size::Sm)
        .show(ui, |menu| {
            let mut chosen = None;
            let turn_into = MenuItem::new(TURN_INTO);
            menu.submenu(turn_into, |menu| {
                for item in block_items().into_iter().chain(wrap_items()) {
                    if !controller.supports(&item.command) {
                        continue;
                    }
                    let row = MenuItem::new(item.label.clone())
                        .glyph(item.glyph)
                        .enabled(controller.can(&item.command));
                    if menu.add(row).clicked() {
                        chosen = Some(item.command);
                    }
                }
            });
            for (label, command) in [
                (MOVE_UP, RichTextCommand::move_block(BlockDirection::Up)),
                (MOVE_DOWN, RichTextCommand::move_block(BlockDirection::Down)),
                (DUPLICATE, RichTextCommand::DuplicateBlock),
                (DELETE, RichTextCommand::DeleteBlock),
            ] {
                let row = MenuItem::new(label).enabled(controller.can(&command));
                if menu.add(row).clicked() {
                    chosen = Some(command);
                }
            }
            chosen
        });
    if response.clicked() && !memory.menu_open {
        // Opening selects the block, unless the selection spans it among others.
        controller.select_block(block);
    }
    memory.menu_open = chosen.is_some();
    memory.focused = response.has_focus();
    controller.track_focus(&response);
    controller.note_focus(memory.menu_open);
    let refocus_id = response.id.with("refocus");
    if let Some(command) = chosen.flatten() {
        memory.menu_open = false;
        if !controller.run(command) {
            controller.focus();
        }
        ui.data_mut(|data| data.insert_temp(refocus_id, true));
    } else if ui
        .data_mut(|data| data.remove_temp::<bool>(refocus_id))
        .is_some()
    {
        // The closing menu hands focus back to its button: take it to the document.
        controller.focus();
    }
}

//! The open list of a picker: a floating listbox of options, headings, the add row and status
//! lines (RC-COMBOBOX-2.6, RC-COMBOBOX-2.7, RC-SELECT-FIELD-3).

use std::collections::HashMap;

use egui::{Context, Id, Order, Rect, Sense, accesskit::Role, vec2};
use rusty_theme::{Size, Theme};

use super::{
    Row, RowKey, RowLook, option_row, popup_frame, section_header, text_row, tree::TreeLook,
};
use crate::{
    Placement, PlacementAlign, TextMatchQuery,
    overlay::{Float, height_left},
    strings,
};

/// `.ui-combobox__listbox { max-height: 20rem }`: how tall the rows get before they scroll.
pub(crate) const MAX_HEIGHT: f32 = 320.0;

/// Content drawn above the list, such as filters or a search box.
pub(crate) type Header<'h> = Box<dyn FnOnce(&mut egui::Ui) + 'h>;

/// What the list is given.
pub(crate) struct List<'r, 'h> {
    pub id: Id,
    pub anchor: Rect,
    pub rows: &'r [Row<'r>],
    pub size: Size,
    pub selected: &'r [String],
    pub multiple: bool,
    pub label: &'r str,
    pub query: Option<&'r TextMatchQuery>,
    pub header: Option<Header<'h>>,
    /// Draws a check before every option: a multiple select.
    pub checkboxes: bool,
    /// The chosen ids of a full multiple select, whose other options cannot be picked now.
    pub full: Option<&'r [String]>,
    /// Draws the rows as a tree: depth, expand buttons and partial checks by option id.
    pub tree: Option<&'r HashMap<String, TreeLook>>,
}

/// What the list reports.
pub(crate) struct Shown {
    pub rect: Rect,
    pub activated: Option<RowKey>,
    /// The tree branch whose expand button was pressed.
    pub expand: Option<String>,
    /// The tree row whose checkbox was pressed.
    pub check: Option<String>,
    pub pressed_inside: bool,
}

/// The id of a row, which the input names as its active descendant.
pub(crate) fn row_id(list: Id, key: &RowKey) -> Id {
    match key {
        RowKey::Option(option) => list.with(("option", option.as_str())),
        RowKey::Create => list.with("create"),
    }
}

/// The row the focused input names as its active descendant: the highlighted one, while the list
/// draws it.
pub(crate) fn active_row(list: Id, rows: &[Row<'_>], highlight: Option<&RowKey>) -> Option<Id> {
    let key = highlight?;
    rows.iter()
        .any(|row| row.key().as_ref() == Some(key))
        .then(|| row_id(list, key))
}

impl List<'_, '_> {
    pub(crate) fn show(self, ctx: &Context, highlight: &mut Option<RowKey>, scroll: bool) -> Shown {
        let theme = Theme::of_ctx(ctx);
        let width = self.anchor.width();
        let float = Float {
            anchor: Some(self.anchor),
            placement: Placement::BOTTOM.align(PlacementAlign::Start),
            // `DEFAULT_DROPDOWN_OFFSET`.
            offset: 4.0,
            cross_offset: 0.0,
            flip: true,
            arrow: false,
            // `min-width: var(--ui-trigger-width)`; wide options wrap within it.
            max_width: width,
            min_width: width,
            frame: popup_frame(&theme),
        };
        let mut activated = None;
        let mut expand = None;
        let mut check = None;
        let List {
            id,
            rows,
            size,
            selected,
            multiple,
            label,
            query,
            header,
            checkboxes,
            full,
            tree,
            ..
        } = self;
        let ((), rect, _, _) = float.show(ctx, id.with("popup"), Order::Foreground, |ui| {
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
            if let Some(header) = header {
                // `.ui-combobox__list-header { padding: 6px 8px; border-bottom: 1px }`.
                egui::Frame::new()
                    .inner_margin(egui::Margin::symmetric(8, 6))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
                            header(ui);
                        });
                    });
                let line = ui.max_rect().x_range();
                let y = ui.cursor().top();
                ui.painter()
                    .hline(line, y, egui::Stroke::new(1.0, theme.border()));
            }
            // `.ui-combobox__listbox { padding: 4px; gap: 1px }`, lower when the window has less
            // room (RC-OVERLAY-1.5).
            let list = egui::ScrollArea::vertical()
                .id_salt(id.with("scroll"))
                .max_height(height_left(ui).min(MAX_HEIGHT))
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    egui::Frame::new()
                        .inner_margin(egui::Margin::same(4))
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing = vec2(0.0, 1.0);
                            for row in rows {
                                let key = row.key();
                                let highlighted = key.is_some() && key == *highlight;
                                let response = match row {
                                    Row::Header(text) => {
                                        section_header(ui, text);
                                        continue;
                                    }
                                    Row::Message(text) => {
                                        text_row(ui, id.with("message"), text, size, None);
                                        continue;
                                    }
                                    Row::Create(text) => text_row(
                                        ui,
                                        id.with("create"),
                                        &strings::create_option(text),
                                        size,
                                        Some(highlighted),
                                    ),
                                    Row::Option(option) => {
                                        let selected = selected.contains(&option.id);
                                        let blocked =
                                            full.is_some_and(|chosen| !chosen.contains(&option.id));
                                        let parts = option_row(
                                            ui,
                                            id.with(("option", option.id.as_str())),
                                            option,
                                            &RowLook {
                                                size,
                                                highlighted,
                                                selected,
                                                checkbox: checkboxes.then_some(selected),
                                                query,
                                                tree: tree
                                                    .and_then(|looks| looks.get(&option.id))
                                                    .copied(),
                                                blocked,
                                            },
                                        );
                                        if parts.expand.is_some_and(|part| part.clicked()) {
                                            expand = Some(option.id.clone());
                                        }
                                        if parts.check.is_some_and(|part| part.clicked()) {
                                            check = Some(option.id.clone());
                                        }
                                        parts.row
                                    }
                                };
                                if response.hovered()
                                    && ui.input(|input| input.pointer.delta() != egui::Vec2::ZERO)
                                {
                                    highlight.clone_from(&key);
                                }
                                if highlighted && scroll {
                                    response.scroll_to_me(None);
                                }
                                if response.clicked() {
                                    activated = key;
                                }
                            }
                        });
                });
            let list_rect = list.inner_rect;
            let label = label.to_owned();
            let is_tree = tree.is_some();
            ui.ctx().accesskit_node_builder(id, |node| {
                node.set_role(if is_tree { Role::Tree } else { Role::ListBox });
                if !label.is_empty() {
                    node.set_label(label.clone());
                }
                if multiple {
                    node.set_multiselectable();
                }
            });
            ui.interact(list_rect, id, Sense::hover());
        });
        let pressed_inside = ctx.input(|input| {
            input.pointer.any_pressed()
                && input
                    .pointer
                    .interact_pos()
                    .is_some_and(|pos| rect.contains(pos))
        });
        Shown {
            rect,
            activated,
            expand,
            check,
            pressed_inside,
        }
    }
}

//! The open list of a picker: a floating listbox of options, headings, the add row and status
//! lines (RC-COMBOBOX-2.6, RC-COMBOBOX-2.7, RC-SELECT-FIELD-3).

use std::collections::HashMap;

use egui::{Context, Id, Order, Rect, Sense, accesskit::Role, vec2};
use rusty_theme::{Size, Theme, Weight};

use super::{
    HEADER_PADDING, ROW_PADDING, Row, RowKey, RowLook, option_row, section_header, text_row,
    tree::TreeLook, window::RowWindow,
};
use crate::{
    Placement, PlacementAlign, TextMatchQuery,
    common::{access::accesskit_node, part::slice_part, press::pressed_within},
    overlay::{Float, height_left},
    strings,
};

/// `.ui-combobox__listbox { max-height: 20rem }`: how tall the rows get before they scroll.
pub(crate) const MAX_HEIGHT: f32 = 320.0;

/// Past this many rows only those near the view are drawn, as ui-components virtualizes a list by
/// itself (UIC-SELECT-FIELD-7.3).
const AUTO_VIRTUALIZE_ROWS: usize = 100;

/// `.ui-combobox__listbox { gap: 1px }`.
const ROW_GAP: f32 = 1.0;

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
        .any(|row| row.is_at(key))
        .then(|| row_id(list, key))
}

/// The usual height of each row, until it has been drawn.
fn usual_heights(ui: &egui::Ui, theme: &Theme, rows: &[Row<'_>], size: Size) -> Vec<f32> {
    let tokens = theme.tokens;
    let control = size.control_height(tokens);
    let line = |font: egui::FontId| ui.fonts_mut(|fonts| fonts.row_height(&font));
    let label = line(theme.control_font(size, Weight::Regular));
    let description = line(theme.font(tokens.font_size_sm, Weight::Regular));
    let heading = line(theme.font(tokens.font_size_xs, Weight::Strong)) + HEADER_PADDING;
    let guess = |row: &Row<'_>| match row {
        Row::Header(_) => heading,
        Row::Option(option) if option.described().is_some() => {
            control.max(label + description + ROW_PADDING)
        }
        Row::Option(_) | Row::Create(_) | Row::Message(_) => control,
    };
    rows.iter().map(guess).collect()
}

/// What tells a long list's rows from others: their kinds and ids, at `width`.
fn rows_key(rows: &[Row<'_>], width: f32) -> u64 {
    let ids = rows.iter().map(|row| match row {
        Row::Header(text) => (0_u8, *text),
        Row::Option(option) => (1, option.id.as_str()),
        Row::Create(text) => (2, text.as_str()),
        Row::Message(text) => (3, text.as_str()),
    });
    egui::util::hash((width.to_bits(), ids.collect::<Vec<_>>()))
}

/// What the presses on the rows did.
#[derive(Default)]
struct Pressed {
    activated: Option<RowKey>,
    expand: Option<String>,
    check: Option<String>,
}

impl List<'_, '_> {
    pub(crate) fn show(self, ctx: &Context, highlight: &mut Option<RowKey>, scroll: bool) -> Shown {
        let theme = Theme::of_ctx(ctx);
        let width = self.anchor.width();
        let float = Float {
            // `min-width: var(--ui-trigger-width)`; wide options wrap within it.
            max_width: width,
            min_width: width,
            ..super::field_popup(
                &theme,
                self.anchor,
                Placement::BOTTOM.align(PlacementAlign::Start),
            )
        };
        let mut pressed = Pressed::default();
        let mut list = self;
        let header = list.header.take();
        let id = list.id;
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
            let members = crate::common::access::Members::of(ui);
            let area = egui::ScrollArea::vertical()
                .id_salt(id.with("scroll"))
                .max_height(height_left(ui).min(MAX_HEIGHT))
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    egui::Frame::new()
                        .inner_margin(egui::Margin::same(4))
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing = vec2(0.0, ROW_GAP);
                            if list.rows.len() > AUTO_VIRTUALIZE_ROWS {
                                list.near_rows(ui, &theme, highlight, scroll, &mut pressed);
                                return;
                            }
                            for row in list.rows {
                                let is_highlighted =
                                    highlight.as_ref().is_some_and(|key| row.is_at(key));
                                let response =
                                    list.row(ui, row, is_highlighted, highlight, &mut pressed);
                                if let Some(response) =
                                    response.filter(|_| is_highlighted && scroll)
                                {
                                    response.scroll_to_me(None);
                                }
                            }
                        });
                });
            // egui answers the room a scroll area was given, not what a short list leaves of it: as
            // tall as that, the list would take the pointer from a text box under its room.
            let mut list_rect = area.inner_rect;
            list_rect.max.y = list_rect.max.y.min(list_rect.min.y + area.content_size.y);
            let label = list.label.to_owned();
            let is_tree = list.tree.is_some();
            let count = list.rows.iter().filter(|row| row.is_choice()).count();
            accesskit_node(ui.ctx(), id, &mut |node| {
                node.set_role(if is_tree { Role::Tree } else { Role::ListBox });
                if !label.is_empty() {
                    node.set_label(label.clone());
                }
                if list.multiple {
                    node.set_multiselectable();
                }
                if list.rows.len() > AUTO_VIRTUALIZE_ROWS {
                    node.set_size_of_set(count);
                }
            });
            members.join(&ui.interact(list_rect, id, Sense::hover()));
        });
        let pressed_inside = pressed_within(ctx, rect);
        Shown {
            rect,
            activated: pressed.activated,
            expand: pressed.expand,
            check: pressed.check,
            pressed_inside,
        }
    }

    /// Draws the rows within a list's height of the view and the highlighted one, with room for
    /// the others (RC-SELECT-FIELD-3.7).
    fn near_rows(
        &self,
        ui: &mut egui::Ui,
        theme: &Theme,
        highlight: &mut Option<RowKey>,
        scroll: bool,
        pressed: &mut Pressed,
    ) {
        let at = highlight
            .as_ref()
            .and_then(|key| self.rows.iter().position(|row| row.is_at(key)));
        let window = RowWindow {
            id: self.id.with("heights"),
            key: rows_key(self.rows, ui.available_width()),
            gap: ROW_GAP,
            reach: MAX_HEIGHT,
            at,
            scroll,
        };
        let guess = |ui: &egui::Ui| usual_heights(ui, theme, self.rows, self.size);
        // The rows counted so far, and the options among them.
        let (mut counted, mut options) = (0, 0);
        window.show(ui, &guess, &mut |ui, index| {
            let row = self.rows.get(index)?;
            let before = slice_part(self.rows, counted..index).iter();
            options += before.filter(|row| row.is_choice()).count();
            counted = index;
            let response = self.row(ui, row, at == Some(index), highlight, pressed)?;
            accesskit_node(ui.ctx(), response.id, &mut |node| {
                // The first is 0; the list's node says how many there are.
                node.set_position_in_set(options);
            });
            Some(response)
        });
    }

    /// Draws `row`, following the pointer with `highlight`; the response of a row that can be
    /// highlighted.
    fn row(
        &self,
        ui: &mut egui::Ui,
        row: &Row<'_>,
        highlighted: bool,
        highlight: &mut Option<RowKey>,
        pressed: &mut Pressed,
    ) -> Option<egui::Response> {
        let (id, size) = (self.id, self.size);
        let response = match row {
            Row::Header(text) => {
                section_header(ui, text);
                return None;
            }
            Row::Message(text) => {
                text_row(ui, id.with("message"), text, size, None);
                return None;
            }
            Row::Create(text) => text_row(
                ui,
                id.with("create"),
                &strings::create_option(text),
                size,
                Some(highlighted),
            ),
            Row::Option(option) => {
                let selected = self.selected.contains(&option.id);
                let parts = option_row(
                    ui,
                    id.with(("option", option.id.as_str())),
                    option,
                    &RowLook {
                        size,
                        highlighted,
                        selected,
                        checkbox: self.checkboxes.then_some(selected),
                        query: self.query,
                        tree: self.tree.and_then(|looks| looks.get(&option.id)).copied(),
                        blocked: self.full.is_some_and(|chosen| !chosen.contains(&option.id)),
                        level: None,
                    },
                );
                if parts.expand.is_some_and(|part| part.clicked()) {
                    pressed.expand = Some(option.id.clone());
                }
                if parts.check.is_some_and(|part| part.clicked()) {
                    pressed.check = Some(option.id.clone());
                }
                parts.row
            }
        };
        if response.hovered() && ui.input(|input| input.pointer.delta() != egui::Vec2::ZERO) {
            *highlight = row.key();
        }
        if response.clicked() {
            pressed.activated = row.key();
        }
        Some(response)
    }
}

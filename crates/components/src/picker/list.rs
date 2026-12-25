//! The open list of a picker: a floating listbox of options, headings, the add row and status
//! lines (RC-COMBOBOX-2.6, RC-COMBOBOX-2.7, RC-SELECT-FIELD-3).

use std::collections::HashMap;

use egui::{Context, Id, Order, Rect, Sense, accesskit::Role, vec2};
use rusty_theme::{Size, Theme, Weight};

use super::{
    HEADER_PADDING, ROW_PADDING, Row, RowKey, RowLook, option_row, popup_frame, section_header,
    text_row, tree::TreeLook,
};
use crate::{
    Placement, PlacementAlign, TextMatchQuery,
    common::{access::accesskit_node, memory, press::pressed_within},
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

/// The heights of a long list's rows, each guessed until the row has been drawn, kept while the
/// list is open.
#[derive(Clone, Default)]
struct Heights {
    /// The rows and the width they belong to.
    key: u64,
    each: Vec<f32>,
    /// The highlighted row still goes into view: rows above it have not been measured yet.
    reveal: bool,
    /// The last frame asked for the scroll, which this frame draws only in part.
    asked: bool,
}

impl Heights {
    fn new(ui: &egui::Ui, theme: &Theme, rows: &[Row<'_>], size: Size, key: u64) -> Self {
        let tokens = theme.tokens;
        let control = size.control_height(tokens);
        let line = |font: egui::FontId| ui.fonts_mut(|fonts| fonts.row_height(&font));
        let label = line(theme.control_font(size, Weight::Regular));
        let description = line(theme.font(tokens.font_size_sm, Weight::Regular));
        let heading = line(theme.font(tokens.font_size_xs, Weight::Strong)) + HEADER_PADDING;
        let guess = |row: &Row<'_>| match row {
            Row::Header(_) => heading,
            Row::Option(option) if option.description.is_some() => {
                control.max(label + description + ROW_PADDING)
            }
            Row::Option(_) | Row::Create(_) | Row::Message(_) => control,
        };
        Self {
            key,
            each: rows.iter().map(guess).collect(),
            reveal: false,
            asked: false,
        }
    }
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
            let list_rect = area.inner_rect;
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
        let heights_id = self.id.with("heights");
        let key = rows_key(self.rows, ui.available_width());
        let mut heights = memory::recall_drawn(ui.ctx(), heights_id)
            .filter(|kept: &Heights| kept.key == key)
            .unwrap_or_else(|| Heights::new(ui, theme, self.rows, self.size, key));
        let at = highlight
            .as_ref()
            .and_then(|key| self.rows.iter().position(|row| row.is_at(key)));
        let view = ui.clip_rect();
        let near = view
            .expand2(vec2(0.0, view.height().min(MAX_HEIGHT)))
            .y_range();
        // The reader's own scrolling ends the reveal.
        let scrolls = ui.input(|input| {
            input.smooth_scroll_delta != egui::Vec2::ZERO || input.pointer.any_down()
        });
        let reveal = scroll || heights.reveal && !scrolls;
        let mut place = 0;
        let mut is_measured = true;
        let mut is_in_view = true;
        let asked = std::mem::take(&mut heights.asked);
        let mut skipped = 0.0;
        for (index, (row, height)) in self.rows.iter().zip(&mut heights.each).enumerate() {
            let top = ui.cursor().top() + skipped;
            let is_highlighted = at == Some(index);
            place += usize::from(row.is_choice());
            if !is_highlighted && !near.intersects(egui::Rangef::new(top, top + *height)) {
                skipped += *height + ROW_GAP;
                continue;
            }
            leave_room(ui, &mut skipped);
            let top = ui.cursor().top();
            let response = self.row(ui, row, is_highlighted, highlight, pressed);
            let drawn = ui.cursor().top() - top - ROW_GAP;
            if let Some(response) = &response {
                accesskit_node(ui.ctx(), response.id, &mut |node| {
                    // The first is 0; the list's node says how many there are.
                    node.set_position_in_set(place.saturating_sub(1));
                });
            }
            if (drawn - *height).abs() > 0.5 {
                *height = drawn;
                is_measured = false;
            }
            if let Some(response) = response.filter(|_| is_highlighted && reveal) {
                is_in_view = response.rect.height() >= view.height()
                    || view.expand(0.5).y_range().contains(response.rect.top())
                        && view.expand(0.5).y_range().contains(response.rect.bottom());
                // egui draws a scroll area a frame behind its offset, so asking in every frame, or
                // while it glides, would add the same distance again and shoot past the row.
                if !is_in_view && !asked {
                    response.scroll_to_me_animation(None, egui::style::ScrollAnimation::none());
                    heights.asked = true;
                }
            }
        }
        leave_room(ui, &mut skipped);
        heights.reveal = reveal && at.is_some() && !(is_measured && is_in_view);
        if !is_measured || heights.reveal {
            ui.ctx().request_repaint();
        }
        memory::keep_drawn(ui.ctx(), heights_id, heights);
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

/// Leaves the room of the rows skipped so far.
fn leave_room(ui: &mut egui::Ui, skipped: &mut f32) {
    if *skipped > 0.0 {
        // The gap after the room is the one after its last row.
        let size = vec2(ui.available_width(), *skipped - ROW_GAP);
        ui.allocate_exact_size(size, Sense::hover());
        *skipped = 0.0;
    }
}

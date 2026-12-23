//! Form layout: a nested layout of sections, rows and grids around the host's fields, and the
//! designer that edits it (`specs/FORM-LAYOUT.md`, after ui-components' `FormLayout`).

mod designer;
mod tree;

use egui::{Ui, WidgetInfo};
use rusty_theme::{Theme, Weight};

pub use designer::{
    FormLayoutChange, FormLayoutDesigner, FormLayoutDesignerResponse, FormLayoutPaletteEntry,
};
pub use tree::{
    Arrangement, FormLayoutDirection, FormLayoutIssue, FormLayoutIssueReason, FormLayoutLocation,
    FormLayoutNode, FormLayoutPlace, FormLayoutType, FormLayoutTypes, can_place_form_layout_node,
    find_form_layout_node, flatten_form_layout, insert_form_layout_node, list_form_layout_places,
    move_form_layout_node, next_form_layout_place, remove_form_layout_node,
    update_form_layout_node, validate_form_layout,
};

use crate::common::access::widget_info;
use crate::{
    common::galley,
    layout::{Columns, Grid, Space},
};

/// Where a leaf is drawn: in a form a reader fills in, or in the designer's canvas
/// (`FormLayoutMode`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FormLayoutMode {
    /// In a form.
    Render,
    /// As a preview in the designer.
    Design,
}

/// Lays out `count` cells by `arrangement`, `gap` apart, and calls `cell` for each in order:
/// a stack is one column, a row equal columns, a grid `columns` columns (two by default).
pub(crate) fn arrange(
    ui: &mut Ui,
    arrangement: Arrangement,
    columns: Option<usize>,
    count: usize,
    gap: Space,
    mut cell: impl FnMut(&mut Ui, usize),
) {
    let columns = match arrangement {
        Arrangement::Stack => 1,
        // `grid-auto-flow: column; grid-auto-columns: minmax(0, 1fr)`.
        Arrangement::Row => count.max(1),
        // `repeat(var(--ui-form-layout-columns, 2), minmax(0, 1fr))`.
        Arrangement::Grid => columns.unwrap_or(2).max(1),
    };
    Grid::new(Columns::Count(columns))
        .space(gap)
        .show(ui, |grid| {
            for index in 0..count {
                grid.cell(|ui| cell(ui, index));
            }
        });
}

/// Draws a form layout, as ui-components' `FormLayout` (RC-FORM-LAYOUT-2): containers draw their
/// label and lay out their children; the host draws every leaf, such as its own fields, so a
/// [`crate::Form`] around the layout registers and validates them as usual.
///
/// ```no_run
/// # egui::__run_test_ui(|ui| {
/// use rusty_components::{Arrangement, FormLayout, FormLayoutNode, FormLayoutType, FormLayoutTypes};
/// let types = FormLayoutTypes::new()
///     .with("row", FormLayoutType::container("Row", Arrangement::Row))
///     .with("text", FormLayoutType::leaf("Text"));
/// let layout: Vec<FormLayoutNode> = vec![FormLayoutNode::new("name", "row").children([
///     FormLayoutNode::new("first", "text").label("First name"),
///     FormLayoutNode::new("last", "text").label("Last name"),
/// ])];
/// FormLayout::new(&layout, &types).show(ui, |ui, node, _mode| {
///     ui.label(node.label.as_deref().unwrap_or_default());
/// });
/// # });
/// ```
#[must_use = "show it with `.show(ui, |ui, node, mode| …)`"]
pub struct FormLayout<'a, D> {
    layout: &'a [FormLayoutNode<D>],
    types: &'a FormLayoutTypes,
}

impl<'a, D> FormLayout<'a, D> {
    /// Draws `layout`, whose nodes name keys of `types`.
    pub fn new(layout: &'a [FormLayoutNode<D>], types: &'a FormLayoutTypes) -> Self {
        Self { layout, types }
    }

    /// Draws the layout; `leaf` draws each leaf node.
    pub fn show(
        self,
        ui: &mut Ui,
        mut leaf: impl FnMut(&mut Ui, &FormLayoutNode<D>, FormLayoutMode),
    ) -> egui::Response {
        let inner = ui.vertical(|ui| {
            // `.ui-form-layout { display: grid; gap: 12px }`.
            draw_nodes(
                ui,
                self.layout,
                self.types,
                Arrangement::Stack,
                None,
                &mut leaf,
            );
        });
        inner.response
    }
}

fn draw_nodes<D>(
    ui: &mut Ui,
    nodes: &[FormLayoutNode<D>],
    types: &FormLayoutTypes,
    arrangement: Arrangement,
    columns: Option<usize>,
    leaf: &mut dyn FnMut(&mut Ui, &FormLayoutNode<D>, FormLayoutMode),
) {
    // `.ui-form-layout__children { gap: 12px }`.
    arrange(
        ui,
        arrangement,
        columns,
        nodes.len(),
        Space::Xl,
        |ui, index| {
            let Some(node) = nodes.get(index) else {
                return;
            };
            ui.push_id(&node.id, |ui| draw_node(ui, node, types, leaf));
        },
    );
}

fn draw_node<D>(
    ui: &mut Ui,
    node: &FormLayoutNode<D>,
    types: &FormLayoutTypes,
    leaf: &mut dyn FnMut(&mut Ui, &FormLayoutNode<D>, FormLayoutMode),
) {
    let Some(arrangement) = types.arrangement_of(node) else {
        leaf(ui, node, FormLayoutMode::Render);
        return;
    };
    let theme = Theme::of(ui);
    let tokens = theme.tokens;
    let label = types.label_of(node).to_owned();
    let inner = ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        // `.ui-form-layout__title { margin-bottom: 6px; font-weight: strong }`.
        let title = galley(
            ui,
            label.as_str(),
            theme.font(tokens.font_size, Weight::Strong),
        );
        let (rect, _) = ui.allocate_exact_size(title.size(), egui::Sense::hover());
        ui.painter().galley(rect.min, title, theme.text());
        ui.add_space(6.0);
        draw_nodes(
            ui,
            node.children.as_deref().unwrap_or_default(),
            types,
            arrangement,
            node.columns,
            leaf,
        );
    });
    // A container is a group named by its label.
    widget_info(&inner.response, &|| {
        WidgetInfo::labeled(egui::Role::Group, true, &label)
    });
}

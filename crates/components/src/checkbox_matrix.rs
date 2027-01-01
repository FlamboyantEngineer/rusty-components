//! Checkboxes in rows and columns: each row a statement, each column a case it may hold in
//! (`specs/CHECKBOX-MATRIX.md`).

use egui::{Align, Layout, Response, Ui, vec2};
use rusty_theme::{Size, Theme};

use crate::common::access::{info_selected, name_node};
use crate::common::setters;
use crate::{Checkbox, Label, LabelStyle};

/// The width of a column of checkboxes: a short word in the strong body text with room around it.
const COLUMN: f32 = 76.0;
/// The room a row's name needs beside its checkboxes, about three words, before the rows stack.
const NAME: f32 = 140.0;

/// A grid of checkboxes (RC-CHECKBOX-MATRIX-1).
///
/// ```no_run
/// # fn page(ui: &mut egui::Ui, mail: &mut [bool; 2], push: &mut [bool; 2]) {
/// use rusty_components::CheckboxMatrix;
///
/// CheckboxMatrix::new("Notifications", ["Work", "Home"]).show(ui, |rows| {
///     rows.row("Send a mail", mail);
///     rows.row("Show a message", push);
/// });
/// # }
/// ```
#[must_use = "show it with `.show(ui, |rows| …)`"]
#[derive(Clone, Debug)]
pub struct CheckboxMatrix {
    label: String,
    columns: Vec<String>,
    column_width: f32,
    size: Size,
}

/// What [`CheckboxMatrix::show`] reports.
#[derive(Debug)]
pub struct CheckboxMatrixResponse<R> {
    /// The matrix, changed while a checkbox of it is.
    pub response: Response,
    /// What the rows returned.
    pub inner: R,
}

/// The rows of a [`CheckboxMatrix`].
pub struct CheckboxMatrixUi<'a> {
    ui: &'a mut Ui,
    matrix: &'a CheckboxMatrix,
    /// The width of the row names, or `None` while the rows stack.
    name: Option<f32>,
    changed: bool,
}

impl std::fmt::Debug for CheckboxMatrixUi<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CheckboxMatrixUi")
            .field("matrix", &self.matrix)
            .field("changed", &self.changed)
            .finish_non_exhaustive()
    }
}

impl CheckboxMatrix {
    /// A matrix named `label` with a column for each of `columns`.
    pub fn new<S: Into<String>>(
        label: impl Into<String>,
        columns: impl IntoIterator<Item = S>,
    ) -> Self {
        Self {
            label: label.into(),
            columns: columns.into_iter().map(Into::into).collect(),
            column_width: COLUMN,
            size: Size::Sm,
        }
    }

    setters! {
        /// The width of each column, 76 by default; one that is not finite and above zero leaves it.
        column_width(width: f32) = if width.is_finite() && width > 0.0 { width } else { COLUMN };
        /// The size of the checkboxes, `Sm` by default.
        size(size: Size) = size;
    }

    /// Draws the matrix with the rows that `rows` adds.
    pub fn show<R>(
        self,
        ui: &mut Ui,
        rows: impl FnOnce(&mut CheckboxMatrixUi<'_>) -> R,
    ) -> CheckboxMatrixResponse<R> {
        let taken = self.columns.len() as f32 * self.column_width;
        let name = Some((ui.available_width() - taken).floor()).filter(|name| *name >= NAME);
        let drawn = ui.vertical(|ui| {
            name_node(
                ui.ctx(),
                ui.unique_id(),
                egui::accesskit::Role::Group,
                &self.label,
            );
            if let Some(name) = name {
                // One height for all, or each name would be centered on the row as it grows.
                let height = self.size.control_height(Theme::of(ui).tokens);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    ui.add_space(name);
                    for column in &self.columns {
                        cell(ui, self.column_width, height, |ui| {
                            ui.add(Label::new(column).style(LabelStyle::Strong).truncate(true));
                        });
                    }
                });
            }
            let mut matrix = CheckboxMatrixUi {
                ui,
                matrix: &self,
                name,
                changed: false,
            };
            let inner = rows(&mut matrix);
            (inner, matrix.changed)
        });
        let (inner, changed) = drawn.inner;
        let mut response = drawn.response;
        if changed {
            response.mark_changed();
        }
        CheckboxMatrixResponse { response, inner }
    }
}

/// A cell `width` wide and at least `height` tall with its content in the middle.
fn cell(ui: &mut Ui, width: f32, height: f32, content: impl FnOnce(&mut Ui)) {
    let layout = Layout::top_down(Align::Center).with_main_align(Align::Center);
    ui.allocate_ui_with_layout(vec2(width, height), layout, |ui| {
        ui.set_min_width(width);
        content(ui);
    });
}

impl CheckboxMatrixUi<'_> {
    /// Adds a row named `label` with a checkbox for each column, bound to `values` in their order; a
    /// column without a value stays empty. Returns whether one changed.
    pub fn row<'v>(
        &mut self,
        label: impl Into<String>,
        values: impl IntoIterator<Item = &'v mut bool>,
    ) -> bool {
        let label = label.into();
        let matrix = self.matrix;
        let height = matrix.size.control_height(Theme::of(self.ui).tokens);
        let mut changed = false;
        let mut check = |ui: &mut Ui, column: &str, value: &mut bool, text: &str| {
            let response = ui.add(Checkbox::new(&mut *value, text).size(matrix.size));
            info_selected(
                &response,
                egui::accesskit::Role::CheckBox,
                ui.is_enabled(),
                *value,
                &format!("{column} · {label}"),
            );
            changed |= response.changed();
        };
        let cells = matrix.columns.iter().zip(values);
        if let Some(name) = self.name {
            self.ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                let layout = Layout::left_to_right(Align::Center);
                ui.allocate_ui_with_layout(vec2(name, height), layout, |ui| {
                    ui.set_min_width(name);
                    // `.ui-list-row { column-gap: 8px }`, clear of the first column.
                    ui.set_max_width(name - 8.0);
                    ui.add(Label::new(label.as_str()).wrap(true));
                });
                for (column, value) in cells {
                    cell(ui, matrix.column_width, height, |ui| {
                        check(ui, column, value, "");
                    });
                }
            });
        } else {
            self.ui.add(Label::new(label.as_str()).wrap(true));
            self.ui.horizontal_wrapped(|ui| {
                for (column, value) in cells {
                    check(ui, column, value, column);
                }
            });
        }
        self.changed |= changed;
        changed
    }
}

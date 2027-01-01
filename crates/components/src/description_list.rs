//! Description lists: read-only facts as label and value pairs (`specs/DESCRIPTION-LIST.md`).

use egui::{
    Rect, Response, Role, Sense, Stroke, Ui, UiBuilder, pos2, text_selection::LabelSelectionState,
    vec2,
};
use rusty_theme::{Theme, Weight};

use crate::common::setters;

/// How many of a list's columns a row covers (`data-span`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum RowSpan {
    /// One column. The default.
    #[default]
    One,
    /// That many columns, or the whole line when the list has fewer.
    Columns(usize),
    /// The whole line.
    Full,
}

/// One fact: a label, its value and an optional muted second definition.
#[must_use]
#[derive(Clone, Debug)]
pub struct DescriptionRow {
    label: String,
    value: String,
    secondary: String,
    span: RowSpan,
    truncate: bool,
}

impl DescriptionRow {
    /// A row of `label` and `value`, shown as given: an empty value stays.
    pub fn new(label: impl Into<String>, value: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            value: value.into(),
            secondary: String::new(),
            span: RowSpan::One,
            truncate: false,
        }
    }

    setters! {
        /// A muted second definition under the value; empty draws none.
        secondary(secondary: impl Into<String>) = secondary.into();
        /// How many columns the row covers.
        span(span: RowSpan) = span;
        /// Keeps the value on one line, cut with an ellipsis to the row's width, and shows the whole
        /// value in a tooltip while it is cut, as ui-components' truncated `Label` does
        /// (RC-DESCRIPTION-LIST-1.4). Off by default: a long value wraps.
        truncate(truncate: bool) = truncate;
    }
}

/// Read-only facts as label and value pairs, inline on shared label and value tracks or stacked,
/// in up to four columns (RC-DESCRIPTION-LIST-1).
#[must_use = "add it with `ui.add(description_list)`"]
#[derive(Clone, Debug)]
pub struct DescriptionList {
    rows: Vec<DescriptionRow>,
    stacked: bool,
    columns: usize,
    name: Option<String>,
    quiet: bool,
    selectable: bool,
}

impl DescriptionList {
    /// A one-column inline list of `rows`.
    pub fn new(rows: impl IntoIterator<Item = DescriptionRow>) -> Self {
        Self {
            rows: rows.into_iter().collect(),
            stacked: false,
            columns: 1,
            name: None,
            quiet: false,
            selectable: false,
        }
    }

    setters! {
        /// Values under their labels instead of beside them.
        stacked(stacked: bool) = stacked;
        /// 1 (the default) to 4 columns; one below 44rem (704 px) of width.
        columns(columns: usize) = columns.clamp(1, 4);
        /// Names the list, as `aria-label` does.
        name(name: impl Into<String>) = Some(name.into());
        /// Muted labels in the regular weight, for a list that stands beside other content
        /// (RC-DESCRIPTION-LIST-1.5).
        quiet(quiet: bool) = quiet;
        /// Lets the reader select the values to copy them (RC-DESCRIPTION-LIST-1.6).
        selectable(selectable: bool) = selectable;
    }

    /// Places rows into lines of `columns`: each line's rows with their first column and span.
    fn lines(&self, columns: usize) -> Vec<Vec<(usize, usize, &DescriptionRow)>> {
        let mut lines: Vec<Vec<(usize, usize, &DescriptionRow)>> = Vec::new();
        let mut column = columns;
        for row in &self.rows {
            let span = match row.span {
                RowSpan::One => 1,
                RowSpan::Columns(count) if count <= columns => count.max(1),
                RowSpan::Columns(_) | RowSpan::Full => columns,
            };
            if column + span > columns {
                lines.push(Vec::new());
                column = 0;
            }
            if let Some(line) = lines.last_mut() {
                line.push((column, span, row));
            }
            column += span;
        }
        lines
    }
}

impl egui::Widget for DescriptionList {
    fn ui(self, ui: &mut Ui) -> Response {
        crate::common::upright(ui, |ui| self.show_upright(ui))
    }
}

impl DescriptionList {
    /// Draws it from its top left corner down.
    fn show_upright(self, ui: &mut Ui) -> Response {
        let theme = Theme::of(ui);
        let tokens = theme.tokens;
        let width = ui.available_width();
        // Below 44rem the list takes one column.
        let columns = if width < 704.0 { 1 } else { self.columns };
        let size = tokens.font_size_sm;
        let (weight, label_color) = if self.quiet {
            (Weight::Regular, theme.muted())
        } else {
            (Weight::Strong, theme.text())
        };
        let label_font = theme.font(size, weight);
        let value_font = theme.font(size, Weight::Regular);
        let layout = |ui: &Ui, text: &str, font: egui::FontId, color, wrap: f32| {
            ui.fonts_mut(|fonts| fonts.layout(text.to_owned(), font, color, wrap.max(1.0)))
        };
        // Two lists in one place are two lists: the rows' ids go by the list's own place.
        let mut builder = UiBuilder::new().id_salt(("description-list", ui.next_auto_id()));
        if let Some(name) = &self.name {
            builder = builder
                .accessibility_role(Role::List)
                .accessibility_label(name.clone());
        }
        let lines = self.lines(columns);
        crate::common::access::scope(ui, builder, |ui| {
            let origin = ui.cursor().min;
            // Inline: gap 4px 8px, label tracks as wide as their widest label (max-content).
            // Stacked: gap 12px, value under label 4px apart.
            let (row_gap, column_gap) = if self.stacked {
                (12.0, 12.0)
            } else {
                (4.0, 8.0)
            };
            // A label wraps in its own column, measured and drawn, so it never reaches its value.
            let label_wrap = |track: f32, cell: f32| if self.stacked { cell } else { track / 2.0 };
            let track = (width - column_gap * (columns as f32 - 1.0)) / columns as f32;
            let mut label_width = vec![0.0_f32; columns];
            if !self.stacked {
                for line in &lines {
                    for (column, _, row) in line {
                        let text = layout(
                            ui,
                            &row.label,
                            label_font.clone(),
                            label_color,
                            label_wrap(track, track),
                        );
                        if let Some(width) = label_width.get_mut(*column) {
                            *width = width.max(text.size().x);
                        }
                    }
                }
            }
            let mut y = origin.y;
            for (index, line) in lines.iter().enumerate() {
                let mut bottom = y;
                for (column, span, row) in line {
                    let left = origin.x + (track + column_gap) * *column as f32;
                    let cell = track * *span as f32 + column_gap * (*span as f32 - 1.0);
                    let label = layout(
                        ui,
                        &row.label,
                        label_font.clone(),
                        label_color,
                        label_wrap(track, cell),
                    );
                    let (value_x, value_y) = if self.stacked {
                        (left, y + label.size().y + 4.0)
                    } else {
                        let label_width = label_width.get(*column).copied().unwrap_or_default();
                        (left + label_width + column_gap, y)
                    };
                    let value_width = left + cell - value_x;
                    let (value, cut) = if row.truncate {
                        // `white-space: nowrap` joins the lines with a space.
                        let line = row.value.lines().collect::<Vec<_>>().join(" ");
                        let font = value_font.clone();
                        crate::fit::one_line(ui, &line, font, theme.text(), value_width)
                    } else {
                        let galley = layout(
                            ui,
                            &row.value,
                            value_font.clone(),
                            theme.text(),
                            value_width,
                        );
                        (galley, false)
                    };
                    let mut end = value_y + value.size().y;
                    let painter = ui.painter();
                    painter.galley(pos2(left, y), label, label_color);
                    let value_at = pos2(value_x, value_y);
                    if !self.selectable {
                        painter.galley(value_at, value.clone(), theme.text());
                    }
                    let secondary = (!row.secondary.is_empty()).then(|| {
                        let text = layout(
                            ui,
                            &row.secondary,
                            value_font.clone(),
                            theme.muted(),
                            value_width,
                        );
                        let at = pos2(value_x, end + 2.0);
                        end = at.y + text.size().y;
                        (at, text)
                    });
                    if let Some((at, text)) = &secondary {
                        ui.painter().galley(*at, text.clone(), theme.muted());
                    }
                    // One node per row: the label, then the definitions.
                    let rect = Rect::from_min_max(pos2(left, y), pos2(left + cell, end));
                    let id = ui.scope_id().with(("description-row", index, column));
                    let sense = if self.selectable {
                        // Not a tab stop: the row does nothing.
                        Sense::click_and_drag() - Sense::FOCUSABLE
                    } else {
                        Sense::hover()
                    };
                    let response = ui.interact(rect, id, sense);
                    if self.selectable {
                        LabelSelectionState::label_text_selection(
                            ui,
                            &response,
                            value_at,
                            value,
                            theme.text(),
                            Stroke::NONE,
                        );
                    }
                    let mut name = format!("{} {}", row.label, row.value);
                    if !row.secondary.is_empty() {
                        name = format!("{name} {}", row.secondary);
                    }
                    crate::common::access::widget_info(&response, &|| {
                        egui::WidgetInfo::labeled(Role::ListItem, true, name.trim())
                    });
                    if cut {
                        crate::tooltip(response, row.value.as_str());
                    }
                    bottom = bottom.max(end);
                }
                y = bottom + row_gap;
            }
            let height = (y - row_gap - origin.y).max(0.0);
            ui.allocate_rect(
                Rect::from_min_size(origin, vec2(width, height)),
                Sense::hover(),
            );
        })
        .response
    }
}

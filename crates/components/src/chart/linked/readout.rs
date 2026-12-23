//! The cursor readings table under a linked chart (RC-CHART-15.2).

use crate::common::access;
use egui::{
    CornerRadius, Id, Rect, Role, ScrollArea, Sense, Stroke, StrokeKind, Ui, WidgetInfo, pos2, vec2,
};
use rusty_theme::{Theme, Weight};

use super::{LinkedLineChart, LinkedMemory};
use crate::MenuItem;
use crate::chart::XValue;
use crate::common::{focus_visible, galley};
use crate::menu::context_menu;

/// A row of the readings: its selection key, name, cells, and whether it can be deleted.
struct Row {
    key: String,
    name: String,
    /// A note after the name, such as `Fixed`.
    note: Option<&'static str>,
    cells: Vec<String>,
    /// `Some(permanent)` for a cursor or marker row.
    line: Option<bool>,
}

fn rows(
    chart: &LinkedLineChart,
    linked: &LinkedMemory,
    visible: (f64, f64),
) -> (Vec<Row>, Vec<Row>) {
    let scale = chart.view.scale;
    let reading = |x: f64| -> Vec<String> {
        chart
            .channels
            .iter()
            .map(|channel| {
                channel.sample_at(x, scale).map_or_else(
                    || "No data".to_owned(),
                    |reading| channel.text(reading, linked.radix(channel)),
                )
            })
            .collect()
    };
    let mut body = Vec::new();
    for (kind, lines) in [("cursor", linked.cursors()), ("marker", linked.markers())] {
        for line in lines {
            body.push(Row {
                key: format!("{kind}:{}", line.id),
                name: line.name().to_owned(),
                note: None,
                cells: std::iter::once(chart.view.write(line.value))
                    .chain(reading(line.value))
                    .collect(),
                line: Some(line.permanent),
            });
        }
    }
    for reference in &chart.x_references {
        let XValue::Number(value) = reference.from else {
            continue;
        };
        body.push(Row {
            key: format!("reference:{}", reference.id),
            name: reference.label.clone(),
            note: Some("Fixed"),
            cells: std::iter::once(chart.view.write(value))
                .chain(reading(value))
                .collect(),
            line: None,
        });
    }
    for channel in &chart.channels {
        for point in &channel.points {
            body.push(Row {
                key: format!("point:{}:{}", channel.id, point.id),
                name: point.label.clone(),
                note: None,
                cells: std::iter::once(chart.view.write(point.x))
                    .chain(chart.channels.iter().map(|other| {
                        if other.id == channel.id {
                            channel.write(point.y)
                        } else {
                            String::new()
                        }
                    }))
                    .collect(),
                line: None,
            });
        }
    }
    let mut footer = Vec::new();
    if let (Some(a), Some(b)) = (linked.cursor("A"), linked.cursor("B")) {
        footer.push(Row {
            key: "delta".to_owned(),
            name: format!("{} − {}", b.name(), a.name()),
            note: None,
            cells: std::iter::once(chart.view.write(b.value - a.value))
                .chain(chart.channels.iter().map(|channel| {
                    match (
                        channel.sample_at(a.value, scale),
                        channel.sample_at(b.value, scale),
                    ) {
                        // A difference of named states has no number (RC-CHART-17.4).
                        _ if channel.states.is_some() => String::new(),
                        (Some(ra), Some(rb)) => channel.write(rb.y - ra.y),
                        _ => "No data".to_owned(),
                    }
                }))
                .collect(),
            line: None,
        });
    }
    footer.push(Row {
        key: "peak".to_owned(),
        name: "Peak-to-peak".to_owned(),
        note: None,
        cells: std::iter::once("Visible range".to_owned())
            .chain(
                chart
                    .channels
                    .iter()
                    .map(|channel| match channel.peak_to_peak(visible) {
                        _ if channel.states.is_some() => String::new(),
                        Some(value) => channel.write(value),
                        None => "No data".to_owned(),
                    }),
            )
            .collect(),
        line: None,
    });
    (body, footer)
}

/// Draws the readings: a caption with |Δx|, a column per channel, a row per cursor, marker,
/// fixed reference and point, and a footer of B − A and peak-to-peak. A row's name selects it
/// and emphasizes what it measures.
pub(super) fn show(
    chart: &LinkedLineChart,
    ui: &mut Ui,
    id: Id,
    visible: (f64, f64),
    linked: &mut LinkedMemory,
) {
    let theme = Theme::of(ui);
    let tokens = theme.tokens;
    let (body, footer) = rows(chart, linked, visible);
    // Caption: "Cursor readings", then |Δx| in muted.
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new("Cursor readings")
                .font(theme.font(tokens.font_size, Weight::Strong))
                .color(theme.text()),
        );
        if let Some((a, b)) = linked.pair() {
            ui.add_space(4.0);
            ui.label(
                egui::RichText::new(format!("|Δx| = {}", chart.view.write((b - a).abs())))
                    .font(theme.font(tokens.font_size_sm, Weight::Regular))
                    .color(theme.muted()),
            );
        }
    });
    let strong = theme.font(tokens.font_size, Weight::Strong);
    let regular = theme.font(tokens.font_size, Weight::Regular);
    let small = theme.font(tokens.font_size_sm, Weight::Regular);
    let heads: Vec<String> = std::iter::once("Measurement".to_owned())
        .chain(std::iter::once(chart.view.label().to_owned()))
        .chain(chart.channels.iter().map(|channel| channel.title()))
        .collect();
    // Columns size from their headings, so changing digits keep their boundaries
    // (.ui-linked-line-chart__measurements thead th: 9ch, the first 13ch).
    let char_width = galley(ui, "0", regular.clone()).size().x;
    let mut widths: Vec<f32> = heads
        .iter()
        .enumerate()
        .map(|(column, head)| {
            let least = if column == 0 { 13.0 } else { 9.0 } * char_width + 16.0;
            (galley(ui, head, strong.clone()).size().x + 16.0).max(least)
        })
        .collect();
    let names = body.iter().chain(&footer).map(|row| {
        let note = row
            .note
            .map_or(0.0, |note| galley(ui, note, small.clone()).size().x + 8.0);
        galley(ui, &row.name, strong.clone()).size().x + note + 16.0
    });
    if let Some(first) = widths.first_mut() {
        *first = names.fold(*first, f32::max);
    }
    // The outer borders are centred on the table's edge; keep their outer half in the frame.
    let available = ui.available_width() - 1.0;
    let total: f32 = widths.iter().sum();
    if total < available && widths.len() > 1 {
        let extra = (available - total) / (widths.len() - 1) as f32;
        for width in widths.iter_mut().skip(1) {
            *width += extra;
        }
    }
    let row_height = ui.fonts_mut(|fonts| fonts.row_height(&regular)) + 8.0;
    let count = body.len() + footer.len() + 1;
    let size = vec2(widths.iter().sum(), row_height * count as f32);
    ScrollArea::horizontal()
        .id_salt(id.with("readings-scroll"))
        .show(ui, |ui| {
            let (frame, table) = ui.allocate_exact_size(size + vec2(1.0, 1.0), Sense::hover());
            // Cell borders are centred on the cell edges: inset by half a border so the frame's
            // clip keeps the outer ones whole.
            let rect = frame.shrink(0.5);
            access::widget_info(&table, &|| {
                WidgetInfo::labeled(Role::Table, true, "Cursor readings")
            });
            let border = Stroke::new(1.0, theme.border());
            let painter = ui.painter().clone();
            painter.rect_filled(
                Rect::from_min_size(rect.min, vec2(size.x, row_height)),
                CornerRadius::ZERO,
                theme.surface(),
            );
            // The header.
            let mut x = rect.min.x;
            for (column, (head, width)) in heads.iter().zip(&widths).enumerate() {
                let cell = Rect::from_min_size(pos2(x, rect.min.y), vec2(*width, row_height));
                painter.rect_stroke(cell, CornerRadius::ZERO, border, StrokeKind::Middle);
                let response = ui.interact(cell, id.with(("reading-head", column)), Sense::hover());
                access::widget_info(&response, &|| {
                    WidgetInfo::labeled(Role::ColumnHeader, true, head)
                });
                let text = galley(ui, head, strong.clone());
                painter.galley(
                    pos2(cell.min.x + 8.0, cell.center().y - text.size().y / 2.0),
                    text,
                    theme.text(),
                );
                x += width;
            }
            let footer_start = body.len();
            for (index, row) in body.iter().chain(&footer).enumerate() {
                let top = rect.min.y + row_height * (index + 1) as f32;
                let line = Rect::from_min_size(pos2(rect.min.x, top), vec2(size.x, row_height));
                let selected = linked.selected.as_deref() == Some(row.key.as_str());
                if selected {
                    painter.rect_filled(line, CornerRadius::ZERO, theme.selected());
                } else if index >= footer_start {
                    painter.rect_filled(line, CornerRadius::ZERO, theme.surface());
                }
                let whole = ui.interact(line, id.with(("reading-row", &row.key)), Sense::CLICK);
                let name_cell = Rect::from_min_size(
                    line.min,
                    vec2(widths.first().copied().unwrap_or_default(), row_height),
                );
                let name = ui.interact(
                    name_cell,
                    id.with(("reading-name", &row.key)),
                    Sense::click(),
                );
                access::widget_info(&name, &|| {
                    WidgetInfo::selected(Role::Button, true, selected, &row.name)
                });
                if whole.clicked() || name.clicked() {
                    linked.selected = Some(row.key.clone());
                }
                if let Some(permanent) = row.line {
                    let label = if row.key.starts_with("cursor:") {
                        "Delete cursor"
                    } else {
                        "Delete marker"
                    };
                    for response in [&whole, &name] {
                        context_menu(response, |menu| {
                            if menu.add(MenuItem::new(label).enabled(!permanent)).clicked() {
                                linked.delete(&row.key);
                            }
                        });
                    }
                }
                let mut x = rect.min.x;
                for (column, width) in widths.iter().enumerate() {
                    let cell = Rect::from_min_size(pos2(x, top), vec2(*width, row_height));
                    painter.rect_stroke(cell, CornerRadius::ZERO, border, StrokeKind::Middle);
                    if column == 0 {
                        let text = galley(ui, &row.name, strong.clone());
                        let at = pos2(cell.min.x + 8.0, cell.center().y - text.size().y / 2.0);
                        let name_width = text.size().x;
                        if selected {
                            painter.hline(
                                at.x..=at.x + name_width,
                                at.y + text.size().y - 1.0,
                                Stroke::new(1.0, theme.text()),
                            );
                        }
                        painter.galley(at, text, theme.text());
                        if let Some(note) = row.note {
                            let note = galley(ui, note, small.clone());
                            painter.galley(
                                pos2(
                                    at.x + name_width + 8.0,
                                    cell.center().y - note.size().y / 2.0,
                                ),
                                note,
                                theme.muted(),
                            );
                        }
                        if focus_visible(&name) {
                            crate::common::paint_focus_inset(
                                &painter,
                                cell,
                                CornerRadius::ZERO,
                                &theme,
                            );
                        }
                    } else if let Some(text) = row.cells.get(column - 1) {
                        let response = ui.interact(
                            cell,
                            id.with(("reading-cell", &row.key, column)),
                            Sense::hover(),
                        );
                        access::widget_info(&response, &|| {
                            WidgetInfo::labeled(Role::Cell, true, text)
                        });
                        let text = galley(ui, text, regular.clone());
                        painter.galley(
                            pos2(cell.min.x + 8.0, cell.center().y - text.size().y / 2.0),
                            text,
                            theme.text(),
                        );
                    }
                    x += width;
                }
            }
        });
}

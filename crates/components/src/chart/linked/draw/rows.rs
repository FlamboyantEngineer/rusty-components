//! The rows layout: every channel a compact row in one plot (RC-CHART-17.5, 17.6).

use egui::{Align2, Id, Rect, Sense, Stroke, Ui, pos2, vec2};
use rusty_theme::{Theme, Weight};

use super::{BOTTOM, Lane, RIGHT, lane_view, lines, paint_lane, x_label};
use crate::chart::frame::{self, Side, Tick};
use crate::chart::linked::{LinkedLineChart, LinkedMemory};
use crate::chart::viewport::{Axis, ViewState};
use crate::common::galley;

/// An amplitude row's range: what is visible, a tenth wider each way so the trace keeps off
/// the row's edges.
fn fit(chart: &LinkedLineChart, visible: (f64, f64)) -> Vec<(String, (f64, f64))> {
    chart
        .channels
        .iter()
        .filter(|channel| channel.states.is_none())
        .filter_map(|channel| {
            let (low, high) = channel
                .window(visible)
                .iter()
                .filter(|s| s.y.is_finite())
                .fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), s| {
                    (low.min(s.y), high.max(s.y))
                });
            if low > high {
                return None;
            }
            let pad = if crate::chart::same(low, high) {
                low.abs().max(1.0) / 10.0
            } else {
                (high - low) / 10.0
            };
            Some((channel.id.clone(), (low - pad, high + pad)))
        })
        .collect()
}

/// What an amplitude row writes beside its name: its visible low and high.
fn range_text(chart: &LinkedLineChart, index: usize, linked: &LinkedMemory) -> Option<String> {
    let channel = &chart.channels[index];
    if channel.states.is_some() {
        return None;
    }
    let (low, high) = linked
        .fitted
        .iter()
        .find(|(key, _)| *key == channel.id)
        .map(|(_, range)| *range)?;
    // The fitted range is padded a tenth of the span each way: write the data's own ends.
    let pad = (high - low) / 12.0;
    let unit = channel
        .unit
        .as_deref()
        .map_or_else(String::new, |unit| format!(" {unit}"));
    Some(format!(
        "{} – {}{unit}",
        channel.write(low + pad),
        channel.write(high - pad)
    ))
}

pub(in super::super) fn draw(
    chart: &LinkedLineChart,
    ui: &mut Ui,
    id: Id,
    extent: (f64, f64),
    view: &mut ViewState,
    linked: &mut LinkedMemory,
) -> (f64, f64) {
    let theme = Theme::of(ui);
    let scale = chart.view.scale;
    linked.fitted = fit(chart, view.visible(scale, extent));
    let name_font = theme.font(theme.tokens.font_size_sm, Weight::Medium);
    let range_font = theme.font(theme.tokens.font_size_xs, Weight::Regular);
    let texts: Vec<(String, Option<String>)> = (0..chart.channels.len())
        .map(|index| {
            (
                chart.channels[index].title(),
                range_text(chart, index, linked),
            )
        })
        .collect();
    // The name column: the widest name, 8, the widest range and 12, growing only.
    let names = frame::widest_label(ui, texts.iter().map(|t| t.0.clone()));
    let ranges = texts
        .iter()
        .filter_map(|t| t.1.as_ref())
        .map(|text| galley(ui, text, range_font.clone()).size().x)
        .fold(0.0, f32::max);
    let gutter = (names + 8.0 + ranges + 12.0).ceil().max(linked.row_gutter);
    linked.row_gutter = gutter;
    let rows = chart.channels.len();
    let height = chart.row_height;
    let width = ui.available_width();
    // .ui-linked-line-chart rows: a 16px strip above the first row names the cursors.
    let strip = 16.0;
    let (rect, _) = ui.allocate_exact_size(
        vec2(width, strip + height * rows as f32 + BOTTOM),
        Sense::hover(),
    );
    let all = Rect::from_min_max(
        pos2(rect.min.x + gutter, rect.min.y + strip),
        pos2(
            (rect.max.x - RIGHT).max(rect.min.x + gutter + 1.0),
            rect.max.y - BOTTOM,
        ),
    );
    let widths = vec![gutter; rows];
    let mut lanes = Vec::new();
    let mut x_axis = None;
    for index in 0..rows {
        let top = all.min.y + height * index as f32;
        let plot = Rect::from_x_y_ranges(all.x_range(), top..=top + height);
        let lane = Lane {
            plot,
            channels: vec![index],
        };
        let axis = lane_view(chart, ui, id, index, &lane, &widths, extent, view, linked);
        x_axis.get_or_insert(axis);
        lanes.push(lane);
    }
    let Some(axis) = x_axis else {
        return extent;
    };
    let axis = Axis {
        domain: view.visible(scale, extent),
        ..axis
    };
    // One x axis under the last row, its grid through every row; a rule between rows.
    let format_x = chart.view.format_x.as_deref();
    let ticks: Vec<Tick> = axis
        .ticks(format_x)
        .into_iter()
        .filter_map(|(value, label)| axis.map(value).map(|position| Tick { position, label }))
        .collect();
    frame::paint_axis(ui, all, Side::Bottom, &ticks, true);
    let painter = ui.painter();
    for (index, lane) in lanes.iter().enumerate() {
        if index > 0 {
            painter.hline(
                rect.min.x..=all.max.x,
                lane.plot.min.y,
                Stroke::new(1.0, theme.border()),
            );
        }
        let (name, range) = &texts[index];
        let middle = lane.plot.center().y;
        let text = galley(ui, name, name_font.clone());
        let at = Align2::LEFT_CENTER.anchor_size(pos2(rect.min.x, middle), text.size());
        painter.galley(at.min, text, theme.text());
        if let Some(range) = range {
            let text = galley(ui, range, range_font.clone());
            let at = Align2::RIGHT_CENTER.anchor_size(pos2(all.min.x - 8.0, middle), text.size());
            painter.galley(at.min, text, theme.muted());
        }
    }
    for lane in &lanes {
        paint_lane(chart, ui, id, lane, &widths, &axis, linked, &theme);
    }
    lines(chart, ui, id, &lanes, &axis, extent, linked, &theme);
    x_label(chart, ui, &theme, all.x_range());
    axis.domain
}

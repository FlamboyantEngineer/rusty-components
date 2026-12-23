//! The rows layout: every channel a compact row in one plot (RC-CHART-17.5, 17.6).

use egui::{Align2, Id, Rect, Sense, Stroke, Ui, pos2, vec2};
use rusty_theme::{Theme, Weight};

use super::{BOTTOM, Lane, RIGHT, lane_view, lines, paint_lane, x_label, y_axis};
use crate::chart::frame::{self, Side, Tick};
use crate::chart::linked::{LinkedLineChart, LinkedMemory};
use crate::chart::scale::tick_step;
use crate::chart::viewport::{Axis, AxisScale, ViewState};
use crate::common::galley;
use crate::format;

/// An amplitude row's range: what is visible and its axis can show, a tenth of the displayed span
/// wider each way so the trace keeps off the row's edges.
fn fit(chart: &LinkedLineChart, visible: (f64, f64)) -> Vec<(String, (f64, f64))> {
    chart
        .channels
        .iter()
        // A channel that fixes its range keeps it (RC-CHART-17.6).
        .filter(|channel| channel.states.is_none() && channel.y_range.is_none())
        .filter_map(|channel| {
            let scale = channel.y_scale;
            let (low, high) = channel
                .window(visible)
                .iter()
                .filter_map(|s| scale.forward(s.y))
                .fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), y| {
                    (low.min(y), high.max(y))
                });
            if low > high {
                return None;
            }
            let pad = if crate::chart::same(low, high) {
                low.abs().max(1.0) / 10.0
            } else {
                (high - low) / 10.0
            };
            let range = (scale.back(low - pad), scale.back(high + pad));
            (range.0.is_finite() && range.1.is_finite()).then(|| (channel.id.clone(), range))
        })
        .collect()
}

/// An amplitude row's miniature y axis: its lowest and highest nice tick in view, or the
/// ends of its range when none fits (RC-CHART-17.6).
fn row_ticks(
    chart: &LinkedLineChart,
    index: usize,
    linked: &LinkedMemory,
    plot: Rect,
) -> Vec<Tick> {
    let Some(channel) = chart.channel_at(index) else {
        return Vec::new();
    };
    if channel.states.is_some() {
        return Vec::new();
    }
    let axis = y_axis(channel, linked, plot);
    let ticks = axis.ticks_every(8.0, channel.axis_format());
    let ends: Vec<(f64, String)> = match (ticks.first(), ticks.last()) {
        (Some(low), Some(high)) if ticks.len() > 1 => vec![low.clone(), high.clone()],
        _ => {
            // The ends are not round: a decimal more than a step of the range takes tells them apart.
            let step = tick_step(axis.domain.1 - axis.domain.0, 2);
            let end = |value: f64| match (channel.axis_format(), step) {
                (None, Some(step)) if axis.scale == AxisScale::Linear => {
                    format::number_with(value, format::step_decimals(step) + 1)
                }
                _ => channel.write(value),
            };
            [axis.domain.0, axis.domain.1]
                .map(|value| (value, end(value)))
                .to_vec()
        }
    };
    ends.into_iter()
        .filter_map(|(value, label)| axis.map(value).map(|position| Tick { position, label }))
        .collect()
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
    let names: Vec<String> = chart
        .channels
        .iter()
        .map(|channel| channel.title())
        .collect();
    let height = chart.row_height;
    // The name column: the widest name, 8, the widest tick label, 8 and the 4px tick, growing
    // only so zooming or streaming never shakes the plot.
    let probe = Rect::from_min_size(pos2(0.0, 0.0), vec2(1.0, height));
    let ticks = (0..chart.channels.len())
        .flat_map(|index| row_ticks(chart, index, linked, probe))
        .map(|tick| galley(ui, &tick.label, range_font.clone()).size().x)
        .fold(0.0, f32::max);
    let gutter = (frame::widest_label(ui, names.iter().cloned()) + 8.0 + ticks + 12.0)
        .ceil()
        .max(linked.row_gutter);
    linked.row_gutter = gutter;
    let rows = chart.channels.len();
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
            point_labels: Vec::new(),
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
        let middle = lane.plot.center().y;
        if let Some(name) = names.get(index) {
            let text = galley(ui, name, name_font.clone());
            let at = Align2::LEFT_CENTER.anchor_size(pos2(rect.min.x, middle), text.size());
            painter.galley(at.min, text, theme.text());
        }
        let ticks = row_ticks(chart, index, linked, lane.plot);
        if !ticks.is_empty() {
            let x = lane.plot.min.x;
            let stroke = Stroke::new(1.0, theme.border_strong());
            painter.vline(x, lane.plot.min.y + 2.0..=lane.plot.max.y - 2.0, stroke);
            for tick in ticks {
                painter.hline(x - 4.0..=x, tick.position, stroke);
                let text = galley(ui, &tick.label, range_font.clone());
                // Labels stay inside their row; one taller than it starts at its top.
                let y = (tick.position - text.size().y / 2.0)
                    .min(lane.plot.max.y - text.size().y)
                    .max(lane.plot.min.y);
                painter.galley(pos2(x - 6.0 - text.size().x, y), text, theme.muted());
            }
        }
    }
    for lane in &mut lanes {
        paint_lane(chart, ui, id, lane, &widths, &axis, linked, &theme);
    }
    lines(chart, ui, id, &lanes, &axis, extent, linked, &theme);
    x_label(chart, ui, &theme, all.x_range());
    axis.domain
}

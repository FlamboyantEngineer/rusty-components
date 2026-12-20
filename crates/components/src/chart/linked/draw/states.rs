//! Painting a state channel's runs as steps or labelled segments (RC-CHART-17).

use egui::{Color32, Painter, Pos2, Rect, Shape, Stroke, Ui, pos2};
use rusty_theme::{Theme, Weight};

use super::super::channel::Sample;
use super::super::state::{Radix, StateStyle, States};
use crate::chart::series_color;
use crate::chart::viewport::Axis;
use crate::common::galley;

/// A run of one state: from its first sample to the next state's first sample.
struct Run {
    from: f32,
    to: f32,
    state: Option<usize>,
    value: Option<u64>,
}

/// The window's runs in plot x, consecutive samples of one state merged. The last run ends at
/// `hold`, the newest sample of every channel, so the last state lasts to the capture's end.
fn runs(window: &[Sample], x: &Axis, hold: Option<f64>, bus: bool) -> Vec<Run> {
    let mut runs: Vec<Run> = Vec::new();
    for sample in window {
        let Some(from) = x.map(sample.x) else {
            continue;
        };
        // A bus starts a segment at every sample: two equal bytes are two words.
        if let Some(last) = runs.last_mut()
            && !bus
            && last.state == sample.state
        {
            continue;
        }
        if let Some(last) = runs.last_mut() {
            last.to = from;
        }
        runs.push(Run {
            from,
            to: from,
            state: sample.state,
            value: sample.value,
        });
    }
    // The last run reaches the next sample of another state, else the hold.
    if let (Some(last), Some(sample)) = (runs.last_mut(), window.last()) {
        let at = x.map(sample.x).unwrap_or(last.from);
        last.to = hold.and_then(|hold| x.map(hold)).unwrap_or(at).max(at);
    }
    runs
}

/// A state's color: its tone's, else the channel's.
fn color_of(states: &States, state: usize, theme: &Theme, channel: Color32) -> Color32 {
    states.list[state]
        .tone
        .map_or(channel, |tone| series_color(theme, 0, Some(tone)))
}

/// Paints a state channel's window in `painter`'s plot.
#[allow(clippy::too_many_arguments)]
pub(in super::super) fn paint(
    ui: &Ui,
    painter: &Painter,
    (states, radix): (&States, Option<Radix>),
    window: &[Sample],
    x: &Axis,
    y: &Axis,
    color: Color32,
    hold: Option<f64>,
) {
    let theme = Theme::of(ui);
    let runs = runs(window, x, hold, states.bus.is_some());
    match states.style {
        StateStyle::Steps => steps(ui, painter, states, &runs, y, color, &theme),
        StateStyle::Segments => segments(ui, painter, (states, radix), &runs, y, color, &theme),
    }
}

fn steps(
    ui: &Ui,
    painter: &Painter,
    states: &States,
    runs: &[Run],
    y: &Axis,
    color: Color32,
    theme: &Theme,
) {
    let font = theme.font(theme.tokens.font_size_xs, Weight::Medium);
    let level = |state: usize| y.map(states.levels[state]);
    // Edges that land in one pixel column merge into one vertical line from the lowest to the
    // highest level they reach, so a dense trace stays a solid block, not thousands of lines.
    let mut edge: Option<(f32, f32, f32)> = None;
    let flush = |edge: &mut Option<(f32, f32, f32)>| {
        if let Some((at, low, high)) = edge.take() {
            painter.line_segment([pos2(at, low), pos2(at, high)], Stroke::new(1.5, color));
        }
    };
    for (index, run) in runs.iter().enumerate() {
        let Some(state) = run.state else {
            flush(&mut edge);
            continue;
        };
        let Some(ly) = level(state) else {
            continue;
        };
        if index > 0
            && let Some(before) = runs[index - 1].state.and_then(level)
        {
            let (low, high) = (before.min(ly), before.max(ly));
            edge = match edge {
                Some((at, a, b)) if (at - run.from).abs() < 1.0 => {
                    Some((at, a.min(low), b.max(high)))
                }
                _ => {
                    flush(&mut edge);
                    Some((run.from, low, high))
                }
            };
        }
        let width = run.to - run.from;
        if width < 1.0 {
            continue;
        }
        flush(&mut edge);
        let tint = color_of(states, state, theme, color);
        let line = [pos2(run.from, ly), pos2(run.to, ly)];
        if states.list[state].floating {
            painter.extend(Shape::dashed_line(&line, Stroke::new(1.5, tint), 4.0, 3.0));
        } else {
            painter.line_segment(line, Stroke::new(1.5, tint));
        }
        let text = galley(ui, &states.list[state].label, font.clone());
        if text.size().x + 8.0 <= width {
            // The name sits just above its level, or below it at the plot's top.
            let above = ly - text.size().y - 2.0;
            let top = if above < painter.clip_rect().min.y {
                ly + 2.0
            } else {
                above
            };
            painter.galley(pos2(run.from + 4.0, top), text, tint);
        }
    }
    flush(&mut edge);
}

fn segments(
    ui: &Ui,
    painter: &Painter,
    (states, radix): (&States, Option<Radix>),
    runs: &[Run],
    y: &Axis,
    color: Color32,
    theme: &Theme,
) {
    let font = theme.font(theme.tokens.font_size_xs, Weight::Medium);
    let middle = y.map(0.5).unwrap_or_default();
    let clip = painter.clip_rect();
    let half = ((y.range.0 - y.range.1).abs() / 2.0 - 4.0).clamp(4.0, 10.0);
    let band = Rect::from_x_y_ranges(clip.x_range(), middle - half..=middle + half);
    for run in runs {
        // A bus value draws in the channel's color and writes itself in the radix.
        let (tint, label, floating) = match (run.state, run.value, states.bus) {
            (Some(state), _, _) => (
                color_of(states, state, theme, color),
                states.list[state].label.clone(),
                states.list[state].floating,
            ),
            (None, Some(value), Some(bus)) => {
                (color, bus.write(value, radix.unwrap_or(bus.radix)), false)
            }
            _ => continue,
        };
        let width = run.to - run.from;
        if floating {
            painter.extend(Shape::dashed_line(
                &[pos2(run.from, middle), pos2(run.to, middle)],
                Stroke::new(1.5, tint),
                4.0,
                3.0,
            ));
            continue;
        }
        if width < 2.0 {
            painter.line_segment(
                [pos2(run.from, band.min.y), pos2(run.from, band.max.y)],
                Stroke::new(1.0, tint),
            );
            continue;
        }
        // A segment's ends close in a point, as a bus waveform's transitions do.
        let point = (width / 2.0).min(3.0);
        let outline: Vec<Pos2> = vec![
            pos2(run.from, middle),
            pos2(run.from + point, band.min.y),
            pos2(run.to - point, band.min.y),
            pos2(run.to, middle),
            pos2(run.to - point, band.max.y),
            pos2(run.from + point, band.max.y),
        ];
        painter.add(Shape::convex_polygon(
            outline,
            tint.gamma_multiply(0.15),
            Stroke::new(1.0, tint),
        ));
        let text = galley(ui, &label, font.clone());
        if text.size().x + 2.0 * point + 4.0 <= width {
            // Centred in what is visible of the segment, so a long run keeps its name in view.
            let from = run.from.max(clip.min.x);
            let to = run.to.min(clip.max.x);
            let centre = f32::midpoint(from, to).clamp(
                run.from + point + 2.0 + text.size().x / 2.0,
                run.to - point - 2.0 - text.size().x / 2.0,
            );
            painter.galley(
                pos2(centre - text.size().x / 2.0, middle - text.size().y / 2.0),
                text,
                theme.text(),
            );
        }
    }
}

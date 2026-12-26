//! Painting a state channel's runs as steps or labelled segments (RC-CHART-17).

use std::borrow::Cow;

use egui::{Color32, Painter, Pos2, Rect, Shape, Stroke, Ui, pos2, vec2};
use rusty_theme::{Theme, Weight};
use unicode_segmentation::UnicodeSegmentation as _;

use super::super::channel::{LinkedChannel, Sample};
use super::super::state::{Radix, SampleShape, StateStyle, States};
use crate::chart::frame;
use crate::chart::series_color;
use crate::chart::viewport::Axis;
use crate::common::galley;

/// A name's first letter with its marks, or its first emoji whole.
fn first_letter(name: &str) -> Option<&str> {
    name.graphemes(true).next()
}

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
    states
        .state(state)
        .and_then(|state| state.tone)
        .map_or(channel, |tone| series_color(theme, 0, Some(tone)))
}

/// Paints a state channel's window in `painter`'s plot.
#[expect(
    clippy::too_many_arguments,
    reason = "a drawing step of one pass, split out for length: its arguments are that pass's state, not an API"
)]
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
    let level = |state: usize| states.level(state).and_then(|level| y.map(level));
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
        if let Some(before) = index
            .checked_sub(1)
            .and_then(|before| runs.get(before))
            .and_then(|before| before.state)
            .and_then(level)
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
        if states.floating(state) {
            frame::dashed(painter, line, Stroke::new(1.5, tint), (4.0, 3.0));
        } else {
            painter.line_segment(line, Stroke::new(1.5, tint));
        }
        if !states.names {
            continue;
        }
        let Some(named) = states.state(state) else {
            continue;
        };
        let text = galley(ui, &named.label, font.clone());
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
    // Runs too narrow for a segment are vertical lines, one a pixel column: the last run there
    // draws over the others.
    let column = |x: f32| (x * painter.pixels_per_point()).floor() as i64;
    let mut line: Option<(f32, Color32)> = None;
    let flush = |line: &mut Option<(f32, Color32)>| {
        if let Some((at, tint)) = line.take() {
            painter.line_segment(
                [pos2(at, band.min.y), pos2(at, band.max.y)],
                Stroke::new(1.0, tint),
            );
        }
    };
    for run in runs {
        // A bus value draws in the channel's color.
        let (tint, floating) = match (run.state, run.value, states.bus) {
            (Some(state), _, _) => (
                color_of(states, state, theme, color),
                states.floating(state),
            ),
            (None, Some(_), Some(_)) => (color, false),
            _ => continue,
        };
        let width = run.to - run.from;
        if !floating && width < 2.0 {
            if line.is_some_and(|(at, _)| column(at) != column(run.from)) {
                flush(&mut line);
            }
            line = Some((run.from, tint));
            continue;
        }
        flush(&mut line);
        if floating {
            let line = [pos2(run.from, middle), pos2(run.to, middle)];
            frame::dashed(painter, line, Stroke::new(1.5, tint), (4.0, 3.0));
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
        let pad = 2.0 * point + 4.0;
        if width <= pad {
            continue;
        }
        // A bus value writes itself in the radix.
        let label = match (run.state, run.value, states.bus) {
            (Some(state), _, _) if states.names => {
                Cow::Borrowed(states.state(state).map_or("", |state| state.label.as_str()))
            }
            (None, Some(value), Some(bus)) => {
                Cow::Owned(bus.write(value, radix.unwrap_or(bus.radix)))
            }
            _ => continue,
        };
        // A name too long for its segment shortens to its first letter (A for ACK). A value never
        // does: the first digit of 0xA5 or 165 would read as another value.
        let fits = |text: &std::sync::Arc<egui::Galley>| text.size().x + pad <= width;
        let mut text = galley(ui, &*label, font.clone());
        if !fits(&text)
            && run.state.is_some()
            && let Some(first) = first_letter(&label)
        {
            text = galley(ui, first, font.clone());
        }
        if fits(&text) {
            // Centred in what is visible of the segment, so a long run keeps its name in view.
            let from = run.from.max(clip.min.x);
            let to = run.to.min(clip.max.x);
            let lowest = run.from + point + 2.0 + text.size().x / 2.0;
            // Rounding can put the upper bound a hair below the lower one when the text just fits.
            let highest = (run.to - point - 2.0 - text.size().x / 2.0).max(lowest);
            let centre = f32::midpoint(from, to).clamp(lowest, highest);
            painter.galley(
                pos2(centre - text.size().x / 2.0, middle - text.size().y / 2.0),
                text,
                theme.text(),
            );
        }
    }
    flush(&mut line);
}

/// Paints a point where `channel` is sampled: at each chosen edge of its clock channel, moved by
/// its delay, on the level the channel holds there; none on a floating state or a gap
/// (RC-CHART-17.8).
pub(in super::super) fn sampling(
    ui: &Ui,
    painter: &Painter,
    channels: &[std::sync::Arc<LinkedChannel>],
    channel: &LinkedChannel,
    x: &Axis,
    y: &Axis,
    color: Color32,
) {
    let Some(sampling) = &channel.sampling else {
        return;
    };
    let Some(clock) = channels.iter().find(|other| other.id == sampling.clock) else {
        return;
    };
    let theme = Theme::of(ui);
    let range = (x.domain.0 - sampling.delay, x.domain.1 - sampling.delay);
    let edges = clock.edges(sampling.edge, range);
    // Points closer than 4 px crowd into a bar: draw none until the reader zooms in.
    if edges.len() as f32 > (x.range.1 - x.range.0).abs() / 4.0 {
        return;
    }
    for edge in edges {
        let at = edge + sampling.delay;
        let Some(reading) = channel.sample_at(at, x.scale) else {
            continue;
        };
        let tint = match (reading.state, &channel.states) {
            (Some(state), Some(states)) if states.floating(state) => continue,
            _ if sampling.mark.color.is_some() || sampling.mark.tone.is_some() => sampling
                .mark
                .color
                .unwrap_or_else(|| series_color(&theme, 0, sampling.mark.tone)),
            (Some(state), Some(states)) => color_of(states, state, &theme, color),
            _ => color,
        };
        if let (Some(px), Some(py)) = (x.map(at), y.map(reading.y)) {
            paint_mark(
                painter,
                pos2(px, py),
                sampling.mark.shape,
                tint,
                theme.surface(),
            );
        }
    }
}

/// One sampling point, about 6 px across, ringed in the surface so it reads over its trace.
fn paint_mark(painter: &Painter, at: Pos2, shape: SampleShape, fill: Color32, ring: Color32) {
    const R: f32 = 3.0;
    let ring_stroke = Stroke::new(1.0, ring);
    let polygon = |points: Vec<Pos2>| {
        painter.add(Shape::convex_polygon(points, fill, ring_stroke));
    };
    match shape {
        SampleShape::Circle => {
            painter.circle_filled(at, R, fill);
            crate::common::paint_ring(
                painter,
                at,
                R + ring_stroke.width / 2.0,
                Color32::TRANSPARENT,
                ring_stroke,
            );
        }
        SampleShape::Square => polygon(vec![
            at + vec2(-R, -R),
            at + vec2(R, -R),
            at + vec2(R, R),
            at + vec2(-R, R),
        ]),
        SampleShape::Diamond => {
            let d = R * 1.35;
            polygon(vec![
                at + vec2(0.0, -d),
                at + vec2(d, 0.0),
                at + vec2(0.0, d),
                at + vec2(-d, 0.0),
            ]);
        }
        SampleShape::Triangle => {
            let d = R * 1.3;
            polygon(vec![
                at + vec2(0.0, -d),
                at + vec2(d, d * 0.8),
                at + vec2(-d, d * 0.8),
            ]);
        }
        SampleShape::Cross => {
            for (a, b) in [(vec2(-R, -R), vec2(R, R)), (vec2(-R, R), vec2(R, -R))] {
                painter.line_segment([at + a, at + b], Stroke::new(1.5, fill));
            }
        }
        SampleShape::Tick => {
            painter.line_segment(
                [at + vec2(0.0, -R * 1.7), at + vec2(0.0, R * 1.7)],
                Stroke::new(1.5, fill),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chart::linked::BusValue;
    use crate::chart::viewport::AxisScale;

    // RC-CHART-17.3: a name too long for its run shortens to its first letter, whole.
    #[test]
    fn a_name_shortens_to_a_whole_letter() {
        assert_eq!(first_letter("ACK"), Some("A"));
        assert_eq!(first_letter("e\u{301}tat"), Some("e\u{301}"));
        assert_eq!(
            first_letter("\u{1f1e9}\u{1f1ea} up"),
            Some("\u{1f1e9}\u{1f1ea}")
        );
        assert_eq!(first_letter(""), None);
    }

    // RC-CHART-17.7: a bus lane zoomed out draws a line a pixel column, not one a sample.
    #[test]
    fn a_dense_bus_draws_one_line_a_column() {
        const WIDTH: f32 = 400.0;
        let samples = (0..100_000_u32).map(|at| (f64::from(at), BusValue::Value(at.into())));
        let bus = LinkedChannel::bus("d", "Data", 8, [], samples);
        let axis = |domain, range| Axis {
            domain,
            range,
            scale: AxisScale::Linear,
        };
        let ctx = egui::Context::default();
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            let area = Rect::from_min_size(Pos2::ZERO, vec2(WIDTH, 40.0));
            let states = bus.states.as_ref().expect("a bus has states");
            paint(
                ui,
                &ui.painter_at(area),
                (states, None),
                &bus.samples,
                &axis((0.0, 99_999.0), (0.0, WIDTH)),
                &axis((0.0, 1.0), (40.0, 0.0)),
                Color32::RED,
                None,
            );
        });
        output.textures_delta.clear();
        let shapes = output.shapes.len() as f32;
        assert!((WIDTH - 2.0..=WIDTH + 4.0).contains(&shapes), "{shapes}");
    }
}

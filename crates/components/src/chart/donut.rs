//! Donut chart (RC-CHART-7).

use std::f32::consts::TAU;
use std::hash::Hash;

use egui::{Align2, Color32, Mesh, Pos2, Sense, Shape, Stroke, Ui, vec2};
use rusty_theme::{Theme, Weight};

use super::frame::{self, Parts, Table};
use super::marks::{self, Hit, Mark, Nav, Tip};
use super::{Options, finite_length, format, frame_options, series_color};
use crate::Tone;
use crate::common::galley;
use crate::segmented_bar::segment_shares;

/// One segment of a donut: a slice when its value is finite and positive.
#[derive(Clone, Debug, PartialEq)]
#[must_use]
pub struct DonutSegment {
    id: String,
    label: String,
    tone: Option<Tone>,
    value: f64,
}

impl DonutSegment {
    /// A segment named `label`, keyed by `id`.
    pub fn new(id: impl Into<String>, label: impl Into<String>, value: f64) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            tone: None,
            value,
        }
    }

    /// Colors the segment with a tone instead of its category color.
    pub fn tone(mut self, tone: Tone) -> Self {
        self.tone = Some(tone);
        self
    }

    fn amount(&self) -> f64 {
        if self.value.is_finite() && self.value > 0.0 {
            self.value
        } else {
            0.0
        }
    }
}

/// A donut chart: each segment's share of the shown total, clockwise from the top, around the
/// total (RC-CHART-7).
#[must_use]
pub struct DonutChart {
    id_salt: egui::IdSalt,
    label: String,
    segments: Vec<DonutSegment>,
    diameter: f32,
    category_label: String,
    options: Options,
}

impl DonutChart {
    /// A chart titled `label`; `id_salt` keys its state.
    pub fn new(id_salt: impl Hash + std::fmt::Debug, label: impl Into<String>) -> Self {
        Self {
            id_salt: egui::IdSalt::new(id_salt),
            label: label.into(),
            segments: Vec::new(),
            diameter: 160.0,
            category_label: "Category".to_owned(),
            options: Options::default(),
        }
    }

    /// Adds a segment.
    pub fn segment(mut self, segment: DonutSegment) -> Self {
        self.segments.push(segment);
        self
    }

    /// The drawing's diameter, 160 by default; one that is not finite or is below zero leaves it as
    /// it was.
    pub fn diameter(mut self, diameter: f32) -> Self {
        self.diameter = finite_length(diameter, self.diameter);
        self
    }

    /// Heads the table's category column, `Category` by default.
    pub fn category_label(mut self, label: impl Into<String>) -> Self {
        self.category_label = label.into();
        self
    }

    frame_options!();

    /// Draws the chart.
    pub fn show(self, ui: &mut Ui) -> frame::ChartResponse {
        let id = ui.make_persistent_id(self.id_salt);
        let memory = frame::Memory::load(ui, id, &self.options);
        let theme = Theme::of(ui);
        let shown: Vec<(usize, &DonutSegment)> = self
            .segments
            .iter()
            .enumerate()
            .filter(|(_, segment)| !memory.is_hidden(&segment.id) && segment.amount() > 0.0)
            .collect();
        let (total, shares) = shares(shown.iter().map(|(_, segment)| *segment));
        let summary = shown
            .iter()
            .zip(&shares)
            .max_by(|a, b| a.0.1.amount().total_cmp(&b.0.1.amount()))
            .map_or_else(String::new, |((_, largest), share)| {
                format!(
                    "Total {}, largest {} at {}",
                    format::number(total),
                    largest.label,
                    format::percent(*share)
                )
            });
        let legend = self.options.legend(
            &theme,
            true,
            false,
            &mut self
                .segments
                .iter()
                .map(|segment| (segment.id.as_str(), segment.label.as_str(), segment.tone)),
        );
        let (_, listed) = self::shares(self.segments.iter());
        let table = |_: &frame::Memory| Table {
            columns: vec![
                self.category_label.clone(),
                "Value".to_owned(),
                "Share".to_owned(),
            ],
            rows: self
                .segments
                .iter()
                .zip(&listed)
                .map(|(segment, share)| {
                    vec![
                        segment.label.clone(),
                        format::number(segment.amount()),
                        format::percent(*share),
                    ]
                })
                .collect(),
        };
        let parts = Parts {
            summary,
            empty: shown.is_empty(),
            legend,
            table: &table,
        };
        frame::show(
            ui,
            id,
            &self.label,
            &self.options,
            memory,
            &parts,
            |ui, memory| {
                let (rect, _) =
                    ui.allocate_exact_size(vec2(self.diameter, self.diameter), Sense::hover());
                let centre = rect.center();
                let outer = self.diameter / 2.0;
                let inner = outer * 0.6;
                let mut start = 0.0f32;
                let mut marks = Vec::new();
                for (row_place, ((slot, segment), share)) in shown.iter().zip(&shares).enumerate() {
                    let end = (start + *share as f32).min(1.0);
                    let color = series_color(&theme, *slot, segment.tone);
                    marks.push(Mark {
                        key: (segment.id.clone(), (0, 0)),
                        index: 0,
                        row: 0,
                        along: row_place as f64,
                        hit: Hit::Slice {
                            centre,
                            inner,
                            outer,
                            start,
                            end,
                        },
                        color,
                    });
                    start = end;
                }
                let describe = |at: usize| {
                    let (Some((_, segment)), Some(share)) = (shown.get(at), shares.get(at)) else {
                        let tip = Tip {
                            title: None,
                            label: String::new(),
                            value: String::new(),
                        };
                        return (String::new(), tip);
                    };
                    let value = format::number(segment.amount());
                    let percent = format::percent(*share);
                    let name = format!("{}: {value}, {percent}", segment.label);
                    let tip = Tip {
                        title: None,
                        label: segment.label.clone(),
                        value: format!("{value} ({percent})"),
                    };
                    (name, tip)
                };
                let state = marks::interact(
                    ui,
                    id,
                    memory,
                    &marks,
                    Nav::Series { swap: false },
                    rect,
                    &describe,
                );
                let painter = ui.painter();
                for (index, mark) in marks.iter().enumerate() {
                    let Hit::Slice { start, end, .. } = mark.hit else {
                        continue;
                    };
                    let fill = if state.is_active(index) {
                        mark.color.gamma_multiply(0.8)
                    } else {
                        mark.color
                    };
                    let stroke = if state.has_ring(index) {
                        Stroke::new(3.0, theme.focus())
                    } else {
                        Stroke::new(1.0, theme.canvas())
                    };
                    let outline = ring_outline(centre, inner, outer, start, end);
                    painter.add(ring_mesh(centre, inner, outer, start, end, fill));
                    painter.add(Shape::closed_line(outline, stroke));
                }
                let text = galley(
                    ui,
                    format!("{} total", format::number(total)),
                    theme.font(theme.tokens.font_size_md, Weight::Strong),
                );
                let at = Align2::CENTER_CENTER.anchor_size(centre, text.size());
                painter.galley(at.min, text, theme.text());
                marks::active_ref(&marks, state)
            },
        )
    }
}

/// The sum of the segments and each one's share of it, in proportion also where no number holds
/// the sum.
fn shares<'a>(segments: impl Iterator<Item = &'a DonutSegment>) -> (f64, Vec<f64>) {
    let amounts: Vec<f64> = segments.map(DonutSegment::amount).collect();
    segment_shares(&amounts, None)
}

fn arc(centre: Pos2, radius: f32, start: f32, end: f32) -> Vec<Pos2> {
    let steps = (((end - start) * 128.0).ceil() as usize).max(2);
    (0..=steps)
        .map(|step| {
            let turn = start + (end - start) * step as f32 / steps as f32;
            let angle = turn * TAU;
            centre + vec2(angle.sin(), -angle.cos()) * radius
        })
        .collect()
}

fn ring_outline(centre: Pos2, inner: f32, outer: f32, start: f32, end: f32) -> Vec<Pos2> {
    let mut points = arc(centre, outer, start, end);
    let mut back = arc(centre, inner, start, end);
    back.reverse();
    points.extend(back);
    points
}

fn ring_mesh(centre: Pos2, inner: f32, outer: f32, start: f32, end: f32, color: Color32) -> Shape {
    let outside = arc(centre, outer, start, end);
    let inside = arc(centre, inner, start, end);
    let mut mesh = Mesh::default();
    for (a, b) in outside.iter().zip(&inside) {
        mesh.colored_vertex(*a, color);
        mesh.colored_vertex(*b, color);
    }
    for step in 0..outside.len().saturating_sub(1) {
        let base = (step * 2) as u32;
        mesh.add_triangle(base, base + 1, base + 2);
        mesh.add_triangle(base + 1, base + 3, base + 2);
    }
    Shape::mesh(mesh)
}

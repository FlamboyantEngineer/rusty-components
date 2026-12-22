//! Segmented bar: one bar, donut or pie split into proportional segments, read through a list of
//! every segment's label, count and share (RC-SEGMENTED-BAR-1 to RC-SEGMENTED-BAR-4).

use std::f32::consts::TAU;
use std::fmt::Write as _;
use std::sync::Arc;

use egui::{
    Align, Color32, Galley, Pos2, Rect, Response, Role, Sense, Shape, Stroke, Ui, UiBuilder, Vec2,
    WidgetInfo, pos2, vec2,
};
use rusty_theme::{Theme, Weight};

use crate::common::{Tone, galley};
use crate::progress::cubic_bezier;

/// One part of the whole.
#[derive(Clone, Debug, PartialEq)]
#[must_use]
pub struct Segment {
    label: String,
    value: f64,
    tone: Tone,
}

impl Segment {
    /// A neutral segment of `value`; a value that is not finite and positive counts as 0.
    pub fn new(label: impl Into<String>, value: f64) -> Self {
        Self {
            label: label.into(),
            value,
            tone: Tone::Neutral,
        }
    }

    /// The segment's tone, on its track segment and legend swatch (RC-SEGMENTED-BAR-1.3).
    pub fn tone(mut self, tone: Tone) -> Self {
        self.tone = tone;
        self
    }
}

/// The bar's thickness or the ring's diameter; past `Lg` the figure sizes draw their text larger
/// (RC-SEGMENTED-BAR-1.6).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum BarSize {
    /// A 4 px track, a 16 px ring.
    Sm,
    /// An 8 px track, a 24 px ring.
    #[default]
    Md,
    /// A 12 px track, a 32 px ring.
    Lg,
    /// A 16 px track, a 48 px ring.
    Xl,
    /// A 20 px track, a 64 px ring.
    Xxl,
    /// A 24 px track, a 96 px ring.
    Xxxl,
}

impl BarSize {
    /// Every size.
    pub const ALL: [Self; 6] = [
        Self::Sm,
        Self::Md,
        Self::Lg,
        Self::Xl,
        Self::Xxl,
        Self::Xxxl,
    ];

    fn track(self) -> f32 {
        match self {
            Self::Sm => 4.0,
            Self::Md => 8.0,
            Self::Lg => 12.0,
            Self::Xl => 16.0,
            Self::Xxl => 20.0,
            Self::Xxxl => 24.0,
        }
    }

    fn ring(self) -> f32 {
        match self {
            Self::Sm => 16.0,
            Self::Md => 24.0,
            Self::Lg => 32.0,
            Self::Xl => 48.0,
            Self::Xxl => 64.0,
            Self::Xxxl => 96.0,
        }
    }

    fn figure(self) -> bool {
        matches!(self, Self::Xl | Self::Xxl | Self::Xxxl)
    }

    /// The size's name, as labs print it.
    pub fn name(self) -> &'static str {
        match self {
            Self::Sm => "sm",
            Self::Md => "md",
            Self::Lg => "lg",
            Self::Xl => "xl",
            Self::Xxl => "2xl",
            Self::Xxxl => "3xl",
        }
    }
}

/// How the shares are drawn (RC-SEGMENTED-BAR-3.1).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum SegmentShape {
    /// A straight track, the default.
    #[default]
    Linear,
    /// A ring, from twelve o'clock clockwise.
    Donut,
    /// A filled circle, from twelve o'clock clockwise.
    Pie,
}

/// The whole and each segment's share of it, from 0 to 1 (RC-SEGMENTED-BAR-1.2). The whole is
/// `total` when it is larger than the sum, else the sum; values that are not finite and positive
/// count as 0.
pub fn segment_shares(values: &[f64], total: Option<f64>) -> (f64, Vec<f64>) {
    let clean = |value: f64| {
        if value.is_finite() && value > 0.0 {
            value
        } else {
            0.0
        }
    };
    let sum: f64 = values.iter().copied().map(clean).sum();
    let whole = match total.map(clean) {
        Some(total) if total > sum => total,
        _ => sum,
    };
    let shares = values
        .iter()
        .map(|value| {
            if whole > 0.0 && whole.is_finite() {
                clean(*value) / whole
            } else if whole.is_infinite() {
                // An unrepresentable sum keeps the proportions of the finite amounts.
                let largest = values.iter().copied().map(clean).fold(0.0, f64::max);
                let scaled: f64 = values.iter().map(|value| clean(*value) / largest).sum();
                clean(*value) / largest / scaled
            } else {
                0.0
            }
        })
        .collect();
    (whole, shares)
}

/// A count in English: grouped thousands, at most three decimals.
pub fn format_count(value: f64) -> String {
    if !value.is_finite() {
        return "∞".to_owned();
    }
    let rounded = (value * 1000.0).round() / 1000.0;
    let whole = rounded.trunc();
    let digits = format!("{whole:.0}");
    let mut grouped = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index) % 3 == 0 && digit != '-' {
            grouped.push(',');
        }
        grouped.push(digit);
    }
    let fraction = (rounded - whole).abs();
    if fraction > 0.0 {
        let text = format!("{fraction:.3}");
        let _ = write!(
            grouped,
            "{}",
            text.trim_start_matches('0').trim_end_matches('0')
        );
    }
    grouped
}

/// A share as a percentage with at most one decimal (RC-SEGMENTED-BAR-1.4).
pub fn format_share(share: f64) -> String {
    let tenths = (share * 1000.0).round() / 10.0;
    if tenths.fract() == 0.0 {
        format!("{tenths:.0}%")
    } else {
        format!("{tenths:.1}%")
    }
}

type Format = Box<dyn Fn(f64) -> String>;

/// One bar split into proportional segments; the drawing is decorative and a list of every
/// segment's label, count and share carries its meaning (RC-SEGMENTED-BAR-1, RC-SEGMENTED-BAR-2).
#[must_use = "add it with `ui.add(segmented_bar)`"]
pub struct SegmentedBar {
    segments: Vec<Segment>,
    label: Option<String>,
    total: Option<f64>,
    show_total: bool,
    show_legend: bool,
    size: BarSize,
    shape: SegmentShape,
    animated: bool,
    width: Option<f32>,
    format: Option<Format>,
}

impl SegmentedBar {
    /// A bar of `segments`, in order.
    pub fn new(segments: impl IntoIterator<Item = Segment>) -> Self {
        Self {
            segments: segments.into_iter().collect(),
            label: None,
            total: None,
            show_total: true,
            show_legend: false,
            size: BarSize::Md,
            shape: SegmentShape::Linear,
            animated: false,
            width: None,
            format: None,
        }
    }

    /// The visible label, which names the group.
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into()).filter(|label| !label.is_empty());
        self
    }

    /// The whole, when larger than the sum, leaving the rest of the track empty.
    pub fn total(mut self, total: f64) -> Self {
        self.total = Some(total);
        self
    }

    /// Shows "N total" (the default) or hides it (RC-SEGMENTED-BAR-1.5).
    pub fn show_total(mut self, show: bool) -> Self {
        self.show_total = show;
        self
    }

    /// Shows the legend; by default only assistive technology reads it (RC-SEGMENTED-BAR-1.4).
    pub fn show_legend(mut self, show: bool) -> Self {
        self.show_legend = show;
        self
    }

    /// The size (RC-SEGMENTED-BAR-1.6).
    pub fn size(mut self, size: BarSize) -> Self {
        self.size = size;
        self
    }

    /// Linear, donut or pie (RC-SEGMENTED-BAR-3.1).
    pub fn shape(mut self, shape: SegmentShape) -> Self {
        self.shape = shape;
        self
    }

    /// Fills the segments in order, once, the first time the bar is seen (RC-SEGMENTED-BAR-4).
    pub fn animated(mut self, animated: bool) -> Self {
        self.animated = animated;
        self
    }

    /// The bar's width; the available width by default.
    pub fn width(mut self, width: f32) -> Self {
        self.width = Some(width);
        self
    }

    /// Formats counts and the total, such as with a unit.
    pub fn format(mut self, format: impl Fn(f64) -> String + 'static) -> Self {
        self.format = Some(Box::new(format));
        self
    }
}

/// The sweep's progress, from 0 to 1, after it starts on first sight (RC-SEGMENTED-BAR-4.1).
fn sweep(ui: &Ui, id: egui::Id, rect: Rect) -> f32 {
    let theme = Theme::of(ui);
    let now = ui.input(|input| input.time);
    let started: Option<f64> = ui.ctx().data(|data| data.get_temp(id));
    let start = match started {
        Some(start) => start,
        None if ui.is_rect_visible(rect) => {
            ui.ctx().data_mut(|data| data.insert_temp(id, now));
            now
        }
        None => return 0.0,
    };
    // Half the shared loop, eased with cubic-bezier(0.65, 0, 0.35, 1) over the whole drawing.
    if crate::motion::reduced(ui.ctx()) {
        // Reduced motion draws the bar whole at once (RC-MOTION-1.3).
        return 1.0;
    }
    let duration = f64::from(theme.tokens.duration_loop / 2.0).max(0.01);
    let t = ((now - start) / duration).clamp(0.0, 1.0) as f32;
    if t < 1.0 {
        ui.ctx().request_repaint();
    }
    cubic_bezier(0.65, 0.0, 0.35, 1.0, t)
}

struct Entry {
    swatch: Color32,
    label: Arc<Galley>,
    value: Arc<Galley>,
    share: Arc<Galley>,
    name: String,
}

impl SegmentedBar {
    fn legend(
        &self,
        ui: &Ui,
        theme: &Theme,
        shares: &[f64],
        counts: &dyn Fn(f64) -> String,
    ) -> Vec<Entry> {
        let tokens = theme.tokens;
        let size = if self.size.figure() {
            tokens.font_size_md
        } else {
            tokens.font_size_sm
        };
        self.segments
            .iter()
            .zip(shares)
            .map(|(segment, share)| {
                let value = counts(segment.value.max(0.0));
                let share = format_share(*share);
                Entry {
                    swatch: match segment.tone {
                        Tone::Neutral => theme.border_strong(),
                        tone => tone.fill(theme),
                    },
                    name: format!("{} {value} {share}", segment.label),
                    label: galley(
                        ui,
                        segment.label.as_str(),
                        theme.font(size, Weight::Regular),
                    ),
                    value: galley(ui, value, theme.font(size, Weight::Strong)),
                    share: galley(ui, share, theme.font(size, Weight::Regular)),
                }
            })
            .collect()
    }
}

/// Lays the legend out in wrapping rows from `origin` within `width`: each entry's rect.
fn legend_rects(entries: &[Entry], origin: Pos2, width: f32) -> Vec<Rect> {
    // .ui-segmented-bar__legend { gap: 4px 16px }, .ui-segmented-bar__item { gap: 6px }
    let mut rects = Vec::with_capacity(entries.len());
    let (mut x, mut y, mut line) = (origin.x, origin.y, 0.0_f32);
    for entry in entries {
        let size = vec2(
            8.0 + 6.0
                + entry.label.size().x
                + 6.0
                + entry.value.size().x
                + 6.0
                + entry.share.size().x,
            entry.label.size().y,
        );
        if x > origin.x && x + size.x > origin.x + width {
            x = origin.x;
            y += line + 4.0;
            line = 0.0;
        }
        rects.push(Rect::from_min_size(pos2(x, y), size));
        x += size.x + 16.0;
        line = line.max(size.y);
    }
    rects
}

fn paint_entry(ui: &Ui, theme: &Theme, entry: &Entry, rect: Rect) {
    let painter = ui.painter();
    let swatch = Rect::from_center_size(pos2(rect.min.x + 4.0, rect.center().y), Vec2::splat(8.0));
    painter.rect_filled(
        swatch,
        rusty_theme::radius(theme.tokens.radius_xs),
        entry.swatch,
    );
    let mut x = rect.min.x + 14.0;
    for (text, color) in [
        (&entry.label, theme.text()),
        (&entry.value, theme.text()),
        (&entry.share, theme.muted()),
    ] {
        painter.galley(pos2(x, rect.min.y), text.clone(), color);
        x += text.size().x + 6.0;
    }
}

/// The ring's arc from fraction `from` to `to` of a turn, clockwise from twelve o'clock.
fn arc(center: Pos2, radius: f32, from: f32, to: f32, stroke: Stroke) -> Shape {
    let steps = (((to - from) * 96.0).ceil() as usize).max(2);
    let points = (0..=steps)
        .map(|step| {
            let turn = from + (to - from) * step as f32 / steps as f32;
            let angle = turn * TAU - TAU / 4.0;
            center + radius * Vec2::angled(angle)
        })
        .collect();
    Shape::line(points, stroke)
}

impl egui::Widget for SegmentedBar {
    fn ui(self, ui: &mut Ui) -> Response {
        crate::common::upright(ui, |ui| self.show_upright(ui))
    }
}

impl SegmentedBar {
    /// Draws it from its top left corner down.
    fn show_upright(self, ui: &mut Ui) -> Response {
        let theme = Theme::of(ui);
        let tokens = theme.tokens;
        let values: Vec<f64> = self.segments.iter().map(|segment| segment.value).collect();
        let (whole, shares) = segment_shares(&values, self.total);
        let counts: &dyn Fn(f64) -> String = match &self.format {
            Some(format) => format.as_ref(),
            None => &format_count,
        };
        let figure = self.size.figure();
        let label_size = match self.size {
            BarSize::Xxxl => tokens.font_size_xl,
            _ if figure => tokens.font_size_lg,
            _ => tokens.font_size_md,
        };
        let small = if figure {
            tokens.font_size_md
        } else {
            tokens.font_size_sm
        };
        let label = self
            .label
            .as_deref()
            .map(|text| galley(ui, text, theme.font(label_size, Weight::Regular)));
        let total = self.show_total.then(|| {
            galley(
                ui,
                format!("{} total", counts(whole)),
                theme.font(small, Weight::Regular),
            )
        });
        let entries = self.legend(ui, &theme, &shares, counts);
        let mut builder = UiBuilder::new().accessibility_role(Role::Group);
        if let Some(label) = &self.label {
            builder = builder.accessibility_label(label.clone());
        }
        let id = ui.next_auto_id();
        let progress_id = id.with("sweep");
        let shape = self.shape;
        let size = self.size;
        let animated = self.animated;
        let show_legend = self.show_legend;
        let width = self.width;
        ui.scope_builder(builder, |ui| {
            let available = width.unwrap_or_else(|| ui.available_width()).max(80.0);
            let painter = ui.painter().clone();
            let origin = ui.cursor().min;
            // The drawn segments and where each starts, as fractions of the whole.
            let mut start = 0.0_f32;
            let parts: Vec<(f32, f32, Tone)> = self
                .segments
                .iter()
                .zip(&shares)
                .map(|(segment, share)| {
                    let part = (start, *share as f32, segment.tone);
                    start += *share as f32;
                    part
                })
                .collect();
            let drawn = start;
            let fill = |progress: f32, start: f32, share: f32| {
                if animated {
                    ((progress * drawn - start) / share.max(0.0001)).clamp(0.0, 1.0)
                } else {
                    1.0
                }
            };
            let (rect, legend_origin, legend_width) = if shape == SegmentShape::Linear {
                // .ui-segmented-bar { grid; gap: 4px 8px }: label and total, then the track.
                let head = label
                    .iter()
                    .chain(total.iter())
                    .map(|galley| galley.size().y)
                    .fold(0.0_f32, f32::max);
                let head_gap = if head > 0.0 { 4.0 } else { 0.0 };
                let track_top = origin.y + head + head_gap;
                let track =
                    Rect::from_min_size(pos2(origin.x, track_top), vec2(available, size.track()));
                if let Some(galley) = &label {
                    painter.galley(
                        pos2(origin.x, origin.y + head - galley.size().y),
                        galley.clone(),
                        theme.text(),
                    );
                }
                if let Some(galley) = &total {
                    painter.galley(
                        pos2(
                            track.max.x - galley.size().x,
                            origin.y + head - galley.size().y,
                        ),
                        galley.clone(),
                        theme.muted(),
                    );
                }
                let corner = rusty_theme::radius(size.track() / 2.0);
                painter.rect_filled(track, corner, theme.border());
                let progress = if animated {
                    sweep(ui, progress_id, track)
                } else {
                    1.0
                };
                let clip = painter.with_clip_rect(track.intersect(ui.clip_rect()));
                // The rounded track clips its segments: draw each inside a rounded mask by
                // filling the track shape's span.
                for (index, (start, share, tone)) in parts.iter().enumerate() {
                    if *share <= 0.0 {
                        continue;
                    }
                    let x = track.min.x + track.width() * start;
                    let w = track.width() * share * fill(progress, *start, *share);
                    if w <= 0.0 {
                        continue;
                    }
                    let segment =
                        Rect::from_min_size(pos2(x, track.min.y), vec2(w, track.height()));
                    let color = match tone {
                        Tone::Neutral => theme.border_strong(),
                        tone => tone.fill(&theme),
                    };
                    clip.with_clip_rect(segment.intersect(clip.clip_rect()))
                        .rect_filled(track, corner, color);
                    if index > 0 && parts[..index].iter().any(|part| part.1 > 0.0) {
                        // A separator inside the segment, at most a third of it wide.
                        let separator = (track.width() * share / 3.0).min(1.0);
                        clip.with_clip_rect(segment.intersect(clip.clip_rect()))
                            .rect_filled(
                                Rect::from_min_size(segment.min, vec2(separator, track.height())),
                                0.0,
                                theme.surface(),
                            );
                    }
                }
                let legend_top = track.max.y + 4.0 + 2.0;
                (
                    track.union(Rect::from_min_size(origin, vec2(available, 0.0))),
                    pos2(origin.x, legend_top),
                    available,
                )
            } else {
                // .ui-segmented-bar:not([data-shape='linear']): ring first, then the text.
                let diameter = size.ring();
                let ring = Rect::from_min_size(origin, Vec2::splat(diameter));
                let scale = diameter / 32.0;
                let (radius, stroke) = if shape == SegmentShape::Pie {
                    (8.0, 16.0)
                } else {
                    (13.0, 4.0)
                };
                painter.circle_stroke(
                    ring.center(),
                    radius * scale,
                    Stroke::new(stroke * scale, theme.border()),
                );
                let progress = if animated {
                    sweep(ui, progress_id, ring)
                } else {
                    1.0
                };
                for (start, share, tone) in &parts {
                    let reached = share * fill(progress, *start, *share);
                    if reached <= 0.0 {
                        continue;
                    }
                    let color = match tone {
                        Tone::Neutral => theme.border_strong(),
                        tone => tone.color(&theme),
                    };
                    painter.add(arc(
                        ring.center(),
                        radius * scale,
                        *start,
                        start + reached,
                        Stroke::new(stroke * scale, color),
                    ));
                }
                let mut x = ring.max.x + 8.0;
                for (galley, color) in label
                    .iter()
                    .map(|galley| (galley, theme.text()))
                    .chain(total.iter().map(|galley| (galley, theme.muted())))
                {
                    painter.galley(
                        pos2(x, ring.center().y - galley.size().y / 2.0),
                        galley.clone(),
                        color,
                    );
                    x += galley.size().x + 8.0;
                }
                let text_rect = Rect::from_min_max(ring.min, pos2(x - 8.0, ring.max.y));
                if show_legend {
                    let legend_width = (available - (x - origin.x)).max(120.0);
                    let rects = legend_rects(&entries, pos2(x, ring.min.y), legend_width);
                    let height =
                        rects.iter().map(Rect::bottom).fold(ring.min.y, f32::max) - ring.min.y;
                    let dy = ((diameter - height) / 2.0).max(0.0);
                    (text_rect, pos2(x, ring.min.y + dy), legend_width)
                } else {
                    (text_rect, pos2(x, ring.min.y), 0.0)
                }
            };
            // The list every segment reads in; painted only with `show_legend`.
            let rects = legend_rects(&entries, legend_origin, legend_width.max(1.0));
            let bottom = if show_legend {
                rects.iter().map(Rect::bottom).fold(rect.bottom(), f32::max)
            } else {
                rect.bottom()
            };
            let list = UiBuilder::new()
                .max_rect(Rect::from_min_max(
                    legend_origin,
                    pos2(
                        legend_origin.x + legend_width.max(1.0),
                        bottom.max(legend_origin.y + 1.0),
                    ),
                ))
                .accessibility_role(Role::List)
                .layout(egui::Layout::left_to_right(Align::Min));
            ui.scope_builder(list, |ui| {
                for (entry, item) in entries.iter().zip(&rects) {
                    let area = if show_legend {
                        *item
                    } else {
                        Rect::from_min_size(legend_origin, Vec2::ZERO)
                    };
                    let response = ui.allocate_rect(area, Sense::hover());
                    crate::common::access::widget_info(&response, &|| {
                        WidgetInfo::labeled(Role::ListItem, true, &entry.name)
                    });
                    if show_legend && ui.is_rect_visible(*item) {
                        paint_entry(ui, &theme, entry, *item);
                    }
                }
            });
            let right = if shape == SegmentShape::Linear {
                origin.x + available
            } else if show_legend {
                rects.iter().map(Rect::right).fold(rect.right(), f32::max)
            } else {
                rect.right()
            };
            ui.allocate_rect(
                Rect::from_min_max(origin, pos2(right, bottom)),
                Sense::hover(),
            );
        })
        .response
    }
}

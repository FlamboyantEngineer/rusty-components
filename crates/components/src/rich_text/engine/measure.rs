//! Measures text for canvist's layout with egui's fonts, so the lines it breaks are the lines
//! egui paints: each segment's advances sum to the width egui lays the segment out at, kerning
//! included.

use canvist::layout::{FontMetrics, FontSpec, MeasureBatch, MeasureOutput, TextMeasurer};
use egui::epaint::text::{FontsView, LayoutJob, TextFormat, TextWrapping};
use egui::text::CCursor;
use egui::{Color32, FontFamily, FontId};
use rusty_theme::Weight;

/// The egui font and slant a canvist font names. The family list names Geist Mono (or any
/// `mono` family) for code and Geist otherwise; weights from 600 draw with the strong face and
/// 500 with the medium one, as the tokens name them.
pub(super) fn egui_font(spec: &FontSpec, weights: bool) -> (FontId, bool) {
    let family = if spec.family.to_ascii_lowercase().contains("mono") {
        FontFamily::Monospace
    } else if !weights {
        FontFamily::Proportional
    } else if spec.weight >= 600 {
        Weight::Strong.family()
    } else if spec.weight >= 500 {
        Weight::Medium.family()
    } else {
        Weight::Regular.family()
    };
    (FontId::new(spec.size, family), spec.italic)
}

/// The layout of `text` on one line in `spec`, unrounded so the advances add up exactly.
pub(super) fn job(
    text: &str,
    spec: &FontSpec,
    weights: bool,
    color: Color32,
    letter_spacing: f32,
) -> LayoutJob {
    let (font_id, italics) = egui_font(spec, weights);
    let mut job = LayoutJob::single_section(
        text.to_owned(),
        TextFormat {
            font_id,
            italics,
            color,
            extra_letter_spacing: letter_spacing,
            ..TextFormat::default()
        },
    );
    job.wrap = TextWrapping::no_max_width();
    job.round_output_to_gui = false;
    job
}

/// A [`TextMeasurer`] over egui's fonts.
pub(super) struct EguiMeasurer<'a, 'b> {
    fonts: &'a mut FontsView<'b>,
    /// The weight faces are installed ([`rusty_theme::weights_installed`]).
    weights: bool,
}

impl<'a, 'b> EguiMeasurer<'a, 'b> {
    pub(super) fn new(fonts: &'a mut FontsView<'b>, weights: bool) -> Self {
        Self { fonts, weights }
    }

    fn metrics(&mut self, spec: &FontSpec) -> FontMetrics {
        let galley = self
            .fonts
            .layout_job(job("x", spec, self.weights, Color32::WHITE, 0.0));
        let glyph = galley.rows.first().and_then(|row| row.glyphs.first());
        let (ascent, height) = glyph.map_or((spec.size * 0.8, spec.size), |glyph| {
            (glyph.font_ascent, glyph.font_height)
        });
        FontMetrics {
            ascent,
            descent: (height - ascent).max(0.0),
        }
    }

    fn advances(&mut self, spec: &FontSpec, text: &str, out: &mut Vec<f32>) {
        let galley = self
            .fonts
            .layout_job(job(text, spec, self.weights, Color32::WHITE, 0.0));
        let count = text.chars().count();
        let mut previous = galley.pos_from_cursor(CCursor::new(0)).min.x;
        for index in 1..=count {
            let x = galley.pos_from_cursor(CCursor::new(index)).min.x;
            out.push((x - previous).max(0.0));
            previous = x;
        }
    }
}

impl TextMeasurer for EguiMeasurer<'_, '_> {
    fn measure(&mut self, batch: &MeasureBatch<'_>, out: &mut MeasureOutput) {
        let fallback = FontSpec {
            family: "sans-serif".into(),
            size: 14.0,
            weight: 400,
            italic: false,
        };
        for &font in batch.metrics {
            let spec = batch
                .font(font)
                .cloned()
                .unwrap_or_else(|| fallback.clone());
            let metrics = self.metrics(&spec);
            out.metrics.push(metrics);
        }
        for segment in batch.segments {
            let spec = batch
                .font(segment.font)
                .cloned()
                .unwrap_or_else(|| fallback.clone());
            self.advances(&spec, segment.text, &mut out.advances);
        }
    }
}

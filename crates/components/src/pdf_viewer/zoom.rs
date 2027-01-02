//! The viewer's zoom: a ladder of percentages and the fit modes resolved against the space the
//! pages have (RC-PDF-VIEWER-3).

use egui::Vec2;

/// A zoom in percent, or a fit mode resolved against the space the pages have.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum PdfZoom {
    /// This percentage, where 100% shows a page at its printed size.
    Percent(f64),
    /// The widest page fills the page column's width, at 200% at most.
    #[default]
    PageWidth,
    /// The largest page shows whole in the page column.
    PageFit,
}

/// Points on screen per PDF point at 100%: a page shows at its printed size, 96 points an inch.
pub const POINTS_PER_PDF_POINT: f64 = 96.0 / 72.0;

// A wide pane does not blow the text up.
const MAX_FIT_WIDTH: f64 = 200.0;
// A fit shows all it names, also where that is below the lowest level: a drawing sheet in a narrow
// pane.
const MIN_FIT: f64 = 5.0;

/// The default zoom ladder: a 25% grid from 25% to 1000%.
pub fn pdf_zoom_levels() -> Vec<f64> {
    (1..=40).map(|step| f64::from(step) * 25.0).collect()
}

/// `levels` when they hold at least two finite, positive, strictly increasing percentages,
/// else the default ladder (RC-PDF-VIEWER-3.7).
pub fn resolve_zoom_levels(levels: Option<&[f64]>) -> Vec<f64> {
    match levels {
        Some(levels)
            if levels.len() >= 2
                && levels.iter().all(|level| level.is_finite() && *level > 0.0)
                && levels
                    .array_windows()
                    .all(|&[first, second]| first < second) =>
        {
            levels.to_vec()
        }
        _ => pdf_zoom_levels(),
    }
}

/// The percentage `zoom` applies on `levels` (kept between the lowest and the highest finite one;
/// a percentage that is no number applies 100), fitting `page` (points) into `available`
/// (screen points) for the fit modes, which go below the lowest level where the page needs it.
pub fn resolve_zoom_percent(
    zoom: PdfZoom,
    levels: &[f64],
    page: Option<Vec2>,
    available: Option<Vec2>,
) -> f64 {
    let finite = || levels.iter().copied().filter(|level| level.is_finite());
    let min = finite().reduce(f64::min).unwrap_or(25.0);
    let max = finite().reduce(f64::max).unwrap_or(1000.0);
    let clamp = |value: f64| if value.is_nan() { 100.0 } else { value }.clamp(min, max);
    let fit = match zoom {
        PdfZoom::Percent(percent) => return clamp(percent),
        fit @ (PdfZoom::PageWidth | PdfZoom::PageFit) => fit,
    };
    let (Some(page), Some(available)) = (page, available) else {
        return clamp(100.0);
    };
    if page.x <= 0.0 || page.y <= 0.0 {
        return clamp(100.0);
    }
    let clamp_fit = |value: f64| value.clamp(MIN_FIT.min(min), max);
    let width = f64::from(available.x) / (f64::from(page.x) * POINTS_PER_PDF_POINT) * 100.0;
    if fit == PdfZoom::PageWidth {
        return clamp_fit(width.min(MAX_FIT_WIDTH));
    }
    let height = f64::from(available.y) / (f64::from(page.y) * POINTS_PER_PDF_POINT) * 100.0;
    clamp_fit(width.min(height))
}

/// Screen points per PDF point at a zoom in percent.
pub fn zoom_scale(percent: f64) -> f32 {
    (percent / 100.0 * POINTS_PER_PDF_POINT) as f32
}

/// The widest and the tallest page, so a fit holds for every page.
pub(crate) fn largest_page(sizes: &[Vec2]) -> Option<Vec2> {
    sizes.iter().copied().reduce(Vec2::max)
}

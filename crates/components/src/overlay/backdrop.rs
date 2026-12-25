//! Backdrop blur: what a scrim covers shows blurred beneath it, as the reference sheet's
//! `backdrop-filter: blur(var(--ref-scrim-blur))` (`specs/LOADING-OVERLAY.md`, RC-LOADING-2.4).
//!
//! egui paints shapes, not pixels, so the blur is drawn from the covered shapes themselves: each
//! is replaced, in place, by faint copies spread about it as a Gaussian of standard deviation
//! `sigma` spreads a point. Copies of a surface covered by every one of them add up to
//! [`COVERED`] of its opacity; text and edges spread over the copies' disc and fade out.

use egui::{
    Context, Id, LayerId, Rect, Shape, Ui, Vec2,
    epaint::{ClippedShape, shape_transform::adjust_colors},
    layers::ShapeIdx,
    vec2,
};

/// The most copies that stand for one shape.
const TAPS: usize = 64;
/// The fewest copies that stand for one of many shapes, whose grain is lost among them.
const FEW_TAPS: usize = 16;
/// How many copies the covered shapes share, within [`FEW_TAPS`] and [`TAPS`] each: a frame costs
/// about the same from 50 covered shapes to 200.
const COPIES: usize = 3200;
/// The opacity a surface every copy covers adds up to.
const COVERED: f32 = 0.96;
/// Below this deviation (in points) a blur is not drawn.
const SHARP: f32 = 0.25;

/// Blurs the shapes painted on `layer` before `upto` whose visible part lies within `rect`, and
/// keeps their copies inside `rect`. Shapes reaching past `rect` (a page or panel fill behind the
/// covered area) stay sharp.
pub(crate) fn blur_painted(ctx: &Context, layer: LayerId, upto: ShapeIdx, rect: Rect, sigma: f32) {
    if sigma < SHARP {
        return;
    }
    let covered = covered(ctx, layer, upto, rect);
    blur_shapes(ctx, layer, &covered, rect, (sigma, taps(covered.len())));
}

/// How many copies stand for each of `covered` shapes.
fn taps(covered: usize) -> usize {
    (COPIES / covered.max(1)).clamp(FEW_TAPS, TAPS)
}

/// The shapes painted on `layer` before `upto` that a blur of `rect` changes.
fn covered(ctx: &Context, layer: LayerId, upto: ShapeIdx, rect: Rect) -> Vec<ShapeIdx> {
    let within = rect.expand(1.0);
    ctx.graphics(|graphics| {
        let Some(list) = graphics.get(layer) else {
            return Vec::new();
        };
        list.all_entries()
            .take(upto.0)
            .enumerate()
            .filter(|(_, clipped)| is_covered(clipped, within))
            .map(|(index, _)| ShapeIdx(index))
            .collect()
    })
}

fn blur_shapes(
    ctx: &Context,
    layer: LayerId,
    covered: &[ShapeIdx],
    rect: Rect,
    (sigma, taps): (f32, usize),
) {
    ctx.graphics_mut(|graphics| {
        let list = graphics.entry(layer);
        for &index in covered {
            list.mutate_shape(index, |clipped| {
                clipped.clip_rect = clipped.clip_rect.intersect(rect);
                let shape = std::mem::replace(&mut clipped.shape, Shape::Noop);
                clipped.shape = blurred(shape, sigma, taps);
            });
        }
    });
}

/// Blurs, at the end of this pass, every layer egui paints below `above`: the whole window under
/// a fullscreen overlay, including what is painted after the overlay is shown.
pub(crate) fn blur_below(ctx: &Context, above: LayerId, sigma: f32) {
    if sigma < SHARP {
        return;
    }
    ctx.add_plugin(BackdropBlur);
    ctx.data_mut(|data| {
        data.get_temp_mut_or_default::<Vec<(LayerId, f32)>>(requests_id())
            .push((above, sigma));
    });
}

fn requests_id() -> Id {
    Id::unique("rusty-components/backdrop-blur")
}

/// Runs the requests of [`blur_below`] once every layer of the pass is painted.
struct BackdropBlur;

impl egui::Plugin for BackdropBlur {
    fn debug_name(&self) -> &'static str {
        "rusty-components backdrop blur"
    }

    fn on_end_pass(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        let requests = ctx.data_mut(|data| data.remove_temp::<Vec<(LayerId, f32)>>(requests_id()));
        let Some(requests) = requests else {
            return;
        };
        let screen = ctx.content_rect();
        for (above, sigma) in requests {
            // The layers show as one picture, so their shapes count together.
            let layers: Vec<_> = layers_below(&ctx, above)
                .into_iter()
                .map(|layer| (layer, covered(&ctx, layer, ShapeIdx(usize::MAX), screen)))
                .collect();
            let taps = taps(layers.iter().map(|(_, covered)| covered.len()).sum());
            for (layer, covered) in &layers {
                blur_shapes(&ctx, *layer, covered, screen, (sigma, taps));
            }
        }
    }
}

/// The layers egui paints before `above`, as `GraphicLayers::drain` orders them: by order, then
/// back to front within an order. The background layer (the central panel's) is not an area.
pub(super) fn layers_below(ctx: &Context, above: LayerId) -> Vec<LayerId> {
    let areas: Vec<LayerId> = ctx.memory(|memory| memory.layer_ids().collect());
    let place = areas.iter().position(|&layer| layer == above);
    let mut below = vec![LayerId::background()];
    below.extend(areas.iter().enumerate().filter_map(|(index, &layer)| {
        let earlier = layer.order < above.order
            || (layer.order == above.order && place.is_some_and(|place| index < place));
        (earlier && layer != LayerId::background()).then_some(layer)
    }));
    below
}

/// Whether `clipped` shows, all of it within `within`.
fn is_covered(clipped: &ClippedShape, within: Rect) -> bool {
    if matches!(clipped.shape, Shape::Noop | Shape::Callback(_)) {
        return false;
    }
    let visible = clipped
        .shape
        .visual_bounding_rect()
        .intersect(clipped.clip_rect);
    visible.is_positive() && within.contains_rect(visible)
}

/// `shape` as `taps` faint copies about its place.
fn blurred(shape: Shape, sigma: f32, taps: usize) -> Shape {
    let alpha = 1.0 - (1.0 - COVERED).powf(1.0 / taps as f32);
    let faded = faded(shape, alpha);
    Shape::Vec(
        (0..taps)
            .map(|index| {
                let mut copy = faded.clone();
                copy.translate(tap(index, taps, sigma));
                copy
            })
            .collect(),
    )
}

#[expect(
    clippy::wildcard_enum_match_arm,
    reason = "egui's shapes: only the named ones change here, and epaint adds more"
)]
fn faded(shape: Shape, alpha: f32) -> Shape {
    match shape {
        Shape::Vec(shapes) => Shape::Vec(
            shapes
                .into_iter()
                .map(|shape| faded(shape, alpha))
                .collect(),
        ),
        // A galley keeps its colors; its opacity factor fades it without copying its rows.
        Shape::Text(mut text) => {
            text.opacity_factor *= alpha;
            Shape::Text(text)
        }
        mut shape => {
            adjust_colors(&mut shape, move |color| {
                *color = color.gamma_multiply(alpha);
            });
            shape
        }
    }
}

/// The offset of copy `index` of `taps`: on a golden-angle spiral whose radii follow a Gaussian of
/// deviation `sigma`, so equal copies add up to a Gaussian blur.
pub(crate) fn tap(index: usize, taps: usize, sigma: f32) -> Vec2 {
    const GOLDEN_ANGLE: f32 = 2.399_963;
    let share = (index as f32 + 0.5) / taps as f32;
    let radius = sigma * (-2.0 * (1.0 - share).ln()).sqrt();
    let angle = index as f32 * GOLDEN_ANGLE;
    vec2(angle.cos(), angle.sin()) * radius
}

#[cfg(test)]
mod tests {
    use egui::Pos2;

    use super::*;

    // RC-LOADING-2.4: the copies spread as a Gaussian of the given deviation.
    #[test]
    fn taps_spread_as_a_gaussian() {
        let sigma = 4.0;
        let offsets: Vec<Vec2> = (0..TAPS).map(|index| tap(index, TAPS, sigma)).collect();
        let mean = offsets.iter().fold(Vec2::ZERO, |sum, &o| sum + o) / TAPS as f32;
        assert!(mean.length() < sigma * 0.3, "mean {mean:?}");
        let variance = offsets.iter().map(|o| o.length_sq()).sum::<f32>() / TAPS as f32;
        // A 2D Gaussian of deviation σ per axis has E|x|² = 2σ²; the sampled radii fall a little short.
        let expected = 2.0 * sigma * sigma;
        assert!(
            (variance - expected).abs() < expected * 0.25,
            "variance {variance}"
        );
        assert!(offsets.iter().all(|o| o.length() < sigma * 3.5));
    }

    // RC-LOADING-2.4: a surface every copy covers keeps almost all of its opacity.
    #[test]
    fn copies_add_up_to_the_covered_opacity() {
        let alpha = 1.0 - (1.0 - COVERED).powf(1.0 / TAPS as f32);
        let total = 1.0 - (1.0 - alpha).powf(TAPS as f32);
        assert!((total - COVERED).abs() < 1e-4);
    }

    // RC-LOADING-2.4: up to 50 covered shapes get 64 copies each, more of them share 3,200, and
    // each keeps 16.
    #[test]
    fn a_dense_region_draws_fewer_copies() {
        assert_eq!(taps(0), 64);
        for (labels, copies) in [(50, 64), (51, 62), (100, 32), (200, 16), (400, 16)] {
            let ctx = Context::default();
            let rect = Rect::from_min_size(Pos2::ZERO, vec2(100.0, 100.0));
            let layer = LayerId::background();
            let mut drawn = Vec::new();
            let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
                let painter = ui.ctx().layer_painter(layer).with_clip_rect(rect);
                let dot = Rect::from_center_size(rect.center(), vec2(10.0, 10.0));
                let first = painter.add(Shape::Noop);
                for _ in 0..labels {
                    painter.rect_filled(dot, 0.0, egui::Color32::RED);
                }
                blur_painted(ui.ctx(), layer, ShapeIdx(usize::MAX), rect, 4.0);
                ui.ctx().graphics(|graphics| {
                    drawn = graphics
                        .get(layer)
                        .into_iter()
                        .flat_map(|list| list.all_entries().skip(first.0 + 1))
                        .filter_map(|clipped| {
                            if let Shape::Vec(copies) = &clipped.shape {
                                Some(copies.len())
                            } else {
                                None
                            }
                        })
                        .collect();
                });
            });
            output.textures_delta.clear();
            assert_eq!(drawn, vec![copies; labels]);
        }
    }
}

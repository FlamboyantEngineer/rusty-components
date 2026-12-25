//! Math preview: LaTeX source typeset as MathML and drawn (`specs/MATH-PREVIEW.md`, after
//! ui-components' `MathPreview` and `MathField`).

mod field;
mod guard;
mod latex;
mod layout;
mod markup;

use std::{fmt, sync::Arc};

use egui::{
    Align, FontFamily, Galley, Id, IdSalt, Layout, Response, Sense, Ui, WidgetInfo,
    accesskit::Role, pos2, vec2,
};
use rusty_theme::{Theme, Weight};

pub use field::{MathField, MathFieldResponse};
pub use latex::render_latex_math;
pub use markup::{MathElement, MathNode, math_markup, sanitize_math_markup};

use crate::common::access::Describe as _;
use crate::{
    common::{
        focus_visible,
        memory::{load, memo, recall, remember, store},
        paint_focus_inset, setters,
    },
    sideways_scroll::scroll_sideways,
    strings,
};
pub(crate) use layout::{MathBox, MathColors};
use layout::{MathFaces, layout_math};

/// The longest source a preview typesets, in characters, unless told otherwise.
pub const DEFAULT_MATH_MAX_LENGTH: usize = 10_000;

/// How math is set: in a line of text, or on a line of its own.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum MathDisplay {
    /// In its line of text (`display="inline"`), the default.
    #[default]
    Inline,
    /// On a line of its own, centered (`display="block"`).
    Display,
}

/// What a renderer answers for a source (RC-MATH-PREVIEW-1.4).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MathTypeset {
    /// The source as MathML markup, drawn only through the allow-list.
    Ready(String),
    /// The source does not typeset, for this reason.
    Invalid(String),
    /// Still working: the preview asks again next frame and keeps the last math shown.
    Pending,
}

/// Where a preview stands (`data-status`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MathStatus {
    /// The source is blank.
    #[default]
    Empty,
    /// The renderer is working.
    Pending,
    /// The math is typeset.
    Ready,
    /// The source does not typeset, or is too long.
    Invalid,
}

/// Typesets a source to MathML: [`render_latex_math`] by default; a host passes its own.
pub type MathRenderer<'r> = &'r dyn Fn(&str, MathDisplay) -> MathTypeset;

/// What a preview drew.
pub struct MathPreviewResponse {
    /// The preview's area.
    pub response: Response,
    /// Where it stands.
    pub status: MathStatus,
    /// The math shown is for older source, while newer source typesets (`data-stale`).
    pub stale: bool,
    /// The typeset math, for copying it as an equation ([`math_markup`]).
    pub math: Option<Arc<MathElement>>,
}

impl fmt::Debug for MathPreviewResponse {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("MathPreviewResponse")
            .field("status", &self.status)
            .field("stale", &self.stale)
            .finish_non_exhaustive()
    }
}

/// What a source came to.
#[derive(Clone)]
enum Outcome {
    Pending,
    Ready(Option<Arc<MathElement>>),
    Invalid { message: String, too_long: bool },
}

/// A preview's kept state: the source it last asked about, its answer, and the last math typeset.
#[derive(Clone, Default)]
struct Kept {
    asked: Option<(String, MathDisplay)>,
    outcome: Option<Outcome>,
    last: Option<Arc<MathElement>>,
}

/// Math laid out, with what its key only points to: holding them keeps their addresses theirs.
#[derive(Clone)]
struct KeptLayout {
    _math: Arc<MathElement>,
    _probe: Arc<Galley>,
    laid: Arc<MathBox>,
}

/// The math laid out at `size`, kept under `id` while the math, its size, bold family, colors and
/// the display's scale stay the same, egui's fonts still hold the glyphs it points into, and the
/// math is drawn.
pub(crate) fn lay_out(
    ui: &Ui,
    id: Id,
    math: &Arc<MathElement>,
    size: f32,
    bold: &FontFamily,
    colors: MathColors,
) -> Arc<MathBox> {
    let probe = crate::common::atlas_probe(ui);
    let letters = rusty_theme::math_family(ui.ctx());
    let inputs = (
        [Arc::as_ptr(math).addr(), Arc::as_ptr(&probe).addr()],
        [size.to_bits(), ui.ctx().pixels_per_point().to_bits()],
        (bold, &letters),
        [colors.text, colors.canvas, colors.danger],
    );
    let probes = ui.ctx().missing_glyph_policy() == egui::MissingGlyphPolicy::Tofu;
    memo(ui.ctx(), id, &inputs, || KeptLayout {
        laid: ui.fonts_mut(|fonts| {
            let faces = MathFaces {
                bold: bold.clone(),
                letters: letters.clone(),
                probes,
            };
            Arc::new(layout_math(fonts, math, size, faces, colors))
        }),
        _math: Arc::clone(math),
        _probe: Arc::clone(&probe),
    })
    .laid
}

/// The most MathML typeset in one pass, in bytes: some hundred usual formulas.
const PASS_BUDGET: usize = 100_000;
/// What a source that does not typeset counts for.
const INVALID_COST: usize = 10_000;

/// [`render_latex_math`] with a budget all the math of a pass shares: once it is spent the rest
/// waits, pending, for the next pass (RC-MATH-PREVIEW-1.4).
pub(crate) fn typeset_latex(
    ctx: &egui::Context,
    source: &str,
    display: MathDisplay,
) -> MathTypeset {
    let id = Id::unique("rusty-math-budget");
    let pass = ctx.cumulative_pass_nr();
    let spent = load::<(u64, usize)>(ctx, id)
        .filter(|(at, _)| *at == pass)
        .map_or(0, |(_, spent)| spent);
    if spent >= PASS_BUDGET {
        ctx.request_repaint();
        return MathTypeset::Pending;
    }
    let answer = render_latex_math(source, display);
    let cost = match &answer {
        MathTypeset::Ready(mathml) => mathml.len(),
        MathTypeset::Invalid(_) | MathTypeset::Pending => INVALID_COST,
    };
    store(ctx, id, (pass, spent + cost));
    answer
}

/// Whether `source` is longer than `max_length` characters, so it is not typeset
/// (RC-MATH-PREVIEW-1.2).
pub(crate) fn is_math_too_long(source: &str, max_length: usize) -> bool {
    // As many bytes hold no more characters: only a longer source is counted.
    source.len() > max_length && source.chars().count() > max_length
}

/// LaTeX source typeset as math (RC-MATH-PREVIEW-1): the renderer's MathML goes through an
/// allow-list, so untrusted source never draws anything but math. The latest source wins: while
/// newer source typesets, the last math stays shown, marked stale. Math wider than its room
/// scrolls sideways inside its box and takes keyboard focus while it does.
#[must_use = "show it with `.show(ui)`"]
pub struct MathPreview<'a> {
    source: &'a str,
    display: MathDisplay,
    renderer: Option<MathRenderer<'a>>,
    max_length: usize,
    id_salt: Option<IdSalt>,
}

impl<'a> MathPreview<'a> {
    /// A preview of `source`, inline.
    pub fn new(source: &'a str) -> Self {
        Self {
            source,
            display: MathDisplay::Inline,
            renderer: None,
            max_length: DEFAULT_MATH_MAX_LENGTH,
            id_salt: None,
        }
    }

    setters! {
        /// Inline (the default) or display math.
        display(display: MathDisplay) = display;
        /// Typesets with `renderer` instead of [`render_latex_math`].
        renderer(renderer: MathRenderer<'a>) = Some(renderer);
        /// The longest source typeset, in characters; 10000 by default.
        max_length(max_length: usize) = max_length;
    }

    /// Names the preview's kept state; its place by default.
    pub fn id_salt(mut self, id_salt: impl std::hash::Hash + fmt::Debug) -> Self {
        self.id_salt = Some(IdSalt::new(id_salt));
        self
    }

    /// Typesets the source, as far as it has got, and draws it.
    pub fn show(self, ui: &mut Ui) -> MathPreviewResponse {
        let id = match &self.id_salt {
            Some(salt) => ui.make_persistent_id(salt),
            None => ui.next_auto_id(),
        };
        let (outcome, last) = self.typeset(ui, id);
        let theme = Theme::of(ui);
        let (status, stale, shown) = match &outcome {
            _ if self.source.trim().is_empty() => (MathStatus::Empty, false, None),
            Outcome::Ready(math) => (MathStatus::Ready, false, math.clone()),
            Outcome::Pending => (MathStatus::Pending, last.is_some(), last),
            Outcome::Invalid { .. } => (MathStatus::Invalid, false, None),
        };
        let response = match (&outcome, &shown) {
            (Outcome::Invalid { message, too_long }, _) if status == MathStatus::Invalid => {
                self.invalid(ui, &theme, message, *too_long)
            }
            (_, Some(math)) => self.math(ui, &theme, id, math, stale),
            _ if status == MathStatus::Pending => ui.label(
                crate::common::rich_body(ui, strings::MATH_PENDING)
                    .italics()
                    .color(theme.muted()),
            ),
            _ => ui.allocate_response(vec2(0.0, 0.0), Sense::hover()),
        };
        MathPreviewResponse {
            response,
            status,
            stale,
            math: shown,
        }
    }

    /// Asks the renderer when the source or display changed, or while it is pending.
    fn typeset(&self, ui: &Ui, id: Id) -> (Outcome, Option<Arc<MathElement>>) {
        let state_id = id.with("typeset");
        // Kept while the preview is drawn, whatever its source.
        let mut kept: Kept = recall(ui.ctx(), state_id, 0).unwrap_or_default();
        let fresh = !kept
            .asked
            .as_ref()
            .is_some_and(|(source, display)| source == self.source && *display == self.display);
        if fresh || matches!(kept.outcome, Some(Outcome::Pending) | None) {
            let outcome = if self.source.trim().is_empty() {
                Outcome::Ready(None)
            } else if is_math_too_long(self.source, self.max_length) {
                Outcome::Invalid {
                    message: String::new(),
                    too_long: true,
                }
            } else {
                let answer = match self.renderer {
                    Some(renderer) => renderer(self.source, self.display),
                    None => typeset_latex(ui.ctx(), self.source, self.display),
                };
                match answer {
                    MathTypeset::Ready(markup) => match sanitize_math_markup(&markup) {
                        Some(math) => Outcome::Ready(Some(Arc::new(math))),
                        // No math to draw, or nested too deep to: the source shows instead.
                        None => Outcome::Invalid {
                            message: String::new(),
                            too_long: false,
                        },
                    },
                    MathTypeset::Invalid(message) => Outcome::Invalid {
                        message,
                        too_long: false,
                    },
                    MathTypeset::Pending => {
                        ui.ctx().request_repaint();
                        Outcome::Pending
                    }
                }
            };
            if let Outcome::Ready(Some(math)) = &outcome {
                kept.last = Some(math.clone());
            }
            kept.asked = Some((self.source.to_owned(), self.display));
            kept.outcome = Some(outcome);
            remember(ui.ctx(), state_id, 0, kept.clone());
        }
        (kept.outcome.unwrap_or(Outcome::Pending), kept.last)
    }

    /// The typeset math: in its line, or centered on its own; scrolling sideways when it is
    /// wider than its room.
    fn math(
        &self,
        ui: &mut Ui,
        theme: &Theme,
        id: Id,
        math: &Arc<MathElement>,
        stale: bool,
    ) -> Response {
        let tokens = theme.tokens;
        // `.ui-math-preview__math math { font-size: 1.1em }`.
        let size = tokens.font_size_md * 1.1;
        let bold = theme.font(size, Weight::Strong).family;
        let colors = MathColors {
            text: ui.visuals().text_color(),
            canvas: theme.canvas(),
            danger: tokens.danger.color(),
        };
        let laid = lay_out(ui, id.with("laid"), math, size, &bold, colors);
        let available = ui.available_width();
        let display = self.display == MathDisplay::Display;
        let room = if display {
            available
        } else {
            laid.width.min(available)
        };
        let (area, _) = ui.allocate_exact_size(vec2(room, laid.height()), Sense::hover());
        let scroll_id = id.with("scroll");
        let overflowing = laid.width > room + 0.5;
        // A leaning last letter ends past its advance, which the scrolled width counts in.
        let scrolled = laid.width + laid.overhang();
        // RC-MATH-PREVIEW-1.1: math wider than its box joins the tab order and scrolls sideways.
        let sense = if overflowing {
            Sense::FOCUSABLE | Sense::DRAG
        } else {
            Sense::hover()
        };
        let response = ui.interact(area, scroll_id, sense);
        let offset = if overflowing {
            scroll_sideways(ui, &response, scroll_id, scrolled - room)
        } else {
            0.0
        };
        response.describe(&|| WidgetInfo::labeled(Role::Math, true, self.source));
        let left = if display && !overflowing {
            area.left() + (room - laid.width) / 2.0
        } else {
            area.left() - offset
        };
        // Math that fits leans out of its box as it does in a browser; only math that scrolls is
        // cut at the box.
        let mut painter = if overflowing {
            ui.painter_at(area.expand2(vec2(0.0, 2.0)))
        } else {
            ui.painter().clone()
        };
        if stale {
            // `.ui-math-preview[data-stale] .ui-math-preview__math { opacity: 0.6 }`.
            painter.multiply_opacity(0.6);
        }
        laid.paint(&painter, pos2(left, area.top() + laid.ascent));
        if overflowing && focus_visible(&response) {
            paint_focus_inset(ui.painter(), area, egui::CornerRadius::ZERO, theme);
        }
        response
    }

    /// Why the source does not typeset: the fixed message, the renderer's reason and the
    /// source as written (RC-MATH-PREVIEW-1.2).
    fn invalid(&self, ui: &mut Ui, theme: &Theme, message: &str, too_long: bool) -> Response {
        let tokens = theme.tokens;
        let error = if too_long {
            strings::math_too_long(self.max_length)
        } else {
            strings::MATH_INVALID.to_owned()
        };
        let error = crate::common::rich(
            theme,
            error,
            theme.font(tokens.font_size_md, Weight::Strong),
        )
        .color(tokens.danger.color());
        let detail = (!too_long && !message.is_empty()).then(|| {
            crate::common::rich(
                theme,
                message,
                theme.font(tokens.font_size_sm, rusty_theme::Weight::Regular),
            )
            .color(theme.muted())
        });
        let source = crate::common::rich(theme, self.source, theme.mono(tokens.font_size_sm))
            .color(theme.muted());
        let layout = match self.display {
            MathDisplay::Inline => Layout::left_to_right(Align::Min).with_main_wrap(true),
            MathDisplay::Display => Layout::top_down(Align::Min),
        };
        let row = vec2(ui.available_width(), 0.0);
        ui.allocate_ui_with_layout(row, layout, |ui| {
            ui.spacing_mut().item_spacing = vec2(tokens.font_size_md * 0.5, 2.0);
            ui.label(error);
            if let Some(detail) = detail {
                ui.label(detail);
            }
            ui.add(egui::Label::new(source).wrap());
        })
        .response
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One pass that draws a preview of `source`, if any, and the math laid out in it.
    fn draw(ctx: &egui::Context, source: Option<&str>) -> Option<Arc<MathBox>> {
        let mut laid = None;
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            let Some(source) = source else { return };
            let shown = MathPreview::new(source).id_salt("m").show(ui);
            let theme = Theme::of(ui);
            let size = theme.tokens.font_size_md * 1.1;
            let colors = MathColors {
                text: ui.visuals().text_color(),
                canvas: theme.canvas(),
                danger: theme.tokens.danger.color(),
            };
            // Asking as the preview does answers what it kept.
            laid = shown.math.map(|math| {
                let id = ui.make_persistent_id(IdSalt::new("m")).with("laid");
                let bold = theme.font(size, Weight::Strong).family;
                lay_out(ui, id, &math, size, &bold, colors)
            });
        });
        output.textures_delta.clear();
        laid
    }

    // RC-MATH-PREVIEW-1.1: an idle frame draws the math laid out before; new source lays it
    // out again.
    #[test]
    fn keeps_the_layout_between_frames() {
        let ctx = egui::Context::default();
        let laid = |source: &str| draw(&ctx, Some(source)).expect("the preview draws math");
        let first = laid("x^2");
        let second = laid("x^2");
        assert!(Arc::ptr_eq(&first, &second));
        assert!(!Arc::ptr_eq(&second, &laid("y^2")));
    }

    // RC-MATH-PREVIEW-1.1: a leaning letter at the end is drawn whole, past its advance, whether
    // the math fits or is scrolled to its end.
    #[test]
    fn a_leaning_last_letter_is_whole() {
        let ctx = egui::Context::default();
        let laid = draw(&ctx, Some("\\alpha + \\beta")).expect("the preview draws math");
        assert!(laid.overhang() > 0.5, "{}", laid.overhang());
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            MathPreview::new("\\alpha + \\beta").show(ui);
        });
        output.textures_delta.clear();
        let letters: Vec<_> = output
            .shapes
            .iter()
            .filter(|clipped| matches!(clipped.shape, egui::Shape::Text(_)))
            .collect();
        assert_eq!(letters.len(), 3);
        for letter in letters {
            let drawn = letter.shape.visual_bounding_rect();
            assert!(
                letter.clip_rect.contains_rect(drawn),
                "{drawn:?} in {:?}",
                letter.clip_rect
            );
        }
    }

    // RC-MATH-PREVIEW-1.3: a preview that is no longer drawn keeps neither its math nor its
    // layout.
    #[test]
    fn frees_the_math_of_a_hidden_preview() {
        use crate::common::memory::held;
        let ctx = egui::Context::default();
        draw(&ctx, Some("x^2"));
        assert_eq!((held::<Kept>(&ctx), held::<KeptLayout>(&ctx)), (1, 1));
        for _ in 0..128 {
            draw(&ctx, None);
        }
        assert_eq!((held::<Kept>(&ctx), held::<KeptLayout>(&ctx)), (0, 0));
        assert!(draw(&ctx, Some("x^2")).is_some());
    }

    // RC-MATH-PREVIEW-3.1: source nested too deep to lay out shows as invalid; it never reaches
    // the layout, which recurses once a level.
    #[test]
    fn deeply_nested_source_is_invalid() {
        let source = format!("{}x{}", "{".repeat(4_999), "}".repeat(4_999));
        let ctx = egui::Context::default();
        let mut status = None;
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            status = Some(MathPreview::new(&source).show(ui).status);
        });
        output.textures_delta.clear();
        assert_eq!(status, Some(MathStatus::Invalid));
    }
}

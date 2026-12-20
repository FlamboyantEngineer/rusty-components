//! Math preview: LaTeX source typeset as MathML and drawn (`specs/MATH-PREVIEW.md`, after
//! ui-components' `MathPreview` and `MathField`).

mod field;
mod latex;
mod layout;
mod markup;

use std::{fmt, sync::Arc};

use egui::{
    Align, Color32, FontFamily, FontId, Galley, Id, IdSalt, Layout, Response, RichText, Sense, Ui,
    WidgetInfo, accesskit::Role, pos2, vec2,
};
use rusty_theme::{Theme, Weight};

pub use field::{MathField, MathFieldResponse};
pub use latex::render_latex_math;
pub use markup::{MathElement, MathNode, math_markup, sanitize_math_markup};

use crate::{
    common::{focus_visible, paint_focus_inset},
    sideways_scroll::scroll_sideways,
    strings,
};
use layout::layout_math;
pub(crate) use layout::{MathBox, MathColors};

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

/// Math laid out for a frame, kept while the math, its size, bold family, colors and the
/// display's scale stay the same and egui's fonts still hold the glyphs it points into.
#[derive(Clone)]
pub(crate) struct KeptLayout {
    math: Arc<MathElement>,
    /// The size and the display's scale, as bits.
    scale: [u32; 2],
    bold: FontFamily,
    colors: [Color32; 2],
    /// An empty text laid out with the math: egui hands back the same galley until it drops its
    /// laid-out text (when the font atlas fills or the fonts change), which the math's galleys
    /// would not survive either.
    probe: Arc<Galley>,
    laid: Arc<MathBox>,
}

impl KeptLayout {
    /// The math laid out at `size`, kept under `id` while nothing it depends on changes.
    pub(crate) fn of(
        ui: &Ui,
        id: Id,
        math: Arc<MathElement>,
        size: f32,
        bold: FontFamily,
        colors: MathColors,
    ) -> Arc<MathBox> {
        let scale = [size.to_bits(), ui.ctx().pixels_per_point().to_bits()];
        // An empty text: it rasterizes no glyph, so the probe leaves the font atlas as it is.
        let probe = ui
            .fonts_mut(|fonts| fonts.layout_no_wrap(String::new(), FontId::default(), colors.text));
        let kept: Option<Self> = ui.data(|data| data.get_temp(id));
        if let Some(kept) = kept
            && Arc::ptr_eq(&kept.math, &math)
            && kept.scale == scale
            && kept.bold == bold
            && kept.colors == [colors.text, colors.danger]
            && Arc::ptr_eq(&kept.probe, &probe)
        {
            return kept.laid;
        }
        let laid =
            Arc::new(ui.fonts_mut(|fonts| layout_math(fonts, &math, size, bold.clone(), colors)));
        ui.data_mut(|data| {
            data.insert_temp(
                id,
                Self {
                    math,
                    scale,
                    bold,
                    colors: [colors.text, colors.danger],
                    probe,
                    laid: Arc::clone(&laid),
                },
            );
        });
        laid
    }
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

    /// Inline (the default) or display math.
    pub fn display(mut self, display: MathDisplay) -> Self {
        self.display = display;
        self
    }

    /// Typesets with `renderer` instead of [`render_latex_math`].
    pub fn renderer(mut self, renderer: MathRenderer<'a>) -> Self {
        self.renderer = Some(renderer);
        self
    }

    /// The longest source typeset, in characters; 10000 by default.
    pub fn max_length(mut self, max_length: usize) -> Self {
        self.max_length = max_length;
        self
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
            Outcome::Pending => (MathStatus::Pending, last.is_some(), last.clone()),
            Outcome::Invalid { .. } => (MathStatus::Invalid, false, None),
        };
        let response = match (&outcome, &shown) {
            (Outcome::Invalid { message, too_long }, _) if status == MathStatus::Invalid => {
                self.invalid(ui, &theme, message, *too_long)
            }
            (_, Some(math)) => self.math(ui, &theme, id, Arc::clone(math), stale),
            _ if status == MathStatus::Pending => ui.label(
                RichText::new(strings::MATH_PENDING)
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
        let mut kept: Kept = ui.data(|data| data.get_temp(state_id)).unwrap_or_default();
        let fresh = !kept
            .asked
            .as_ref()
            .is_some_and(|(source, display)| source == self.source && *display == self.display);
        if fresh || matches!(kept.outcome, Some(Outcome::Pending) | None) {
            let outcome = if self.source.trim().is_empty() {
                Outcome::Ready(None)
            } else if self.source.chars().count() > self.max_length {
                Outcome::Invalid {
                    message: String::new(),
                    too_long: true,
                }
            } else {
                let answer = match self.renderer {
                    Some(renderer) => renderer(self.source, self.display),
                    None => render_latex_math(self.source, self.display),
                };
                match answer {
                    MathTypeset::Ready(markup) => {
                        Outcome::Ready(sanitize_math_markup(&markup).map(Arc::new))
                    }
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
            ui.data_mut(|data| data.insert_temp(state_id, kept.clone()));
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
        math: Arc<MathElement>,
        stale: bool,
    ) -> Response {
        let tokens = theme.tokens;
        // `.ui-math-preview__math math { font-size: 1.1em }`.
        let size = tokens.font_size_md * 1.1;
        let bold = theme.font(size, Weight::Strong).family;
        let colors = MathColors {
            text: ui.visuals().text_color(),
            danger: tokens.danger.color(),
        };
        let laid = KeptLayout::of(ui, id.with("laid"), math, size, bold, colors);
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
        // RC-MATH-PREVIEW-1.1: math wider than its box joins the tab order and scrolls sideways.
        let sense = if overflowing {
            Sense::FOCUSABLE | Sense::DRAG
        } else {
            Sense::hover()
        };
        let response = ui.interact(area, scroll_id, sense);
        let offset = if overflowing {
            scroll_sideways(ui, &response, scroll_id, laid.width - room)
        } else {
            0.0
        };
        response.widget_info(|| WidgetInfo::labeled(Role::Math, true, self.source));
        let left = if display && !overflowing {
            area.left() + (room - laid.width) / 2.0
        } else {
            area.left() - offset
        };
        let mut painter = ui.painter_at(area.expand2(vec2(0.0, 2.0)));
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
        let error = RichText::new(error)
            .color(tokens.danger.color())
            .font(theme.font(tokens.font_size_md, Weight::Strong));
        let detail = (!too_long && !message.is_empty()).then(|| {
            RichText::new(message)
                .size(tokens.font_size_sm)
                .color(theme.muted())
        });
        let source = RichText::new(self.source)
            .font(theme.mono(tokens.font_size_sm))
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

    // RC-MATH-PREVIEW-1.1: an idle frame draws the math laid out before; new source lays it
    // out again.
    #[test]
    fn keeps_the_layout_between_frames() {
        let ctx = egui::Context::default();
        let laid = |source: &str| {
            let mut kept = None;
            let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
                let _ = MathPreview::new(source).id_salt("m").show(ui);
                let id = ui.make_persistent_id(IdSalt::new("m")).with("laid");
                kept = ui
                    .data(|data| data.get_temp::<KeptLayout>(id))
                    .map(|kept| kept.laid);
            });
            output.textures_delta.clear();
            kept.expect("the preview keeps its layout")
        };
        let first = laid("x^2");
        let second = laid("x^2");
        assert!(Arc::ptr_eq(&first, &second));
        assert!(!Arc::ptr_eq(&second, &laid("y^2")));
    }
}

//! The browser's color emoji fonts, drawn on a canvas as ui-components' support probe does.

use wasm_bindgen::JsCast;
use web_sys::{ContextAttributes2d, OffscreenCanvas, OffscreenCanvasRenderingContext2d};

use super::{BOX, Bitmap};

/// What [`SystemFont::family`] names: the browser picks the font from [`FAMILIES`].
const NAME: &str = "the browser's color emoji font";

/// The font stack the browser draws emoji in: the platforms' color emoji fonts first.
const FAMILIES: &str =
    "'Apple Color Emoji', 'Segoe UI Emoji', 'Noto Color Emoji', 'Twemoji Mozilla', sans-serif";

/// The size ui-components' probe measures at.
const PROBE_PX: f64 = 16.0;

/// A 2D canvas that draws the browser's color emoji.
pub struct SystemFont {
    canvas: OffscreenCanvas,
    context: OffscreenCanvasRenderingContext2d,
    /// The width of 😀 at [`PROBE_PX`].
    emoji_width: f64,
    /// The font stack it draws in.
    family: &'static str,
}

impl SystemFont {
    /// A canvas, when the browser lets one be drawn and read back and draws 😀 in color.
    pub fn find() -> Option<Self> {
        let canvas = OffscreenCanvas::new(64, 64).ok()?;
        let options = ContextAttributes2d::new();
        // Every probe reads the canvas back.
        options.set_will_read_frequently(true);
        let context = canvas
            .get_context_with_context_options("2d", &options)
            .ok()??
            .dyn_into::<OffscreenCanvasRenderingContext2d>()
            .ok()?;
        context.set_text_baseline("middle");
        context.set_text_align("center");
        let mut found = Self {
            canvas,
            context,
            emoji_width: 0.0,
            family: NAME,
        };
        found.size(PROBE_PX);
        found.emoji_width = found.context.measure_text("\u{1F600}").ok()?.width();
        found.draws("\u{1F600}").then_some(found)
    }

    /// A name for the font the browser chose.
    pub fn family(&self) -> &str {
        self.family
    }

    fn size(&mut self, px: f64) {
        // Whole pixels: the canvas holds the 1.25 em box around the glyph.
        let side = (px * f64::from(BOX)).ceil() as u32;
        if self.canvas.width() != side {
            self.canvas.set_width(side);
            self.canvas.set_height(side);
            // Resizing a canvas resets its drawing state.
            self.context.set_text_baseline("middle");
            self.context.set_text_align("center");
        }
        self.context.set_font(&format!("{px}px {FAMILIES}"));
    }

    fn paint(&self, text: &str, fill: &str) -> Option<Vec<u8>> {
        let side = f64::from(self.canvas.width());
        self.context.clear_rect(0.0, 0.0, side, side);
        self.context.set_fill_style_str(fill);
        self.context.fill_text(text, side / 2.0, side / 2.0).ok()?;
        Some(
            self.context
                .get_image_data(0.0, 0.0, side, side)
                .ok()?
                .data()
                .0,
        )
    }

    /// Whether `text` draws as one color emoji: something is drawn, the fill color does not change
    /// it (a missing glyph or plain letters take the fill color), and it is no wider than one emoji
    /// and a half (an unknown sequence draws as its parts side by side).
    pub fn draws(&mut self, text: &str) -> bool {
        self.size(PROBE_PX);
        let (Some(red), Some(blue)) = (self.paint(text, "#ff0000"), self.paint(text, "#0000ff"))
        else {
            return false;
        };
        red.iter().any(|&value| value > 0)
            && red == blue
            && self
                .context
                .measure_text(text)
                .is_ok_and(|metrics| metrics.width() <= self.emoji_width * 1.5)
    }

    /// `text` drawn at `px` pixels per em, centred in a square 1.25 em across.
    pub fn draw(&mut self, text: &str, px: f32) -> Option<Bitmap> {
        self.size(f64::from(px));
        let rgba = self.paint(text, "#000000")?;
        let side = self.canvas.width() as usize;
        Some(Bitmap {
            width: side,
            height: side,
            rgba,
        })
    }
}

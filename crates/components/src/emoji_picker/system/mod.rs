//! Emoji drawn by the system's color emoji font, as ui-components draws them in the browser
//! (RC-EMOJI-PICKER-5.1): natively the first installed color emoji font, drawn with swash; on the
//! web the browser's own emoji fonts, drawn on a canvas.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;

use egui::ColorImage;

#[cfg(not(target_arch = "wasm32"))]
mod native;
#[cfg(not(target_arch = "wasm32"))]
use native::SystemFont;
#[cfg(target_arch = "wasm32")]
mod web;
#[cfg(target_arch = "wasm32")]
use web::SystemFont;

/// A system image is this many ems square: an emoji glyph is often wider than its em (Noto Color
/// Emoji advances 1.245 em).
pub(super) const BOX: f32 = 1.25;

/// The pixels per em the images are drawn at: sharp in a grid cell and in the larger preview.
const DRAW_PX: f32 = 64.0;

/// An RGBA image, unmultiplied.
pub(super) struct Bitmap {
    pub width: usize,
    pub height: usize,
    pub rgba: Vec<u8>,
}

impl Bitmap {
    /// A transparent square `side` pixels across.
    #[cfg_attr(
        target_arch = "wasm32",
        expect(
            dead_code,
            reason = "the browser draws glyphs whole; only the native rasterizer builds bitmaps"
        )
    )]
    pub fn empty(side: usize) -> Self {
        Self {
            width: side,
            height: side,
            rgba: vec![0; side * side * 4],
        }
    }

    /// Copies the RGBA rows of `source`, `width` pixels wide, with its top left corner at `x`,
    /// `y`, leaving out what falls outside.
    #[cfg_attr(
        target_arch = "wasm32",
        expect(
            dead_code,
            reason = "the browser draws glyphs whole; only the native rasterizer builds bitmaps"
        )
    )]
    pub fn blit(&mut self, source: &[u8], width: usize, x: i32, y: i32) {
        for (at, pixel) in source.as_chunks::<4>().0.iter().enumerate() {
            let (Ok(column), Ok(row)) = (i32::try_from(at % width), i32::try_from(at / width))
            else {
                continue;
            };
            let (Ok(to_x), Ok(to_y)) = (usize::try_from(x + column), usize::try_from(y + row))
            else {
                continue;
            };
            if to_x < self.width && to_y < self.height {
                let to = (to_y * self.width + to_x) * 4;
                if let Some(target) = self.rgba.get_mut(to..to + 4) {
                    target.copy_from_slice(pixel);
                }
            }
        }
    }

    fn is_blank(&self) -> bool {
        self.rgba
            .as_chunks::<4>()
            .0
            .iter()
            .all(|pixel| pixel[3] == 0)
    }
}

/// The system font, found on first use, and what it has drawn.
struct State {
    font: Option<SystemFont>,
    draws: HashMap<String, bool>,
    images: HashMap<String, Option<Arc<ColorImage>>>,
}

thread_local! {
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
}

fn with_state<T>(f: impl FnOnce(&mut State) -> T) -> T {
    STATE.with_borrow_mut(|state| {
        f(state.get_or_insert_with(|| State {
            font: SystemFont::find(),
            draws: HashMap::new(),
            images: HashMap::new(),
        }))
    })
}

/// The system's color emoji font family, or `None` when there is none.
pub(super) fn family() -> Option<String> {
    with_state(|state| state.font.as_ref().map(|font| font.family().to_owned()))
}

/// Whether the system font draws `text` (without variation selectors) as one color emoji.
pub(super) fn draws(text: &str) -> bool {
    with_state(|state| {
        let State { font, draws, .. } = state;
        let Some(font) = font else {
            return false;
        };
        *draws
            .entry(text.to_owned())
            .or_insert_with(|| font.draws(text))
    })
}

/// `text` drawn by the system font, [`BOX`] ems square, or `None` when it does not draw it.
pub(super) fn image(text: &str) -> Option<Arc<ColorImage>> {
    with_state(|state| {
        let State { font, images, .. } = state;
        let font = font.as_mut()?;
        images
            .entry(text.to_owned())
            .or_insert_with(|| {
                let bitmap = font
                    .draw(text, DRAW_PX)
                    .filter(|bitmap| !bitmap.is_blank())?;
                Some(Arc::new(ColorImage::from_rgba_unmultiplied(
                    [bitmap.width, bitmap.height],
                    &bitmap.rgba,
                )))
            })
            .clone()
    })
}

/// `text` drawn by the system font at `px` pixels per em, [`BOX`] ems square, or `None` when it
/// does not draw it. Not kept: egui keeps the glyphs its text rasterizer asks for.
pub(super) fn draw(text: &str, px: f32) -> Option<Bitmap> {
    with_state(|state| {
        state
            .font
            .as_mut()?
            .draw(text, px)
            .filter(|bitmap| !bitmap.is_blank())
    })
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;

    // RC-EMOJI-PICKER-5.1: the system font draws an emoji in color, centred in its box, and
    // declines letters and sequences it would draw as several glyphs. CI installs Noto Color
    // Emoji; elsewhere install a color emoji font to run this test.
    #[test]
    fn draws_emoji_in_color_and_declines_the_rest() {
        let face = image("\u{1F600}").expect("a color emoji font draws the grinning face");
        let side = (DRAW_PX * BOX).ceil() as usize;
        assert_eq!(face.resolution(), [side, side]);
        let inked: Vec<usize> = (0..side * side)
            .filter(|&at| face.pixels()[at].a() > 0)
            .collect();
        assert!(inked.len() > side * side / 4, "the face fills its box");
        let colored = inked.iter().any(|&at| {
            let [r, g, b, _] = face.pixels()[at].to_array();
            r.abs_diff(g) > 64 || g.abs_diff(b) > 64
        });
        assert!(colored, "the face is drawn in color, not gray");
        let (mut left, mut right) = (side, 0);
        for at in &inked {
            left = left.min(at % side);
            right = right.max(at % side);
        }
        assert!(
            left.abs_diff(side - 1 - right) <= side / 16,
            "the face is centred"
        );
        assert!(
            draws("\u{1F468}\u{200D}\u{1F393}"),
            "a joined sequence draws as one glyph"
        );
        assert!(!draws("A"));
        assert!(!draws("z"));
        assert!(!draws("\u{1F600}\u{200D}\u{1F600}"));
        assert!(image("A").is_none());
    }
}

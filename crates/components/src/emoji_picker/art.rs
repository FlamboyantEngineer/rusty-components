//! How the picker draws a standard emoji (RC-EMOJI-PICKER-5.1): in the system's color emoji font
//! (`system-emoji`), else as a bundled color Twemoji image (`color-emoji`), else as the font's
//! monochrome glyph.

use egui::{Align2, Color32, FontId, Rect, Ui, vec2};

#[cfg(feature = "system-emoji")]
use super::system;

/// How an emoji picker draws the standard emoji.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EmojiArt {
    /// The system's color emoji font, as ui-components draws them: Apple Color Emoji, Segoe UI
    /// Emoji, Noto Color Emoji or another installed one natively, the browser's emoji fonts on
    /// the web. An emoji the font lacks falls back to [`EmojiArt::Twemoji`]. Needs the
    /// `system-emoji` feature; without it, or without such a font, it is `Twemoji`.
    System,
    /// The bundled Twemoji images. Needs the `color-emoji` feature; without it, it is `Font`.
    Twemoji,
    /// The picker font's monochrome glyphs, offering only the emoji and skin tones it draws.
    Font,
}

impl Default for EmojiArt {
    /// `System` when the `system-emoji` feature is on, else `Twemoji` when `color-emoji` is,
    /// else `Font`.
    fn default() -> Self {
        if cfg!(feature = "system-emoji") {
            Self::System
        } else if COLOR_IMAGES {
            Self::Twemoji
        } else {
            Self::Font
        }
    }
}

impl EmojiArt {
    /// What this build and platform can draw: `System` without the feature or a system font
    /// falls back to `Twemoji`, and `Twemoji` without its feature to `Font`.
    #[must_use]
    pub fn available(self) -> Self {
        match self {
            Self::System if has_system_font() => Self::System,
            Self::System | Self::Twemoji if COLOR_IMAGES => Self::Twemoji,
            Self::System | Self::Twemoji | Self::Font => Self::Font,
        }
    }

    /// Whether it draws in color images rather than the font.
    pub(super) fn is_color(self) -> bool {
        self != Self::Font
    }
}

/// Whether there is a system color emoji font to draw with.
fn has_system_font() -> bool {
    #[cfg(feature = "system-emoji")]
    {
        system::family().is_some()
    }
    #[cfg(not(feature = "system-emoji"))]
    {
        false
    }
}

/// The system's color emoji font family (`Noto Color Emoji`), or "the browser's color emoji
/// font" on the web; `None` without one or without the `system-emoji` feature.
pub fn system_emoji_font() -> Option<String> {
    #[cfg(feature = "system-emoji")]
    {
        system::family()
    }
    #[cfg(not(feature = "system-emoji"))]
    {
        None
    }
}

/// Whether the system font draws `glyph` as one color emoji.
fn system_draws(glyph: &str) -> bool {
    #[cfg(feature = "system-emoji")]
    {
        system::draws(&drawn_text(glyph))
    }
    #[cfg(not(feature = "system-emoji"))]
    {
        let _ = glyph;
        false
    }
}

/// Whether `art` (as [`EmojiArt::available`] gives it) draws `glyph` as a color image.
pub(super) fn draws_image(glyph: &str, art: EmojiArt) -> bool {
    match art {
        // The bundled image answers without shaping the glyph in the system font.
        EmojiArt::System => has_image(glyph) || system_draws(glyph),
        EmojiArt::Twemoji => has_image(glyph),
        EmojiArt::Font => false,
    }
}

/// The text a font draws for a glyph: without variation selectors, which have no glyph.
pub(super) fn drawn_text(unicode: &str) -> String {
    unicode.chars().filter(|&c| c != '\u{FE0F}').collect()
}

/// The text that draws `unicode` in the font's monochrome glyph: without variation selectors
/// and asking for text presentation (U+FE0E), so [`install_color_emoji`]'s color glyphs leave it
/// to the font.
pub(super) fn font_text(unicode: &str) -> String {
    let mut text = drawn_text(unicode);
    text.push('\u{FE0E}');
    text
}

/// Whether the bundled color images are in this build.
pub(super) const COLOR_IMAGES: bool = cfg!(feature = "color-emoji");

#[cfg(any(feature = "color-emoji", feature = "system-emoji"))]
mod images {
    use std::sync::{Arc, Mutex, PoisonError};

    use egui::load::{ImageLoadResult, ImageLoader, ImagePoll, LoadError, SizeHint};
    use egui::{ColorImage, Context};
    #[cfg(feature = "color-emoji")]
    use twemoji_assets::png::PngTwemojiAsset;

    use crate::common::memory;

    /// The URI scheme of the bundled images.
    pub const SCHEME: &str = "rusty-emoji://";

    /// The URI scheme of the system font's images (`rusty-emoji://system/😀`).
    pub const SYSTEM_SCHEME: &str = "rusty-emoji://system/";

    /// The bundled Twemoji image of a glyph, matched as is or without variation selectors.
    #[cfg(feature = "color-emoji")]
    pub fn asset(glyph: &str) -> Option<&'static [u8]> {
        PngTwemojiAsset::from_emoji(glyph)
            .or_else(|| PngTwemojiAsset::from_emoji(&super::drawn_text(glyph)))
            .map(|asset| asset.data.0)
    }

    #[cfg(not(feature = "color-emoji"))]
    pub fn asset(_glyph: &str) -> Option<&'static [u8]> {
        None
    }

    /// The system font's image of `text`.
    #[cfg(feature = "system-emoji")]
    fn system_image(text: &str) -> Option<Arc<ColorImage>> {
        super::super::system::image(text)
    }

    #[cfg(not(feature = "system-emoji"))]
    fn system_image(_text: &str) -> Option<Arc<ColorImage>> {
        None
    }

    /// Decodes a bundled PNG.
    #[cfg(feature = "color-emoji")]
    fn decode(bytes: &[u8]) -> Result<ColorImage, LoadError> {
        let rgba = image::load_from_memory_with_format(bytes, image::ImageFormat::Png)
            .map_err(|error| LoadError::Loading(error.to_string()))?
            .to_rgba8();
        let size = [rgba.width() as usize, rgba.height() as usize];
        Ok(ColorImage::from_rgba_unmultiplied(size, rgba.as_raw()))
    }

    #[cfg(not(feature = "color-emoji"))]
    fn decode(_bytes: &[u8]) -> Result<ColorImage, LoadError> {
        Err(LoadError::NotSupported)
    }

    /// How many images one pass makes at most: about 6 ms of work.
    const MADE_IN_A_PASS: usize = 8;

    /// Makes the images on demand, a few each pass; egui keeps the texture it makes of each.
    #[derive(Default)]
    struct EmojiImages {
        /// The pass that made the last image, and how many it made.
        made: Mutex<(u64, usize)>,
    }

    impl EmojiImages {
        /// Whether this pass may make another image, which then counts.
        fn takes_turn(&self, ctx: &Context) -> bool {
            let pass = ctx.cumulative_pass_nr();
            let mut made = self.made.lock().unwrap_or_else(PoisonError::into_inner);
            if made.0 != pass {
                *made = (pass, 0);
            }
            made.1 += 1;
            made.1 <= MADE_IN_A_PASS
        }
    }

    impl ImageLoader for EmojiImages {
        fn id(&self) -> &'static str {
            "rusty-components-emoji"
        }

        fn load(&self, ctx: &Context, uri: &str, _size_hint: SizeHint) -> ImageLoadResult {
            if !uri.starts_with(SCHEME) {
                return Err(LoadError::NotSupported);
            }
            if !self.takes_turn(ctx) {
                // The next pass makes the next ones (RC-EMOJI-PICKER-1.6).
                ctx.request_repaint();
                return Ok(ImagePoll::Pending { size: None });
            }
            if let Some(text) = uri.strip_prefix(SYSTEM_SCHEME) {
                return system_image(text)
                    .map(|image| ImagePoll::Ready { image })
                    .ok_or_else(|| LoadError::Loading(format!("the system font lacks {text}")));
            }
            let Some(glyph) = uri.strip_prefix(SCHEME) else {
                return Err(LoadError::NotSupported);
            };
            let bytes = asset(glyph)
                .ok_or_else(|| LoadError::Loading(format!("no bundled image for {glyph}")))?;
            let image = Arc::new(decode(bytes)?);
            Ok(ImagePoll::Ready { image })
        }

        fn forget(&self, _uri: &str) {}

        fn forget_all(&self) {}

        fn byte_size(&self) -> usize {
            0
        }
    }

    /// Adds the loader to `ctx` once.
    pub fn install(ctx: &Context) {
        let id = egui::Id::unique("rusty-components-emoji-images");
        if memory::load::<bool>(ctx, id).is_none() {
            ctx.add_image_loader(Arc::new(EmojiImages::default()));
            memory::store(ctx, id, true);
        }
    }

    #[cfg(all(test, feature = "color-emoji"))]
    mod tests {
        use super::*;

        // RC-EMOJI-PICKER-1.6: a pass makes a few new images and leaves the others to the next
        // ones, which it asks for.
        #[test]
        fn new_images_come_a_few_each_pass() {
            let ctx = Context::default();
            install(&ctx);
            let glyphs = ["😀", "😃", "😄", "😁", "😆", "😅", "🤣", "😂", "🙂", "🙃"];
            let mut left: Vec<String> = (glyphs.iter().chain(["☕", "👋"].iter()))
                .map(|glyph| format!("{SCHEME}{glyph}"))
                .collect();
            let mut ready = Vec::new();
            for _ in 0..3 {
                let before = left.len();
                let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
                    left.retain(|uri| {
                        let poll = ui.ctx().try_load_image(uri, SizeHint::default());
                        assert!(poll.is_ok(), "{uri} fails");
                        matches!(poll, Ok(ImagePoll::Pending { .. }))
                    });
                });
                output.textures_delta.clear();
                ready.push(before - left.len());
            }
            assert_eq!(ready, [8, 4, 0]);
        }
    }
}

/// Whether a color image of `glyph` is bundled.
pub(super) fn has_image(glyph: &str) -> bool {
    #[cfg(feature = "color-emoji")]
    {
        images::asset(glyph).is_some()
    }
    #[cfg(not(feature = "color-emoji"))]
    {
        let _ = glyph;
        false
    }
}

/// Makes the color images loadable in `ui`'s context.
pub(super) fn install(ui: &Ui) {
    install_emoji_images(ui.ctx());
}

/// The image URI of a glyph's bundled color image (`rusty-emoji://😀`), if there is one. The
/// emoji picker installs the loader that reads it; [`install_emoji_images`] installs it for any
/// other widget.
pub fn emoji_image_uri(glyph: &str) -> Option<String> {
    #[cfg(feature = "color-emoji")]
    {
        images::asset(glyph).map(|_| format!("{}{glyph}", images::SCHEME))
    }
    #[cfg(not(feature = "color-emoji"))]
    {
        let _ = glyph;
        None
    }
}

/// Lets egui load [`emoji_image_uri`]s in `ctx`; does nothing without the `color-emoji` and
/// `system-emoji` features.
pub fn install_emoji_images(ctx: &egui::Context) {
    #[cfg(any(feature = "color-emoji", feature = "system-emoji"))]
    images::install(ctx);
    #[cfg(not(any(feature = "color-emoji", feature = "system-emoji")))]
    let _ = ctx;
}

/// Draws the image at `uri`, `side` across; one that waits for its turn draws nothing yet.
fn paint_image(ui: &Ui, uri: String, center: egui::Pos2, side: f32) {
    egui::Image::new(uri)
        .show_loading_spinner(false)
        .paint_at(ui, Rect::from_center_size(center, vec2(side, side)));
}

/// Draws `glyph` centred at `center`, one em of `font` across, in `art` (as
/// [`EmojiArt::available`] gives it): the system font's image, else the bundled image, else the
/// font's glyph in `ink`.
pub(super) fn paint_glyph(
    ui: &Ui,
    center: egui::Pos2,
    glyph: &str,
    font: &FontId,
    ink: Color32,
    art: EmojiArt,
) {
    #[cfg(feature = "system-emoji")]
    if art == EmojiArt::System && system_draws(glyph) {
        // The system image holds the em box with room around it (`system::BOX`).
        let side = font.size * system::BOX;
        let uri = format!("{}{}", images::SYSTEM_SCHEME, drawn_text(glyph));
        paint_image(ui, uri, center, side);
        return;
    }
    if art.is_color()
        && let Some(uri) = emoji_image_uri(glyph)
    {
        paint_image(ui, uri, center, font.size);
        return;
    }
    ui.painter().text(
        center,
        Align2::CENTER_CENTER,
        font_text(glyph),
        font.clone(),
        ink,
    );
}

/// Draws every emoji in text in color, as ui-components' text does in the browser: in the
/// system's color emoji font when it draws the emoji, else as the bundled Twemoji image, in place
/// of the font's monochrome glyph (RC-EMOJI-PICKER-5.5). Labels, text boxes, Markdown and reaction
/// chips all draw through egui's text, so one call covers them. Installing twice does nothing;
/// the widgets that show emoji install it themselves. Without the `system-emoji` and
/// `color-emoji` features it does nothing.
pub fn install_color_emoji(ctx: &egui::Context) {
    #[cfg(any(feature = "color-emoji", feature = "system-emoji"))]
    ctx.add_glyph_rasterizer(
        egui::epaint::text::GlyphRasterizer::new(COLOR_EMOJI_KEY, rasterize_emoji)
            .with_priority(egui::epaint::text::FontPriority::Highest),
    );
    #[cfg(not(any(feature = "color-emoji", feature = "system-emoji")))]
    let _ = ctx;
}

/// Identifies the color emoji rasterizer among egui's.
#[cfg(any(feature = "color-emoji", feature = "system-emoji"))]
const COLOR_EMOJI_KEY: &str = "rusty_components::color_emoji";

/// How far above the baseline an emoji's middle sits, in ems: the middle of the text's em box,
/// where a browser centres a color emoji beside text.
#[cfg(any(feature = "color-emoji", feature = "system-emoji"))]
const MIDDLE_ABOVE_BASELINE: f32 = 0.34;

/// One emoji cluster in color at the requested size, [`BOX`](system) ems wide; `None` for text
/// and for emoji neither the system font nor the bundled images draw.
#[cfg(any(feature = "color-emoji", feature = "system-emoji"))]
fn rasterize_emoji(
    request: &egui::epaint::text::GlyphRasterizerRequest<'_>,
) -> Option<egui::epaint::text::RasterizedGlyph> {
    let cluster = request.cluster;
    let px = request.font_size_px;
    if !egui::epaint::text::has_emoji_presentation(cluster) || !px.is_finite() || px < 1.0 {
        return None;
    }
    let side = (px * 1.25).ceil();
    let image = system_bitmap(cluster, px).or_else(|| twemoji_bitmap(cluster, px, side))?;
    Some(egui::epaint::text::RasterizedGlyph {
        bitmap: egui::epaint::text::GlyphBitmap {
            image,
            offset_px: vec2(0.0, -(MIDDLE_ABOVE_BASELINE * px + side / 2.0).round()),
            is_color: true,
        },
        advance_px: side,
    })
}

/// The system font's drawing of `cluster` at `px`.
#[cfg(any(feature = "color-emoji", feature = "system-emoji"))]
fn system_bitmap(cluster: &str, px: f32) -> Option<egui::ColorImage> {
    #[cfg(feature = "system-emoji")]
    {
        let bitmap = system::draw(&drawn_text(cluster), px)?;
        Some(egui::ColorImage::from_rgba_unmultiplied(
            [bitmap.width, bitmap.height],
            &bitmap.rgba,
        ))
    }
    #[cfg(not(feature = "system-emoji"))]
    {
        let _ = (cluster, px);
        None
    }
}

/// The bundled image of `cluster`, one em across in the middle of a square `side` pixels across.
#[cfg(any(feature = "color-emoji", feature = "system-emoji"))]
fn twemoji_bitmap(cluster: &str, px: f32, side: f32) -> Option<egui::ColorImage> {
    #[cfg(feature = "color-emoji")]
    {
        let source =
            image::load_from_memory_with_format(images::asset(cluster)?, image::ImageFormat::Png)
                .ok()?
                .to_rgba8();
        let em = px.round().max(1.0) as u32;
        let scaled =
            image::imageops::resize(&source, em, em, image::imageops::FilterType::Triangle);
        let side = side as u32;
        let mut square = image::RgbaImage::new(side, side);
        let at = i64::from((side - em.min(side)) / 2);
        image::imageops::overlay(&mut square, &scaled, at, at);
        Some(egui::ColorImage::from_rgba_unmultiplied(
            [side as usize, side as usize],
            square.as_raw(),
        ))
    }
    #[cfg(not(feature = "color-emoji"))]
    {
        let _ = (cluster, px, side);
        None
    }
}

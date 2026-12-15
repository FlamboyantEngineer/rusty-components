//! How the picker draws a standard emoji: a color Twemoji image when the `color-emoji` feature
//! bundles them, else the font's monochrome glyph (RC-EMOJI-PICKER-5.1).

use egui::{Align2, Color32, FontId, Rect, Ui, vec2};

/// The text a font draws for a glyph: without variation selectors, which have no glyph.
pub(super) fn drawn_text(unicode: &str) -> String {
    unicode.chars().filter(|&c| c != '\u{FE0F}').collect()
}

/// Whether the bundled color images are in this build.
pub(super) const COLOR_IMAGES: bool = cfg!(feature = "color-emoji");

#[cfg(feature = "color-emoji")]
mod images {
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex};

    use egui::load::{ImageLoadResult, ImageLoader, ImagePoll, LoadError, SizeHint};
    use egui::{ColorImage, Context};
    use twemoji_assets::png::PngTwemojiAsset;

    /// The URI scheme of the bundled images.
    pub const SCHEME: &str = "rusty-emoji://";

    /// The bundled Twemoji image of a glyph, matched as is or without variation selectors.
    pub fn asset(glyph: &str) -> Option<&'static PngTwemojiAsset> {
        PngTwemojiAsset::from_emoji(glyph)
            .or_else(|| PngTwemojiAsset::from_emoji(&super::drawn_text(glyph)))
    }

    /// Decodes the bundled images on demand, keeping each once decoded.
    #[derive(Default)]
    struct EmojiImages {
        decoded: Mutex<HashMap<String, Arc<ColorImage>>>,
    }

    impl ImageLoader for EmojiImages {
        fn id(&self) -> &'static str {
            "rusty-components-emoji"
        }

        fn load(&self, _ctx: &Context, uri: &str, _size_hint: SizeHint) -> ImageLoadResult {
            let Some(glyph) = uri.strip_prefix(SCHEME) else {
                return Err(LoadError::NotSupported);
            };
            let mut decoded = self
                .decoded
                .lock()
                .map_err(|_| LoadError::Loading("emoji images lock".to_owned()))?;
            if let Some(image) = decoded.get(glyph) {
                return Ok(ImagePoll::Ready {
                    image: image.clone(),
                });
            }
            let bytes = asset(glyph)
                .ok_or_else(|| LoadError::Loading(format!("no bundled image for {glyph}")))?;
            let rgba = image::load_from_memory_with_format(bytes, image::ImageFormat::Png)
                .map_err(|error| LoadError::Loading(error.to_string()))?
                .to_rgba8();
            let size = [rgba.width() as usize, rgba.height() as usize];
            let image = Arc::new(ColorImage::from_rgba_unmultiplied(size, rgba.as_raw()));
            decoded.insert(glyph.to_owned(), image.clone());
            Ok(ImagePoll::Ready { image })
        }

        fn forget(&self, uri: &str) {
            if let (Some(glyph), Ok(mut decoded)) = (uri.strip_prefix(SCHEME), self.decoded.lock())
            {
                decoded.remove(glyph);
            }
        }

        fn forget_all(&self) {
            if let Ok(mut decoded) = self.decoded.lock() {
                decoded.clear();
            }
        }

        fn byte_size(&self) -> usize {
            self.decoded.lock().map_or(0, |decoded| {
                decoded.values().map(|image| image.pixels().len() * 4).sum()
            })
        }
    }

    /// Adds the loader to `ctx` once.
    pub fn install(ctx: &Context) {
        let id = egui::Id::unique("rusty-components-emoji-images");
        if ctx.data(|data| data.get_temp::<bool>(id)).is_none() {
            ctx.add_image_loader(Arc::new(EmojiImages::default()));
            ctx.data_mut(|data| data.insert_temp(id, true));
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

/// Makes the bundled images loadable in `ui`'s context.
pub(super) fn install(ui: &Ui) {
    #[cfg(feature = "color-emoji")]
    images::install(ui.ctx());
    #[cfg(not(feature = "color-emoji"))]
    let _ = ui;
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

/// Lets egui load [`emoji_image_uri`]s in `ctx`; does nothing without the `color-emoji`
/// feature.
pub fn install_emoji_images(ctx: &egui::Context) {
    #[cfg(feature = "color-emoji")]
    images::install(ctx);
    #[cfg(not(feature = "color-emoji"))]
    let _ = ctx;
}

/// Draws `glyph` centred at `center`, one em of `font` square: its color image when `color`
/// and one is bundled, else the font's glyph in `ink`.
pub(super) fn paint_glyph(
    ui: &Ui,
    center: egui::Pos2,
    glyph: &str,
    font: &FontId,
    ink: Color32,
    color: bool,
) {
    if color && let Some(uri) = emoji_image_uri(glyph) {
        let side = font.size;
        egui::Image::new(uri).paint_at(ui, Rect::from_center_size(center, vec2(side, side)));
        return;
    }
    ui.painter().text(
        center,
        Align2::CENTER_CENTER,
        drawn_text(glyph),
        font.clone(),
        ink,
    );
}

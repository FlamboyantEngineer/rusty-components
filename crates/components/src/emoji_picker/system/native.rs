//! The system's color emoji font, found with fontdb and drawn with swash.

use std::sync::Arc;

use swash::scale::image::Content;
use swash::scale::{Render, ScaleContext, Source, StrikeWith};
use swash::shape::ShapeContext;
use swash::{CacheKey, FontRef};

use super::{BOX, Bitmap};

/// The color emoji fonts each platform ships, in the order a browser's emoji font stack tries them.
const FAMILIES: [&str; 6] = [
    "Apple Color Emoji",
    "Segoe UI Emoji",
    "Noto Color Emoji",
    "Twemoji Mozilla",
    "EmojiOne Color",
    "JoyPixels",
];

/// A color emoji font and what drawing with it needs.
pub struct SystemFont {
    data: Arc<Vec<u8>>,
    offset: u32,
    key: CacheKey,
    family: String,
    shaper: ShapeContext,
    scaler: ScaleContext,
}

impl SystemFont {
    /// The first installed font of [`FAMILIES`], read into memory.
    pub fn find() -> Option<Self> {
        let mut database = fontdb::Database::new();
        database.load_system_fonts();
        FAMILIES.iter().find_map(|&family| {
            let id = database.query(&fontdb::Query {
                families: &[fontdb::Family::Name(family)],
                ..fontdb::Query::default()
            })?;
            let (data, index) =
                database.with_face_data(id, |data, index| (data.to_vec(), index))?;
            Self::from_data(data, index, family)
        })
    }

    /// The face `index` of font file `data`, when it draws emoji in color.
    pub fn from_data(data: Vec<u8>, index: u32, family: &str) -> Option<Self> {
        let font = FontRef::from_index(&data, index as usize)?;
        let (offset, key) = (font.offset, font.key);
        let mut found = Self {
            data: Arc::new(data),
            offset,
            key,
            family: family.to_owned(),
            shaper: ShapeContext::new(),
            scaler: ScaleContext::new(),
        };
        found.draw("\u{1F600}", 32.0).map(|_| found)
    }

    /// The font's family name.
    pub fn family(&self) -> &str {
        &self.family
    }

    /// The one glyph the font draws `text` as, or `None` when it draws none or several (an
    /// unknown sequence shapes to its parts).
    pub fn glyph(&mut self, text: &str) -> Option<u16> {
        let font = FontRef {
            data: &self.data,
            offset: self.offset,
            key: self.key,
        };
        let mut shaper = self.shaper.builder(font).size(32.0).build();
        shaper.add_str(text);
        let mut glyphs = Vec::new();
        shaper.shape_with(|cluster| glyphs.extend(cluster.glyphs.iter().map(|glyph| glyph.id)));
        match glyphs.as_slice() {
            [id] if *id != 0 => Some(*id),
            _ => None,
        }
    }

    /// Whether the font draws `text` as one color glyph.
    pub fn draws(&mut self, text: &str) -> bool {
        // Segoe UI Emoji also shapes ordinary letters, which have no color artwork.
        let Some(id) = self.glyph(text) else {
            return false;
        };
        let font = FontRef {
            data: &self.data,
            offset: self.offset,
            key: self.key,
        };
        font.color_strikes().find_by_largest_ppem(id).is_some()
            || self
                .scaler
                .builder(font)
                .build()
                .scale_color_outline(id)
                .is_some()
    }

    /// `text` drawn in color at `px` pixels per em, its em box centred in a square 1.25 em
    /// across.
    pub fn draw(&mut self, text: &str, px: f32) -> Option<Bitmap> {
        let id = self.glyph(text)?;
        let font = FontRef {
            data: &self.data,
            offset: self.offset,
            key: self.key,
        };
        let metrics = font.metrics(&[]).scale(px);
        let advance = font.glyph_metrics(&[]).scale(px).advance_width(id);
        let mut scaler = self.scaler.builder(font).size(px).hint(false).build();
        let image = Render::new(&[
            Source::ColorOutline(0),
            Source::ColorBitmap(StrikeWith::BestFit),
        ])
        .render(&mut scaler, id)?;
        if image.content != Content::Color || image.placement.width == 0 {
            return None;
        }
        let side = (px * BOX).ceil();
        // The pen sits where the em box, `advance` wide and ascent plus descent tall, is centred.
        let pen_x = ((side - advance) / 2.0).round() as i32;
        let baseline = ((side + metrics.ascent - metrics.descent) / 2.0).round() as i32;
        let mut square = Bitmap::empty(side as usize);
        square.blit(
            &image.data,
            image.placement.width as usize,
            pen_x + image.placement.left,
            baseline - image.placement.top,
        );
        Some(square)
    }
}

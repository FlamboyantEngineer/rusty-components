//! The system's color emoji font, found with fontdb and drawn with swash.

use std::borrow::Cow;

use swash::scale::image::Content;
use swash::scale::{Render, ScaleContext, Source, StrikeWith};
use swash::shape::ShapeContext;
use swash::{CacheKey, FontRef};

use super::{BOX, Bitmap};
use crate::emoji_picker::catalog::bundled_emoji;

/// The color emoji fonts each platform ships, in the order a browser's emoji font stack tries them.
const FAMILIES: [&str; 6] = [
    "Apple Color Emoji",
    "Segoe UI Emoji",
    "Noto Color Emoji",
    "Twemoji Mozilla",
    "EmojiOne Color",
    "JoyPixels",
];

/// Where each platform keeps its own color emoji font: looked at before every installed font is
/// scanned.
const KNOWN_PATHS: &[&str] = if cfg!(target_os = "macos") {
    &["/System/Library/Fonts/Apple Color Emoji.ttc"]
} else if cfg!(windows) {
    &["C:\\Windows\\Fonts\\seguiemj.ttf"]
} else {
    &[
        "/usr/share/fonts/truetype/noto/NotoColorEmoji.ttf",
        "/usr/share/fonts/noto/NotoColorEmoji.ttf",
        "/usr/share/fonts/google-noto-emoji/NotoColorEmoji.ttf",
        "/usr/share/fonts/noto-emoji/NotoColorEmoji.ttf",
    ]
};

/// A color emoji font and what drawing with it needs. The font file is not copied: each shaping
/// or drawing maps it through fontdb, and what they give is kept by the caller.
pub struct SystemFont {
    database: fontdb::Database,
    id: fontdb::ID,
    offset: u32,
    key: CacheKey,
    family: String,
    shaper: ShapeContext,
    scaler: ScaleContext,
}

impl SystemFont {
    /// The first font of [`FAMILIES`] at the platform's known paths, else the first installed.
    pub fn find() -> Option<Self> {
        let mut known = fontdb::Database::new();
        for path in KNOWN_PATHS {
            // A path this system lacks loads no face and is skipped.
            known.load_font_source(fontdb::Source::File((*path).into()));
        }
        Self::first(known).or_else(|| {
            let mut installed = fontdb::Database::new();
            installed.load_system_fonts();
            Self::first(installed)
        })
    }

    /// The first face of [`FAMILIES`] in `database` that draws emoji in color.
    fn first(database: fontdb::Database) -> Option<Self> {
        let mut shaper = ShapeContext::new();
        let mut scaler = ScaleContext::new();
        let (id, family, offset, key) = FAMILIES.iter().find_map(|&family| {
            let id = database.query(&fontdb::Query {
                families: &[fontdb::Family::Name(family)],
                ..fontdb::Query::default()
            })?;
            let (offset, key) = database
                .with_face_data(id, |data, index| {
                    let font = FontRef::from_index(data, index as usize)?;
                    // A face that draws the grinning face in color.
                    draw_in(&mut shaper, &mut scaler, font, "\u{1F600}", 32.0)?;
                    Some((font.offset, font.key))
                })
                .flatten()?;
            Some((id, family, offset, key))
        })?;
        Some(Self {
            database,
            id,
            offset,
            key,
            family: family.to_owned(),
            shaper,
            scaler,
        })
    }

    /// The font's family name.
    pub fn family(&self) -> &str {
        &self.family
    }

    /// Whether the font draws `text` as one color glyph.
    pub fn draws(&mut self, text: &str) -> bool {
        let Self {
            database,
            id,
            offset,
            key,
            shaper,
            scaler,
            ..
        } = self;
        database
            .with_face_data(*id, |data, _| {
                let font = FontRef {
                    data,
                    offset: *offset,
                    key: *key,
                };
                // Segoe UI Emoji also shapes ordinary letters, which have no color artwork.
                glyph_of(shaper, font, text).is_some_and(|id| {
                    font.color_strikes().find_by_largest_ppem(id).is_some()
                        || scaler
                            .builder(font)
                            .build()
                            .scale_color_outline(id)
                            .is_some()
                })
            })
            .unwrap_or(false)
    }

    /// `text` drawn in color at `px` pixels per em, its em box centred in a square 1.25 em
    /// across.
    pub fn draw(&mut self, text: &str, px: f32) -> Option<Bitmap> {
        let Self {
            database,
            id,
            offset,
            key,
            shaper,
            scaler,
            ..
        } = self;
        database
            .with_face_data(*id, |data, _| {
                let font = FontRef {
                    data,
                    offset: *offset,
                    key: *key,
                };
                draw_in(shaper, scaler, font, text, px)
            })
            .flatten()
    }
}

/// What of `text` a font may be asked to shape. Two regional letters that are no flag of the
/// emoji data, such as half of a cut pair joined to the next, are left to the text fonts; a black
/// flag with unknown tags is the plain black flag, as UTS #51 has it.
///
/// Noto Color Emoji replaces such a sequence by nothing, and swash 0.2 then subtracts one from its
/// empty length (`shape/at.rs`), which panics with overflow checks.
fn shapeable(text: &str) -> Option<Cow<'_, str>> {
    let regional = |c: &char| ('\u{1F1E6}'..='\u{1F1FF}').contains(c);
    let tag = |c: char| ('\u{E0020}'..='\u{E007F}').contains(&c);
    let tagged = text.contains(tag);
    if !tagged && text.chars().filter(regional).count() < 2 {
        return Some(Cow::Borrowed(text));
    }
    let known = bundled_emoji().iter().any(|emoji| emoji.unicode == text);
    if known {
        Some(Cow::Borrowed(text))
    } else {
        tagged.then(|| Cow::Owned(text.replace(tag, "")))
    }
}

/// The one glyph `font` draws `text` as, or `None` when it draws none or several.
fn glyph_of(shaper: &mut ShapeContext, font: FontRef<'_>, text: &str) -> Option<u16> {
    let text = shapeable(text)?;
    let mut shaper = shaper.builder(font).size(32.0).build();
    shaper.add_str(&text);
    let mut glyphs = Vec::new();
    shaper.shape_with(|cluster| glyphs.extend(cluster.glyphs.iter().map(|glyph| glyph.id)));
    match glyphs.as_slice() {
        [id] if *id != 0 => Some(*id),
        _ => None,
    }
}

/// `text` drawn in color by `font` at `px` pixels per em, its em box centred in a square 1.25 em
/// across.
fn draw_in(
    shaper: &mut ShapeContext,
    scaler: &mut ScaleContext,
    font: FontRef<'_>,
    text: &str,
    px: f32,
) -> Option<Bitmap> {
    let id = glyph_of(shaper, font, text)?;
    let metrics = font.metrics(&[]).scale(px);
    let advance = font.glyph_metrics(&[]).scale(px).advance_width(id);
    let mut scaler = scaler.builder(font).size(px).hint(false).build();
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

//! The system's color emoji font, found with fontdb, shaped with harfrust, read with skrifa and
//! drawn with `vello_cpu`: the crates egui already draws its text with. It draws what swash drew
//! before, pixel for pixel but for the edges' anti-aliasing: color outlines from the `COLR` table's
//! layers (version 0) in the `CPAL` table's first palette, else a color bitmap (`CBDT`, `sbix`)
//! of the nearest strike, scaled with the Mitchell filter.

use std::borrow::Cow;
use std::sync::Arc;

use harfrust::font::{Blob, TableFunction};
use skrifa::instance::{LocationRef, Size};
use skrifa::outline::{DrawSettings, OutlinePen};
use skrifa::raw::{TableProvider as _, tables::os2::SelectionFlags};
use skrifa::{FontRef, GlyphId, MetadataProvider as _, Tag};
use vello_cpu::kurbo::{Affine, BezPath, PathEl, Point};

use super::{BOX, Bitmap};
use crate::emoji_picker::catalog::bundled_emoji;
use crate::emoji_picker::pixels::decode_png;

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

/// The tables that hold glyph outlines and pictures: shaping never needs them, so they are never
/// copied for it.
const GLYPH_TABLES: [&[u8; 4]; 15] = [
    b"glyf", b"loca", b"CFF ", b"CFF2", b"gvar", b"VARC", b"sbix", b"CBDT", b"CBLC", b"EBDT",
    b"EBLC", b"EBSC", b"SVG ", b"COLR", b"CPAL",
];

/// A color emoji font and what drawing with it needs. The font file is not copied: each drawing
/// maps it through fontdb, and what it gives is kept by the caller. The shaper copies the few
/// small tables shaping reads (the character map, substitutions, metrics), once each.
pub struct SystemFont {
    database: Arc<fontdb::Database>,
    id: fontdb::ID,
    family: String,
    shaper: harfrust::Font,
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
        let database = Arc::new(database);
        FAMILIES.iter().find_map(|&family| {
            let id = database.query(&fontdb::Query {
                families: &[fontdb::Family::Name(family)],
                ..fontdb::Query::default()
            })?;
            let font = Self {
                shaper: shaper(Arc::clone(&database), id)?,
                database: Arc::clone(&database),
                id,
                family: family.to_owned(),
            };
            // A face that draws the grinning face in color.
            font.draw("\u{1F600}", 32.0)?;
            Some(font)
        })
    }

    /// The font's family name.
    pub fn family(&self) -> &str {
        &self.family
    }

    /// Whether the font draws `text` as one color glyph.
    pub fn draws(&self, text: &str) -> bool {
        self.database
            .with_face_data(self.id, |data, index| {
                let font = FontRef::from_index(data, index).ok()?;
                // Segoe UI Emoji also shapes ordinary letters, which have no color artwork.
                let id = self.glyph_of(text)?;
                Some(
                    color_strikes(&font).is_some_and(|strikes| {
                        strikes.iter().any(|strike| strike.get(id).is_some())
                    }) || color_layers(&font, id, Size::unscaled()).is_some(),
                )
            })
            .flatten()
            .unwrap_or(false)
    }

    /// `text` drawn in color at `px` pixels per em, its em box centred in a square 1.25 em
    /// across.
    pub fn draw(&self, text: &str, px: f32) -> Option<Bitmap> {
        let id = self.glyph_of(text)?;
        self.database
            .with_face_data(self.id, |data, index| {
                let font = FontRef::from_index(data, index).ok()?;
                draw_in(&font, self.family == "Apple Color Emoji", id, px)
            })
            .flatten()
    }

    /// The one glyph the font draws `text` as, or `None` when it draws none or several.
    fn glyph_of(&self, text: &str) -> Option<GlyphId> {
        let text = shapeable(text)?;
        let mut buffer = harfrust::Buffer::new();
        buffer.push_str(&text);
        buffer.guess_segment_properties();
        let shaper = harfrust::ShaperFont::new(&self.shaper);
        harfrust::shape(&shaper, &mut buffer, harfrust::ShapeOptions::new()).ok()?;
        match buffer.glyph_infos() {
            [glyph] if glyph.glyph_id != 0 => Some(GlyphId::new(glyph.glyph_id)),
            _ => None,
        }
    }
}

/// A shaper for the face `id` of `database`, which copies a table the first time shaping reads
/// it: harfrust keeps its fonts' data, and the face's file is only mapped while it is read.
fn shaper(database: Arc<fontdb::Database>, id: fontdb::ID) -> Option<harfrust::Font> {
    let tables = move |tag: Tag| {
        if GLYPH_TABLES.iter().any(|glyph| tag == Tag::new(glyph)) {
            return None;
        }
        database
            .with_face_data(id, |data, index| {
                let table = FontRef::from_index(data, index).ok()?.table_data(tag)?;
                Some(Blob::from(table.as_bytes().to_vec()))
            })
            .flatten()
    };
    harfrust::Font::new(TableFunction::new(Arc::new(tables)), 0)
}

/// What of `text` a font may be asked to shape. Two regional letters that are no flag of the
/// emoji data, such as half of a cut pair joined to the next, are left to the text fonts; a black
/// flag with unknown tags is the plain black flag, as UTS #51 has it.
///
/// Noto Color Emoji replaces such a sequence by nothing, which draws no glyph.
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

/// The font's ascent and descent (below the baseline, positive) at `px` pixels per em: the
/// typographic ones of `OS/2` when it says to use them and they are set, else `hhea`'s.
fn ascent_descent(font: &FontRef<'_>, px: f32) -> (f32, f32) {
    let typographic = font
        .os2()
        .ok()
        .filter(|os2| {
            os2.fs_selection()
                .contains(SelectionFlags::USE_TYPO_METRICS)
        })
        .map(|os2| (os2.s_typo_ascender(), os2.s_typo_descender()))
        .filter(|(ascent, _)| *ascent != 0);
    let (ascent, descent) = typographic
        .or_else(|| {
            let hhea = font.hhea().ok()?;
            Some((hhea.ascender().to_i16(), hhea.descender().to_i16()))
        })
        .unwrap_or_default();
    let units = font.head().map_or(0, |head| head.units_per_em());
    let scale = if units == 0 {
        1.0
    } else {
        px / f32::from(units)
    };
    (f32::from(ascent) * scale, -f32::from(descent) * scale)
}

/// Glyph `id` of `font` drawn in color at `px` pixels per em, its em box centred in a square
/// 1.25 em across; `apple` for Apple Color Emoji, whose bitmaps may leave their offset unset.
fn draw_in(font: &FontRef<'_>, apple: bool, id: GlyphId, px: f32) -> Option<Bitmap> {
    let (ascent, descent) = ascent_descent(font, px);
    let advance = font
        .glyph_metrics(Size::new(px), LocationRef::default())
        .advance_width(id)
        .unwrap_or_default();
    let image = color_outline(font, id, px).or_else(|| color_bitmap(font, apple, id, px))?;
    if image.width == 0 {
        return None;
    }
    let side = (px * BOX).ceil();
    // The pen sits where the em box, `advance` wide and ascent plus descent tall, is centred.
    let pen_x = ((side - advance) / 2.0).round() as i32;
    let baseline = ((side + ascent - descent) / 2.0).round() as i32;
    let mut square = Bitmap::empty(side as usize);
    square.blit(
        &image.rgba,
        image.width,
        pen_x + image.left,
        baseline - image.top,
    );
    Some(square)
}

/// A glyph's color picture: its pixels, `width` wide, and where its top left corner is from the
/// pen, `top` above the baseline.
struct Placed {
    rgba: Vec<u8>,
    width: usize,
    left: i32,
    top: i32,
}

/// The `COLR` version 0 layers of glyph `id`: each layer's outline at `size`, in pixels with y
/// up, and its color; `None` when the font has no color outline of it or a layer does not draw.
fn color_layers(font: &FontRef<'_>, id: GlyphId, size: Size) -> Option<Vec<(BezPath, [u8; 4])>> {
    let (colr, cpal) = (font.colr().ok()?, font.cpal().ok()?);
    let layers = colr.v0_base_glyph(id)?;
    let outlines = font.outline_glyphs();
    let palette = (cpal.color_record_indices().first())
        .map(|first| usize::from(first.get()))
        .zip(cpal.color_records_array().and_then(Result::ok));
    layers
        .map(|layer| {
            let (glyph, entry) = colr.v0_layer(layer)?;
            let mut path = Path::default();
            outlines
                .get(glyph.into())?
                .draw(
                    DrawSettings::unhinted(size, LocationRef::default()),
                    &mut path,
                )
                .ok()?;
            // A layer in the text color, or without a palette: swash's gray, as no text color
            // is asked for.
            let rgba = match &palette {
                Some((first, records)) if entry != 0xFFFF => (entry < cpal.num_palette_entries())
                    .then(|| records.get(first + usize::from(entry)))
                    .flatten()
                    .map_or([0; 4], |record| {
                        [record.red(), record.green(), record.blue(), record.alpha()]
                    }),
                Some(_) | None => [128, 128, 128, 255],
            };
            Some((path.0, rgba))
        })
        .collect()
}

/// An outline pen that keeps the path as kurbo's.
#[derive(Default)]
struct Path(BezPath);

impl OutlinePen for Path {
    fn move_to(&mut self, x: f32, y: f32) {
        self.0.move_to((f64::from(x), f64::from(y)));
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.0.line_to((f64::from(x), f64::from(y)));
    }

    fn quad_to(&mut self, cx0: f32, cy0: f32, x: f32, y: f32) {
        self.0.quad_to(
            (f64::from(cx0), f64::from(cy0)),
            (f64::from(x), f64::from(y)),
        );
    }

    fn curve_to(&mut self, cx0: f32, cy0: f32, cx1: f32, cy1: f32, x: f32, y: f32) {
        self.0.curve_to(
            (f64::from(cx0), f64::from(cy0)),
            (f64::from(cx1), f64::from(cy1)),
            (f64::from(x), f64::from(y)),
        );
    }

    fn close(&mut self) {
        self.0.close_path();
    }
}

/// The points of a path element, control points included.
fn element_points(element: &PathEl) -> Vec<Point> {
    match *element {
        PathEl::MoveTo(point) | PathEl::LineTo(point) => vec![point],
        PathEl::QuadTo(control, point) => vec![control, point],
        PathEl::CurveTo(first, second, point) => vec![first, second, point],
        PathEl::ClosePath => Vec::new(),
    }
}

/// The smallest box around every point of `paths`, control points included, in `f32` as swash
/// measured it: its left, bottom, width and height; all zero for no points.
fn control_box<'a>(paths: impl Iterator<Item = &'a BezPath>) -> [f32; 4] {
    let points = paths
        .flat_map(|path| path.elements().iter().flat_map(element_points))
        .map(|point| (point.x as f32, point.y as f32));
    let corners = points.fold(None, |corners: Option<[f32; 4]>, (x, y)| {
        Some(corners.map_or([x, y, x, y], |[x0, y0, x1, y1]| {
            [x0.min(x), y0.min(y), x1.max(x), y1.max(y)]
        }))
    });
    corners.map_or([0.0; 4], |[x0, y0, x1, y1]| [x0, y0, x1 - x0, y1 - y0])
}

/// Glyph `id`'s color outline at `px` pixels per em: each layer filled in its color over the ones
/// before it, blended as swash blended them (which darkens a pixel by a level or two).
fn color_outline(font: &FontRef<'_>, id: GlyphId, px: f32) -> Option<Placed> {
    Some(paint(color_layers(font, id, Size::new(px))?))
}

/// `layers`, outlines in pixels with y up, each filled in its color over the ones before it.
fn paint(layers: Vec<(BezPath, [u8; 4])>) -> Placed {
    let [x0, y0, box_width, box_height] = control_box(layers.iter().map(|(path, _)| path));
    let left = x0.floor() as i32;
    let bottom = y0.ceil() as i32;
    let width = box_width.ceil() as u16;
    let height = box_height.ceil() as u16;
    let top = i32::from(height) + bottom;
    let mut rgba = vec![0; usize::from(width) * usize::from(height) * 4];
    if width == 0 || height == 0 {
        return Placed {
            rgba,
            width: usize::from(width),
            left,
            top,
        };
    }
    let settings = vello_cpu::RenderSettings {
        num_threads: 0,
        ..vello_cpu::RenderSettings::default()
    };
    let mut context = vello_cpu::RenderContext::new_with(width, height, settings);
    let mut resources = vello_cpu::Resources::new();
    // Pixels with y down, from the top left corner of the picture.
    let to_pixels = Affine::new([1.0, 0.0, 0.0, -1.0, -f64::from(left), f64::from(top)]);
    for (path, color) in layers {
        context.reset();
        let mut mask = vello_cpu::Pixmap::new(width, height);
        context.set_transform(to_pixels);
        context.set_paint(vello_cpu::color::OpaqueColor::<vello_cpu::color::Srgb>::WHITE);
        context.fill_path(&flattened(&path));
        context.flush();
        context.render(&mut mask, &mut resources);
        for (pixel, coverage) in rgba.as_chunks_mut::<4>().0.iter_mut().zip(mask.data()) {
            blend(pixel, coverage.a, color);
        }
    }
    Placed {
        rgba,
        width: usize::from(width),
        left,
        top,
    }
}

/// `path` with its curves cut into lines at most a twentieth of a pixel from them, about as
/// finely as swash cut them: `vello_cpu`'s own flattening is coarser, which thins a hairline's
/// anti-aliased edge.
fn flattened(path: &BezPath) -> BezPath {
    let mut lines = BezPath::new();
    vello_cpu::kurbo::flatten(path.iter(), 0.05, |element| lines.push(element));
    lines
}

/// `color` over `pixel` where its layer covers `coverage` of it, in swash's integer arithmetic.
fn blend(pixel: &mut [u8; 4], coverage: u8, color: [u8; 4]) {
    let [r, g, b, alpha] = color;
    let alpha = (u32::from(coverage) * u32::from(alpha)) >> 8;
    if alpha >= 255 {
        *pixel = [r, g, b, 255];
    } else if alpha != 0 {
        let keep = 255 - alpha;
        let mix =
            |under: u8, over: u8| ((keep * u32::from(under) + alpha * u32::from(over)) >> 8) as u8;
        *pixel = [
            mix(pixel[0], r),
            mix(pixel[1], g),
            mix(pixel[2], b),
            mix(pixel[3], 255),
        ];
    }
}

/// The font's color bitmap strikes: `sbix` where the font has it, else `CBDT`.
fn color_strikes<'a>(font: &FontRef<'a>) -> Option<skrifa::bitmap::BitmapStrikes<'a>> {
    use skrifa::bitmap::{BitmapFormat, BitmapStrikes};
    if font.sbix().is_ok() {
        BitmapStrikes::with_format(font, BitmapFormat::Sbix)
    } else {
        BitmapStrikes::with_format(font, BitmapFormat::Cbdt)
    }
}

/// Glyph `id`'s color bitmap for `px` pixels per em, decoded from PNG and scaled to the size.
fn color_bitmap(font: &FontRef<'_>, apple: bool, id: GlyphId, px: f32) -> Option<Placed> {
    let strikes = color_strikes(font)?;
    let wanted = px as u16;
    // As swash chose: the first strike at least that large, else the last that has the glyph.
    let mut last = None;
    let mut chosen = None;
    for strike in strikes.iter() {
        let Some(glyph) = strike.get(id) else {
            continue;
        };
        let ppem = strike.ppem() as u16;
        if ppem >= wanted {
            chosen = Some((ppem, glyph));
            break;
        }
        last = Some((ppem, glyph));
    }
    let (ppem, glyph) = chosen.or(last)?;
    if ppem == 0 {
        return None;
    }
    let skrifa::bitmap::BitmapData::Png(data) = glyph.data else {
        return None;
    };
    let image = decode_png(data)?;
    let sbix = glyph.placement_origin == skrifa::bitmap::Origin::BottomLeft;
    // A bearing is a signed byte in `CBDT`; swash cut `sbix`'s 16-bit offsets to one too.
    let bearing = |value: f32| i32::from(value as i16 as i8);
    let (left, mut top) = (
        bearing(glyph.inner_bearing_x),
        bearing(glyph.inner_bearing_y),
    );
    if sbix {
        if top == 0 && apple {
            let units = font.head().map_or(0, |head| head.units_per_em());
            top = (-100.0 * f32::from(ppem) / f32::from(units)).round() as i32;
        }
        top += i32::try_from(image.height).ok()?;
    }
    let scale = px / f32::from(ppem);
    if (scale - 1.0).abs() < f32::EPSILON {
        return Some(Placed {
            rgba: image.pixels,
            width: image.width,
            left,
            top,
        });
    }
    let width = (image.width as f32 * scale) as usize;
    let height = (image.height as f32 * scale) as usize;
    Some(Placed {
        rgba: mitchell(&image.pixels, image.width, image.height, width, height),
        width,
        left: (left as f32 * scale) as i32,
        top: (top as f32 * scale) as i32,
    })
}

/// The Mitchell filter's weight at `x` samples from a sample's centre.
fn mitchell_weight(x: f32) -> f32 {
    let x = x.abs();
    if x < 1.0 {
        ((16.0 + x * x * (21.0 * x - 36.0)) / 18.0).abs()
    } else if x < 2.0 {
        ((32.0 + x * (-60.0 + x * (36.0 - 7.0 * x))) / 18.0).abs()
    } else {
        0.0
    }
}

/// `rgba`, `width` by `height`, scaled to `to_width` by `to_height` with the Mitchell filter as
/// swash scales a font's bitmap: the rows first, then the columns, colors weighted by their alpha
/// and each pass cut to whole levels.
fn mitchell(
    rgba: &[u8],
    width: usize,
    height: usize,
    to_width: usize,
    to_height: usize,
) -> Vec<u8> {
    if to_width == 0 || to_height == 0 || width == 0 || height == 0 {
        return vec![0; to_width * to_height * 4];
    }
    let columns = resample(rgba.as_chunks::<4>().0, width, to_width);
    resample(&columns, height, to_height).into_flattened()
}

/// Filters each line of `length` samples down or up to `to` samples, giving them crosswise: the
/// first sample of every line, then the second of every line. Twice turns them back.
fn resample(pixels: &[[u8; 4]], length: usize, to: usize) -> Vec<[u8; 4]> {
    /// The most samples one output sample reads.
    const MAX_WEIGHTS: usize = 64;
    let ratio = length as f32 / to as f32;
    let scale = ratio.max(1.0);
    let support = 2.0 * scale;
    let inverse = 1.0 / scale;
    let unit = |level: u8| f32::from(level) * (1.0 / 255.0);
    let level = |value: f32| (value * 255.0) as u8;
    let mut out = Vec::with_capacity(pixels.len() / length * to);
    for at in 0..to {
        let centre = (at as f32 + 0.5) * ratio;
        // A float cast to `usize` saturates: a sample before the first is the first.
        let mut left = ((centre - support).floor() as usize).min(length.saturating_sub(1));
        let mut right = ((centre + support).ceil() as usize)
            .max(left + 1)
            .min(length);
        let centre = centre - 0.5;
        while right - left > MAX_WEIGHTS {
            right -= 1;
            left += 1;
        }
        let weights: Vec<f32> = (left..right)
            .map(|from| mitchell_weight((from as f32 - centre) * inverse))
            .collect();
        let sum: f32 = weights.iter().fold(0.0, |sum, weight| sum + weight);
        let inverse_sum = 1.0 / sum;
        for line in pixels.chunks_exact(length) {
            let [mut red, mut green, mut blue, mut alpha] = [0.0_f32; 4];
            let samples = line.get(left..right).unwrap_or_default();
            for (&[r, g, b, a], &weight) in samples.iter().zip(&weights) {
                // A transparent sample adds nothing.
                if a != 0 {
                    let a = unit(a);
                    red += unit(r) * weight * a;
                    green += unit(g) * weight * a;
                    blue += unit(b) * weight * a;
                    alpha += a * weight;
                }
            }
            let unweight = if alpha == 0.0 { 1.0 } else { 1.0 / alpha };
            out.push([
                level(red * unweight),
                level(green * unweight),
                level(blue * unweight),
                level(alpha * inverse_sum),
            ]);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    // RC-EMOJI-PICKER-5.1: a layer blends as swash blended it, a full one darkening by a level.
    #[test]
    fn layers_blend_in_integers() {
        let mut pixel = [0; 4];
        blend(&mut pixel, 255, [200, 100, 50, 255]);
        assert_eq!(pixel, [198, 99, 49, 253]);
        blend(&mut pixel, 0, [0, 0, 0, 255]);
        assert_eq!(pixel, [198, 99, 49, 253]);
    }

    // RC-EMOJI-PICKER-5.1: a color outline's layers fill their pixels, each over the ones before.
    #[test]
    fn layers_fill_over_each_other() {
        let square = |x0: f64, x1: f64| {
            let mut path = BezPath::new();
            path.move_to((x0, 1.0));
            path.line_to((x1, 1.0));
            path.line_to((x1, 3.0));
            path.line_to((x0, 3.0));
            path.close_path();
            path
        };
        let placed = paint(vec![
            (square(0.0, 2.0), [255, 0, 0, 255]),
            (square(1.0, 2.0), [0, 0, 255, 255]),
        ]);
        assert_eq!((placed.width, placed.left, placed.top), (2, 0, 3));
        let red = [253, 0, 0, 253];
        let blue = [0, 0, 253, 253];
        assert_eq!(placed.rgba, [red, blue, red, blue].concat());
    }

    // RC-EMOJI-PICKER-5.1: scaling a bitmap keeps a flat color and its size.
    #[test]
    fn a_flat_bitmap_scales_flat() {
        let flat = [10, 200, 30, 255].repeat(12 * 12);
        let scaled = mitchell(&flat, 12, 12, 7, 7);
        assert_eq!(scaled.len(), 7 * 7 * 4);
        for pixel in scaled.as_chunks::<4>().0 {
            for (got, want) in pixel.iter().zip([10, 200, 30, 255]) {
                assert!(got.abs_diff(want) <= 1, "{pixel:?}");
            }
        }
    }

    // RC-EMOJI-PICKER-5.1: a bitmap scales to the levels swash gives it, clear samples adding none.
    #[test]
    fn a_bitmap_scales_to_exact_levels() {
        let picture: [[u8; 4]; 12] = [
            [255, 0, 0, 255],
            [0, 255, 0, 128],
            [0, 0, 255, 0],
            [40, 80, 120, 200],
            [9, 9, 9, 255],
            [250, 250, 0, 64],
            [0, 0, 0, 0],
            [90, 60, 30, 255],
            [1, 2, 3, 4],
            [200, 100, 50, 255],
            [70, 140, 210, 180],
            [255, 255, 255, 255],
        ];
        let scaled = mitchell(picture.as_flattened(), 4, 3, 3, 2);
        let expected: [[u8; 4]; 6] = [
            [143, 41, 3, 200],
            [62, 242, 3, 53],
            [62, 74, 78, 151],
            [97, 60, 28, 125],
            [153, 127, 105, 144],
            [170, 170, 170, 208],
        ];
        assert_eq!(scaled, expected.as_flattened());
    }
}

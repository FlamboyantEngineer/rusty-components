//! Emoji pictures as RGBA8 pixels, unmultiplied: PNG images decoded with `png` (the bundled
//! Twemoji images and a color emoji font's bitmaps) and the Twemoji images scaled to a text size.

use std::io::Cursor;

/// An image `width` by `height` pixels, four bytes each, unmultiplied, row by row.
pub(super) struct Rgba {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<u8>,
}

/// The pixels of a PNG image, with its palette, transparency and grey expanded and 16-bit
/// samples cut to their high byte; `None` when it does not decode.
pub(super) fn decode_png(bytes: &[u8]) -> Option<Rgba> {
    let mut decoder = png::Decoder::new(Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info().ok()?;
    let mut buffer = vec![0; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut buffer).ok()?;
    buffer.truncate(info.buffer_size());
    let pixels = match info.color_type {
        png::ColorType::Rgba => buffer,
        png::ColorType::Rgb => (buffer.as_chunks::<3>().0.iter())
            .flat_map(|&[r, g, b]| [r, g, b, u8::MAX])
            .collect(),
        png::ColorType::GrayscaleAlpha => (buffer.as_chunks::<2>().0.iter())
            .flat_map(|&[grey, alpha]| [grey, grey, grey, alpha])
            .collect(),
        png::ColorType::Grayscale => buffer
            .iter()
            .flat_map(|&grey| [grey, grey, grey, u8::MAX])
            .collect(),
        // Expanding leaves no palette.
        png::ColorType::Indexed => return None,
    };
    let (width, height) = (
        usize::try_from(info.width).ok()?,
        usize::try_from(info.height).ok()?,
    );
    (pixels.len() == width * height * 4).then_some(Rgba {
        width,
        height,
        pixels,
    })
}

/// The triangle (bilinear) filter's weight at `x` pixels from a sample's centre.
#[cfg(feature = "color-emoji")]
fn triangle(x: f32) -> f32 {
    if x.abs() < 1.0 { 1.0 - x.abs() } else { 0.0 }
}

/// For each of `to` output pixels, the first of `from` input pixels it reads and the weight of
/// each one it reads from there, as the `image` crate's triangle filter has them.
#[cfg(feature = "color-emoji")]
fn weights(from: usize, to: usize) -> Vec<(usize, Vec<f32>)> {
    let ratio = from as f32 / to as f32;
    let scale = ratio.max(1.0);
    let support = scale;
    (0..to)
        .map(|out| {
            let centre = (out as f32 + 0.5) * ratio;
            let last = from.saturating_sub(1) as f32;
            let left = (centre - support).floor().clamp(0.0, last) as usize;
            let right = ((centre + support).ceil() as usize).clamp(left + 1, from);
            let centre = centre - 0.5;
            let mut weights: Vec<f32> = (left..right)
                .map(|at| triangle((at as f32 - centre) / scale))
                .collect();
            let sum: f32 = weights.iter().sum();
            for weight in &mut weights {
                *weight /= sum;
            }
            (left, weights)
        })
        .collect()
}

/// `image` scaled to `width` by `height` pixels as the `image` crate's `resize` scales it with
/// its triangle filter, which the bundled images were drawn with before: the columns first, then
/// the rows, each channel on its own, rounded once at the end.
#[cfg(feature = "color-emoji")]
pub(super) fn resize(image: &Rgba, width: usize, height: usize) -> Rgba {
    if (width, height) == (image.width, image.height) || image.width == 0 || image.height == 0 {
        let pixels = if image.width == 0 || image.height == 0 {
            vec![0; width * height * 4]
        } else {
            image.pixels.clone()
        };
        return Rgba {
            width,
            height,
            pixels,
        };
    }
    let rows: Vec<&[[u8; 4]]> = image
        .pixels
        .as_chunks::<4>()
        .0
        .chunks(image.width)
        .collect();
    // Each column filtered down to `height` samples, kept unrounded.
    let mut tall = vec![[0.0_f32; 4]; image.width * height];
    for ((left, weights), out) in weights(image.height, height)
        .iter()
        .zip(tall.chunks_mut(image.width))
    {
        for (x, sample) in out.iter_mut().enumerate() {
            for (row, weight) in rows.iter().skip(*left).zip(weights) {
                if let Some(pixel) = row.get(x) {
                    for (total, channel) in sample.iter_mut().zip(pixel) {
                        *total += f32::from(*channel) * weight;
                    }
                }
            }
        }
    }
    let columns = weights(image.width, width);
    let mut pixels = Vec::with_capacity(width * height * 4);
    for row in tall.chunks(image.width) {
        for (left, weights) in &columns {
            let mut sample = [0.0_f32; 4];
            for (pixel, weight) in row.iter().skip(*left).zip(weights) {
                for (total, channel) in sample.iter_mut().zip(pixel) {
                    *total += channel * weight;
                }
            }
            pixels.extend(sample.map(|total| total.clamp(0.0, 255.0).round() as u8));
        }
    }
    Rgba {
        width,
        height,
        pixels,
    }
}

/// A transparent square `side` pixels across with `image` over it, its top left corner at `at`
/// on both axes, blended as the `image` crate's `overlay` blends onto a transparent pixel.
#[cfg(feature = "color-emoji")]
pub(super) fn centred_in(image: &Rgba, side: usize, at: usize) -> Vec<u8> {
    let mut square = vec![0; side * side * 4];
    let rows = image.pixels.as_chunks::<4>().0.chunks(image.width.max(1));
    let targets = square.as_chunks_mut::<4>().0.chunks_mut(side).skip(at);
    for (row, target) in rows.zip(targets) {
        for (pixel, to) in row.iter().zip(target.iter_mut().skip(at)) {
            *to = over_transparent(*pixel);
        }
    }
    square
}

/// `pixel` blended over a transparent one in `image`'s floating point, which may lose a level.
#[cfg(feature = "color-emoji")]
fn over_transparent(pixel: [u8; 4]) -> [u8; 4] {
    let [r, g, b, alpha] = pixel;
    match alpha {
        0 => [0; 4],
        u8::MAX => pixel,
        _ => {
            let alpha = f32::from(alpha) / 255.0;
            let channel = |value: u8| ((f32::from(value) / 255.0 * alpha) / alpha * 255.0) as u8;
            [channel(r), channel(g), channel(b), (255.0 * alpha) as u8]
        }
    }
}

#[cfg(all(test, feature = "color-emoji", feature = "picture-loader"))]
mod tests {
    use super::*;
    use crate::emoji_picker::catalog::bundled_emoji;

    /// Every bundled Twemoji image, once: each emoji and each of its tones.
    fn bundled_images() -> Vec<&'static [u8]> {
        let mut images: Vec<&'static [u8]> = bundled_emoji()
            .iter()
            .flat_map(|emoji| {
                std::iter::once(emoji.unicode.clone())
                    .chain(emoji.skins.clone().into_iter().flatten())
            })
            .filter_map(|glyph| {
                twemoji_assets::png::PngTwemojiAsset::from_emoji(&glyph).map(|asset| asset.data.0)
            })
            .collect();
        images.sort_unstable_by_key(|bytes| bytes.as_ptr() as usize);
        images.dedup_by_key(|bytes| bytes.as_ptr() as usize);
        images
    }

    // RC-EMOJI-PICKER-5.1: a bundled image draws exactly as the `image` crate drew it: decoded
    // alike, scaled to an em with the triangle filter and centred in a transparent square.
    #[test]
    fn bundled_images_draw_as_image_drew_them() {
        let images = bundled_images();
        assert!(images.len() > 3_300, "{} images", images.len());
        let check = |(index, bytes): (usize, &&[u8])| {
            let expected = image::load_from_memory_with_format(bytes, image::ImageFormat::Png)
                .expect("the image crate decodes it")
                .to_rgba8();
            let decoded = decode_png(bytes).expect("png decodes it");
            assert_eq!(
                decoded.pixels,
                expected.as_raw().as_slice(),
                "image {index}"
            );
            // A sample of the sizes text asks for, across the set.
            let px: f32 = [9.0, 13.0, 16.5, 22.0, 40.0, 72.0, 100.0][index % 7];
            let em = px.round() as u32;
            let side = (px * 1.25).ceil() as u32;
            let scaled =
                image::imageops::resize(&expected, em, em, image::imageops::FilterType::Triangle);
            let mut square = image::RgbaImage::new(side, side);
            let at = (side - em) / 2;
            image::imageops::overlay(&mut square, &scaled, i64::from(at), i64::from(at));
            let ours = centred_in(
                &resize(&decoded, em as usize, em as usize),
                side as usize,
                at as usize,
            );
            assert_eq!(ours, square.as_raw().as_slice(), "image {index} at {px} px");
        };
        let threads = std::thread::available_parallelism().map_or(1, usize::from);
        std::thread::scope(|scope| {
            for first in 0..threads {
                let part = images.iter().enumerate().skip(first).step_by(threads);
                scope.spawn(move || part.for_each(check));
            }
        });
    }
}

//! Pasted pixels as image addresses, so a pasted picture shows as its thumbnail at once
//! (RC-MESSAGE-COMPOSER-3.12). An image loader installed on the context serves each paste under
//! [`SCHEME`] from a copy no larger than [`PREVIEW_SIDE`], kept until the host forgets it.

use std::collections::{HashMap, hash_map::RandomState};
use std::hash::BuildHasher as _;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use egui::load::{ImageLoadResult, ImageLoader, ImagePoll, LoadError, SizeHint};
use egui::{Color32, ColorImage, Context, Id, Vec2};

use crate::attachment::PASTED_IMAGE_SCHEME as SCHEME;
use crate::common::memory;

/// The longest side of the copy an address serves: a thumbnail is at most 480 points wide, and
/// the media viewer shows the copy until the host's own address replaces it.
const PREVIEW_SIDE: usize = 1024;

/// At most this many samples across a block of pixels the copy averages into one.
const SAMPLES: usize = 4;

struct PastedImages {
    images: Mutex<HashMap<String, Arc<ColorImage>>>,
    /// Told apart from the loader of every other run, so that a message saved with an address of
    /// one run never shows a picture of another.
    run: u64,
    next: AtomicU64,
}

impl PastedImages {
    fn new() -> Self {
        // In a web page the standard library's keys are the same in every run.
        let started = jiff::Timestamp::now().as_nanosecond();
        Self {
            images: Mutex::default(),
            run: RandomState::new().hash_one(started),
            next: AtomicU64::new(0),
        }
    }
}

impl ImageLoader for PastedImages {
    fn id(&self) -> &'static str {
        "rusty-components-pasted-images"
    }

    fn load(&self, _ctx: &Context, uri: &str, _size_hint: SizeHint) -> ImageLoadResult {
        if !is_pasted(uri) {
            return Err(LoadError::NotSupported);
        }
        let images = self
            .images
            .lock()
            .map_err(|_poisoned| LoadError::Loading("pasted images lock".to_owned()))?;
        images
            .get(uri)
            .map(|image| ImagePoll::Ready {
                image: Arc::clone(image),
            })
            .ok_or_else(|| LoadError::Loading(format!("{uri} was forgotten")))
    }

    fn forget(&self, uri: &str) {
        if let Ok(mut images) = self.images.lock() {
            images.remove(uri);
        }
    }

    /// Pasted pixels have no other source to load again from, so only [`Self::forget`], which
    /// names one address, lets one go; forgetting every image keeps them.
    fn forget_all(&self) {}

    fn byte_size(&self) -> usize {
        self.images.lock().map_or(0, |images| {
            images
                .values()
                .map(|image| size_of_val(image.pixels()))
                .sum()
        })
    }
}

fn is_pasted(uri: &str) -> bool {
    uri.strip_prefix(SCHEME)
        .is_some_and(|rest| rest.starts_with("://"))
}

/// The context's loader, installed on first use.
fn loader(ctx: &Context) -> Arc<PastedImages> {
    let id = Id::unique("rusty-components-pasted-images");
    if let Some(loader) = memory::load::<Arc<PastedImages>>(ctx, id) {
        return loader;
    }
    let loader = Arc::new(PastedImages::new());
    let shared: Arc<PastedImages> = Arc::clone(&loader);
    ctx.add_image_loader(shared);
    memory::store(ctx, id, Arc::clone(&loader));
    loader
}

/// Serves `pixels` under a new address and returns it with the image's size in pixels.
pub(crate) fn register(ctx: &Context, pixels: &Arc<ColorImage>) -> (String, Vec2) {
    let loader = loader(ctx);
    let serial = loader.next.fetch_add(1, Ordering::Relaxed);
    let uri = format!("{SCHEME}://{:016x}-{serial}.png", loader.run);
    let copy = preview(pixels);
    if let Ok(mut images) = loader.images.lock() {
        images.insert(uri.clone(), copy);
    }
    let [width, height] = pixels.resolution();
    let size = Vec2::new(width as f32, height as f32);
    (uri, size)
}

/// The image itself when it fits [`PREVIEW_SIDE`], else a copy shrunk by a whole factor, each
/// pixel the average of up to [`SAMPLES`] by [`SAMPLES`] pixels of its block.
fn preview(pixels: &Arc<ColorImage>) -> Arc<ColorImage> {
    let [width, height] = pixels.resolution();
    let factor = width.max(height).div_ceil(PREVIEW_SIDE);
    if factor <= 1 {
        return Arc::clone(pixels);
    }
    let size = [width.div_ceil(factor), height.div_ceil(factor)];
    let step = factor.div_ceil(SAMPLES);
    let source = pixels.pixels();
    let mut out = Vec::with_capacity(size[0] * size[1]);
    for row in 0..size[1] {
        for column in 0..size[0] {
            out.push(average(source, width, height, [column, row], factor, step));
        }
    }
    Arc::new(ColorImage::new(size, out))
}

/// The average of the block `at` covers, `step` pixels apart, in premultiplied color.
fn average(
    source: &[Color32],
    width: usize,
    height: usize,
    at: [usize; 2],
    factor: usize,
    step: usize,
) -> Color32 {
    let xs = (at[0] * factor..((at[0] + 1) * factor).min(width)).step_by(step);
    let ys = (at[1] * factor..((at[1] + 1) * factor).min(height)).step_by(step);
    let mut sum = [0_u32; 4];
    let mut count = 0_u32;
    for y in ys {
        for x in xs.clone() {
            if let Some(pixel) = source.get(y * width + x) {
                for (total, channel) in sum.iter_mut().zip(pixel.to_array()) {
                    *total += u32::from(channel);
                }
                count += 1;
            }
        }
    }
    let channel = |total: u32| u8::try_from(total / count.max(1)).unwrap_or(u8::MAX);
    let [r, g, b, a] = sum.map(channel);
    Color32::from_rgba_premultiplied(r, g, b, a)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rc_message_composer_3_12_large_pastes_shrink_to_an_averaged_copy() {
        let mut pixels = vec![Color32::BLACK; 2048 * 2];
        for pixel in pixels.iter_mut().step_by(2) {
            *pixel = Color32::WHITE;
        }
        let large = Arc::new(ColorImage::new([2048, 2], pixels));
        let copy = preview(&large);
        assert_eq!(copy.resolution(), [1024, 1]);
        let grey = copy.pixels().first().copied();
        assert_eq!(grey, Some(Color32::from_gray(127)));
        let small = Arc::new(ColorImage::filled([4, 3], Color32::RED));
        assert!(Arc::ptr_eq(&preview(&small), &small));
    }

    #[test]
    fn rc_message_composer_3_12_addresses_load_until_forgotten() {
        let ctx = Context::default();
        let pixels = Arc::new(ColorImage::filled([3, 2], Color32::BLUE));
        let (first, size) = register(&ctx, &pixels);
        let (second, _) = register(&ctx, &pixels);
        assert_ne!(first, second);
        assert_eq!(size, Vec2::new(3.0, 2.0));
        let loaded = ctx.try_load_image(&first, SizeHint::default());
        assert!(matches!(loaded, Ok(ImagePoll::Ready { image }) if image.resolution() == [3, 2]));
        ctx.forget_image(&first);
        let forgotten = ctx.try_load_image(&first, SizeHint::default());
        assert!(
            matches!(forgotten, Err(LoadError::Loading(_))),
            "a forgotten address no longer loads"
        );
        let kept = ctx.try_load_image(&second, SizeHint::default());
        assert!(
            matches!(kept, Ok(ImagePoll::Ready { .. })),
            "the other address still loads"
        );
    }
}

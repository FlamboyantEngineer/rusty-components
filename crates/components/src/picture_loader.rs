//! A picture loader a host installs on its context: PNG, JPEG, GIF, BMP and WebP from the bytes
//! egui's bytes loaders give, TIFF, PNM and TGA with `picture-formats`, and what the host decodes
//! itself (RC-PICTURE-LOADER-1). ui-components has none: a browser decodes pictures itself, as it
//! does for this loader in a web page.

use std::collections::HashMap;
use std::io::Cursor;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use egui::load::{
    BytesLoadResult, BytesPoll, ImageLoadResult, ImageLoader, ImagePoll, LoadError, SizeHint,
};
use egui::{ColorImage, Context, Id, ViewportId};
use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader};

/// The most decoded bytes a picture may state; a larger one is refused before it is decoded, or in
/// a web page once the browser decoded it.
pub const PICTURE_MAX_BYTES: u64 = 512 * 1024 * 1024;

/// The longest side a texture holds on any renderer: a longer picture is scaled down to it, and by
/// the loader to what the renderer in use holds.
pub const PICTURE_MAX_SIDE: u32 = 16_384;

/// How many pictures decode at a time; the rest start as these end.
const DECODED_AT_ONCE: usize = 4;

/// The loader's id, as [`Context::is_loader_installed`] reads it.
const ID: &str = "rusty-components-picture-loader";

/// Why a picture was not decoded.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PictureError {
    /// The bytes are none of PNG, JPEG, GIF, BMP and WebP, nor of TIFF, PNM and TGA with the
    /// `picture-formats` feature.
    Unsupported,
    /// Decoded, the picture would take more than [`PICTURE_MAX_BYTES`].
    TooLarge {
        /// Its stated width in pixels.
        width: u32,
        /// Its stated height in pixels.
        height: u32,
    },
    /// The decoder failed: the bytes are damaged or cut short.
    Damaged(String),
}

impl std::fmt::Display for PictureError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Unsupported => f.write_str(if cfg!(feature = "picture-formats") {
                "not a PNG, JPEG, GIF, BMP, WebP, TIFF, PNM or TGA picture"
            } else {
                "not a PNG, JPEG, GIF, BMP or WebP picture"
            }),
            Self::TooLarge { width, height } => {
                write!(f, "a {width} by {height} picture is too large to decode")
            }
            Self::Damaged(reason) => write!(f, "the picture cannot be decoded: {reason}"),
        }
    }
}

impl std::error::Error for PictureError {}

impl From<image::ImageError> for PictureError {
    fn from(error: image::ImageError) -> Self {
        Self::Damaged(error.to_string())
    }
}

/// Whether every decoder knows `format`: the browser's in a web page, `image`'s elsewhere.
fn is_common(format: ImageFormat) -> bool {
    matches!(
        format,
        ImageFormat::Png
            | ImageFormat::Jpeg
            | ImageFormat::Gif
            | ImageFormat::Bmp
            | ImageFormat::WebP
    )
}

/// The format of `bytes` when it is one this loader decodes.
fn format_of(bytes: &[u8]) -> Option<ImageFormat> {
    match image::guess_format(bytes) {
        Ok(format) => (is_common(format)
            || (cfg!(feature = "picture-formats")
                && matches!(format, ImageFormat::Tiff | ImageFormat::Pnm)))
        .then_some(format),
        Err(_) => (cfg!(feature = "picture-formats") && is_tga(bytes)).then_some(ImageFormat::Tga),
    }
}

/// Whether `bytes` start as a TGA picture does. The format has no signature, so every field of its
/// header must hold what the format allows, and a picture that is not compressed all its pixels: a
/// text or another binary file does not pass (RC-PICTURE-LOADER-1.4).
fn is_tga(bytes: &[u8]) -> bool {
    let Some(
        &[
            name,
            has_map,
            kind,
            first_low,
            first_high,
            count_low,
            count_high,
            map_bits,
            _,
            _,
            _,
            _,
            width_low,
            width_high,
            height_low,
            height_high,
            bits,
            description,
        ],
    ) = bytes.first_chunk::<18>()
    else {
        return false;
    };
    let count = u16::from_le_bytes([count_low, count_high]);
    let first = u16::from_le_bytes([first_low, first_high]);
    let width = u16::from_le_bytes([width_low, width_high]);
    let height = u16::from_le_bytes([height_low, height_high]);
    let palette_fits = match has_map {
        0 => (first, count, map_bits) == (0, 0, 0),
        1 => count > 0 && matches!(map_bits, 15 | 16 | 24 | 32),
        _ => false,
    };
    // Colours from the map, true colours and greys; 8 more when the pixels are run-length encoded.
    let bits_fit = match kind & !8 {
        1 => has_map == 1 && matches!(bits, 8 | 16),
        2 => matches!(bits, 15 | 16 | 24 | 32),
        3 => matches!(bits, 8 | 16),
        _ => false,
    };
    let map = usize::from(count) * usize::from(map_bits).div_ceil(8);
    let pixels = usize::from(width) * usize::from(height) * usize::from(bits).div_ceil(8);
    let compressed = kind & 8 != 0;
    let least = 18 + usize::from(name) + map + if compressed { 1 } else { pixels };
    palette_fits
        && bits_fit
        && width > 0
        && height > 0
        // The two highest bits are unused.
        && description < 0b0100_0000
        && bytes.len() >= least
}

/// Decodes a PNG, JPEG, GIF (its first frame), BMP or WebP picture, and with the `picture-formats`
/// feature a TIFF (its first page), PNM or TGA one, turned as its orientation says. One that states
/// more decoded bytes than [`PICTURE_MAX_BYTES`] is refused before its pixels are read, and one with
/// a side longer than [`PICTURE_MAX_SIDE`] is scaled down to fit (RC-PICTURE-LOADER-1.1, 1.2).
///
/// # Errors
///
/// [`PictureError`] says why the bytes gave no picture.
pub fn decode_picture(bytes: &[u8]) -> Result<ColorImage, PictureError> {
    decode_within(bytes, PICTURE_MAX_SIDE)
}

/// The bytes a picture takes with `decoded` bytes from the decoder; refuses one without pixels, or
/// that takes more than [`PICTURE_MAX_BYTES`].
fn accept(width: u32, height: u32, decoded: u64) -> Result<u64, PictureError> {
    // A GIF may state a screen of nothing; a renderer refuses a texture without pixels.
    if width == 0 || height == 0 {
        return Err(PictureError::Damaged(
            "the picture has no pixels".to_owned(),
        ));
    }
    // What the decoder writes, or the RGBA copy a texture takes when that is larger.
    let taken = decoded.max(u64::from(width) * u64::from(height) * 4);
    if taken > PICTURE_MAX_BYTES {
        return Err(PictureError::TooLarge { width, height });
    }
    Ok(taken)
}

/// The decoder of `bytes`, which read only their header, and the bytes the picture takes.
fn open(bytes: &[u8]) -> Result<(impl ImageDecoder + '_, u64), PictureError> {
    let format = format_of(bytes).ok_or(PictureError::Unsupported)?;
    let mut decoder = ImageReader::with_format(Cursor::new(bytes), format).into_decoder()?;
    let (width, height) = decoder.dimensions();
    let taken = accept(width, height, decoder.total_bytes())?;
    if !is_common(format) {
        // A TIFF states the sizes of its parts too, each of which its decoder would make room for.
        let mut limits = image::Limits::no_limits();
        limits.max_alloc = Some(PICTURE_MAX_BYTES);
        decoder.set_limits(limits)?;
    }
    Ok((decoder, taken))
}

/// [`decode_picture`] scaled down to `max_side`.
fn decode_within(bytes: &[u8], max_side: u32) -> Result<ColorImage, PictureError> {
    let (mut decoder, _taken) = open(bytes)?;
    let orientation = decoder.orientation()?;
    let mut picture = DynamicImage::from_decoder(decoder)?;
    picture.apply_orientation(orientation);
    if picture.width() > max_side || picture.height() > max_side {
        picture = picture.resize(max_side, max_side, image::imageops::FilterType::Triangle);
    }
    let pixels = picture.into_rgba8();
    let size = [pixels.width() as usize, pixels.height() as usize];
    Ok(ColorImage::from_rgba_unmultiplied(size, pixels.as_raw()))
}

/// The bytes a host's decoder is asked to read, on the decoding's own thread
/// ([`install_picture_decoder`]).
#[derive(Clone, Copy, Debug)]
pub struct PictureSource<'a> {
    /// The address the picture was asked for by.
    pub uri: &'a str,
    /// The media type its bytes loader gave, if it gave one: `image/svg+xml`, say.
    pub media_type: Option<&'a str>,
    /// The file.
    pub bytes: &'a [u8],
    /// The longest side the renderer holds: the loader scales a longer picture down to it.
    pub max_side: u32,
}

/// Reads a format the loader does not know; `None` when it is none of its own either.
type HostDecoder =
    Arc<dyn Fn(&PictureSource<'_>) -> Option<Result<ColorImage, PictureError>> + Send + Sync>;

fn host_decoder(ctx: &Context) -> Option<HostDecoder> {
    crate::common::memory::load(ctx, Id::unique(ID))
}

/// What `host` makes of `source`, held to the bounds of every picture (RC-PICTURE-LOADER-1.5).
fn decode_by(
    host: &HostDecoder,
    source: &PictureSource<'_>,
) -> Option<Result<ColorImage, PictureError>> {
    let picture = host(source)?;
    Some(picture.and_then(|picture| fit(picture, source.max_side)))
}

/// `picture`, scaled down when a side is longer than `max_side`.
fn fit(picture: ColorImage, max_side: u32) -> Result<ColorImage, PictureError> {
    let [width, height] = picture
        .resolution()
        .map(|side| u32::try_from(side).unwrap_or(u32::MAX));
    accept(width, height, 0)?;
    if width.max(height) <= max_side {
        return Ok(picture);
    }
    let pixels = picture.pixels().iter().flat_map(egui::Color32::to_array);
    let pixels = image::RgbaImage::from_raw(width, height, pixels.collect())
        .ok_or_else(|| PictureError::Damaged("the picture lacks pixels".to_owned()))?;
    let filter = image::imageops::FilterType::Triangle;
    let scaled = DynamicImage::ImageRgba8(pixels).resize(max_side, max_side, filter);
    let size = [scaled.width() as usize, scaled.height() as usize];
    let pixels = scaled.into_rgba8();
    Ok(ColorImage::from_rgba_premultiplied(size, pixels.as_raw()))
}

/// The pictures of a web page, decoded by the browser (RC-PICTURE-LOADER-1.3).
#[cfg(target_arch = "wasm32")]
mod web {
    use egui::ColorImage;
    use wasm_bindgen::{JsCast as _, JsValue};
    use wasm_bindgen_futures::js_sys::{Array, Error, Uint8Array};
    use web_sys::{Blob, BlobPropertyBag, ImageBitmap};

    use super::{PictureError, accept, decode_within, format_of, is_common};
    use crate::common::web_picture;

    /// A failure for the browser's reason.
    fn damaged(reason: &JsValue) -> PictureError {
        let said = reason
            .dyn_ref::<Error>()
            .map(|error| String::from(error.message()))
            .or_else(|| reason.as_string());
        PictureError::Damaged(said.unwrap_or_else(|| "the browser gave no reason".to_owned()))
    }

    /// The picture in `bytes`, scaled down to `max_side`. Its size is known, and one too large
    /// refused, once the browser decoded it.
    pub(super) async fn decode(bytes: &[u8], max_side: u32) -> Result<ColorImage, PictureError> {
        let format = format_of(bytes).ok_or(PictureError::Unsupported)?;
        if !is_common(format) {
            return decode_within(bytes, max_side);
        }
        let options = BlobPropertyBag::new();
        options.set_type(format.to_mime_type());
        let parts = Array::of1(&Uint8Array::from(bytes));
        let blob = Blob::new_with_u8_array_sequence_and_options(&parts, &options)
            .map_err(|reason| damaged(&reason))?;
        let decoding = web_picture::decode(&blob).map_err(|reason| damaged(&reason))?;
        let bitmap = decoding.await.map_err(|reason| damaged(&reason))?;
        let picture = read(&bitmap, max_side);
        bitmap.close();
        picture
    }

    fn read(bitmap: &ImageBitmap, max_side: u32) -> Result<ColorImage, PictureError> {
        let [width, height] = [bitmap.width(), bitmap.height()];
        accept(width, height, 0)?;
        let longest = u64::from(width.max(height));
        let size = [width, height].map(|side| {
            if longest <= u64::from(max_side) {
                return side;
            }
            let scaled = u64::from(side) * u64::from(max_side) / longest;
            u32::try_from(scaled).map_or(max_side, |scaled| scaled.max(1))
        });
        web_picture::read_pixels(bitmap, size).map_err(|reason| damaged(&reason))
    }
}

/// One address's decoding.
enum Entry {
    /// Being decoded, by the decoding of this number, for the windows that asked.
    Pending(u64, Vec<ViewportId>),
    /// Decoded, until the texture loader takes it.
    Ready(Arc<ColorImage>),
    Failed(String),
    /// Of a format neither the loader nor the host's decoder reads: for the other loaders.
    Unsupported,
}

/// What the loader and its running decodings share.
#[derive(Default)]
struct State {
    entries: HashMap<String, Entry>,
    /// The decodings running, an address forgotten since among them: each one's number and the
    /// bytes its picture takes.
    running: Vec<(u64, u64)>,
    /// How many decodings have started.
    started: u64,
    /// The windows whose pictures wait for a running decoding to end.
    held_back: Vec<ViewportId>,
}

impl State {
    /// Whether a picture that takes `bytes` may start decoding now: fewer than
    /// [`DECODED_AT_ONCE`] run, and with it they take at most [`PICTURE_MAX_BYTES`] together. One
    /// alone may always start.
    fn admits(&self, bytes: u64) -> bool {
        let taken: u64 = self.running.iter().map(|(_, taken)| taken).sum();
        self.running.is_empty()
            || (self.running.len() < DECODED_AT_ONCE
                && taken.saturating_add(bytes) <= PICTURE_MAX_BYTES)
    }
}

fn lock(state: &Mutex<State>) -> MutexGuard<'_, State> {
    state.lock().unwrap_or_else(PoisonError::into_inner)
}

/// One running decoding. Its end, a panic of the decoder too, writes the outcome, makes room for
/// the next picture and wakes the windows that wait.
struct Decoding {
    state: Arc<Mutex<State>>,
    ctx: Context,
    uri: String,
    number: u64,
    outcome: Entry,
}

impl Decoding {
    fn finish(mut self, picture: Option<Result<ColorImage, PictureError>>) {
        self.outcome = match picture {
            Some(Ok(picture)) => Entry::Ready(Arc::new(picture)),
            Some(Err(error)) => Entry::Failed(error.to_string()),
            None => Entry::Unsupported,
        };
    }
}

impl Drop for Decoding {
    fn drop(&mut self) {
        let mut state = lock(&self.state);
        state.running.retain(|(number, _)| *number != self.number);
        let mut waiting = std::mem::take(&mut state.held_back);
        // An address forgotten while it decoded stays forgotten, or waits for its new bytes.
        if let Some(slot) = state.entries.get_mut(&self.uri)
            && let Entry::Pending(pending, windows) = slot
            && *pending == self.number
        {
            waiting.append(windows);
            *slot = std::mem::replace(&mut self.outcome, Entry::Failed(String::new()));
        }
        drop(state);
        // Apart from the UI thread egui knows no window but the first.
        for window in waiting {
            self.ctx.request_repaint_of(window);
        }
    }
}

#[derive(Default)]
struct PictureLoader {
    state: Arc<Mutex<State>>,
}

impl PictureLoader {
    /// Decodes `bytes` for `uri`, on a thread of its own on the desktop and in the browser on the
    /// web, and wakes the windows that asked when it is done. While as many pictures decode as
    /// may, it only notes that the window waits: the window asks again when one of them ends.
    /// `host` decodes the bytes when they are in none of the loader's formats.
    fn decode(
        &self,
        ctx: &Context,
        uri: &str,
        (bytes, media_type): (egui::load::Bytes, Option<String>),
        host: Option<HostDecoder>,
    ) {
        // In a web page the browser alone knows the size; a refused picture takes nothing.
        #[cfg(not(target_arch = "wasm32"))]
        let taken = open(&bytes).map_or(0, |(_, taken)| taken);
        #[cfg(target_arch = "wasm32")]
        let taken = 0;
        let window = ctx.viewport_id();
        let mut state = lock(&self.state);
        if !state.admits(taken) {
            if !state.held_back.contains(&window) {
                state.held_back.push(window);
            }
            return;
        }
        let number = state.started;
        state.started += 1;
        state.running.push((number, taken));
        let entry = Entry::Pending(number, vec![window]);
        state.entries.insert(uri.to_owned(), entry);
        drop(state);
        let decoding = Decoding {
            state: Arc::clone(&self.state),
            ctx: ctx.clone(),
            uri: uri.to_owned(),
            number,
            outcome: Entry::Failed("the decoder stopped".to_owned()),
        };
        // A larger texture stops the application.
        let holds = ctx.input(|input| input.max_texture_side);
        let max_side =
            u32::try_from(holds).map_or(PICTURE_MAX_SIDE, |side| side.clamp(1, PICTURE_MAX_SIDE));
        let address = uri.to_owned();
        let by_host = move |host: &HostDecoder, bytes: &[u8]| {
            let source = PictureSource {
                uri: &address,
                media_type: media_type.as_deref(),
                bytes,
                max_side,
            };
            decode_by(host, &source)
        };
        #[cfg(not(target_arch = "wasm32"))]
        {
            let spawned = std::thread::Builder::new()
                .name("rusty-components picture decoding".to_owned())
                .spawn(move || {
                    decoding.finish(match &host {
                        Some(host) => by_host(host, &bytes),
                        None => Some(decode_within(&bytes, max_side)),
                    });
                });
            if let Err(error) = spawned {
                let failed = Entry::Failed(error.to_string());
                lock(&self.state).entries.insert(uri.to_owned(), failed);
            }
        }
        #[cfg(target_arch = "wasm32")]
        wasm_bindgen_futures::spawn_local(async move {
            decoding.finish(match &host {
                Some(host) => by_host(host, &bytes),
                None => Some(web::decode(&bytes, max_side).await),
            });
        });
    }
}

/// The address without the number egui puts after a `#`, the frame of a GIF or WebP.
fn without_frame(uri: &str) -> Option<&str> {
    egui::decode_animated_image_uri(uri)
        .ok()
        .map(|(plain, _frame)| plain)
}

/// The bytes of `uri`. A number after a `#` may be a frame egui adds, whose picture is the address
/// before it, or part of the host's own address: egui numbers what is named a GIF or WebP, and
/// bytes it knows to be one, so any other address is asked for as given first.
fn bytes_of(ctx: &Context, uri: &str) -> BytesLoadResult {
    let Some(plain) = without_frame(uri) else {
        return ctx.try_load_bytes(uri);
    };
    let framed = ["gif", "webp"]
        .iter()
        .any(|kind| egui::load::has_extension(plain, kind));
    let (first, second) = if framed { (plain, uri) } else { (uri, plain) };
    ctx.try_load_bytes(first)
        .or_else(|_| ctx.try_load_bytes(second))
}

impl ImageLoader for PictureLoader {
    fn id(&self) -> &'static str {
        ID
    }

    fn load(&self, ctx: &Context, uri: &str, _size_hint: SizeHint) -> ImageLoadResult {
        let window = ctx.viewport_id();
        {
            let entries = &mut lock(&self.state).entries;
            match entries.remove(uri) {
                Some(Entry::Pending(number, mut windows)) => {
                    if !windows.contains(&window) {
                        windows.push(window);
                    }
                    entries.insert(uri.to_owned(), Entry::Pending(number, windows));
                    return Ok(ImagePoll::Pending { size: None });
                }
                // The texture made of it holds the pixels from now on: none stay here.
                Some(Entry::Ready(image)) => return Ok(ImagePoll::Ready { image }),
                Some(Entry::Failed(error)) => {
                    entries.insert(uri.to_owned(), Entry::Failed(error.clone()));
                    return Err(LoadError::Loading(error));
                }
                Some(Entry::Unsupported) => {
                    entries.insert(uri.to_owned(), Entry::Unsupported);
                    return Err(LoadError::NotSupported);
                }
                None => {}
            }
        }
        // An address without bytes may be another image loader's own, which egui asks only then.
        let bytes = bytes_of(ctx, uri);
        if matches!(bytes, Err(LoadError::NoMatchingBytesLoader)) {
            return Err(LoadError::NotSupported);
        }
        match bytes? {
            BytesPoll::Pending { size } => Ok(ImagePoll::Pending { size }),
            BytesPoll::Ready { bytes, mime, .. } => {
                let host = if format_of(&bytes).is_none() {
                    // Other loaders may take what this one does not decode (SVG, say).
                    Some(host_decoder(ctx).ok_or(LoadError::NotSupported)?)
                } else {
                    None
                };
                self.decode(ctx, uri, (bytes, mime), host);
                Ok(ImagePoll::Pending { size: None })
            }
        }
    }

    fn forget(&self, uri: &str) {
        let is_picture = |kept: &str| [Some(kept), without_frame(kept)].contains(&Some(uri));
        lock(&self.state)
            .entries
            .retain(|kept, _| !is_picture(kept));
    }

    fn forget_all(&self) {
        lock(&self.state).entries.clear();
    }

    fn byte_size(&self) -> usize {
        lock(&self.state)
            .entries
            .values()
            .map(|entry| match entry {
                Entry::Ready(image) => size_of_val(image.pixels()),
                Entry::Pending(..) | Entry::Failed(_) | Entry::Unsupported => 0,
            })
            .sum()
    }

    fn has_pending(&self) -> bool {
        lock(&self.state)
            .entries
            .values()
            .any(|entry| matches!(entry, Entry::Pending(..)))
    }
}

/// Installs the picture loader on `ctx`, once however often it is called: `egui::Image` and the
/// widgets that show pictures then decode what [`decode_picture`] does from any address egui's
/// bytes loaders serve (RC-PICTURE-LOADER-1.3).
pub fn install_picture_loader(ctx: &Context) {
    if !ctx.is_loader_installed(ID) {
        ctx.add_image_loader(Arc::new(PictureLoader::default()));
    }
}

/// Installs the [picture loader](install_picture_loader) with a decoder of the host's for the
/// formats it does not know, such as SVG or a preview the host makes of another file. `decode` is
/// asked once for each address, on the thread that decodes it (in a web page between two frames),
/// and answers `None` for bytes it does not read either: those stay with the other loaders. The
/// newest decoder of a context replaces the one before (RC-PICTURE-LOADER-1.5).
///
/// ```no_run
/// # fn preview_png(_: &[u8]) -> Result<Vec<u8>, String> { Err(String::new()) }
/// # fn start(ctx: &egui::Context) {
/// use rusty_components::{PictureError, decode_picture, install_picture_decoder};
///
/// install_picture_decoder(ctx, |source| {
///     source.bytes.starts_with(b"<svg").then(|| {
///         let png = preview_png(source.bytes).map_err(PictureError::Damaged)?;
///         decode_picture(&png)
///     })
/// });
/// # }
/// ```
pub fn install_picture_decoder(
    ctx: &Context,
    decode: impl Fn(&PictureSource<'_>) -> Option<Result<ColorImage, PictureError>>
    + Send
    + Sync
    + 'static,
) {
    let decode: HostDecoder = Arc::new(decode);
    crate::common::memory::store(ctx, Id::unique(ID), decode);
    install_picture_loader(ctx);
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{ImageEncoder as _, Rgba, RgbaImage};

    fn sample(width: u32, height: u32) -> RgbaImage {
        RgbaImage::from_fn(width, height, |x, _| {
            if x == 0 {
                Rgba([200, 40, 20, 255])
            } else {
                Rgba([20, 40, 200, 255])
            }
        })
    }

    fn encode(picture: &RgbaImage, format: ImageFormat) -> Vec<u8> {
        let mut bytes = Cursor::new(Vec::new());
        if format == ImageFormat::WebP {
            image::codecs::webp::WebPEncoder::new_lossless(&mut bytes)
                .write_image(
                    picture.as_raw(),
                    picture.width(),
                    picture.height(),
                    image::ExtendedColorType::Rgba8,
                )
                .expect("encodes");
        } else {
            DynamicImage::ImageRgba8(picture.clone())
                .to_rgb8()
                .write_to(&mut bytes, format)
                .expect("encodes");
        }
        bytes.into_inner()
    }

    /// A BMP whose header states `width` by `height` pixels and that holds none of them.
    fn bmp_header(width: u32, height: u32) -> Vec<u8> {
        let mut bytes = b"BM".to_vec();
        bytes.extend(54_u32.to_le_bytes()); // file size, as stated
        bytes.extend([0; 4]);
        bytes.extend(54_u32.to_le_bytes()); // pixel data offset
        bytes.extend(40_u32.to_le_bytes()); // BITMAPINFOHEADER
        bytes.extend(width.to_le_bytes());
        bytes.extend(height.to_le_bytes());
        bytes.extend(1_u16.to_le_bytes());
        bytes.extend(24_u16.to_le_bytes());
        bytes.extend([0; 24]);
        bytes
    }

    // RC-PICTURE-LOADER-1.1: every format decodes to its size and colours.
    #[test]
    fn each_format_decodes() {
        for format in [
            ImageFormat::Png,
            ImageFormat::Jpeg,
            ImageFormat::Gif,
            ImageFormat::Bmp,
            ImageFormat::WebP,
        ] {
            let picture = decode_picture(&encode(&sample(16, 8), format))
                .unwrap_or_else(|error| panic!("{format:?}: {error}"));
            assert_eq!(picture.resolution(), [16, 8], "{format:?}");
            let right = picture.pixels()[15];
            assert!(
                right.b() > 150 && right.r() < 80,
                "{format:?} keeps the colours: {right:?}"
            );
        }
        assert_eq!(
            decode_picture(b"<svg xmlns='http://www.w3.org/2000/svg'/>"),
            Err(PictureError::Unsupported)
        );
    }

    // RC-PICTURE-LOADER-1.2: a picture that states more than 512 MiB is refused unread; one longer
    // than a texture holds is scaled down.
    #[test]
    fn large_pictures_are_refused_or_scaled() {
        assert_eq!(
            decode_picture(&bmp_header(12_000, 12_000)),
            Err(PictureError::TooLarge {
                width: 12_000,
                height: 12_000
            })
        );
        let long = decode_picture(&encode(&sample(PICTURE_MAX_SIDE + 16, 2), ImageFormat::Png))
            .expect("decodes");
        assert_eq!(long.resolution()[0], PICTURE_MAX_SIDE as usize);
        assert!(long.resolution()[1] >= 1);
    }

    /// A picture of 3 by 2 in a format of this test's, which no loader knows.
    fn install_test_decoder(ctx: &Context) {
        install_picture_decoder(ctx, |source| {
            if source.media_type == Some("text/plain") || !source.bytes.starts_with(b"mine") {
                return None;
            }
            Some(if source.bytes.ends_with(b"torn") {
                Err(PictureError::Damaged("torn".to_owned()))
            } else {
                Ok(ColorImage::filled([300, 200], egui::Color32::RED))
            })
        });
    }

    /// What an address comes to: a picture, a failure, or `None` for the other loaders to take.
    fn outcome(
        ctx: &Context,
        loader: &PictureLoader,
        uri: &str,
    ) -> Option<Result<[usize; 2], String>> {
        let started = std::time::Instant::now();
        while started.elapsed().as_secs() < 30 {
            match loader.load(ctx, uri, SizeHint::default()) {
                Ok(ImagePoll::Ready { image }) => return Some(Ok(image.resolution())),
                Ok(ImagePoll::Pending { .. }) => std::thread::yield_now(),
                Err(LoadError::Loading(error)) => return Some(Err(error)),
                Err(_) => return None,
            }
        }
        Some(Err("never decoded".to_owned()))
    }

    // RC-PICTURE-LOADER-1.5: the host's decoder reads what the loader does not, within the bounds of
    // every picture; bytes neither reads stay with the other loaders.
    #[test]
    fn the_host_decodes_its_own_formats() {
        let ctx = Context::default();
        ctx.input_mut(|input| input.max_texture_side = 150);
        let loader = PictureLoader::default();
        ctx.include_bytes("bytes://mine", b"mine".to_vec());
        assert_eq!(
            outcome(&ctx, &loader, "bytes://mine"),
            None,
            "no decoder yet"
        );
        install_test_decoder(&ctx);
        assert!(ctx.is_loader_installed(ID));
        assert_eq!(outcome(&ctx, &loader, "bytes://mine"), Some(Ok([150, 100])));
        ctx.include_bytes("bytes://torn", b"mine torn".to_vec());
        let torn = outcome(&ctx, &loader, "bytes://torn").and_then(Result::err);
        assert!(torn.is_some_and(|error| error.contains("torn")));
        ctx.include_bytes("bytes://other", b"other".to_vec());
        for _ in 0..2 {
            assert_eq!(outcome(&ctx, &loader, "bytes://other"), None);
        }
        assert!(!loader.has_pending());
        // Its own formats stay the loader's.
        ctx.include_bytes("bytes://dot.png", png(4, 4));
        assert_eq!(outcome(&ctx, &loader, "bytes://dot.png"), Some(Ok([4, 4])));
    }

    // RC-PICTURE-LOADER-1.4: with `picture-formats` TIFF, PNM and TGA decode to their size and
    // colours, and without it they are left to others.
    #[cfg(feature = "picture-formats")]
    #[test]
    fn more_formats_decode_with_their_feature() {
        for format in [ImageFormat::Tiff, ImageFormat::Pnm, ImageFormat::Tga] {
            let picture = decode_picture(&encode(&sample(16, 8), format))
                .unwrap_or_else(|error| panic!("{format:?}: {error}"));
            assert_eq!(picture.resolution(), [16, 8], "{format:?}");
            assert_eq!(
                picture.pixels()[15],
                egui::Color32::from_rgb(20, 40, 200),
                "{format:?}"
            );
        }
        // Run-length encoded greys, as `image` writes no such file: a run of four.
        let mut grey = vec![0, 0, 11, 0, 0, 0, 0, 0, 0, 0, 0, 0, 2, 0, 2, 0, 8, 0];
        grey.extend([0x83, 90]);
        let picture = decode_picture(&grey).expect("decodes");
        assert_eq!(picture.pixels(), [egui::Color32::from_gray(90); 4]);
    }

    // RC-PICTURE-LOADER-1.4: a TGA has no signature: text, zeros, a picture cut short and a header
    // with a field out of its range are none.
    #[cfg(feature = "picture-formats")]
    #[test]
    fn a_tga_is_told_by_its_whole_header() {
        let whole = encode(&sample(16, 8), ImageFormat::Tga);
        assert!(is_tga(&whole));
        let changed = |at: usize, to: u8| {
            let mut bytes = whole.clone();
            bytes[at] = to;
            bytes
        };
        // Greys that are not compressed, 2 by 2, with three of the four pixels.
        let mut cut_short = vec![0, 0, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 2, 0, 2, 0, 8, 0];
        cut_short.extend([90; 3]);
        for bytes in [
            b"A plain text that goes on for a while.".to_vec(),
            vec![0; 4096],
            cut_short,
            changed(1, 2),
            changed(2, 4),
            changed(5, 1),
            changed(12, 0),
            changed(16, 12),
            changed(17, 0x40),
        ] {
            assert_eq!(decode_picture(&bytes), Err(PictureError::Unsupported));
        }
    }

    fn loaded(ctx: &Context, uri: &str) -> Option<ImagePoll> {
        ctx.try_load_image(uri, SizeHint::default())
            .ok()
            .filter(|poll| matches!(poll, ImagePoll::Ready { .. }))
    }

    // RC-PICTURE-LOADER-1.3: installing twice leaves one loader, which decodes an address apart
    // from the UI thread and keeps no pixels once it handed them over.
    #[test]
    fn the_loader_installs_once_and_hands_its_pixels_over() {
        let ctx = Context::default();
        install_picture_loader(&ctx);
        install_picture_loader(&ctx);
        let count = ctx
            .loaders()
            .image
            .lock()
            .iter()
            .filter(|loader| loader.id() == ID)
            .count();
        assert_eq!(count, 1);
        ctx.include_bytes("bytes://dot.png", encode(&sample(4, 4), ImageFormat::Png));
        let first = ctx.try_load_image("bytes://dot.png", SizeHint::default());
        assert!(
            matches!(first, Ok(ImagePoll::Pending { .. })),
            "decodes apart"
        );
        let image = wait_for(&ctx, "bytes://dot.png").expect("the picture never decoded");
        assert_eq!(image.resolution(), [4, 4]);
        let held: usize = ctx
            .loaders()
            .image
            .lock()
            .iter()
            .filter(|loader| loader.id() == ID)
            .map(|loader| loader.byte_size())
            .sum();
        assert_eq!(held, 0, "the loader keeps no second copy");
    }

    /// An image loader with addresses of its own, which have no bytes.
    struct Drawn;

    impl ImageLoader for Drawn {
        fn id(&self) -> &'static str {
            "drawn"
        }

        fn load(&self, _ctx: &Context, uri: &str, _size_hint: SizeHint) -> ImageLoadResult {
            if uri != "drawn://dot" {
                return Err(LoadError::NotSupported);
            }
            let image = Arc::new(ColorImage::new([1, 1], vec![egui::Color32::RED]));
            Ok(ImagePoll::Ready { image })
        }

        fn forget(&self, _uri: &str) {}

        fn forget_all(&self) {}

        fn byte_size(&self) -> usize {
            0
        }
    }

    // RC-PICTURE-LOADER-1.3: an address without bytes goes on to the loaders installed before.
    #[test]
    fn an_address_of_another_loader_is_left_to_it() {
        let ctx = Context::default();
        ctx.add_image_loader(Arc::new(Drawn));
        install_picture_loader(&ctx);
        assert!(loaded(&ctx, "drawn://dot").is_some());
        assert!(loaded(&ctx, "drawn://none").is_none());
    }

    /// Asks for `uri` until its picture is ready.
    fn wait_for(ctx: &Context, uri: &str) -> Option<Arc<ColorImage>> {
        let started = std::time::Instant::now();
        while started.elapsed().as_secs() < 30 {
            match ctx.try_load_image(uri, SizeHint::default()) {
                Ok(ImagePoll::Ready { image }) => return Some(image),
                Ok(ImagePoll::Pending { .. }) => std::thread::yield_now(),
                Err(_) => return None,
            }
        }
        None
    }

    fn png(width: u32, height: u32) -> Vec<u8> {
        encode(&sample(width, height), ImageFormat::Png)
    }

    // RC-PICTURE-LOADER-1.2: the loader scales a picture down to what the renderer holds.
    #[test]
    fn a_picture_fits_the_renderers_textures() {
        let ctx = Context::default();
        install_picture_loader(&ctx);
        ctx.input_mut(|input| input.max_texture_side = 64);
        ctx.include_bytes("bytes://plan", png(100, 50));
        let image = wait_for(&ctx, "bytes://plan").expect("decodes");
        assert_eq!(image.resolution(), [64, 32]);
    }

    // RC-PICTURE-LOADER-1.1: a GIF whose header states a screen without pixels is damaged.
    #[test]
    fn a_picture_without_pixels_is_damaged() {
        let bytes = b"GIF89a\0\0\0\0\x80\0\0\xff\0\0\0\0\xff\x2c\0\0\0\0\x01\0\x01\0\0\x02\x02\x44\x01\0\x3b";
        assert!(matches!(
            decode_picture(bytes),
            Err(PictureError::Damaged(_))
        ));
    }

    // RC-PICTURE-LOADER-1.3: an address forgotten while it decodes and given new bytes shows the
    // new picture, whichever decoding ends first.
    #[test]
    fn an_address_given_new_bytes_shows_the_new_picture() {
        let ctx = Context::default();
        install_picture_loader(&ctx);
        ctx.input_mut(|input| input.max_texture_side = 4096);
        let uri = "bytes://avatar";
        ctx.include_bytes(uri, png(600, 4));
        assert!(loaded(&ctx, uri).is_none());
        ctx.forget_image(uri);
        ctx.include_bytes(uri, png(1500, 1500));
        let image = wait_for(&ctx, uri).expect("decodes");
        assert_eq!(image.resolution(), [1500, 1500]);
    }

    // RC-PICTURE-LOADER-1.3: the end of a decoding wakes every window that asked for the picture.
    #[test]
    fn a_decoding_wakes_the_windows_that_asked() {
        let ctx = Context::default();
        install_picture_loader(&ctx);
        let windows = [
            ViewportId::from_hash_of("one"),
            ViewportId::from_hash_of("two"),
        ];
        let draw = |asks: bool| {
            for viewport_id in windows {
                let info = egui::ViewportInfo::default();
                let input = egui::RawInput {
                    viewport_id,
                    viewports: std::iter::once((viewport_id, info)).collect(),
                    ..egui::RawInput::default()
                };
                let mut output = ctx.run_ui(input, |ui| {
                    if asks {
                        assert!(loaded(ui.ctx(), "bytes://p").is_none(), "still decodes");
                    }
                });
                output.textures_delta.clear();
            }
        };
        // egui wakes no window that already waits to be drawn, as in its first frames.
        for _ in 0..4 {
            draw(false);
        }
        let woken = Arc::new(Mutex::new(Vec::new()));
        let seen = Arc::clone(&woken);
        let ui_thread = std::thread::current().id();
        ctx.set_request_repaint_callback(move |info| {
            if std::thread::current().id() != ui_thread {
                let mut seen = seen.lock().unwrap_or_else(PoisonError::into_inner);
                seen.push(info.viewport_id);
            }
        });
        ctx.include_bytes("bytes://p", png(1500, 1500));
        draw(true);
        assert!(wait_for(&ctx, "bytes://p").is_some());
        let started = std::time::Instant::now();
        let all = |woken: &[ViewportId]| windows.iter().all(|window| woken.contains(window));
        while started.elapsed().as_secs() < 30
            && !all(&woken.lock().unwrap_or_else(PoisonError::into_inner))
        {
            std::thread::yield_now();
        }
        let woken = woken.lock().unwrap_or_else(PoisonError::into_inner);
        assert!(all(&woken), "{woken:?}");
    }

    // RC-PICTURE-LOADER-1.3: an address of the host's own that ends in a number loads as given;
    // the number egui gives a GIF's frames is no part of its address.
    #[test]
    fn numbered_addresses_load_as_given() {
        let ctx = Context::default();
        install_picture_loader(&ctx);
        ctx.include_bytes("bytes://photo", png(30, 3));
        ctx.include_bytes("bytes://photo#1", png(10, 1));
        ctx.include_bytes("bytes://photo#2", png(20, 2));
        for (uri, width) in [
            ("bytes://photo#1", 10),
            ("bytes://photo#2", 20),
            ("bytes://photo", 30),
        ] {
            let image = wait_for(&ctx, uri).expect("decodes");
            assert_eq!(image.resolution()[0], width, "{uri}");
        }
        ctx.include_bytes("bytes://a.gif", encode(&sample(8, 8), ImageFormat::Gif));
        let image = wait_for(&ctx, "bytes://a.gif#0").expect("decodes");
        assert_eq!(image.resolution(), [8, 8]);
        // Forgetting the picture forgets its frames.
        assert!(loaded(&ctx, "bytes://a.gif#0").is_none());
        ctx.forget_image("bytes://a.gif");
        ctx.include_bytes("bytes://a.gif", encode(&sample(4, 4), ImageFormat::Gif));
        let image = wait_for(&ctx, "bytes://a.gif#0").expect("decodes");
        assert_eq!(image.resolution(), [4, 4]);
    }

    // RC-PICTURE-LOADER-1.3: bytes that are no picture fail and stay failed; an address
    // forgotten since is read again.
    #[test]
    fn a_failed_picture_is_read_again_once_forgotten() {
        let ctx = Context::default();
        install_picture_loader(&ctx);
        let uri = "bytes://torn.png";
        let mut torn = encode(&sample(4, 4), ImageFormat::Png);
        torn.truncate(torn.len() / 2);
        ctx.include_bytes(uri, torn);
        let failed = |ctx: &Context| {
            let started = std::time::Instant::now();
            loop {
                match ctx.try_load_image(uri, SizeHint::default()) {
                    Ok(ImagePoll::Pending { .. }) if started.elapsed().as_secs() < 30 => {
                        std::thread::yield_now();
                    }
                    other => return other.is_err(),
                }
            }
        };
        assert!(failed(&ctx));
        assert!(failed(&ctx), "a failure is remembered");
        ctx.forget_image(uri);
        ctx.include_bytes(uri, encode(&sample(3, 3), ImageFormat::Png));
        let image = wait_for(&ctx, uri).expect("the picture never decoded");
        assert_eq!(image.resolution(), [3, 3]);
    }

    // RC-PICTURE-LOADER-1.3: a page of pictures decodes at most four at a time, and every picture
    // comes.
    #[test]
    fn at_most_four_pictures_decode_at_a_time() {
        let ctx = Context::default();
        let loader = PictureLoader::default();
        let mut left: Vec<String> = (0..20).map(|n| format!("bytes://photo-{n}")).collect();
        for uri in &left {
            ctx.include_bytes(uri.clone(), png(300, 300));
        }
        let started = std::time::Instant::now();
        let mut most = 0;
        while !left.is_empty() && started.elapsed().as_secs() < 30 {
            left.retain(|uri| {
                let poll = loader.load(&ctx, uri, SizeHint::default());
                assert!(poll.is_ok(), "{uri} fails");
                most = most.max(lock(&loader.state).running.len());
                !matches!(poll, Ok(ImagePoll::Ready { .. }))
            });
            std::thread::yield_now();
        }
        assert!(left.is_empty(), "{left:?} never decoded");
        assert!((1..=4).contains(&most), "{most} decoded at once");
    }

    // RC-PICTURE-LOADER-1.3: the pictures decoding together take no more than one picture may;
    // one alone always starts.
    #[test]
    fn pictures_decode_together_within_the_bound_of_one() {
        let half = PICTURE_MAX_BYTES / 2;
        let mut state = State::default();
        assert!(state.admits(PICTURE_MAX_BYTES), "one alone starts");
        state.running.push((0, half));
        assert!(state.admits(half));
        assert!(!state.admits(half + 1));
        state.running.extend([(1, 0), (2, 0), (3, 0)]);
        assert!(!state.admits(0), "a fifth waits");
        // What a picture takes is read from its header alone.
        let taken = |bytes: &[u8]| open(bytes).map(|(_, taken)| taken);
        assert_eq!(taken(&bmp_header(5_000, 5_000)), Ok(100_000_000));
    }

    // RC-PICTURE-LOADER-1.3: a decoder that stops without a result fails its picture, makes room
    // for the next one and wakes the window that waits for its turn.
    #[test]
    fn a_decoder_that_stops_fails_its_picture() {
        let ctx = Context::default();
        let loader = PictureLoader::default();
        let uri = "bytes://photo";
        {
            let mut state = lock(&loader.state);
            state.running.push((7, PICTURE_MAX_BYTES));
            let entry = Entry::Pending(7, vec![ViewportId::ROOT]);
            state.entries.insert(uri.to_owned(), entry);
        }
        ctx.include_bytes("bytes://next", png(4, 4));
        let next = loader.load(&ctx, "bytes://next", SizeHint::default());
        assert!(matches!(next, Ok(ImagePoll::Pending { .. })));
        assert_eq!(lock(&loader.state).held_back, [ViewportId::ROOT]);
        assert_eq!(lock(&loader.state).started, 0, "the next one waits");
        drop(Decoding {
            state: Arc::clone(&loader.state),
            ctx: ctx.clone(),
            uri: uri.to_owned(),
            number: 7,
            outcome: Entry::Failed("the decoder stopped".to_owned()),
        });
        assert_eq!(lock(&loader.state).held_back, Vec::<ViewportId>::new());
        assert!(matches!(
            loader.load(&ctx, uri, SizeHint::default()),
            Err(LoadError::Loading(reason)) if reason == "the decoder stopped"
        ));
        let next = loader.load(&ctx, "bytes://next", SizeHint::default());
        assert!(matches!(next, Ok(ImagePoll::Pending { .. })));
        assert_eq!(lock(&loader.state).started, 1, "now it decodes");
    }
}

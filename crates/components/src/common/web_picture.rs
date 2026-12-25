//! Pictures decoded by the browser, in a web page: the picture loader (RC-PICTURE-LOADER-1.3) and
//! the pictures pasted in a composer (RC-MESSAGE-COMPOSER-3.12) read their pixels here, so a web
//! build carries no picture decoders of its own.

use egui::ColorImage;
use wasm_bindgen::{JsCast as _, JsValue};
use wasm_bindgen_futures::JsFuture;
use web_sys::{Blob, ImageBitmap, OffscreenCanvas, OffscreenCanvasRenderingContext2d};

/// Starts decoding `blob` at once, turned as its orientation says (the browser's default), and
/// gives the future of its bitmap. The caller closes the bitmap.
pub(crate) fn decode(
    blob: &Blob,
) -> Result<impl Future<Output = Result<ImageBitmap, JsValue>> + use<>, JsValue> {
    let window = web_sys::window().ok_or_else(|| JsValue::from_str("no window"))?;
    let decoding = window.create_image_bitmap_with_blob(blob)?;
    Ok(async move { JsFuture::from(decoding).await?.dyn_into::<ImageBitmap>() })
}

/// The pixels of `bitmap`, drawn at `width` by `height`.
pub(crate) fn read_pixels(
    bitmap: &ImageBitmap,
    [width, height]: [u32; 2],
) -> Result<ColorImage, JsValue> {
    let canvas = OffscreenCanvas::new(width, height)?;
    let context = canvas
        .get_context("2d")?
        .ok_or_else(|| JsValue::from_str("no 2d context"))?
        .dyn_into::<OffscreenCanvasRenderingContext2d>()?;
    let [across, down] = [f64::from(width), f64::from(height)];
    context.draw_image_with_image_bitmap_and_dw_and_dh(bitmap, 0.0, 0.0, across, down)?;
    let image = context.get_image_data(0.0, 0.0, across, down)?;
    let size = [width as usize, height as usize];
    Ok(ColorImage::from_rgba_unmultiplied(size, &image.data()))
}

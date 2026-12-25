//! Pictures pasted in a web page (RC-MESSAGE-COMPOSER-3.12). eframe hands egui only a paste's
//! text, so a composer that accepts files listens to the page's pastes itself, decodes their
//! images in the browser and passes the pixels to the focused draft as egui would pass
//! `Event::PasteImage` on the desktop. Elsewhere nothing is listened to.

#[cfg(not(target_arch = "wasm32"))]
use std::sync::Arc;

#[cfg(not(target_arch = "wasm32"))]
use egui::{ColorImage, Context};

/// Starts listening to the page's pastes once for `ctx`.
#[cfg(not(target_arch = "wasm32"))]
pub(super) fn install(_ctx: &Context) {}

/// The pictures pasted in the last second, taken out of the queue.
#[cfg(not(target_arch = "wasm32"))]
pub(super) fn take(_ctx: &Context) -> Vec<Arc<ColorImage>> {
    Vec::new()
}

#[cfg(target_arch = "wasm32")]
pub(super) use web::{install, take};

#[cfg(target_arch = "wasm32")]
mod web {
    use std::sync::{Arc, Mutex};

    use egui::{ColorImage, Context, Id};
    use wasm_bindgen::{JsCast, JsValue, closure::Closure};
    use web_sys::{
        AddEventListenerOptions, ClipboardEvent, ImageBitmap, OffscreenCanvas,
        OffscreenCanvasRenderingContext2d,
    };

    use crate::common::memory;

    /// A paste older than this when a composer looks is left alone: it went somewhere else.
    const FRESH: f64 = 1.0;

    type Queue = Arc<Mutex<Vec<(f64, Arc<ColorImage>)>>>;

    fn queue_id() -> Id {
        Id::unique("rusty-components-web-pasted-images")
    }

    pub(in super::super) fn install(ctx: &Context) {
        if memory::load::<Queue>(ctx, queue_id()).is_some() {
            return;
        }
        let queue = Queue::default();
        memory::store(ctx, queue_id(), Arc::clone(&queue));
        let Some(window) = web_sys::window() else {
            return;
        };
        let listener_ctx = ctx.clone();
        let listener = Closure::<dyn FnMut(ClipboardEvent)>::new(move |event: ClipboardEvent| {
            pasted(&listener_ctx, &queue, &event);
        });
        let options = AddEventListenerOptions::new();
        // Capture: eframe stops the paste's propagation at the document.
        options.set_capture(true);
        if window
            .add_event_listener_with_callback_and_add_event_listener_options(
                "paste",
                listener.as_ref().unchecked_ref(),
                &options,
            )
            .is_ok()
        {
            // The listener lives as long as the page, as eframe's own do.
            listener.forget();
        }
    }

    /// Decodes the image files of a paste into egui pixels while an egui widget has the focus.
    /// A paste with text is text, as egui-winit reads the clipboard's text before its image.
    fn pasted(ctx: &Context, queue: &Queue, event: &ClipboardEvent) {
        let Some(data) = event.clipboard_data() else {
            return;
        };
        let has_text = data
            .get_data("text/plain")
            .is_ok_and(|text| !text.trim().is_empty());
        if has_text || ctx.memory(|memory| memory.focused().is_none()) {
            return;
        }
        let Some(files) = data.files() else {
            return;
        };
        let Some(window) = web_sys::window() else {
            return;
        };
        // Every picture decodes at once; they arrive together, in the paste's order.
        let decoding: Vec<_> = (0..files.length())
            .filter_map(|index| files.item(index))
            .filter(|file| file.type_().starts_with("image/"))
            .filter_map(|file| window.create_image_bitmap_with_blob(&file).ok())
            .collect();
        if decoding.is_empty() {
            return;
        }
        let ctx = ctx.clone();
        let queue = Arc::clone(queue);
        wasm_bindgen_futures::spawn_local(async move {
            let mut pictures = Vec::new();
            for promise in decoding {
                let Ok(bitmap) = wasm_bindgen_futures::JsFuture::from(promise).await else {
                    continue;
                };
                let Ok(bitmap) = bitmap.dyn_into::<ImageBitmap>() else {
                    continue;
                };
                pictures.extend(read_pixels(&bitmap));
                bitmap.close();
            }
            let now = ctx.input(|input| input.time);
            if let Ok(mut queue) = queue.lock() {
                queue.extend(pictures.into_iter().map(|pixels| (now, Arc::new(pixels))));
            }
            ctx.request_repaint();
        });
    }

    fn read_pixels(bitmap: &ImageBitmap) -> Result<ColorImage, JsValue> {
        let (width, height) = (bitmap.width(), bitmap.height());
        let canvas = OffscreenCanvas::new(width, height)?;
        let context = canvas
            .get_context("2d")?
            .ok_or_else(|| JsValue::from_str("no 2d context"))?
            .dyn_into::<OffscreenCanvasRenderingContext2d>()?;
        context.draw_image_with_image_bitmap(bitmap, 0.0, 0.0)?;
        let image = context.get_image_data(0.0, 0.0, f64::from(width), f64::from(height))?;
        let size = [width as usize, height as usize];
        Ok(ColorImage::from_rgba_unmultiplied(size, &image.data()))
    }

    pub(in super::super) fn take(ctx: &Context) -> Vec<Arc<ColorImage>> {
        let Some(queue) = memory::load::<Queue>(ctx, queue_id()) else {
            return Vec::new();
        };
        let now = ctx.input(|input| input.time);
        let Ok(mut queue) = queue.lock() else {
            return Vec::new();
        };
        queue
            .drain(..)
            .filter(|(at, _)| now - *at <= FRESH)
            .map(|(_, pixels)| pixels)
            .collect()
    }
}

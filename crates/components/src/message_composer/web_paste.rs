//! Pictures pasted in a web page (RC-MESSAGE-COMPOSER-3.12). eframe hands egui only a paste's
//! text, so a composer that accepts files listens to the page's pastes itself, decodes their
//! images in the browser and passes the pixels to the focused draft as egui would pass
//! `Event::PasteImage` on the desktop. For one that asks for the original files
//! (RC-MESSAGE-COMPOSER-3.13) it passes the browser's own files on. Elsewhere nothing is listened
//! to.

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
    use std::path::{Path, PathBuf};
    use std::pin::Pin;
    use std::sync::{Arc, Mutex};

    use egui::{ColorImage, Context, DroppedFile, Id};
    use wasm_bindgen::{JsCast as _, closure::Closure};
    use wasm_bindgen_futures::JsFuture;
    use web_sys::js_sys::Uint8Array;
    use web_sys::{AddEventListenerOptions, ClipboardEvent, File};

    use super::super::file_pastes;
    use crate::ChatFile;
    use crate::common::{memory, web_picture};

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
            if !handed_on(&listener_ctx, &event) {
                pasted(&listener_ctx, &queue, &event);
            }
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

    /// Hands the files of a paste, as the browser gave them, to a composer in focus that asks for
    /// them, and keeps the paste from eframe and the page: the files' text alternative would go in
    /// too. The files are taken now, since the browser empties the event once it returns.
    fn handed_on(ctx: &Context, event: &ClipboardEvent) -> bool {
        if event.default_prevented() || !file_pastes::wants_originals(ctx) {
            return false;
        }
        let Some(files) = event.clipboard_data().and_then(|data| data.files()) else {
            return false;
        };
        let files: Vec<ChatFile> = (0..files.length())
            .filter_map(|index| files.item(index))
            .map(original)
            .collect();
        if !file_pastes::paste_files(ctx, files) {
            return false;
        }
        event.prevent_default();
        event.stop_immediate_propagation();
        true
    }

    /// A file of the browser as one a host reads as it reads a dropped one, with the browser's own
    /// handle as its data.
    fn original(file: File) -> ChatFile {
        let (name, media_type) = (file.name(), file.type_());
        let name = file_pastes::file_name(&name, &media_type);
        let handle = PastedFile {
            path: PathBuf::from(&name),
            file: file.clone(),
        };
        ChatFile {
            dropped: Some(Arc::new(handle)),
            ..ChatFile::new(name)
                .media_type(media_type)
                .size(file.size() as u64)
                .data(Arc::new(file))
        }
    }

    /// A pasted file, read as egui reads a dropped one.
    #[derive(Debug)]
    struct PastedFile {
        path: PathBuf,
        file: File,
    }

    impl DroppedFile for PastedFile {
        fn path(&self) -> &Path {
            &self.path
        }

        fn bytes_async(&self) -> Pin<Box<dyn Future<Output = Result<Vec<u8>, String>> + '_>> {
            Box::pin(async {
                let read = JsFuture::from(self.file.array_buffer()).await;
                read.map(|buffer| Uint8Array::new(&buffer).to_vec())
                    .map_err(|error| format!("{error:?}"))
            })
        }

        fn web_file(&self) -> Option<&File> {
            Some(&self.file)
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
        // Every picture decodes at once; they arrive together, in the paste's order.
        let decoding: Vec<_> = (0..files.length())
            .filter_map(|index| files.item(index))
            .filter(|file| file.type_().starts_with("image/"))
            .filter_map(|file| web_picture::decode(&file).ok())
            .collect();
        if decoding.is_empty() {
            return;
        }
        let ctx = ctx.clone();
        let queue = Arc::clone(queue);
        wasm_bindgen_futures::spawn_local(async move {
            let mut pictures = Vec::new();
            for picture in decoding {
                let Ok(bitmap) = picture.await else {
                    continue;
                };
                let size = [bitmap.width(), bitmap.height()];
                pictures.extend(web_picture::read_pixels(&bitmap, size));
                bitmap.close();
            }
            let now = ctx.input(|input| input.time);
            if let Ok(mut queue) = queue.lock() {
                queue.extend(pictures.into_iter().map(|pixels| (now, Arc::new(pixels))));
            }
            ctx.request_repaint();
        });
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

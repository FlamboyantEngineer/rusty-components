//! Giving back what a viewer holds once it is no longer shown: a host that keys a viewer by file
//! leaves one behind for each file it opened (RC-PDF-VIEWER-1.8).

use std::collections::HashMap;
use std::sync::{Mutex, Weak};

use egui::{Context, Id, Ui, ViewportId};

use super::{Inner, Shared};

/// The passes of its viewport a viewer may miss before it is released: about a second of drawing,
/// so a quick look at another tab opens nothing again.
pub(super) const HIDDEN_PASSES: u64 = 60;

/// The viewers holding an engine, and when each was last shown.
#[derive(Default)]
struct Viewers {
    shown: HashMap<Id, Shown>,
}

struct Shown {
    viewport: ViewportId,
    /// The viewport's own pass count: a window at rest draws no pass, and its viewer stays.
    pass: u64,
    inner: Weak<Mutex<Inner>>,
}

/// Notes that the viewer `id` is shown in this pass.
pub(super) fn mark_shown(ctx: &Context, id: Id, shared: &Shared) {
    let shown = Shown {
        viewport: ctx.viewport_id(),
        pass: ctx.cumulative_pass_nr(),
        inner: std::sync::Arc::downgrade(shared),
    };
    ctx.plugin_or_default::<Viewers>()
        .lock()
        .shown
        .insert(id, shown);
}

impl egui::Plugin for Viewers {
    fn debug_name(&self) -> &'static str {
        "rusty-components/pdf-viewers"
    }

    fn on_end_pass(&mut self, ui: &mut Ui) {
        if self.shown.is_empty() {
            return;
        }
        let ctx = ui.ctx();
        let (viewport, pass) = (ctx.viewport_id(), ctx.cumulative_pass_nr());
        self.shown.retain(|_, shown| {
            let hidden = if shown.viewport == viewport {
                pass.saturating_sub(shown.pass) > HIDDEN_PASSES
            } else {
                // Its window closed.
                ctx.input(|input| !input.raw.viewports.contains_key(&shown.viewport))
            };
            if !hidden {
                return true;
            }
            let Some(shared) = shown.inner.upgrade() else {
                return false;
            };
            // Held by a reader of the document's text on another thread: next pass.
            let Ok(mut inner) = shared.try_lock() else {
                return true;
            };
            inner.release();
            false
        });
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, PoisonError};

    use egui::RawInput;

    use super::*;
    use crate::pdf_viewer::{PdfStatus, PdfViewer, wakes::Wakes};

    /// One pass, with the viewer when `source` is given: its state and status.
    fn pass(
        ctx: &Context,
        source: Option<&Arc<[u8]>>,
        page: &mut usize,
    ) -> Option<(Shared, PdfStatus)> {
        let mut shown = None;
        let input = RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(800.0, 600.0),
            )),
            ..RawInput::default()
        };
        let mut output = ctx.run_ui(input, |ui| {
            if source.is_none() {
                return;
            }
            let viewer = PdfViewer::new("viewer", source).page(page);
            let id = ui.make_persistent_id(viewer.id_salt);
            let status = viewer.show(ui).status;
            shown = ui
                .data(|data| data.get_temp(id))
                .map(|state| (state, status));
        });
        output.textures_delta.clear();
        shown
    }

    /// Shows the viewer until its document is open and a page is drawn.
    fn settle(ctx: &Context, source: &Arc<[u8]>, page: &mut usize) -> Shared {
        let (start, wakes) = (std::time::Instant::now(), Wakes::of(ctx));
        loop {
            let (shared, status) = pass(ctx, Some(source), page).expect("the viewer is shown");
            let drawn = !shared
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .textures
                .is_empty();
            if drawn && status == PdfStatus::Open {
                return shared;
            }
            wakes.next(start, "the viewer did not settle");
        }
    }

    // RC-PDF-VIEWER-1.8: a viewer no longer shown gives back its engine, bitmaps and texts, and
    // shows its document again where the reader left it.
    #[test]
    fn rc_pdf_viewer_1_8_a_hidden_viewer_is_released() {
        let ctx = Context::default();
        let source: Arc<[u8]> =
            Arc::from(include_bytes!("../../../../labs/samples/seasonal-report.pdf").as_slice());
        let mut page = 0;
        settle(&ctx, &source, &mut page);
        page = 2;
        for _ in 0..3 {
            pass(&ctx, Some(&source), &mut page);
        }
        let shared = settle(&ctx, &source, &mut page);
        let lock = || shared.lock().unwrap_or_else(PoisonError::into_inner);
        let offset = lock().offset;
        assert!(offset.y > 0.0);
        for _ in 0..HIDDEN_PASSES {
            pass(&ctx, None, &mut page);
        }
        assert!(lock().engine.is_running(), "a short absence keeps it");
        pass(&ctx, None, &mut page);
        {
            let inner = lock();
            assert!(!inner.engine.is_running());
            assert!(inner.textures.is_empty());
            assert!(inner.texts.is_empty());
        }
        let (_, status) = pass(&ctx, Some(&source), &mut page).expect("the viewer is shown");
        assert_eq!(status, PdfStatus::Open);
        settle(&ctx, &source, &mut page);
        assert!(lock().engine.is_running());
        assert_eq!((page, lock().offset), (2, offset));
    }

    // RC-PDF-VIEWER-1.8: a viewer no longer shown lets the document's bytes go, and knows them
    // again when the host reads the file anew.
    #[test]
    fn rc_pdf_viewer_1_8_a_hidden_viewer_lets_the_bytes_go() {
        let ctx = Context::default();
        let read = || -> Arc<[u8]> {
            Arc::from(include_bytes!("../../../../labs/samples/seasonal-report.pdf").as_slice())
        };
        let source = read();
        let mut page = 0;
        settle(&ctx, &source, &mut page);
        page = 2;
        for _ in 0..3 {
            pass(&ctx, Some(&source), &mut page);
        }
        let shared = settle(&ctx, &source, &mut page);
        let lock = || shared.lock().unwrap_or_else(PoisonError::into_inner);
        let offset = lock().offset;
        for _ in 0..=HIDDEN_PASSES {
            pass(&ctx, None, &mut page);
        }
        // The worker frees its own hold as its thread ends.
        let start = std::time::Instant::now();
        while Arc::strong_count(&source) > 1 && start.elapsed().as_secs() < 30 {
            std::thread::yield_now();
        }
        assert_eq!(
            Arc::strong_count(&source),
            1,
            "only the host holds the bytes"
        );
        drop(source);
        let again = read();
        settle(&ctx, &again, &mut page);
        assert_eq!((page, lock().offset), (2, offset));
        // Other bytes are another document, which starts at its first page.
        for _ in 0..=HIDDEN_PASSES {
            pass(&ctx, None, &mut page);
        }
        let mut other = again.to_vec();
        other.push(b'\n');
        let lifetime = lock().lifetime;
        pass(&ctx, Some(&Arc::from(other)), &mut page);
        assert_eq!(lock().lifetime, lifetime + 1);
    }
}

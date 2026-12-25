//! A plain place that takes files: the host's own panel, list or canvas, sharing the page's
//! registry of file targets with the drop zone of [`crate::FileUpload`] and the composers
//! (RC-FILE-UPLOAD-4). ui-components has no such widget: a browser delivers a drop to the
//! element under the pointer, so any element there can take files.

use egui::{IdSalt, Rect, Response, Sense, Shape, Stroke, Ui};
use rusty_theme::Theme;

use super::{OfferedFile, paint_border, read_dropped};
use crate::common::{access::info_labeled, file_drop::is_file_target};

/// Wraps what `show` draws in a place that takes files dragged over the window or dropped on it.
///
/// Of the places on a page that take files, at most one takes a drag or a drop
/// (RC-FILE-UPLOAD-2.9): a zone takes part in that choice with every [`crate::FileUpload`] drop
/// zone and composer on the page. While files hover over it, it draws the drop zone's success
/// border and tint over and behind what it holds.
#[must_use = "call `show` to draw the zone"]
pub struct FileDropZone {
    id_salt: IdSalt,
    label: String,
    enabled: bool,
    accept_directory: bool,
}

impl FileDropZone {
    /// A zone, known across passes by `id_salt`.
    pub fn new(id_salt: impl std::hash::Hash + std::fmt::Debug) -> Self {
        Self {
            id_salt: IdSalt::new(id_salt),
            label: String::new(),
            enabled: true,
            accept_directory: false,
        }
    }

    /// The zone's accessible name (a group of that name).
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = label.into();
        self
    }

    /// A disabled zone takes no files and draws no outline. On by default.
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// Dropped folders are read for their files instead of being left out. Off by default.
    pub fn accept_directory(mut self, accept: bool) -> Self {
        self.accept_directory = accept;
        self
    }

    /// Draws `add_contents` in the zone, which spans the room they take.
    pub fn show<R>(
        self,
        ui: &mut Ui,
        add_contents: impl FnOnce(&mut Ui) -> R,
    ) -> FileDropResponse<R> {
        let enabled = self.enabled && ui.is_enabled();
        let background = ui.painter().add(Shape::Noop);
        let shown = ui.scope(add_contents);
        let rect = shown.response.rect;
        let id = ui.make_persistent_id(("rusty-file-drop-zone", &self.id_salt));
        // A hover sense: the zone is no Tab stop and takes no presses from what it holds.
        let response = ui.interact(rect, id, Sense::hover());
        info_labeled(&response, egui::Role::Group, enabled, &self.label);
        let (hovering, dropped_files) = ui.input(|input| {
            (
                !input.raw.hovered_files.is_empty(),
                input.raw.dropped_files.clone(),
            )
        });
        // Registered every pass, so that the choice between zones sees all of them.
        let target = enabled && is_file_target(ui, id, rect);
        let files_hovered = target && hovering;
        if files_hovered {
            paint_hover(ui, rect, background);
            ui.ctx().request_repaint();
        }
        let mut dropped = Vec::new();
        let mut read_failure = None;
        if target && !dropped_files.is_empty() {
            match read_dropped(&dropped_files, &[], self.accept_directory) {
                Ok(files) => dropped = files,
                Err(failure) => read_failure = Some(failure),
            }
        }
        FileDropResponse {
            inner: shown.inner,
            response,
            files_hovered,
            dropped,
            read_failure,
        }
    }
}

/// The drop zone's look while an acceptable drag is over it: the success border and tint
/// (RC-FILE-UPLOAD-2.8).
fn paint_hover(ui: &Ui, rect: Rect, background: egui::layers::ShapeIdx) {
    let theme = Theme::of(ui);
    let tokens = theme.tokens;
    let success = tokens.success.color();
    let radius = rusty_theme::radius(tokens.radius);
    ui.painter().set(
        background,
        Shape::rect_filled(rect, radius, theme.tint(success, tokens.tint_subtle)),
    );
    paint_border(ui, rect, radius, Stroke::new(1.0, success), false);
}

/// What a [`FileDropZone`] reports for a pass.
#[derive(Debug)]
#[must_use]
pub struct FileDropResponse<R> {
    /// What the contents returned.
    pub inner: R,
    /// The zone's whole rectangle.
    pub response: Response,
    /// Files are dragged over the window and this zone is the one that would take them.
    pub files_hovered: bool,
    /// The files dropped on this zone in this pass, with egui's handle of each; empty when they
    /// went elsewhere.
    pub dropped: Vec<OfferedFile>,
    /// Why a dropped folder could not be read.
    pub read_failure: Option<String>,
}

/// Whether one of the page's places that take files took this pass's drop: a [`FileDropZone`],
/// a [`crate::FileUpload`] drop zone or a composer. A window-level drop handler that runs after
/// the page is drawn leaves the drop alone when it is true (RC-FILE-UPLOAD-4.3).
pub fn file_drop_taken(ctx: &egui::Context) -> bool {
    crate::common::file_drop::drop_taken(ctx)
}

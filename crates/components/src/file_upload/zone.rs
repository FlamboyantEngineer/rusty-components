//! A plain place that takes files: the host's own panel, list or canvas, sharing the page's
//! registry of file targets with the drop zone of [`crate::FileUpload`] and the composers
//! (RC-FILE-UPLOAD-4). ui-components has no such widget: a browser delivers a drop to the
//! element under the pointer, so any element there can take files.

use crate::common::setters;
use egui::{IdSalt, Rect, Response, Sense, Shape, Stroke, Ui};
use rusty_theme::Theme;

use super::{OfferedFile, paint_border, read_dropped};
use crate::common::{
    access::info_labeled,
    file_drop::{is_file_target, is_pointed_file_target},
};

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
    report_folders: bool,
    only_when_pointed: bool,
}

impl FileDropZone {
    /// A zone, known across passes by `id_salt`.
    pub fn new(id_salt: impl std::hash::Hash + std::fmt::Debug) -> Self {
        Self {
            id_salt: IdSalt::new(id_salt),
            label: String::new(),
            enabled: true,
            accept_directory: false,
            report_folders: false,
            only_when_pointed: false,
        }
    }

    setters! {
        /// The zone's accessible name (a group of that name).
        label(label: impl Into<String>) = label.into();
        /// A disabled zone takes no files and draws no outline. On by default.
        enabled(enabled: bool) = enabled;
        /// Dropped folders are read for their files instead of being left out. Off by default.
        accept_directory(accept: bool) = accept;
        /// Dropped folders are handed over whole in [`FileDropResponse::folders`], unread, also
        /// where [`FileDropZone::accept_directory`] would read them. Off by default.
        report_folders(report: bool) = report;
        /// Takes files only under the pointer or, where the system reports none during a drag,
        /// when the zone was the last place pointed at. A drop meant for the rest of the window
        /// then goes to the window, also while this is the only zone in sight. Off by default.
        only_when_pointed(only: bool) = only;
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
        let target = enabled
            && if self.only_when_pointed {
                is_pointed_file_target(ui, id, rect)
            } else {
                is_file_target(ui, id, rect)
            };
        let files_hovered = target && hovering;
        if files_hovered {
            paint_hover(ui, rect, background);
            ui.ctx().request_repaint();
        }
        let mut dropped = Vec::new();
        let mut folders = Vec::new();
        let mut read_failure = None;
        if target && !dropped_files.is_empty() {
            let dropped_files = if self.report_folders {
                let (whole, files): (Vec<_>, Vec<_>) = dropped_files
                    .into_iter()
                    .partition(|entry| entry.path().is_dir());
                folders = whole;
                files
            } else {
                dropped_files
            };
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
            folders,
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
    /// The folders dropped on this zone in this pass, unread, when
    /// [`FileDropZone::report_folders`] asked for them; `path` of each says where it is. A browser
    /// does not tell a folder from a file: there it comes in `dropped`, and reading it fails.
    pub folders: Vec<egui::DroppedFileHandle>,
    /// Why a dropped folder could not be read.
    pub read_failure: Option<String>,
}

/// Whether one of the page's places that take files took this pass's drop: a [`FileDropZone`],
/// a [`crate::FileUpload`] drop zone, a composer or the window's [`crate::FileDropOverlay`]. A
/// window-level drop handler that runs after the page is drawn leaves the drop alone when it is
/// true (RC-FILE-UPLOAD-4.3).
pub fn file_drop_taken(ctx: &egui::Context) -> bool {
    crate::common::file_drop::drop_taken(ctx)
}

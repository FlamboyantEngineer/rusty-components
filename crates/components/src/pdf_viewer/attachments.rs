//! The files a document carries: read from its embedded files name tree and its file attachment
//! annotations when it opens, listed in the sidebar, pinned over the pages and opened in place of
//! the pages, PDFs and pictures by the viewer and every other file by the caller
//! (RC-PDF-VIEWER-12).

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Arc;

use egui::{
    Align, Context, CursorIcon, Id, Layout, Margin, Rect, Sense, Ui, UiBuilder, pos2, vec2,
};
use hayro::hayro_syntax::Pdf;
use hayro::hayro_syntax::object::dict::keys;
use hayro::hayro_syntax::object::{Array, Dict, Name, ObjectIdentifier, Stream};
use hayro::kurbo::{Affine, Point};
use rusty_theme::{Size, Theme};

use super::engine::Engine;
use super::navigation::text_string;
use super::{Inner, PdfViewer, strings};
use crate::common::access::Describe as _;
use crate::common::sort::OrderOnce as _;
use crate::feedback::{EmptyState, InlineError};
use crate::list_row::{List, ListRow};
use crate::zoom_control::{DEFAULT_ZOOM_LEVELS, ZoomControl};
use crate::zoom_view::ZoomView;
use crate::{Button, Glyph, LoadingRegion, Variant};

/// The most files read of a document, against a tree that lists its branches again and again.
const MAX_FILES: usize = 10_000;
/// The most nodes read of the embedded files name tree, and how deep it is followed.
const MAX_TREE_NODES: usize = 100_000;
const MAX_TREE_DEPTH: usize = 32;
/// The most annotations looked through for pins on one page.
const MAX_PAGE_ANNOTATIONS: usize = 5_000;

/// What a file is, from its name's extension (RC-PDF-VIEWER-12.1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PdfAttachmentKind {
    /// A PDF, which opens in a nested viewer.
    Pdf,
    /// A picture (PNG, JPEG, GIF, WebP, AVIF), which opens zoomable once the host's image loaders
    /// decode it.
    Image,
    /// A 3D model (STEP, IGES, STL, glTF, GLB), drawn by the caller.
    Model,
    /// Any other file, drawn by the caller.
    File,
}

/// One file the document carries (RC-PDF-VIEWER-12.1).
#[derive(Clone, Debug, PartialEq)]
pub struct PdfAttachment {
    /// The file's name, without folders.
    pub name: String,
    /// The document's description of it, empty when none.
    pub description: String,
    /// The page that pins it, zero-based; `None` for a file the catalog lists.
    pub page: Option<usize>,
    /// What it is, from its name.
    pub kind: PdfAttachmentKind,
    /// Its media type, from its name (`application/octet-stream` when unknown).
    pub media_type: &'static str,
    /// The pin's rectangle in the page's unturned points.
    pin: Option<Rect>,
    /// The embedded file stream holding its bytes.
    stream: ObjectIdentifier,
}

/// A file with its bytes, as the caller's reader and the host's save receive it.
#[derive(Clone, Debug, PartialEq)]
pub struct PdfAttachmentFile {
    /// The file.
    pub attachment: PdfAttachment,
    /// Its bytes, decoded from the document.
    pub bytes: Arc<[u8]>,
}

/// The extensions the viewer knows, with what they are and their media type.
const EXTENSIONS: [(&str, PdfAttachmentKind, &str); 14] = [
    ("pdf", PdfAttachmentKind::Pdf, "application/pdf"),
    ("png", PdfAttachmentKind::Image, "image/png"),
    ("jpg", PdfAttachmentKind::Image, "image/jpeg"),
    ("jpeg", PdfAttachmentKind::Image, "image/jpeg"),
    ("gif", PdfAttachmentKind::Image, "image/gif"),
    ("webp", PdfAttachmentKind::Image, "image/webp"),
    ("avif", PdfAttachmentKind::Image, "image/avif"),
    ("step", PdfAttachmentKind::Model, "model/step"),
    ("stp", PdfAttachmentKind::Model, "model/step"),
    ("iges", PdfAttachmentKind::Model, "model/iges"),
    ("igs", PdfAttachmentKind::Model, "model/iges"),
    ("stl", PdfAttachmentKind::Model, "model/stl"),
    ("glb", PdfAttachmentKind::Model, "model/gltf-binary"),
    ("gltf", PdfAttachmentKind::Model, "model/gltf+json"),
];

/// What a file named `name` is and its media type, from its extension, in any case.
pub(crate) fn classify(name: &str) -> (PdfAttachmentKind, &'static str) {
    let extension = name
        .rsplit_once('.')
        .map(|(_, extension)| extension.to_ascii_lowercase());
    EXTENSIONS
        .iter()
        .find(|(known, _, _)| extension.as_deref() == Some(*known))
        .map_or(
            (PdfAttachmentKind::File, "application/octet-stream"),
            |(_, kind, media)| (*kind, *media),
        )
}

/// The glyph of a kind of file, as the Attachments tab and the empty file view show it.
pub(crate) fn kind_glyph(kind: PdfAttachmentKind) -> Glyph {
    match kind {
        PdfAttachmentKind::Pdf => Glyph::DocumentPdf,
        PdfAttachmentKind::Image => Glyph::FileBadgeImage,
        PdfAttachmentKind::Model => Glyph::Document3dModel,
        PdfAttachmentKind::File => Glyph::Document,
    }
}

/// A file specification's name without folders, its description and its embedded file stream.
fn file_spec(spec: &Dict<'_>) -> Option<(String, String, ObjectIdentifier)> {
    let string = |key: &[u8]| {
        spec.get::<hayro::hayro_syntax::object::String<'_>>(key)
            .map(|value| text_string(value.as_bytes()))
    };
    let path = string(keys::UF).or_else(|| string(keys::F))?;
    let name = path
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or_default()
        .to_owned();
    let description = string(keys::DESC).unwrap_or_default();
    let files = spec.get::<Dict<'_>>(keys::EF)?;
    let stream = files
        .get::<Stream<'_>>(keys::F)
        .or_else(|| files.get::<Stream<'_>>(keys::UF))?;
    Some((name, description, stream.dict().obj_id()?))
}

fn attachment(
    (name, description, stream): (String, String, ObjectIdentifier),
    pin: Option<(usize, Rect)>,
) -> PdfAttachment {
    let (kind, media_type) = classify(&name);
    PdfAttachment {
        name,
        description,
        page: pin.map(|(page, _)| page),
        kind,
        media_type,
        pin: pin.map(|(_, rect)| rect),
        stream,
    }
}

/// The file specifications of the embedded files name tree, in its order.
fn read_tree(node: &Dict<'_>, found: &mut Vec<PdfAttachment>, budget: &mut usize, depth: usize) {
    if depth > MAX_TREE_DEPTH {
        return;
    }
    if let Some(names) = node.get::<Array<'_>>(keys::NAMES) {
        // The array pairs each name with its specification. An entry that cannot be read is
        // passed over by itself.
        for spec in names.filter_iter::<Dict<'_>>() {
            if *budget == 0 || found.len() >= MAX_FILES {
                break;
            }
            *budget -= 1;
            if let Some(read) = file_spec(&spec) {
                found.push(attachment(read, None));
            }
        }
    }
    if let Some(kids) = node.get::<Array<'_>>(keys::KIDS) {
        for kid in kids.filter_iter::<Dict<'_>>() {
            if *budget == 0 {
                return;
            }
            *budget -= 1;
            read_tree(&kid, found, budget, depth + 1);
        }
    }
}

/// The files pinned to a page by file attachment annotations, each once among the pins.
fn read_pins(
    pdf: &Pdf,
    index: usize,
    transform: Affine,
    seen: &mut HashSet<ObjectIdentifier>,
    found: &mut Vec<PdfAttachment>,
) {
    let Some(annotations) = pdf
        .pages()
        .get(index)
        .and_then(|page| page.raw().get::<Array<'_>>(keys::ANNOTS))
    else {
        return;
    };
    for annotation in annotations
        .filter_iter::<Dict<'_>>()
        .take(MAX_PAGE_ANNOTATIONS)
    {
        if found.len() >= MAX_FILES {
            return;
        }
        let pinned = annotation
            .get::<Name<'_>>(keys::SUBTYPE)
            .is_some_and(|kind| kind.as_str() == "FileAttachment");
        let Some(read) = pinned
            .then(|| annotation.get::<Dict<'_>>(keys::FS))
            .flatten()
            .and_then(|spec| file_spec(&spec))
        else {
            continue;
        };
        let Some([x0, y0, x1, y1]) = annotation.get::<[f32; 4]>(keys::RECT) else {
            continue;
        };
        let a = transform * Point::new(f64::from(x0), f64::from(y0));
        let b = transform * Point::new(f64::from(x1), f64::from(y1));
        let rect = Rect::from_two_pos(pos2(a.x as f32, a.y as f32), pos2(b.x as f32, b.y as f32));
        if !rect.is_finite() || !seen.insert(read.2) {
            continue;
        }
        found.push(attachment(read, Some((index, rect))));
    }
}

/// The files the document carries: those its catalog lists, in their order, then those pinned to
/// its pages, in page order (RC-PDF-VIEWER-12.1).
pub(crate) fn read_attachments(pdf: &Pdf, transforms: &[Affine]) -> Vec<PdfAttachment> {
    let mut found = Vec::new();
    let catalog = pdf.xref().get::<Dict<'_>>(pdf.xref().root_id());
    if let Some(tree) = catalog
        .and_then(|catalog| catalog.get::<Dict<'_>>(keys::NAMES))
        .and_then(|names| names.get::<Dict<'_>>(keys::EMBEDDED_FILES))
    {
        let mut budget = MAX_TREE_NODES;
        read_tree(&tree, &mut found, &mut budget, 0);
    }
    let mut seen = HashSet::new();
    for (index, transform) in transforms.iter().enumerate() {
        read_pins(pdf, index, *transform, &mut seen, &mut found);
    }
    found
}

/// What opening or saving a file waits for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Purpose {
    Open,
    Save,
}

/// What the viewer keeps of the document's files between frames.
#[derive(Default)]
pub(super) struct FilesState {
    /// The files read so far, by stream.
    bytes: HashMap<ObjectIdentifier, Arc<[u8]>>,
    /// The reads in flight, with whether a save waits on each.
    reading: HashMap<ObjectIdentifier, bool>,
    /// The reads that failed: forgotten when the file is asked for again.
    failed: HashSet<ObjectIdentifier>,
    /// The file shown in place of the pages, by its place in the list.
    pub(super) shown: Option<usize>,
    /// What opened it, to take focus back on Back.
    opener: Option<Id>,
    /// The Back button takes focus on the next pass.
    focus_back: bool,
    /// Focus goes back to this control on the next pass.
    refocus: Option<Id>,
    /// The files to save and the reads that failed that the host does not know of yet: each frame
    /// reports one of each (RC-PDF-VIEWER-12.5).
    saves: VecDeque<PdfAttachmentFile>,
    errors: VecDeque<(PdfAttachment, String)>,
    /// The address of the picture shown, whose bytes and texture egui's image loaders keep.
    picture: Option<String>,
}

impl FilesState {
    /// Lets go what was read, for a viewer that is not shown. The reader's place, the saves that
    /// still wait for their file and what the host was not told of yet stay
    /// (RC-PDF-VIEWER-1.8).
    pub(super) fn release(&mut self, ctx: &Context) {
        self.bytes = HashMap::new();
        self.reading.retain(|_, save| *save);
        self.show_picture(ctx, None);
    }

    /// Asks again for the files whose saves wait since before a [`Self::release`].
    pub(super) fn resume(&self, ctx: &Context, engine: &mut Engine) {
        let mut waiting: Vec<ObjectIdentifier> = self.reading.keys().copied().collect();
        waiting.order_by_key(|stream| (stream.obj_number, stream.gen_number));
        for stream in waiting {
            engine.read_file(ctx, stream);
        }
    }

    /// Notes the picture shown in this frame and frees the one before it.
    pub(super) fn show_picture(&mut self, ctx: &Context, uri: Option<String>) {
        if self.picture != uri
            && let Some(before) = std::mem::replace(&mut self.picture, uri)
        {
            ctx.forget_image(&before);
        }
    }

    /// The next file to save and the next failed read to report, and whether more wait.
    pub(super) fn take_reports(&mut self) -> FileReports {
        FileReports {
            save: self.saves.pop_front(),
            error: self.errors.pop_front(),
            more: !self.saves.is_empty() || !self.errors.is_empty(),
        }
    }
}

/// What a frame reports of the document's files.
pub(super) struct FileReports {
    pub(super) save: Option<PdfAttachmentFile>,
    pub(super) error: Option<(PdfAttachment, String)>,
    pub(super) more: bool,
}

impl PdfViewer<'_> {
    /// Asks for a file's bytes for `purpose`, or acts on them at once when they are there.
    fn want_file(ui: &Ui, inner: &mut Inner, index: usize, purpose: Purpose) {
        let Some(attachment) = inner.navigation.attachments.get(index).cloned() else {
            return;
        };
        let stream = attachment.stream;
        if let Some(bytes) = inner.files.bytes.get(&stream) {
            if purpose == Purpose::Save {
                let bytes = Arc::clone(bytes);
                let file = PdfAttachmentFile { attachment, bytes };
                inner.files.saves.push_back(file);
            }
            return;
        }
        inner.files.failed.remove(&stream);
        let save = purpose == Purpose::Save;
        if let Some(waiting) = inner.files.reading.get_mut(&stream) {
            *waiting |= save;
        } else {
            inner.files.reading.insert(stream, save);
            inner.engine.read_file(ui.ctx(), stream);
        }
    }

    /// Takes a file the engine read: kept, and saved when a save waits on it; a failure is
    /// reported (RC-PDF-VIEWER-12.5).
    pub(super) fn receive_file(
        inner: &mut Inner,
        stream: ObjectIdentifier,
        result: Result<Arc<[u8]>, String>,
    ) {
        let Some(save) = inner.files.reading.remove(&stream) else {
            return;
        };
        let attachment = inner
            .navigation
            .attachments
            .iter()
            .find(|attachment| attachment.stream == stream)
            .cloned();
        match result {
            Ok(bytes) => {
                if save && let Some(attachment) = attachment {
                    inner.files.saves.push_back(PdfAttachmentFile {
                        attachment,
                        bytes: Arc::clone(&bytes),
                    });
                }
                inner.files.bytes.insert(stream, bytes);
            }
            Err(reason) => {
                inner.files.failed.insert(stream);
                if let Some(attachment) = attachment {
                    inner.files.errors.push_back((attachment, reason));
                }
            }
        }
    }

    /// Opens a file in place of the pages, opened by the control `opener` (RC-PDF-VIEWER-12.4).
    fn open_file(ui: &Ui, inner: &mut Inner, index: usize, opener: Id) {
        inner.files.shown = Some(index);
        inner.files.opener = Some(opener);
        inner.files.focus_back = true;
        Self::want_file(ui, inner, index, Purpose::Open);
        ui.ctx().request_repaint();
    }

    /// The Attachments tab: a list of the files, each opening on its row and saving with the
    /// button beside it (RC-PDF-VIEWER-12.2).
    pub(super) fn attachment_list(ui: &mut Ui, id: Id, inner: &mut Inner) {
        if let Some(control) = inner.files.refocus.take() {
            ui.memory_mut(|memory| memory.request_focus(control));
        }
        let attachments = Arc::clone(&inner.attachments);
        let mut saved = None;
        let list = egui::ScrollArea::vertical()
            .id_salt(id.with("attachments-scroll"))
            .auto_shrink([false, false])
            .show(ui, |ui| {
                // `.ui-pdf-viewer__attachments { padding: 8px 4px }`
                egui::Frame::new()
                    .inner_margin(Margin::symmetric(4, 8))
                    .show(ui, |ui| {
                        List::new(id.with("attachments"))
                            .label(strings::ATTACHMENTS)
                            .show(ui, |list| {
                                let mut rows = Vec::new();
                                for (index, attachment) in attachments.iter().enumerate() {
                                    let mut row = ListRow::new(index.to_string(), &attachment.name)
                                        .glyph(kind_glyph(attachment.kind))
                                        .size(Size::Sm)
                                        .action();
                                    if !attachment.description.is_empty() {
                                        row = row.meta(&attachment.description);
                                    }
                                    let (response, save) = list.row_with(row, |ui| {
                                        ui.add(
                                            Button::icon(
                                                Glyph::ArrowDownTray,
                                                strings::download_file(&attachment.name),
                                            )
                                            .variant(Variant::Ghost)
                                            .size(Size::Sm),
                                        )
                                        .clicked()
                                    });
                                    if save {
                                        saved = Some(index);
                                    }
                                    rows.push(response.id);
                                }
                                rows
                            })
                    })
                    .inner
            })
            .inner;
        if let Some(index) = saved {
            Self::want_file(ui, inner, index, Purpose::Save);
        }
        if let Some(index) = list.pressed.and_then(|key| key.parse::<usize>().ok())
            && let Some(opener) = list.inner.get(index)
        {
            Self::open_file(ui, inner, index, *opener);
        }
    }

    /// The pins over a page: a button over each file the page pins, which opens it
    /// (RC-PDF-VIEWER-12.3). The page's bitmap draws the pin itself.
    pub(super) fn attachment_pins(
        ui: &Ui,
        inner: &mut Inner,
        index: usize,
        page: Rect,
        scale: f32,
    ) {
        let theme = Theme::of(ui);
        let mut opened = None;
        for (at, attachment) in inner.attachments.iter().enumerate() {
            let (Some(pinned), Some(pin)) = (attachment.page, attachment.pin) else {
                continue;
            };
            if pinned != index {
                continue;
            }
            let shown = inner.turned(index, pin);
            let rect = Rect::from_min_max(
                page.min + shown.min.to_vec2() * scale,
                page.min + shown.max.to_vec2() * scale,
            );
            let control = ui.scope_id().with(("pdf-attachment-pin", at));
            if let Some(refocus) = inner.files.refocus
                && refocus == control
            {
                ui.memory_mut(|memory| memory.request_focus(control));
                inner.files.refocus = None;
            }
            let response = crate::common::press::button(ui, rect, control);
            let label = strings::open_attachment(&attachment.name);
            response.describe(&|| egui::WidgetInfo::labeled(egui::Role::Button, true, &label));
            let response = response.on_hover_cursor(CursorIcon::PointingHand);
            if response.hovered() || crate::common::focus_visible(&response) {
                // `.ui-pdf-viewer__attachment-pin > .ui-button:hover { outline: 2px solid accent;
                // background: color-mix(accent 18%) }`
                let corner = crate::theme::radius(theme.tokens.radius_xs);
                ui.painter()
                    .rect_filled(rect, corner, theme.accent().gamma_multiply(0.18));
                ui.painter().rect_stroke(
                    rect,
                    corner,
                    egui::Stroke::new(2.0, theme.accent()),
                    egui::StrokeKind::Outside,
                );
            }
            if response.clicked() {
                opened = Some((at, control));
            }
        }
        if let Some((at, control)) = opened {
            Self::open_file(ui, inner, at, control);
        }
    }

    /// The file view in place of the toolbar and the pages: a bar with Back, the file's name and
    /// Save over the file (RC-PDF-VIEWER-12.4).
    pub(super) fn attachment_view(&mut self, ui: &mut Ui, id: Id, inner: &mut Inner, index: usize) {
        let Some(attachment) = inner.attachments.get(index).cloned() else {
            inner.files.shown = None;
            return;
        };
        let theme = Theme::of(ui);
        let mut back = false;
        let mut save = false;
        let bar = egui::Frame::new()
            // `.ui-pdf-viewer__attachment-bar { padding: 4px 8px; gap: 8px }`
            .inner_margin(Margin::symmetric(8, 4))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    let back_button = ui.add(
                        Button::icon(Glyph::ArrowLeft, strings::back_to(&self.label))
                            .variant(Variant::Ghost)
                            .size(Size::Sm),
                    );
                    if inner.files.focus_back {
                        back_button.request_focus();
                        inner.files.focus_back = false;
                    }
                    back = back_button.clicked();
                    // `.ui-pdf-viewer__attachment-name { font-weight: medium }`
                    let name = crate::common::rich(
                        &theme,
                        &attachment.name,
                        theme.font(theme.tokens.font_size_sm, rusty_theme::Weight::Medium),
                    );
                    let width =
                        (ui.available_width() - ui.spacing().interact_size.y - 8.0).max(0.0);
                    ui.add_sized(
                        vec2(width, ui.spacing().interact_size.y),
                        egui::Label::new(name).truncate(),
                    );
                    save = ui
                        .add(
                            Button::icon(
                                Glyph::ArrowDownTray,
                                strings::download_file(&attachment.name),
                            )
                            .variant(Variant::Ghost)
                            .size(Size::Sm),
                        )
                        .clicked();
                });
            });
        let bottom = bar.response.rect.bottom();
        let line = Rect::from_x_y_ranges(bar.response.rect.x_range(), bottom - 1.0..=bottom);
        ui.painter().rect_filled(line, 0.0, theme.border());
        let content = ui.available_rect_before_wrap();
        let mut child = ui.new_child(
            UiBuilder::new()
                .id_salt(id.with(("attachment-content", index)))
                .max_rect(content)
                .layout(Layout::top_down(Align::Min)),
        );
        child.set_clip_rect(content.intersect(ui.clip_rect()));
        self.attachment_content(&mut child, id, inner, &attachment, content);
        let section = ui.allocate_rect(content, Sense::hover());
        let name = attachment.name.clone();
        section.describe(&|| egui::WidgetInfo::labeled(egui::Role::Group, true, &name));
        if save {
            Self::want_file(ui, inner, index, Purpose::Save);
        }
        if back {
            inner.files.shown = None;
            inner.files.refocus = inner.files.opener.take();
            ui.ctx().request_repaint();
        }
    }

    /// The file itself: loading while its bytes are read, an error with Retry when they could not
    /// be, else a nested viewer, a picture or the caller's drawing.
    fn attachment_content(
        &mut self,
        ui: &mut Ui,
        id: Id,
        inner: &mut Inner,
        attachment: &PdfAttachment,
        content: Rect,
    ) {
        let stream = attachment.stream;
        let Some(bytes) = inner.files.bytes.get(&stream).cloned() else {
            if inner.files.failed.contains(&stream) {
                let over = content.shrink(16.0);
                let mut child = ui.new_child(UiBuilder::new().max_rect(over));
                if InlineError::new(strings::no_preview(&attachment.name))
                    .retry()
                    .show(&mut child)
                    .retry
                    && let Some(index) = inner.files.shown
                {
                    Self::want_file(ui, inner, index, Purpose::Open);
                }
            } else {
                // A viewer hidden meanwhile let the file and its read go.
                if !inner.files.reading.contains_key(&stream)
                    && let Some(index) = inner.files.shown
                {
                    Self::want_file(ui, inner, index, Purpose::Open);
                }
                let ((), _) = LoadingRegion::new(id.with("attachment-loading"))
                    .loading(true)
                    .show(ui, |ui| ui.set_min_size(content.size()));
            }
            return;
        };
        let file = PdfAttachmentFile {
            attachment: attachment.clone(),
            bytes,
        };
        let mut shown = None;
        let drawn = match attachment.kind {
            PdfAttachmentKind::Pdf => {
                self.nested_viewer(ui, file, &mut inner.files);
                true
            }
            PdfAttachmentKind::Image => {
                let uri = picture_uri(&file);
                let is_drawn = picture(ui, id, &file, &uri, content);
                shown = Some(uri);
                is_drawn
            }
            PdfAttachmentKind::Model | PdfAttachmentKind::File => self
                .attachment_reader
                .as_mut()
                .is_some_and(|read| read(ui, &file)),
        };
        inner.files.show_picture(ui.ctx(), shown);
        if !drawn {
            EmptyState::new("")
                .glyph(kind_glyph(attachment.kind))
                .description(strings::no_preview(&attachment.name))
                .show(ui, |_| {});
        }
    }

    /// An attached PDF in a viewer of its own, which opens its own files in turn with the same
    /// reader.
    fn nested_viewer(&mut self, ui: &mut Ui, file: PdfAttachmentFile, files: &mut FilesState) {
        let reader = &mut self.attachment_reader;
        let mut nested = PdfViewer::new(("nested", file.attachment.stream), Some(&file.bytes))
            .label(file.attachment.name.clone());
        if let Some(read) = reader.as_mut() {
            nested = nested.attachment_reader(move |ui, file| read(ui, file));
        }
        let response = nested.show(ui);
        if response.download.is_some() {
            // Download in this viewer saves the attached document under its original name.
            files.saves.push_back(file);
        }
        files.saves.extend(response.save_attachment);
        files.errors.extend(response.attachment_error);
    }
}

/// The address an attached picture has among the host's image loaders.
fn picture_uri(file: &PdfAttachmentFile) -> String {
    format!(
        "bytes://pdf-attachment/{:x}/{}",
        egui::util::hash(&file.bytes[..]),
        file.attachment.name
    )
}

/// An attached picture, zoomable as Image Hotspots without hotspots draws it, once the host's
/// image loaders decode it; `false` when they cannot.
fn picture(ui: &mut Ui, id: Id, file: &PdfAttachmentFile, uri: &str, content: Rect) -> bool {
    ui.ctx()
        .include_bytes(uri.to_owned(), Arc::clone(&file.bytes));
    let texture = match egui::Image::new(uri).load_for_size(ui.ctx(), content.size()) {
        Ok(egui::load::TexturePoll::Ready { texture }) => texture,
        Ok(egui::load::TexturePoll::Pending { .. }) => {
            ui.ctx().request_repaint();
            return true;
        }
        Err(_) => return false,
    };
    let view_id = id.with(("attachment-picture", file.attachment.stream));
    let mut zoom: f64 =
        crate::common::memory::load(ui.ctx(), view_id.with("zoom")).unwrap_or(100.0);
    // `.ui-pdf-viewer__attachment-content { padding: 8px }`, `.ui-image-hotspots { gap: 8px }`
    let mut child = ui.new_child(
        UiBuilder::new()
            .max_rect(content.shrink(8.0))
            .layout(Layout::top_down(Align::Min)),
    );
    child.spacing_mut().item_spacing.y = 8.0;
    let mut shown = crate::common::zoom_or_fit(zoom);
    let mut requested = ZoomControl::new(&mut shown)
        .zooms_on_wheel(false)
        .show(&mut child)
        .requested;
    let height = (child.available_height()).max(120.0);
    let name = file.attachment.name.as_str();
    let view = ZoomView {
        id: view_id,
        natural: texture.size,
        zoom: shown,
        levels: &DEFAULT_ZOOM_LEVELS,
        steps_on_wheel: true,
        height,
        label: name,
        border: true,
        zoom_keys: true,
        focus_within: false,
    }
    .show(&mut child, |ui, canvas| {
        egui::Image::new((texture.id, texture.size)).paint_at(ui, canvas);
        let node = ui.interact(canvas, view_id.with("image"), Sense::hover());
        node.describe(&|| egui::WidgetInfo::labeled(egui::Role::Image, true, name));
    });
    requested = view.requested.or(requested);
    if let Some(level) = requested {
        zoom = level;
    }
    crate::common::memory::store(ui.ctx(), view_id.with("zoom"), zoom);
    true
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::{FilesState, ObjectIdentifier, PdfAttachmentFile, PdfAttachmentKind};
    use super::{attachment, classify};

    // RC-PDF-VIEWER-12.5: files that are ready in one frame are all saved, one a frame.
    #[test]
    fn rc_pdf_viewer_12_5_files_ready_together_are_all_reported() {
        let mut files = FilesState::default();
        for (number, name) in [(5, "a.txt"), (6, "b.txt")] {
            let stream = ObjectIdentifier::new(number, 0);
            let attachment = attachment((name.to_owned(), String::new(), stream), None);
            files
                .errors
                .push_back((attachment.clone(), "damaged".to_owned()));
            files.saves.push_back(PdfAttachmentFile {
                attachment,
                bytes: Arc::from(name.as_bytes()),
            });
        }
        for (name, more) in [("a.txt", true), ("b.txt", false)] {
            let reports = files.take_reports();
            let saved = reports.save.map(|file| file.attachment.name);
            let failed = reports.error.map(|(file, _)| file.name);
            assert_eq!(saved.as_deref(), Some(name));
            assert_eq!(failed.as_deref(), Some(name));
            assert_eq!(reports.more, more);
        }
        assert!(files.take_reports().save.is_none());
    }

    // RC-PDF-VIEWER-12.1: a file's kind and media type come from its name's extension.
    #[test]
    fn rc_pdf_viewer_12_1_kinds_from_extensions() {
        assert_eq!(
            classify("Bracket.STEP"),
            (PdfAttachmentKind::Model, "model/step")
        );
        assert_eq!(
            classify("part.stp"),
            (PdfAttachmentKind::Model, "model/step")
        );
        assert_eq!(
            classify("part.igs"),
            (PdfAttachmentKind::Model, "model/iges")
        );
        assert_eq!(
            classify("mesh.stl"),
            (PdfAttachmentKind::Model, "model/stl")
        );
        assert_eq!(
            classify("scene.glb"),
            (PdfAttachmentKind::Model, "model/gltf-binary")
        );
        assert_eq!(
            classify("sheet.pdf"),
            (PdfAttachmentKind::Pdf, "application/pdf")
        );
        assert_eq!(
            classify("photo.JPG"),
            (PdfAttachmentKind::Image, "image/jpeg")
        );
        assert_eq!(
            classify("notes.txt"),
            (PdfAttachmentKind::File, "application/octet-stream")
        );
        assert_eq!(
            classify("README"),
            (PdfAttachmentKind::File, "application/octet-stream")
        );
    }
}

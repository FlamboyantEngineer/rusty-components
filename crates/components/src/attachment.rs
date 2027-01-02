//! Attachment: one file attached to a message or a composer, and lists of them
//! (`specs/ATTACHMENT.md`, after ui-components' `Attachment` and `AttachmentList`).

use std::{fmt, sync::Arc};

use egui::{
    Color32, CornerRadius, Frame, Id, Image as EguiImage, ImageSource, Margin, Rect, Response,
    Sense, Stroke, TextureOptions, Ui, UiBuilder, Vec2, WidgetInfo, accesskit::Role,
    load::TexturePoll, pos2, vec2,
};
use rusty_theme::{Size, Theme, Weight};

use crate::common::access::accesskit_node;
use crate::common::memory;
use crate::common::reveal::RevealingScroll as _;
use crate::common::{access::Describe as _, setters};
use crate::{
    Button, Glyph, InlineError, ProgressBar, Variant,
    common::{
        focus_visible,
        memory::{keep_drawn, recall_drawn},
        paint_focus_inset,
    },
    file_upload::{file_glyph, format_bytes},
    strings,
};

/// The tag of the `Ui` that holds a message composer's attachments, which are small there.
pub(crate) const COMPOSER_FILES: &str = "composer-files";

/// A chip's whole width (`.ui-attachment { width: 220px }`).
const CHIP_WIDTH: f32 = 220.0;

/// The narrowest a chip gets in a composer's row (`.ui-message-composer__attachments
/// .ui-attachment-list__item { flex: 0 1 220px; min-width: 180px }`).
const MIN_CHIP_WIDTH: f32 = 180.0;

/// The room between the attachments of a list (`.ui-attachment-list { gap: 8px }`).
const LIST_GAP: f32 = 8.0;

/// The kind of file an attachment is (`data-kind`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AttachmentKind {
    /// An `image/*` file.
    Image,
    /// A PDF.
    Pdf,
    /// A zip, gzip, tar, 7-Zip, RAR, bzip2 or xz archive.
    Archive,
    /// Text, JSON, XML or YAML.
    Text,
    /// Any other or unknown type.
    File,
}

/// Where an attachment's upload stands (`data-status`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum AttachmentStatus {
    /// Still uploading.
    Uploading,
    /// Uploaded.
    #[default]
    Complete,
    /// The upload failed.
    Error,
}

/// One file attached to a message or a composer. The host uploads it and reports its status;
/// the widgets hold no files.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AttachmentData {
    /// Unique among the attachments shown together; every command names it.
    pub id: String,
    /// The host's own identifier for the stored file.
    pub remote_id: Option<String>,
    /// The file name, with its extension.
    pub name: String,
    /// The media type, such as `image/png`; empty when unknown.
    pub media_type: String,
    /// In bytes.
    pub size: Option<u64>,
    /// Where the file is: an image shows from it, and a complete file offers it for download.
    pub url: Option<String>,
    /// A smaller image to show in place of `url`.
    pub thumbnail_url: Option<String>,
    /// An image's width and height in pixels, so its thumbnail has its shape before it loads.
    pub dimensions: Option<Vec2>,
    /// Where the upload stands; by default `Error` with an `error`, else `Complete`.
    pub status: Option<AttachmentStatus>,
    /// The uploaded share, from 0 to 1; without it the progress is indeterminate.
    pub progress: Option<f32>,
    /// Why the upload failed.
    pub error: Option<String>,
}

impl AttachmentData {
    /// An attachment `id` of the file `name` of `media_type`.
    pub fn new(
        id: impl Into<String>,
        name: impl Into<String>,
        media_type: impl Into<String>,
    ) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            media_type: media_type.into(),
            ..Self::default()
        }
    }

    /// Its kind, from its media type or, when that says nothing, its name (RC-ATTACHMENT-1.1).
    pub fn kind(&self) -> AttachmentKind {
        attachment_kind(&self.media_type, &self.name)
    }

    /// Where its upload stands: as given, else `Error` with an error, else `Complete`.
    pub fn upload_status(&self) -> AttachmentStatus {
        self.status.unwrap_or(if self.error.is_some() {
            AttachmentStatus::Error
        } else {
            AttachmentStatus::Complete
        })
    }
}

/// The kind of a file from its media type (parameters ignored), or from its name's extension when
/// the type is empty or `application/octet-stream` (RC-ATTACHMENT-1.1).
pub fn attachment_kind(media_type: &str, name: &str) -> AttachmentKind {
    let media_type = media_type
        .split(';')
        .next()
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase();
    if !media_type.is_empty() && media_type != "application/octet-stream" {
        return match media_type.as_str() {
            image if image.starts_with("image/") => AttachmentKind::Image,
            "application/pdf" => AttachmentKind::Pdf,
            "application/zip"
            | "application/x-zip-compressed"
            | "application/gzip"
            | "application/x-gzip"
            | "application/x-tar"
            | "application/x-7z-compressed"
            | "application/x-rar-compressed"
            | "application/vnd.rar"
            | "application/x-bzip2"
            | "application/x-xz" => AttachmentKind::Archive,
            text if text.starts_with("text/") => AttachmentKind::Text,
            "application/json" | "application/xml" | "application/yaml" => AttachmentKind::Text,
            _ => AttachmentKind::File,
        };
    }
    let extension = name
        .rsplit_once('.')
        .map(|(_, extension)| extension.to_ascii_lowercase())
        .filter(|extension| extension.bytes().all(|b| b.is_ascii_alphanumeric()))
        .unwrap_or_default();
    match extension.as_str() {
        "avif" | "gif" | "jpeg" | "jpg" | "png" | "svg" | "webp" => AttachmentKind::Image,
        "pdf" => AttachmentKind::Pdf,
        "7z" | "bz2" | "gz" | "rar" | "tar" | "tgz" | "xz" | "zip" => AttachmentKind::Archive,
        "csv" | "json" | "log" | "md" | "txt" | "xml" | "yaml" | "yml" => AttachmentKind::Text,
        _ => AttachmentKind::File,
    }
}

/// The schemes an attachment's addresses may use besides relative ones (RC-ATTACHMENT-1.8).
const SCHEMES: [&str; 6] = [
    "http",
    "https",
    "blob",
    "data",
    "bytes",
    PASTED_IMAGE_SCHEME,
];

/// The scheme of the addresses a composer serves pasted pictures from (RC-MESSAGE-COMPOSER-3.12).
pub(crate) const PASTED_IMAGE_SCHEME: &str = "pasted-image";

/// Whether `uri` is the address of a pasted picture.
#[cfg(feature = "conversation")]
pub(crate) fn is_pasted(uri: &str) -> bool {
    uri.strip_prefix(PASTED_IMAGE_SCHEME)
        .is_some_and(|rest| rest.starts_with("://"))
}

/// Whether an address is relative or uses one of the safe schemes, or one of `extra`, read as
/// the shared check reads it (control characters ignored first). A blank address is none.
fn is_safe_url(url: &str, extra: &[String]) -> bool {
    if url.trim().is_empty() {
        return false;
    }
    if extra.is_empty() {
        return crate::safe_url::is_safe_url(url, &SCHEMES);
    }
    let schemes: Vec<_> = SCHEMES
        .into_iter()
        .chain(extra.iter().map(String::as_str))
        .collect();
    crate::safe_url::is_safe_url(url, &schemes)
}

/// The glyph of a kind; other files take their media family's (RC-ATTACHMENT-1.3).
fn kind_glyph(kind: AttachmentKind, media_type: &str) -> Glyph {
    match kind {
        AttachmentKind::Pdf => Glyph::DocumentPdf,
        AttachmentKind::Archive => Glyph::ArchiveBox,
        AttachmentKind::Text => Glyph::DocumentText,
        AttachmentKind::Image | AttachmentKind::File => file_glyph(media_type),
    }
}

/// What an attachment's controls did this frame.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AttachmentEvents {
    /// The image's preview button was pressed.
    pub previewed: bool,
    /// Retry was pressed.
    pub retried: bool,
    /// The remove button was pressed.
    pub removed: bool,
    /// Download was pressed while the host downloads files itself.
    pub downloaded: bool,
}

/// What an attachment drew.
pub struct AttachmentResponse {
    /// The whole attachment.
    pub response: Response,
    /// What its controls did.
    pub events: AttachmentEvents,
    /// The remove button, when there is one.
    pub remove: Option<Response>,
    /// Whether it shows an image's thumbnail rather than a chip.
    pub thumbnail: bool,
}

impl fmt::Debug for AttachmentResponse {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AttachmentResponse")
            .field("events", &self.events)
            .field("thumbnail", &self.thumbnail)
            .finish_non_exhaustive()
    }
}

/// One file attached to a message or a composer (RC-ATTACHMENT-1): an image as a thumbnail, any
/// other file as a chip with its type glyph, name and size; the upload's progress or its error
/// with Retry, Download once complete and, in a composer, a remove button.
#[must_use = "show it with `.show(ui)`"]
pub struct Attachment<'a> {
    data: &'a AttachmentData,
    previews: bool,
    retries: bool,
    removes: bool,
    host_downloads: bool,
    schemes: &'a [String],
    in_row: bool,
    /// A chip's whole width: narrower in a composer's row of several.
    chip_width: f32,
    /// The list it stands in, which its id counts from: two lists may show one file.
    list: Option<Id>,
    focus_remove: bool,
}

impl<'a> Attachment<'a> {
    /// The attachment `data` describes.
    pub fn new(data: &'a AttachmentData) -> Self {
        Self {
            data,
            previews: false,
            retries: false,
            removes: false,
            host_downloads: false,
            schemes: &[],
            in_row: false,
            chip_width: CHIP_WIDTH,
            list: None,
            focus_remove: false,
        }
    }

    setters! {
        /// An image's thumbnail is a button that reports [`AttachmentEvents::previewed`].
        previews(previews: bool) = previews;
        /// A failed upload offers Retry.
        retries(retries: bool) = retries;
        /// Ends with a remove button.
        removes(removes: bool) = removes;
        /// Download reports [`AttachmentEvents::downloaded`] for the host to save the file, rather
        /// than opening its address.
        host_downloads(host_downloads: bool) = host_downloads;
        /// More address schemes the host's image loaders serve (such as `file`), besides `http`,
        /// `https`, `blob`, `data`, `bytes` and relative addresses.
        schemes(schemes: &'a [String]) = schemes;
    }

    fn safe(&self, url: Option<&'a String>) -> Option<&'a str> {
        url.map(String::as_str)
            .filter(|url| is_safe_url(url, self.schemes))
    }

    /// Shows the attachment.
    pub fn show(self, ui: &mut Ui) -> AttachmentResponse {
        let id = self
            .list
            .unwrap_or_else(|| ui.scope_id())
            .with(("attachment", &self.data.id));
        let data = self.data;
        let kind = data.kind();
        let status = data.upload_status();
        // RC-ATTACHMENT-1.2: the thumbnail first, then the file's own address.
        let mut addresses = Vec::new();
        if kind == AttachmentKind::Image {
            for address in [&data.thumbnail_url, &data.url] {
                if let Some(address) = self.safe(address.as_ref())
                    && !addresses.contains(&address)
                {
                    addresses.push(address);
                }
            }
        }
        let picture = self.picture(ui, id, &addresses);
        // In a wrapping row an attachment without room for its width goes to the next line.
        let wanted = picture.as_ref().map_or(self.chip_width, |picture| {
            // Its 1px border on each side.
            picture.size.x + 2.0
        });
        if ui.layout().main_wrap()
            && ui.cursor().min.x > ui.max_rect().left() + 0.5
            && wanted > ui.available_size_before_wrap().x
        {
            next_row(ui);
        }
        let mut events = AttachmentEvents::default();
        let ui_response = ui.scope_builder(crate::common::keyed(ui, id), |ui| match picture {
            Some(picture) => self.tile(ui, id, picture, status, &mut events),
            None => self.chip(ui, kind, status, &mut events),
        });
        let (response, remove, shown) = ui_response.inner;
        // RC-FOCUS-1.5: Retry goes once pressed, and leaves the focus to the remove button.
        let heir = remove.as_ref().map(|remove| remove.id);
        crate::focus::recover(ui, id, response.rect, heir);
        crate::focus::watch_area(ui, response.rect, id);
        AttachmentResponse {
            response,
            events,
            remove,
            thumbnail: shown,
        }
    }

    /// The chip: glyph, name over size, Download and remove, then progress or error below
    /// (`.ui-attachment`: 220px wide, `padding: 6px 6px 6px 10px`, `gap: 4px 8px`).
    fn chip(
        &self,
        ui: &mut Ui,
        kind: AttachmentKind,
        status: AttachmentStatus,
        events: &mut AttachmentEvents,
    ) -> (Response, Option<Response>, bool) {
        let theme = Theme::of(ui);
        let tokens = theme.tokens;
        let data = self.data;
        let border = if status == AttachmentStatus::Error {
            tokens.danger.color()
        } else {
            theme.border()
        };
        let mut remove = None;
        let inner = Frame::new()
            .fill(theme.surface())
            .stroke(Stroke::new(1.0, border))
            .corner_radius(rusty_theme::radius(tokens.radius))
            .inner_margin(Margin {
                left: 10,
                right: 6,
                top: 6,
                bottom: 6,
            })
            .show(ui, |ui| {
                // 220px wide, less the padding and the border.
                let width = self.chip_width - 16.0 - 2.0;
                ui.set_width(width);
                ui.spacing_mut().item_spacing = vec2(8.0, 4.0);
                let name_font = theme.font(tokens.font_size_md, Weight::Medium);
                let texts = Texts {
                    title: &data.name,
                    font: name_font,
                    detail: data.size.map(|size| (format_bytes(size), theme.muted())),
                    // `gap: 4px 8px`.
                    gap: 4.0,
                };
                let control = Size::Sm.control_height(tokens);
                let row_height = texts.height(&theme).max(control);
                ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                    ui.allocate_ui_with_layout(
                        vec2(width, row_height),
                        egui::Layout::left_to_right(egui::Align::Center),
                        |ui| {
                            let glyph_size = tokens.icon_size_lg;
                            let (rect, _) =
                                ui.allocate_exact_size(Vec2::splat(glyph_size), Sense::hover());
                            let color = match kind {
                                AttachmentKind::Pdf => tokens.danger.color(),
                                AttachmentKind::Archive => tokens.warning.color(),
                                AttachmentKind::Image => theme.accent_ink(),
                                AttachmentKind::Text | AttachmentKind::File => theme.muted(),
                            };
                            kind_glyph(kind, &data.media_type).paint(ui.painter(), rect, color);
                            let download = self.download_url(status);
                            let controls = f32::from(u8::from(download.is_some()))
                                + f32::from(u8::from(self.removes));
                            let text_width =
                                (ui.available_width() - controls * (control + 8.0)).max(40.0);
                            texts.show(ui, &theme, text_width, true);
                            if let Some(url) = download {
                                self.download(ui, events, url);
                            }
                            if self.removes {
                                remove = Some(self.remove(ui, events));
                            }
                        },
                    );
                    self.below(ui, status, events);
                });
            });
        (inner.response, remove, false)
    }

    /// The image at the first of `uris` that has not failed to load, and the size of its tile:
    /// its own shape, scaled to fit 320 by 240, or 160 tall in a row of several and 112 in a
    /// message composer, cropped past 3:1 or 1:2. None once every address failed.
    fn picture(&self, ui: &Ui, id: Id, uris: &[&str]) -> Option<Picture> {
        let failed_id = id.with("failed");
        let recalled = recall_drawn::<Vec<Arc<str>>>(ui.ctx(), failed_id);
        let kept = recalled.is_some();
        let mut failed = recalled.unwrap_or_default();
        // RC-ATTACHMENT-1.2: only the addresses that failed give way, so a replaced one shows.
        failed.retain(|address| uris.contains(&&**address));
        let mut loaded = None;
        for uri in uris {
            if failed.iter().any(|address| &**address == *uri) {
                continue;
            }
            let poll = EguiImage::new(ImageSource::Uri((*uri).to_owned().into()))
                .load_for_size(ui.ctx(), vec2(480.0, 240.0));
            match poll {
                Ok(TexturePoll::Ready { texture }) => {
                    loaded = Some((Some(texture), Some(texture.size)));
                    break;
                }
                Ok(TexturePoll::Pending { size }) => {
                    loaded = Some((None, size));
                    break;
                }
                Err(_) => {
                    // The next address, or the chip once every one failed.
                    failed.push(Arc::from(*uri));
                    ui.ctx().request_repaint();
                }
            }
        }
        if kept || !failed.is_empty() {
            keep_drawn(ui.ctx(), failed_id, failed);
        }
        let (texture, natural) = loaded?;
        let natural = natural
            .or(self.data.dimensions)
            .filter(|size| size.x >= 1.0 && size.y >= 1.0 && size.is_finite())
            .unwrap_or(vec2(160.0, 107.0));
        let across = |height: f32| natural.x * height / natural.y;
        let size = if in_composer(ui) {
            // `.ui-message-composer__attachments .ui-attachment__thumbnail { height: 112px;
            // min-width: 56px; max-width: 336px }`.
            vec2(across(112.0).clamp(56.0, 336.0), 112.0)
        } else if self.in_row {
            vec2(across(160.0).clamp(80.0, 480.0), 160.0)
        } else {
            let scale = (320.0 / natural.x).min(240.0 / natural.y).min(1.0);
            vec2(
                (natural.x * scale).clamp(120.0, 320.0),
                (natural.y * scale).clamp(107.0, 240.0),
            )
        };
        Some(Picture { texture, size })
    }

    /// An image as a tile; Download and remove float over its top corners.
    fn tile(
        &self,
        ui: &mut Ui,
        id: Id,
        picture: Picture,
        status: AttachmentStatus,
        events: &mut AttachmentEvents,
    ) -> (Response, Option<Response>, bool) {
        let theme = Theme::of(ui);
        let tokens = theme.tokens;
        let data = self.data;
        let Picture { texture, size } = picture;
        let size = vec2(size.x.min(ui.available_width()), size.y);
        let corner = rusty_theme::radius(tokens.radius);
        let mut remove = None;
        let inner = Frame::new()
            .fill(theme.hover())
            .stroke(Stroke::new(
                1.0,
                if status == AttachmentStatus::Error {
                    tokens.danger.color()
                } else {
                    theme.border()
                },
            ))
            .corner_radius(corner)
            .show(ui, |ui| {
                ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                    ui.set_width(size.x);
                    ui.spacing_mut().item_spacing = vec2(0.0, 6.0);
                    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
                    // Its progress or error goes on under the picture.
                    let image_corner = if status == AttachmentStatus::Complete {
                        corner
                    } else {
                        CornerRadius {
                            sw: 0,
                            se: 0,
                            ..corner
                        }
                    };
                    if let Some(texture) = texture {
                        let uv = cover_uv(texture.size, size);
                        EguiImage::new((texture.id, texture.size))
                            .uv(uv)
                            .corner_radius(image_corner)
                            .texture_options(TextureOptions::LINEAR)
                            .paint_at(ui, rect);
                    }
                    let name = data.name.as_str();
                    if self.previews {
                        let preview = crate::common::press::button(ui, rect, id.with("preview"));
                        let label = strings::view_attachment(name);
                        preview.describe(&|| WidgetInfo::labeled(Role::Button, true, &label));
                        if preview.hovered() {
                            ui.painter().rect_filled(
                                rect,
                                image_corner,
                                theme.pressed().gamma_multiply(0.3),
                            );
                        }
                        if focus_visible(&preview) {
                            paint_focus_inset(ui.painter(), rect, image_corner, &theme);
                        }
                        if preview.clicked() {
                            events.previewed = true;
                        }
                    } else {
                        let image = ui.interact(rect, id.with("image"), Sense::hover());
                        image.describe(&|| WidgetInfo::labeled(Role::Image, true, name));
                    }
                    // The controls float over the top corners on the surface, shadowed.
                    let control = Size::Sm.control_height(tokens);
                    let corner_ui = |ui: &mut Ui, at: egui::Pos2| {
                        let place = Rect::from_min_size(at, Vec2::splat(control));
                        ui.painter().add(
                            rusty_theme::shadow(&theme)
                                .as_shape(place, rusty_theme::radius(tokens.radius_sm)),
                        );
                        ui.painter().rect_filled(
                            place,
                            rusty_theme::radius(tokens.radius_sm),
                            theme.surface(),
                        );
                        ui.new_child(UiBuilder::new().max_rect(place))
                    };
                    if let Some(url) = self.download_url(status) {
                        let mut child = corner_ui(ui, rect.min + vec2(4.0, 4.0));
                        self.download(&mut child, events, url);
                    }
                    if self.removes {
                        let mut child =
                            corner_ui(ui, pos2(rect.max.x - 4.0 - control, rect.min.y + 4.0));
                        remove = Some(self.remove(&mut child, events));
                    }
                    if status != AttachmentStatus::Complete {
                        // `.ui-attachment__progress { margin: 0 8px 6px }`.
                        Frame::new()
                            .inner_margin(Margin {
                                left: 8,
                                right: 8,
                                top: 0,
                                bottom: 6,
                            })
                            .show(ui, |ui| self.below(ui, status, events));
                    }
                });
            });
        (inner.response, remove, true)
    }

    fn download_url(&self, status: AttachmentStatus) -> Option<&str> {
        if status != AttachmentStatus::Complete {
            return None;
        }
        self.safe(self.data.url.as_ref())
            .filter(|url| crate::safe_url::offers_download(url, self.host_downloads))
    }

    /// Download: a small ghost button that opens the file's address in a new tab, which a
    /// browser or the platform saves; or, for a host that saves files itself, reports it.
    fn download(&self, ui: &mut Ui, events: &mut AttachmentEvents, url: &str) {
        let response = ui.add(Button::download(&Theme::of(ui), &self.data.name));
        if response.clicked() {
            if self.host_downloads {
                events.downloaded = true;
            } else {
                ui.ctx().open_url(egui::OpenUrl::new_tab(url));
            }
        }
    }

    fn remove(&self, ui: &mut Ui, events: &mut AttachmentEvents) -> Response {
        let response = ui.add(
            Button::icon(Glyph::XMark, strings::remove_item(&self.data.name))
                .variant(Variant::Ghost)
                .size(Size::Sm),
        );
        if self.focus_remove {
            response.request_focus();
        }
        if response.clicked() {
            events.removed = true;
        }
        response
    }

    /// The upload's progress, or its error with Retry, across the attachment.
    fn below(&self, ui: &mut Ui, status: AttachmentStatus, events: &mut AttachmentEvents) {
        let data = self.data;
        match status {
            AttachmentStatus::Uploading => {
                let bar = match data.progress {
                    Some(progress) => ProgressBar::new(progress),
                    None => ProgressBar::indeterminate(),
                };
                let response = ui.add(bar.size(Size::Sm).width(ui.available_width()));
                let label = strings::attachment_uploading(&data.name);
                accesskit_node(ui.ctx(), response.id, &mut |node| {
                    node.set_label(label.as_str());
                });
            }
            AttachmentStatus::Error => {
                let message = data
                    .error
                    .clone()
                    .unwrap_or_else(|| strings::attachment_failed(&data.name));
                let mut error = InlineError::new(message).small();
                if self.retries {
                    error = error.retry();
                }
                if error.show(ui).retry {
                    events.retried = true;
                }
            }
            AttachmentStatus::Complete => {}
        }
    }
}

/// A loaded, or still loading, picture and the size its tile wants.
#[derive(Clone, Copy)]
struct Picture {
    texture: Option<egui::load::SizedTexture>,
    size: Vec2,
}

/// The width of each chip in a composer's row of `attachments`: the room the pictures leave, shared
/// out, from 220 down to 180 points. A picture takes the width it drew last frame.
fn row_chip_width(ctx: &egui::Context, list: Id, attachments: &[AttachmentData], room: f32) -> f32 {
    let mut pictures = 0.0;
    let mut chips = 0_u16;
    for data in attachments {
        match recall_drawn::<Drawn>(ctx, list.with(("drawn", &data.id))) {
            Some(drawn) if drawn.thumbnail => pictures += drawn.size.x,
            Some(_) | None => chips = chips.saturating_add(1),
        }
    }
    if chips == 0 {
        return CHIP_WIDTH;
    }
    let gaps = attachments.len().saturating_sub(1) as f32 * LIST_GAP;
    ((room - pictures - gaps) / f32::from(chips)).clamp(MIN_CHIP_WIDTH, CHIP_WIDTH)
}

/// Whether `ui` lies in the attachments of a message composer.
fn in_composer(ui: &Ui) -> bool {
    ui.stack()
        .iter()
        .any(|part| part.tags().contains(COMPOSER_FILES))
}

/// A title over a detail, one line each, in a block of a known height: a row centres it by the
/// height it asks for.
struct Texts<'t> {
    title: &'t str,
    font: egui::FontId,
    detail: Option<(String, Color32)>,
    gap: f32,
}

impl Texts<'_> {
    fn height(&self, theme: &Theme) -> f32 {
        let detail = self.gap + theme.line_height(theme.tokens.font_size_sm);
        theme.line_height(self.font.size) + self.detail.as_ref().map_or(0.0, |_| detail)
    }

    /// Draws the texts at most `width` wide, or that wide when `fills`.
    fn show(self, ui: &mut Ui, theme: &Theme, width: f32, fills: bool) {
        let block = vec2(width, self.height(theme));
        ui.allocate_ui_with_layout(block, egui::Layout::top_down(egui::Align::Min), |ui| {
            if fills {
                ui.set_min_width(width);
            }
            ui.spacing_mut().item_spacing.y = self.gap;
            let line = |ui: &mut Ui, text: &str, font: egui::FontId, color: Color32| {
                let height = theme.line_height(font.size);
                let row = egui::Layout::left_to_right(egui::Align::Center);
                ui.allocate_ui_with_layout(vec2(width, height), row, |ui| {
                    ui.set_min_height(height);
                    crate::common::text_cut(ui, text, font, color);
                });
            };
            line(ui, self.title, self.font, theme.text());
            if let Some((detail, color)) = &self.detail {
                let small = theme.font(theme.tokens.font_size_sm, Weight::Regular);
                line(ui, detail, small, *color);
            }
        });
    }
}

/// Starts the next row of a wrapping layout. egui would place a child halfway between the rows,
/// where the room it knows of ends above the new row.
fn next_row(ui: &mut Ui) {
    ui.end_row();
    ui.expand_to_include_y(ui.cursor().top());
}

/// The part of an image of `natural` size that covers a box of `size`, keeping its middle
/// across and its top down (`object-fit: cover; object-position: 50% 0`).
fn cover_uv(natural: Vec2, size: Vec2) -> Rect {
    let scale = (size.x / natural.x).max(size.y / natural.y);
    let shown = vec2(size.x / (natural.x * scale), size.y / (natural.y * scale));
    Rect::from_min_max(
        pos2((1.0 - shown.x) / 2.0, 0.0),
        pos2(f32::midpoint(1.0, shown.x), shown.y),
    )
}

/// What an attachment list's attachments did this frame, by attachment id.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AttachmentListResponse {
    /// An image whose preview button was pressed.
    pub previewed: Option<String>,
    /// A failed upload whose Retry was pressed.
    pub retried: Option<String>,
    /// An attachment whose remove button was pressed.
    pub removed: Option<String>,
    /// An attachment whose Download was pressed while the host downloads files itself.
    pub downloaded: Option<String>,
}

/// What a list remembers while it holds focus or shows its gallery.
#[derive(Clone, Default)]
struct ListMemory {
    /// Only needed to find a neighbour when a focused remove button disappears.
    ids: Vec<String>,
    focused_remove: Option<String>,
    /// The attachment that holds the focus.
    focused: Option<String>,
    /// The gallery's open viewer: the image it shows, and that image's place in the gallery.
    gallery: Option<(String, usize)>,
    /// Where a composer's row scrolls to in the next pass.
    turn_to: Option<f32>,
}

/// The room under a composer's row that is wider than the composer, for its scroll bar.
const BAR_ROOM: f32 = 7.0;

/// A composer's row wider than the composer: the width of the button for the files past its end, as
/// last drawn.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Past {
    button: f32,
}

/// Shows how many attachments of a composer's `row`, which end at `ends`, go past its end, in a
/// button that brings the next of them into view: answers where the row scrolls to
/// (RC-ATTACHMENT-2.6).
fn show_past<R>(
    ui: &mut Ui,
    id: Id,
    row: &egui::scroll_area::ScrollAreaOutput<R>,
    ends: &[f32],
    past: Option<Past>,
) -> Option<f32> {
    let view = row.inner_rect;
    // The row is as high as its files, whatever height was left for it.
    let middle = view.top() + row.content_size.y / 2.0 - past.map_or(0.0, |_| BAR_ROOM / 2.0);
    let full = view.width() + past.map_or(0.0, |past| past.button + LIST_GAP);
    let overflows = row.content_size.x > full + 0.5;
    let hidden = ends.iter().filter(|end| **end > view.right() + 2.0).count();
    let mut turn_to = None;
    let now = overflows.then(|| {
        let kept = past.map_or(0.0, |past| past.button);
        if hidden == 0 {
            return Past { button: kept };
        }
        let name = strings::more_attachments(hidden);
        let button = Button::new(format!("+{hidden}"))
            .variant(Variant::Ghost)
            .size(Size::Sm)
            .tooltip(name.as_str());
        let height = Size::Sm.control_height(Theme::of(ui).tokens);
        let place = Rect::from_min_size(
            pos2(view.right() + LIST_GAP, middle - height / 2.0),
            vec2(kept.max(1.0), height),
        );
        let mut beside = ui.new_child(crate::common::row_in(place).id_salt(id.with("past-button")));
        let pressed = beside.add(button);
        crate::common::access::info_labeled(&pressed, Role::Button, true, &name);
        if pressed.clicked() {
            // On by a row, less the one cut at its end.
            let most = (row.content_size.x - view.width()).max(0.0);
            let on = (view.width() - MIN_CHIP_WIDTH / 2.0).max(MIN_CHIP_WIDTH / 2.0);
            turn_to = Some((row.state.clamped_offset().x + on).min(most));
            ui.ctx().request_repaint();
        }
        Past {
            button: pressed.rect.width(),
        }
    });
    if now != past {
        match now {
            Some(now) => memory::store(ui.ctx(), id.with("past"), now),
            None => ui
                .ctx()
                .data_mut(|data| data.remove::<Past>(id.with("past"))),
        }
        crate::common::lay_out_again(ui.ctx(), past.is_none(), "a composer's files");
    }
    turn_to
}

/// A list of more attachments than this draws only those in view (RC-ATTACHMENT-2.5).
const WINDOWED: usize = 100;

/// What an attachment of a list drew last: its size, whether it showed an image's thumbnail, and
/// what both depend on.
#[derive(Clone, Copy)]
struct Drawn {
    shape: u64,
    size: Vec2,
    thumbnail: bool,
}

/// What an attachment's size and thumbnail depend on.
fn shape_of(data: &AttachmentData, layout: u64) -> u64 {
    egui::util::hash((
        layout,
        (&data.name, &data.media_type, &data.url, &data.thumbnail_url),
        data.dimensions
            .map(|size| (size.x.to_bits(), size.y.to_bits())),
        (data.upload_status(), &data.error, data.size.is_some()),
    ))
}

/// The attachments of one message or of a composer, in order (RC-ATTACHMENT-2): a wrapping
/// list in which each image's thumbnail is a preview button, and removing an attachment keeps
/// the reader's focus on the next remove button, else the previous one, else `final_focus`.
#[must_use = "show it with `.show(ui)`"]
pub struct AttachmentList<'a> {
    attachments: &'a [AttachmentData],
    label: Option<String>,
    removes: bool,
    retries: bool,
    host_downloads: bool,
    schemes: &'a [String],
    final_focus: Option<Id>,
    id_salt: Option<egui::IdSalt>,
}

impl<'a> AttachmentList<'a> {
    /// A list of `attachments`.
    pub fn new(attachments: &'a [AttachmentData]) -> Self {
        Self {
            attachments,
            label: None,
            removes: false,
            retries: false,
            host_downloads: false,
            schemes: &[],
            final_focus: None,
            id_salt: None,
        }
    }

    setters! {
        /// The list's name; `attachmentList` by default.
        label(label: impl Into<String>) = Some(label.into());
        /// Every attachment ends with a remove button.
        removes(removes: bool) = removes;
        /// Every failed upload offers Retry.
        retries(retries: bool) = retries;
        /// Download reports the attachment for the host to save, rather than opening its address.
        host_downloads(host_downloads: bool) = host_downloads;
        /// More address schemes the host's image loaders serve; see [`Attachment::schemes`].
        schemes(schemes: &'a [String]) = schemes;
        /// Where focus goes when the last attachment is removed from its remove button, such as the
        /// composer's input.
        final_focus(id: Id) = Some(id);
        /// Names the list's kept state; its place by default.
        id_salt(id_salt: impl std::hash::Hash + fmt::Debug) = Some(egui::IdSalt::new(id_salt));
    }

    /// Shows the list; an empty list draws nothing.
    pub fn show(self, ui: &mut Ui) -> AttachmentListResponse {
        crate::common::upright(ui, |ui| self.show_upright(ui))
    }

    /// [`Self::show`] in a layout that runs down from the top left.
    fn show_upright(self, ui: &mut Ui) -> AttachmentListResponse {
        let id = match &self.id_salt {
            Some(salt) => ui.make_persistent_id(("attachment-list", salt)),
            None => memory::own_id(ui, "attachment-list"),
        };
        let mut memory: ListMemory = ui.ctx().data_mut(|d| d.remove_temp(id)).unwrap_or_default();
        // RC-ATTACHMENT-2.4: the attachment whose remove button held focus is gone.
        let present = |key: &String| self.attachments.iter().any(|data| &data.id == key);
        let mut focus_next = None;
        let mut focus_final = self.attachments.is_empty() && memory.gallery.is_some();
        if let Some(gone) = memory.focused_remove.take()
            && !present(&gone)
        {
            let at = memory.ids.iter().position(|id| *id == gone).unwrap_or(0);
            if self.removes {
                focus_next = crate::fit::nearest(&memory.ids, at, present);
            }
            focus_final = focus_next.is_none();
        }
        if focus_final && let Some(target) = self.final_focus {
            ui.memory_mut(|m| m.request_focus(target));
        }
        let mut out = AttachmentListResponse::default();
        if self.attachments.is_empty() {
            return out;
        }
        let in_row = self.attachments.len() > 1;
        let mut focused_remove = None;
        let mut gallery = Vec::new();
        let focused = memory.focused.take();
        let focused =
            focused.and_then(|key| self.attachments.iter().position(|data| data.id == key));
        let members = crate::common::access::Members::of(ui);
        // RC-ATTACHMENT-2.6: a composer's files stand in one row that scrolls sideways.
        let one_row = in_composer(ui);
        let past = memory::load::<Past>(ui.ctx(), id.with("past")).filter(|_| one_row);
        // The button for the files past the row's end stands beside them.
        let room = ui.available_width() - past.map_or(0.0, |past| past.button + LIST_GAP);
        let chip_width = if one_row {
            row_chip_width(ui.ctx(), id, self.attachments, ui.available_width())
        } else {
            CHIP_WIDTH
        };
        let layout = egui::util::hash((
            one_row,
            in_row,
            chip_width.to_bits(),
            self.retries,
            self.schemes,
        ));
        let turn_to = memory.turn_to.take();
        // Where each attachment of a row ends.
        let mut ends = Vec::new();
        let body = |ui: &mut Ui| {
            ui.spacing_mut().item_spacing = vec2(LIST_GAP, LIST_GAP);
            for (index, data) in self.attachments.iter().enumerate() {
                let mut attachment = Attachment::new(data)
                    .previews(true)
                    .retries(self.retries)
                    .removes(self.removes)
                    .host_downloads(self.host_downloads)
                    .schemes(self.schemes);
                attachment.in_row = in_row;
                attachment.chip_width = chip_width;
                attachment.list = Some(id);
                attachment.focus_remove = focus_next == Some(&data.id);
                // One out of view is not drawn: it wraps by the width it drew last.
                let drawn_id = id.with(("drawn", &data.id));
                let shape = shape_of(data, layout);
                let last =
                    recall_drawn::<Drawn>(ui.ctx(), drawn_id).filter(|last| last.shape == shape);
                let left = ui.available_size_before_wrap().x;
                if !one_row
                    && ui.cursor().min.x > ui.max_rect().left() + 0.5
                    && last.is_some_and(|last| last.size.x > left)
                {
                    next_row(ui);
                }
                // Those around the one with the focus stay, so that Tab goes on to them.
                let held = attachment.focus_remove
                    || focused.is_some_and(|focused| focused.abs_diff(index) <= 1);
                if self.attachments.len() > WINDOWED
                    && !held
                    && let Some(last) = last
                {
                    let rect = Rect::from_min_size(ui.cursor().min, last.size);
                    if !ui.clip_rect().expand(last.size.y).intersects(rect) {
                        ui.allocate_space(last.size);
                        ends.push(rect.right());
                        // The viewer pages through every image, in view or not.
                        if last.thumbnail {
                            gallery.push(data);
                        }
                        continue;
                    }
                }
                let shown = attachment.show(ui);
                let drawn = Drawn {
                    shape,
                    size: shown.response.rect.size(),
                    thumbnail: shown.thumbnail,
                };
                keep_drawn(ui.ctx(), drawn_id, drawn);
                ends.push(shown.response.rect.right());
                if crate::focus::inside(ui, Some(shown.response.rect)) {
                    memory.focused = Some(data.id.clone());
                }
                if shown.remove.as_ref().is_some_and(Response::has_focus) {
                    focused_remove = Some(data.id.clone());
                }
                let events = shown.events;
                let mark = |flag: bool, slot: &mut Option<String>| {
                    if flag {
                        *slot = Some(data.id.clone());
                    }
                };
                mark(events.previewed && shown.thumbnail, &mut out.previewed);
                if shown.thumbnail {
                    gallery.push(data);
                }
                mark(events.retried, &mut out.retried);
                mark(events.removed, &mut out.removed);
                mark(events.downloaded, &mut out.downloaded);
            }
        };
        let area = if one_row {
            let shown = ui
                .scope(|ui| {
                    crate::common::keep_bars_shown(&mut ui.spacing_mut().scroll);
                    // The wheel turns the row, as it has no other way to go.
                    ui.style_mut().always_scroll_the_only_direction = true;
                    let mut row = egui::ScrollArea::horizontal()
                        .id_salt(id.with("row"))
                        .max_width(room.max(MIN_CHIP_WIDTH));
                    if let Some(offset) = turn_to {
                        row = row.horizontal_scroll_offset(offset);
                    }
                    row.show_revealing(ui, |ui| {
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 0.0;
                            ui.horizontal_top(body);
                            if past.is_some() {
                                ui.add_space(BAR_ROOM);
                            }
                        })
                    })
                })
                .inner;
            crate::common::hold_strip_wheel(ui, &shown, 0);
            memory.turn_to = show_past(ui, id, &shown, &ends, past);
            shown.inner_rect
        } else {
            ui.allocate_ui_with_layout(
                vec2(ui.available_width(), 0.0),
                egui::Layout::left_to_right(egui::Align::Min).with_main_wrap(true),
                body,
            )
            .response
            .rect
        };
        let label = self
            .label
            .unwrap_or_else(|| strings::ATTACHMENT_LIST.to_owned());
        let list = ui.interact(area, id.with("list"), Sense::hover());
        list.describe(&|| WidgetInfo::labeled(Role::List, true, &label));
        members.join(&list);
        let ids = self.attachments.iter().map(|data| &data.id);
        if focused_remove.is_some() && !memory.ids.iter().eq(ids.clone()) {
            memory.ids = ids.cloned().collect();
        }
        memory.focused_remove = focused_remove;
        if let Some(pressed) = &out.previewed {
            let at = gallery
                .iter()
                .position(|item| item.id == *pressed)
                .unwrap_or(0);
            memory.gallery = Some((pressed.clone(), at));
        }
        let kept = crate::focus::recover(ui, id, area, None);
        crate::focus::watch_area(ui, area, id);
        // RC-ATTACHMENT-2.2: the viewer ends with its gallery's last image.
        let ended = memory.gallery.is_some() && gallery.is_empty();
        let heir = if ended {
            self.final_focus
                .or_else(|| crate::focus::first_in(ui, area))
        } else {
            self.final_focus.filter(|_| !kept)
        };
        if let Some(target) = heir {
            ui.memory_mut(|m| m.request_focus(target));
        }
        if let Some(downloaded) = show_gallery(
            ui,
            id,
            &gallery,
            self.schemes,
            self.host_downloads,
            &mut memory,
        ) {
            out.downloaded = Some(downloaded);
        }
        if memory.focused.is_some()
            || memory.focused_remove.is_some()
            || memory.gallery.is_some()
            || memory.turn_to.is_some()
        {
            memory::store(ui.ctx(), id, memory);
        }
        out
    }
}

/// RC-ATTACHMENT-2.2: the media viewer over the listed images that show a thumbnail, while a
/// preview opened it. It follows the list: a departed image gives way to the one now at its
/// place, else the last; an empty gallery ends it. Returns a host download.
fn show_gallery(
    ui: &Ui,
    id: Id,
    gallery: &[&AttachmentData],
    schemes: &[String],
    host_downloads: bool,
    memory: &mut ListMemory,
) -> Option<String> {
    let (mut shown, at) = memory.gallery.take()?;
    if gallery.is_empty() {
        return None;
    }
    let at = if let Some(at) = gallery.iter().position(|item| item.id == shown) {
        at
    } else {
        let at = at.min(gallery.len() - 1);
        if let Some(item) = gallery.get(at) {
            shown.clone_from(&item.id);
        }
        at
    };
    let mut open = true;
    // Only an open viewer needs owned names and addresses for the whole list.
    let items: Vec<_> = gallery
        .iter()
        .map(|data| gallery_item(data, schemes, host_downloads))
        .collect();
    let response = crate::MediaViewer::new(id.with("gallery"), &items)
        .selected(&mut shown)
        .host_downloads(host_downloads)
        .show(ui.ctx(), &mut open);
    let at = gallery
        .iter()
        .position(|item| item.id == shown)
        .unwrap_or(at);
    memory.gallery = open.then_some((shown, at));
    response.downloaded
}

/// An image of the gallery: its safe address, else its thumbnail, and Download once complete.
fn gallery_item(
    data: &AttachmentData,
    schemes: &[String],
    host_downloads: bool,
) -> crate::MediaItem {
    let safe = |url: &&str| is_safe_url(url, schemes);
    let thumbnail = data.thumbnail_url.as_deref().filter(safe);
    let url = data.url.as_deref().filter(safe);
    // The thumbnail already identified an image, even for application/octet-stream.
    let mut item =
        crate::MediaItem::new(&data.id, &data.name, url.or(thumbnail).unwrap_or_default());
    if let Some(thumbnail) = thumbnail {
        item = item.thumbnail(thumbnail);
    }
    if data.upload_status() == AttachmentStatus::Complete
        && let Some(url) = url.filter(|url| crate::safe_url::offers_download(url, host_downloads))
    {
        item = item.download(url);
    }
    item
}

/// The size of a composed attachment: its media box and padding.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AttachmentPartsSize {
    /// 18px media.
    Xs,
    /// 24px media.
    Sm,
    /// 32px media, the default.
    #[default]
    Md,
}

/// The media of a composed attachment.
enum Media {
    Glyph(Glyph),
    Image(ImageSource<'static>),
}

/// An attachment composed from parts, after shadcn/ui's attachment (RC-ATTACHMENT-3.1): media
/// (a glyph or an image) beside its title and description, or above them when vertical, and
/// small ghost icon actions at the end.
#[must_use = "show it with `.show(ui)`"]
pub struct AttachmentParts {
    title: String,
    description: Option<String>,
    media: Option<Media>,
    actions: Vec<(Glyph, String)>,
    size: AttachmentPartsSize,
    vertical: bool,
    status: AttachmentStatus,
}

/// What a composed attachment's actions did.
#[derive(Debug)]
pub struct AttachmentPartsResponse {
    /// The whole attachment.
    pub response: Response,
    /// The index of the action pressed this frame.
    pub action: Option<usize>,
}

impl AttachmentParts {
    /// A composed attachment titled `title`, such as the file's name.
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            description: None,
            media: None,
            actions: Vec::new(),
            size: AttachmentPartsSize::Md,
            vertical: false,
            status: AttachmentStatus::Complete,
        }
    }

    setters! {
        /// A detail under the title, such as the file's size.
        description(description: impl Into<String>) = Some(description.into());
        /// A glyph as the media.
        glyph(glyph: Glyph) => media = Some(Media::Glyph(glyph));
        /// An image as the media, covering its box.
        image(source: impl Into<ImageSource<'static>>) => media = Some(Media::Image(source.into()));
    }

    /// One more command at the end: a small ghost icon button named `label`.
    pub fn action(mut self, glyph: Glyph, label: impl Into<String>) -> Self {
        self.actions.push((glyph, label.into()));
        self
    }

    setters! {
        /// The size: the media box and the padding.
        size(size: AttachmentPartsSize) = size;
        /// Media above the content (140px wide) rather than beside it.
        vertical(vertical: bool) = vertical;
        /// An error draws the border, media and description in the danger tone.
        status(status: AttachmentStatus) = status;
    }

    /// Shows the attachment.
    pub fn show(self, ui: &mut Ui) -> AttachmentPartsResponse {
        let theme = Theme::of(ui);
        let tokens = theme.tokens;
        let error = self.status == AttachmentStatus::Error;
        // `--ref-attachment-media` 32/24/18px, `gap` 8/6/4px, `padding` 6/4/(2px 4px).
        let (media, gap, padding) = match self.size {
            AttachmentPartsSize::Md => (32.0, 8.0, Margin::same(6)),
            AttachmentPartsSize::Sm => (24.0, 6.0, Margin::same(4)),
            AttachmentPartsSize::Xs => (18.0, 4.0, Margin::symmetric(4, 2)),
        };
        let font_size = if self.size == AttachmentPartsSize::Xs {
            tokens.font_size_sm
        } else {
            tokens.font_size_md
        };
        let mut action = None;
        let inner = Frame::new()
            .fill(theme.surface())
            .stroke(Stroke::new(
                1.0,
                if error {
                    tokens.danger.color()
                } else {
                    theme.border()
                },
            ))
            .corner_radius(rusty_theme::radius(tokens.radius))
            .inner_margin(padding)
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing = vec2(gap, gap);
                if self.vertical {
                    ui.set_width(140.0 - 14.0);
                }
                let ink = if error {
                    tokens.danger.color()
                } else {
                    theme.muted()
                };
                let texts = Texts {
                    title: &self.title,
                    font: theme.font(font_size, Weight::Medium),
                    detail: self.description.clone().map(|text| (text, ink)),
                    gap: 0.0,
                };
                let control = if self.actions.is_empty() {
                    0.0
                } else {
                    Size::Sm.control_height(tokens)
                };
                let shown_media = self.media.as_ref().map_or(0.0, |_| media);
                let row_height = texts.height(&theme).max(shown_media).max(control);
                let body = |ui: &mut Ui| {
                    let media_size = if self.vertical {
                        Vec2::splat(ui.available_width())
                    } else {
                        Vec2::splat(media)
                    };
                    if let Some(kind) = &self.media {
                        let (rect, _) = ui.allocate_exact_size(media_size, Sense::hover());
                        let corner = rusty_theme::radius(tokens.radius_sm);
                        let (fill, ink) = if error {
                            (
                                Theme::mix(
                                    Color32::TRANSPARENT,
                                    tokens.danger.color(),
                                    tokens.tint_subtle,
                                ),
                                tokens.danger.color(),
                            )
                        } else {
                            (theme.hover(), theme.muted())
                        };
                        ui.painter().rect_filled(rect, corner, fill);
                        match kind {
                            Media::Glyph(glyph) => {
                                let side = (rect.width() * 0.6).min(tokens.icon_size_lg);
                                glyph.paint(
                                    ui.painter(),
                                    Rect::from_center_size(rect.center(), Vec2::splat(side)),
                                    ink,
                                );
                            }
                            Media::Image(source) => {
                                if let Ok(TexturePoll::Ready { texture }) =
                                    EguiImage::new(source.clone())
                                        .load_for_size(ui.ctx(), rect.size())
                                {
                                    EguiImage::new((texture.id, texture.size))
                                        .uv(cover_uv(texture.size, rect.size()))
                                        .corner_radius(corner)
                                        .paint_at(ui, rect);
                                }
                            }
                        }
                    }
                    let actions_width =
                        self.actions.len() as f32 * (Size::Sm.control_height(tokens) + 2.0);
                    let content_width = if self.vertical {
                        ui.available_width()
                    } else {
                        (ui.available_width() - actions_width - gap).max(60.0)
                    };
                    texts.show(ui, &theme, content_width, false);
                    let actions = |ui: &mut Ui| {
                        ui.spacing_mut().item_spacing.x = 2.0;
                        for (index, (glyph, label)) in self.actions.iter().enumerate() {
                            let pressed = ui
                                .add(
                                    Button::icon(*glyph, label.as_str())
                                        .variant(Variant::Ghost)
                                        .size(Size::Sm),
                                )
                                .clicked();
                            if pressed {
                                action = Some(index);
                            }
                        }
                    };
                    if !self.actions.is_empty() {
                        if self.vertical {
                            ui.horizontal(actions);
                        } else {
                            ui.scope(actions);
                        }
                    }
                };
                if self.vertical {
                    ui.vertical(body);
                } else {
                    // Its own height: a layout centred on the whole space grows with a parent
                    // that grows with it (a scrolling group).
                    let row = vec2(ui.available_width(), row_height);
                    ui.allocate_ui_with_layout(
                        row,
                        egui::Layout::left_to_right(egui::Align::Center),
                        body,
                    );
                }
            });
        AttachmentPartsResponse {
            response: inner.response,
            action,
        }
    }
}

/// A row of composed attachments that scrolls sideways when they do not fit
/// (RC-ATTACHMENT-3.2, `.ui-attachment-group { gap: 8px }`).
pub fn attachment_group<R>(
    ui: &mut Ui,
    id_salt: impl std::hash::Hash + fmt::Debug,
    add: impl FnOnce(&mut Ui) -> R,
) -> R {
    egui::ScrollArea::horizontal()
        .id_salt(id_salt)
        .show_revealing(ui, |ui| {
            // Tops aligned, as the items of a flex row start: in a centred row each attachment
            // grew the row, and the next one sat lower.
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                add(ui)
            })
            .inner
        })
        .inner
}

#[cfg(test)]
mod tests {
    use super::*;

    // RC-ATTACHMENT-1.1: the kind comes from the media type without parameters, else from the
    // name; the status is `Error` with an error, else `Complete`, unless given.
    #[test]
    fn reads_kinds_from_types_and_names() {
        let mut data = AttachmentData::new("a", "notes.yaml", "");
        assert_eq!(data.kind(), AttachmentKind::Text);
        assert_eq!(data.upload_status(), AttachmentStatus::Complete);
        data.error = Some("Too large".to_owned());
        assert_eq!(data.upload_status(), AttachmentStatus::Error);
        data.status = Some(AttachmentStatus::Uploading);
        assert_eq!(data.upload_status(), AttachmentStatus::Uploading);
        assert_eq!(attachment_kind("text/csv", "x"), AttachmentKind::Text);
        assert_eq!(
            attachment_kind("application/x-xz", "x"),
            AttachmentKind::Archive
        );
        assert_eq!(
            attachment_kind("image/png; q=1", "x"),
            AttachmentKind::Image
        );
        assert_eq!(
            attachment_kind("application/x-7z-compressed", "x"),
            AttachmentKind::Archive
        );
        assert_eq!(
            attachment_kind("application/json", "x"),
            AttachmentKind::Text
        );
        assert_eq!(attachment_kind("", "Report.PDF"), AttachmentKind::Pdf);
        assert_eq!(
            attachment_kind("application/octet-stream", "a.tgz"),
            AttachmentKind::Archive
        );
        assert_eq!(attachment_kind("", "constructor"), AttachmentKind::File);
        assert_eq!(attachment_kind("video/mp4", "a.png"), AttachmentKind::File);
    }

    #[test]
    fn keeps_only_safe_addresses() {
        assert!(is_safe_url("https://example.com/a.png", &[]));
        assert!(is_safe_url("/files/a.png", &[]));
        assert!(is_safe_url("data:image/png;base64,AA", &[]));
        assert!(!is_safe_url("javascript:alert(1)", &[]));
        assert!(!is_safe_url("lab://scene/1", &[]));
        assert!(is_safe_url("lab://scene/1", &["lab".to_owned()]));
        assert!(!is_safe_url("  ", &[]));
        assert!(!is_safe_url("java\tscript:alert(1)", &[]));
        assert!(!is_safe_url(" javascript:alert(1)", &[]));
    }

    #[test]
    fn covers_from_the_top_middle() {
        let uv = cover_uv(vec2(400.0, 100.0), vec2(200.0, 100.0));
        assert_eq!(uv, Rect::from_min_max(pos2(0.25, 0.0), pos2(0.75, 1.0)));
        let uv = cover_uv(vec2(100.0, 400.0), vec2(100.0, 200.0));
        assert_eq!(uv, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 0.5)));
    }
}

//! Images in a comment draft: their pills in the text box, the list of the draft's images with
//! each one's upload state and menu, and the image lines the add-image button and dropped files
//! write (`specs/COMMENT-COMPOSER.md`, RC-COMMENT-COMPOSER-3, after ui-components'
//! `comment-composer-images.tsx` and `rich/comment-image-edit.tsx`).

use std::ops::Range;

use egui::{Rect, Sense, Ui, vec2};
use rusty_theme::{Size, Theme, Weight};

use crate::{
    Button, CommentImageData, CommentImageSegment, CommentImageSize, DropdownMenu, Glyph,
    ImageResolver, InlineError, Input, ProgressBar, Variant, parse_comment_images,
    pending_image_id, serialize_comment_image, strings, token_text::Token,
};

/// Where an image upload stands, as the host reports it (`upload`'s promise and `onProgress`,
/// RC-COMMENT-COMPOSER-3.3).
#[derive(Clone, Debug, PartialEq)]
pub enum ImageUploadStatus {
    /// Still on its way, with the share done when the host knows it (0 to 1).
    Uploading(Option<f32>),
    /// The host could not store it; Retry reports [`CommentComposerImagesResponse::retried`].
    Failed,
    /// Stored: the draft writes `source` in place of the pending one, and `alt` when the reader
    /// gave none.
    Stored {
        /// The host's name for the stored image.
        source: String,
        /// The host's text alternative, if it has one.
        alt: Option<String>,
    },
}

/// An upload the host runs for a pending image of a draft, by the id its pending source names.
#[derive(Clone, Debug, PartialEq)]
pub struct ImageUpload {
    /// The id the pending source names ([`crate::pending_image_source`]).
    pub id: String,
    /// Where it stands.
    pub status: ImageUploadStatus,
    /// An address the file itself loads from while it uploads, such as a `bytes://` key.
    pub preview: Option<String>,
}

impl ImageUpload {
    /// An upload `id` on its way, its share unknown.
    pub fn new(id: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            status: ImageUploadStatus::Uploading(None),
            preview: None,
        }
    }

    /// Where it stands.
    #[must_use]
    pub fn status(mut self, status: ImageUploadStatus) -> Self {
        self.status = status;
        self
    }

    /// An address the file loads from while it uploads.
    #[must_use]
    pub fn preview(mut self, preview: impl Into<String>) -> Self {
        self.preview = Some(preview.into());
        self
    }
}

/// An image file dropped on the composer: the draft already holds it under the pending source of
/// `id`, for the host to upload and report as an [`ImageUpload`] of the same id.
#[derive(Clone, Debug)]
pub struct DroppedImage {
    /// The upload id its pending source names.
    pub id: String,
    /// The file, as egui hands it over.
    pub file: egui::DroppedFileHandle,
}

/// What a composer with images reports, besides the draft (RC-COMMENT-COMPOSER-3).
#[derive(Clone, Debug, Default)]
pub struct CommentComposerImagesResponse {
    /// The add-image button was pressed: the host opens its file chooser and puts the images in
    /// with [`crate::CommentComposer::insert_images`].
    pub add_image: bool,
    /// Image files dropped on the composer this frame, already in the draft as pending images.
    pub dropped: Vec<DroppedImage>,
    /// Dropped files that are not images this composer takes.
    pub refused: usize,
    /// Uploads whose Retry was pressed, by id.
    pub retried: Vec<String>,
    /// Uploads whose pending image left the draft (removed, cut, or the draft submitted or
    /// cleared), by id: the host stops them.
    pub dropped_uploads: Vec<String>,
}

/// Whether a dropped file is an image this composer takes, by its name's extension (`accept`'s
/// `image/*`).
pub(crate) fn takes_file(file: &egui::DroppedFileHandle) -> bool {
    let lower = file.path().to_string_lossy().to_ascii_lowercase();
    [
        ".png", ".jpg", ".jpeg", ".gif", ".webp", ".bmp", ".svg", ".avif",
    ]
    .iter()
    .any(|ext| lower.ends_with(ext))
}

/// An image of the draft, where it stands in the text.
#[derive(Clone, Debug)]
pub(crate) struct DraftImage {
    pub range: Range<usize>,
    pub image: CommentImageData,
}

/// The draft's images, in order.
pub(crate) fn draft_images(text: &str) -> Vec<DraftImage> {
    let mut at = 0;
    let mut out = Vec::new();
    for segment in parse_comment_images(text) {
        let len = segment.text().len();
        if let CommentImageSegment::Image { image, .. } = segment {
            out.push(DraftImage {
                range: at..at + len,
                image,
            });
        }
        at += len;
    }
    out
}

/// The upload ids the draft's pending images name.
pub(crate) fn pending_ids(text: &str) -> Vec<String> {
    draft_images(text)
        .into_iter()
        .filter_map(|d| pending_image_id(&d.image.source).map(str::to_owned))
        .collect()
}

/// The runs of a raw image token the pill shows: its alt text without quoting backslashes or the
/// size word.
fn alt_runs(raw: &str, start: usize, sized: bool) -> Vec<Range<usize>> {
    let bytes = raw.as_bytes();
    let mut runs = Vec::new();
    let mut run_start = 2;
    let mut i = 2;
    let mut bar = None;
    while let Some(&byte) = bytes.get(i)
        && byte != b']'
    {
        match byte {
            b'\\' => {
                if i > run_start {
                    runs.push(run_start..i);
                }
                run_start = i + 1;
                i += 2;
                continue;
            }
            b'|' => bar = Some((runs.len(), i)),
            _ => {}
        }
        i += 1;
    }
    if i > run_start {
        runs.push(run_start..i);
    }
    if sized && let Some((count, at)) = bar {
        // The size word goes with its bar, and the spaces before the bar.
        runs.truncate(count + 1);
        if let Some(last) = runs.last_mut() {
            last.end = at.min(last.end);
            while last.end > last.start && bytes.get(last.end - 1) == Some(&b' ') {
                last.end -= 1;
            }
        }
        runs.retain(|run| !run.is_empty());
    }
    runs.into_iter()
        .map(|run| start + run.start..start + run.end)
        .collect()
}

/// The draft's images as pills: each shows its picture (the host's address, or a pending
/// upload's preview) and its alt text.
pub(crate) fn image_tokens(text: &str, pictures: &Pictures<'_>) -> Vec<Token> {
    draft_images(text)
        .into_iter()
        .map(|draft| {
            let raw = text.get(draft.range.clone()).unwrap_or_default();
            let picture = pictures.of(&draft.image);
            Token {
                shown: alt_runs(raw, draft.range.start, draft.image.size.is_some()),
                range: draft.range,
                label: label_of(&draft.image),
                picture,
            }
        })
        .collect()
}

/// Where the draft's pictures load from: the host's addresses for stored images, and for pending
/// ones the upload's preview.
pub(crate) struct Pictures<'p> {
    pub resolve: ImageResolver<'p>,
    pub uploads: &'p [ImageUpload],
}

impl Pictures<'_> {
    /// The address an image's picture loads from.
    pub(crate) fn of(&self, image: &CommentImageData) -> Option<String> {
        match pending_image_id(&image.source) {
            Some(id) => self
                .uploads
                .iter()
                .find(|u| u.id == id)
                .and_then(|u| u.preview.clone()),
            None => (self.resolve)(&image.source),
        }
    }
}

/// What names an image: its alt text, else "Image".
pub(crate) fn label_of(image: &CommentImageData) -> String {
    if image.alt.is_empty() {
        strings::SIGNATURE_IMAGE.to_owned()
    } else {
        image.alt.clone()
    }
}

/// Puts `images` in at byte `caret` on a line of their own, sharing it with spaces between them;
/// answers the text and the byte after the line.
pub(crate) fn insert_image_line(
    text: &str,
    caret: usize,
    images: &[CommentImageData],
) -> (String, usize) {
    let tokens: Vec<String> = images
        .iter()
        .filter_map(|image| serialize_comment_image(image).ok())
        .collect();
    if tokens.is_empty() {
        return (text.to_owned(), caret);
    }
    let caret = caret.min(text.len());
    let mut line = String::new();
    if caret > 0 && !text.get(..caret).unwrap_or_default().ends_with('\n') {
        line.push('\n');
    }
    line.push_str(&tokens.join(" "));
    let mut after = caret + line.len();
    if !text.get(caret..).unwrap_or_default().starts_with('\n') {
        line.push('\n');
        after += 1;
    }
    let mut out = String::with_capacity(text.len() + line.len());
    out.push_str(text.get(..caret).unwrap_or_default());
    out.push_str(&line);
    out.push_str(text.get(caret..).unwrap_or_default());
    (out, after)
}

/// The text with the image token at `range` rewritten as `image`, or taken out with `None`.
pub(crate) fn rewrite_image(
    text: &str,
    range: &Range<usize>,
    image: Option<&CommentImageData>,
) -> String {
    let token = match image {
        Some(image) => match serialize_comment_image(image) {
            Ok(token) => token,
            Err(_) => return text.to_owned(),
        },
        None => String::new(),
    };
    let mut end = range.end;
    if image.is_none() && text.get(end..).unwrap_or_default().starts_with(' ') {
        end += 1;
    }
    format!(
        "{}{token}{}",
        text.get(..range.start).unwrap_or_default(),
        text.get(end..).unwrap_or_default()
    )
}

/// What the image list asks of the draft this frame.
#[derive(Default)]
pub(crate) struct ListEvents {
    /// Rewrite the image at this range (`None` takes it out).
    pub rewrite: Option<(Range<usize>, Option<CommentImageData>)>,
    /// Upload ids to retry.
    pub retried: Vec<String>,
}

/// `.ui-comment-composer__image`'s thumbnail: 32 px square.
const THUMB: f32 = 32.0;

/// The draft's images below the text box: each with its thumbnail and name, its upload's
/// progress or failure, and its menu of sizes, description and Remove (RC-COMMENT-COMPOSER-3.4).
pub(crate) fn image_list(
    ui: &mut Ui,
    id: egui::Id,
    text: &str,
    pictures: &Pictures<'_>,
    enabled: bool,
) -> ListEvents {
    let mut events = ListEvents::default();
    let images = draft_images(text);
    if images.is_empty() {
        return events;
    }
    let theme = Theme::of(ui);
    let editing_id = id.with("editing");
    let mut editing: Option<Editing> = ui.data_mut(|d| d.remove_temp(editing_id));
    // The image being described, wherever it stands now: its source and which of that source's
    // images it is, or the source its finished upload was stored under.
    let mut edited = None;
    if let Some(editing) = &mut editing {
        if let Some(stored) = stored_source(&editing.source, pictures.uploads)
            && !images.iter().any(|d| d.image.source == editing.source)
        {
            stored.clone_into(&mut editing.source);
            editing.occurrence = 0;
        }
        edited = images
            .iter()
            .enumerate()
            .filter(|(_, d)| d.image.source == editing.source)
            .nth(editing.occurrence)
            .map(|(index, _)| index);
    }
    // An image that left the draft takes its editor with it.
    let mut editing = editing.filter(|_| edited.is_some() && enabled);
    for (index, draft) in images.iter().enumerate() {
        ui.push_id(("image", index), |ui| {
            let row = Row {
                draft,
                occurrence: images
                    .get(..index)
                    .unwrap_or_default()
                    .iter()
                    .filter(|d| d.image.source == draft.image.source)
                    .count(),
                edited: edited == Some(index),
                enabled,
            };
            image_row(ui, &row, pictures, &theme, &mut editing, &mut events);
        });
    }
    if let Some(editing) = editing {
        ui.data_mut(|d| d.insert_temp(editing_id, editing));
    }
    events
}

/// The source a pending image's upload was stored under, once it is.
fn stored_source<'u>(source: &str, uploads: &'u [ImageUpload]) -> Option<&'u str> {
    let id = pending_image_id(source)?;
    uploads
        .iter()
        .find(|upload| upload.id == id)
        .and_then(|upload| match &upload.status {
            ImageUploadStatus::Stored { source, .. } => Some(source.as_str()),
            ImageUploadStatus::Uploading(_) | ImageUploadStatus::Failed => None,
        })
}

/// An image's open description editor. It names its image by source, since images before it may
/// leave the draft while it is open.
#[derive(Clone, Debug, Default)]
struct Editing {
    source: String,
    /// Which of the draft's images of that source.
    occurrence: usize,
    alt: String,
    /// The field takes focus until this pass: the menu hands focus back to its button as it
    /// closes.
    focus_until: u64,
}

/// One image of the list.
struct Row<'d> {
    draft: &'d DraftImage,
    occurrence: usize,
    /// Its description is being edited.
    edited: bool,
    enabled: bool,
}

/// One image of the list.
fn image_row(
    ui: &mut Ui,
    row: &Row<'_>,
    pictures: &Pictures<'_>,
    theme: &Theme,
    editing: &mut Option<Editing>,
    events: &mut ListEvents,
) {
    let Row { draft, enabled, .. } = *row;
    let mut menu_button = None;
    let image = &draft.image;
    let pending = pending_image_id(&image.source);
    let upload = pending.and_then(|id| pictures.uploads.iter().find(|u| u.id == id));
    let picture = pictures.of(image);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing = vec2(8.0, 0.0);
        let (rect, _) = ui.allocate_exact_size(vec2(THUMB, THUMB), Sense::hover());
        paint_thumb(ui, rect, picture.as_deref(), theme);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing = vec2(0.0, 2.0);
            let name = egui::RichText::new(label_of(image))
                .font(theme.font(theme.tokens.font_size, Weight::Regular))
                .color(theme.text());
            ui.add(egui::Label::new(name).truncate());
            match (pending, upload.map(|u| &u.status)) {
                (Some(_), Some(ImageUploadStatus::Uploading(share))) => {
                    let bar = match share {
                        Some(share) => ProgressBar::new(*share),
                        None => ProgressBar::indeterminate(),
                    };
                    ui.add(
                        bar.label(strings::IMAGE_UPLOADING)
                            .show_value(false)
                            .size(Size::Sm)
                            .width(160.0),
                    );
                }
                (Some(id), status) => {
                    // Failed, or an upload the host no longer knows: no Retry for that one.
                    let mut error = InlineError::new(strings::IMAGE_UPLOAD_FAILED);
                    if matches!(status, Some(ImageUploadStatus::Failed)) {
                        error = error.retry();
                    }
                    if error.show(ui).retry {
                        events.retried.push(id.to_owned());
                    }
                }
                (None, _) if picture.is_none() => {
                    ui.label(
                        egui::RichText::new(strings::IMAGE_MISSING)
                            .font(theme.font(theme.tokens.font_size_sm, Weight::Regular))
                            .color(theme.muted()),
                    );
                }
                (None, _) => {}
            }
        });
        if enabled {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                menu_button = Some(image_menu(ui, row, editing, events));
            });
        }
    });
    if row.edited
        && let Some(open) = editing.as_mut()
    {
        let closed = description_editor(ui, open);
        if closed == Some(true) {
            let mut changed = image.clone();
            open.alt.trim().clone_into(&mut changed.alt);
            events.rewrite = Some((draft.range.clone(), Some(changed)));
        }
        if closed.is_some() {
            *editing = None;
            if let Some(id) = menu_button {
                ui.memory_mut(|m| m.request_focus(id));
            }
        }
    }
}

/// The description's field with Cancel and Save: answers whether to save once it closes, by a
/// button, Enter or Escape.
fn description_editor(ui: &mut Ui, editing: &mut Editing) -> Option<bool> {
    let mut closed = None;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        let field = ui.add(
            Input::new(&mut editing.alt)
                .label(strings::IMAGE_DESCRIPTION)
                .width(240.0_f32.min(ui.available_width())),
        );
        // egui takes focus off a field on Escape before the pass starts.
        let had_focus = field.has_focus() || field.lost_focus();
        if had_focus && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter)) {
            closed = Some(true);
        } else if had_focus
            && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
        {
            closed = Some(false);
        }
        if !field.has_focus() && ui.ctx().cumulative_pass_nr() <= editing.focus_until {
            field.request_focus();
            ui.ctx().request_repaint();
        }
        let cancel = Button::new(strings::CANCEL)
            .variant(Variant::Ghost)
            .size(Size::Sm);
        if ui.add(cancel).clicked() {
            closed = Some(false);
        }
        let save = Button::new(strings::SAVE)
            .variant(Variant::Primary)
            .size(Size::Sm);
        if ui.add(save).clicked() {
            closed = Some(true);
        }
    });
    closed
}

/// The image's menu: its sizes as check items, Edit description and Remove image. Answers its
/// button's id.
fn image_menu(
    ui: &mut Ui,
    row: &Row<'_>,
    editing: &mut Option<Editing>,
    events: &mut ListEvents,
) -> egui::Id {
    let draft = row.draft;
    let trigger = Button::icon(Glyph::EllipsisHorizontal, strings::IMAGE_OPTIONS)
        .variant(Variant::Ghost)
        .size(Size::Sm);
    let (button, _) = DropdownMenu::from_button(trigger).show(ui, |menu| {
        menu.section(strings::IMAGE_SIZE_TITLE);
        for size in CommentImageSize::ALL {
            let mut checked = draft.image.size == Some(size);
            if menu
                .checkbox(&mut checked, strings::image_size(size))
                .clicked()
            {
                let mut changed = draft.image.clone();
                changed.size = checked.then_some(size);
                events.rewrite = Some((draft.range.clone(), Some(changed)));
            }
        }
        menu.separator();
        if menu.item(strings::EDIT_IMAGE_DESCRIPTION).clicked() {
            *editing = Some(Editing {
                source: draft.image.source.clone(),
                occurrence: row.occurrence,
                alt: draft.image.alt.clone(),
                focus_until: menu.ui().ctx().cumulative_pass_nr() + 2,
            });
            menu.ui().ctx().request_repaint();
        }
        if menu.item(strings::REMOVE_IMAGE).clicked() {
            events.rewrite = Some((draft.range.clone(), None));
        }
    });
    button.id
}

/// A thumbnail: the picture fitted into a framed square, or the image glyph while there is none.
fn paint_thumb(ui: &Ui, rect: Rect, uri: Option<&str>, theme: &Theme) {
    let corner = rusty_theme::radius(theme.tokens.radius_sm);
    ui.painter().rect_filled(rect, corner, theme.canvas());
    let texture = uri.and_then(|uri| {
        match egui::Image::new(uri.to_owned()).load_for_size(ui.ctx(), rect.size()) {
            Ok(egui::load::TexturePoll::Ready { texture }) => Some(texture),
            _ => None,
        }
    });
    if let Some(texture) = texture {
        let natural = texture.size;
        let scale = (rect.width() / natural.x.max(1.0)).min(rect.height() / natural.y.max(1.0));
        egui::Image::from_texture(texture)
            .corner_radius(corner)
            .paint_at(ui, Rect::from_center_size(rect.center(), natural * scale));
    } else {
        let side = theme.tokens.icon_size_md;
        Glyph::Photo.paint(
            ui.painter(),
            Rect::from_center_size(rect.center(), vec2(side, side)),
            theme.muted(),
        );
    }
    ui.painter().rect_stroke(
        rect,
        corner,
        egui::Stroke::new(1.0, theme.border()),
        egui::StrokeKind::Inside,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    // RC-COMMENT-COMPOSER-3.4: a pill shows the alt text, without quoting or the size word.
    #[test]
    fn pills_show_the_alt_text() {
        let text = r"Hi ![Pump \| curve | small](asset:1) there";
        let resolve = |s: &str| Some(format!("bytes://{s}"));
        let pictures = Pictures {
            resolve: &resolve,
            uploads: &[],
        };
        let tokens = image_tokens(text, &pictures);
        assert_eq!(tokens.len(), 1);
        let shown: String = tokens[0]
            .shown
            .iter()
            .map(|r| text.get(r.clone()).unwrap_or_default())
            .collect();
        assert_eq!(shown, "Pump | curve");
        assert_eq!(tokens[0].picture.as_deref(), Some("bytes://asset:1"));
        assert_eq!(
            text.get(tokens[0].range.clone()).unwrap_or_default(),
            r"![Pump \| curve | small](asset:1)"
        );
    }

    // RC-COMMENT-COMPOSER-3.2: added images stand on a line of their own.
    #[test]
    fn added_images_take_a_line() {
        let images = [
            CommentImageData::new("a", "A"),
            CommentImageData::new("b", "").size(CommentImageSize::Small),
        ];
        let (text, after) = insert_image_line("See this", 8, &images);
        assert_eq!(text, "See this\n![A](a) ![|small](b)\n");
        assert_eq!(after, text.len());
        let (text, _) = insert_image_line("Top\nEnd", 4, &images[..1]);
        assert_eq!(text, "Top\n![A](a)\nEnd");
    }

    // RC-COMMENT-COMPOSER-3.4: the menu rewrites or removes the token.
    #[test]
    fn rewrites_an_image() {
        let text = "x ![A](a) y";
        let range = draft_images(text)[0].range.clone();
        let sized = CommentImageData::new("a", "A").size(CommentImageSize::Full);
        assert_eq!(
            rewrite_image(text, &range, Some(&sized)),
            "x ![A|full](a) y"
        );
        assert_eq!(rewrite_image(text, &range, None), "x y");
    }
}

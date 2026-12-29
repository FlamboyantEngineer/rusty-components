//! A comment's images as the reader sees them: alone or in a row on a line of images only, at the
//! text's height inside a sentence, and in the media viewer on a press (`specs/COMMENT-THREAD.md`,
//! RC-COMMENT-THREAD-3.6, after ui-components' `comment-text-images.tsx`).

use egui::{
    Id, Rect, Response, Sense, Stroke, StrokeKind, Ui, Vec2, accesskit::Role, load::TexturePoll,
    pos2, vec2,
};
use rusty_theme::{Theme, Weight};

use crate::common::dashed_rect;
use crate::common::memory;
use crate::{
    CommentImageData, CommentImageSegment, CommentImageSize, MediaItem, MediaViewer,
    comment_text::MISSING_PAD, is_image_line, parse_comment_images, strings,
    token_text::paint_contained,
};

/// Where a comment's images load from: the host's address for an image source, such as a
/// `file://` path or a `bytes://` key it registered, or `None` for a source it keeps nothing for
/// (`images.resolve`). The only way an image's address reaches the comment.
pub type ImageResolver<'a> = &'a dyn Fn(&str) -> Option<String>;

/// A run of a comment's text as it draws: text (with its inline images), or a line of images only.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum ImageBlock {
    /// Text, its line breaks kept, without the line breaks a row takes, from byte `at` of the text
    /// as written on, with the number of images in it.
    Text {
        text: String,
        at: usize,
        images: usize,
    },
    /// The images of a line holding only images and spaces.
    Row(Vec<CommentImageData>),
}

/// The text split at its lines of images only: each such line becomes a row, and the line breaks
/// around it go with it (`renderCommentParts`).
pub(crate) fn image_blocks(text: &str) -> Vec<ImageBlock> {
    let mut lines: Vec<Vec<CommentImageSegment>> = vec![Vec::new()];
    for segment in parse_comment_images(text) {
        match segment {
            CommentImageSegment::Text(run) => {
                for (index, part) in run.split('\n').enumerate() {
                    if index > 0 {
                        lines.push(Vec::new());
                    }
                    if !part.is_empty()
                        && let Some(line) = lines.last_mut()
                    {
                        line.push(CommentImageSegment::Text(part.to_owned()));
                    }
                }
            }
            image @ CommentImageSegment::Image { .. } => {
                if let Some(line) = lines.last_mut() {
                    line.push(image);
                }
            }
        }
    }
    let mut blocks = Vec::new();
    let mut text: Option<(String, usize, usize)> = None;
    // Where the next line starts in the text as written.
    let mut next = 0;
    for line in lines {
        let at = next;
        next += line.iter().map(|part| part.text().len()).sum::<usize>() + 1;
        if is_image_line(&line) {
            if let Some((text, at, images)) = text.take() {
                blocks.push(ImageBlock::Text { text, at, images });
            }
            let images = line
                .into_iter()
                .filter_map(|segment| match segment {
                    CommentImageSegment::Image { image, .. } => Some(image),
                    CommentImageSegment::Text(_) => None,
                })
                .collect();
            blocks.push(ImageBlock::Row(images));
            continue;
        }
        let joined: String = line.iter().map(CommentImageSegment::text).collect();
        let held = line
            .iter()
            .filter(|segment| matches!(segment, CommentImageSegment::Image { .. }))
            .count();
        match text.as_mut() {
            Some((run, _, images)) => {
                run.push('\n');
                run.push_str(&joined);
                *images += held;
            }
            None => text = Some((joined, at, held)),
        }
    }
    if let Some((text, at, images)) = text {
        blocks.push(ImageBlock::Text { text, at, images });
    }
    blocks
}

/// The text's images in reading order, for the viewer to page through.
pub(crate) fn gallery_images(blocks: &[ImageBlock]) -> Vec<CommentImageData> {
    let mut images = Vec::new();
    for block in blocks {
        match block {
            ImageBlock::Row(row) => images.extend(row.iter().cloned()),
            ImageBlock::Text { text, .. } => {
                images.extend(
                    parse_comment_images(text)
                        .into_iter()
                        .filter_map(|segment| match segment {
                            CommentImageSegment::Image { image, .. } => Some(image),
                            CommentImageSegment::Text(_) => None,
                        }),
                );
            }
        }
    }
    images
}

/// The viewer of a comment's images: which one is open, kept between frames.
#[derive(Clone, Debug, Default)]
struct Viewer {
    key: String,
    open: bool,
}

/// The images of one comment: their addresses and the viewer they open.
pub(crate) struct Gallery<'a> {
    id: Id,
    resolve: ImageResolver<'a>,
    blocks: &'a [ImageBlock],
    /// The image a press asked the viewer to open, by its place among the text's images.
    pub opened: Option<usize>,
}

impl<'a> Gallery<'a> {
    pub(crate) fn new(id: Id, resolve: ImageResolver<'a>, blocks: &'a [ImageBlock]) -> Self {
        Self {
            id,
            resolve,
            blocks,
            opened: None,
        }
    }

    /// The address of a source, where the host keeps one.
    pub(crate) fn resolve(&self, source: &str) -> Option<String> {
        (self.resolve)(source)
    }

    /// Shows the viewer while it is open, paging through the images that load.
    pub(crate) fn show(self, ui: &Ui) {
        let memory_id = self.id.with("viewer");
        let mut viewer: Viewer = memory::load(ui.ctx(), memory_id).unwrap_or_default();
        if let Some(index) = self.opened {
            viewer = Viewer {
                key: index.to_string(),
                open: true,
            };
        }
        if viewer.open {
            let items: Vec<MediaItem> = gallery_images(self.blocks)
                .iter()
                .enumerate()
                .filter_map(|(index, image)| {
                    let src = (self.resolve)(&image.source)?;
                    let name = if image.alt.is_empty() {
                        strings::view_image("")
                    } else {
                        image.alt.clone()
                    };
                    Some(MediaItem::new(index.to_string(), name, src).alt(image.alt.clone()))
                })
                .collect();
            if items.is_empty() {
                viewer.open = false;
            } else {
                MediaViewer::new(self.id.with("media"), &items)
                    .selected(&mut viewer.key)
                    .show(ui.ctx(), &mut viewer.open);
            }
        }
        memory::store(ui.ctx(), memory_id, viewer);
    }
}

/// `.ui-comment-text__images { gap: 6px }`.
const ROW_GAP: f32 = 6.0;
/// `.ui-comment-text__images { margin: 4px 0 }`.
const ROW_MARGIN: f32 = 4.0;
/// `.ui-comment-text__image-picture { max-height: 320px }`.
const MAX_HEIGHT: f32 = 320.0;
/// `.ui-comment-text__images > .ui-comment-text__image { min-width: 48px }`.
const MIN_SHARE: f32 = 48.0;
/// `.ui-comment-text__image[data-size='small'] { width: min(100%, 96px) }`.
const SMALL_WIDTH: f32 = 96.0;

/// The width an image of a row takes: its size's, or an even share of what the sized ones leave.
fn row_widths(images: &[CommentImageData], width: f32) -> Vec<f32> {
    let sized = |size: CommentImageSize| match size {
        CommentImageSize::Small => SMALL_WIDTH.min(width),
        CommentImageSize::Medium => (width / 2.0 - ROW_GAP / 2.0).min(width),
        CommentImageSize::Full => width,
    };
    let taken: f32 = images.iter().filter_map(|i| i.size).map(sized).sum();
    let shares = images.iter().filter(|i| i.size.is_none()).count();
    let gaps = ROW_GAP * images.len().saturating_sub(1) as f32;
    let share = if shares == 0 {
        0.0
    } else {
        ((width - taken - gaps) / shares as f32).clamp(MIN_SHARE.min(width), width)
    };
    images
        .iter()
        .map(|image| image.size.map_or(share, sized))
        .collect()
}

/// The texture of an address, loaded for a box of `size`, with its own size once known.
fn texture(ui: &Ui, uri: &str, size: Vec2) -> Option<(Option<egui::load::SizedTexture>, Vec2)> {
    match egui::Image::new(uri.to_owned()).load_for_size(ui.ctx(), size) {
        Ok(TexturePoll::Ready { texture }) => Some((Some(texture), texture.size)),
        Ok(TexturePoll::Pending { size }) => Some((None, size.unwrap_or(Vec2::ZERO))),
        Err(_) => None,
    }
}

/// The box a picture of natural `natural` size takes at `width`: its height by its aspect, under
/// the cap; square while it loads.
fn picture_size(natural: Vec2, width: f32) -> Vec2 {
    let height = if natural.x > 0.0 && natural.y > 0.0 {
        width * natural.y / natural.x
    } else {
        width * 0.75
    };
    vec2(width, height.min(MAX_HEIGHT))
}

/// `.ui-comment-text__image-picture`: the picture fitted into `rect` (`object-fit: contain`) on
/// the canvas, inside a border at the small radius.
pub(crate) fn paint_picture(
    ui: &Ui,
    rect: Rect,
    texture: Option<egui::load::SizedTexture>,
    theme: &Theme,
) {
    let corner = rusty_theme::radius(theme.tokens.radius_sm);
    let painter = ui.painter();
    painter.rect_filled(rect, corner, theme.canvas());
    if let Some(texture) = texture {
        paint_contained(ui, rect, texture, corner);
    }
    painter.rect_stroke(
        rect,
        corner,
        Stroke::new(1.0, theme.border()),
        StrokeKind::Inside,
    );
}

/// `.ui-comment-text__image[data-missing]`: the alt text, else `imageMissing`, muted in a dashed
/// border.
pub(crate) fn paint_missing_frame(ui: &Ui, rect: Rect, theme: &Theme) {
    let corner = rusty_theme::radius(theme.tokens.radius_sm);
    let stroke = Stroke::new(1.0, theme.border());
    ui.painter()
        .extend(dashed_rect(rect.expand(0.5), corner, stroke, 3.0, 3.0));
}

/// What a missing image says: its alt text, else `imageMissing`.
pub(crate) fn missing_text(image: &CommentImageData) -> &str {
    if image.alt.is_empty() {
        strings::IMAGE_MISSING
    } else {
        &image.alt
    }
}

/// Makes a picture's rect a button named `viewImage` that opens the viewer on image `index`.
pub(crate) fn picture_button(
    ui: &Ui,
    rect: Rect,
    id: Id,
    image: &CommentImageData,
    index: usize,
    gallery: &mut Gallery<'_>,
) -> Response {
    let button = crate::common::press::button(ui, rect, id);
    crate::common::access::info_labeled(
        &button,
        Role::Button,
        true,
        &strings::view_image(&image.alt),
    );
    if button.clicked() {
        gallery.opened = Some(index);
    }
    if button.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if crate::common::focus_visible(&button) {
        let theme = Theme::of(ui);
        crate::common::paint_focus_halo(
            ui.painter(),
            rect,
            rusty_theme::radius(theme.tokens.radius_sm),
            &theme,
        );
    }
    button
}

/// What an image of a row shows: its picture (its texture once loaded), or its alt text.
#[derive(Clone, Copy)]
enum RowPicture {
    Picture(Option<egui::load::SizedTexture>),
    Missing,
}

/// One image of a row at `width`: its box, and its picture, or its alt text in a dashed frame.
fn row_image(
    ui: &Ui,
    image: &CommentImageData,
    width: f32,
    gallery: &Gallery<'_>,
    theme: &Theme,
) -> (Vec2, RowPicture) {
    let font = theme.font(theme.tokens.font_size_md, Weight::Regular);
    let loaded = gallery
        .resolve(&image.source)
        .and_then(|uri| texture(ui, &uri, vec2(width, MAX_HEIGHT)));
    if let Some((texture, natural)) = loaded {
        return (picture_size(natural, width), RowPicture::Picture(texture));
    }
    let text = ui.fonts_mut(|f| {
        f.layout(
            missing_text(image).to_owned(),
            font,
            theme.muted(),
            (width - 2.0 * MISSING_PAD).max(1.0),
        )
    });
    (
        text.size() + vec2(2.0 * MISSING_PAD, 0.0),
        RowPicture::Missing,
    )
}

/// Draws a line of images only as one row (`ui-comment-text__images`): each at its size, the
/// unsized ones sharing what is left, wrapping when they do not fit. `first` is the place of its
/// first image among the text's images.
pub(crate) fn image_row(
    ui: &mut Ui,
    images: &[CommentImageData],
    first: usize,
    gallery: &mut Gallery<'_>,
) -> Response {
    let theme = Theme::of(ui);
    let width = ui.available_width();
    let widths = row_widths(images, width);
    let measured: Vec<_> = images
        .iter()
        .zip(&widths)
        .map(|(image, w)| row_image(ui, image, *w, gallery, &theme))
        .collect();
    // Lay the images out in lines, left to right.
    let mut places = Vec::with_capacity(measured.len());
    let (mut x, mut y, mut line_height) = (0.0_f32, 0.0_f32, 0.0_f32);
    for (size, _) in &measured {
        if x > 0.0 && x + size.x > width + 0.5 {
            x = 0.0;
            y += line_height + ROW_GAP;
            line_height = 0.0;
        }
        places.push(pos2(x, y));
        x += size.x + ROW_GAP;
        line_height = line_height.max(size.y);
    }
    ui.add_space(ROW_MARGIN);
    let (rect, mut response) = ui.allocate_exact_size(vec2(width, y + line_height), Sense::hover());
    ui.add_space(ROW_MARGIN);
    let id = response.id;
    let font = theme.font(theme.tokens.font_size_md, Weight::Regular);
    for (index, ((image, (size, picture)), place)) in
        images.iter().zip(&measured).zip(places).enumerate()
    {
        let item_rect = Rect::from_min_size(rect.min + place.to_vec2(), *size);
        if let RowPicture::Picture(texture) = picture {
            paint_picture(ui, item_rect, *texture, &theme);
            let button = picture_button(
                ui,
                item_rect,
                id.with(("image", index)),
                image,
                first + index,
                gallery,
            );
            response |= button;
        } else {
            paint_missing_frame(ui, item_rect, &theme);
            ui.painter().text(
                item_rect.left_center() + vec2(MISSING_PAD, 0.0),
                egui::Align2::LEFT_CENTER,
                missing_text(image),
                font.clone(),
                theme.muted(),
            );
        }
    }
    response
}

/// The size an inline picture takes: the text's height (`height: 1.25em`), as wide as its aspect.
pub(crate) fn inline_size(
    ui: &Ui,
    uri: &str,
    font_size: f32,
) -> Option<(Vec2, Option<egui::load::SizedTexture>)> {
    let height = (font_size * 1.25).round();
    let (texture, natural) = texture(ui, uri, Vec2::splat(height * 8.0))?;
    let width = if natural.x > 0.0 && natural.y > 0.0 {
        height * natural.x / natural.y
    } else {
        height
    };
    Some((vec2(width.min(height * 8.0), height), texture))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text_at(text: &str, at: usize, images: usize) -> ImageBlock {
        ImageBlock::Text {
            text: text.to_owned(),
            at,
            images,
        }
    }

    // RC-COMMENT-THREAD-3.6: a line of images only becomes a row, the line breaks around it go
    // with it, and an image inside a sentence stays in the text.
    #[test]
    fn rows_take_their_lines() {
        let blocks = image_blocks("Before\n![A](a) ![B|small](b)\nAfter ![C](c) here");
        assert_eq!(blocks.len(), 3);
        assert_eq!(blocks[0], text_at("Before", 0, 0));
        let ImageBlock::Row(row) = &blocks[1] else {
            panic!("expected a row");
        };
        assert_eq!(row.len(), 2);
        assert_eq!(row[1].size, Some(CommentImageSize::Small));
        assert_eq!(blocks[2], text_at("After ![C](c) here", 29, 1));
        assert_eq!(gallery_images(&blocks).len(), 3);
    }

    // RC-COMMENT-THREAD-3.6: a block counts the images its own text holds, also around code and
    // escapes, so the viewer opens on the image pressed after it.
    #[test]
    fn blocks_count_their_images() {
        let blocks = image_blocks("`one\n![x](y) two` ![A](a)\n![B](b)\n\\![C](c) and ![D](d)");
        let counts: Vec<usize> = blocks
            .iter()
            .filter_map(|block| match block {
                ImageBlock::Text { text, images, .. } => {
                    let read = parse_comment_images(text);
                    let read = read
                        .iter()
                        .filter(|run| matches!(run, CommentImageSegment::Image { .. }));
                    assert_eq!(*images, read.count(), "{text}");
                    Some(*images)
                }
                ImageBlock::Row(_) => None,
            })
            .collect();
        assert_eq!(counts, [1, 1]);
        assert_eq!(gallery_images(&blocks).len(), 3);
    }

    // RC-COMMENT-THREAD-3.6: each line of images is a row of its own; a blank line stays.
    #[test]
    fn each_line_of_images_is_a_row() {
        let blocks = image_blocks("![A](a)\n![B](b)\n\nText");
        assert_eq!(blocks.len(), 3);
        assert!(matches!(&blocks[0], ImageBlock::Row(row) if row.len() == 1));
        assert!(matches!(&blocks[1], ImageBlock::Row(row) if row.len() == 1));
        assert_eq!(blocks[2], text_at("\nText", 16, 0));
    }

    // RC-COMMENT-THREAD-3.6: sized images take their size; the rest share what is left.
    #[test]
    fn rows_share_their_width() {
        let images = [
            CommentImageData::new("a", "").size(CommentImageSize::Small),
            CommentImageData::new("b", ""),
            CommentImageData::new("c", ""),
        ];
        let widths = row_widths(&images, 400.0);
        assert!((widths[0] - 96.0).abs() < 0.01);
        assert!((widths[1] - (400.0 - 96.0 - 12.0) / 2.0).abs() < 0.01);
        assert!((widths[1] - widths[2]).abs() < 0.01);
        let medium = [CommentImageData::new("a", "").size(CommentImageSize::Medium)];
        assert!((row_widths(&medium, 400.0)[0] - 197.0).abs() < 0.01);
    }
}

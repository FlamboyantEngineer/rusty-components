//! Comment text: a comment's stored text with its mentions drawn as chips
//! (`specs/COMMENT-THREAD.md`, RC-COMMENT-THREAD-3.2, after ui-components' `CommentText`).

use std::{ops::Range, sync::Arc};

use egui::{
    Id, Rect, Response, Ui, Vec2, Widget,
    accesskit::Role,
    pos2,
    text::{LayoutJob, TextFormat},
    vec2,
};
use rusty_theme::{Theme, Weight};

use crate::{
    CommentImageData, CommentImageSegment, CommentTextSegment, HoverCard, Markdown, MessageToken,
    TokenKind,
    chat_text_tokens::token_format,
    comment_text_images::{
        Gallery, ImageBlock, ImageResolver, gallery_images, image_blocks, image_row, inline_size,
        missing_text, paint_inline, paint_missing_frame, picture_button,
    },
    common::memory::memo,
    parse_comment_images, parse_mentions, strings,
};

/// `.ui-comment-text__image[data-missing] { padding: 0 6px }`.
pub(crate) const MISSING_PAD: f32 = 6.0;

/// What a mention chip names, for its card (`renderCard`'s argument).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommentMention {
    /// The id it names.
    pub id: String,
    /// The name it shows.
    pub name: String,
    /// What it names: `person`, `group`, `assistant` or the host's own kind.
    pub kind: String,
}

/// Draws a mention's card (`renderCard`); returns `false` when the mention has none, which leaves
/// its chip plain text.
pub type MentionCard<'a> = &'a mut dyn FnMut(Option<&mut Ui>, &CommentMention) -> bool;

/// How a comment's text reads (`format`, RC-COMMENT-THREAD-3.3).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CommentFormat {
    /// As written, line breaks kept: the default.
    #[default]
    Plain,
    /// As Markdown: paragraphs, lists, quotes, code, tables.
    Markdown,
}

/// A comment's stored text: plain runs as text and each mention `parse_mentions` finds as a chip
/// showing the name (`CommentText`, RC-COMMENT-THREAD-3.2).
#[must_use = "add it with `ui.add(text)`"]
pub struct CommentText<'a> {
    text: &'a str,
    format: CommentFormat,
    id_salt: Option<egui::IdSalt>,
    card: Option<MentionCard<'a>>,
    images: Option<ImageResolver<'a>>,
    math: bool,
    markup_images: crate::MarkupImagePolicy,
    #[cfg(feature = "math")]
    math_renderer: Option<crate::MathRenderer<'a>>,
    tokens: &'a [MessageToken],
    references: Option<crate::MessageReferenceResolver<'a>>,
}

/// What [`CommentText::show`] reports.
#[derive(Debug)]
pub struct CommentTextResponse {
    /// The text.
    pub response: Response,
    /// The destination of the link the reader followed in this pass: a Markdown link or a link
    /// of a reference chip (RC-COMMENT-THREAD-3.9).
    pub clicked_link: Option<String>,
}

impl<'a> CommentText<'a> {
    /// The comment `text`, as written.
    pub fn new(text: &'a str) -> Self {
        Self {
            text,
            format: CommentFormat::Plain,
            id_salt: None,
            card: None,
            images: None,
            math: true,
            markup_images: crate::MarkupImagePolicy::Show,
            #[cfg(feature = "math")]
            math_renderer: None,
            tokens: &[],
            references: None,
        }
    }

    /// Draws `tokens`, byte ranges of the text as written, as pills, as [`Markdown::tokens`]
    /// does, in Markdown text (RC-COMMENT-THREAD-3.9). A token over a mention or an image is
    /// left out.
    pub fn tokens(mut self, tokens: &'a [MessageToken]) -> Self {
        self.tokens = tokens;
        self
    }

    /// Draws the reference tokens among [`Self::tokens`] as record chips with what `resolve`
    /// returns, with their links, as [`Markdown::references`] does (RC-COMMENT-THREAD-3.9).
    pub fn references(mut self, resolve: crate::MessageReferenceResolver<'a>) -> Self {
        self.references = Some(resolve);
        self
    }

    /// Shows the images the text names (`![alt|size](source)`, RC-COMMENT-THREAD-3.6): each
    /// loads from the address `resolve` gives its source, alone or in a row on a line of images
    /// only, at the text's height inside a sentence, and opens the media viewer on a press. A
    /// source `resolve` answers nothing for shows its alt text. Without it, image tokens read as
    /// written.
    pub fn images(mut self, resolve: ImageResolver<'a>) -> Self {
        self.images = Some(resolve);
        self
    }

    /// What Markdown images in Markdown text draw
    /// (RC-COMMENT-THREAD-3.8): the picture, fetched from its address once it comes near the view (the
    /// default), or, for writers the reader does not trust, a link, which fetches nothing until
    /// the reader follows it ([`crate::MarkupImagePolicy::Link`]).
    pub fn markup_images(mut self, images: crate::MarkupImagePolicy) -> Self {
        self.markup_images = images;
        self
    }

    /// Whether Markdown text typesets `$…$` and `$$…$$` as math (RC-COMMENT-THREAD-3.7): on by
    /// default; off keeps the dollars as text. Plain text never reads math, nor does a build
    /// without the `math` feature.
    pub fn math(mut self, math: bool) -> Self {
        self.math = math;
        self
    }

    /// Typesets comment math with `renderer` instead of [`crate::render_latex_math`].
    #[cfg(feature = "math")]
    pub fn math_renderer(mut self, renderer: crate::MathRenderer<'a>) -> Self {
        self.math_renderer = Some(renderer);
        self
    }

    /// The card a mention's chip opens while the pointer rests on it or focus reaches it, and
    /// holds open after a press (`renderCard`, RC-COMMENT-THREAD-3.4). The closure answers
    /// whether a mention has a card when given no `Ui`, and draws it when given one.
    pub fn mention_card(mut self, card: MentionCard<'a>) -> Self {
        self.card = Some(card);
        self
    }

    /// How the text reads.
    pub fn format(mut self, format: CommentFormat) -> Self {
        self.format = format;
        self
    }

    /// Tells comments apart, for Markdown's kept state; the place by default.
    pub fn id_salt(mut self, salt: impl std::hash::Hash + std::fmt::Debug) -> Self {
        self.id_salt = Some(egui::IdSalt::new(salt));
        self
    }
}

/// The source with each mention written as its name, and a chip token over each name, for the
/// Markdown reader, which draws a token as a pill and never reads it as Markdown. With `images`,
/// an image inside the text is a chip naming it too; with `math`, each math span of the text
/// between mentions is a token, which Markdown typesets.
fn markdown_source(
    text: &str,
    images: bool,
    math: bool,
    host_tokens: &[MessageToken],
) -> MarkdownSource {
    let mut out = MarkdownSource::default();
    let runs = if images {
        parse_comment_images(text)
    } else {
        vec![CommentImageSegment::Text(text.to_owned())]
    };
    // Where the run being read starts in the text as written.
    let mut written = 0;
    for run in runs {
        let run = match run {
            CommentImageSegment::Text(run) => run,
            CommentImageSegment::Image { image, text: raw } => {
                written += raw.len();
                let start = out.text.len();
                let label = if image.alt.is_empty() {
                    strings::view_image("")
                } else {
                    image.alt.clone()
                };
                out.text.push_str(&label);
                let mut token = MessageToken::new(TokenKind::Reference, image.source, label);
                token.range = start..out.text.len();
                out.push_token(token, None);
                continue;
            }
        };
        for segment in parse_mentions(&run) {
            let raw = segment.text().len();
            match segment {
                CommentTextSegment::Text(run) => {
                    out.push_host_tokens(host_tokens, written..written + run.len());
                    out.push_text(&run, math);
                }
                CommentTextSegment::Mention { id, name, .. } => {
                    let start = out.text.len();
                    out.text.push_str(&name);
                    let mut token = MessageToken::new(TokenKind::Reference, id, name);
                    token.range = start..out.text.len();
                    out.push_token(token, None);
                }
            }
            written += raw;
        }
    }
    out.sort_tokens();
    out
}

/// A comment's text as Markdown reads it: the text, its tokens, and the math each token stands
/// for, by the tokens' order.
#[derive(Default)]
struct MarkdownSource {
    text: String,
    tokens: Vec<MessageToken>,
    #[cfg(feature = "math")]
    math: Vec<Option<crate::markdown::TokenMath>>,
}

impl MarkdownSource {
    /// The host's tokens inside the run of the text as written at `run`, which is about to be
    /// appended as it is, moved to where they land.
    fn push_host_tokens(&mut self, host_tokens: &[MessageToken], run: Range<usize>) {
        let end = self.text.len();
        let shift = |at: usize| at - run.start + end;
        for token in host_tokens {
            if run.start <= token.range.start
                && token.range.start < token.range.end
                && token.range.end <= run.end
            {
                let mut token = token.clone();
                token.range = shift(token.range.start)..shift(token.range.end);
                self.push_token(token, None);
            }
        }
    }

    /// Puts the tokens, and the math each stands for, in the order of their ranges, which is
    /// the order Markdown numbers them in.
    #[cfg(feature = "math")]
    fn sort_tokens(&mut self) {
        let mut pairs: Vec<_> = std::mem::take(&mut self.tokens)
            .into_iter()
            .zip(std::mem::take(&mut self.math))
            .collect();
        pairs.sort_by_key(|(token, _)| token.range.start);
        (self.tokens, self.math) = pairs.into_iter().unzip();
    }

    #[cfg(not(feature = "math"))]
    fn sort_tokens(&mut self) {
        self.tokens.sort_by_key(|token| token.range.start);
    }

    #[cfg(feature = "math")]
    fn push_token(&mut self, token: MessageToken, math: Option<crate::markdown::TokenMath>) {
        self.tokens.push(token);
        self.math.push(math);
    }

    #[cfg(not(feature = "math"))]
    fn push_token(&mut self, token: MessageToken, _math: Option<()>) {
        self.tokens.push(token);
    }

    /// Text between mentions: as written, or with each math span a token over its source as
    /// written.
    #[cfg(feature = "math")]
    fn push_text(&mut self, run: &str, math: bool) {
        let start = self.text.len();
        self.text.push_str(run);
        if math {
            crate::markdown::append_math(run, start, &mut self.tokens, &mut self.math);
        }
    }

    #[cfg(not(feature = "math"))]
    fn push_text(&mut self, run: &str, _math: bool) {
        self.text.push_str(run);
    }
}

/// A run of a laid-out comment text that does more than show: a mention chip, an inline picture
/// or a missing image's frame, by its character range.
enum Piece {
    Mention(Range<usize>, CommentMention),
    Picture {
        chars: Range<usize>,
        image: CommentImageData,
        index: usize,
        size: Vec2,
        texture: Option<egui::load::SizedTexture>,
    },
    Missing(Range<usize>),
}

/// Lays a comment's text out: plain runs, mentions as chips (`.ui-comment-text__mention {
/// padding: 0 4px; border-radius: sm; background: accent at --ref-tint; font-weight: medium }`,
/// the same chip as a chat part's mention) and, with a gallery, its images inside the text at the
/// text's height. `index` counts the text's images before this run.
struct TextJob<'g, 'r> {
    job: LayoutJob,
    pieces: Vec<Piece>,
    chars: usize,
    gallery: Option<&'g Gallery<'r>>,
}

impl TextJob<'_, '_> {
    fn push(&mut self, text: &str, format: TextFormat) -> Range<usize> {
        let start = self.chars;
        self.chars += text.chars().count();
        self.job.append(text, 0.0, format);
        start..self.chars
    }

    /// Two transparent no-break spaces `width` wide together, in the run's face, as tall as
    /// `height`. egui adds a section's letter spacing before each of its characters but the
    /// first of a paragraph, so the room rides on the second space alone, which keeps it between
    /// the two and none before the first.
    fn spacer(&mut self, ui: &Ui, plain: &TextFormat, width: f32, height: f32) -> Range<usize> {
        // The pair as egui lays it out, which a glyph's own width can differ from.
        let pair = ui.fonts_mut(|f| {
            f.layout_no_wrap(
                "\u{a0}\u{a0}".to_owned(),
                plain.font_id.clone(),
                egui::Color32::TRANSPARENT,
            )
            .size()
            .x
        });
        let mut format = plain.clone();
        format.color = egui::Color32::TRANSPARENT;
        if height > 0.0 {
            format.line_height = Some(height.max(plain.font_id.size));
        }
        let first = self.push("\u{a0}", format.clone());
        format.extra_letter_spacing = width - pair;
        let second = self.push("\u{a0}", format);
        first.start..second.end
    }

    fn mentions(&mut self, run: &str, plain: &TextFormat, chip: &TextFormat) {
        for segment in parse_mentions(run) {
            match segment {
                CommentTextSegment::Text(run) => {
                    self.push(&run, plain.clone());
                }
                CommentTextSegment::Mention { id, name, kind, .. } => {
                    let chars = self.push(&name, chip.clone());
                    self.pieces
                        .push(Piece::Mention(chars, CommentMention { id, name, kind }));
                }
            }
        }
    }

    fn image(&mut self, ui: &Ui, image: CommentImageData, index: &mut usize, plain: &TextFormat) {
        let theme = Theme::of(ui);
        let at = *index;
        *index += 1;
        let loaded = self
            .gallery
            .and_then(|g| g.resolve(&image.source))
            .and_then(|uri| inline_size(ui, &uri, plain.font_id.size));
        if let Some((size, texture)) = loaded {
            let chars = self.spacer(ui, plain, size.x, size.y);
            self.pieces.push(Piece::Picture {
                chars,
                image,
                index: at,
                size,
                texture,
            });
            return;
        }
        let mut muted = plain.clone();
        muted.color = theme.muted();
        let start = self.spacer(ui, plain, MISSING_PAD, 0.0).start;
        self.push(missing_text(&image), muted);
        let end = self.spacer(ui, plain, MISSING_PAD, 0.0).end;
        self.pieces.push(Piece::Missing(start..end));
    }
}

fn text_job(
    ui: &Ui,
    text: &str,
    gallery: Option<&Gallery<'_>>,
    index: &mut usize,
) -> (LayoutJob, Vec<Piece>) {
    let theme = Theme::of(ui);
    let plain = TextFormat::simple(
        theme.font(theme.tokens.font_size_md, Weight::Regular),
        theme.text(),
    );
    let chip = token_format(&theme, TokenKind::Mention, plain.clone());
    let mut out = TextJob {
        job: LayoutJob::default(),
        pieces: Vec::new(),
        chars: 0,
        gallery,
    };
    if gallery.is_none() {
        out.mentions(text, &plain, &chip);
    } else {
        for segment in parse_comment_images(text) {
            match segment {
                CommentImageSegment::Text(run) => out.mentions(&run, &plain, &chip),
                CommentImageSegment::Image { image, .. } => out.image(ui, image, index, &plain),
            }
        }
    }
    (out.job, out.pieces)
}

impl CommentText<'_> {
    /// Draws `text` as Markdown, with its mentions, its inline images (with `images`) and its
    /// math as tokens.
    fn markdown(
        &self,
        ui: &mut Ui,
        salt: egui::IdSalt,
        text: &str,
        images: bool,
    ) -> (Response, Option<String>) {
        let host_tokens = self.tokens;
        let source = memo(
            ui.ctx(),
            ui.make_persistent_id(salt).with("source"),
            &(text, images, self.math, host_tokens),
            || Arc::new(markdown_source(text, images, self.math, host_tokens)),
        );
        // Only the host's own tokens are the host's references: a mention is a chip too.
        let resolve = |data: &crate::MessageReferenceData| {
            let resolve = self.references?;
            host_tokens
                .iter()
                .any(|token| token.id == data.id && token.kind == TokenKind::Reference)
                .then(|| resolve(data))
                .flatten()
        };
        let markdown = Markdown::new(salt, source.text.as_str())
            .images(self.markup_images)
            .tokens(&source.tokens)
            .references(&resolve);
        #[cfg(feature = "math")]
        let markdown = markdown.math(crate::markdown::MarkdownMath {
            tokens: &source.math,
            renderer: self.math_renderer,
        });
        let shown = markdown.show(ui);
        (shown.response, shown.clicked_link)
    }
}

impl Widget for CommentText<'_> {
    fn ui(self, ui: &mut Ui) -> Response {
        self.show(ui).response
    }
}

impl CommentText<'_> {
    /// Draws the text and reports the link followed in it.
    pub fn show(mut self, ui: &mut Ui) -> CommentTextResponse {
        crate::install_color_emoji(ui.ctx());
        let mut clicked_link = None;
        let salt = self
            .id_salt
            .unwrap_or_else(|| egui::IdSalt::new(ui.next_auto_id()));
        let Some(resolve) = self.images else {
            let response = match self.format {
                CommentFormat::Plain => {
                    let mut card = self.card.take();
                    text_block(
                        ui,
                        self.text,
                        None,
                        &mut 0,
                        card.as_mut(),
                        ui.make_persistent_id(salt),
                    )
                }
                CommentFormat::Markdown => {
                    let (response, link) = self.markdown(ui, salt, self.text, false);
                    clicked_link = link;
                    response
                }
            };
            return CommentTextResponse {
                response,
                clicked_link,
            };
        };
        // RC-COMMENT-THREAD-3.6: lines of images only are rows between the runs of text.
        let id = ui.make_persistent_id(salt);
        let blocks = image_blocks(self.text);
        let mut gallery = Gallery::new(id, resolve, gallery_images(&blocks));
        let mut card = self.card.take();
        let format = self.format;
        let shown = ui.scope_builder(
            egui::UiBuilder::new().layout(egui::Layout::top_down(egui::Align::Min)),
            |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                let mut index = 0;
                let mut response: Option<Response> = None;
                for (at, block) in blocks.iter().enumerate() {
                    let drawn = match block {
                        ImageBlock::Row(images) => {
                            let drawn = image_row(ui, images, index, &mut gallery);
                            index += images.len();
                            drawn
                        }
                        ImageBlock::Text(text) if format == CommentFormat::Markdown => {
                            index += parse_comment_images(text)
                                .iter()
                                .filter(|run| matches!(run, CommentImageSegment::Image { .. }))
                                .count();
                            let (drawn, link) =
                                self.markdown(ui, egui::IdSalt::new((salt, at)), text, true);
                            clicked_link = link.or(clicked_link.take());
                            drawn
                        }
                        ImageBlock::Text(text) => text_block(
                            ui,
                            text,
                            Some(&mut gallery),
                            &mut index,
                            card.as_mut(),
                            id.with(at),
                        ),
                    };
                    response = Some(match response {
                        Some(before) => before | drawn,
                        None => drawn,
                    });
                }
                response
            },
        );
        gallery.show(ui);
        CommentTextResponse {
            response: shown.inner.unwrap_or(shown.response),
            clicked_link,
        }
    }
}

/// Draws a run of text with its mentions and inline images, and makes its mention chips and
/// pictures buttons.
fn text_block(
    ui: &mut Ui,
    text: &str,
    mut gallery: Option<&mut Gallery<'_>>,
    index: &mut usize,
    card: Option<&mut MentionCard<'_>>,
    id: Id,
) -> Response {
    let (mut job, pieces) = text_job(ui, text, gallery.as_deref(), index);
    job.wrap.max_width = ui.available_width();
    if pieces.is_empty() || (card.is_none() && gallery.is_none()) {
        return ui.add(egui::Label::new(job).wrap());
    }
    let label = ui.add(egui::Label::new(job.clone()).wrap());
    let laid_out = ui.fonts_mut(|fonts| fonts.layout_job(job));
    let origin = label.rect.min.to_vec2();
    let theme = Theme::of(ui);
    let mut card = card;
    let mut response = label.clone();
    for (at, piece) in pieces.into_iter().enumerate() {
        let first = |chars: &Range<usize>| {
            crate::token_text::text_rects(&laid_out, chars)
                .into_iter()
                .next()
                .map(|rect| rect.translate(origin))
        };
        match piece {
            Piece::Mention(chars, mention) => {
                if let (Some(card), Some(rect)) = (card.as_deref_mut(), first(&chars)) {
                    mention_card(ui, rect, label.id.with(("mention", at)), &mention, card);
                }
            }
            Piece::Picture {
                chars,
                image,
                index,
                size,
                texture,
            } => {
                let (Some(rect), Some(gallery)) = (first(&chars), gallery.as_deref_mut()) else {
                    continue;
                };
                let rect = Rect::from_min_size(pos2(rect.left(), rect.bottom() - size.y), size);
                paint_inline(ui, rect, texture);
                response |=
                    picture_button(ui, rect, id.with(("image", at)), &image, index, gallery);
            }
            Piece::Missing(chars) => {
                for rect in crate::token_text::text_rects(&laid_out, &chars) {
                    paint_missing_frame(ui, rect.translate(origin).shrink2(vec2(0.0, 1.0)), &theme);
                }
            }
        }
    }
    response
}

/// Makes a mention chip with a card a button that opens it as a hover card (`PreviewTrigger`); a
/// chip that wraps opens from its first row's part.
fn mention_card(
    ui: &Ui,
    rect: Rect,
    chip_id: Id,
    mention: &CommentMention,
    card: &mut MentionCard<'_>,
) {
    if !card(None, mention) {
        return;
    }
    let rect = rect.expand2(vec2(4.0, 0.0));
    let chip = crate::common::press::button(ui, rect, chip_id);
    crate::common::access::info_labeled(&chip, Role::Button, true, &mention.name);
    let held_id = chip_id.with("held");
    let mut held = ui
        .data(|data| data.get_temp::<bool>(held_id))
        .unwrap_or(false);
    if chip.clicked() {
        held = !held;
    }
    let shown = HoverCard::new("mention-card")
        .held(held)
        .label(mention.name.clone())
        .show(&chip, |ui| {
            card(Some(ui), mention);
        });
    if !shown.open {
        held = false;
    }
    ui.data_mut(|data| data.insert_temp(held_id, held));
    if chip.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // RC-COMMENT-THREAD-3.3: a mention reaches Markdown as its name under a chip token.
    #[test]
    fn markdown_reads_mentions_as_chips() {
        let MarkdownSource { text, tokens, .. } =
            markdown_source("Ask @[Ana *L*](1) now", false, true, &[]);
        assert_eq!(text, "Ask Ana *L* now");
        assert_eq!(tokens.len(), 1);
        assert_eq!(tokens[0].range, 4..11);
        assert_eq!(tokens[0].id, "1");
        assert_eq!(tokens[0].label, "Ana *L*");
    }

    // RC-COMMENT-THREAD-3.9: the host's tokens move with the text a mention before them
    // shortens; one over a mention is left out.
    #[test]
    fn host_tokens_land_where_their_text_lands() {
        let mut order = MessageToken::new(TokenKind::Reference, "o-7", "Order 7");
        order.range = 23..30;
        let mut over = MessageToken::new(TokenKind::Reference, "x", "x");
        over.range = 4..9;
        let MarkdownSource { text, tokens, .. } = markdown_source(
            "Ask @[Ana](1) to check Order 7",
            false,
            true,
            &[order, over],
        );
        assert_eq!(text, "Ask Ana to check Order 7");
        let ranges: Vec<_> = tokens
            .iter()
            .map(|token| (token.id.as_str(), token.range.clone()))
            .collect();
        assert_eq!(ranges, [("1", 4..7), ("o-7", 17..24)]);
    }

    // RC-COMMENT-THREAD-3.6: an inline image's room is exactly its width.
    #[test]
    fn spacers_take_their_width() {
        let ctx = egui::Context::default();
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            let plain = TextFormat::simple(egui::FontId::proportional(14.0), egui::Color32::BLACK);
            let mut out = TextJob {
                job: LayoutJob::default(),
                pieces: Vec::new(),
                chars: 0,
                gallery: None,
            };
            out.push("ab ", plain.clone());
            let room = out.spacer(ui, &plain, 30.0, 18.0);
            out.push(" c", plain);
            let galley = ui.fonts_mut(|f| f.layout_job(out.job));
            let rects = crate::token_text::text_rects(&galley, &room);
            assert_eq!(rects.len(), 1);
            assert!(
                (rects[0].width() - 30.0).abs() < 0.5,
                "{}",
                rects[0].width()
            );
            // No room hides before the picture: it starts where the space before it ends.
            let space = &galley.rows[0].glyphs[2];
            let gap = rects[0].left() - (space.pos.x + space.advance_width);
            assert!(gap.abs() < 0.5, "gap before the room: {gap}");
        });
        output.textures_delta.clear();
    }
}

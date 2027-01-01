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
    chat_text_tokens::{list_text_tokens, token_format},
    choice::paint_focus_outline,
    comment_text_images::{
        Gallery, ImageBlock, ImageResolver, image_blocks, image_row, inline_size, missing_text,
        paint_missing_frame, paint_picture, picture_button,
    },
    common::{
        focus_visible,
        memory::{self, memo},
        setters,
    },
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
    link_schemes: &'a [&'a str],
    web_links: bool,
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
            link_schemes: &[],
            web_links: false,
        }
    }

    setters! {
        /// Draws `tokens`, byte ranges of the text as written, as pills, as [`Markdown::tokens`]
        /// does, in Markdown text (RC-COMMENT-THREAD-3.9). A token over a mention or an image is
        /// left out.
        tokens(tokens: &'a [MessageToken]) = tokens;
        /// Draws the reference tokens among [`Self::tokens`] as record chips with what `resolve`
        /// returns, with their links, as [`Markdown::references`] does (RC-COMMENT-THREAD-3.9).
        references(resolve: crate::MessageReferenceResolver<'a>) = Some(resolve);
        /// Links the host's own `schemes` too in Markdown text, such as `["item"]` for
        /// `[Item 12](item:12)` (RC-COMMENT-THREAD-3.10): a followed one is only reported in
        /// `clicked_link` and never opened. `javascript`, `vbscript`, `data` and `file` stay
        /// refused.
        link_schemes(schemes: &'a [&'a str]) = schemes;
        /// Makes web addresses written as plain text in Markdown text links
        /// (RC-COMMENT-THREAD-3.10); off by default.
        web_links(web_links: bool) = web_links;
        /// Shows the images the text names (`![alt|size](source)`, RC-COMMENT-THREAD-3.6): each
        /// loads from the address `resolve` gives its source, alone or in a row on a line of images
        /// only, at the text's height inside a sentence, and opens the media viewer on a press. A
        /// source `resolve` answers nothing for shows its alt text. Without it, image tokens read as
        /// written.
        images(resolve: ImageResolver<'a>) = Some(resolve);
        /// What Markdown images in Markdown text draw
        /// (RC-COMMENT-THREAD-3.8): the picture, fetched from its address once it comes near the view (the
        /// default), or, for writers the reader does not trust, a link, which fetches nothing until
        /// the reader follows it ([`crate::MarkupImagePolicy::Link`]).
        markup_images(images: crate::MarkupImagePolicy) = images;
        /// Whether Markdown text typesets `$…$` and `$$…$$` as math (RC-COMMENT-THREAD-3.7): on by
        /// default; off keeps the dollars as text. Plain text never reads math, nor does a build
        /// without the `math` feature.
        math(math: bool) = math;
        /// Typesets comment math with `renderer` instead of [`crate::render_latex_math`].
        #[cfg(feature = "math")]
        math_renderer(renderer: crate::MathRenderer<'a>) = Some(renderer);
        /// The card a mention's chip opens while the pointer rests on it or focus reaches it, and
        /// holds open after a press (`renderCard`, RC-COMMENT-THREAD-3.4). The closure answers
        /// whether a mention has a card when given no `Ui`, and draws it when given one.
        mention_card(card: MentionCard<'a>) => card = Some(card);
        /// How the text reads.
        format(format: CommentFormat) = format;
        /// Tells comments apart, for Markdown's kept state; the place by default.
        id_salt(salt: impl std::hash::Hash + std::fmt::Debug) = Some(egui::IdSalt::new(salt));
    }
}

/// The source with each mention written as its name, and a chip token over each name, for the
/// Markdown reader, which draws a token as a pill and never reads it as Markdown. With `images`,
/// an image inside the text is a chip naming it too; with `math`, each math span of the text
/// between tokens is one too, which Markdown typesets. `text` starts at byte `written` of the
/// text the ranges of `host_tokens` count in.
fn markdown_source(
    text: &str,
    mut written: usize,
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
    for run in runs {
        let run = match run {
            CommentImageSegment::Text(run) => run,
            CommentImageSegment::Image { image, text: raw } => {
                written += raw.len();
                let label = if image.alt.is_empty() {
                    strings::view_image("")
                } else {
                    image.alt
                };
                out.push_chip(image.source, label);
                continue;
            }
        };
        for segment in parse_mentions(&run) {
            let raw = segment.text().len();
            match segment {
                CommentTextSegment::Text(run) => {
                    out.push_text(&run, written, math, host_tokens);
                }
                CommentTextSegment::Mention { id, name, .. } => out.push_chip(id, name),
            }
            written += raw;
        }
    }
    out
}

/// A comment's text as Markdown reads it: the text, its tokens in the order of their ranges, none
/// over another, and the math each token stands for, by the tokens' order.
#[derive(Default)]
struct MarkdownSource {
    text: String,
    tokens: Vec<MessageToken>,
    #[cfg(feature = "math")]
    math: Vec<Option<crate::markdown::TokenMath>>,
}

impl MarkdownSource {
    /// `label` under a chip of its own: a mention or a picture, which the host's lookup of
    /// references is not asked about.
    fn push_chip(&mut self, id: String, label: String) {
        let start = self.text.len();
        self.text.push_str(&label);
        self.tokens.push(MessageToken {
            range: start..self.text.len(),
            bare: true,
            ..MessageToken::new(TokenKind::Mention, id, label)
        });
        #[cfg(feature = "math")]
        self.math.push(None);
    }

    /// Text between mentions, as written, from byte `written` of the text the ranges of
    /// `host_tokens` count in: with the host's tokens that lie inside it, moved to where they
    /// land, and, with `math`, a token over each math span between those.
    fn push_text(&mut self, run: &str, written: usize, math: bool, host_tokens: &[MessageToken]) {
        let inside: Vec<MessageToken> = host_tokens
            .iter()
            .filter_map(|token| {
                let start = token.range.start.checked_sub(written)?;
                let end = token.range.end.checked_sub(written)?;
                Some(MessageToken {
                    range: start..end,
                    ..token.clone()
                })
            })
            .collect();
        let base = self.text.len();
        self.text.push_str(run);
        #[cfg(feature = "math")]
        if math {
            let found = crate::markdown::math_tokens(run, &inside);
            self.math.extend(found.math);
            self.push_moved(found.tokens, base);
            return;
        }
        #[cfg(not(feature = "math"))]
        let _ = math;
        let listed: Vec<MessageToken> = list_text_tokens(run, &inside)
            .into_iter()
            .cloned()
            .collect();
        #[cfg(feature = "math")]
        self.math.extend(listed.iter().map(|_| None));
        self.push_moved(listed, base);
    }

    /// Adds `tokens`, whose ranges count from byte `base` of the text.
    fn push_moved(&mut self, tokens: Vec<MessageToken>, base: usize) {
        self.tokens
            .extend(tokens.into_iter().map(|token| MessageToken {
                range: token.range.start + base..token.range.end + base,
                ..token
            }));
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
    // `.ui-comment-thread-reply__body { font-size: var(--ref-font-size) }`.
    let plain = TextFormat::simple(
        theme.font(theme.tokens.font_size, Weight::Regular),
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
    /// Draws `text`, the part of the comment from byte `written` on, as Markdown, with its
    /// mentions, its inline images (with `images`) and its math as tokens.
    fn markdown(
        &self,
        ui: &mut Ui,
        salt: egui::IdSalt,
        text: &str,
        written: usize,
        images: bool,
    ) -> (Response, Option<String>) {
        let host_tokens = self.tokens;
        let source = memo(
            ui.ctx(),
            ui.make_persistent_id(salt).with("source"),
            &(text, written, images, self.math, host_tokens),
            || {
                Arc::new(markdown_source(
                    text,
                    written,
                    images,
                    self.math,
                    host_tokens,
                ))
            },
        );
        let markdown = Markdown::new(salt, source.text.as_str())
            .images(self.markup_images)
            .tokens(&source.tokens);
        let markdown = match self.references {
            Some(resolve) => markdown.references(resolve),
            None => markdown,
        };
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
    pub fn show(self, ui: &mut Ui) -> CommentTextResponse {
        crate::link_rules::LinkRules::new(self.link_schemes, self.web_links)
            .within(ui, |ui| self.show_text(ui))
    }

    /// [`Self::show`] with the links' rules in force.
    fn show_text(mut self, ui: &mut Ui) -> CommentTextResponse {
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
                    let (response, link) = self.markdown(ui, salt, self.text, 0, false);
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
        let mut gallery = Gallery::new(id, resolve, &blocks);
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
                        ImageBlock::Text {
                            text,
                            at: written,
                            images,
                        } if format == CommentFormat::Markdown => {
                            index += images;
                            let (drawn, link) = self.markdown(
                                ui,
                                egui::IdSalt::new((salt, at)),
                                text,
                                *written,
                                true,
                            );
                            clicked_link = link.or(clicked_link.take());
                            drawn
                        }
                        ImageBlock::Text { text, .. } => text_block(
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
                paint_picture(ui, rect, texture, &theme);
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
    let mut held = memory::load::<bool>(ui.ctx(), held_id).unwrap_or(false);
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
    memory::store(ui.ctx(), held_id, held);
    if chip.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if focus_visible(&chip) {
        let theme = Theme::of(ui);
        let corner = rusty_theme::radius(theme.tokens.radius_sm);
        paint_focus_outline(ui, rect, corner, &theme);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // RC-COMMENT-THREAD-3.3: a mention reaches Markdown as its name under a chip token.
    #[test]
    fn markdown_reads_mentions_as_chips() {
        let MarkdownSource { text, tokens, .. } =
            markdown_source("Ask @[Ana *L*](1) now", 0, false, true, &[]);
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
            0,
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

    // RC-COMMENT-THREAD-3.7, RC-COMMENT-THREAD-3.9: a token that cannot be drawn is left out with
    // the place it would take in the list, so the math after it stays with its own token.
    #[cfg(feature = "math")]
    #[test]
    fn a_token_left_out_moves_no_math() {
        let text = "NOTE-4 is \u{e9} NOTE-5, $a+b$ then NOTE-7 and $c$";
        let token = |id: &str, range: Range<usize>| {
            let mut token = MessageToken::new(TokenKind::Reference, id, id);
            token.range = range;
            token
        };
        let at = |part: &str| {
            let start = text.find(part).unwrap();
            start..start + part.len()
        };
        let accent = at("\u{e9}").start;
        let host = [
            token("four", at("NOTE-4")),
            token("inside", at("TE-4")),
            token("split", accent..accent + 1),
            token("five", at("NOTE-5")),
            token("seven", at("NOTE-7")),
            token("over", at("$c")),
        ];
        let source = markdown_source(text, 0, false, true, &host);
        let read: Vec<_> = source
            .tokens
            .iter()
            .zip(&source.math)
            .map(|(token, math)| {
                let math = math.as_ref().map(|math| math.source.as_str());
                (math.unwrap_or(&token.id), token.range.clone())
            })
            .collect();
        assert_eq!(
            read,
            [
                ("four", at("NOTE-4")),
                ("five", at("NOTE-5")),
                ("a+b", at("$a+b$")),
                ("seven", at("NOTE-7")),
                ("over", at("$c")),
            ]
        );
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

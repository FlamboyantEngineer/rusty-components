//! Comment text: a comment's stored text with its mentions drawn as chips
//! (`specs/COMMENT-THREAD.md`, RC-COMMENT-THREAD-3.2, after ui-components' `CommentText`).

use egui::{
    Response, Sense, Ui, Widget,
    accesskit::Role,
    text::{LayoutJob, TextFormat},
};
use rusty_theme::{Theme, Weight};

use crate::{
    CommentTextSegment, HoverCard, Markdown, MessageToken, TokenKind,
    chat_text_tokens::token_format, parse_mentions,
};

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
    math: bool,
    #[cfg(feature = "math")]
    math_renderer: Option<crate::MathRenderer<'a>>,
}

impl<'a> CommentText<'a> {
    /// The comment `text`, as written.
    pub fn new(text: &'a str) -> Self {
        Self {
            text,
            format: CommentFormat::Plain,
            id_salt: None,
            card: None,
            math: true,
            #[cfg(feature = "math")]
            math_renderer: None,
        }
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
/// Markdown reader, which draws a token as a pill and never reads it as Markdown. With `math`,
/// each math span of the text between mentions is a token too, which Markdown typesets.
fn markdown_source(text: &str, math: bool) -> MarkdownSource {
    let mut out = MarkdownSource::default();
    for segment in parse_mentions(text) {
        match segment {
            CommentTextSegment::Text(run) => out.push_text(&run, math),
            CommentTextSegment::Mention { id, name, .. } => {
                let start = out.text.len();
                out.text.push_str(&name);
                let mut token = MessageToken::new(TokenKind::Reference, id, name);
                token.range = start..out.text.len();
                out.push_token(token, None);
            }
        }
    }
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
        use crate::comment_math::{CommentMathPart, split_comment_math};
        if !math {
            self.text.push_str(run);
            return;
        }
        for part in split_comment_math(run) {
            match part {
                CommentMathPart::Text(text) => self.text.push_str(text),
                CommentMathPart::Math {
                    source,
                    display,
                    raw,
                } => {
                    let start = self.text.len();
                    self.text.push_str(raw);
                    let mut token = MessageToken::new(TokenKind::Reference, "math", raw);
                    token.range = start..self.text.len();
                    let math = crate::markdown::TokenMath {
                        source: source.to_owned(),
                        display,
                    };
                    self.push_token(token, Some(math));
                }
            }
        }
    }

    #[cfg(not(feature = "math"))]
    fn push_text(&mut self, run: &str, _math: bool) {
        self.text.push_str(run);
    }
}

/// The text with its mentions as chips: `.ui-comment-text__mention { padding: 0 4px;
/// border-radius: sm; background: accent at --ref-tint; font-weight: medium }`, the same chip
/// as a chat part's mention.
fn mention_job(theme: &Theme, segments: &[CommentTextSegment], color: egui::Color32) -> LayoutJob {
    let plain = TextFormat::simple(
        theme.font(theme.tokens.font_size_md, Weight::Regular),
        color,
    );
    let chip = token_format(theme, TokenKind::Mention, plain.clone());
    let mut job = LayoutJob::default();
    for segment in segments {
        match segment {
            CommentTextSegment::Text(run) => job.append(run, 0.0, plain.clone()),
            CommentTextSegment::Mention { name, .. } => job.append(name, 0.0, chip.clone()),
        }
    }
    job
}

impl Widget for CommentText<'_> {
    fn ui(mut self, ui: &mut Ui) -> Response {
        crate::install_color_emoji(ui.ctx());
        let theme = Theme::of(ui);
        match self.format {
            CommentFormat::Plain => {
                // The mentions are read once for the chips and their cards.
                let segments = parse_mentions(self.text);
                let mut job = mention_job(&theme, &segments, theme.text());
                job.wrap.max_width = ui.available_width();
                let Some(card) = self.card.take() else {
                    return ui.add(egui::Label::new(job).wrap());
                };
                let response = ui.add(egui::Label::new(job.clone()).wrap());
                mention_cards(ui, segments, job, &response, card);
                response
            }
            CommentFormat::Markdown => {
                let salt = self
                    .id_salt
                    .unwrap_or_else(|| egui::IdSalt::new(ui.next_auto_id()));
                let source = markdown_source(self.text, self.math);
                let markdown = Markdown::new(salt, source.text.as_str()).tokens(&source.tokens);
                #[cfg(feature = "math")]
                let markdown = markdown.math(crate::markdown::MarkdownMath {
                    tokens: &source.math,
                    renderer: self.math_renderer,
                });
                markdown.show(ui).response
            }
        }
    }
}

/// Makes each mention chip with a card a button that opens it as a hover card (`PreviewTrigger`).
fn mention_cards(
    ui: &mut Ui,
    segments: Vec<CommentTextSegment>,
    job: LayoutJob,
    label: &Response,
    card: MentionCard<'_>,
) {
    let galley = ui.fonts_mut(|fonts| fonts.layout_job(job));
    let origin = label.rect.min;
    let mut at = 0;
    for (index, segment) in segments.into_iter().enumerate() {
        let CommentTextSegment::Mention { id, name, kind, .. } = segment else {
            if let CommentTextSegment::Text(run) = segment {
                at += run.chars().count();
            }
            continue;
        };
        let start = at;
        at += name.chars().count();
        let mention = CommentMention { id, name, kind };
        if !card(None, &mention) {
            continue;
        }
        // A chip that wraps opens from its first row's part.
        let Some(first) = crate::inline_links::link_rects(&galley, &(start..at))
            .into_iter()
            .next()
        else {
            continue;
        };
        let rect = first
            .expand2(egui::vec2(4.0, 0.0))
            .translate(origin.to_vec2());
        let chip_id = label.id.with(("mention", index));
        let chip = ui.interact(rect, chip_id, Sense::click());
        let name = mention.name.clone();
        crate::common::access::info_labeled(&chip, Role::Button, true, &name);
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
                card(Some(ui), &mention);
            });
        if !shown.open {
            held = false;
        }
        ui.data_mut(|data| data.insert_temp(held_id, held));
        if chip.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // RC-COMMENT-THREAD-3.3: a mention reaches Markdown as its name under a chip token.
    #[test]
    fn markdown_reads_mentions_as_chips() {
        let MarkdownSource { text, tokens, .. } = markdown_source("Ask @[Ana *L*](1) now", true);
        assert_eq!(text, "Ask Ana *L* now");
        assert_eq!(tokens.len(), 1);
        assert_eq!(tokens[0].range, 4..11);
        assert_eq!(tokens[0].id, "1");
        assert_eq!(tokens[0].label, "Ana *L*");
    }
}

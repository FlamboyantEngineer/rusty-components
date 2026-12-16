//! Comment text: a comment's stored text with its mentions drawn as chips
//! (`specs/COMMENT-THREAD.md`, RC-COMMENT-THREAD-3.2, after ui-components' `CommentText`).

use egui::{
    Rect, Response, Sense, Ui, Widget, WidgetInfo,
    accesskit::Role,
    text::{CCursor, LayoutJob, TextFormat},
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
}

impl<'a> CommentText<'a> {
    /// The comment `text`, as written.
    pub fn new(text: &'a str) -> Self {
        Self {
            text,
            format: CommentFormat::Plain,
            id_salt: None,
            card: None,
        }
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
/// Markdown reader, which draws a token as a pill and never reads it as Markdown.
fn markdown_source(text: &str) -> (String, Vec<MessageToken>) {
    let mut out = String::with_capacity(text.len());
    let mut tokens = Vec::new();
    for segment in parse_mentions(text) {
        match segment {
            CommentTextSegment::Text(run) => out.push_str(&run),
            CommentTextSegment::Mention { id, name, .. } => {
                let start = out.len();
                out.push_str(&name);
                let mut token = MessageToken::new(TokenKind::Reference, id, name);
                token.range = start..out.len();
                tokens.push(token);
            }
        }
    }
    (out, tokens)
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
                let (source, tokens) = markdown_source(self.text);
                Markdown::new(salt, source.as_str())
                    .tokens(&tokens)
                    .show(ui)
                    .response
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
        let first = galley.pos_from_cursor(CCursor::new(start));
        let last = galley.pos_from_cursor(CCursor::new(at));
        // A chip that wraps opens from its first line's part.
        let right = if (last.center().y - first.center().y).abs() < 1.0 {
            last.left()
        } else {
            galley.rect.right()
        };
        let rect = Rect::from_min_max(
            origin + first.min.to_vec2() - egui::vec2(4.0, 0.0),
            origin + egui::vec2(right + 4.0, first.max.y),
        );
        let chip_id = label.id.with(("mention", index));
        let chip = ui.interact(rect, chip_id, Sense::click());
        let name = mention.name.clone();
        chip.widget_info(|| WidgetInfo::labeled(Role::Button, true, &name));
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
        let (source, tokens) = markdown_source("Ask @[Ana *L*](1) now");
        assert_eq!(source, "Ask Ana *L* now");
        assert_eq!(tokens.len(), 1);
        assert_eq!(tokens[0].range, 4..11);
        assert_eq!(tokens[0].id, "1");
        assert_eq!(tokens[0].label, "Ana *L*");
    }
}

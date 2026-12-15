//! Comment text: a comment's stored text with its mentions drawn as chips
//! (`specs/COMMENT-THREAD.md`, RC-COMMENT-THREAD-3.2, after ui-components' `CommentText`).

use egui::{
    Margin, Response, Ui, Widget,
    text::{LayoutJob, TextFormat},
};
use rusty_theme::{Theme, Weight};

use crate::{CommentTextSegment, Markdown, parse_mentions};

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
}

impl<'a> CommentText<'a> {
    /// The comment `text`, as written.
    pub fn new(text: &'a str) -> Self {
        Self {
            text,
            format: CommentFormat::Plain,
            id_salt: None,
        }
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

/// The source with each mention written as its name in strong text, for the Markdown reader.
fn markdown_source(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for segment in parse_mentions(text) {
        match segment {
            CommentTextSegment::Text(run) => out.push_str(&run),
            CommentTextSegment::Mention { name, .. } => {
                out.push_str("**");
                for c in name.chars() {
                    if c.is_ascii_punctuation() {
                        out.push('\\');
                    }
                    out.push(c);
                }
                out.push_str("**");
            }
        }
    }
    out
}

/// The text with its mentions as chips: `.ui-comment-text__mention { padding: 0 4px;
/// border-radius: sm; background: accent at --ref-tint; font-weight: medium }`.
pub(crate) fn mention_job(ui: &Ui, text: &str, size: f32, color: egui::Color32) -> LayoutJob {
    let theme = Theme::of(ui);
    let tokens = theme.tokens;
    let plain = TextFormat::simple(theme.font(size, Weight::Regular), color);
    let mut chip = TextFormat::simple(theme.font(size, Weight::Medium), color);
    chip.background = Theme::mix(egui::Color32::TRANSPARENT, theme.accent(), tokens.tint);
    chip.background_margin = Margin::symmetric(4, 0);
    chip.background_corner_radius = rusty_theme::radius(tokens.radius_sm);
    chip.expand_bg = 0.0;
    let mut job = LayoutJob::default();
    for segment in parse_mentions(text) {
        match segment {
            CommentTextSegment::Text(run) => job.append(&run, 0.0, plain.clone()),
            CommentTextSegment::Mention { name, .. } => job.append(&name, 0.0, chip.clone()),
        }
    }
    job
}

impl Widget for CommentText<'_> {
    fn ui(self, ui: &mut Ui) -> Response {
        let theme = Theme::of(ui);
        match self.format {
            CommentFormat::Plain => {
                let mut job = mention_job(ui, self.text, theme.tokens.font_size_md, theme.text());
                job.wrap.max_width = ui.available_width();
                ui.add(egui::Label::new(job).wrap())
            }
            CommentFormat::Markdown => {
                let salt = self
                    .id_salt
                    .unwrap_or_else(|| egui::IdSalt::new(ui.next_auto_id()));
                Markdown::new(salt, markdown_source(self.text).as_str())
                    .show(ui)
                    .response
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn markdown_reads_mentions_as_strong_names() {
        assert_eq!(
            markdown_source("Ask @[Ana *L*](1) now"),
            r"Ask **Ana \*L\*** now"
        );
    }
}

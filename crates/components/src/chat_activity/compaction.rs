//! The mark of a compaction: where the conversation so far was condensed to make room
//! (RC-CHAT-ACTIVITY-5).

use egui::{Rect, Response, Sense, Stroke, Ui, Vec2, Widget, accesskit::Role, pos2, vec2};
use rusty_theme::{Theme, Weight};

use crate::common::{access::accesskit_node, live_region};
use crate::{Glyph, Spinner, fit::one_line, strings, trace::shimmer};

/// Where a compaction stands.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum CompactionStatus {
    /// The conversation is being condensed.
    #[default]
    Running,
    /// The assistant goes on from the condensed conversation.
    Complete,
    /// The reader stopped it, or the reply failed meanwhile.
    Stopped,
    /// It could not be condensed.
    Failed,
}

impl CompactionStatus {
    /// The icon of a settled compaction: the compaction glyph once complete, a stop or a warning
    /// when it ended otherwise; none while it runs, which shows the busy indicator instead
    /// (RC-CHAT-ACTIVITY-5.1).
    pub fn glyph(self) -> Option<Glyph> {
        match self {
            Self::Running => None,
            Self::Complete => Some(Glyph::Compaction),
            Self::Stopped => Some(Glyph::Stop),
            Self::Failed => Some(Glyph::WarningTriangle),
        }
    }
}

/// A line across the chat that marks where the conversation was condensed: a busy indicator and
/// shimmering words while it runs, then what came of it, with the tokens before and after when
/// known. Announced politely (RC-CHAT-ACTIVITY-5).
#[must_use = "add it with `ui.add(compaction)`"]
#[derive(Clone, Copy, Debug)]
pub struct ChatCompaction {
    status: CompactionStatus,
    before: Option<u64>,
    after: Option<u64>,
}

impl ChatCompaction {
    /// The mark of a compaction that stands at `status`.
    pub fn new(status: CompactionStatus) -> Self {
        Self {
            status,
            before: None,
            after: None,
        }
    }

    /// The tokens the conversation took before and takes now. They show once it is complete and
    /// both are known.
    pub fn tokens(mut self, before: Option<u64>, after: Option<u64>) -> Self {
        self.before = before;
        self.after = after;
        self
    }

    fn words(self) -> String {
        match (self.status, self.before, self.after) {
            (CompactionStatus::Running, _, _) => strings::CHAT_COMPACTING.to_owned(),
            (CompactionStatus::Complete, Some(before), Some(after)) => format!(
                "{} \u{b7} {}",
                strings::CHAT_COMPACTED,
                strings::chat_compaction_tokens(before, after)
            ),
            (CompactionStatus::Complete, _, _) => strings::CHAT_COMPACTED.to_owned(),
            (CompactionStatus::Stopped, _, _) => strings::CHAT_COMPACTION_STOPPED.to_owned(),
            (CompactionStatus::Failed, _, _) => strings::CHAT_COMPACTION_FAILED.to_owned(),
        }
    }
}

impl Widget for ChatCompaction {
    fn ui(self, ui: &mut Ui) -> Response {
        let theme = Theme::of(ui);
        let tokens = theme.tokens;
        let words = self.words();
        let running = self.status == CompactionStatus::Running;
        let color = theme.muted();
        let icon = tokens.icon_size_sm;
        // The gaps of a separator marker (`gap: 8px`) and of a trace line (`gap: 6px`).
        let (rule_gap, icon_gap) = (8.0, 6.0);
        let width = ui.available_width();
        let font = theme.font(tokens.font_size_xs, Weight::Medium);
        let room = (width - icon - icon_gap - 2.0 * rule_gap).max(0.0);
        let (mut text, _) = one_line(ui, &words, font, color, room);
        let height = text.size().y.max(icon);
        let (rect, response) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
        crate::common::access::info_labeled(&response, Role::Label, true, &words);
        live_region(ui, response.id, Role::Status, egui::accesskit::Live::Polite);
        // A role change after the label drops it: name the status again.
        accesskit_node(ui.ctx(), response.id, &mut |node| {
            node.set_label(words.clone());
            if running {
                node.set_busy();
            }
        });
        let content = icon + icon_gap + text.size().x;
        let start = (rect.center().x - content / 2.0).max(rect.min.x);
        let y = rect.center().y.round() + 0.5;
        let line = Stroke::new(1.0, theme.border());
        for (from, to) in [
            (rect.min.x, start - rule_gap),
            (start + content + rule_gap, rect.max.x),
        ] {
            if from < to {
                ui.painter().hline(from..=to, y, line);
            }
        }
        let mark =
            Rect::from_min_size(pos2(start, rect.center().y - icon / 2.0), Vec2::splat(icon));
        match self.status.glyph() {
            Some(glyph) => glyph.paint(ui.painter(), mark, color),
            None => Spinner::new().size(icon).color(color).paint(ui, mark),
        }
        let at = pos2(mark.max.x + icon_gap, rect.center().y - text.size().y / 2.0);
        if running {
            shimmer(ui, &mut text, at, color, theme.text());
        }
        ui.painter().galley(at, text, color);
        response
    }
}

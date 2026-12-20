//! The chat's search: a find bar under the header that steps through the messages holding every
//! term of the query (RC-CHAT-5.3).

use egui::{Id, Ui};

use super::model::read_message_text;
use crate::{
    Button, ChatMessageData, FindBar, Glyph, MatchOptions, Variant, split_match_terms, strings,
    text_matches_terms,
};

/// The search's state, kept with the chat's.
#[derive(Clone, Debug, Default)]
pub(super) struct Search {
    pub(super) open: bool,
    pub(super) query: String,
    /// The current match, by message id.
    pub(super) current: Option<String>,
    /// Frames left to move focus into the box: the bar's first frame may lay it out unseen,
    /// which drops a focus request.
    focus_query: u8,
    /// Last frame's box, to tell whether focus arrived.
    query_id: Option<Id>,
    focus_button: bool,
}

pub(super) const OPTIONS: MatchOptions = MatchOptions {
    match_words: false,
    ignore_accents: true,
};

/// The ids of the messages whose text holds every term of `query`, oldest first; deleted
/// messages never match (`findMessageMatches`).
pub(super) fn find_matches(messages: &[ChatMessageData], query: &str) -> Vec<String> {
    let terms = split_match_terms(query, OPTIONS);
    if terms.is_empty() {
        return Vec::new();
    }
    messages
        .iter()
        .filter(|m| !m.deleted && text_matches_terms(&read_message_text(m), &terms, OPTIONS))
        .map(|m| m.id.clone())
        .collect()
}

impl Search {
    /// The search button among the header's actions: it opens and closes the bar.
    pub(super) fn button(&mut self, ui: &mut Ui, id: Id) {
        let response = ui.push_id(id, |ui| {
            ui.add(
                Button::icon(Glyph::MagnifyingGlass, strings::CHAT_SEARCH)
                    .variant(Variant::Ghost)
                    .selected(self.open),
            )
        });
        let response = response.inner;
        let open = self.open;
        crate::common::access::widget_info(&response, &|| {
            egui::WidgetInfo::selected(
                egui::accesskit::Role::Button,
                true,
                open,
                strings::CHAT_SEARCH,
            )
        });
        if std::mem::take(&mut self.focus_button) {
            response.request_focus();
        }
        if response.clicked() {
            if self.open {
                self.close();
            } else {
                self.open = true;
                self.focus_query = 3;
            }
        }
    }

    /// Closes the bar, clearing the query; focus returns to the search button.
    fn close(&mut self) {
        self.open = false;
        self.query.clear();
        self.current = None;
        self.focus_button = true;
    }

    /// Clears everything without moving focus, as a change of conversation does.
    pub(super) fn reset(&mut self) {
        *self = Self::default();
    }

    /// The find bar, while open; steps through `messages`' matches.
    pub(super) fn bar(&mut self, ui: &mut Ui, id: Id, messages: &[ChatMessageData]) {
        if !self.open {
            return;
        }
        let matches = find_matches(messages, &self.query);
        let index = self
            .current
            .as_ref()
            .and_then(|current| matches.iter().position(|m| m == current));
        let count = (!self.query.trim().is_empty()).then_some(matches.len());
        if self.focus_query > 0 {
            let arrived = self
                .query_id
                .is_some_and(|query| ui.memory(|m| m.has_focus(query)));
            self.focus_query = if arrived { 0 } else { self.focus_query - 1 };
            ui.ctx().request_repaint();
        }
        let out = FindBar::new(&mut self.query)
            .id_salt(id)
            .label(strings::CHAT_SEARCH)
            .matches(count, index)
            .closable(true)
            .focus_query(self.focus_query > 0)
            .show(ui);
        self.query_id = Some(out.query_id);
        let matches = if out.query_changed {
            find_matches(messages, &self.query)
        } else {
            matches
        };
        if out.query_changed {
            // The newest match is current first.
            self.current = matches.last().cloned();
        } else if self
            .current
            .as_ref()
            .is_some_and(|current| !matches.contains(current))
        {
            self.current = matches.last().cloned();
        }
        let index = self
            .current
            .as_ref()
            .and_then(|current| matches.iter().position(|m| m == current));
        if !matches.is_empty() && (out.next || out.previous) {
            let last = matches.len() - 1;
            let next = match (index, out.next) {
                (None, _) => last,
                (Some(i), true) => {
                    if i == last {
                        0
                    } else {
                        i + 1
                    }
                }
                (Some(i), false) => {
                    if i == 0 {
                        last
                    } else {
                        i - 1
                    }
                }
            };
            self.current = Some(matches[next].clone());
        }
        if out.close {
            self.close();
        }
    }
}

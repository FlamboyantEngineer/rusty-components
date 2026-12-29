//! The chat's search: a find bar under the header that steps through the messages holding every
//! term of the query (RC-CHAT-5.3).

use std::{
    hash::{Hash, Hasher},
    sync::Arc,
};

use egui::{Context, Id, Ui};

use super::model::{message_text_blocks, read_message_text};
use crate::{
    Button, ChatMessageData, FindBar, Glyph, Variant, common::memory::memo, strings,
    text_match::text_filter,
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

/// The ids of the messages whose text holds every term of `query`, oldest first; deleted
/// messages never match (`findMessageMatches`).
pub(super) fn find_matches(
    messages: &[ChatMessageData],
    updates: bool,
    query: &str,
) -> Vec<String> {
    let Some(matches) = text_filter(query) else {
        return Vec::new();
    };
    messages
        .iter()
        .filter(|m| !m.deleted && matches(&read_message_text(m, updates)))
        .map(|m| m.id.clone())
        .collect()
}

/// What [`find_matches`] reads of the messages, with or without their updates, hashed without
/// joining or folding their text.
struct Searched<'a>(&'a [ChatMessageData], bool);

impl Hash for Searched<'_> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        for message in self.0 {
            message.id.hash(state);
            message.deleted.hash(state);
            message.parts.len().hash(state);
            for block in message_text_blocks(message, self.1) {
                block.hash(state);
            }
        }
    }
}

/// [`find_matches`], kept while the query and the messages stay the same and the bar is open.
fn kept_matches(
    ctx: &Context,
    id: Id,
    messages: &[ChatMessageData],
    updates: bool,
    query: &str,
) -> Arc<Vec<String>> {
    memo(
        ctx,
        id.with("matches"),
        &(query, Searched(messages, updates)),
        || Arc::new(find_matches(messages, updates, query)),
    )
}

impl Search {
    /// The search button among the header's actions: it opens and closes the bar.
    pub(super) fn button(&mut self, ui: &mut Ui, id: Id) {
        let response = ui.push_id(id, |ui| {
            ui.add(
                Button::icon(Glyph::MagnifyingGlass, strings::CHAT_SEARCH)
                    .variant(Variant::Ghost)
                    .size(rusty_theme::Size::Sm)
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

    /// The find bar, while open; steps through `messages`' matches, in their `updates` too when
    /// the chat shows them.
    pub(super) fn bar(&mut self, ui: &mut Ui, id: Id, messages: &[ChatMessageData], updates: bool) {
        if !self.open {
            return;
        }
        let matches = kept_matches(ui.ctx(), id, messages, updates, &self.query);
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
            kept_matches(ui.ctx(), id, messages, updates, &self.query)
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
            self.current = matches.get(next).cloned();
        }
        if out.close {
            self.close();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ChatPart, ChatTextPart};

    // RC-CHAT-5.3: the messages are searched once while they and the query stay the same; an
    // edit of the same length, a deletion and a new query search again.
    #[test]
    fn searches_again_only_what_changed() {
        let ctx = Context::default();
        let message = |id: &str, text: &str| ChatMessageData {
            id: id.to_owned(),
            parts: vec![ChatPart::Text(ChatTextPart {
                text: text.to_owned(),
                ..ChatTextPart::default()
            })],
            ..ChatMessageData::default()
        };
        let mut messages = vec![message("a", "Plant beans"), message("b", "Water beans")];
        let ask_with = |messages: &[ChatMessageData], updates: bool, query: &str| {
            let mut found = None;
            let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
                found = Some(kept_matches(
                    ui.ctx(),
                    Id::unique("search"),
                    messages,
                    updates,
                    query,
                ));
            });
            output.textures_delta.clear();
            found.expect("a pass ran")
        };
        let ask = |messages: &[ChatMessageData], query: &str| ask_with(messages, true, query);
        let first = ask(&messages, "beans");
        assert_eq!(*first, ["a", "b"]);
        assert!(Arc::ptr_eq(&first, &ask(&messages, "beans")));
        messages[0] = message("a", "Plant roses");
        assert_eq!(*ask(&messages, "beans"), ["b"]);
        messages[1].deleted = true;
        assert_eq!(*ask(&messages, "beans"), Vec::<String>::new());
        assert_eq!(*ask(&messages, "ros"), ["a"]);
        // RC-CHAT-1.14: what the chat leaves out is not found.
        if let Some(ChatPart::Text(text)) = messages[0].parts.first_mut() {
            text.update = true;
        }
        assert_eq!(*ask(&messages, "ros"), ["a"]);
        assert_eq!(*ask_with(&messages, false, "ros"), Vec::<String>::new());
    }
}

//! The reactions on a chat's messages: who reacted, by participant, and a participant reacting
//! (`chat-reactions.ts`, RC-CHAT-MESSAGE-ACTIONS-5).

use crate::Reaction;

/// A reaction on a chat message (`ChatReaction`): an emoji and who reacted, as participant ids,
/// names, or both; or a summary that only counts.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChatReaction {
    /// The emoji: a glyph or `:shortcode:`.
    pub emoji: String,
    /// The participants who reacted, in order; `None` for a summary.
    pub participant_ids: Option<Vec<String>>,
    /// More people who reacted, by name, after the participants.
    pub people: Vec<String>,
    /// How many reacted, when it is more than the names list.
    pub count: Option<u64>,
    /// Whether the reader reacted; only a summary (no ids) says so.
    pub reacted: bool,
}

impl ChatReaction {
    /// A reaction by the participants `ids`.
    pub fn by<S: Into<String>>(emoji: impl Into<String>, ids: impl IntoIterator<Item = S>) -> Self {
        Self {
            emoji: emoji.into(),
            participant_ids: Some(ids.into_iter().map(Into::into).collect()),
            ..Self::default()
        }
    }

    /// A summary of `count` reactions, the reader's included when `reacted`.
    pub fn summary(emoji: impl Into<String>, count: u64, reacted: bool) -> Self {
        Self {
            emoji: emoji.into(),
            count: Some(count),
            reacted,
            ..Self::default()
        }
    }

    /// More people who reacted, by name.
    #[must_use]
    pub fn people<S: Into<String>>(mut self, people: impl IntoIterator<Item = S>) -> Self {
        self.people = people.into_iter().map(Into::into).collect();
        self
    }

    /// Whether it still counts someone, so it keeps its chip.
    fn has_reactors(&self) -> bool {
        match self.count {
            Some(count) => count > 0,
            None => self.participant_ids.as_ref().map_or(0, Vec::len) + self.people.len() > 0,
        }
    }
}

/// A participant reacting to a message with an emoji, or taking the reaction back
/// (`ChatReactionChange`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChatReactionChange {
    /// The emoji.
    pub emoji: String,
    /// Who reacts.
    pub participant_id: String,
    /// Whether they now react with it.
    pub reacted: bool,
}

/// The reactions with a participant's reaction added or taken back (`setChatReaction`, for one
/// message's reactions): the participant joins the end of the reaction's ids, a new reaction
/// joins the end, an explicit count steps by one, and a reaction that no longer counts anyone
/// leaves. `None` when nothing changes: the participant already reacts that way, or the reaction
/// is a summary without ids (RC-CHAT-MESSAGE-ACTIONS-5.1).
#[must_use]
pub fn set_chat_reaction(
    reactions: &[ChatReaction],
    change: &ChatReactionChange,
) -> Option<Vec<ChatReaction>> {
    let found = reactions
        .iter()
        .enumerate()
        .find(|(_, r)| r.emoji == change.emoji);
    let Some((index, reaction)) = found else {
        if !change.reacted {
            return None;
        }
        let mut next = reactions.to_vec();
        next.push(ChatReaction::by(
            change.emoji.clone(),
            [change.participant_id.clone()],
        ));
        return Some(next);
    };
    // A summary cannot tell whether this participant is already counted.
    let ids = reaction.participant_ids.as_ref()?;
    if ids.contains(&change.participant_id) == change.reacted {
        return None;
    }
    let mut changed = reaction.clone();
    let ids = changed.participant_ids.get_or_insert_with(Vec::new);
    if change.reacted {
        ids.push(change.participant_id.clone());
    } else {
        ids.retain(|id| *id != change.participant_id);
    }
    changed.reacted = false;
    if let Some(count) = &mut changed.count {
        *count = if change.reacted {
            *count + 1
        } else {
            count.saturating_sub(1)
        };
    }
    let mut next = reactions.to_vec();
    if !changed.has_reactors() {
        next.remove(index);
    } else if let Some(slot) = next.get_mut(index) {
        *slot = changed;
    }
    Some(next)
}

/// Whether the reader reacts with the reaction: as one of its participants, else by its
/// `reacted` (`isReaderReaction`).
#[must_use]
pub fn is_reader_reaction(reaction: &ChatReaction, current_user_id: &str) -> bool {
    match &reaction.participant_ids {
        Some(ids) => ids.iter().any(|id| id == current_user_id),
        None => reaction.reacted,
    }
}

/// The reactions as a [`crate::ReactionBar`] draws them: participants named (by `name`, a
/// missing one still counted) before `people`, counted when no count is given, the reader's
/// pressed (`toReactionEntries`, RC-CHAT-MESSAGE-ACTIONS-5.2).
#[must_use]
pub fn chat_reaction_entries(
    reactions: &[ChatReaction],
    name: impl Fn(&str) -> Option<String>,
    current_user_id: &str,
) -> Vec<Reaction> {
    reactions
        .iter()
        .map(|reaction| {
            let ids = reaction.participant_ids.as_deref().unwrap_or_default();
            let mut people: Vec<String> = ids.iter().filter_map(|id| name(id)).collect();
            people.extend(reaction.people.iter().cloned());
            let count = reaction
                .count
                .unwrap_or((ids.len() + reaction.people.len()) as u64);
            Reaction::new(reaction.emoji.clone())
                .count(count)
                .people(people)
                .reacted(is_reader_reaction(reaction, current_user_id))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn change(emoji: &str, who: &str, reacted: bool) -> ChatReactionChange {
        ChatReactionChange {
            emoji: emoji.to_owned(),
            participant_id: who.to_owned(),
            reacted,
        }
    }

    /// RC-CHAT-MESSAGE-ACTIONS-5.1
    #[test]
    fn adds_steps_and_removes_reactions() {
        let list = vec![ChatReaction::by("👍", ["ana"])];
        let added = set_chat_reaction(&list, &change("👍", "ben", true)).unwrap();
        assert_eq!(
            added[0].participant_ids,
            Some(vec!["ana".to_owned(), "ben".to_owned()])
        );
        assert_eq!(set_chat_reaction(&added, &change("👍", "ben", true)), None);
        let new = set_chat_reaction(&list, &change("🎉", "ben", true)).unwrap();
        assert_eq!(new[1], ChatReaction::by("🎉", ["ben"]));
        let gone = set_chat_reaction(&list, &change("👍", "ana", false)).unwrap();
        assert_eq!(gone.len(), 0);
        let mut counted = ChatReaction::by("👍", ["ana"]);
        counted.count = Some(4);
        let stepped = set_chat_reaction(&[counted], &change("👍", "ben", true)).unwrap();
        assert_eq!(stepped[0].count, Some(5));
        let summary = [ChatReaction::summary("👍", 3, false)];
        assert_eq!(
            set_chat_reaction(&summary, &change("👍", "ben", true)),
            None
        );
        assert_eq!(set_chat_reaction(&[], &change("👍", "ben", false)), None);
    }

    /// RC-CHAT-MESSAGE-ACTIONS-5.2
    #[test]
    fn entries_name_count_and_press() {
        let list = [
            ChatReaction::by("👍", ["ana", "gone"]).people(["Guest"]),
            ChatReaction::summary("🎉", 7, true),
        ];
        let entries = chat_reaction_entries(
            &list,
            |id| (id == "ana").then(|| "Ana Lima".to_owned()),
            "ana",
        );
        assert_eq!(
            entries[0].names(),
            ["Ana Lima".to_owned(), "Guest".to_owned()]
        );
        assert_eq!(entries[0].total(), 3);
        assert!(entries[0].is_reacted());
        assert_eq!(entries[1].total(), 7);
        assert!(entries[1].is_reacted());
    }
}

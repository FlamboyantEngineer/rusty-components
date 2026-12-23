//! `groupChatMessages`: messages into date separators, the unread divider and grouped messages
//! (RC-CHAT-TRANSCRIPT-6).

use std::collections::HashSet;

use crate::Date;

use super::message::{ChatDelivery, GroupPosition};

/// The fields of a message that decide where it groups (`ChatGroupableMessage`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GroupableMessage {
    /// The message's id, which is also its key.
    pub id: String,
    /// Who wrote it; a message without an author never groups.
    pub author_id: Option<String>,
    /// When it was written: an ISO 8601 date and time, with an offset or read as wall time.
    pub created_at: String,
    /// A system notice, which never groups.
    pub system: bool,
    /// Where a sent message got to; a failed send never groups.
    pub delivery: Option<ChatDelivery>,
}

impl GroupableMessage {
    /// A message `id` by `author_id`, written at `created_at`.
    pub fn new(
        id: impl Into<String>,
        author_id: Option<&str>,
        created_at: impl Into<String>,
    ) -> Self {
        Self {
            id: id.into(),
            author_id: author_id.map(str::to_owned),
            created_at: created_at.into(),
            system: false,
            delivery: None,
        }
    }
}

/// How [`group_chat_messages`] groups (`GroupChatMessagesOptions`).
#[derive(Clone, Debug)]
pub struct GroupOptions {
    /// The first message the reader has not seen; the unread divider goes before it.
    pub first_unread_id: Option<String>,
    /// The longest pause between two messages of one group, in seconds; 5 minutes by default.
    pub max_gap: f64,
    /// The time zone whose days the date separators follow: the reader's.
    pub time_zone: jiff::tz::TimeZone,
}

impl GroupOptions {
    /// Days in `time_zone`, five-minute groups and no unread divider.
    pub fn new(time_zone: jiff::tz::TimeZone) -> Self {
        Self {
            first_unread_id: None,
            max_gap: 300.0,
            time_zone,
        }
    }

    /// Days in the named IANA time zone, else UTC.
    pub fn in_zone(name: &str) -> Self {
        Self::new(jiff::tz::TimeZone::get(name).unwrap_or(jiff::tz::TimeZone::UTC))
    }
}

/// One entry of the sequence to render (`ChatSequenceItem`); its key is stable across frames.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ChatSequenceItem {
    /// A date separator before the first message of a day.
    Date {
        /// `date-<day>`, or a spare key when a message owns it.
        key: String,
        /// The day, `YYYY-MM-DD`.
        date: String,
    },
    /// The unread divider.
    Unread {
        /// `unread`, or a spare key.
        key: String,
    },
    /// A message, by its index in the input, with its group position.
    Message {
        /// The message's id.
        key: String,
        /// Its index in the messages given.
        index: usize,
        /// Its place in a run by one author.
        position: GroupPosition,
    },
}

impl ChatSequenceItem {
    /// The item's key.
    pub fn key(&self) -> &str {
        match self {
            Self::Date { key, .. } | Self::Unread { key } | Self::Message { key, .. } => key,
        }
    }
}

/// An instant in seconds and its day in the zone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Moment {
    instant: i64,
    day: Date,
}

/// Reads a date and time: with an offset or `Z` as that instant, a floating one as wall time in
/// `zone` (RC-CHAT-TRANSCRIPT-6.3).
pub(crate) fn chat_timestamp(text: &str, zone: &jiff::tz::TimeZone) -> Option<jiff::Timestamp> {
    if let Ok(stamp) = text.parse::<jiff::Timestamp>() {
        return Some(stamp);
    }
    let civil = text.parse::<jiff::civil::DateTime>().ok()?;
    Some(civil.to_zoned_datetime(zone.clone()).ok()?.timestamp())
}

fn read_moment(text: &str, zone: &jiff::tz::TimeZone) -> Option<Moment> {
    let instant = chat_timestamp(text, zone)?;
    let local = instant.as_second() + i64::from(zone.to_offset(instant).seconds());
    Some(Moment {
        instant: instant.as_second(),
        day: Date::from_days(local.div_euclid(86_400)),
    })
}

fn groupable(message: &GroupableMessage) -> bool {
    message.author_id.as_deref().is_some_and(|a| !a.is_empty())
        && !message.system
        && message.delivery != Some(ChatDelivery::Failed)
}

enum Placed {
    Date(Date),
    Unread,
    Message { index: usize, joins: bool },
}

/// Turns messages, oldest first, into the sequence to render: a date separator before the first
/// message of each day, the unread divider before `first_unread_id`, and each message with its
/// group position (`groupChatMessages`, RC-CHAT-TRANSCRIPT-6).
pub fn group_chat_messages(
    messages: &[GroupableMessage],
    options: &GroupOptions,
) -> Vec<ChatSequenceItem> {
    let mut placed = Vec::with_capacity(messages.len() + 4);
    let mut used: HashSet<String> = HashSet::new();
    let mut previous: Option<(usize, Moment)> = None;
    let mut day: Option<Date> = None;
    for (index, message) in messages.iter().enumerate() {
        used.insert(message.id.clone());
        let moment = read_moment(&message.created_at, &options.time_zone);
        if let Some(moment) = moment
            && day != Some(moment.day)
        {
            placed.push(Placed::Date(moment.day));
            day = Some(moment.day);
            previous = None;
        }
        if options.first_unread_id.as_deref() == Some(message.id.as_str()) {
            placed.push(Placed::Unread);
            previous = None;
        }
        let joins = match (previous, moment) {
            (Some((before, then)), Some(now)) => messages.get(before).is_some_and(|earlier| {
                groupable(earlier)
                    && groupable(message)
                    && earlier.author_id == message.author_id
                    && ((now.instant - then.instant).abs() as f64) <= options.max_gap
            }),
            _ => false,
        };
        placed.push(Placed::Message { index, joins });
        previous = moment.map(|moment| (index, moment));
    }
    let take = |preferred: String, used: &mut HashSet<String>| {
        let mut key = preferred;
        while used.contains(&key) {
            key.insert(0, '#');
        }
        used.insert(key.clone());
        key
    };
    let mut out = Vec::with_capacity(placed.len());
    for (position, entry) in placed.iter().enumerate() {
        out.push(match entry {
            Placed::Date(date) => {
                let date = date_text(*date);
                ChatSequenceItem::Date {
                    key: take(format!("date-{date}"), &mut used),
                    date,
                }
            }
            Placed::Unread => ChatSequenceItem::Unread {
                key: take("unread".to_owned(), &mut used),
            },
            Placed::Message { index, joins } => {
                let joins_next = matches!(
                    placed.get(position + 1),
                    Some(Placed::Message { joins: true, .. })
                );
                ChatSequenceItem::Message {
                    key: messages
                        .get(*index)
                        .map(|message| message.id.clone())
                        .unwrap_or_default(),
                    index: *index,
                    position: match (joins, joins_next) {
                        (true, true) => GroupPosition::Middle,
                        (true, false) => GroupPosition::Last,
                        (false, true) => GroupPosition::First,
                        (false, false) => GroupPosition::Single,
                    },
                }
            }
        });
    }
    out
}

/// `YYYY-MM-DD`.
pub(crate) fn date_text(date: Date) -> String {
    let (year, month, day) = date.ymd();
    format!("{year:04}-{month:02}-{day:02}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn by(id: &str, author: &str, at: &str) -> GroupableMessage {
        GroupableMessage::new(id, Some(author), at)
    }

    fn positions(items: &[ChatSequenceItem]) -> Vec<String> {
        items
            .iter()
            .map(|item| match item {
                ChatSequenceItem::Date { key, .. } | ChatSequenceItem::Unread { key } => {
                    key.clone()
                }
                ChatSequenceItem::Message { key, position, .. } => format!("{key}:{position:?}"),
            })
            .collect()
    }

    // RC-CHAT-TRANSCRIPT-6.1, 6.2: days, the unread divider and runs by one author.
    #[test]
    fn groups_runs_and_breaks_them() {
        let messages = [
            by("1", "ana", "2026-04-17T23:58:00Z"),
            by("2", "ana", "2026-04-18T00:01:00Z"),
            by("3", "ana", "2026-04-18T00:02:00Z"),
            by("4", "ana", "2026-04-18T00:03:00Z"),
            by("5", "ben", "2026-04-18T00:04:00Z"),
            by("6", "ben", "2026-04-18T00:20:00Z"),
        ];
        let mut options = GroupOptions::in_zone("UTC");
        options.first_unread_id = Some("4".to_owned());
        assert_eq!(
            positions(&group_chat_messages(&messages, &options)),
            [
                "date-2026-04-17",
                "1:Single",
                "date-2026-04-18",
                "2:First",
                "3:Last",
                "unread",
                "4:Single",
                "5:Single",
                "6:Single",
            ]
        );
    }

    // RC-CHAT-TRANSCRIPT-6.1, 6.3: a divider yields its key to a message; floating times are wall
    // time in the zone, and an offset time is that instant.
    #[test]
    fn keys_and_zones() {
        let messages = [
            by("date-2026-04-18", "ana", "2026-04-18T09:00:00"),
            by("b", "ana", "2026-04-18T22:30:00-04:00"),
        ];
        let items = group_chat_messages(&messages, &GroupOptions::in_zone("America/New_York"));
        assert_eq!(
            positions(&items),
            ["#date-2026-04-18", "date-2026-04-18:Single", "b:Single"]
        );
        let items = group_chat_messages(&messages, &GroupOptions::in_zone("UTC"));
        assert_eq!(items[2].key(), "date-2026-04-19");
    }
}

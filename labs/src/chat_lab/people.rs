//! Between two people (`chat-people-cases.tsx`), Group conversation and Very long history
//! (`chat-group-cases.tsx`), and Header, search and conversation list (`chat-chrome-cases.tsx`).

use egui::Ui;
use rusty_components::{
    Avatar, Button, Chat, ChatConversation, ChatDelivery, ChatList, ChatListParticipant,
    ChatMessageData, ChatPart, ChatParticipant, ChatReaction, ChatTextPart, LoadingCard,
    MessageToken, Size, TokenKind, Variant,
};

use super::host::PeopleHost;
use super::{
    ChatLab, LAB_NOW, READER, ana, ben, cells, log_line, mia, reader, team_people, text_message,
};
use crate::section::{caption, cycled, section};

const ANA_REPLIES: [&str; 3] = [
    "Sounds good!",
    "Sure, I will check the stall by the fountain.",
    "Ha, deal. See you there.",
];

/// The conversations between people.
#[derive(Debug, Default)]
pub(crate) struct PeopleState {
    pair: Option<PeopleHost>,
    team: Option<PeopleHost>,
    last_read: Option<String>,
    long: Option<PeopleHost>,
    chrome: Option<Vec<ChromeConversation>>,
    selected: usize,
}

/// One conversation of the chrome demo, with its host's controls.
#[derive(Debug)]
struct ChromeConversation {
    id: &'static str,
    title: &'static str,
    participants: Vec<ChatParticipant>,
    host: PeopleHost,
    muted: bool,
    checking: bool,
}

fn with_delivery(mut message: ChatMessageData, delivery: ChatDelivery) -> ChatMessageData {
    message.delivery = Some(delivery);
    message
}

fn pair_messages() -> Vec<ChatMessageData> {
    let mut bags = text_message(
        "pair-3",
        "ana",
        "2026-04-19T18:06:00",
        "Perfect. I will bring the big bags.",
    );
    bags.reactions = vec![
        ChatReaction::by("👍", [READER]),
        ChatReaction::by("🏃", ["ana"]),
    ];
    vec![
        text_message(
            "pair-1",
            "ana",
            "2026-04-19T18:02:00",
            "Are we still on for the market on Saturday?",
        ),
        with_delivery(
            text_message(
                "pair-1b",
                READER,
                "2026-04-19T18:04:00",
                "Yes! 9 at the main gate?",
            ),
            ChatDelivery::Read,
        ),
        with_delivery(
            text_message(
                "pair-2",
                READER,
                "2026-04-19T18:05:00",
                "Yes! 9 at the main gate?",
            ),
            ChatDelivery::Read,
        ),
        bags,
        with_delivery(
            text_message(
                "pair-4",
                READER,
                "2026-04-20T08:40:00",
                "Can you also pick up coffee beans on the way?",
            ),
            ChatDelivery::Failed,
        ),
    ]
}

/// A text message with mentions of the people named (`withMentions`).
fn with_mentions(
    id: &str,
    author: &str,
    time: &str,
    text: &str,
    people: &[(&str, &str)],
) -> ChatMessageData {
    let tokens = people
        .iter()
        .filter_map(|(person, label)| {
            let start = text.find(label)?;
            Some(MessageToken {
                range: start..start + label.len(),
                kind: TokenKind::Mention,
                id: (*person).to_owned(),
                label: label.trim_start_matches('@').to_owned(),
                bare: false,
                trigger: None,
            })
        })
        .collect();
    let mut message = text_message(id, author, time, text);
    message.parts = vec![ChatPart::Text(ChatTextPart {
        text: text.to_owned(),
        tokens,
        ..ChatTextPart::default()
    })];
    message
}

pub(crate) fn team_messages() -> Vec<ChatMessageData> {
    let mut start = text_message("team-10", "ana", "2026-04-20T08:12:00", "8:30 start then?");
    start.reply_to = Some("team-4".to_owned());
    vec![
        text_message(
            "team-1",
            "ana",
            "2026-04-18T09:00:00",
            "Morning! Who is in for the hike next weekend?",
        ),
        text_message(
            "date-2026-04-18",
            "ana",
            "2026-04-18T09:01:00",
            "I can drive four people.",
        ),
        text_message("team-3", "ben", "2026-04-18T09:20:00", "Count me in."),
        text_message(
            "team-4",
            "mia",
            "2026-04-18T09:22:00",
            "Me too, if we start after 8.",
        ),
        with_delivery(
            with_mentions(
                "team-5",
                READER,
                "2026-04-19T17:30:00",
                "@Ana Lopez can you share the trail map?",
                &[("ana", "@Ana Lopez")],
            ),
            ChatDelivery::Read,
        ),
        text_message(
            "team-6",
            "ana",
            "2026-04-19T17:45:00",
            "Here it is: the loop is **12 km** with one steep part.",
        ),
        text_message("team-7", "ben", "2026-04-19T17:47:00", "Looks great."),
        text_message(
            "team-8",
            "ben",
            "2026-04-19T17:48:00",
            "I will bring snacks.",
        ),
        text_message(
            "team-9",
            "mia",
            "2026-04-20T08:10:00",
            "The forecast looks fine for Saturday.",
        ),
        start,
        text_message("team-11", "ben", "2026-04-20T08:30:00", "Works for me."),
        text_message(
            "team-12",
            "mia",
            "2026-04-20T09:00:00",
            "Should we book the hut for lunch?",
        ),
        text_message(
            "team-13",
            "ana",
            "2026-04-20T09:05:00",
            "Yes, I can call them.",
        ),
        with_mentions(
            "team-14",
            "ben",
            "2026-04-20T09:06:00",
            "@Sam Reed you have the club card, right?",
            &[(READER, "@Sam Reed")],
        ),
    ]
}

fn team_older_pages() -> Vec<Vec<ChatMessageData>> {
    vec![
        vec![
            text_message(
                "team-older-3",
                "mia",
                "2026-04-17T19:00:00",
                "The photos from last time are up.",
            ),
            text_message(
                "team-older-4",
                "ben",
                "2026-04-17T19:04:00",
                "The lake one is my favourite.",
            ),
        ],
        vec![
            text_message(
                "team-older-1",
                "ana",
                "2026-04-16T12:00:00",
                "Welcome to the hiking group!",
            ),
            with_delivery(
                text_message(
                    "team-older-2",
                    READER,
                    "2026-04-16T12:10:00",
                    "Thanks for adding me.",
                ),
                ChatDelivery::Read,
            ),
        ],
    ]
}

/// `count` messages, one every eleven minutes up to 10:00, one of them the only to mention the
/// lighthouse, for the search to find while virtualized away.
fn long_history(count: usize) -> Vec<ChatMessageData> {
    const AUTHORS: [&str; 4] = ["ana", "ben", "mia", READER];
    const TOPICS: [&str; 5] = [
        "the route",
        "the lunch stop",
        "the train back",
        "the gear list",
        "the photos",
    ];
    // 2026-04-20 10:00 UTC.
    let end = 1_776_679_200_i64;
    (0..count)
        .map(|index| {
            let text = if index == 40 {
                "Message 41: does anyone remember the lighthouse trail?".to_owned()
            } else {
                format!(
                    "Message {}: a note about {}.",
                    index + 1,
                    *cycled(&TOPICS, index)
                )
            };
            let at =
                jiff::Timestamp::from_second(end - i64::try_from(count - index).unwrap_or(0) * 660)
                    .map(|t| t.strftime("%Y-%m-%dT%H:%M:%SZ").to_string())
                    .unwrap_or_default();
            ChatMessageData::new(
                format!("long-{}", index + 1),
                Some(*cycled(&AUTHORS, index)),
                at,
                vec![ChatPart::text(text)],
            )
        })
        .collect()
}

/// The Between two people section.
pub(crate) fn between_two(ui: &mut Ui, lab: &mut ChatLab) {
    let host = lab
        .people
        .pair
        .get_or_insert_with(|| PeopleHost::new(pair_messages(), Some(("ana", &ANA_REPLIES))));
    host.tick(ui);
    section(
        ui,
        "Between two people",
        "Your messages walk through Sending, Sent, Delivered and Read; the failed one offers Retry. Ana shows as Active in the header, types (the indicator under the transcript) and answers. Hover or focus a message for its actions: Reply quotes it in a banner above the composer, React adds an emoji, and on your own messages Edit (or Up in the empty composer) edits it in place and Delete asks first. Your first answer went twice with the same words: Edit on either starts from that message, leaving any edit of the other. Deleting the message you are replying to ends the reply and keeps your words. Ana's side takes a moment to store an edit: words you add while it saves stay in the composer for another Save.",
        |ui| {
            let people = [reader(), ana()];
            let typing = host.typing.clone();
            let copied = host
                .log
                .last()
                .cloned()
                .unwrap_or_else(|| "nothing".to_owned());
            let out = Chat::new("lab-pair", &host.messages, &people, READER)
                .composer(true)
                .conversation("lab-pair-ana")
                .title("Ana Lopez")
                .now(LAB_NOW)
                .height(520.0)
                .typing(&typing)
                .header_actions(move |ui| caption(ui, &format!("Copied: {copied}")))
                .placeholder("Message Ana")
                .replies(true)
                .reacts(true)
                .edits(true)
                .deletes(true)
                .retries(true)
                .copies(true)
                .submission(host.submission())
                .show(ui);
            host.apply(&out, ui);
        },
    );
}

/// The Group conversation and Very long history sections.
pub(crate) fn group(ui: &mut Ui, lab: &mut ChatLab) {
    let state = &mut lab.people;
    let team = state.team.get_or_insert_with(|| {
        PeopleHost::new(team_messages(), None).with_older(team_older_pages())
    });
    team.tick(ui);
    let last_read = &mut state.last_read;
    section(
        ui,
        "Group conversation",
        "Messages group by author within five minutes and a date separator leads each day; mentions show as pills. The avatars under a message are the people who read up to it (press them for the list). The New messages divider marks the first unread message, the bar above says how many are unread with a Jump button, and scrolling up loads older history while keeping your place. Press the quote in Ana's 8:30 message to jump to the message it answers, highlighted.",
        |ui| {
            let people = team_people();
            let read = [("ana", "team-14"), ("ben", "team-12"), ("mia", "team-14")]
                .map(|(who, at)| (who.to_owned(), at.to_owned()));
            let (has_older, loading) = team.older();
            let shown = last_read.clone().unwrap_or_else(|| "none".to_owned());
            let out = Chat::new("lab-team", &team.messages, &people, READER)
                .composer(true)
                .conversation("lab-team")
                .title("Hiking group")
                .now(LAB_NOW)
                .height(460.0)
                .read_positions(&read)
                .first_unread(Some("team-9"))
                .older(has_older, loading)
                .header_actions(move |ui| caption(ui, &format!("Read up to {shown}")))
                .placeholder("Message the hiking group")
                .replies(true)
                .reacts(true)
                .edits(true)
                .deletes(true)
                .show(ui);
            if let Some(id) = &out.read {
                *last_read = Some(id.clone());
            }
            team.apply(&out, ui);
        },
    );
    let long = state
        .long
        .get_or_insert_with(|| PeopleHost::new(long_history(5000), None));
    long.tick(ui);
    section(
        ui,
        "Very long history",
        "Five thousand messages, virtualized: only the messages near the view are drawn. The search in the header searches the conversation's data, so “lighthouse” finds message 41 although it is far out of view, scrolls to it and highlights it; Enter and Shift+Enter step through matches and Escape returns to the found message.",
        |ui| {
            let people = team_people();
            let out = Chat::new("lab-long-history", &long.messages, &people, READER)
                .composer(true)
                .conversation("lab-long-history")
                .title("Club archive")
                .searchable(true)
                .virtualized(true)
                .now(LAB_NOW)
                .height(420.0)
                .placeholder("Message the club")
                .show(ui);
            long.apply(&out, ui);
        },
    );
}

fn chrome_conversations() -> Vec<ChromeConversation> {
    let conversation = |id, title, participants, messages| ChromeConversation {
        id,
        title,
        participants,
        host: PeopleHost::new(messages, None),
        muted: false,
        checking: false,
    };
    vec![
        conversation(
            "chrome-ana",
            "Ana Lopez",
            vec![reader(), ana()],
            vec![
                text_message(
                    "chrome-ana-1",
                    "ana",
                    "2026-04-20T09:40:00",
                    "Did you find the tickets?",
                ),
                with_delivery(
                    text_message(
                        "chrome-ana-2",
                        READER,
                        "2026-04-20T09:42:00",
                        "Yes, two for the 10:15 boat.",
                    ),
                    ChatDelivery::Read,
                ),
            ],
        ),
        conversation(
            "chrome-team",
            "Weekend team",
            vec![reader(), ana(), ben(), mia()],
            vec![
                text_message(
                    "chrome-team-1",
                    "ben",
                    "2026-04-20T08:00:00",
                    "Bikes or the bus to the coast?",
                ),
                text_message(
                    "chrome-team-2",
                    "mia",
                    "2026-04-20T08:03:00",
                    "Bikes, if the wind is calm.",
                ),
                text_message(
                    "chrome-team-3",
                    "ana",
                    "2026-04-20T08:05:00",
                    "The wind is calm until noon.",
                ),
            ],
        ),
        conversation(
            "chrome-ben",
            "Ben Carter",
            vec![reader(), ben()],
            vec![text_message(
                "chrome-ben-1",
                "ben",
                "2026-04-19T16:00:00",
                "Thanks for the map!",
            )],
        ),
    ]
}

/// A row of the conversation list for a lab conversation.
fn list_row(conversation: &ChromeConversation) -> ChatConversation {
    let last = conversation.host.messages.last();
    ChatConversation {
        last_message: last.and_then(|m| match m.parts.first() {
            Some(ChatPart::Text(text)) => Some(text.text.clone()),
            _ => None,
        }),
        time: last.map(|m| m.created_at.clone()),
        participants: conversation
            .participants
            .iter()
            .filter(|p| p.id != READER)
            .map(|p| ChatListParticipant {
                id: p.id.clone(),
                avatar: Avatar::new(p.name.clone()).color_key(p.id.clone()),
                presence: p.status,
                presence_label: None,
            })
            .collect(),
        ..ChatConversation::new(conversation.id, conversation.title)
    }
}

/// The Header, search and conversation list section.
pub(crate) fn chrome(ui: &mut Ui, lab: &mut ChatLab) {
    let state = &mut lab.people;
    let conversations = state.chrome.get_or_insert_with(chrome_conversations);
    if state.selected == 0 && conversations.len() > 1 {
        // The team's conversation opens first.
        state.selected = 1;
    }
    for conversation in conversations.iter_mut() {
        conversation.host.tick(ui);
    }
    let selected = &mut state.selected;
    section(
        ui,
        "Header, search and conversation list",
        "Search for wind, then switch conversations to clear the search and restore the other draft. Ben's conversation keeps the search and header controls without a title. Open the team avatars to see each person's presence. Check route shows the host's check over the conversation while you can still mute, type or stop the check.",
        |ui| {
            let rows: Vec<ChatConversation> = conversations.iter().map(list_row).collect();
            let items = [(String::new(), 0), (String::new(), 1)];
            let list_width = (ui.available_width() / 3.0).max(220.0);
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 16.0;
                cells(ui, list_width, items.into_iter().take(1), |ui, _| {
                    let out = ChatList::new("lab-chrome-list", &rows)
                        .selected(conversations.get(*selected).map(|c| c.id))
                        .now(LAB_NOW)
                        .height(480.0)
                        .show(ui);
                    if let Some(id) = out.selected
                        && let Some(at) = conversations.iter().position(|c| c.id == id)
                    {
                        *selected = at;
                    }
                });
                let width = ui.available_width();
                ui.vertical(|ui| {
                    ui.set_width(width);
                    let Some(conversation) = conversations.get_mut(*selected) else {
                        return;
                    };
                    if conversation.checking {
                        ui.add(LoadingCard::new().label("Checking the route…"));
                        if ui.add(Button::new("Stop checking")).clicked() {
                            conversation.checking = false;
                        }
                    }
                    let muted = &mut conversation.muted;
                    let checking = &mut conversation.checking;
                    let typing = conversation.host.typing.clone();
                    let mut chat = Chat::new(
                        ("lab-chrome", conversation.id),
                        &conversation.host.messages,
                        &conversation.participants,
                        READER,
                    )
                    .composer(true)
                    .conversation(conversation.id)
                    .now(LAB_NOW)
                    .height(480.0)
                    .typing(&typing)
                    .searchable(true)
                    .copies(true)
                    .replies(true)
                    .header_actions(|ui| {
                        let mute = Button::new(if *muted { "Muted" } else { "Mute" })
                            .size(Size::Sm)
                            .variant(Variant::Ghost)
                            .selected(*muted);
                        if ui.add(mute).clicked() {
                            *muted = !*muted;
                        }
                        if ui.add(Button::new("Check route").size(Size::Sm)).clicked() {
                            *checking = true;
                        }
                    });
                    if conversation.id != "chrome-ben" {
                        chat = chat.title(conversation.title);
                    }
                    let out = chat.show(ui);
                    conversation.host.apply(&out, ui);
                });
            });
            if let Some(conversation) = conversations.get(*selected) {
                log_line(ui, "Copied", &conversation.host.log);
            }
        },
    );
}

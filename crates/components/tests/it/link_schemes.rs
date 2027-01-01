//! Links of a host's own schemes in authored text (RC-LINK-3): kept where the host lists them,
//! reported when followed, and never opened by the platform.

use super::support::{opened_so_far, window_of};
use egui::accesskit::Role;
use egui_kittest::{Harness, kittest::Queryable as _};
use rusty_components::{
    Chat, ChatMessageData, ChatPart, ChatParticipant, ChatParts, ChatTextFormat, ChatTextPart,
    CommentAuthor, CommentFormat, CommentText, CommentThread, Markdown, ThreadComment,
};

/// What followed links did.
#[derive(Default)]
struct Seen {
    clicked: Vec<String>,
    opened: Vec<String>,
}

/// Draws the text with the given schemes and answers the link followed.
type Draw = fn(&mut egui::Ui, &'static str, &'static [&'static str]) -> Option<String>;

fn page(
    draw: Draw,
    source: &'static str,
    schemes: &'static [&'static str],
) -> Harness<'static, Seen> {
    let mut harness = window_of(
        egui::vec2(720.0, 480.0),
        Seen::default(),
        move |ui, seen| {
            rusty_theme::install(ui.ctx(), rusty_theme::Flavor::Reference);
            seen.clicked.extend(draw(ui, source, schemes));
            let opened = opened_so_far(ui).into_iter().map(|(url, _)| url);
            seen.opened.extend(opened);
        },
    );
    harness.run_steps(3);
    harness
}

fn text(source: &str) -> ChatPart {
    ChatPart::Text(ChatTextPart {
        text: source.to_owned(),
        format: Some(ChatTextFormat::Markdown),
        ..ChatTextPart::default()
    })
}

const WIDGETS: [(&str, Draw); 5] = [
    ("Markdown", |ui, source, schemes| {
        Markdown::new("doc", source)
            .link_schemes(schemes)
            .show(ui)
            .clicked_link
    }),
    ("CommentText", |ui, source, schemes| {
        CommentText::new(source)
            .format(CommentFormat::Markdown)
            .link_schemes(schemes)
            .show(ui)
            .clicked_link
    }),
    ("CommentThread", |ui, source, schemes| {
        let mut comment = ThreadComment::new("c1", CommentAuthor::new("Ana Lopez"), source);
        comment.format = CommentFormat::Markdown;
        CommentThread::new("thread", std::slice::from_ref(&comment))
            .link_schemes(schemes)
            .show(ui)
            .clicked_link
    }),
    ("ChatParts", |ui, source, schemes| {
        let parts = [text(source)];
        ChatParts::new("message", &parts)
            .link_schemes(schemes)
            .show(ui)
            .clicked_link
    }),
    ("Chat", |ui, source, schemes| {
        let messages = [ChatMessageData::new(
            "m1",
            Some("ana"),
            "2026-03-02T09:40:00Z",
            vec![text(source)],
        )];
        let participants = [
            ChatParticipant::new("me", "Sam Rivera"),
            ChatParticipant::new("ana", "Ana Lopez"),
        ];
        Chat::new("chat", &messages, &participants, "me")
            .now(1_772_445_600.0)
            .link_schemes(schemes)
            .show(ui)
            .clicked_link
    }),
];

// RC-LINK-3.1, RC-MARKDOWN-2.23, RC-COMMENT-THREAD-3.10, RC-CHAT-PARTS-2.8, RC-CHAT-1.15: a listed
// scheme is a link that is reported and opens nothing, though the host set no policy.
#[test]
fn a_listed_scheme_is_reported_and_never_opened() {
    for (name, draw) in WIDGETS {
        let mut harness = page(draw, "See [Item 12](item:12) again.", &["item"]);
        harness.get_by_role_and_label(Role::Link, "Item 12").click();
        harness.run_steps(3);
        assert_eq!(harness.state().clicked, ["item:12"], "{name}");
        assert_eq!(harness.state().opened, Vec::<String>::new(), "{name}");
    }
}

// RC-LINK-3.1: an unlisted scheme stays text, and one that could run or read something does though
// it is listed.
#[test]
fn unlisted_and_unsafe_schemes_stay_text() {
    for (name, draw) in WIDGETS {
        let harness = page(draw, "See [Item 12](item:12) again.", &[]);
        assert_eq!(
            harness.query_all_by_role(Role::Link).count(),
            0,
            "{name} without schemes"
        );
        let harness = page(
            draw,
            "[one](javascript:alert) [two](data:text/html,x) [three](file:///etc/hosts) [four](vbscript:x)",
            &["javascript", "data", "file", "vbscript"],
        );
        assert_eq!(
            harness.query_all_by_role(Role::Link).count(),
            0,
            "{name} with unsafe schemes"
        );
    }
}

// RC-LINK-3.1: the schemes of a thread hold for the text its host draws in the comments' place.
#[test]
fn a_threads_schemes_hold_for_the_hosts_own_text() {
    let mut harness = page(
        |ui, source, schemes| {
            let comment = ThreadComment::new("c1", CommentAuthor::new("Ana Lopez"), source);
            let mut clicked = None;
            let body = |ui: &mut egui::Ui, comment: &ThreadComment| {
                clicked = Markdown::new("body", comment.text.as_str())
                    .show(ui)
                    .clicked_link;
                true
            };
            let _ = CommentThread::new("thread", std::slice::from_ref(&comment))
                .body(body)
                .link_schemes(schemes)
                .show(ui);
            clicked
        },
        "See [Item 12](item:12).",
        &["item"],
    );
    harness.get_by_role_and_label(Role::Link, "Item 12").click();
    harness.run_steps(3);
    assert_eq!(harness.state().clicked, ["item:12"]);
    assert_eq!(harness.state().opened, Vec::<String>::new());
}

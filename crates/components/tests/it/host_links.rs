//! One link policy for every widget that opens links (RC-LINK-2): the links the host follows
//! itself are reported and never opened, the others open as before.

use egui::{OutputCommand, accesskit::Role};
use egui_kittest::{Harness, kittest::Queryable as _};
use rusty_components::{
    Chat, ChatMessageData, ChatPart, ChatParticipant, ChatTextFormat, ChatTextPart, CommentAuthor,
    CommentFormat, CommentText, CommentThread, Markdown, MessageReference,
    MessageReferencePresentation, ThreadComment, host_link_followed, set_host_links,
};

const PLAN: &str = "https://app.example/plans/4";
const DOCS: &str = "https://example.com/docs";

/// What a pass reported: the widget's followed link, the policy's, and what the platform opens.
#[derive(Default)]
struct Seen {
    clicked: Vec<String>,
    followed: Vec<String>,
    opened: Vec<String>,
}

impl Seen {
    fn record(&mut self, ui: &egui::Ui, clicked: Option<String>) {
        self.clicked.extend(clicked);
        self.followed.extend(host_link_followed(ui.ctx()));
        self.opened.extend(ui.ctx().output(|output| {
            output
                .commands
                .iter()
                .filter_map(|command| match command {
                    OutputCommand::OpenUrl(open) => Some(open.url.clone()),
                    OutputCommand::CopyText(_)
                    | OutputCommand::TextSelectionSettled(_)
                    | OutputCommand::CopyImage(_) => None,
                })
                .collect::<Vec<_>>()
        }));
    }
}

type Draw = fn(&mut egui::Ui) -> Option<String>;

fn page(draw: Draw) -> Harness<'static, Seen> {
    Harness::builder()
        .with_size(egui::vec2(720.0, 640.0))
        .build_ui_state(
            move |ui, seen: &mut Seen| {
                rusty_theme::install(ui.ctx(), rusty_theme::Flavor::Reference);
                set_host_links(ui.ctx(), |url| url.starts_with("https://app.example/"));
                let clicked = draw(ui);
                seen.record(ui, clicked);
            },
            Seen::default(),
        )
}

/// Follows the link named `label` and answers what the page saw.
fn follow(harness: &mut Harness<'_, Seen>, label: &str) -> Seen {
    harness.run_steps(3);
    harness.get_by_role_and_label(Role::Link, label).click();
    harness.run_steps(2);
    std::mem::take(harness.state_mut())
}

/// Each widget's host link is reported in its response and by the policy and never opened; its
/// other link opens as before.
fn expect_policy(draw: Draw) {
    let mut harness = page(draw);
    let plan = follow(&mut harness, "the plan");
    assert_eq!(plan.clicked, [PLAN], "the host link is reported");
    assert_eq!(plan.followed, [PLAN], "the policy took the host link");
    assert_eq!(
        plan.opened,
        Vec::<String>::new(),
        "nothing opened the host link"
    );
    let docs = follow(&mut harness, "the docs");
    assert_eq!(
        docs.followed,
        Vec::<String>::new(),
        "the policy left the other link"
    );
    assert_eq!(docs.opened, [DOCS], "the other link opened");
}

const SOURCE: &str =
    "Read [the plan](https://app.example/plans/4) and [the docs](https://example.com/docs).";

// RC-LINK-2.1, RC-LINK-2.2: in Markdown.
#[test]
fn markdown_reports_host_links_and_opens_others() {
    expect_policy(|ui| Markdown::new("doc", SOURCE).show(ui).clicked_link);
}

// RC-LINK-2.1, RC-COMMENT-THREAD-3.9: in comment text, which reports the link it followed.
#[test]
fn comment_text_reports_host_links_and_opens_others() {
    expect_policy(|ui| {
        CommentText::new(SOURCE)
            .format(CommentFormat::Markdown)
            .show(ui)
            .clicked_link
    });
}

// RC-LINK-2.1, RC-COMMENT-THREAD-3.9: in a comment thread, which reports the link followed in a
// comment.
#[test]
fn comment_thread_reports_host_links_and_opens_others() {
    expect_policy(|ui| {
        let mut comment = ThreadComment::new("c1", CommentAuthor::new("Ana Lopez"), SOURCE);
        comment.format = CommentFormat::Markdown;
        CommentThread::new("thread", std::slice::from_ref(&comment))
            .show(ui)
            .clicked_link
    });
}

// RC-LINK-2.1: in a chat transcript.
#[test]
fn chat_reports_host_links_and_opens_others() {
    expect_policy(|ui| {
        let part = ChatPart::Text(ChatTextPart {
            text: SOURCE.to_owned(),
            format: Some(ChatTextFormat::Markdown),
            ..ChatTextPart::default()
        });
        let messages = [ChatMessageData::new(
            "m1",
            Some("ana"),
            "2026-03-02T09:40:00Z",
            vec![part],
        )];
        let participants = [
            ChatParticipant::new("me", "Sam Rivera"),
            ChatParticipant::new("ana", "Ana Lopez"),
        ];
        Chat::new("chat", &messages, &participants, "me")
            .now(1_772_445_600.0)
            .show(ui)
            .clicked_link
    });
}

// RC-LINK-2.1: a message reference's label link, which a host link never opens.
#[test]
fn message_reference_reports_host_links_and_opens_others() {
    fn reference(href: &str) -> MessageReferencePresentation {
        MessageReferencePresentation {
            href: Some(href.to_owned()),
            label_link: true,
            ..MessageReferencePresentation::default()
        }
    }
    let mut harness = page(|ui| {
        let plan = MessageReference::new("the plan")
            .presentation(reference(PLAN))
            .show(ui)
            .opened;
        let docs = MessageReference::new("the docs")
            .presentation(reference(DOCS))
            .show(ui)
            .opened;
        plan.or(docs)
    });
    let plan = follow(&mut harness, "the plan");
    assert_eq!(plan.clicked, [PLAN], "the host link is reported");
    assert_eq!(plan.followed, [PLAN], "the policy took the host link");
    assert_eq!(
        plan.opened,
        Vec::<String>::new(),
        "nothing opened the host link"
    );
    let docs = follow(&mut harness, "the docs");
    assert_eq!(docs.clicked, [DOCS]);
    assert_eq!(docs.opened, [DOCS], "the other link opened");
}

// RC-LINK-2.2: without a policy every link opens.
#[test]
fn without_a_policy_every_link_opens() {
    let mut harness = Harness::builder()
        .with_size(egui::vec2(720.0, 200.0))
        .build_ui_state(
            |ui, seen: &mut Seen| {
                rusty_components::clear_host_links(ui.ctx());
                let clicked = Markdown::new("doc", SOURCE).show(ui).clicked_link;
                seen.record(ui, clicked);
            },
            Seen::default(),
        );
    let plan = follow(&mut harness, "the plan");
    assert_eq!(plan.followed, Vec::<String>::new());
    assert_eq!(plan.opened, [PLAN]);
}

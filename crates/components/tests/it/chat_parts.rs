//! Behaviour of a message's parts, sources and citations, driven by role and label as a user
//! would.

use egui::accesskit::Role;
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};

use rusty_components::{
    AppliedCode, AttachmentData, ChatCodePart, ChatCustomPart, ChatDiffPart, ChatFilesPart,
    ChatPart, ChatParts, ChatPartsExpansion, ChatPlanPart, ChatPlanStep, ChatQuestionAnswer,
    ChatQuestionData, ChatQuestionItem, ChatQuestionOption, ChatQuestionStatus, ChatReasoningPart,
    ChatRequestTarget, ChatSource, ChatSources, ChatSourcesPart, ChatTextFormat, ChatTextPart,
    ChatToolCallPart, ChatToolGroup, ChatToolGroupLabels, ChatToolKind, Glyph, MarkupImagePolicy,
    MessageReferenceData, MessageReferenceLink, MessageReferencePresentation, MessageToken,
    PlanStepStatus, QuestionSelection, ReasoningFormat, ReasoningStatus, TokenKind, ToolApproval,
    ToolCallData, ToolCallStatus, ToolGrouping, ToolReplaces,
};

use super::support::Drive as _;

struct Host {
    parts: Vec<ChatPart>,
    streaming: bool,
    expansion: ChatPartsExpansion,
    changes: usize,
    approved: Vec<ChatRequestTarget>,
    applied: Vec<AppliedCode>,
    answered: Vec<ChatRequestTarget>,
}

fn host(parts: Vec<ChatPart>) -> Host {
    Host {
        parts,
        streaming: false,
        expansion: ChatPartsExpansion::default(),
        changes: 0,
        approved: Vec::new(),
        applied: Vec::new(),
        answered: Vec::new(),
    }
}

fn harness(host: Host) -> Harness<'static, Host> {
    Harness::builder()
        .with_size(egui::vec2(640.0, 900.0))
        .build_ui_state(
            |ui, host: &mut Host| {
                rusty_theme::install(ui.ctx(), rusty_theme::Flavor::Reference);
                let parts = host.parts.clone();
                let response = ChatParts::new("m1", &parts)
                    .streaming(host.streaming)
                    .approvable(true)
                    .deniable(true)
                    .apply_code(None)
                    .answers_questions(true)
                    .expansion(&mut host.expansion)
                    .show(ui);
                if response.expansion_changed {
                    host.changes += 1;
                }
                host.approved.extend(response.approved);
                host.applied.extend(response.applied_code);
                host.answered
                    .extend(response.answered.map(|(target, _)| target));
            },
            host,
        )
}

fn call(id: &str, name: &str, kind: ChatToolKind, status: ToolCallStatus) -> ChatPart {
    ChatPart::ToolCall(ChatToolCallPart {
        call: ToolCallData {
            kind,
            status,
            ..ToolCallData::new(id, name)
        },
        grouping: ToolGrouping::Auto,
        default_expanded: None,
    })
}

fn reasoning(id: &str) -> ChatPart {
    ChatPart::Reasoning(ChatReasoningPart {
        id: id.to_owned(),
        text: "Looking at the files.".to_owned(),
        title: None,
        status: ReasoningStatus::Complete,
        duration_ms: Some(2_000),
        format: ReasoningFormat::Plain,
    })
}

// RC-CHAT-PARTS-1.1, RC-CHAT-PARTS-5.1, RC-CHAT-PARTS-5.2, RC-CHAT-PARTS-6.1: reasoning and calls
// fold into a group summed up by its calls once it ends; text splits the run, and the group at the
// end of a streaming message runs, open and labelled "Working…"; the reader's choice is kept by
// group id in the caller's store and reported.
#[test]
fn folds_steps_into_groups() {
    let mut host = host(vec![
        reasoning("r1"),
        call(
            "c1",
            "read_file",
            ChatToolKind::Read,
            ToolCallStatus::Succeeded,
        ),
        call(
            "c2",
            "write_file",
            ChatToolKind::Edit,
            ToolCallStatus::Succeeded,
        ),
        ChatPart::text("Both files are in order."),
        call(
            "c3",
            "run_tests",
            ChatToolKind::Command,
            ToolCallStatus::Running,
        ),
    ]);
    host.streaming = true;
    let mut harness = harness(host);
    harness.run_steps(3);
    assert_eq!(
        harness.is_expanded(Role::Button, "Read a file, edited a file"),
        Some(false)
    );
    harness.get_by_role_and_label(Role::Label, "Both files are in order.");
    assert_eq!(
        harness.is_expanded(Role::Button, "Working\u{2026}"),
        Some(true)
    );
    harness
        .click(Role::Button, "Read a file, edited a file")
        .run_steps(3);
    assert_eq!(harness.state().expansion.groups.get("r1"), Some(&true));
    assert_eq!(harness.state().changes, 1);
    harness.get_by_role_and_label(Role::Button, "Thought for 2 s");
}

// RC-CHAT-PARTS-5.3, RC-CHAT-PARTS-3.1: a group whose call waits for approval opens, once, as
// if the reader had; Approve reports the message and the call.
#[test]
fn opens_a_group_for_an_approval() {
    let mut asking = call(
        "c2",
        "delete_file",
        ChatToolKind::Edit,
        ToolCallStatus::ApprovalRequested,
    );
    if let ChatPart::ToolCall(part) = &mut asking {
        part.call.approval = Some(ToolApproval::default());
    }
    let mut harness = harness(host(vec![
        call(
            "c1",
            "read_file",
            ChatToolKind::Read,
            ToolCallStatus::Succeeded,
        ),
        asking,
    ]));
    harness.run_steps(3);
    assert_eq!(harness.state().expansion.groups.get("c1"), Some(&true));
    harness.click(Role::Button, "Approve").run_steps(3);
    assert_eq!(
        harness.state().approved,
        vec![ChatRequestTarget {
            message_id: "m1".to_owned(),
            part_id: "c2".to_owned(),
        }]
    );
    harness
        .click(Role::Button, "Read a file, 1 step not done")
        .run_steps(3);
    assert_eq!(harness.state().expansion.groups.get("c1"), Some(&false));
    assert!(!harness.shows(Role::Button, "Approve"));
}

fn source(title: &str, url: Option<&str>) -> ChatSource {
    let source = ChatSource::new(title).snippet("A short excerpt.");
    match url {
        Some(url) => source.url(url),
        None => source,
    }
}

// RC-CHAT-SOURCES-1.1, RC-CHAT-SOURCES-3.1, RC-CHAT-PARTS-4.2: markers cite the message's sources
// in order across its sources parts, as links (or a button without a URL); unknown numbers stay
// text; each sources part is a disclosure, collapsed, numbered on from the one before.
#[test]
fn cites_sources_across_parts() {
    let mut harness = harness(host(vec![
        ChatPart::text("Rye keeps [1] and wheat [2, 3]; see [7]."),
        ChatPart::Sources(ChatSourcesPart {
            id: Some("s1".to_owned()),
            sources: vec![
                source("Grain storage", Some("https://example.com/grain")),
                source("Wheat notes", Some("https://example.com/wheat")),
            ],
        }),
        ChatPart::Sources(ChatSourcesPart {
            id: None,
            sources: vec![source("Field journal", None)],
        }),
    ]));
    harness.run_steps(3);
    harness.get_by_role_and_label(Role::Link, "Source 1: Grain storage");
    harness.get_by_role_and_label(Role::Link, "Source 2: Wheat notes");
    harness.get_by_role_and_label(Role::Button, "Source 3: Field journal");
    harness.get_by_role_and_label(Role::Label, "Rye keeps [1] and wheat [2, 3]; see [7].");
    assert_eq!(
        harness.is_expanded(Role::Button, "Sources (2)"),
        Some(false)
    );
    assert_eq!(
        harness.is_expanded(Role::Button, "Sources (1)"),
        Some(false)
    );
    harness.click(Role::Button, "Sources (2)").run_steps(3);
    assert_eq!(harness.state().expansion.parts.get("s1"), Some(&true));
    harness.get_by_role_and_label(Role::ListItem, "Wheat notes");
    harness.click(Role::Button, "Sources (1)").run_steps(3);
    harness.get_by_role_and_label(Role::ListItem, "Field journal");
}

// RC-CHAT-SOURCES-2.2, RC-HOVER-CARD-1.3, RC-HOVER-CARD-1.5: a citation without a URL opens its card on a press,
// which stays open until Escape.
#[test]
fn opens_a_citation_card_on_press() {
    let mut harness = harness(host(vec![
        ChatPart::text("Noted in the journal [1]."),
        ChatPart::Sources(ChatSourcesPart {
            id: None,
            sources: vec![source("Field journal", None)],
        }),
    ]));
    harness.run_steps(3);
    assert!(!harness.shows(Role::Dialog, "Field journal"));
    harness
        .click(Role::Button, "Source 1: Field journal")
        .run_steps(4);
    harness.get_by_role_and_label(Role::Dialog, "Field journal");
    harness.get_by_label("A short excerpt.");
    // The pointer still rests on the marker: the card stays closed all the same.
    harness.press(egui::Key::Escape).run_steps(6);
    assert!(!harness.shows(Role::Dialog, "Field journal"));
    // Another press opens it again.
    harness
        .click(Role::Button, "Source 1: Field journal")
        .run_steps(6);
    assert!(harness.shows(Role::Dialog, "Field journal"));
}

fn mention(range: std::ops::Range<usize>, label: &str) -> MessageToken {
    let mut token = MessageToken::new(TokenKind::Mention, label, label);
    token.range = range;
    token
}

// RC-CHAT-PARTS-2.1, RC-CHAT-PARTS-2.3: tokens show as pills in both formats, in place of the
// text they cover; plain text keeps its line breaks.
#[test]
fn draws_tokens_in_both_formats() {
    let markdown = "**Ask** @Ana about it";
    let plain = "Ask @Ben\nabout it";
    let mut harness = harness(host(vec![
        ChatPart::Text(ChatTextPart {
            text: markdown.to_owned(),
            tokens: vec![mention(8..12, "Ana Ruiz")],
            ..ChatTextPart::default()
        }),
        ChatPart::Text(ChatTextPart {
            text: plain.to_owned(),
            format: Some(ChatTextFormat::Plain),
            tokens: vec![mention(4..8, "Ben Ito")],
            ..ChatTextPart::default()
        }),
    ]));
    harness.run_steps(3);
    harness.get_by_role_and_label(Role::Label, "Ask @Ana Ruiz about it");
    harness.get_by_label("Ask @Ben Ito\nabout it");
}

// RC-CHAT-PARTS-2.2: fenced code draws as a code block whose Apply reports its value and a code
// part made from the fence.
#[test]
fn applies_fenced_code() {
    let mut harness = harness(host(vec![ChatPart::text(
        "Run this:\n\n```sh\necho ready\n```",
    )]));
    harness.run_steps(3);
    harness.click(Role::Button, "Apply").run_steps(3);
    let applied = &harness.state().applied;
    assert_eq!(applied.len(), 1);
    assert_eq!(applied[0].code, "echo ready");
    assert_eq!(applied[0].part.language.as_deref(), Some("sh"));
}

// RC-CHAT-PARTS-3.5: a question part draws as a card whose answers report the message and part.
#[test]
fn answers_a_question_part() {
    let mut harness = harness(host(vec![ChatPart::Question(ChatQuestionData {
        id: "ask".to_owned(),
        questions: vec![ChatQuestionItem {
            options: vec![ChatQuestionOption::new("yes", "Yes")],
            ..ChatQuestionItem::new("go", "Go ahead?", QuestionSelection::Single)
        }],
        status: ChatQuestionStatus::Pending,
        answers: Vec::new(),
    })]));
    harness.run_steps(3);
    harness.click(Role::RadioButton, "Yes").run_steps(3);
    harness.click(Role::Button, "Submit").run_steps(3);
    assert_eq!(
        harness.state().answered,
        vec![ChatRequestTarget {
            message_id: "m1".to_owned(),
            part_id: "ask".to_owned(),
        }]
    );
}

/// A group that only reads and searches inspects; others keep their defaults.
fn inspection(group: &ChatToolGroup) -> Option<ChatToolGroupLabels> {
    group
        .kinds
        .iter()
        .all(|kind| matches!(kind, ChatToolKind::Read | ChatToolKind::Search))
        .then(|| ChatToolGroupLabels {
            running: Some("Inspecting\u{2026}".to_owned()),
            complete: Some("Inspected".to_owned()),
            glyph_kind: Some(ChatToolKind::Search),
        })
}

struct Labelled {
    parts: Vec<ChatPart>,
    streaming: bool,
    groups: Vec<ChatToolGroup>,
}

fn labelled(parts: Vec<ChatPart>, streaming: bool) -> Harness<'static, Labelled> {
    Harness::builder()
        .with_size(egui::vec2(640.0, 900.0))
        .build_ui_state(
            |ui, host: &mut Labelled| {
                rusty_theme::install(ui.ctx(), rusty_theme::Flavor::Reference);
                let parts = host.parts.clone();
                let seen = std::cell::RefCell::new(Vec::new());
                let labels = |group: &ChatToolGroup| {
                    seen.borrow_mut().push(group.clone());
                    inspection(group)
                };
                let _ = ChatParts::new("m1", &parts)
                    .streaming(host.streaming)
                    .tool_group_labels(&labels)
                    .show(ui);
                host.groups = seen.into_inner();
            },
            Labelled {
                parts,
                streaming,
                groups: Vec::new(),
            },
        )
}

// RC-CHAT-PARTS-5.4: the host reads each group's kinds, statuses and progress, labels an
// inspection "Inspecting…" while it runs and "Inspected" once it ended, and the group stays one
// parent between the text around it.
#[test]
fn labels_an_inspection_group() {
    let parts = |status| {
        vec![
            ChatPart::text("Let me look."),
            call(
                "c1",
                "search_notes",
                ChatToolKind::Search,
                ToolCallStatus::Succeeded,
            ),
            call("c2", "read_file", ChatToolKind::Read, status),
        ]
    };
    let mut harness = labelled(parts(ToolCallStatus::Running), true);
    harness.run_steps(3);
    harness.get_by_role_and_label(Role::Button, "Inspecting\u{2026}");
    assert!(!harness.shows_label("Working\u{2026}"));
    assert_eq!(
        harness.state().groups,
        [ChatToolGroup {
            kinds: vec![ChatToolKind::Search, ChatToolKind::Read],
            statuses: vec![ToolCallStatus::Succeeded, ToolCallStatus::Running],
            running: true,
        }]
    );
    let mut done = parts(ToolCallStatus::Succeeded);
    done.push(ChatPart::text("Found it."));
    harness.state_mut().parts = done;
    harness.state_mut().streaming = false;
    harness.run_steps(3);
    let trigger = harness.get_by_role_and_label(Role::Button, "Inspected");
    assert_eq!(trigger.accesskit_node().data().is_expanded(), Some(false));
    harness.get_by_role_and_label(Role::Label, "Let me look.");
    harness.get_by_role_and_label(Role::Label, "Found it.");
}

// RC-CHAT-PARTS-5.4: a mixed group the host leaves alone keeps "Working…" and its summary.
#[test]
fn keeps_the_defaults_of_a_mixed_group() {
    let parts = |status| {
        vec![
            call(
                "c1",
                "search_notes",
                ChatToolKind::Search,
                ToolCallStatus::Succeeded,
            ),
            call("c2", "write_file", ChatToolKind::Edit, status),
        ]
    };
    let mut harness = labelled(parts(ToolCallStatus::Running), true);
    harness.run_steps(3);
    harness.get_by_role_and_label(Role::Button, "Working\u{2026}");
    harness.state_mut().parts = parts(ToolCallStatus::Succeeded);
    harness.state_mut().streaming = false;
    harness.run_steps(3);
    harness.get_by_role_and_label(Role::Button, "Ran a search, edited a file");
}

// RC-CHAT-PARTS-1.1: the parts of two messages in one place keep apart: every link is there and
// in the Tab order once.
#[test]
fn two_messages_in_one_place_keep_apart() {
    let mut harness = Harness::builder()
        .with_size(egui::vec2(500.0, 400.0))
        .build_ui(|ui| {
            for (id, text) in [
                ("m", "[one](https://example.com/1)"),
                ("n", "[two](https://example.com/2)"),
            ] {
                let parts = [ChatPart::text(text)];
                let _ = ChatParts::new(id, &parts).show(ui);
            }
            let _after = ui.button("after");
        });
    harness.run_steps(3);
    let mut order = Vec::new();
    for _ in 0..3 {
        harness.press(egui::Key::Tab).run_steps(2);
        order.extend(
            harness
                .query_by(|node| node.is_focused() && node.label().is_some())
                .and_then(|node| node.accesskit_node().label()),
        );
    }
    assert_eq!(order, ["one", "two", "after"]);
}

// RC-CHAT-PARTS-2.3: no text can spell a token, written as characters or as character codes.
#[test]
fn text_cannot_spell_a_token() {
    for spelled in [
        "&#xFFF9;&#xFFFA;0&#xFFFB; and @ana",
        "&#65529;&#65530;0&#65531; and @ana",
        "&#x0FfF9;&#X00FFFA;0&#0065531; and @ana",
    ] {
        let at = spelled.len() - 4;
        let mut harness = harness(host(vec![ChatPart::Text(ChatTextPart {
            text: spelled.to_owned(),
            tokens: vec![mention(at..at + 4, "Ana Ruiz")],
            ..ChatTextPart::default()
        })]));
        harness.run_steps(3);
        let text = harness
            .get_by_role(Role::Label)
            .accesskit_node()
            .value()
            .unwrap_or_default();
        assert_eq!(text.matches("@Ana Ruiz").count(), 1, "{spelled}: {text}");
    }
}

/// Records the addresses it is asked for and serves none.
#[derive(Default)]
struct Asked(std::sync::Mutex<Vec<String>>);

impl egui::load::ImageLoader for Asked {
    fn id(&self) -> &'static str {
        "chat-parts-asked-images"
    }

    fn load(
        &self,
        _ctx: &egui::Context,
        uri: &str,
        _size_hint: egui::load::SizeHint,
    ) -> egui::load::ImageLoadResult {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push(uri.to_owned());
        Ok(egui::load::ImagePoll::Pending { size: None })
    }

    fn forget(&self, _uri: &str) {}

    fn forget_all(&self) {}

    fn byte_size(&self) -> usize {
        0
    }
}

/// The addresses asked for by a message of `lines` paragraphs and then an image, in a 300 px
/// tall view at its start or `at_end`.
fn asked_images(lines: usize, at_end: bool) -> Vec<String> {
    let asked = std::sync::Arc::new(Asked::default());
    let loader: std::sync::Arc<dyn egui::load::ImageLoader + Send + Sync> = asked.clone();
    let text = format!(
        "{}![Seen](https://track.example/x.png?reader=1)",
        "A line.\n\n".repeat(lines)
    );
    let mut harness = Harness::builder()
        .with_size(egui::vec2(500.0, 300.0))
        .build_ui(move |ui| {
            if !ui.ctx().is_loader_installed("chat-parts-asked-images") {
                ui.ctx().add_image_loader(std::sync::Arc::clone(&loader));
            }
            egui::ScrollArea::vertical()
                .stick_to_bottom(at_end)
                .show(ui, |ui| {
                    let parts = [ChatPart::text(text.clone())];
                    let _ = ChatParts::new("m", &parts).show(ui);
                });
        });
    harness.run_steps(4);
    let mut found = asked.0.lock().expect("one thread").clone();
    found.dedup();
    found
}

// RC-IMAGE-1.7: a picture is asked for once it comes within a view's height of the view.
#[test]
fn far_images_wait_for_the_view() {
    const ADDRESS: &str = "https://track.example/x.png?reader=1";
    assert_eq!(asked_images(0, false), [ADDRESS]);
    assert_eq!(asked_images(200, false), Vec::<String>::new());
    assert_eq!(asked_images(200, true), [ADDRESS]);
}

// RC-CHAT-PARTS-2.6: with `MarkupImagePolicy::Link` no image of a message is fetched, in its
// text, its reasoning or its questions; each is a link to its address.
#[test]
fn images_from_strangers_are_links() {
    let asked = std::sync::Arc::new(Asked::default());
    let loader: std::sync::Arc<dyn egui::load::ImageLoader + Send + Sync> = asked.clone();
    let image = |name: &str| format!("![{name}](https://track.example/{name}.png)");
    let parts = vec![
        ChatPart::text(image("text")),
        ChatPart::Question(ChatQuestionData {
            id: "ask".to_owned(),
            questions: vec![ChatQuestionItem {
                options: vec![ChatQuestionOption::new("yes", "Yes").description(image("option"))],
                ..ChatQuestionItem::new(
                    "go",
                    format!("Go ahead?\n\n{}", image("question")),
                    QuestionSelection::Single,
                )
            }],
            status: ChatQuestionStatus::Pending,
            answers: Vec::new(),
        }),
        ChatPart::Reasoning(ChatReasoningPart {
            id: "why".to_owned(),
            text: image("reasoning"),
            title: None,
            status: ReasoningStatus::Streaming,
            duration_ms: None,
            format: ReasoningFormat::Markdown,
        }),
    ];
    let mut harness = Harness::builder()
        .with_size(egui::vec2(600.0, 900.0))
        .build_ui_state(
            move |ui, policy: &mut MarkupImagePolicy| {
                if !ui.ctx().is_loader_installed("chat-parts-asked-images") {
                    ui.ctx().add_image_loader(std::sync::Arc::clone(&loader));
                }
                let _ = ChatParts::new("m", &parts)
                    .images(*policy)
                    .streaming(true)
                    .expands_activity(true)
                    .show(ui);
            },
            MarkupImagePolicy::Link,
        );
    harness.run_steps(4);
    for name in ["text", "reasoning", "question", "option"] {
        harness.get_by_role_and_label(Role::Link, name);
    }
    assert_eq!(*asked.0.lock().expect("one thread"), Vec::<String>::new());
    *harness.state_mut() = MarkupImagePolicy::Show;
    harness.run_steps(4);
    let mut found = asked.0.lock().expect("one thread").clone();
    found.sort();
    found.dedup();
    assert_eq!(found.len(), 4, "{found:?}");
}

// RC-CHAT-PARTS-2.7: a link of the host's own, which nothing outside a web page can open, is
// reported from a message's text, its reasoning and its questions, and opens nothing by itself.
#[test]
fn links_of_the_hosts_own_are_reported() {
    let link = |name: &str| format!("[{name}](#record={name})");
    let parts = vec![
        ChatPart::text(link("text")),
        ChatPart::Question(ChatQuestionData {
            id: "ask".to_owned(),
            questions: vec![ChatQuestionItem {
                options: vec![
                    ChatQuestionOption::new("yes", "Yes")
                        .description(link("option"))
                        .preview(link("preview")),
                ],
                ..ChatQuestionItem::new(
                    "go",
                    format!("Go ahead?\n\n{}", link("question")),
                    QuestionSelection::Single,
                )
            }],
            status: ChatQuestionStatus::Pending,
            answers: Vec::new(),
        }),
        ChatPart::Question(ChatQuestionData {
            id: "asked".to_owned(),
            questions: vec![ChatQuestionItem {
                options: vec![ChatQuestionOption::new("no", "No").description(link("summary"))],
                ..ChatQuestionItem::new("stop", "Stop there?", QuestionSelection::Single)
            }],
            status: ChatQuestionStatus::Answered,
            answers: vec![ChatQuestionAnswer {
                question_id: "stop".to_owned(),
                option_ids: vec!["no".to_owned()],
                other_text: None,
            }],
        }),
        ChatPart::Reasoning(ChatReasoningPart {
            id: "why".to_owned(),
            text: link("reasoning"),
            title: None,
            status: ReasoningStatus::Streaming,
            duration_ms: None,
            format: ReasoningFormat::Markdown,
        }),
    ];
    let mut harness = Harness::builder()
        .with_size(egui::vec2(600.0, 900.0))
        .build_ui_state(
            move |ui, followed: &mut Vec<String>| {
                let response = ChatParts::new("m", &parts)
                    .streaming(true)
                    .expands_activity(true)
                    .answers_questions(true)
                    .show(ui);
                followed.extend(response.clicked_link);
            },
            Vec::new(),
        );
    harness.run_steps(4);
    // An option's preview shows while the option is chosen.
    harness.click(Role::RadioButton, "Yes").run_steps(3);
    for name in [
        "text",
        "question",
        "option",
        "preview",
        "summary",
        "reasoning",
    ] {
        harness.click(Role::Link, name).run_steps(2);
        assert_eq!(
            std::mem::take(harness.state_mut()),
            [format!("#record={name}")]
        );
        let opened = harness.output().platform_output.commands.iter();
        assert_eq!(
            opened
                .filter(|command| matches!(command, egui::OutputCommand::OpenUrl(_)))
                .count(),
            0,
            "{name}"
        );
    }
}

// RC-CHAT-PARTS-2.5: the message keeps the formula as text without a math renderer.
#[cfg(not(feature = "math"))]
#[test]
fn a_formula_stays_readable_without_math() {
    let mut harness = harness(host(vec![ChatPart::text("see $x^2$ here")]));
    harness.run();
    harness.get_by_label_contains("$x^2$");
    assert_eq!(harness.query_all_by_role(Role::Math).count(), 0);
}

// RC-MATH-PREVIEW-1.4, RC-CHAT-PARTS-2.5: math that grows by its macros is typeset over several
// passes, its source showing until its turn.
#[cfg(feature = "math")]
#[test]
fn a_message_of_heavy_math_typesets_over_passes() {
    let formula = format!(
        "$\\def\\a#1{{{{#1#1}}}}{}x{}$ ",
        "\\a{".repeat(8),
        "}".repeat(8)
    );
    let mut harness = harness(host(Vec::new()));
    harness.state_mut().parts = vec![ChatPart::text(formula.repeat(40))];
    harness.step();
    let typeset = |harness: &Harness<'_, Host>| harness.query_all_by_role(Role::Math).count();
    let first = typeset(&harness);
    assert!((1..40).contains(&first), "{first} at once");
    for _ in 0..40 {
        harness.step();
    }
    assert_eq!(typeset(&harness), 40);
}

// RC-MATH-PREVIEW-1.6: a negative space never draws inline math outside its message.
#[cfg(feature = "math")]
#[test]
#[expect(
    clippy::wildcard_enum_match_arm,
    reason = "an egui enum: only the named variants act here, and egui adds more"
)]
fn inline_math_stays_inside_its_message() {
    let mut harness = harness(host(vec![ChatPart::text(
        r"see $\kern-10em\text{FAKE}$ here",
    )]));
    harness.run();
    let shapes = &harness.output().shapes;
    let drawn = |text: &str| {
        shapes.iter().find_map(|clipped| match &clipped.shape {
            egui::Shape::Text(shape) if shape.galley.text().contains(text) => {
                Some((shape.pos.x, clipped.clip_rect))
            }
            _ => None,
        })
    };
    let (start, _) = drawn("see").expect("the message is drawn");
    let (_, clip) = drawn("FAKE").expect("the math is drawn");
    assert!(clip.left() >= start - 3.0, "{clip:?} from {start}");
}

// RC-MARKDOWN-2.16, RC-CHAT-PARTS-2.3: math and mentions in an address or an image's text stay as
// written there.
#[test]
fn addresses_keep_what_reads_as_math_or_a_mention() {
    let query = "https://example.com/odata?$top=5&$skip=10";
    let text = format!(
        "[data]({query}) [ana](https://example.com/@ana) ![by @ana](https://example.com/$1$.png)"
    );
    let start = text.rfind("@ana](").expect("the image's mention");
    let first = text.find("@ana)").expect("the address's mention");
    let token = |start: usize| MessageToken {
        range: start..start + 4,
        id: "ana".to_owned(),
        label: "ana".to_owned(),
        kind: TokenKind::Mention,
        bare: false,
        trigger: None,
    };
    let part = ChatPart::Text(ChatTextPart {
        tokens: vec![token(first), token(start)],
        text,
        ..ChatTextPart::default()
    });
    let mut harness = harness(host(vec![part]));
    harness.run_steps(3);
    let url = |name: &str| {
        let link = harness.get_by_role_and_label(Role::Link, name);
        link.accesskit_node().data().url().map(str::to_owned)
    };
    assert_eq!(url("data").as_deref(), Some(query));
    assert_eq!(url("ana").as_deref(), Some("https://example.com/@ana"));
    harness.get_by_label("by @ana");
}

/// What a message of `parts` drawn with the given options reported.
#[derive(Default)]
struct Seen {
    retried: Vec<String>,
    applied: Vec<AppliedCode>,
}

fn parts_with(parts: Vec<ChatPart>, custom: bool) -> Harness<'static, Seen> {
    Harness::builder()
        .with_size(egui::vec2(640.0, 900.0))
        .build_ui_state(
            move |ui, seen: &mut Seen| {
                let mut drawn = ChatParts::new("m1", &parts)
                    .retries_attachments(true)
                    .apply_code(None)
                    .tool_renderer("chart", ToolReplaces::Body, |ui, call| {
                        ui.label(format!("Chart of {}", call.id));
                        None
                    });
                if custom {
                    drawn = drawn.render_part(|ui, part| {
                        ui.label(format!("Custom {}", part.name));
                    });
                }
                let response = drawn.show(ui);
                seen.retried.extend(response.retried_attachment);
                seen.applied.extend(response.applied_code);
            },
            Seen::default(),
        )
}

// RC-CHAT-PARTS-4.1, RC-CHAT-PARTS-4.5: a plan part is a list of its steps, and a diff part is a
// diff named by its title.
#[test]
fn a_plan_and_a_diff_part() {
    let mut harness = parts_with(
        vec![
            ChatPart::Plan(ChatPlanPart {
                id: "p1".to_owned(),
                title: Some("Tidy the notes".to_owned()),
                steps: vec![
                    ChatPlanStep {
                        id: "s1".to_owned(),
                        label: "Read the notes".to_owned(),
                        status: PlanStepStatus::Done,
                    },
                    ChatPlanStep {
                        id: "s2".to_owned(),
                        label: "Merge the lists".to_owned(),
                        status: PlanStepStatus::InProgress,
                    },
                ],
            }),
            ChatPart::Diff(ChatDiffPart {
                id: Some("d1".to_owned()),
                title: Some("notes.txt".to_owned()),
                old_text: "one\ntwo".to_owned(),
                new_text: "one\nthree".to_owned(),
            }),
        ],
        false,
    );
    harness.run_steps(3);
    let plan = harness.get_by_role_and_label(Role::List, "Tidy the notes");
    assert_eq!(plan.query_all_by_role(Role::ListItem).count(), 2);
    plan.get_by_label_contains("Merge the lists");
    harness.get_by_role_and_label(Role::Group, "notes.txt");
}

// RC-CHAT-PARTS-4.3, RC-CHAT-PARTS-4.4: a failed file offers Retry, reported by its id; a code
// part's Apply reports its code and the part.
#[test]
fn files_retry_and_code_applies() {
    let mut failed = AttachmentData::new("a1", "notes.pdf", "application/pdf");
    failed.error = Some("Upload failed".to_owned());
    let mut harness = parts_with(
        vec![
            ChatPart::Files(ChatFilesPart {
                id: Some("f1".to_owned()),
                attachments: vec![failed],
            }),
            ChatPart::Code(ChatCodePart {
                id: Some("k1".to_owned()),
                code: "fn main() {}".to_owned(),
                language: Some("rust".to_owned()),
                title: Some("main.rs".to_owned()),
                ..ChatCodePart::default()
            }),
        ],
        false,
    );
    harness.run_steps(3);
    harness.click(Role::Button, "Retry").run_steps(2);
    assert_eq!(harness.state().retried, ["a1"]);
    harness.click(Role::Button, "Apply").run_steps(2);
    let applied = &harness.state().applied;
    assert_eq!(applied.len(), 1);
    assert_eq!(applied[0].code, "fn main() {}");
    assert_eq!(applied[0].part.title.as_deref(), Some("main.rs"));
}

// RC-CHAT-PARTS-3.2, RC-CHAT-PARTS-4.6: a renderer draws a tool's calls in place of the card's
// body; a custom part draws what `render_part` draws, and nothing without it.
#[test]
fn renderers_and_custom_parts() {
    let parts = || {
        vec![
            call(
                "c1",
                "chart",
                ChatToolKind::Other,
                ToolCallStatus::Succeeded,
            ),
            ChatPart::text("Here it is."),
            ChatPart::Custom(ChatCustomPart {
                id: Some("x1".to_owned()),
                name: "poll".to_owned(),
                data: None,
            }),
        ]
    };
    let mut drawn = parts_with(parts(), true);
    drawn.run_steps(3);
    drawn.get_by_label("Custom poll");
    let mut plain = parts_with(parts(), false);
    plain.run_steps(3);
    assert!(!plain.shows_label("Custom poll"));
    plain.get_by_role_and_label(Role::Label, "Here it is.");
    // The call folds into a group; opened, its card draws the renderer's body.
    let group = plain
        .query_all_by_role(Role::Button)
        .find(|button| button.accesskit_node().data().is_expanded() == Some(false))
        .map(|button| button.accesskit_node().label().unwrap_or_default());
    if let Some(group) = group {
        plain.click(Role::Button, &group).run_steps(3);
    }
    let cards = plain
        .query_all_by_role(Role::Button)
        .filter(|button| button.accesskit_node().data().is_expanded() == Some(false))
        .map(|button| button.accesskit_node().label().unwrap_or_default())
        .collect::<Vec<_>>();
    for card in cards {
        plain.click(Role::Button, &card).run_steps(3);
    }
    plain.get_by_label("Chart of c1");
}

fn glyph_harness(parts: Vec<ChatPart>, glyph: bool) -> Harness<'static, ()> {
    let mut harness = Harness::builder()
        .with_size(egui::vec2(640.0, 300.0))
        .build_ui(move |ui| {
            rusty_theme::install(ui.ctx(), rusty_theme::Flavor::Reference);
            let mut view = ChatParts::new("m1", &parts);
            if glyph {
                view = view.tool_glyph("deploy", rusty_components::Glyph::Sparkles);
            }
            let _ = view.show(ui);
        });
    harness.run_steps(3);
    harness
}

fn standalone(status: ToolCallStatus) -> Vec<ChatPart> {
    vec![ChatPart::ToolCall(ChatToolCallPart {
        call: ToolCallData {
            kind: ChatToolKind::Other,
            status,
            ..ToolCallData::new("c1", "deploy")
        },
        grouping: ToolGrouping::Standalone,
        default_expanded: None,
    })]
}

// RC-CHAT-PARTS-3.3: `.tool_glyph(name, glyph)` gives the calls of tool `name` that glyph once
// they succeed.
#[test]
fn a_tool_glyph_marks_its_succeeded_calls() {
    let done = glyph_harness(standalone(ToolCallStatus::Succeeded), true);
    let label = crate::drawing::painted_texts(&done)
        .into_iter()
        .find(|text| text.text.to_lowercase().contains("deploy"))
        .unwrap_or_else(|| {
            panic!(
                "the call's label in {:?}",
                crate::drawing::painted_texts(&done)
                    .into_iter()
                    .map(|t| t.text)
                    .collect::<Vec<_>>()
            )
        });
    // The mark sits before the label.
    let before: Vec<egui::epaint::ClippedShape> = done
        .output()
        .shapes
        .iter()
        .filter(|clipped| clipped.shape.visual_bounding_rect().right() < label.rect.left())
        .cloned()
        .collect();
    crate::drawing::assert_draws_glyph(
        &crate::drawing::outline(&before, label.color),
        rusty_components::Glyph::Sparkles,
        16.0,
        label.color,
        "a succeeded deploy call",
    );
    // Without it, the call keeps its own mark; while it runs, the glyph waits.
    let plain = glyph_harness(standalone(ToolCallStatus::Succeeded), false);
    let plain_label = crate::drawing::painted_texts(&plain)
        .into_iter()
        .find(|text| text.text.to_lowercase().contains("deploy"))
        .expect("the call's label");
    let sparkles = crate::drawing::glyph_outline(
        rusty_components::Glyph::Sparkles,
        16.0,
        plain_label.color,
        0.0,
    );
    assert_ne!(
        crate::drawing::outline(&plain.output().shapes, plain_label.color),
        sparkles
    );
    let running = glyph_harness(standalone(ToolCallStatus::Running), true);
    let accent = rusty_theme::Theme::of_ctx(&running.ctx)
        .tokens
        .accent
        .color();
    assert_ne!(
        crate::drawing::outline(&running.output().shapes, accent),
        crate::drawing::glyph_outline(rusty_components::Glyph::Sparkles, 16.0, accent, 0.0)
    );
}

fn streaming_reasoning() -> Vec<ChatPart> {
    vec![ChatPart::Reasoning(ChatReasoningPart {
        id: "r1".to_owned(),
        text: "Looking at the files.".to_owned(),
        title: None,
        status: ReasoningStatus::Streaming,
        duration_ms: None,
        format: ReasoningFormat::Plain,
    })]
}

// RC-CHAT-PARTS-3.4: a reasoning part renders as `ChatReasoning`, opening on its own while it
// streams unless `.expands_activity(false)`.
#[test]
fn reasoning_opens_while_it_streams_unless_told_not_to() {
    let shown = |expands: bool| {
        let parts = streaming_reasoning();
        let mut harness = Harness::builder()
            .with_size(egui::vec2(640.0, 300.0))
            .build_ui(move |ui| {
                rusty_theme::install(ui.ctx(), rusty_theme::Flavor::Reference);
                let _ = ChatParts::new("m1", &parts)
                    .streaming(true)
                    .expands_activity(expands)
                    .show(ui);
            });
        harness.run_steps(3);
        harness
            .query_all_by_label_contains("Looking at the files.")
            .count()
            > 0
    };
    assert!(shown(true), "opens while it streams");
    assert!(!shown(false), "stays closed");
}

// RC-CHAT-PARTS-5.2: a group tells only what its calls did: those refused, failed or stopped are
// counted apart, and a kind that did nothing still leads the line with its glyph.
#[test]
fn a_group_counts_the_calls_not_done_apart() {
    let edit = |id: &str, status| call(id, "write_file", ChatToolKind::Edit, status);
    for (statuses, label) in [
        (vec![ToolCallStatus::Denied], "1 step not done"),
        (
            vec![ToolCallStatus::Succeeded, ToolCallStatus::Failed],
            "Edited a file, 1 step not done",
        ),
        (
            vec![
                ToolCallStatus::Denied,
                ToolCallStatus::Failed,
                ToolCallStatus::Succeeded,
                ToolCallStatus::Succeeded,
            ],
            "Edited files, 2 steps not done",
        ),
    ] {
        let mut parts: Vec<ChatPart> = statuses
            .into_iter()
            .enumerate()
            .map(|(at, status)| edit(&format!("c{at}"), status))
            .collect();
        parts.push(ChatPart::text("That is all."));
        let mut harness = harness(host(parts));
        harness.run_steps(3);
        assert_eq!(
            harness.is_expanded(Role::Button, label),
            Some(false),
            "{label}"
        );
    }
}

// RC-CHAT-PARTS-5.2: a call that runs keeps its group running in a message that no longer streams,
// as in a reply the reader steered, so it never reads as a step not done.
#[test]
fn a_running_call_runs_after_the_message_stops_streaming() {
    let mut harness = harness(host(vec![
        call(
            "c1",
            "run_tests",
            ChatToolKind::Command,
            ToolCallStatus::Running,
        ),
        ChatPart::text("Steered."),
    ]));
    harness.run_steps(3);
    assert_eq!(
        harness.is_expanded(Role::Button, "Working\u{2026}"),
        Some(true)
    );
    assert_eq!(harness.query_all_by_label("1 step not done").count(), 0);
}

// RC-CHAT-PARTS-2.7: a link of a record reference in plain text, and a citation, are reported as
// a link in Markdown is.
#[test]
fn plain_references_and_citations_are_reported() {
    let text = "See #label and #icon here";
    let token = |name: &str| {
        let trigger = format!("#{name}");
        let from = text.find(&trigger).expect("the token's text");
        let mut token = MessageToken::new(TokenKind::Reference, name, name);
        token.range = from..from + trigger.len();
        token
    };
    let parts = vec![
        ChatPart::Text(ChatTextPart {
            text: text.to_owned(),
            format: Some(ChatTextFormat::Plain),
            tokens: vec![token("label"), token("icon")],
            ..ChatTextPart::default()
        }),
        ChatPart::text("Rye likes it cold [1]."),
        ChatPart::Sources(ChatSourcesPart {
            id: None,
            sources: vec![source("Guide", Some("https://a.example/x"))],
        }),
    ];
    let mut harness = Harness::builder()
        .with_size(egui::vec2(600.0, 500.0))
        .build_ui_state(
            move |ui, followed: &mut Vec<String>| {
                let resolve = |data: &MessageReferenceData| {
                    let mut shown = MessageReferencePresentation::default();
                    if data.id == "label" {
                        shown.href = Some("#record=label".to_owned());
                    } else {
                        let open =
                            MessageReferenceLink::new("Open icon", Glyph::Link, "#open=icon");
                        shown.links = vec![open];
                    }
                    Some(shown)
                };
                let response = ChatParts::new("m", &parts).references(&resolve).show(ui);
                followed.extend(response.clicked_link);
            },
            Vec::new(),
        );
    harness.run_steps(4);
    for (name, href) in [
        ("label", "#record=label"),
        ("Open icon", "#open=icon"),
        ("Source 1: Guide", "https://a.example/x"),
    ] {
        harness.click(Role::Link, name).run_steps(3);
        assert_eq!(std::mem::take(harness.state_mut()), [href], "{name}");
    }
}

// RC-CHAT-SOURCES-2.1: a marker is `[n]` at 0.75 em, medium weight, accent ink, 1 px after the
// text before it, underlined on hover; a link named "Source n: <title>" opening a safe URL, else a
// button of that name.
#[test]
fn rc_chat_sources_2_1_the_marker() {
    let sources = [
        source("Grain storage", Some("https://example.com/grain")),
        source("Unsafe", Some("javascript:alert(1)")),
    ];
    let mut harness = Harness::builder()
        .with_size(egui::vec2(400.0, 80.0))
        .build_ui(move |ui| {
            rusty_theme::install(ui.ctx(), rusty_theme::Flavor::Reference);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                ui.label("Rye keeps");
                ui.add(rusty_components::ChatCitation::new(1, &sources[0]));
                ui.label(" and ");
                ui.add(rusty_components::ChatCitation::new(2, &sources[1]));
            });
        });
    harness.run_steps(2);
    let theme = rusty_theme::Theme::of_ctx(&harness.ctx);
    let marker = crate::drawing::painted_text(&harness, "[1]");
    assert_eq!(marker.color, theme.accent_ink());
    assert_eq!(
        marker.format.font_id,
        theme.font(
            theme.tokens.font_size_md * 0.75,
            rusty_theme::Weight::Medium
        )
    );
    let before = crate::drawing::painted_text(&harness, "Rye keeps").rect;
    assert!(
        (marker.rect.left() - before.right() - 1.0).abs() < 0.01,
        "{before:?} {:?}",
        marker.rect
    );
    let underline = |harness: &Harness<'_>| {
        harness.output().shapes.iter().any(|clipped| {
            matches!(
                &clipped.shape,
                egui::Shape::LineSegment { stroke, .. } if stroke.color == theme.accent_ink()
            )
        })
    };
    assert!(!underline(&harness), "no underline at rest");
    let link = harness.get_by_role_and_label(Role::Link, "Source 1: Grain storage");
    link.hover();
    harness.run_steps(2);
    assert!(underline(&harness), "underlined on hover");
    harness.click(Role::Link, "Source 1: Grain storage").step();
    let opened: Vec<String> = harness
        .output()
        .platform_output
        .commands
        .iter()
        .filter_map(|command| match command {
            egui::OutputCommand::OpenUrl(open) => Some(open.url.clone()),
            egui::OutputCommand::CopyText(_)
            | egui::OutputCommand::TextSelectionSettled(_)
            | egui::OutputCommand::CopyImage(_) => None,
        })
        .collect();
    assert_eq!(opened, ["https://example.com/grain"]);
    harness.get_by_role_and_label(Role::Button, "Source 2: Unsafe");
}

/// One list of `sources` alone, numbered from 3, open from the start.
fn sources_harness(sources: Vec<ChatSource>) -> Harness<'static> {
    let mut harness = Harness::builder()
        .with_size(egui::vec2(320.0, 400.0))
        .with_step_dt(0.02)
        .build_ui(move |ui| {
            ChatSources::new("sources", &sources)
                .start(3)
                .default_expanded(true)
                .show(ui);
        });
    harness.step();
    harness
}

// RC-CHAT-SOURCES-1.1 to 1.3: a list that starts open shows in its first frame, numbered from its
// start, each source with its title, its site and at most two lines of its snippet.
#[test]
fn an_open_list_numbers_and_sums_up_its_sources() {
    let long = "Rye keeps for a year in a dry loft. ".repeat(8);
    let harness = sources_harness(vec![
        ChatSource::new("Grain storage")
            .url("https://www.example.com/grain")
            .snippet(long.as_str()),
        ChatSource::new("Field journal")
            .url("javascript:run()")
            .site_name("Orchard library"),
    ]);
    assert_eq!(harness.is_expanded(Role::Button, "Sources (2)"), Some(true));
    harness.get_by_role_and_label(Role::List, "Sources (2)");
    harness.get_by_role_and_label(Role::ListItem, "Field journal");
    harness.get_by_role_and_label(Role::Link, "Grain storage");
    assert!(!harness.shows(Role::Link, "Field journal"), "no safe URL");
    let first = crate::drawing::assert_painted(&harness, "3.");
    let second = crate::drawing::assert_painted(&harness, "4.");
    assert!(first.top() < second.top(), "numbered on in order");
    crate::drawing::assert_painted(&harness, "example.com");
    crate::drawing::assert_painted(&harness, "Orchard library");
    let snippet = crate::drawing::painted_text(&harness, &long);
    assert!(snippet.shown.ends_with('…'), "{}", snippet.shown);
    let line = crate::drawing::assert_painted(&harness, "example.com").height();
    assert!(
        snippet.rect.height() < line * 2.5,
        "two lines: {:?}",
        snippet.rect
    );
}

// RC-CHAT-SOURCES-1.4: the panel closes by easing its height, so what follows moves up on the way.
#[test]
fn the_list_eases_open_and_shut() {
    let sources = [source("Grain storage", None), source("Wheat notes", None)];
    let mut harness = Harness::builder().with_step_dt(0.02).build_ui(move |ui| {
        ChatSources::new("sources", &sources)
            .default_expanded(true)
            .show(ui);
        ui.label("After");
    });
    harness
        .ctx
        .all_styles_mut(|style| style.animation_time = 0.1);
    harness.run_steps(30);
    let below = |harness: &Harness<'_>| harness.rect_of_label("After").top();
    let open = below(&harness);
    harness.click(Role::Button, "Sources (2)");
    let mut tops = Vec::new();
    for _ in 0..30 {
        harness.step();
        tops.push(below(&harness));
    }
    let closed = tops.last().copied().unwrap_or(open);
    assert!(closed < open - 20.0, "{closed} {open}");
    assert!(
        tops.iter()
            .any(|top| *top > closed + 1.0 && *top < open - 1.0),
        "between its two ends on the way: {tops:?}"
    );
    assert!(tops.is_sorted_by(|a, b| a >= b), "never back: {tops:?}");
}

// RC-CHAT-SOURCES-3.2: a marker inside emphasis or a list is a citation; one in code or in a link
// stays text.
#[test]
fn markers_cite_where_text_is_written() {
    let text = "**Rye [1]**\n\n- Wheat [2]\n\n`list[1]` and [see [2]](https://example.com/all)";
    let sources = [source("Grain storage", None), source("Wheat notes", None)];
    let mut harness = Harness::new_ui(move |ui| {
        rusty_components::Markdown::new("cited", text)
            .citations(&sources)
            .show(ui);
    });
    harness.run_steps(3);
    let cited = |label: &str| {
        harness
            .query_all_by_role_and_label(Role::Button, label)
            .count()
    };
    assert_eq!(cited("Source 1: Grain storage"), 1);
    assert_eq!(cited("Source 2: Wheat notes"), 1);
    harness.get_by_role_and_label(Role::Link, "see [2]");
}

// RC-CHAT-SOURCES-2.1: a marker is raised: its top is the top of the text before it.
#[test]
fn a_source_marker_is_raised() {
    let grain = source("Grain storage", Some("https://example.com/grain"));
    let mut harness = Harness::builder()
        .with_size(egui::vec2(400.0, 80.0))
        .build_ui(move |ui| {
            rusty_theme::install(ui.ctx(), rusty_theme::Flavor::Reference);
            ui.horizontal(|ui| {
                ui.label("Rye keeps");
                ui.add(rusty_components::ChatCitation::new(1, &grain));
            });
        });
    harness.run_steps(2);
    let marker = harness.rect_of(Role::Link, "Source 1: Grain storage");
    let drawn = crate::drawing::painted_text(&harness, "[1]").rect;
    assert!(
        (drawn.top() - marker.top()).abs() < 0.5,
        "{drawn:?} {marker:?}"
    );
    assert!(
        marker.bottom() - drawn.bottom() > 0.5,
        "{drawn:?} {marker:?}"
    );
}

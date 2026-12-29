//! Conversation labs: comment composers and threads, chat transcripts, message scrollers and
//! composers, and the chat.

use std::cell::RefCell;

use egui::Ui;
use rusty_components::{
    ActivityKind, ApprovalDecision, Attachment, AttachmentData, AttachmentStatus, Avatar, Button,
    Chat, ChatAuthor, ChatCodePart, ChatConversation, ChatDateSeparator, ChatDelivery,
    ChatDiffPart, ChatEffortDisplay, ChatEffortOption, ChatEffortSliderFill, ChatFeedbackRating,
    ChatFile, ChatFilesPart, ChatList, ChatListLoadingRows, ChatListParticipant, ChatMessage,
    ChatMessageActions, ChatMessageActionsResponse, ChatMessageData, ChatModelChip, ChatModelGroup,
    ChatModelMenuStyle, ChatModelOption, ChatModelPicker, ChatModelPickerPart, ChatOrigin,
    ChatPart, ChatParticipant, ChatParts, ChatPartsExpansion, ChatPartsResponse, ChatPlan,
    ChatPlanStep, ChatPreset, ChatQuestion, ChatQuestionAnswer, ChatQuestionData, ChatQuestionItem,
    ChatQuestionOption, ChatQuestionStatus, ChatQueuedMessage, ChatQuote, ChatQuoteData,
    ChatReaction, ChatReactionChange, ChatReadReceipts, ChatReasoning, ChatReasoningPart,
    ChatReplyOutcome, ChatResponse, ChatSequenceItem, ChatSource, ChatSourcesPart, ChatStatus,
    ChatStatusLine, ChatSteps, ChatStreamContext, ChatStreamEvent, ChatTextFormat, ChatTextPart,
    ChatToolCall, ChatToolCallPart, ChatToolGroup, ChatToolGroupLabels, ChatToolKind,
    ChatTranscript, ChatTypingIndicator, ChatUnreadDivider, ChatVariant, Checkbox,
    CodeBlockVariant, CommentAuthor, CommentComposer, CommentFormat, CommentMention, CommentText,
    CommentTextSegment, CommentThread, ComposerAction, ComposerInsertions, ComposerMenuEvent,
    ComposerMenuItem, ComposerMenuSection, ComposerMessage, ComposerOption, ComposerSelect,
    ComposerSuggestion, ComposerToggle, Date, DeliveryPresentation, Glyph, GroupOptions,
    GroupableMessage, InsertOutcome, Label, ListLoading, MentionCandidate, MentionSearch,
    MenuEntry, MenuItem, MessageComposer, MessageScroller, MessageToken, PlanStepStatus,
    PresenceStatus, QuestionRequest, QuestionSelection, Reaction, ReactionBar, ReasoningFormat,
    ReasoningStatus, ReplyOptions, ScrollMode, ScrollerEdge, ScrollerItem, ScrollerMode,
    ScrollerOpening, SegmentedChoice, Size, StatusLineActivity, StatusLineIcon, StepsAction,
    Submission, Switch, TextField, ThreadActivity, ThreadComment, TimePlacement, TokenKind, Tone,
    ToolApproval, ToolCallData, ToolCallStatus, ToolCallVariant, ToolGrouping, TranscriptEntry,
    TranscriptMessage, TranscriptPresentation, TranscriptRow, Variant, chat_reaction_entries,
    end_chat_reply, group_chat_messages, parse_mentions, reduce_chat_stream, serialize_mention,
    set_chat_reaction,
};

use crate::section::{Later, caption, cycled, log, section};

/// What the conversation samples keep between frames.
#[derive(Debug, Default)]
pub struct ConversationState {
    reference_opened: Option<String>,
    posted: Vec<String>,
    slow_save: Later<String>,
    fail_next: bool,
    slow_event: Option<String>,
    focus_event: Option<String>,
    mention_event: Option<String>,
    mention_asked: Option<(String, f64)>,
    threads: Option<ThreadSamples>,
    transcripts: Option<TranscriptSamples>,
    scrollers: Option<ScrollerSamples>,
    composers: Option<ComposerSamples>,
    activity: Option<ActivitySamples>,
    tools: Option<ToolSamples>,
    parts: Option<PartsSamples>,
    questions: Option<QuestionSamples>,
    actions: Option<ActionSamples>,
    pickers: Option<PickerSamples>,
    stream: Option<StreamSamples>,
    chat: Option<ChatSamples>,
    chat_lists: Option<ChatListSamples>,
    pub(crate) approval: Option<crate::chat_approval_lab::ApprovalLab>,
    pub(crate) controller: Option<crate::chat_controller_lab::ControllerLab>,
    pub(crate) reply_scroll: Option<crate::chat_reply_scroll_lab::ReplyScrollLab>,
    chat_lab: crate::chat_lab::ChatLab,
    images: crate::comment_image_labs::ImageLabState,
}

/// The comment thread samples' comments and states.
#[derive(Debug)]
struct ThreadSamples {
    discussion: Vec<ThreadComment>,
    reactions: Vec<Vec<Reaction>>,
    resolved: bool,
    long: Vec<ThreadComment>,
    /// None at first: a highlighted comment scrolls into view, away from the page's top.
    highlight: Option<usize>,
    activity: Vec<ThreadActivity>,
    expanded: bool,
    closed: bool,
    started: Vec<ThreadComment>,
    event: Option<String>,
    thread_asked: Option<(String, f64)>,
    rich: Vec<ThreadComment>,
    rich_reactions: Vec<Vec<Reaction>>,
    recent_emoji: Vec<String>,
    folded_long: bool,
    math: Vec<ThreadComment>,
    math_draft: String,
}

/// The lab's clock: comment times are written relative to it.
const NOW: f64 = 1_765_800_000.0;

fn person(name: &str) -> CommentAuthor {
    CommentAuthor::new(name)
}

impl ThreadSamples {
    fn new() -> Self {
        let mine = |id: &str, text: &str, time: &str| {
            ThreadComment::new(id, person("Ana Lopez"), text)
                .time(time)
                .editable(true, true)
        };
        let discussion = vec![
            ThreadComment::new(
                "d1",
                person("Ben Okafor"),
                "Should the bake time move to the next step? @[Ana Lopez](1)",
            )
            .time("2025-12-15T10:12:00Z")
            .menu(vec![MenuEntry::item("copy-link", "Copy link").into()]),
            mine(
                "d2",
                "Yes, it reads better there. I will **move it** and keep the oven note.",
                "2025-12-15T11:05:00Z",
            )
            .format(CommentFormat::Markdown)
            .edited(true),
            ThreadComment::new("d3", person("Chloe Martin"), "Agreed, thanks both.")
                .time("2025-12-15T11:30:00Z"),
        ];
        // The reader is Ana Lopez: her own reactions show pressed.
        let reactions = vec![
            vec![
                Reaction::new("👍")
                    .people(["Ana Lopez", "Chloe Martin"])
                    .reacted(true),
                Reaction::new("❤️").people(["Dev Patel"]),
            ],
            vec![Reaction::new("🎉").people(["Ben Okafor"])],
            Vec::new(),
        ];
        let rich = vec![
            ThreadComment::new(
                "m1",
                person("Ben Okafor"),
                "@[Chloe Martin](u2) can you check the glaze? 🍯✨",
            )
            .time("2025-12-15T09:40:00Z"),
            mine(
                "m2",
                "On it, the first tray is out 🥐🔥",
                "2025-12-15T09:55:00Z",
            ),
        ];
        let rich_reactions = vec![
            vec![
                Reaction::new("👀").people(["Chloe Martin"]),
                Reaction::new("🙏").people(["Ana Lopez"]).reacted(true),
            ],
            vec![Reaction::new("😋").people(["Ben Okafor", "Dev Patel"])],
        ];
        let long = (1..=6)
            .map(|n| {
                let who = *cycled(&["Ben Okafor", "Chloe Martin", "Dev Patel"], n);
                ThreadComment::new(
                    format!("l{n}"),
                    person(who),
                    format!("Note {n} on the proofing times."),
                )
                .time(format!("2025-12-14T0{n}:00:00Z"))
            })
            .collect();
        let activity = vec![
            ThreadActivity::new("draft", ActivityKind::Pending, "Helper is drafting a reply")
                .actions(true, false),
            ThreadActivity::new("typing", ActivityKind::Typing, "Ben Okafor is typing"),
            ThreadActivity::new(
                "failed",
                ActivityKind::Error,
                "The summary could not be written",
            )
            .actions(false, true),
        ];
        Self {
            discussion,
            reactions,
            resolved: false,
            long,
            highlight: None,
            activity,
            expanded: true,
            closed: false,
            started: Vec::new(),
            event: None,
            thread_asked: None,
            rich,
            rich_reactions,
            recent_emoji: Vec::new(),
            folded_long: false,
            math: math_comments(),
            math_draft: MATH_DRAFT.to_owned(),
        }
    }
}

/// The math section's opening comments, in Markdown.
fn math_comments() -> Vec<ThreadComment> {
    let markdown = |id: &str, who: &str, text: &str, time: &str| {
        ThreadComment::new(id, person(who), text)
            .time(time)
            .format(CommentFormat::Markdown)
    };
    vec![
        markdown(
            "q1",
            "Ben Okafor",
            "Scaling the recipe by $k$ scales the flour too: $m_f = k \\cdot 450\\,\\text{g}$. Does the rise time follow $t \\propto \\sqrt{k}$?",
            "2025-12-15T09:00:00Z",
        ),
        markdown(
            "q2",
            "Ana Lopez",
            "Not quite. The proof time is closer to\n\n$$t = t_0 \\left(1 + \\frac{\\Delta T}{10}\\right)^{-1}$$\n\nso it depends on the room, not $k$. Flour still costs $4 a bag.",
            "2025-12-15T09:20:00Z",
        ),
    ]
}

/// The math playground's first text.
const MATH_DRAFT: &str = "Inline $e^{i\\pi} + 1 = 0$, a price of $5, and display math:\n\n$$\\int_0^1 x^2\\,dx = \\frac{1}{3}$$";

/// A sample person card for a mention chip (ui-components' `renderSampleCard`): people only.
fn mention_card(ui: Option<&mut Ui>, mention: &CommentMention) -> bool {
    if mention.kind != "person" {
        return false;
    }
    let mut people = sample_mentions()
        .into_iter()
        .filter(|c| c.kind == "person")
        .map(|c| (c.name, c.description))
        .chain(lab_mentions().into_iter().map(|c| (c.label, c.description)));
    let Some((name, role)) = people.find(|(name, _)| *name == mention.name) else {
        return false;
    };
    if let Some(ui) = ui {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            ui.add(Avatar::new(name.clone()).size(Size::Md));
            ui.vertical(|ui| {
                ui.add(Label::new(name.clone()).weight(rusty_theme::Weight::Strong));
                if let Some(role) = &role {
                    caption(ui, role);
                }
            });
        });
    }
    true
}

/// The stored text of a message from the composer: each mention pill as a mention token.
fn stored_comment(message: &ComposerMessage) -> String {
    let mut text = String::with_capacity(message.text.len());
    let mut at = 0;
    for token in &message.tokens {
        if token.range.start < at || token.range.end > message.text.len() {
            continue;
        }
        text.push_str(message.text.get(at..token.range.start).unwrap_or_default());
        match token.kind {
            TokenKind::Mention => {
                let candidate = MentionCandidate::new(token.id.clone(), token.label.clone());
                match serialize_mention(&candidate) {
                    Ok(stored) => text.push_str(&stored),
                    Err(_) => {
                        text.push_str(message.text.get(token.range.clone()).unwrap_or_default());
                    }
                }
            }
            TokenKind::Command | TokenKind::Reference | TokenKind::Trigger => {
                text.push_str(message.text.get(token.range.clone()).unwrap_or_default());
            }
        }
        at = token.range.end;
    }
    text.push_str(message.text.get(at..).unwrap_or_default());
    text
}

/// The people and groups `@` finds in the samples.
fn sample_mentions() -> Vec<MentionCandidate> {
    vec![
        MentionCandidate::new("1", "Ana Lopez").description("Designer"),
        MentionCandidate::new("2", "Ben Okafor").description("Engineer"),
        MentionCandidate::new("3", "Chloe Martin").description("Writer"),
        MentionCandidate::new("4", "Dev Patel").description("Away"),
        MentionCandidate::new("bakers", "Bakers")
            .kind("group")
            .description("Team")
            .count(4),
        MentionCandidate::new("helper", "Helper")
            .kind("assistant")
            .description("Assistant"),
    ]
}

/// Who `@query` finds: names with a word starting with the query, after a short delay.
fn search_mentions(
    ctx: &egui::Context,
    asked: &mut Option<(String, f64)>,
    query: &str,
) -> MentionSearch {
    const DELAY: f64 = 0.15;
    let now = ctx.input(|input| input.time);
    let answer = match asked {
        Some((asked, at)) if asked == query && now - *at >= DELAY => {
            let lower = query.to_lowercase();
            MentionSearch::Ready(
                sample_mentions()
                    .into_iter()
                    .filter(|c| {
                        lower.is_empty()
                            || c.name.to_lowercase().starts_with(&lower)
                            || c.name
                                .split(' ')
                                .any(|part| part.to_lowercase().starts_with(&lower))
                    })
                    .collect(),
            )
        }
        Some((asked, _)) if asked == query => MentionSearch::Loading,
        _ => {
            *asked = Some((query.to_owned(), now));
            MentionSearch::Loading
        }
    };
    if matches!(answer, MentionSearch::Loading) {
        ctx.request_repaint_after_secs(DELAY as f32);
    }
    answer
}

/// The comment composer lab.
pub fn comment_composer(ui: &mut Ui, state: &mut ConversationState) {
    section(
        ui,
        "Reply",
        "Ctrl+Enter or the button posts, Escape or Cancel clears; a host that saves at once clears the draft.",
        |ui| {
            let reply = CommentComposer::new("lab-reply")
                .label("Reply")
                .width(420.0)
                .show(ui);
            if let Some(text) = reply.submitted {
                state.posted.push(text);
            }
            for text in state.posted.iter().rev().take(3) {
                caption(ui, &format!("Posted: {text}"));
            }
            if state.posted.is_empty() {
                caption(ui, "Post a reply to see it here.");
            }
        },
    );
    section(
        ui,
        "Pending submits",
        "The host saves for a second and a half: the button spins and the text stays editable; a failure keeps the draft.",
        |ui| {
            ui.add(Switch::new(&mut state.fail_next, "Fail the next save"));
            ui.add_space(8.0);
            let submission = match state.slow_save.take(ui) {
                None if state.slow_save.is_waiting() => Submission::Pending,
                Some(text) => {
                    let failed = state.fail_next;
                    state.slow_event = Some(if failed {
                        "The save failed; the draft stays.".to_owned()
                    } else {
                        format!("Saved: {text}")
                    });
                    state.fail_next = false;
                    if failed {
                        Submission::Failed
                    } else {
                        Submission::Idle
                    }
                }
                None => Submission::Idle,
            };
            let slow = CommentComposer::new("lab-slow")
                .label("Slow reply")
                .submit_label("Send")
                .submission(submission)
                .width(420.0)
                .show(ui);
            if let Some(text) = slow.submitted {
                state.slow_save = Later::due_in(ui, 1.5, text);
            }
            caption(
                ui,
                state
                    .slow_event
                    .as_deref()
                    .unwrap_or("Send a reply to watch it save."),
            );
        },
    );
    section(
        ui,
        "States",
        "Buttons that show only while focus is in the composer, a draft resumed from before, and a disabled composer.",
        |ui| {
            let compact = CommentComposer::new("lab-compact")
                .label("Quick note")
                .min_rows(1)
                .actions_on_focus(true)
                .cancellable(true)
                .width(420.0)
                .show(ui);
            if compact.cancelled {
                state.focus_event = Some("Cancelled.".to_owned());
            }
            if let Some(text) = compact.submitted {
                state.focus_event = Some(format!("Noted: {text}"));
            }
            caption(
                ui,
                state
                    .focus_event
                    .as_deref()
                    .unwrap_or("Focus the note to show its buttons."),
            );
            ui.add_space(12.0);
            let _ = CommentComposer::new("lab-resume")
                .label("Resume draft")
                .default_value("Looks good to me, one question about the second step.")
                .width(420.0)
                .show(ui);
            ui.add_space(12.0);
            let _ = CommentComposer::new("lab-disabled")
                .label("Locked thread")
                .default_value("Replies are closed.")
                .enabled(false)
                .width(420.0)
                .show(ui);
        },
    );
    section(
        ui,
        "Mentions",
        "Type @ to mention a person, a group or the assistant: arrows move, Enter or Tab picks, Backspace removes a pill whole.",
        |ui| {
            let ctx = ui.ctx().clone();
            let mut asked = state.mention_asked.clone();
            let mut source = |query: &str| search_mentions(&ctx, &mut asked, query);
            let mentioned = CommentComposer::new("lab-mentions")
                .label("Reply with mentions")
                .default_value(
                    "Thanks @[Ana Lopez](1), can @group[Bakers](bakers) check the oven times?",
                )
                .mentions(&mut source)
                .width(420.0)
                .show(ui);
            state.mention_asked = asked;
            if let Some(text) = mentioned.submitted {
                let people: Vec<String> = parse_mentions(&text)
                    .into_iter()
                    .filter_map(|segment| match segment {
                        CommentTextSegment::Mention { name, .. } => Some(name),
                        CommentTextSegment::Text(_) => None,
                    })
                    .collect();
                state.mention_event =
                    Some(format!("Posted, mentioning {}: {text}", people.join(", ")));
            }
            caption(
                ui,
                state
                    .mention_event
                    .as_deref()
                    .unwrap_or("Post to see the stored text with its tokens."),
            );
        },
    );
    crate::comment_image_labs::composer_images(ui, &mut state.images);
}

/// The reactions under a thread's comments while it draws, and the emoji chosen last.
struct Reactions {
    ids: Vec<String>,
    lists: RefCell<(Vec<Vec<Reaction>>, Vec<String>)>,
}

impl Reactions {
    fn take(
        comments: &[ThreadComment],
        lists: &mut Vec<Vec<Reaction>>,
        recent: &mut Vec<String>,
    ) -> Self {
        Self {
            ids: comments.iter().map(|comment| comment.id.clone()).collect(),
            lists: RefCell::new((std::mem::take(lists), std::mem::take(recent))),
        }
    }

    /// Draws `comment`'s reactions and applies a toggle.
    fn show(&self, ui: &mut Ui, comment: &ThreadComment) {
        let index = self.ids.iter().position(|id| *id == comment.id);
        let (all, recent) = &mut *self.lists.borrow_mut();
        let Some(list) = index.and_then(|index| all.get_mut(index)) else {
            return;
        };
        let bar = ReactionBar::new(list).recent_emoji(recent).show(ui);
        if let Some((emoji, on)) = bar.toggled {
            toggle_reaction(list, &emoji, on);
        }
    }

    fn into_inner(self) -> (Vec<Vec<Reaction>>, Vec<String>) {
        self.lists.into_inner()
    }
}

/// The comment thread lab.
pub fn comment_thread(ui: &mut Ui, state: &mut ConversationState) {
    let samples = state.threads.get_or_insert_with(ThreadSamples::new);
    section(
        ui,
        "Discussion",
        "A quoted anchor, a resolve button, menus to edit or delete your own comments, reactions, mentions and a reply box.",
        |ui| {
            let ctx = ui.ctx().clone();
            let mut asked = samples.thread_asked.clone();
            let mut source = |query: &str| search_mentions(&ctx, &mut asked, query);
            let reactions = Reactions::take(
                &samples.discussion,
                &mut samples.reactions,
                &mut samples.recent_emoji,
            );
            let thread = CommentThread::new("lab-discussion", &samples.discussion)
                .quote("Bake for 25 minutes, then rest the loaf on a rack.")
                .resolvable(true)
                .resolved(samples.resolved)
                .now(NOW)
                .mentions(&mut source)
                .mention_card(mention_card)
                .reply(ReplyOptions::default())
                .reactions(|ui, comment| reactions.show(ui, comment))
                .width(460.0)
                .show(ui);
            (samples.reactions, samples.recent_emoji) = reactions.into_inner();
            samples.thread_asked = asked;
            if let Some(text) = thread.replied {
                samples.discussion.push(
                    ThreadComment::new(
                        format!("d{}", samples.discussion.len() + 10),
                        person("Ana Lopez"),
                        text,
                    )
                    .time("2025-12-15T12:00:00Z")
                    .editable(true, true),
                );
                samples.reactions.push(Vec::new());
                samples.event = Some("Replied.".to_owned());
            }
            if let Some(resolved) = thread.resolve {
                samples.resolved = resolved;
                samples.event = Some(if resolved { "Resolved." } else { "Reopened." }.to_owned());
            }
            if let Some((id, text)) = thread.edited
                && let Some(comment) = samples.discussion.iter_mut().find(|c| c.id == id)
            {
                comment.text = text;
                comment.edited = true;
                samples.event = Some("Edited.".to_owned());
            }
            if let Some(id) = thread.deleted
                && let Some(index) = samples.discussion.iter().position(|c| c.id == id)
            {
                samples.discussion.remove(index);
                samples.reactions.remove(index);
                samples.event = Some("Deleted.".to_owned());
            }
            if let Some(action) = thread.action {
                samples.event = Some(format!("Chose {}.", action.id));
            }
            caption(
                ui,
                samples
                    .event
                    .as_deref()
                    .unwrap_or("Reply, resolve, or open your comment's menu."),
            );
        },
    );
    section(
        ui,
        "References in comments",
        "A comment's text takes the host's reference tokens and resolver, as Markdown does: TASK-12 draws as a resolved chip, and its link and the comment's links are reported to the host.",
        |ui| {
            const TEXT: &str =
                "Blocked by TASK-12 until the [schedule](https://example.com/schedule) is final.";
            let start = TEXT.find("TASK-12").unwrap_or(0);
            let mut token = rusty_components::MessageToken::new(
                rusty_components::TokenKind::Reference,
                "task-12",
                "TASK-12",
            );
            token.range = start..start + "TASK-12".len();
            let mut comment = ThreadComment::new("r1", person("Kenji Watanabe"), TEXT)
                .time("2025-12-15T09:00:00Z")
                .tokens(vec![token]);
            comment.format = rusty_components::CommentFormat::Markdown;
            let resolve = |reference: &rusty_components::MessageReferenceData| {
                (reference.id == "task-12").then(|| {
                    rusty_components::MessageReferencePresentation {
                        name: Some("Order the oven parts".into()),
                        links: vec![rusty_components::MessageReferenceLink::new(
                            "Open the task",
                            Glyph::ArrowTopRightOnSquare,
                            "#task/12",
                        )],
                        ..rusty_components::MessageReferencePresentation::default()
                    }
                })
            };
            let thread = CommentThread::new("lab-references", std::slice::from_ref(&comment))
                .now(NOW)
                .references(&resolve)
                .width(460.0)
                .show(ui);
            if let Some(link) = thread.clicked_link {
                samples.event = Some(format!("Followed {link}."));
            }
        },
    );
    section(
        ui,
        "Mentions, emoji and reactions",
        "The reply box is a message composer: @ inserts a person as a pill and the emoji button opens the emoji picker at the caret. Mentions stay chips in the posted comment; rest on one, or press it, for the person's card. Emoji draw in color, and the face button under a comment opens the emoji picker.",
        |ui| {
            let mentions = lab_mentions();
            let mut posted = None;
            let reactions = Reactions::take(
                &samples.rich,
                &mut samples.rich_reactions,
                &mut samples.recent_emoji,
            );
            let _ = CommentThread::new("lab-rich", &samples.rich)
                .quote("Glaze the second batch before noon")
                .now(NOW)
                .mention_card(mention_card)
                .reactions(|ui, comment| reactions.show(ui, comment))
                .composer(|ui| {
                    let out = MessageComposer::new("lab-rich-reply")
                        .label("Reply")
                        .placeholder("Reply, @ to mention")
                        .mentions(&mentions)
                        .start_controls(|ui, controls| {
                            controls.emoji(ui);
                        })
                        .show(ui);
                    posted = out.submitted;
                })
                .width(460.0)
                .show(ui);
            (samples.rich_reactions, samples.recent_emoji) = reactions.into_inner();
            if let Some(message) = posted {
                let id = format!("m{}", samples.rich.len() + 1);
                samples.rich.push(
                    ThreadComment::new(id, person("Ana Lopez"), stored_comment(&message))
                        .time("2025-12-15T12:00:00Z")
                        .editable(true, true),
                );
                samples.rich_reactions.push(Vec::new());
            }
        },
    );
    section(
        ui,
        "Math",
        "Markdown comments typeset $…$ inline and $$…$$ on a line of their own; prices such as $4 stay text. Reply with math to see it typeset.",
        |ui| {
            let thread = CommentThread::new("lab-math", &samples.math)
                .quote("Proof the dough until doubled")
                .now(NOW)
                .reply(ReplyOptions::default())
                .width(460.0)
                .show(ui);
            if let Some(text) = thread.replied {
                let id = format!("q{}", samples.math.len() + 1);
                samples.math.push(
                    ThreadComment::new(id, person("Ana Lopez"), text)
                        .time("2025-12-15T12:00:00Z")
                        .format(CommentFormat::Markdown)
                        .editable(true, true),
                );
            }
        },
    );
    section(
        ui,
        "Math playground",
        "Type a comment: the first row reads it as Markdown with math, the second with math off, which keeps the dollars as text.",
        |ui| {
            ui.set_max_width(460.0);
            TextField::new("Comment", &mut samples.math_draft)
                .multiline(true)
                .rows(3, Some(8))
                .show(ui);
            ui.add_space(8.0);
            caption(ui, "Markdown with math");
            ui.add(
                CommentText::new(&samples.math_draft)
                    .format(CommentFormat::Markdown)
                    .id_salt("lab-math-on"),
            );
            ui.add_space(8.0);
            caption(ui, "Math off");
            ui.add(
                CommentText::new(&samples.math_draft)
                    .format(CommentFormat::Markdown)
                    .math(false)
                    .id_salt("lab-math-off"),
            );
        },
    );
    section(
        ui,
        "Long thread",
        "Only the opener and the last two replies show until Show more; replies are indented, and the button highlights one after another.",
        |ui| {
            if ui.button("Highlight the next reply").clicked() {
                let next = samples.highlight.map_or(1, |index| index + 1);
                samples.highlight = Some(next % samples.long.len());
            }
            ui.add_space(8.0);
            let highlighted = samples
                .highlight
                .and_then(|index| samples.long.get(index))
                .map(|c| c.id.as_str());
            let _ = CommentThread::new("lab-long", &samples.long)
                .label("Proofing notes")
                .visible_replies(2)
                .indent_replies(true)
                .highlighted(highlighted)
                .now(NOW)
                .width(460.0)
                .show(ui);
        },
    );
    section(
        ui,
        "Activity and states",
        "Activity rows, an error, a resolved read-only thread, two collapsible threads (folded, a long title keeps to one line with an ellipsis) and a new thread with a close button.",
        |ui| {
            let opener = [ThreadComment::new(
                "a1",
                person("Dev Patel"),
                "Can someone summarise the changes?",
            )
            .time("2025-12-15T09:00:00Z")];
            let busy = CommentThread::new("lab-activity", &opener)
                .activity(&samples.activity)
                .error(Some("The last reply could not be sent."))
                .now(NOW)
                .reply(ReplyOptions::default())
                .width(460.0)
                .show(ui);
            if let Some(key) = busy.cancel_activity.or(busy.retry_activity) {
                samples.activity.retain(|row| row.key != key);
            }
            ui.add_space(12.0);
            let done = [
                ThreadComment::new("r1", person("Chloe Martin"), "Fixed the typo.")
                    .time("2025-12-13T16:00:00Z"),
            ];
            let _ = CommentThread::new("lab-resolved", &done)
                .resolvable(true)
                .resolved(true)
                .status_icon_only(true)
                .read_only(true)
                .now(NOW)
                .width(460.0)
                .show(ui);
            ui.add_space(12.0);
            let folded = [
                ThreadComment::new("c1", person("Ben Okafor"), "Rename the second section?")
                    .time("2025-12-12T10:00:00Z"),
                ThreadComment::new("c2", person("Ana Lopez"), "Done.").time("2025-12-12T10:30:00Z"),
            ];
            let _ = CommentThread::new("lab-collapsible", &folded)
                .label("Section names")
                .quote("Section names")
                .collapsible(true)
                .expanded(&mut samples.expanded)
                .now(NOW)
                .width(460.0)
                .show(ui);
            ui.add_space(12.0);
            // Folded, a long title keeps to one line, cut with an ellipsis.
            let _ = CommentThread::new("lab-collapsible-long", &folded)
                .label("Shaping notes")
                .quote(
                    "Rename the second section to Shaping and proofing, and move the oven note under it so the bake reads in order",
                )
                .resolvable(true)
                .collapsible(true)
                .expanded(&mut samples.folded_long)
                .now(NOW)
                .width(460.0)
                .show(ui);
            ui.add_space(12.0);
            if samples.closed {
                if ui.button("Start a new thread").clicked() {
                    samples.closed = false;
                }
            } else {
                let fresh = CommentThread::new("lab-new", &samples.started)
                    .author(person("Ana Lopez"), None)
                    .closable(true)
                    .quote("rest the loaf on a rack")
                    .reply(ReplyOptions::default())
                    .now(NOW)
                    .width(460.0)
                    .show(ui);
                if let Some(text) = fresh.replied {
                    samples.started.push(
                        ThreadComment::new(
                            format!("n{}", samples.started.len()),
                            person("Ana Lopez"),
                            text,
                        )
                        .time("2025-12-15T12:00:00Z")
                        .editable(true, true),
                    );
                }
                if fresh.closed {
                    samples.closed = true;
                    samples.started.clear();
                }
            }
        },
    );
    crate::comment_image_labs::thread_images(ui, &mut state.images);
}

/// Adds or removes the reader's reaction with `emoji`.
fn toggle_reaction(list: &mut Vec<Reaction>, emoji: &str, on: bool) {
    let me = "Ana Lopez";
    let existing = list.iter().position(|r| r.emoji() == emoji);
    let mut people: Vec<String> = existing
        .and_then(|i| list.get(i))
        .map(|reaction| reaction.names().to_vec())
        .unwrap_or_default();
    people.retain(|name| name != me);
    if on {
        people.push(me.to_owned());
    }
    let next = Reaction::new(emoji).people(people.clone()).reacted(on);
    match (existing, people.is_empty()) {
        (Some(i), true) => {
            list.remove(i);
        }
        (Some(i), false) => {
            if let Some(slot) = list.get_mut(i) {
                *slot = next;
            }
        }
        (None, false) => list.push(next),
        (None, true) => {}
    }
}

/// One message of the chat samples.
#[derive(Clone, Debug)]
struct Sample {
    id: String,
    author: Option<&'static str>,
    sent: bool,
    at: String,
    text: String,
    streaming: bool,
    delivery: Option<ChatDelivery>,
    edited: bool,
    quote: Option<(&'static str, &'static str, &'static str)>,
    reactions: Vec<Reaction>,
    system: bool,
}

impl Sample {
    fn new(
        id: impl Into<String>,
        author: Option<&'static str>,
        at: impl Into<String>,
        text: impl Into<String>,
    ) -> Self {
        Self {
            id: id.into(),
            author,
            sent: author == Some(ME),
            at: at.into(),
            text: text.into(),
            streaming: false,
            delivery: None,
            edited: false,
            quote: None,
            reactions: Vec::new(),
            system: false,
        }
    }
}

/// The reader in the chat samples.
const ME: &str = "Ana Lopez";

/// The chat transcript samples' state.
#[derive(Debug)]
struct TranscriptSamples {
    chat: Vec<Sample>,
    anchor: bool,
    reply: Option<(String, usize, f64)>,
    sent: usize,
    read: Option<String>,
    escape: bool,
    history: Vec<Sample>,
    older_left: usize,
    loading: Later<()>,
    highlight: Option<String>,
    long: Vec<Sample>,
    long_items: Vec<ChatSequenceItem>,
    long_entries: Vec<TranscriptEntry<'static>>,
    retried: bool,
}

/// `2025-12-15T<hh:mm>:00Z`, minutes before the lab's clock.
fn minutes_ago(minutes: i64) -> String {
    let at = (NOW as i64) - minutes * 60;
    let day = at.div_euclid(86_400);
    let seconds = at.rem_euclid(86_400);
    let date = Date::from_days(day);
    let (y, m, d) = date.ymd();
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:00Z",
        seconds / 3600,
        seconds % 3600 / 60
    )
}

fn chat_samples() -> Vec<Sample> {
    let mut first = Sample::new(
        "c1",
        Some("Ben Okafor"),
        minutes_ago(26 * 60),
        "Morning! Did the dough rise overnight?",
    );
    first.reactions = vec![Reaction::new("👍").people([ME])];
    let mut quoted = Sample::new(
        "c5",
        Some("Ben Okafor"),
        minutes_ago(42),
        "Then shape it now and bake at noon.",
    );
    quoted.quote = Some(("Ana Lopez", "It doubled, maybe a bit more.", "c3"));
    let mut mine = Sample::new(
        "c6",
        Some(ME),
        minutes_ago(40),
        "Will do. I'll send a photo when it is out.",
    );
    mine.delivery = Some(ChatDelivery::Read);
    mine.edited = true;
    let mut notice = Sample::new(
        "c7",
        None,
        minutes_ago(35),
        "Chloe Martin joined the conversation",
    );
    notice.system = true;
    vec![
        first,
        Sample::new(
            "c2",
            Some("Ben Okafor"),
            minutes_ago(26 * 60 - 1),
            "It was cold in the kitchen.",
        ),
        Sample::new(
            "c3",
            Some(ME),
            minutes_ago(45),
            "It doubled, maybe a bit more.",
        ),
        Sample::new("c4", Some(ME), minutes_ago(44), "Smells great already."),
        quoted,
        mine,
        notice,
        Sample::new(
            "c8",
            Some("Chloe Martin"),
            minutes_ago(30),
            "Hello both! Saving me a slice?",
        ),
    ]
}

impl TranscriptSamples {
    fn new() -> Self {
        let history: Vec<Sample> = (0..30)
            .map(|n| {
                let who = if n % 3 == 0 {
                    Some(ME)
                } else {
                    Some(*cycled(&["Ben Okafor", "Chloe Martin"], n))
                };
                Sample::new(
                    format!("h{n}"),
                    who,
                    minutes_ago(300 - i64::try_from(n).unwrap_or(0) * 7),
                    format!("Message {n} about the weekend market."),
                )
            })
            .collect();
        let long: Vec<Sample> = (0..5000)
            .map(|n| {
                let who = if n % 4 == 0 { Some(ME) } else { Some(*cycled(&["Ben Okafor", "Chloe Martin", "Dev Patel"], n)) };
                let text = if n % 7 == 0 {
                    format!("Note {n}: a longer message that wraps onto a second line so the rows have different heights.")
                } else {
                    format!("Note {n}")
                };
                Sample::new(format!("v{n}"), who, minutes_ago(6000 - i64::try_from(n).unwrap_or(0)), text)
            })
            .collect();
        // This history is fixed. Keep its grouping alongside the virtualized entries.
        let (long_items, long_entries) = transcript_rows(&long, None);
        Self {
            chat: chat_samples(),
            anchor: false,
            reply: None,
            sent: 0,
            read: None,
            escape: false,
            history,
            older_left: 2,
            loading: Later::default(),
            highlight: None,
            long,
            long_items,
            long_entries,
            retried: false,
        }
    }
}

/// Group once so the transcript and its row renderer use the same sequence.
fn transcript_rows(
    samples: &[Sample],
    first_unread: Option<&str>,
) -> (Vec<ChatSequenceItem>, Vec<TranscriptEntry<'static>>) {
    let messages: Vec<GroupableMessage> = samples
        .iter()
        .map(|s| {
            let mut m = GroupableMessage::new(&s.id, s.author, &s.at);
            m.system = s.system;
            m.delivery = s.delivery;
            m
        })
        .collect();
    let mut options = GroupOptions::in_zone("UTC");
    options.first_unread_id = first_unread.map(str::to_owned);
    let items = group_chat_messages(&messages, &options);
    let entries = items
        .iter()
        .map(|item| match item {
            ChatSequenceItem::Message { key, index, .. } => {
                let Some(s) = samples.get(*index) else {
                    return TranscriptEntry::part(key.clone());
                };
                let origin = if s.system {
                    ChatOrigin::System
                } else if s.sent {
                    ChatOrigin::Sent
                } else {
                    ChatOrigin::Received
                };
                let mut message =
                    TranscriptMessage::new(origin, s.text.clone()).status(if s.streaming {
                        ChatStatus::Streaming
                    } else {
                        ChatStatus::Complete
                    });
                if let Some(author) = s.author {
                    message = message.author(author);
                }
                TranscriptEntry::message(key.clone(), message)
            }
            other @ (ChatSequenceItem::Date { .. } | ChatSequenceItem::Unread { .. }) => {
                TranscriptEntry::part(other.key().to_owned())
            }
        })
        .collect();
    (items, entries)
}

/// Draws one row of a grouped sequence.
fn draw_row(ui: &mut Ui, row: &TranscriptRow, item: &ChatSequenceItem, samples: &mut [Sample]) {
    match item {
        ChatSequenceItem::Date { date, .. } => {
            ui.add(ChatDateSeparator::new(date.clone(), NOW));
        }
        ChatSequenceItem::Unread { .. } => {
            ui.add(ChatUnreadDivider);
        }
        ChatSequenceItem::Message {
            index, position, ..
        } => {
            let mut copied = false;
            let mut toggled = None;
            let Some(sample) = samples.get_mut(*index) else {
                return;
            };
            let origin = if sample.system {
                ChatOrigin::System
            } else if sample.sent {
                ChatOrigin::Sent
            } else {
                ChatOrigin::Received
            };
            let mut message = ChatMessage::new(sample.id.clone())
                .row(row)
                .origin(origin)
                .group_position(*position)
                .time(sample.at.clone())
                .now(NOW)
                .edited(sample.edited)
                .streaming_caret(true)
                .status(if sample.streaming {
                    ChatStatus::Streaming
                } else {
                    ChatStatus::Complete
                });
            if let Some(author) = sample.author
                && !sample.system
            {
                message = message.author(ChatAuthor::new(author));
            }
            if let Some(delivery) = sample.delivery {
                message = message.delivery(delivery);
            }
            if let Some((who, excerpt, id)) = sample.quote {
                message = message.quote(ChatQuoteData::new(who, excerpt).message_id(id));
            }
            let id = sample.id.clone();
            if !sample.system {
                message = message.actions(|ui| {
                    copied = ui
                        .add(
                            Button::icon(Glyph::DocumentDuplicate, "Copy")
                                .variant(Variant::Ghost)
                                .size(Size::Xs),
                        )
                        .clicked();
                });
            }
            let reactions = &mut sample.reactions;
            if !reactions.is_empty() {
                let list: &[Reaction] = reactions;
                message = message.reactions(|ui| {
                    toggled = ReactionBar::new(list).toggles(true).show(ui).toggled;
                });
            }
            if sample.delivery == Some(ChatDelivery::Read) {
                message = message.readers(|ui| {
                    ui.add(ChatReadReceipts::new([
                        Avatar::new("Ben Okafor"),
                        Avatar::new("Chloe Martin"),
                    ]));
                });
            }
            let text = sample.text.clone();
            let out = message.show_text(ui, &text);
            if let Some((emoji, on)) = toggled {
                toggle_reaction(&mut sample.reactions, &emoji, on);
            }
            if copied {
                log(ui, format!("Copied {id}."));
            }
            if let Some(quoted) = out.quote_pressed {
                log(ui, format!("Quote pressed: {quoted}."));
            }
        }
    }
}

/// The reply the lab streams after a sent message, word by word.
const REPLY: &str = "Sounds good. Shape it gently, keep the seam underneath, and give it a last \
    rest of about forty minutes while the oven heats. Score it just before it goes in, bake it \
    with steam for the first twenty minutes, then open the oven and let the crust darken. Let \
    it cool on a rack for an hour before slicing, or the crumb turns gummy.";

/// The chat transcript lab.
pub fn chat_transcript(ui: &mut Ui, state: &mut ConversationState) {
    let now = ui.input(|input| input.time);
    let samples = state.transcripts.get_or_insert_with(TranscriptSamples::new);
    section(
        ui,
        "Follow and anchor",
        "Grouped messages with date separators, a quote, reactions and read receipts. Send a message: follow keeps the bottom as the reply streams in; anchor holds your message at the top. Scroll up to pause; the jump button returns.",
        |ui| {
            ui.add(Switch::new(&mut samples.anchor, "Anchor the sent message"));
            ui.add_space(8.0);
            // Stream the reply.
            if let Some((id, words, started)) = samples.reply.clone() {
                let total = REPLY.split(' ').count();
                let due = (((now - started) / 0.08) as usize).min(total);
                if due > words {
                    if let Some(sample) = samples.chat.iter_mut().find(|s| s.id == id) {
                        sample.text = REPLY.split(' ').take(due).collect::<Vec<_>>().join(" ");
                        sample.streaming = due < total;
                    }
                    samples.reply = (due < total).then_some((id, due, started));
                }
                ui.ctx().request_repaint();
            }
            let (items, entries) = transcript_rows(&samples.chat, None);
            let mode = if samples.anchor {
                ScrollMode::Anchor
            } else {
                ScrollMode::Follow
            };
            let chat = &mut samples.chat;
            let out = ChatTranscript::new("lab-follow", &entries)
                .scroll_mode(mode)
                .height(380.0)
                .show(ui, |ui, row| {
                    if let Some(item) = items.get(row.index) {
                        draw_row(ui, row, item, chat);
                    }
                });
            if let Some(read) = out.read {
                samples.read = Some(read);
            }
            if out.escaped {
                samples.escape = true;
            }
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.add(Button::new("Send a question")).clicked() && samples.reply.is_none() {
                    samples.sent += 1;
                    let mut mine = Sample::new(
                        format!("s{}", samples.sent),
                        Some(ME),
                        minutes_ago(1),
                        "How long should the final rest be?",
                    );
                    mine.delivery = Some(ChatDelivery::Sent);
                    samples.chat.push(mine);
                    let mut reply = Sample::new(
                        format!("r{}", samples.sent),
                        Some("Ben Okafor"),
                        minutes_ago(0),
                        "",
                    );
                    reply.streaming = true;
                    samples.reply = Some((reply.id.clone(), 0, now + 0.4));
                    samples.chat.push(reply);
                }
                if ui.add(Button::new("Receive a message")).clicked() {
                    samples.sent += 1;
                    samples.chat.push(Sample::new(
                        format!("x{}", samples.sent),
                        Some("Chloe Martin"),
                        minutes_ago(0),
                        "Photo please!",
                    ));
                }
                if ui.add(Button::new("Reset")).clicked() {
                    samples.chat = chat_samples();
                    samples.reply = None;
                }
            });
            caption(
                ui,
                &format!(
                    "Read up to: {}. {}",
                    samples.read.as_deref().unwrap_or("nothing yet"),
                    if samples.escape {
                        "Escape left the transcript."
                    } else {
                        "Tab into the feed and use the arrow keys, Enter and Escape."
                    }
                ),
            );
        },
    );
    section(
        ui,
        "History, unread and highlight",
        "Scroll to the top: older messages load after a short delay and the messages in view stay put. The unread bar jumps to the first unread message; Highlight scrolls a message to the middle and focuses it.",
        |ui| {
            if samples.loading.take(ui).is_some() {
                samples.older_left -= 1;
                let batch = samples.older_left;
                let older: Vec<Sample> = (0..10)
                    .map(|n| {
                        let who = Some(*cycled(&["Ben Okafor", "Chloe Martin", ME], n));
                        Sample::new(
                            format!("o{batch}-{n}"),
                            who,
                            minutes_ago(
                                800 - i64::try_from(batch).unwrap_or(0) * 100
                                    + i64::try_from(n).unwrap_or(0) * 6,
                            ),
                            format!("Older message {n} from batch {batch}."),
                        )
                    })
                    .collect();
                samples.history.splice(0..0, older);
            }
            ui.horizontal(|ui| {
                if ui.add(Button::new("Highlight message 12")).clicked() {
                    samples.highlight = Some("h12".to_owned());
                }
                if ui.add(Button::new("Highlight message 3")).clicked() {
                    samples.highlight = Some("h3".to_owned());
                }
            });
            ui.add_space(8.0);
            let (items, entries) = transcript_rows(&samples.history, Some("h18"));
            let history = &mut samples.history;
            let out = ChatTranscript::new("lab-history", &entries)
                .has_older(samples.older_left > 0)
                .loading_older(samples.loading.is_waiting())
                .first_unread(Some("h18"))
                .highlighted(samples.highlight.as_deref())
                .height(360.0)
                .show(ui, |ui, row| {
                    if let Some(item) = items.get(row.index) {
                        draw_row(ui, row, item, history);
                    }
                });
            if out.load_older && !samples.loading.is_waiting() {
                samples.loading = Later::due_in(ui, 1.0, ());
                ui.ctx().request_repaint();
            }
        },
    );
    section(
        ui,
        "Message states",
        "Streaming with a caret, an error with Retry, a stopped reply, delivery from sending to failed, deleted, edited, a plain reply, and the time in the footer or a tooltip.",
        |ui| {
            ui.set_max_width(560.0);
            ui.spacing_mut().item_spacing.y = 12.0;
            let _ = ChatMessage::new("m1")
                .author(ChatAuthor::new("Helper").status(PresenceStatus::Active))
                .time(minutes_ago(2))
                .now(NOW)
                .status(ChatStatus::Streaming)
                .streaming_caret(true)
                .show_text(ui, "Checking the oven temperatures for you");
            let failed = ChatMessage::new("m2")
                .author(ChatAuthor::new("Helper"))
                .time(minutes_ago(3))
                .now(NOW)
                .status(ChatStatus::Error)
                .error(Some("The reply could not be finished."))
                .retry(true)
                .show_text(ui, "The first rise usually takes");
            if failed.retry {
                samples.retried = true;
            }
            let _ = ChatMessage::new("m3")
                .author(ChatAuthor::new("Helper"))
                .time(minutes_ago(4))
                .now(NOW)
                .status(ChatStatus::Cancelled)
                .show_text(ui, "Here are five shaping methods: the first");
            for (n, delivery) in [
                ChatDelivery::Sending,
                ChatDelivery::Sent,
                ChatDelivery::Delivered,
                ChatDelivery::Read,
                ChatDelivery::Failed,
            ]
            .into_iter()
            .enumerate()
            {
                let out = ChatMessage::new(format!("d{n}"))
                    .origin(ChatOrigin::Sent)
                    .author(ChatAuthor::new(ME))
                    .show_avatar(false)
                    .show_author_name(false)
                    .time(minutes_ago(5))
                    .now(NOW)
                    .delivery(delivery)
                    .retry(true)
                    .time_placement(TimePlacement::None)
                    .show_text(ui, delivery.label());
                if out.retry {
                    samples.retried = true;
                }
            }
            let _ = ChatMessage::new("m4")
                .origin(ChatOrigin::Sent)
                .delivery(ChatDelivery::Sending)
                .delivery_presentation(DeliveryPresentation::Fade)
                .show_text(ui, "Faded while sending");
            let _ = ChatMessage::new("m5")
                .author(ChatAuthor::new("Ben Okafor"))
                .time(minutes_ago(9))
                .now(NOW)
                .deleted(true)
                .show_text(ui, "gone");
            let _ = ChatMessage::new("m6")
                .author(ChatAuthor::new("Chloe Martin"))
                .time(minutes_ago(11))
                .now(NOW)
                .edited(true)
                .time_placement(TimePlacement::Footer)
                .show_text(ui, "Edited, with the time in the footer: hover to see it.");
            let _ = ChatMessage::new("m7")
                .author(ChatAuthor::new("Helper"))
                .variant(ChatVariant::Plain)
                .time(minutes_ago(12))
                .now(NOW)
                .time_placement(TimePlacement::Tooltip)
                .show_text(ui, "A plain reply is text on the page and takes the whole width, as an assistant's answer does. Its time shows in a tooltip.");
            caption(
                ui,
                if samples.retried {
                    "Retry pressed."
                } else {
                    "Press Retry on a failed message."
                },
            );
        },
    );
    section(
        ui,
        "Conversation parts",
        "Date separators, the unread divider, typing indicators for one, two, three or more people and nobody, read receipts and quotes.",
        |ui| {
            ui.set_max_width(560.0);
            ui.spacing_mut().item_spacing.y = 12.0;
            ui.add(ChatDateSeparator::new(minutes_ago(0), NOW));
            ui.add(ChatDateSeparator::new(minutes_ago(24 * 60), NOW));
            ui.add(ChatDateSeparator::new("2025-11-29", NOW));
            ui.add(ChatUnreadDivider);
            ui.add(ChatTypingIndicator::new(["Ben"]));
            ui.add(ChatTypingIndicator::new(["Ben", "Chloe"]));
            ui.add(ChatTypingIndicator::new(["Ben", "Chloe", "Dev", "Eve"]));
            ui.add(ChatTypingIndicator::new(Vec::<String>::new()));
            ui.add(ChatReadReceipts::new(
                [
                    "Ben Okafor",
                    "Chloe Martin",
                    "Dev Patel",
                    "Eve Moreau",
                    "Finn Ito",
                ]
                .map(Avatar::new),
            ));
            let _ = ChatQuote::new("Ben Okafor", "Then shape it now and bake at noon.").show(ui);
            if ChatQuote::new("Chloe Martin", "Saving me a slice?")
                .pressable(true)
                .show(ui)
                .clicked()
            {
                log(ui, "Quote pressed.".to_owned());
            }
        },
    );
    section(
        ui,
        "Virtualized and embedded",
        "Five thousand messages with only those near the view drawn, and an empty, embedded transcript on a panel showing suggested questions.",
        |ui| {
            let items = &samples.long_items;
            let long = &mut samples.long;
            let entries = &samples.long_entries;
            let _ = ChatTranscript::new("lab-virtual", entries)
                .virtualized(true)
                .height(320.0)
                .show(ui, |ui, row| {
                    if let Some(item) = items.get(row.index) {
                        draw_row(ui, row, item, long);
                    }
                });
            ui.add_space(12.0);
            egui::Frame::new()
                .fill(rusty_theme::Theme::of(ui).surface())
                .corner_radius(8)
                .inner_margin(8)
                .show(ui, |ui| {
                    let none: Vec<TranscriptEntry> = Vec::new();
                    let _ = ChatTranscript::new("lab-empty", &none)
                        .presentation(TranscriptPresentation::Embedded)
                        .height(140.0)
                        .empty_state(|ui| {
                            caption(ui, "Ask anything. Try one of these:");
                            let _ = ui.add(Button::new("How long does dough rise?"));
                            let _ = ui.add(Button::new("What flour should I use?"));
                        })
                        .show(ui, |_, _| {});
                });
        },
    );
}

/// The message scroller samples' conversation and the reply being streamed.
#[derive(Debug)]
struct ScrollerSamples {
    /// (id, sent by the reader, text, streaming).
    rows: Vec<(String, bool, String, bool)>,
    next: usize,
    older: usize,
    jumped: Option<String>,
}

impl ScrollerSamples {
    fn new() -> Self {
        let rows = (0..6)
            .map(|n| {
                (
                    format!("m{n}"),
                    n % 2 == 0,
                    if n % 2 == 0 {
                        format!("Question {n}: what should the next step be?")
                    } else {
                        format!(
                            "Answer {n}: fold the dough, rest it twenty minutes, then shape it."
                        )
                    },
                    false,
                )
            })
            .collect();
        Self {
            rows,
            next: 6,
            older: 0,
            jumped: None,
        }
    }

    fn items(&self) -> Vec<ScrollerItem> {
        self.rows
            .iter()
            .map(|(id, mine, _, streaming)| {
                ScrollerItem::message(id.clone())
                    .scroll_anchor(*mine)
                    .streaming(*streaming)
            })
            .collect()
    }
}

/// One scroller row: a chat bubble, the reader's on the end side.
fn scroller_row(ui: &mut Ui, id: &str, mine: bool, text: &str, streaming: bool) {
    let mut message = ChatMessage::new(id)
        .origin(if mine {
            ChatOrigin::Sent
        } else {
            ChatOrigin::Received
        })
        .streaming_caret(true)
        .status(if streaming {
            ChatStatus::Streaming
        } else {
            ChatStatus::Complete
        });
    if !mine {
        message = message.author(ChatAuthor::new("Assistant"));
    }
    message.show_text(ui, text);
}

/// The message scroller lab.
pub fn message_scroller(ui: &mut Ui, state: &mut ConversationState) {
    let samples = state.scrollers.get_or_insert_with(ScrollerSamples::new);
    section(
        ui,
        "Prompt, streamed reply and history",
        "Anchor mode: Add prompt places the new prompt at the top of the view and the reply grows below it. Prepend history keeps the messages in view where they are. Scroll away and the jump buttons appear.",
        |ui| {
            ui.horizontal(|ui| {
                if ui
                    .add(Button::new("Prepend history"))
                    .clicked()
                {
                    samples.older += 1;
                    let batch = samples.older;
                    let older = (0..4).map(|n| {
                        (
                            format!("h{batch}-{n}"),
                            n % 2 == 0,
                            format!("Earlier message {n} of batch {batch}."),
                            false,
                        )
                    });
                    samples.rows.splice(0..0, older);
                }
                if ui
                    .add(Button::new("Add prompt"))
                    .clicked()
                {
                    let n = samples.next;
                    samples.next += 2;
                    samples.rows.push((
                        format!("m{n}"),
                        true,
                        format!("Question {n}: how long should it bake?"),
                        false,
                    ));
                    samples
                        .rows
                        .push((format!("m{}", n + 1), false, "Bake it".to_owned(), true));
                }
                if ui
                    .add(Button::new("Grow reply"))
                    .clicked()
                    && let Some(last) = samples.rows.last_mut()
                    && last.3
                {
                    last.2.push_str(
                        " for about forty minutes, with steam for the first twenty, then let the crust darken.",
                    );
                }
                if ui
                    .add(Button::new("Complete reply"))
                    .clicked()
                    && let Some(last) = samples.rows.last_mut()
                {
                    last.3 = false;
                }
            });
            ui.add_space(8.0);
            let items = samples.items();
            let rows = &samples.rows;
            let out = MessageScroller::new("lab-scroller", &items)
                .scroll_mode(ScrollerMode::Anchor)
                .label("Conversation")
                .height(360.0)
                .jump_button(ScrollerEdge::Start, None)
                .jump_button(ScrollerEdge::End, None)
                .show(ui, |ui, index| {
                    if let Some((id, mine, text, streaming)) = rows.get(index) {
                        scroller_row(ui, id, *mine, text, *streaming);
                    }
                });
            if let Some(edge) = out.jumped {
                samples.jumped = Some(format!("Jumped to the {edge:?}."));
            }
            caption(
                ui,
                samples.jumped.as_deref().unwrap_or(
                    "Tab into the scroller: arrows, Page Up/Down, Home and End scroll it.",
                ),
            );
        },
    );
    section(
        ui,
        "Opening position and scroll mode",
        "Each scroller opens at its default position (end, start or the last anchor) with no scroll mode, follow or anchor.",
        |ui| {
            let items = samples.items();
            let rows = &samples.rows;
            for (opening, name) in [
                (ScrollerOpening::End, "End"),
                (ScrollerOpening::Start, "Start"),
                (ScrollerOpening::LastAnchor, "Last anchor"),
            ] {
                ui.horizontal_top(|ui| {
                    for (mode, mode_name) in [
                        (ScrollerMode::None, "none"),
                        (ScrollerMode::Follow, "follow"),
                        (ScrollerMode::Anchor, "anchor"),
                    ] {
                        ui.vertical(|ui| {
                            ui.set_width(220.0);
                            caption(ui, &format!("{name}, {mode_name}"));
                            MessageScroller::new(("lab-matrix", name, mode_name), &items)
                                .scroll_mode(mode)
                                .default_position(opening)
                                .label(format!("{name}, {mode_name}"))
                                .height(144.0)
                                .show(ui, |ui, index| {
                                    if let Some((id, mine, text, streaming)) = rows.get(index) {
                                        scroller_row(ui, id, *mine, text, *streaming);
                                    }
                                });
                        });
                    }
                });
                ui.add_space(8.0);
            }
        },
    );
}

/// The message composer samples' drafts, modes and what they sent.
#[derive(Debug)]
struct ComposerSamples {
    sent: Vec<String>,
    reply: Later<()>,
    queued: Vec<String>,
    approval: String,
    search: bool,
    plan: bool,
    attachments: Vec<AttachmentData>,
    files: usize,
    paste_samples: bool,
    editing: Option<usize>,
    history: Vec<ComposerMessage>,
    event: Option<String>,
    disabled_draft: ComposerMessage,
    narrow_mode: String,
    follow_mode: String,
    wrapped_draft: ComposerMessage,
}

impl ComposerSamples {
    fn new() -> Self {
        Self {
            sent: Vec::new(),
            reply: Later::default(),
            queued: Vec::new(),
            approval: "ask".to_owned(),
            search: false,
            plan: false,
            attachments: vec![AttachmentData::new(
                "a1",
                "Starter notes.pdf",
                "application/pdf",
            )],
            files: 1,
            paste_samples: false,
            editing: None,
            history: vec![
                "Proof the dough overnight in the fridge.".into(),
                "Feed the starter twice before baking.".into(),
                "Shape it tight, seam side up.".into(),
            ],
            event: None,
            disabled_draft: "Waiting for the room to open".into(),
            narrow_mode: "fast".to_owned(),
            follow_mode: "deep".to_owned(),
            wrapped_draft: mention_draft(&[
                "Review ",
                "@first-board.layout",
                " and ",
                "@second-compute-module.layout",
                " together",
            ]),
        }
    }
}

/// A draft of plain runs and mention pills, alternating from a plain run.
fn mention_draft(parts: &[&str]) -> ComposerMessage {
    let mut message = ComposerMessage::plain("");
    for (index, part) in parts.iter().enumerate() {
        let start = message.text.len();
        message.text.push_str(part);
        if index % 2 == 1 {
            let label = part.trim_start_matches('@');
            let mut token = MessageToken::new(TokenKind::Mention, label, label);
            token.range = start..message.text.len();
            message.tokens.push(token);
        }
    }
    message
}

pub(crate) fn approval_options() -> Vec<ComposerOption> {
    vec![
        ComposerOption::new("ask", "Ask first")
            .glyph(Glyph::HandRaised)
            .description("Ask before every change."),
        ComposerOption::new("auto", "Auto edit")
            .glyph(Glyph::PencilSquare)
            .description("Make changes, then report."),
        ComposerOption::new("locked", "Read only")
            .glyph(Glyph::LockClosed)
            .disabled(true, Some("Not allowed in this room.")),
    ]
}

fn composer_sections(plan: bool) -> Vec<ComposerMenuSection> {
    vec![
        ComposerMenuSection::new(
            "add",
            "Add",
            vec![
                ComposerMenuItem::new("files", "Files")
                    .glyph(Glyph::PaperClip)
                    .description("From this device")
                    .action(ComposerAction::AttachFiles),
                ComposerMenuItem::new("snippet", "Recipe card")
                    .glyph(Glyph::Document)
                    .action(ComposerAction::InsertText(
                        "Recipe: country loaf, 75% hydration".to_owned(),
                    )),
                ComposerMenuItem::new("chef", "Mention the head baker")
                    .glyph(Glyph::Users)
                    .action(ComposerAction::InsertPill(MessageToken::new(
                        TokenKind::Mention,
                        "u1",
                        "Ben Okafor",
                    ))),
                ComposerMenuItem::new("more", "More sources")
                    .glyph(Glyph::Folder)
                    .items(vec![
                        ComposerMenuItem::new("notes", "Notebook"),
                        ComposerMenuItem::new("archive", "Archive")
                            .disabled(true, Some("Sign in to use the archive.")),
                    ]),
            ],
        ),
        ComposerMenuSection::new(
            "modes",
            "Modes",
            vec![
                ComposerMenuItem::new("plan", "Plan first")
                    .glyph(Glyph::ListBullet)
                    .description("Outline before answering")
                    .selected(plan),
            ],
        ),
    ]
}

/// The lab supplies a file list on demand so the same paste works without OS clipboard access.
pub(crate) fn sample_clipboard(ui: &mut Ui, enabled: &mut bool) -> fn() -> Vec<ChatFile> {
    ui.add(Switch::new(enabled, "Paste sample files instead of text"));
    if *enabled {
        || {
            vec![
                ChatFile::new("Notes.txt").media_type("text/plain"),
                ChatFile::new("Photos.zip").media_type("application/zip"),
            ]
        }
    } else {
        Vec::new
    }
}

/// The message composer lab.
pub fn message_composer(ui: &mut Ui, state: &mut ConversationState) {
    let samples = state.composers.get_or_insert_with(ComposerSamples::new);
    if samples.reply.take(ui).is_some() && !samples.queued.is_empty() {
        let next = samples.queued.remove(0);
        samples.sent.push(next);
        samples.reply = Later::due_in(ui, 4.0, ());
    }
    section(
        ui,
        "Assistant chat",
        "Enter sends and Shift+Enter breaks the line. Type @ or / for people and commands, which go in as pills; Backspace removes a pill whole, Ctrl+B and Ctrl+I wrap the selection in Markdown. While the reply runs (4 s), the button is Stop, Enter queues and Ctrl+Enter sends at once. The row holds the + menu, attach and emoji buttons, an approval select and a search toggle. Paste a screenshot or a copied picture to attach it: its thumbnail shows at once. Turn on sample files and paste text into the message box to attach two files while keeping your draft.",
        |ui| {
            let clipboard = sample_clipboard(ui, &mut samples.paste_samples);
            let options = approval_options();
            let sections = composer_sections(samples.plan);
            let pending = samples.reply.is_waiting();
            let attachments = samples.attachments.clone();
            let mut removed = None;
            let mut search = samples.search;
            let mut approval = samples.approval.clone();
            let mentions = lab_mentions();
            let commands = lab_commands();
            let out = MessageComposer::new("lab-chat")
                .placeholder("Ask about the bake, @ a person or / a command")
                .mentions(&mentions)
                .commands(&commands)
                .persist_key("lab-chat")
                .clipboard_files(clipboard)
                .pending(pending)
                .stoppable(true)
                .allows_pending_submit(true)
                .submit_now(true)
                .accepts_files(true)
                .width(560.0)
                .attachments(|ui| {
                    for data in &attachments {
                        let shown = Attachment::new(data).removes(true).show(ui);
                        if shown.events.removed {
                            removed = Some(data.id.clone());
                        }
                    }
                })
                .start_controls(|ui, controls| {
                    controls.menu(ui, &sections);
                    controls.attach(ui);
                    controls.emoji(ui);
                })
                .end_controls(|ui, controls| {
                    controls.select(ui, ComposerSelect::new("Approval", &options, &mut approval));
                    controls.toggle(
                        ui,
                        ComposerToggle::new("Search", &mut search).glyph(Glyph::GlobeAlt),
                    );
                })
                .show(ui);
            samples.search = search;
            samples.approval = approval;
            if let Some(id) = removed {
                samples.attachments.retain(|a| a.id != id);
            }
            if let Some(message) = out.submitted {
                let text = describe_message(&message);
                if pending {
                    samples.queued.push(text.clone());
                    samples.event = Some(format!("Queued: {text}"));
                } else {
                    samples.sent.push(text);
                    samples.reply = Later::due_in(ui, 4.0, ());
                    samples.event = Some("Sent; the reply runs for 4 s.".to_owned());
                }
                samples.attachments.clear();
            }
            if let Some(message) = out.submitted_now {
                samples.sent.push(describe_message(&message));
                samples.reply = Later::due_in(ui, 4.0, ());
                samples.event = Some("Stopped the reply and sent at once.".to_owned());
            }
            if out.stopped {
                samples.reply = Later::default();
                samples.event = Some("Stopped the reply.".to_owned());
            }
            if out.attach || !out.dropped.is_empty() {
                samples.files += 1;
                samples.attachments.push(AttachmentData::new(
                    format!("a{}", samples.files),
                    format!("Photo {}.jpg", samples.files),
                    "image/jpeg",
                ));
                samples.event = Some("Attached a file.".to_owned());
            }
            for file in out.pasted_files {
                samples.files += 1;
                samples
                    .attachments
                    .push(file.attachment(format!("a{}", samples.files)));
                samples.event = Some("Pasted files into the draft.".to_owned());
            }
            match out.menu {
                Some(ComposerMenuEvent::Toggled(id, on)) if id == "plan" => {
                    samples.plan = on;
                    samples.event = Some(format!("Plan first {}.", if on { "on" } else { "off" }));
                }
                Some(ComposerMenuEvent::Chosen(id)) => {
                    samples.event = Some(format!("Chose {id}."));
                }
                _ => {}
            }
            caption(
                ui,
                &format!(
                    "Sent {} \u{b7} queued {} \u{b7} approval {} \u{b7} search {} \u{b7} {}",
                    samples.sent.len(),
                    samples.queued.len(),
                    samples.approval,
                    if samples.search { "on" } else { "off" },
                    samples.event.as_deref().unwrap_or("Type a message.")
                ),
            );
            if let Some(last) = samples.sent.last() {
                caption(ui, &format!("Last sent: {last}"));
            }
        },
    );
    section(
        ui,
        "Edit, recall and states",
        "Up in the empty first composer recalls earlier messages and Down walks forward. In the second, Up edits the last message: Save or Enter keeps it, Cancel or Escape leaves. Below, a disabled composer and a pending one without Stop.",
        |ui| {
            let history = samples.history.clone();
            let out = MessageComposer::new("lab-recall")
                .placeholder("Press Up to recall")
                .history(&history)
                .width(560.0)
                .show(ui);
            if let Some(message) = out.submitted {
                samples.history.push(message);
            }
            ui.add_space(8.0);
            let editing = samples.editing;
            let mut composer = MessageComposer::new("lab-edit")
                .placeholder("Press Up to edit your last message")
                .edit_last(true)
                .width(560.0);
            if let Some(index) = editing
                && let Some(text) = samples.history.get(index).cloned()
            {
                composer = composer.edit(index, text).banner(|ui| {
                    ui.label("Editing your message");
                });
            }
            let out = composer.show(ui);
            if out.edit_last && !samples.history.is_empty() {
                samples.editing = Some(samples.history.len() - 1);
            }
            if let Some(message) = out.saved
                && let Some(index) = samples.editing.take()
                && let Some(slot) = samples.history.get_mut(index)
            {
                *slot = message;
            }
            if out.cancelled {
                samples.editing = None;
            }
            caption(
                ui,
                &format!(
                    "Last message: {}",
                    samples.history.last().map_or("none", |m| m.text.as_str())
                ),
            );
            ui.add_space(8.0);
            let _ = MessageComposer::new("lab-disabled")
                .value(&mut samples.disabled_draft)
                .enabled(false)
                .accepts_files(true)
                .width(560.0)
                .start_controls(|ui, controls| {
                    controls.attach(ui);
                    controls.emoji(ui);
                })
                .show(ui);
            ui.add_space(8.0);
            let _ = MessageComposer::new("lab-spinner")
                .placeholder("A reply is on its way")
                .pending(true)
                .width(560.0)
                .banner(|ui| {
                    ui.label("Replying to Ben Okafor: Photo please!");
                })
                .show(ui);
        },
    );
    section(
        ui,
        "Compact row",
        "When the row cannot hold its controls, the select and the toggle show their icons alone. This one is 260 points wide.",
        |ui| {
            let options = vec![
                ComposerOption::new("fast", "Fast answers").glyph(Glyph::Sparkles),
                ComposerOption::new("deep", "Deep answers").glyph(Glyph::BookOpen),
            ];
            let mut mode = samples.narrow_mode.clone();
            let mut plan = samples.plan;
            let out = MessageComposer::new("lab-narrow")
                .placeholder("Narrow")
                .width(260.0)
                .menu_sections(composer_sections(plan))
                .end_controls(|ui, controls| {
                    controls.select(ui, ComposerSelect::new("Mode", &options, &mut mode));
                    controls.toggle(
                        ui,
                        ComposerToggle::new("Plan first", &mut plan).glyph(Glyph::ListBullet),
                    );
                })
                .show(ui);
            samples.narrow_mode = mode;
            samples.plan = plan;
            if let Some(ComposerMenuEvent::Toggled(_, on)) = out.menu {
                samples.plan = on;
            }
            caption(
                ui,
                if out.compact {
                    "Compact: icons only."
                } else {
                    "Not compact."
                },
            );
        },
    );
    section(
        ui,
        "Compact row that follows its controls",
        "380 points wide: the long caption does not fit, so the row is compact; pick Quick and the row has room for its labels again, pick the long one and it turns compact again.",
        |ui| {
            let options = vec![
                ComposerOption::new("deep", "Detailed reasoning with every source checked twice")
                    .glyph(Glyph::BookOpen),
                ComposerOption::new("quick", "Quick").glyph(Glyph::Sparkles),
            ];
            let mut mode = samples.follow_mode.clone();
            let out = MessageComposer::new("lab-follow")
                .placeholder("Pick a mode")
                .width(380.0)
                .end_controls(|ui, controls| {
                    controls.select(ui, ComposerSelect::new("Mode", &options, &mut mode));
                })
                .show(ui);
            samples.follow_mode = mode;
            caption(
                ui,
                if out.compact {
                    "Compact: icons only."
                } else {
                    "Not compact."
                },
            );
        },
    );
    section(
        ui,
        "Wrapped pills",
        "A pill that does not fit on a row moves to the next row whole; its background stays on that row.",
        |ui| {
            let mentions = lab_mentions();
            let _ = MessageComposer::new("lab-wrapped-pills")
                .value(&mut samples.wrapped_draft)
                .mentions(&mentions)
                .width(330.0)
                .show(ui);
        },
    );
}

fn lab_mentions() -> Vec<ComposerSuggestion> {
    vec![
        ComposerSuggestion::new("u1", "Ben Okafor").description("Head baker"),
        ComposerSuggestion::new("u2", "Chloe Martin").description("Pastry"),
        ComposerSuggestion::new("u3", "Maria Santos").description("Front of house"),
    ]
}

fn lab_commands() -> Vec<ComposerSuggestion> {
    vec![
        ComposerSuggestion::new("summarize", "summarize").description("Sum up the thread"),
        ComposerSuggestion::new("schedule", "schedule").description("Plan the next bake"),
    ]
}

/// A sent message in words: its text and its pills.
fn describe_message(message: &ComposerMessage) -> String {
    if message.tokens.is_empty() {
        return message.text.clone();
    }
    let pills: Vec<String> = message
        .tokens
        .iter()
        .map(|t| format!("{:?} {}", t.kind, t.id))
        .collect();
    format!("{} [{}]", message.text, pills.join(", "))
}

/// The chat activity samples' progress.
#[derive(Debug)]
struct ActivitySamples {
    /// How far the simulated reply got: 0 reasoning, 1 running a command, 2 done.
    stage: u8,
    reasoning_choice: Option<bool>,
    plan: Vec<ChatPlanStep>,
    status: usize,
    writing: bool,
}

impl ActivitySamples {
    fn new() -> Self {
        Self {
            stage: 0,
            reasoning_choice: None,
            plan: vec![
                ChatPlanStep::new("p1", "Weigh the flour and water", PlanStepStatus::Done),
                ChatPlanStep::new("p2", "Mix and rest for an hour", PlanStepStatus::Done),
                ChatPlanStep::new("p3", "Fold the dough", PlanStepStatus::InProgress),
                ChatPlanStep::new("p4", "Shape the loaves", PlanStepStatus::Pending),
                ChatPlanStep::new("p5", "Dust with rye flour", PlanStepStatus::Skipped),
                ChatPlanStep::new("p6", "Bake with steam", PlanStepStatus::Pending),
            ],
            status: 0,
            writing: false,
        }
    }

    /// Moves the first unfinished plan step on: in progress to done, the next pending one in
    /// progress.
    fn advance_plan(&mut self) {
        if let Some(step) = self
            .plan
            .iter_mut()
            .find(|step| step.status == PlanStepStatus::InProgress)
        {
            step.status = PlanStepStatus::Done;
        }
        if let Some(step) = self
            .plan
            .iter_mut()
            .find(|step| step.status == PlanStepStatus::Pending)
        {
            step.status = PlanStepStatus::InProgress;
        }
    }
}

const REASONING: &str = "The reader wants a **crisper crust**. Two levers matter most:\n\n1. Steam in the first twenty minutes keeps the surface soft so it can expand.\n2. A longer bake without steam afterwards dries and darkens the crust.\n\nI should check the oven's top temperature before suggesting times.";

const STATUS_TEXTS: [&str; 3] = [
    "Searching recipes\u{2026}",
    "Comparing baking times\u{2026}",
    "Checking oven temperatures\u{2026}",
];

/// Reasoning, groups of steps, a plan and the status line.
pub fn chat_activity(ui: &mut Ui, state: &mut ConversationState) {
    let samples = state.activity.get_or_insert_with(ActivitySamples::new);
    section(
        ui,
        "Reasoning",
        "Streaming reasoning is open, labelled by its title and shimmering; complete reasoning collapses to how long it took. Simulate moves the reply on; press the trigger to choose for yourself.",
        |ui| {
            ui.horizontal(|ui| {
                if ui.add(Button::new("Simulate")).clicked() {
                    samples.stage = (samples.stage + 1) % 3;
                }
                if ui.add(Button::new("Forget choice")).clicked() {
                    samples.reasoning_choice = None;
                }
            });
            ui.add_space(8.0);
            let streaming = samples.stage == 0;
            ChatReasoning::new("live", REASONING)
                .status(if streaming {
                    ReasoningStatus::Streaming
                } else {
                    ReasoningStatus::Complete
                })
                .title(Some("Weighing steam against bake time"))
                .duration_ms(Some(4_200))
                .expanded(&mut samples.reasoning_choice)
                .show(ui);
            ui.add_space(8.0);
            ChatReasoning::new("long", REASONING)
                .status(ReasoningStatus::Complete)
                .duration_ms(Some(65_000))
                .show(ui);
            ui.add_space(8.0);
            ChatReasoning::new("plain", "Plain text keeps **these stars** as written.")
                .status(ReasoningStatus::Complete)
                .format(ReasoningFormat::Plain)
                .default_expanded(true)
                .show(ui);
        },
    );
    section(
        ui,
        "Groups of steps",
        "A running group is open, labelled by what it does now; once the run ends it sums up its tool calls by kind, led by the first kind's glyph.",
        |ui| {
            let running = samples.stage < 2;
            let actions = [
                StepsAction {
                    kind: ChatToolKind::Read,
                    count: 2,
                },
                StepsAction {
                    kind: ChatToolKind::Command,
                    count: 1,
                },
            ];
            ChatSteps::new("live")
                .running(running)
                .title((samples.stage == 1).then_some("Running the oven check"))
                .actions(&actions)
                .show(ui, |ui| {
                    ui.label("Read recipes/sourdough.md");
                    ui.label("Read notes/oven.txt");
                    if samples.stage >= 1 {
                        ui.label("Ran oven --max-temperature");
                    }
                });
            ui.add_space(8.0);
            let edits = [StepsAction {
                kind: ChatToolKind::Edit,
                count: 3,
            }];
            ChatSteps::new("edits").actions(&edits).show(ui, |ui| {
                ui.label("Edited three recipe cards.");
            });
            ui.add_space(8.0);
            ChatSteps::new("timed")
                .duration_ms(Some(12_400))
                .show(ui, |ui| {
                    ui.label("Reasoned without calling a tool.");
                });
        },
    );
    section(
        ui,
        "Plan",
        "Each step shows its status; the current one has a spinner. Advance moves the plan on, and the changes are announced together at most every two seconds.",
        |ui| {
            if ui.add(Button::new("Advance")).clicked() {
                samples.advance_plan();
            }
            ui.add_space(8.0);
            ChatPlan::new("bake", &samples.plan)
                .title(Some("Bake a sourdough loaf"))
                .show(ui);
        },
    );
    section(
        ui,
        "Status line",
        "What the assistant does now, shimmering. While it writes, only the busy indicator shows.",
        |ui| {
            ui.horizontal(|ui| {
                if ui.add(Button::new("Next status")).clicked() {
                    samples.status = (samples.status + 1) % STATUS_TEXTS.len();
                }
                ui.add(Switch::new(&mut samples.writing, "Writing"));
            });
            ui.add_space(8.0);
            ChatStatusLine::new("live")
                .text(Some(*cycled(&STATUS_TEXTS, samples.status)))
                .activity(if samples.writing {
                    StatusLineActivity::Writing
                } else {
                    StatusLineActivity::Thinking
                })
                .show(ui);
            ui.add_space(8.0);
            ChatStatusLine::new("icon")
                .icon(StatusLineIcon::Glyph(Glyph::Sparkles))
                .show(ui);
        },
    );
}

/// The tool call samples' calls.
#[derive(Debug)]
struct ToolSamples {
    calls: Vec<ToolCallData>,
    rows: Vec<ToolCallData>,
}

fn tool_call(
    id: &str,
    name: &str,
    kind: ChatToolKind,
    status: ToolCallStatus,
    target: Option<&str>,
) -> ToolCallData {
    ToolCallData {
        kind,
        status,
        target: target.map(str::to_owned),
        ..ToolCallData::new(id, name)
    }
}

impl ToolSamples {
    fn new() -> Self {
        let mut search = tool_call(
            "c1",
            "search_recipes",
            ChatToolKind::Search,
            ToolCallStatus::Succeeded,
            None,
        );
        search.args = Some(r#"{"query":"sourdough","limit":3,"ratio":1.0}"#.to_owned());
        search.result = Some(
            r#"[{"title":"Country loaf","minutes":45},{"title":"Rye loaf","minutes":50}]"#
                .to_owned(),
        );
        search.duration_ms = Some(1_240);
        search.approval = Some(ToolApproval {
            auto_approved: true,
            ..ToolApproval::default()
        });
        let mut ask = tool_call(
            "c2",
            "set_oven_temperature",
            ChatToolKind::Other,
            ToolCallStatus::ApprovalRequested,
            None,
        );
        ask.args = Some(r#"{"celsius":250,"steam":true}"#.to_owned());
        ask.approval = Some(ToolApproval {
            scope_label: Some("this conversation".to_owned()),
            ..ToolApproval::default()
        });
        let mut running = tool_call(
            "c3",
            "fetchPage",
            ChatToolKind::Fetch,
            ToolCallStatus::Running,
            Some("example.org/bread"),
        );
        running.duration_ms = Some(350);
        let mut failed = tool_call(
            "c4",
            "read_file",
            ChatToolKind::Read,
            ToolCallStatus::Failed,
            Some("notes/oven.txt"),
        );
        failed.error = Some("The file does not exist.".to_owned());
        failed.duration_ms = Some(80);
        let mut denied = tool_call(
            "c5",
            "delete_recipe",
            ChatToolKind::Other,
            ToolCallStatus::Denied,
            None,
        );
        denied.approval = Some(ToolApproval {
            decision: Some(ApprovalDecision::Denied),
            reason: Some("Keep it for now".to_owned()),
            ..ToolApproval::default()
        });
        let mut weather = tool_call(
            "c6",
            "get_forecast",
            ChatToolKind::Other,
            ToolCallStatus::Succeeded,
            None,
        );
        weather.source = Some("Weather".to_owned());
        let rows = vec![
            {
                let mut call = tool_call(
                    "r1",
                    "read_file",
                    ChatToolKind::Read,
                    ToolCallStatus::Succeeded,
                    Some("recipes/sourdough.md"),
                );
                call.args = Some(r#"{"path":"recipes/sourdough.md"}"#.to_owned());
                call.result = Some("Mix, rest, fold, shape, bake.".to_owned());
                call.duration_ms = Some(120);
                call
            },
            tool_call(
                "r2",
                "run_command",
                ChatToolKind::Command,
                ToolCallStatus::Running,
                Some("oven --max-temperature"),
            ),
            tool_call(
                "r3",
                "edit_file",
                ChatToolKind::Edit,
                ToolCallStatus::Running,
                Some("recipes/sourdough.md"),
            ),
            tool_call(
                "r4",
                "edit_file",
                ChatToolKind::Edit,
                ToolCallStatus::Pending,
                Some("recipes/rye.md"),
            ),
        ];
        Self {
            calls: vec![search, ask, running, failed, denied, weather],
            rows,
        }
    }
}

/// Tool calls: each status, approvals, a custom body and rows among steps.
pub fn chat_tool_call(ui: &mut Ui, state: &mut ConversationState) {
    let samples = state.tools.get_or_insert_with(ToolSamples::new);
    section(
        ui,
        "Cards",
        "A finished call opens to its arguments and result; a call that asks for approval is open with Approve, Deny (with a reason) and Always allow. Ctrl+Enter approves and Escape moves to Deny while focus is in the card.",
        |ui| {
            if ui.add(Button::new("Reset")).clicked() {
                *samples = ToolSamples::new();
            }
            ui.add_space(8.0);
            for index in 0..samples.calls.len() {
                let Some(call) = samples.calls.get(index).cloned() else {
                    continue;
                };
                let mut tool = ChatToolCall::new(&call)
                    .approvable(true)
                    .deniable(true)
                    .always_allowable(true);
                if call.id == "c6" {
                    tool = tool.default_expanded(true).body(|ui| {
                        ui.label("Tomorrow: 18\u{b0}, light rain in the afternoon.");
                    });
                }
                let response = tool.show(ui);
                let decision = if response.approved {
                    Some((ApprovalDecision::Approved, None, ToolCallStatus::Running))
                } else if let Some(denial) = response.denied {
                    Some((
                        ApprovalDecision::Denied,
                        denial.reason,
                        ToolCallStatus::Denied,
                    ))
                } else if response.always_allowed {
                    Some((ApprovalDecision::Always, None, ToolCallStatus::Running))
                } else {
                    None
                };
                if let Some((decision, reason, status)) = decision {
                    log(ui, format!("{}: {decision:?}", call.id));
                    let Some(call) = samples.calls.get_mut(index) else {
                        continue;
                    };
                    call.status = status;
                    if let Some(approval) = call.approval.as_mut() {
                        approval.decision = Some(decision);
                        approval.reason = reason;
                    }
                }
                ui.add_space(8.0);
            }
        },
    );
    section(
        ui,
        "Rows",
        "Among the steps of a reply each call is a quiet line: its kind's glyph, label and target, and a chevron. A finished call keeps its status for screen readers only.",
        |ui| {
            for call in &samples.rows {
                ChatToolCall::new(call)
                    .variant(ToolCallVariant::Row)
                    .show(ui);
                ui.add_space(2.0);
            }
        },
    );
}

/// The chat parts samples' messages and what the reader did.
#[derive(Debug)]
struct PartsSamples {
    answer: Vec<ChatPart>,
    reply: Vec<ChatPart>,
    work: Vec<ChatPart>,
    streaming: bool,
    expansion: ChatPartsExpansion,
}

fn sample_source(title: &str, site: &str, url: Option<&str>, snippet: &str) -> ChatSource {
    let source = ChatSource::new(title).site_name(site).snippet(snippet);
    match url {
        Some(url) => source.url(url),
        None => source,
    }
}

fn steps_call(
    id: &str,
    name: &str,
    kind: ChatToolKind,
    status: ToolCallStatus,
    target: &str,
) -> ChatPart {
    ChatPart::ToolCall(ChatToolCallPart {
        call: tool_call(id, name, kind, status, Some(target)),
        grouping: ToolGrouping::Auto,
        default_expanded: None,
    })
}

impl PartsSamples {
    fn new() -> Self {
        let answer = vec![
            ChatPart::Text(ChatTextPart {
                text: "A rye starter wants a **warmer** spot than wheat [1], and feeding it twice a day keeps it lively [2, 3]. Ask @Ana before moving the jars. The times are in [the feeding log](#record).".to_owned(),
                tokens: vec![{
                    let mut token = MessageToken::new(TokenKind::Mention, "ana", "Ana Ruiz");
                    token.range = 109..113;
                    token
                }],
                ..ChatTextPart::default()
            }),
            ChatPart::Sources(ChatSourcesPart {
                id: Some("s1".to_owned()),
                sources: vec![
                    sample_source("Keeping a rye starter", "Bakers' notes", Some("https://example.com/rye-starter"), "Rye ferments fastest between 26 and 28 degrees, so keep the jar somewhere warm."),
                    sample_source("Feeding schedules", "Kitchen almanac", Some("https://example.org/feeding"), "Two feeds a day, twelve hours apart, keep most starters at their peak."),
                ],
            }),
            ChatPart::Sources(ChatSourcesPart {
                id: None,
                sources: vec![sample_source("Field journal, week 12", "Shared notebook", None, "Fed at 8 and 20; doubled by morning.")],
            }),
        ];
        let reply = vec![
            ChatPart::Reasoning(ChatReasoningPart {
                id: "r1".to_owned(),
                text: "The recipe lives in two files; read both before editing.".to_owned(),
                title: None,
                status: ReasoningStatus::Complete,
                duration_ms: Some(3_000),
                format: ReasoningFormat::Markdown,
            }),
            steps_call(
                "p1",
                "read_file",
                ChatToolKind::Read,
                ToolCallStatus::Succeeded,
                "recipes/rye.md",
            ),
            steps_call(
                "p2",
                "edit_file",
                ChatToolKind::Edit,
                ToolCallStatus::Succeeded,
                "recipes/rye.md",
            ),
            ChatPart::text("I lowered the hydration to 75%:"),
            ChatPart::Diff(ChatDiffPart {
                id: Some("d1".to_owned()),
                title: Some("recipes/rye.md".to_owned()),
                old_text: "Flour 500 g\nWater 400 g\nSalt 10 g\n".to_owned(),
                new_text: "Flour 500 g\nWater 375 g\nSalt 10 g\n".to_owned(),
            }),
            ChatPart::text("Preheat with this, then bake:\n\n```sh\noven --preheat 250\n```"),
            ChatPart::Code(ChatCodePart {
                id: Some("k1".to_owned()),
                code: "$ oven --status\nPreheating: 180 of 250 degrees".to_owned(),
                title: Some("Oven".to_owned()),
                variant: CodeBlockVariant::Terminal,
                ..ChatCodePart::default()
            }),
            ChatPart::Files(ChatFilesPart {
                id: Some("f1".to_owned()),
                attachments: vec![
                    AttachmentData {
                        id: "a1".to_owned(),
                        name: "rye-loaf.pdf".to_owned(),
                        media_type: "application/pdf".to_owned(),
                        size: Some(182_000),
                        ..AttachmentData::default()
                    },
                    AttachmentData {
                        id: "a2".to_owned(),
                        name: "crumb.png".to_owned(),
                        media_type: "image/png".to_owned(),
                        error: Some("Upload failed".to_owned()),
                        ..AttachmentData::default()
                    },
                ],
            }),
            ChatPart::Text(ChatTextPart {
                text: "Plain text keeps its breaks:\nrun /bake when ready.".to_owned(),
                format: Some(ChatTextFormat::Plain),
                tokens: vec![{
                    let mut token = MessageToken::new(TokenKind::Command, "bake", "bake");
                    token.range = 33..38;
                    token
                }],
                ..ChatTextPart::default()
            }),
        ];
        let mut ask = tool_call(
            "w2",
            "delete_recipe",
            ChatToolKind::Other,
            ToolCallStatus::ApprovalRequested,
            Some("recipes/old-rye.md"),
        );
        ask.approval = Some(ToolApproval {
            scope_label: Some("this conversation".to_owned()),
            ..ToolApproval::default()
        });
        let work = vec![
            steps_call(
                "w1",
                "search_recipes",
                ChatToolKind::Search,
                ToolCallStatus::Succeeded,
                "rye",
            ),
            ChatPart::ToolCall(ChatToolCallPart {
                call: ask,
                grouping: ToolGrouping::Auto,
                default_expanded: None,
            }),
            ChatPart::text("Waiting for your go-ahead before I delete the old recipe."),
            ChatPart::Reasoning(ChatReasoningPart {
                id: "w3".to_owned(),
                text: "Next, check the oven schedule.".to_owned(),
                title: Some("Checking the oven".to_owned()),
                status: ReasoningStatus::Streaming,
                duration_ms: None,
                format: ReasoningFormat::Markdown,
            }),
            steps_call(
                "w4",
                "run_command",
                ChatToolKind::Command,
                ToolCallStatus::Running,
                "oven --schedule",
            ),
        ];
        Self {
            answer,
            reply,
            work,
            streaming: true,
            expansion: ChatPartsExpansion::default(),
        }
    }
}

/// Records what a message's parts reported.
fn record_parts(ui: &Ui, message: &str, response: &ChatPartsResponse) {
    if let Some(target) = &response.approved {
        log(ui, format!("{message}: approved {}", target.part_id));
    }
    if let Some((target, denial)) = &response.denied {
        log(
            ui,
            format!("{message}: denied {} ({:?})", target.part_id, denial.reason),
        );
    }
    if let Some(target) = &response.always_allowed {
        log(ui, format!("{message}: always allowed {}", target.part_id));
    }
    if let Some(id) = &response.retried_attachment {
        log(ui, format!("{message}: retry {id}"));
    }
    if let Some(applied) = &response.applied_code {
        log(ui, format!("{message}: apply {:?}", applied.code));
    }
    if let Some(link) = &response.clicked_link {
        log(ui, format!("{message}: followed {link}"));
    }
}

/// A message's parts: text with citations, pills and code, groups of steps, sources, files,
/// code, diffs and approvals.
/// The math section's reply.
const MATH_REPLY: &str = "A circle of radius $r$ has area $A = \\pi r^2$, so doubling $r$ gives $4A$. Tiles cost $3 each.\n\n$$\\sum_{k=1}^{n} k = \\frac{n(n+1)}{2}$$\n\nIn code, `$x$` stays as written.";

pub fn chat_parts(ui: &mut Ui, state: &mut ConversationState) {
    let samples = state.parts.get_or_insert_with(PartsSamples::new);
    section(
        ui,
        "Answer with sources",
        "Markers cite the message's sources in order across its sources parts; rest on one or reach it with Tab to preview it. A source without an address opens its card on a press. Mentions draw as pills.",
        |ui| {
            let parts = samples.answer.clone();
            let response = ChatParts::new("answer", &parts).show(ui);
            record_parts(ui, "answer", &response);
        },
    );
    section(
        ui,
        "Math",
        "Markdown messages typeset $…$ inline and $$…$$ on a line of their own, as comments do; prices such as $3 and code stay text. The second reply turns math off, which keeps the dollars as written.",
        |ui| {
            let parts = [ChatPart::Text(ChatTextPart {
                text: MATH_REPLY.to_owned(),
                ..ChatTextPart::default()
            })];
            let _ = ChatParts::new("math", &parts).show(ui);
            ui.add_space(12.0);
            caption(ui, "Math off");
            let _ = ChatParts::new("math-off", &parts).math(false).show(ui);
        },
    );
    crate::reference_lab::reference_links(ui, &mut state.reference_opened);
    crate::reference_lab::reference_text_flow(ui, &mut state.reference_opened);
    crate::reference_lab::reference_link_text(ui, &mut state.reference_opened);
    let samples = state.parts.get_or_insert_with(PartsSamples::new);
    section(
        ui,
        "Finished reply",
        "Reasoning and tool calls fold into a group summed up by its calls; text, a diff, code with Apply, terminal output, files with Retry and plain text with a command pill follow.",
        |ui| {
            let parts = samples.reply.clone();
            let response = ChatParts::new("reply", &parts)
                .apply_code(None)
                .retries_attachments(true)
                .show(ui);
            record_parts(ui, "reply", &response);
        },
    );
    section(
        ui,
        "Reply at work",
        "A group whose call asks for approval opens; the group at the end of a streaming reply runs. Decisions go to the host, which updates the parts.",
        |ui| {
            ui.horizontal(|ui| {
                ui.add(Switch::new(&mut samples.streaming, "Streaming"));
                if ui.add(Button::new("Reset")).clicked() {
                    *samples = PartsSamples::new();
                }
            });
            ui.add_space(8.0);
            let parts = samples.work.clone();
            let response = ChatParts::new("work", &parts)
                .streaming(samples.streaming)
                .approvable(true)
                .deniable(true)
                .always_allowable(true)
                .expansion(&mut samples.expansion)
                .show(ui);
            record_parts(ui, "work", &response);
            let decision = if response.approved.is_some() {
                Some((ApprovalDecision::Approved, ToolCallStatus::Running))
            } else if response.denied.is_some() {
                Some((ApprovalDecision::Denied, ToolCallStatus::Denied))
            } else if response.always_allowed.is_some() {
                Some((ApprovalDecision::Always, ToolCallStatus::Running))
            } else {
                None
            };
            if let Some((decision, status)) = decision {
                for part in &mut samples.work {
                    if let ChatPart::ToolCall(call) = part
                        && call.call.id == "w2"
                    {
                        call.call.status = status;
                        if let Some(approval) = call.call.approval.as_mut() {
                            approval.decision = Some(decision);
                        }
                    }
                }
            }
        },
    );
}

/// The question samples' cards and the host's handling of them.
#[derive(Debug)]
struct QuestionSamples {
    cards: Vec<ChatQuestionData>,
    /// The long and Markdown-heavy questions: pending, answered and dismissed.
    long: Vec<ChatQuestionData>,
    /// A card's answers being "sent": its index, the answers and when they arrive.
    sending: Option<(usize, Vec<ChatQuestionAnswer>, f64)>,
    fail_next: bool,
    failed: Option<usize>,
}

impl QuestionSamples {
    fn new() -> Self {
        let plan = ChatQuestionData {
            id: "plan".to_owned(),
            questions: vec![
                ChatQuestionItem {
                    header: Some("Flour".to_owned()),
                    options: vec![
                        ChatQuestionOption::new("rye", "Rye")
                            .description("Dense crumb, *tangy* flavour.")
                            .preview("**Rye loaf**\n\n- 500 g rye flour\n- 400 g water\n- Bake 50 min"),
                        ChatQuestionOption::new("wheat", "Wheat")
                            .description("Open crumb and a crisp crust.")
                            .recommended(true)
                            .preview("**Wheat loaf**\n\n- 500 g bread flour\n- 350 g water\n- Bake 40 min"),
                        ChatQuestionOption::new("spelt", "Spelt"),
                    ],
                    allows_other: true,
                    ..ChatQuestionItem::new(
                        "flour",
                        "Which flour should the loaf use?\n\nThe starter is fed with rye, so either works.",
                        QuestionSelection::Single,
                    )
                },
                ChatQuestionItem {
                    header: Some("Extras".to_owned()),
                    options: vec![
                        ChatQuestionOption::new("seeds", "Seeds"),
                        ChatQuestionOption::new("olives", "Olives"),
                        ChatQuestionOption::new("herbs", "Herbs"),
                    ],
                    ..ChatQuestionItem::new("extras", "Add anything to the dough?", QuestionSelection::Multiple)
                },
                ChatQuestionItem::new("when", "When should it be ready?", QuestionSelection::None),
            ],
            status: ChatQuestionStatus::Pending,
            answers: Vec::new(),
        };
        let answered = ChatQuestionData {
            id: "answered".to_owned(),
            status: ChatQuestionStatus::Answered,
            answers: vec![
                ChatQuestionAnswer {
                    question_id: "flour".to_owned(),
                    option_ids: vec!["wheat".to_owned()],
                    other_text: None,
                },
                ChatQuestionAnswer {
                    question_id: "extras".to_owned(),
                    option_ids: vec!["seeds".to_owned(), "herbs".to_owned()],
                    other_text: None,
                },
            ],
            ..plan.clone()
        };
        let dismissed = ChatQuestionData {
            id: "dismissed".to_owned(),
            status: ChatQuestionStatus::Dismissed,
            ..plan.clone()
        };
        Self {
            cards: vec![plan, answered, dismissed],
            long: long_question_cards(),
            sending: None,
            fail_next: false,
            failed: None,
        }
    }
}

/// Questions an assistant often asks at length: a title over several lines, one that opens with a
/// heading and goes on with a table, a quote and code, and one that opens with a list, so the
/// whole list is its title: the second and third asked alone, then all three pending, answered
/// and dismissed.
fn long_question_cards() -> Vec<ChatQuestionData> {
    let questions = vec![
        ChatQuestionItem {
            header: Some("Conflicts".to_owned()),
            options: vec![
                ChatQuestionOption::new("both", "Keep both versions")
                    .description("Saves the second version as a copy beside the first.")
                    .recommended(true),
                ChatQuestionOption::new("latest", "Take the latest")
                    .description("Keeps the version saved last."),
                ChatQuestionOption::new("ask", "Ask me each time")
                    .description("Shows both when the note opens."),
            ],
            ..ChatQuestionItem::new(
                "long",
                "Before I change the import, should the notes that were edited on two devices while both were offline keep both versions side by side, take the one saved last, or wait for you to choose between them the next time you open the note?\n\nMost of the conflicts in the sample folder are small: a word or a line changed on each device.",
                QuestionSelection::Single,
            )
        },
        ChatQuestionItem {
            header: Some("Layout".to_owned()),
            options: vec![
                ChatQuestionOption::new("per-note", "One file per note").recommended(true),
                ChatQuestionOption::new("per-folder", "One file per folder"),
            ],
            ..ChatQuestionItem::new(
                "markdown",
                "## Which of these **storage layouts** should the notes folder use, given the sizes below and the way readers open their notes?\n\n| Layout | Files | Largest |\n| --- | ---: | ---: |\n| One file per note | 1,240 | `5 MB` |\n| One file per folder | 38 | `61 MB` |\n\n> Readers open one note at a time, and most notes are under `20 kB`.\n\n```json\n{ \"layout\": \"per-note\", \"index\": true }\n```\n\n- _Per note_ keeps each change small\n- _Per folder_ keeps the file count low",
                QuestionSelection::Single,
            )
        },
        ChatQuestionItem {
            header: Some("Steps".to_owned()),
            options: vec![
                ChatQuestionOption::new("first", "Do step 1"),
                ChatQuestionOption::new("second", "Do step 2"),
            ],
            ..ChatQuestionItem::new(
                "list",
                "1. Move the shared notes into the new folder and keep their history, links and comments as they are today\n2. Then remove the old folder from every device once each one has synced the move",
                QuestionSelection::Multiple,
            )
        },
    ];
    let answer = |question: &str, options: &[&str]| ChatQuestionAnswer {
        question_id: question.to_owned(),
        option_ids: options.iter().map(|&option| option.to_owned()).collect(),
        other_text: None,
    };
    let pending = ChatQuestionData {
        id: "long-pending".to_owned(),
        questions,
        status: ChatQuestionStatus::Pending,
        answers: Vec::new(),
    };
    let answered = ChatQuestionData {
        id: "long-answered".to_owned(),
        status: ChatQuestionStatus::Answered,
        answers: vec![
            answer("long", &["both"]),
            answer("markdown", &["per-note"]),
            answer("list", &["first", "second"]),
        ],
        ..pending.clone()
    };
    let dismissed = ChatQuestionData {
        id: "long-dismissed".to_owned(),
        status: ChatQuestionStatus::Dismissed,
        ..pending.clone()
    };
    // Each long question also asked alone, so the heading and the list show without a tab press.
    let alone = |index: usize| ChatQuestionData {
        id: format!("long-alone-{index}"),
        questions: pending.questions.get(index).cloned().into_iter().collect(),
        ..pending.clone()
    };
    vec![alone(1), alone(2), pending, answered, dismissed]
}

/// Cards of questions: choices with previews and Other, checkboxes, free text, tabs, and the
/// answered and dismissed summaries.
pub fn chat_question(ui: &mut Ui, state: &mut ConversationState) {
    let samples = state.questions.get_or_insert_with(QuestionSamples::new);
    let now = ui.input(|input| input.time);
    if let Some((index, answers, at)) = samples.sending.clone() {
        if now >= at {
            samples.sending = None;
            if std::mem::take(&mut samples.fail_next) {
                samples.failed = Some(index);
            } else if let Some(card) = samples.cards.get_mut(index) {
                card.status = ChatQuestionStatus::Answered;
                card.answers = answers;
            }
        } else {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_secs_f64(at - now));
        }
    }
    section(
        ui,
        "Asking",
        "Click a label to select its row. You can still select text in the question above it. Arrow keys move between options in a single choice. Focus or choose an option to see its preview. Other takes your own words. Enter in a field goes on. Submit waits a moment as a host would.",
        |ui| {
            ui.horizontal(|ui| {
                ui.add(Switch::new(
                    &mut samples.fail_next,
                    "Refuse the next request",
                ));
                if ui.add(Button::new("Reset")).clicked() {
                    *samples = QuestionSamples::new();
                }
            });
            ui.add_space(8.0);
            let Some(card) = samples.cards.first().cloned() else {
                return;
            };
            let request = if samples
                .sending
                .as_ref()
                .is_some_and(|(index, _, _)| *index == 0)
            {
                QuestionRequest::Pending
            } else if samples.failed == Some(0) {
                QuestionRequest::Failed(None)
            } else {
                QuestionRequest::Idle
            };
            let response = ChatQuestion::new(&card)
                .answerable(true)
                .dismissible(true)
                .request(request)
                .show(ui);
            if let Some(answers) = response.submitted {
                log(ui, format!("submitted {} answers", answers.len()));
                samples.failed = None;
                samples.sending = Some((0, answers, now + 1.2));
            }
            if response.dismissed {
                log(ui, "dismissed".to_owned());
                if let Some(card) = samples.cards.first_mut() {
                    card.status = ChatQuestionStatus::Dismissed;
                }
            }
        },
    );
    section(
        ui,
        "Answered and dismissed",
        "An answered card sums up each question's answer; a dismissed card keeps its first question and says so.",
        |ui| {
            for card in samples.cards.get(1..).unwrap_or_default() {
                let _ = ChatQuestion::new(card).show(ui);
                ui.add_space(12.0);
            }
        },
    );
    section(
        ui,
        "Long questions",
        "One that opens with a heading and goes on with a table, a quote and code, one that opens with a list, so the whole list is its title, and a title over several lines. Titles stay one step above the chat's text. Then all three behind tabs, in a narrow column, answered and dismissed.",
        |ui| {
            let [markdown, list, pending, settled @ ..] = samples.long.as_slice() else {
                return;
            };
            for card in [markdown, list, pending] {
                let response = ChatQuestion::new(card)
                    .answerable(true)
                    .dismissible(true)
                    .show(ui);
                if let Some(answers) = response.submitted {
                    log(ui, format!("submitted {} long answers", answers.len()));
                }
                ui.add_space(12.0);
            }
            ui.scope(|ui| {
                // A narrow column, as in a side panel.
                ui.set_max_width(360.0);
                let narrow = ChatQuestionData {
                    id: "long-narrow".to_owned(),
                    ..pending.clone()
                };
                let _ = ChatQuestion::new(&narrow).answerable(true).show(ui);
            });
            for card in settled {
                ui.add_space(12.0);
                let _ = ChatQuestion::new(card).show(ui);
            }
        },
    );
}

/// One message of the message actions lab.
#[derive(Debug, Clone)]
struct ActionMessage {
    id: &'static str,
    author: Option<&'static str>,
    sent: bool,
    text: String,
    reactions: Vec<ChatReaction>,
    edited: bool,
}

/// The message actions lab's messages and what happened.
#[derive(Debug)]
struct ActionSamples {
    assistant: Vec<ActionMessage>,
    people: Vec<ActionMessage>,
    slow_delete: bool,
    deleting: Option<(String, f64)>,
    rating: Option<ChatFeedbackRating>,
}

impl ActionSamples {
    fn new() -> Self {
        let message = |id, author, sent, text: &str| ActionMessage {
            id,
            author,
            sent,
            text: text.to_owned(),
            reactions: Vec::new(),
            edited: false,
        };
        let mut people = vec![
            message(
                "p1",
                Some("Ben Okafor"),
                false,
                "The starter doubled overnight. Shall we bake tomorrow morning?",
            ),
            message(
                "p2",
                Some("You"),
                true,
                "Yes, let's shape at eight and bake by ten.",
            ),
        ];
        let reactions = vec![
            ChatReaction::by("\u{1F44D}", ["chloe", "me"]),
            ChatReaction::by("\u{1F389}", ["chloe"]),
        ];
        if let Some(first) = people.first_mut() {
            first.reactions = reactions;
        }
        Self {
            assistant: vec![
                message("a1", Some("You"), true, "How long should the dough rest?"),
                message(
                    "a2",
                    Some("Assistant"),
                    false,
                    "Give it about four hours at room temperature, or overnight in the fridge for a deeper flavor.",
                ),
            ],
            people,
            slow_delete: true,
            deleting: None,
            rating: None,
        }
    }
}

/// A participant's name in the lab.
fn participant_name(id: &str) -> Option<String> {
    match id {
        "me" => Some("You".to_owned()),
        "chloe" => Some("Chloe Martin".to_owned()),
        "ben" => Some("Ben Okafor".to_owned()),
        _ => None,
    }
}

/// Draws one lab message with its actions bar, context menu and reactions.
fn action_message(
    ui: &mut Ui,
    message: &mut ActionMessage,
    assistant_chat: bool,
    delete_request: Submission,
) -> ChatMessageActionsResponse {
    let own = message.sent;
    let mut actions = ChatMessageActions::new(("lab-actions", message.id))
        .copy_text(&message.text)
        .reply(true)
        .size(Size::Xs);
    if assistant_chat {
        if !own {
            actions = actions.ratings(true).feedback_reasons([
                "Accurate",
                "Clear",
                "Too long",
                "Not what I asked",
            ]);
        }
    } else {
        actions = actions
            .react(true)
            .edit(own)
            .delete(own)
            .delete_request(delete_request);
    }
    let entries = chat_reaction_entries(&message.reactions, participant_name, "me");
    let mut toggled = None;
    let mut bar_out = None;
    let held = actions.is_open(ui.ctx());
    let origin = if own {
        ChatOrigin::Sent
    } else {
        ChatOrigin::Received
    };
    let mut chat_message = ChatMessage::new(message.id)
        .origin(origin)
        .time("2025-12-15T11:40:00Z")
        .now(NOW)
        .edited(message.edited)
        .actions_held(held)
        .actions(|ui| bar_out = Some(actions.bar(ui)));
    if assistant_chat && !own {
        chat_message = chat_message.variant(ChatVariant::Plain);
    }
    if let Some(author) = message.author {
        chat_message = chat_message.author(ChatAuthor::new(author));
    }
    if !entries.is_empty() {
        let list: &[Reaction] = &entries;
        chat_message = chat_message.reactions(|ui| {
            toggled = ReactionBar::new(list).toggles(true).show(ui).toggled;
        });
    }
    let text = message.text.clone();
    let shown = chat_message.show_text(ui, &text);
    let mut out = actions.menu(&shown.response);
    if let Some(bar) = bar_out {
        out.merge(bar);
    }
    let mut reacted = out.reacted.clone().map(|emoji| (emoji, true));
    if toggled.is_some() {
        reacted = toggled;
    }
    if let Some((emoji, on)) = reacted {
        let change = ChatReactionChange {
            emoji: emoji.clone(),
            participant_id: "me".to_owned(),
            reacted: on,
        };
        if let Some(next) = set_chat_reaction(&message.reactions, &change) {
            message.reactions = next;
        }
        log(
            ui,
            format!(
                "{} {emoji} on {}",
                if on { "reacted" } else { "took back" },
                message.id
            ),
        );
    }
    if out.copied {
        log(ui, format!("copied {}", message.id));
    }
    if out.replied {
        log(ui, format!("reply to {}", message.id));
    }
    if out.edited {
        log(ui, format!("edit {}", message.id));
    }
    if let Some(feedback) = &out.feedback {
        let rating = match feedback.rating {
            Some(ChatFeedbackRating::Up) => "good",
            Some(ChatFeedbackRating::Down) => "bad",
            None => "cleared",
        };
        let mut text = format!("rated {} {rating}", message.id);
        if !feedback.reasons.is_empty() {
            text = format!("{text} ({})", feedback.reasons.join(", "));
        }
        if let Some(comment) = &feedback.comment {
            text = format!("{text}: \"{comment}\"");
        }
        log(ui, text);
    }
    out
}

/// The chat message actions lab.
pub fn chat_message_actions(ui: &mut Ui, state: &mut ConversationState) {
    let samples = state.actions.get_or_insert_with(ActionSamples::new);
    let now = ui.input(|input| input.time);
    if let Some((id, at)) = samples.deleting.clone() {
        if now >= at {
            samples.deleting = None;
            samples.people.retain(|m| m.id != id);
            log(ui, format!("deleted {id}"));
        } else {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_secs_f64(at - now));
        }
    }
    section(
        ui,
        "Action bar",
        "The commands a message offers, as small icon buttons. A rating with reasons opens its details; choosing the same rating again clears it.",
        |ui| {
            let out = ChatMessageActions::new("lab-bar")
                .copy_text("Give it about four hours at room temperature.")
                .ratings(true)
                .feedback(samples.rating)
                .feedback_reasons(["Accurate", "Clear", "Too long"])
                .reply(true)
                .react(true)
                .edit(true)
                .delete(true)
                .show(ui);
            if let Some(feedback) = out.feedback {
                samples.rating = feedback.rating;
                log(
                    ui,
                    format!(
                        "bar rated {}",
                        match feedback.rating {
                            Some(ChatFeedbackRating::Up) => "good",
                            Some(ChatFeedbackRating::Down) => "bad",
                            None => "cleared",
                        }
                    ),
                );
            }
            for (fired, name) in [
                (out.copied, "copy"),
                (out.replied, "reply"),
                (out.edited, "edit"),
                (out.deleted, "delete"),
            ] {
                if fired {
                    log(ui, format!("bar {name}"));
                }
            }
            if let Some(emoji) = out.reacted {
                log(ui, format!("bar reacted {emoji}"));
            }
        },
    );
    section(
        ui,
        "An assistant chat",
        "Hover or focus a message for its bar; right-click it, or press Shift+F10 on it, for the same commands in a menu. Replies offer Copy, the ratings and Reply.",
        |ui| {
            ui.set_max_width(620.0);
            for message in &mut samples.assistant {
                action_message(ui, message, true, Submission::Idle);
                ui.add_space(16.0);
            }
        },
    );
    section(
        ui,
        "A chat between people",
        "Reply and React on every message; Edit and Delete on yours. Reactions name who reacted; Delete asks first and waits for the host.",
        |ui| {
            ui.set_max_width(620.0);
            ui.add(Switch::new(&mut samples.slow_delete, "Slow delete"));
            ui.add_space(8.0);
            let deleting = samples.deleting.as_ref().map(|(id, _)| id.clone());
            let mut confirmed = None;
            for message in &mut samples.people {
                let request = if deleting.as_deref() == Some(message.id) {
                    Submission::Pending
                } else {
                    Submission::Idle
                };
                let out = action_message(ui, message, false, request);
                if out.deleted {
                    confirmed = Some(message.id.to_owned());
                }
                ui.add_space(16.0);
            }
            if let Some(id) = confirmed {
                if samples.slow_delete {
                    samples.deleting = Some((id, now + 1.5));
                } else {
                    samples.people.retain(|m| m.id != id);
                    log(ui, format!("deleted {id}"));
                }
            }
            if ui.add(Button::new("Reset")).clicked() {
                *samples = ActionSamples::new();
            }
        },
    );
}

/// The model picker lab's choices.
#[derive(Debug, Default)]
struct PickerSamples {
    controlled: Option<String>,
    controlled_effort: Option<String>,
    disabled: bool,
    /// The order of the assistant-style pickers' parts, as an index into `PART_ORDERS`.
    order: usize,
    slider_order: usize,
    /// Whether the stepped slider's sparkles float.
    animate: bool,
}

/// Six effort steps for the slider, the top two with their own fills.
fn lab_stepped_efforts() -> Vec<ChatEffortOption> {
    vec![
        ChatEffortOption::new("light", "Light"),
        ChatEffortOption::new("medium", "Medium"),
        ChatEffortOption::new("high", "High"),
        ChatEffortOption::new("extra-high", "Extra High"),
        ChatEffortOption::new("max", "Max").slider_fill(ChatEffortSliderFill::Gradient),
        ChatEffortOption::new("ultra", "Ultra").slider_fill(ChatEffortSliderFill::Sparkles),
    ]
}

/// Host-named steps in the host's order, with fills on steps other than the last.
fn lab_custom_efforts() -> Vec<ChatEffortOption> {
    vec![
        ChatEffortOption::new("glance", "Glance"),
        ChatEffortOption::new("read", "Read").slider_fill(ChatEffortSliderFill::Gradient),
        ChatEffortOption::new("study", "Study").slider_fill(ChatEffortSliderFill::Sparkles),
        ChatEffortOption::new("review", "Review"),
    ]
}

/// The orders the lab offers for the menu's parts, named as the segmented choice shows them.
const PART_ORDERS: [(&str, [ChatModelPickerPart; 3]); 3] = {
    use ChatModelPickerPart::{Effort, Models, More};
    [
        ("models, effort, more", [Models, Effort, More]),
        ("effort, models, more", [Effort, Models, More]),
        ("more, models, effort", [More, Models, Effort]),
    ]
};

/// Info text the labs show at the head of the efforts and of the More models.
pub(crate) const LAB_EFFORT_INFO: &str =
    "More effort gives more thorough replies, but takes longer.";
pub(crate) const LAB_MORE_MODELS_INFO: &str = "Older and preview models.";

fn lab_models() -> Vec<ChatModelOption> {
    vec![
        ChatModelOption::new("swift", "Swift")
            .description("Quick answers to short questions")
            .glyph(Glyph::Play)
            .efforts(Vec::<String>::new()),
        ChatModelOption::new("balanced", "Balanced")
            .description("Everyday writing and analysis")
            .glyph(Glyph::Sparkles)
            .default_effort("medium"),
        ChatModelOption::new("deep", "Deep")
            .description("Long, careful problems")
            .glyph(Glyph::BookOpen)
            .chip(ChatModelChip::new("New").tone(Tone::Info))
            .efforts(["medium", "high"])
            .default_effort("high"),
        ChatModelOption::new("classic", "Classic")
            .glyph(Glyph::Clock)
            .group(ChatModelGroup::More)
            .disabled(true, Some("Retired last month")),
    ]
}

/// The chat lab's models, as ui-components' Chat lab lists them (`labModels`): no glyphs.
pub(crate) fn chat_lab_models() -> Vec<ChatModelOption> {
    vec![
        ChatModelOption::new("swift", "Swift")
            .description("Quick answers to everyday questions")
            .efforts(["low", "medium"])
            .default_effort("low"),
        ChatModelOption::new("balanced", "Balanced")
            .description("Thoughtful answers for most work")
            .default_effort("medium"),
        ChatModelOption::new("deep", "Deep")
            .description("Careful reasoning for hard problems")
            .chip(ChatModelChip::new("New").tone(Tone::Info))
            .efforts(["medium", "high"])
            .default_effort("high"),
        ChatModelOption::new("classic", "Classic")
            .description("Answers straight away, without reasoning")
            .group(ChatModelGroup::More)
            .efforts(Vec::<String>::new()),
        ChatModelOption::new("max", "Max")
            .chip(ChatModelChip::new("Preview").tone(Tone::Info))
            .group(ChatModelGroup::More)
            .disabled(true, Some("Not available in this workspace")),
    ]
}

pub(crate) fn lab_efforts() -> Vec<ChatEffortOption> {
    vec![
        ChatEffortOption::new("low", "Low").description("Fastest replies"),
        ChatEffortOption::new("medium", "Medium")
            .description("A balance of speed and depth")
            .chip(ChatModelChip::new("Recommended")),
        ChatEffortOption::new("high", "High")
            .description("Takes longer, thinks harder")
            .chip(
                ChatModelChip::new("2× usage")
                    .tone(Tone::Warning)
                    .glyph(Glyph::WarningTriangle),
            ),
    ]
}

/// A segmented choice of the parts' order.
fn order_choice(ui: &mut Ui, order: &mut usize) {
    ui.add(
        SegmentedChoice::new(
            order,
            PART_ORDERS
                .iter()
                .enumerate()
                .map(|(index, (name, _))| (index, *name)),
        )
        .size(Size::Sm),
    );
}

/// The chat model picker lab.
pub fn chat_model_picker(ui: &mut Ui, state: &mut ConversationState) {
    let samples = state.pickers.get_or_insert_with(|| PickerSamples {
        controlled: Some("deep".to_owned()),
        controlled_effort: Some("high".to_owned()),
        animate: true,
        ..PickerSamples::default()
    });
    let models = lab_models();
    let efforts = lab_efforts();
    section(
        ui,
        "In a composer",
        "The picker sits among the composer's controls. Its menu lists the models with their descriptions and chips, then the efforts the chosen model takes with theirs, then More models with an unavailable model and its reason. Choosing a model that does not take the effort moves it to the model's default.",
        |ui| {
            let mut changes = Vec::new();
            let disabled = samples.disabled;
            let _ = MessageComposer::new("lab-model-composer")
                .placeholder("Ask anything")
                .width(560.0)
                .enabled(!disabled)
                .end_controls(|ui, controls| {
                    let out = controls.model_picker(
                        ui,
                        ChatModelPicker::new("lab-composer-picker", &models)
                            .efforts(&efforts)
                            .default_model("balanced"),
                    );
                    changes.extend(out.model_changed.map(|m| format!("model {m}")));
                    changes.extend(out.effort_changed.map(|e| format!("effort {e}")));
                })
                .show(ui);
            ui.add(Switch::new(&mut samples.disabled, "Disable the composer"));
            for change in changes {
                log(ui, change);
            }
        },
    );
    section(
        ui,
        "Assistant style",
        "menu_style(Submenus), the default in an assistant chat: the common models come alone, then an Effort row showing the current effort, whose submenu leads with info text and lists the efforts with their chips, then More models. Change the order of the three parts with the control.",
        |ui| {
            order_choice(ui, &mut samples.order);
            let _ = ChatModelPicker::new("lab-submenus-picker", &models)
                .efforts(&efforts)
                .default_model("balanced")
                .menu_style(ChatModelMenuStyle::Submenus)
                .order(&cycled(&PART_ORDERS, samples.order).1)
                .effort_info(LAB_EFFORT_INFO)
                .more_models_info(LAB_MORE_MODELS_INFO)
                .show(ui);
        },
    );
    section(
        ui,
        "Effort slider",
        "effort_display(Slider): the effort is a slider with a step per effort the model takes, in the menu's popup, below the menu, or above it when the effort comes first. The arrow keys or a press on the track move it without closing the menu. Choose Swift, which takes no effort, and the slider goes.",
        |ui| {
            order_choice(ui, &mut samples.slider_order);
            let _ = ChatModelPicker::new("lab-slider-picker", &models)
                .efforts(&efforts)
                .default_model("balanced")
                .menu_style(ChatModelMenuStyle::Submenus)
                .effort_display(ChatEffortDisplay::Slider)
                .order(&cycled(&PART_ORDERS, samples.slider_order).1)
                .effort_info(LAB_EFFORT_INFO)
                .more_models_info(LAB_MORE_MODELS_INFO)
                .show(ui);
        },
    );
    section(
        ui,
        "Effort steps",
        "Six efforts, a dot at every step. Max sets slider_fill(Gradient), a blue-to-purple fill; Ultra sets slider_fill(Sparkles), the same gradient with sparkles floating in it and no dots. Turn Animate off (animated(false)) and the sparkles stay still, as they do when the host asks for reduced motion.",
        |ui| {
            ui.add(Switch::new(&mut samples.animate, "Animate"));
            let stepped = lab_stepped_efforts();
            let one = [ChatModelOption::new("balanced", "Balanced")
                .description("Thoughtful answers for most work")
                .default_effort("ultra")];
            let _ = ChatModelPicker::new("lab-stepped-picker", &one)
                .efforts(&stepped)
                .menu_style(ChatModelMenuStyle::Submenus)
                .effort_display(ChatEffortDisplay::Slider)
                .effort_info(LAB_EFFORT_INFO)
                .animated(samples.animate)
                .show(ui);
        },
    );
    section(
        ui,
        "Custom steps",
        "The host names the steps, sets how many there are and their order; any step may set a slider_fill. Here four steps, Read with the gradient and Study, the third, with sparkles.",
        |ui| {
            let custom = lab_custom_efforts();
            let one = [ChatModelOption::new("balanced", "Balanced")
                .description("Thoughtful answers for most work")
                .default_effort("study")];
            let _ = ChatModelPicker::new("lab-custom-steps-picker", &one)
                .efforts(&custom)
                .menu_style(ChatModelMenuStyle::Submenus)
                .effort_display(ChatEffortDisplay::Slider)
                .effort_info(LAB_EFFORT_INFO)
                .animated(samples.animate)
                .show(ui);
        },
    );
    section(
        ui,
        "Narrow composer",
        "While the composer row is compact, the picker shows the model's icon alone.",
        |ui| {
            let _ = MessageComposer::new("lab-model-narrow")
                .placeholder("Narrow")
                .width(150.0)
                .end_controls(|ui, controls| {
                    let _ = controls.model_picker(
                        ui,
                        ChatModelPicker::new("lab-narrow-picker", &models)
                            .efforts(&efforts)
                            .default_model("deep"),
                    );
                })
                .show(ui);
        },
    );
    section(
        ui,
        "Controlled",
        "The host holds the model and effort and passes them back; a model switch moves the effort once the host commits the model.",
        |ui| {
            let out = ChatModelPicker::new("lab-controlled", &models)
                .efforts(&efforts)
                .model(samples.controlled.as_deref())
                .effort(samples.controlled_effort.as_deref())
                .show(ui);
            if let Some(model) = out.model_changed {
                log(ui, format!("host model {model}"));
                samples.controlled = Some(model);
            }
            if let Some(effort) = out.effort_changed {
                log(ui, format!("host effort {effort}"));
                samples.controlled_effort = Some(effort);
            }
            caption(
                ui,
                &format!(
                    "Host holds: {} / {}",
                    samples.controlled.as_deref().unwrap_or("none"),
                    samples.controlled_effort.as_deref().unwrap_or("none")
                ),
            );
        },
    );
}

/// The streamed reply sample: a scripted stream folded one event at a time.
#[derive(Debug)]
pub(crate) struct StreamSamples {
    script: Vec<ChatStreamEvent>,
    at: usize,
    reply: ChatMessageData,
    finished: ChatMessageData,
    playing: bool,
    next_at: f64,
    expansion: ChatPartsExpansion,
    refused: Option<String>,
}

/// The id of the call in the script that asks for approval.
const STREAM_APPROVAL: &str = "save";

impl StreamSamples {
    #[expect(
        clippy::expect_used,
        reason = "the scripted stream never changes an approved call"
    )]
    fn new() -> Self {
        let script = stream_script();
        let mut finished = stream_reply();
        for event in &script {
            reduce_chat_stream(&mut finished, event, &stream_context())
                .expect("the scripted stream never changes an approved call");
        }
        // The finished sample's reader approved the call, which then succeeded.
        approve_stream_call(
            &mut finished,
            ApprovalDecision::Approved,
            ToolCallStatus::Succeeded,
        );
        let mut samples = Self {
            script,
            at: 0,
            reply: stream_reply(),
            finished,
            playing: false,
            next_at: 0.0,
            expansion: ChatPartsExpansion::default(),
            refused: None,
        };
        // Starts paused at the approval request, so the page opens on a reply at work.
        while samples.at < samples.script.len() && !samples.waits() {
            samples.step();
        }
        samples
    }

    /// Whether the reply waits for the reader's decision.
    fn waits(&self) -> bool {
        self.reply.parts.iter().any(|part| {
            matches!(part, ChatPart::ToolCall(call)
                if call.call.status == ToolCallStatus::ApprovalRequested)
        })
    }

    /// Folds the next event.
    fn step(&mut self) {
        let Some(event) = self.script.get(self.at) else {
            return;
        };
        if let Err(error) = reduce_chat_stream(&mut self.reply, event, &stream_context()) {
            self.refused = Some(error.to_string());
        }
        self.at += 1;
    }
}

fn stream_reply() -> ChatMessageData {
    ChatMessageData::streaming_reply("reply", "assistant", "2026-03-02T10:00:00Z")
}

fn stream_context() -> ChatStreamContext<'static> {
    ChatStreamContext::default()
}

fn approve_stream_call(
    reply: &mut ChatMessageData,
    decision: ApprovalDecision,
    status: ToolCallStatus,
) {
    for part in &mut reply.parts {
        if let ChatPart::ToolCall(call) = part
            && call.call.id == STREAM_APPROVAL
        {
            call.call.status = status;
            if let Some(approval) = call.call.approval.as_mut() {
                approval.decision = Some(decision);
            }
        }
    }
}

/// A reply that reads a file, answers with a source, and asks to save a summary.
fn stream_script() -> Vec<ChatStreamEvent> {
    use rusty_components::{ChatSource, ChatStreamEvent as E, ToolCallEvent};
    let call = |id: &str, name: &str, target: &str, kind: ChatToolKind, args: &str| {
        E::ToolCall(ToolCallEvent {
            id: id.to_owned(),
            name: name.to_owned(),
            target: Some(target.to_owned()),
            kind: Some(kind),
            args: Some(args.to_owned()),
            ..ToolCallEvent::default()
        })
    };
    let think = |text: &str| E::ReasoningDelta {
        id: "think".to_owned(),
        text: text.to_owned(),
    };
    let mut script = vec![
        E::Status("Reading the trip notes…".to_owned()),
        think("The reader wants the trip notes summed up. "),
        think("I should read the file, then write a short summary."),
        call(
            "read",
            "read_file",
            "notes/trip.md",
            ChatToolKind::Read,
            "{\"path\": \"notes/trip.md\"}",
        ),
        E::ToolResult {
            id: "read".to_owned(),
            result: Some("Day 1: harbour walk. Day 2: museum. Day 3: hills.".to_owned()),
            error: None,
            duration_ms: Some(320),
        },
        E::Status(String::new()),
    ];
    let words = "The notes cover three days [1]: a walk along the harbour, a morning at the museum and a climb into the hills. ";
    script.extend(
        words
            .split_inclusive(' ')
            .map(|word| E::TextDelta(word.to_owned())),
    );
    script.push(E::Source(
        ChatSource::new("Trip notes")
            .id("notes")
            .url("https://example.com/notes/trip"),
    ));
    script.extend(
        "I can save this as a summary next to them."
            .split_inclusive(' ')
            .map(|w| E::TextDelta(w.to_owned())),
    );
    script.push(call(
        STREAM_APPROVAL,
        "write_file",
        "notes/summary.md",
        ChatToolKind::Edit,
        "{\"path\": \"notes/summary.md\"}",
    ));
    script.push(E::ApprovalRequest {
        id: STREAM_APPROVAL.to_owned(),
        scope_label: Some("Writing files".to_owned()),
        awaits: false,
    });
    script.push(E::ToolResult {
        id: STREAM_APPROVAL.to_owned(),
        result: Some("Saved".to_owned()),
        error: None,
        duration_ms: Some(140),
    });
    script.extend(
        "Saved the summary to notes/summary.md."
            .split_inclusive(' ')
            .map(|w| E::TextDelta(w.to_owned())),
    );
    script.push(E::Finish);
    script
}

/// A streamed reply folded one event at a time by `reduce_chat_stream`.
pub fn chat_stream(ui: &mut Ui, state: &mut ConversationState) {
    let samples = state.stream.get_or_insert_with(StreamSamples::new);
    section(
        ui,
        "Reply at work",
        "A scripted stream folds into the reply event by event. Play runs it; it waits while the call asks for approval. Step folds one event; Reset starts over.",
        |ui| stream_controls(ui, samples),
    );
    section(
        ui,
        "Finished reply",
        "The whole script folded: the reasoning and calls fold into a group, the text keeps its citation and the source list follows.",
        |ui| {
            let parts = samples.finished.parts.clone();
            ChatParts::new("stream-finished", &parts).show(ui);
        },
    );
}

fn stream_controls(ui: &mut Ui, samples: &mut StreamSamples) {
    let now = ui.input(|input| input.time);
    ui.horizontal(|ui| {
        let play = if samples.playing { "Pause" } else { "Play" };
        if ui.add(Button::new(play)).clicked() {
            samples.playing = !samples.playing;
            samples.next_at = now;
        }
        if ui.add(Button::new("Step")).clicked() {
            samples.step();
        }
        if ui.add(Button::new("Reset")).clicked() {
            *samples = StreamSamples {
                at: 0,
                reply: stream_reply(),
                playing: false,
                refused: None,
                ..StreamSamples::new()
            };
        }
    });
    if samples.playing && !samples.waits() {
        if now >= samples.next_at {
            samples.step();
            samples.next_at = now + 0.12;
        }
        if samples.at >= samples.script.len() {
            samples.playing = false;
        }
        ui.ctx().request_repaint();
    }
    ui.add_space(8.0);
    let streaming = samples.reply.status == ChatStatus::Streaming;
    if let Some(text) = samples.reply.status_text.as_deref() {
        ChatStatusLine::new("stream-status")
            .text(Some(text))
            .show(ui);
    }
    let parts = samples.reply.parts.clone();
    let response = ChatParts::new("stream", &parts)
        .streaming(streaming)
        .approvable(true)
        .deniable(true)
        .expansion(&mut samples.expansion)
        .show(ui);
    if response.approved.is_some() {
        approve_stream_call(
            &mut samples.reply,
            ApprovalDecision::Approved,
            ToolCallStatus::Running,
        );
    } else if response.denied.is_some() {
        approve_stream_call(
            &mut samples.reply,
            ApprovalDecision::Denied,
            ToolCallStatus::Denied,
        );
    }
    caption(
        ui,
        &format!(
            "Event {} of {} · reply {:?}{}",
            samples.at,
            samples.script.len(),
            samples.reply.status,
            samples
                .refused
                .as_deref()
                .map(|error| format!(" · refused: {error}"))
                .unwrap_or_default()
        ),
    );
}

/// The chat samples: an assistant chat and a chat between people, each owned by the lab as a
/// host owns its conversation.
#[derive(Debug)]
pub(crate) struct ChatSamples {
    assistant: Vec<ChatMessageData>,
    /// The assistant's reply streaming in: its events and the next one's time.
    streaming: Option<(Vec<ChatStreamEvent>, f64)>,
    /// The reply holds still, so the queue can be tried.
    hold: bool,
    queue: Vec<ChatQueuedMessage>,
    sent: usize,
    /// The composer's files, and when each one uploading finishes.
    files: Vec<AttachmentData>,
    uploads: Vec<Later<String>>,
    mentions: MentionSamples,
}

/// The "Mentions from outside the chat" sample: a directory and a map viewer beside a chat with
/// two conversations, inserting through a queue.
#[derive(Debug, Default)]
struct MentionSamples {
    picked: [bool; 4],
    second: bool,
    disabled: bool,
    inserts: ComposerInsertions,
    messages: [Vec<ChatMessageData>; 2],
    outcomes: Vec<String>,
}

/// The directory's people: none of them is a participant of the chat.
const DIRECTORY: [(&str, &str); 4] = [
    ("dir-ada", "Ada Lee"),
    ("dir-sam", "Sam Rivera"),
    ("dir-ines", "Inés Núñez"),
    ("dir-zoe", "Zoë Ångström"),
];

/// The map viewer's elements, mentioned by their path without an `@`.
const MAP_ELEMENTS: [&str; 3] = ["map:B2:marker4", "map:C4:pin2", "map:D1:bridge"];

/// A text file attachment for the chat lab.
fn chat_file(id: &str, name: &str) -> AttachmentData {
    let mut file = AttachmentData::new(id, name, "text/plain");
    file.size = Some(2_400);
    file
}

/// "Now" for the chat samples: 2026-03-02 10:05 UTC.
const CHAT_NOW: f64 = 1_772_445_900.0;

fn chat_text(text: &str) -> ChatPart {
    ChatPart::Text(ChatTextPart {
        text: text.to_owned(),
        ..ChatTextPart::default()
    })
}

fn chat_message(id: &str, author: Option<&str>, at: &str, text: &str) -> ChatMessageData {
    ChatMessageData::new(id, author, at, vec![chat_text(text)])
}

/// The assistant chat's opening turn, as ui-components' preset lab opens: a question, then a
/// reply with its reasoning, the command it ran and an answer with a code block.
fn look_reply() -> (ChatMessageData, ChatMessageData) {
    let question = chat_message(
        "look-ask",
        Some("me"),
        "2026-03-02T09:58:00Z",
        "Add a dark mode toggle to the settings page.",
    );
    let mut call = ToolCallData::new("look-search", "run_command");
    call.label = Some("Ran".to_owned());
    call.target = Some("grep -rl ThemeProvider src".to_owned());
    call.kind = ChatToolKind::Command;
    call.status = ToolCallStatus::Succeeded;
    call.duration_ms = Some(300);
    call.args = Some(r#"{"command":"grep -rl ThemeProvider src"}"#.to_owned());
    call.result = Some("src/layout.tsx".to_owned());
    let answer = [
        "The theme provider is already set up in `src/layout.tsx`, so the toggle only has to call `setTheme`.",
        "",
        "**Changes**",
        "",
        "- Added `src/mode-toggle.tsx` with a Light and Dark option.",
        "- Put `<ModeToggle />` next to the Appearance heading in `src/settings/page.tsx`.",
        "",
        "```tsx",
        "const { setTheme } = useTheme();",
        "",
        "export function ModeToggle() {",
        "  return <Switch onChange={(dark) => setTheme(dark ? 'dark' : 'light')}>Dark mode</Switch>;",
        "}",
        "```",
    ]
    .join("\n");
    let reply = ChatMessageData::new(
        "look-reply",
        Some("assistant"),
        "2026-03-02T09:59:00Z",
        vec![
            ChatPart::Reasoning(ChatReasoningPart {
                id: "look-thought".to_owned(),
                text: "I need to know how themes are set up before I add a toggle. If a theme \
                    provider is already in the layout, the toggle only has to call `setTheme`."
                    .to_owned(),
                title: None,
                status: ReasoningStatus::Complete,
                duration_ms: Some(4000),
                format: ReasoningFormat::Markdown,
            }),
            ChatPart::ToolCall(ChatToolCallPart {
                call,
                grouping: ToolGrouping::Standalone,
                default_expanded: None,
            }),
            chat_text(&answer),
        ],
    );
    (question, reply)
}

impl ChatSamples {
    fn new() -> Self {
        let (question, answer) = look_reply();
        let mut assistant = vec![question, answer];
        assistant.extend(tool_group_history());
        Self {
            assistant,
            streaming: None,
            hold: false,
            queue: Vec::new(),
            sent: 0,
            files: Vec::new(),
            uploads: Vec::new(),
            mentions: MentionSamples {
                messages: [
                    vec![chat_message(
                        "w1",
                        Some("ana"),
                        "2026-03-02T09:40:00Z",
                        "Who should check the route before Saturday?",
                    )],
                    vec![chat_message(
                        "k1",
                        Some("ben"),
                        "2026-03-02T09:45:00Z",
                        "Which markers still need new batteries?",
                    )],
                ],
                ..MentionSamples::default()
            },
        }
    }

    /// Sends the reader's message as the next turn and starts the assistant's reply.
    fn start_turn(&mut self, text: &str, reply_to: Option<String>, now: f64) {
        self.sent += 1;
        let mut question = chat_message(
            &format!("q{}", self.sent),
            Some("me"),
            "2026-03-02T10:05:00Z",
            text,
        );
        question.reply_to = reply_to;
        self.assistant.push(question);
        self.assistant.push(ChatMessageData::streaming_reply(
            format!("r{}", self.sent),
            "assistant",
            "2026-03-02T10:05:00Z",
        ));
        self.streaming = Some((chat_reply_script(text), now + 0.4));
    }

    /// Stops the running reply, keeping what it streamed.
    fn stop(&mut self) {
        if self.streaming.take().is_some()
            && let Some(reply) = self.assistant.last_mut()
        {
            end_chat_reply(reply, &ChatReplyOutcome::Cancelled, &stream_context());
        }
    }
}

fn chat_participants() -> Vec<ChatParticipant> {
    vec![
        ChatParticipant::new("me", "Sam Rivera"),
        ChatParticipant::new("ana", "Ana Lopez").status(PresenceStatus::Active),
        ChatParticipant::new("ben", "Ben Okafor").status(PresenceStatus::Away),
        ChatParticipant::assistant("assistant", "Trip planner"),
    ]
}

/// A group that only reads and searches inspects: "Inspecting…", then "Inspected", led by the
/// search glyph; other groups keep their default labels (`toolGroupLabels`).
fn lab_tool_group_labels(group: &ChatToolGroup) -> Option<ChatToolGroupLabels> {
    group
        .kinds
        .iter()
        .all(|kind| matches!(kind, ChatToolKind::Read | ChatToolKind::Search))
        .then(|| ChatToolGroupLabels {
            running: Some("Inspecting…".to_owned()),
            complete: Some("Inspected".to_owned()),
            glyph_kind: Some(ChatToolKind::Search),
        })
}

/// A finished tool call of `kind` for the seeded replies.
fn done_call(id: &str, name: &str, target: &str, kind: ChatToolKind) -> ChatPart {
    let mut call = ToolCallData::new(id, name);
    call.target = Some(target.to_owned());
    call.kind = kind;
    call.status = ToolCallStatus::Succeeded;
    ChatPart::ToolCall(ChatToolCallPart {
        call,
        grouping: ToolGrouping::Auto,
        default_expanded: None,
    })
}

/// An inspection the host labels, then a mixed group that keeps the default labels, each between
/// the reply's text.
fn tool_group_history() -> [ChatMessageData; 4] {
    [
        chat_message(
            "groups-q1",
            Some("me"),
            "2026-03-02T10:00:00Z",
            "Is the ferry on Sunday in the notes?",
        ),
        ChatMessageData::new(
            "groups-r1",
            Some("assistant"),
            "2026-03-02T10:00:20Z",
            vec![
                ChatPart::text("Let me look through the trip notes."),
                done_call(
                    "groups-search",
                    "search_notes",
                    "ferry Sunday",
                    ChatToolKind::Search,
                ),
                done_call(
                    "groups-read",
                    "read_file",
                    "trip-notes.md",
                    ChatToolKind::Read,
                ),
                ChatPart::text("Yes: the notes have the 9:40 ferry on Sunday, two seats."),
            ],
        ),
        chat_message(
            "groups-q2",
            Some("me"),
            "2026-03-02T10:02:00Z",
            "Move it to the 11:10 one, please.",
        ),
        ChatMessageData::new(
            "groups-r2",
            Some("assistant"),
            "2026-03-02T10:02:30Z",
            vec![
                ChatPart::text("I will find the line and change it."),
                done_call("groups-find", "search_notes", "9:40", ChatToolKind::Search),
                done_call(
                    "groups-edit",
                    "edit_file",
                    "trip-notes.md",
                    ChatToolKind::Edit,
                ),
                ChatPart::text("Done: the notes now say the 11:10 ferry."),
            ],
        ),
    ]
}

/// The reply the lab's assistant streams to each question: a line, then a group of tool calls
/// (search and read, plus an edit when the question asks to change, move or edit something),
/// then the answer.
fn chat_reply_script(question: &str) -> Vec<ChatStreamEvent> {
    use rusty_components::{ChatStreamEvent as E, ToolCallEvent};
    let asked = question.to_lowercase();
    let edits = ["change", "move", "edit"]
        .iter()
        .any(|word| asked.contains(word));
    let mut script: Vec<E> = "Let me look through the trail notes. "
        .split_inclusive(' ')
        .map(|word| E::TextDelta(word.to_owned()))
        .collect();
    script.push(E::Status("Looking at the trail notes…".to_owned()));
    let mut kinds = vec![
        ("search_notes", ChatToolKind::Search),
        ("read_file", ChatToolKind::Read),
    ];
    if edits {
        kinds.push(("edit_file", ChatToolKind::Edit));
    }
    for (index, (name, kind)) in kinds.into_iter().enumerate() {
        let id = format!("{name}-{}-{index}", question.len());
        script.push(E::ToolCall(ToolCallEvent {
            id: id.clone(),
            name: name.to_owned(),
            target: Some(question.chars().take(32).collect()),
            kind: Some(kind),
            ..ToolCallEvent::default()
        }));
        // Each call runs for a moment (the script plays one event every 60 ms).
        script.extend((0..20).map(|_| E::Status("Looking at the trail notes…".to_owned())));
        script.push(E::ToolResult {
            id,
            result: Some("3 notes".to_owned()),
            error: None,
            duration_ms: Some(1_200),
        });
    }
    script.push(E::Status(String::new()));
    let answer = if edits {
        "Changed: the notes now start the walk at the second cove."
    } else {
        "Here is what I found: the coastal path is about twelve kilometres a day, with \
        a café at each end. Start early to catch the low tide at the second cove."
    };
    script.extend(
        answer
            .split_inclusive(' ')
            .map(|word| E::TextDelta(word.to_owned())),
    );
    script.push(E::Finish);
    script
}

/// The chat lab.
#[expect(
    clippy::expect_used,
    reason = "the scripted stream never changes an approved call"
)]
pub fn chat(ui: &mut Ui, state: &mut ConversationState) {
    let samples = state.chat.get_or_insert_with(ChatSamples::new);
    let participants = chat_participants();
    let now = ui.input(|input| input.time);
    // Streams the assistant's reply, one event every 60 ms.
    if let Some((script, next)) = samples.streaming.as_mut()
        && !samples.hold
    {
        if now >= *next {
            if let Some(reply) = samples.assistant.last_mut()
                && !script.is_empty()
            {
                let event = script.remove(0);
                reduce_chat_stream(reply, &event, &stream_context())
                    .expect("the scripted stream never changes an approved call");
            }
            *next = now + 0.06;
        }
        if script.is_empty() {
            samples.streaming = None;
            // The next queued message goes out once the reply finishes.
            if !samples.queue.is_empty() {
                let next = samples.queue.remove(0);
                samples.start_turn(&next.text, next.reply_to, now);
            }
        }
        ui.ctx().request_repaint();
    }
    // The page can extend past the window. Keep both preset headers and the history
    // trigger in view, leaving the page's 24px right padding beside the outline.
    ui.scope(|ui| {
        let room = ui.clip_rect().right() - ui.next_widget_position().x - 24.0;
        ui.set_width(ui.available_width().min(room.max(0.0)));
        crate::chat_lab::presets(ui, &mut state.chat_lab);
    });
    let samples = state.chat.get_or_insert_with(ChatSamples::new);
    section(
        ui,
        "Assistant tool groups",
        "The assistant preset with its defaults, as ui-components' Presets lab shows it: replies run plain and full width without avatars while the reader's messages stay in bubbles, the thinking line shows until the reply has content, and its steps fold into one parent between the reply's text. The host labels each group of tool calls with tool_group_labels: a group that only searches and reads shows Inspecting… led by the animated search glyph, then Inspected with the still magnifying glass (still, with the spinner, under reduced motion); a group that also edits keeps Working… and its summary. No status line repeats a running group. Send a question to stream a reply (ask to change or move something for a mixed group); Stop ends it (Hold the reply keeps it running). Sends while it runs are queued above the composer: steer, edit, move or remove them; the + menu holds the commands and the sending options. The header shows no title or avatars, only its buttons, right to left: New chat, history, AI settings and the search, which finds words in the conversation; the others report to the host. Typing /settings in the composer (or picking it in the + menu) opens the same AI settings.",
        |ui| {
            let pending = samples.streaming.is_some();
            let commands = [
                ComposerSuggestion::new("summarize", "summarize")
                    .description("Sum up the conversation"),
                ComposerSuggestion::new("plan", "plan").description("Draft a day-by-day plan"),
            ];
            let models = chat_lab_models();
            let efforts = lab_efforts();
            let pair: Vec<_> = [0, 3]
                .iter()
                .filter_map(|&at| participants.get(at).cloned())
                .collect();
            let out = Chat::new("lab-chat-assistant", &samples.assistant, &pair, "me")
                .conversation("trip")
                .preset(ChatPreset::Assistant)
                .tool_group_labels(&lab_tool_group_labels)
                .now(CHAT_NOW)
                .height(560.0)
                .composer(true)
                .placeholder("Ask the planner, or type / for a command")
                .pending(pending)
                .replies(true)
                .approvals(true, true, false)
                .searchable(true)
                .settings_button(true)
                .history_button(true)
                .new_chat_button(true)
                .label("Conversation with the trip planner")
                .queue(&samples.queue)
                .accepts_files(true)
                .attachments(&samples.files)
                .queue_changes(true)
                .queue_steers(true)
                .sends_now(true)
                .commands(&commands)
                .composer_end_controls(|ui, controls| {
                    let _ = controls.model_picker(
                        ui,
                        ChatModelPicker::new("lab-chat-assistant-picker", &models)
                            .efforts(&efforts)
                            .default_model("balanced")
                            .effort_info(LAB_EFFORT_INFO)
                            .more_models_info(LAB_MORE_MODELS_INFO),
                    );
                })
                .show(ui);
            // Files upload for a second and a half; sent files leave the composer.
            for upload in &mut samples.uploads {
                if let Some(id) = upload.take(ui)
                    && let Some(file) = samples.files.iter_mut().find(|f| f.id == id)
                {
                    file.status = None;
                    file.progress = None;
                    file.error = None;
                }
            }
            samples.uploads.retain(Later::is_waiting);
            if out.attach || !out.dropped.is_empty() {
                let id = format!("file-{}", samples.files.len() + samples.sent + 1);
                let mut file =
                    chat_file(&id, &format!("trail-notes-{}.txt", samples.files.len() + 1));
                file.status = Some(AttachmentStatus::Uploading);
                samples.uploads.push(Later::due_in(ui, 1.5, id));
                samples.files.push(file);
            }
            if let Some(id) = &out.attachment_retried
                && let Some(file) = samples.files.iter_mut().find(|f| &f.id == id)
            {
                file.error = None;
                file.status = Some(AttachmentStatus::Uploading);
                samples.uploads.push(Later::due_in(ui, 1.5, id.clone()));
            }
            if let Some(id) = &out.attachment_removed {
                samples.files.retain(|f| &f.id != id);
            }
            let sent_files: Vec<String> = out
                .sent
                .iter()
                .chain(&out.sent_now)
                .flat_map(|m| m.attachments.iter().map(|a| a.id.clone()))
                .chain(out.queue_change.iter().flat_map(|(queue, _)| {
                    queue
                        .iter()
                        .flat_map(|m| m.attachments.iter().map(|a| a.id.clone()))
                }))
                .collect();
            samples.files.retain(|f| !sent_files.contains(&f.id));
            if let Some(message) = out.sent.clone() {
                if pending {
                    samples.sent += 1;
                    samples.queue.push(ChatQueuedMessage {
                        id: format!("queued-{}", samples.sent + 2),
                        text: message.text,
                        tokens: message.tokens,
                        reply_to: message.reply_to,
                        attachments: message.attachments,
                        steer: false,
                    });
                } else {
                    samples.start_turn(&message.text, message.reply_to, now);
                }
            }
            if let Some(message) = out.sent_now.clone() {
                samples.stop();
                samples.start_turn(&message.text, message.reply_to, now);
            }
            if let Some(id) = &out.steered
                && let Some(at) = samples.queue.iter().position(|m| &m.id == id)
            {
                let steered = samples.queue.remove(at);
                samples.stop();
                samples.start_turn(&steered.text, steered.reply_to, now);
            }
            if let Some((queue, _)) = &out.queue_change {
                samples.queue.clone_from(queue);
            }
            if out.stopped {
                samples.stop();
            }
            ui.add(Switch::new(&mut samples.hold, "Hold the reply"));
            record_chat(ui, &out);
        },
    );
    let lab = &mut state.chat_lab;
    crate::chat_lab::look(ui, lab);
    crate::chat_lab::everything(ui, lab);
    crate::chat_lab::assistant_live(ui, lab);
    crate::chat_lab::typing_while_streaming(ui, lab);
    crate::chat_lab::shortcuts_and_queue(ui, lab);
    crate::chat_lab::independent_queues(ui, lab);
    crate::chat_lab::queue_files(ui, lab);
    crate::chat_lab::slow_host(ui, lab);
    crate::chat_lab::thinking(ui, lab);
    crate::chat_lab::streaming_caret(ui, lab);
    crate::chat_lab::thinking_styles(ui, lab);
    crate::chat_lab::host_controls(ui, lab);
    crate::chat_lab::draft_files(ui, lab);
    crate::chat_lab::composer_hooks(ui, lab);
    crate::chat_lab::edit_and_reply(ui, lab);
    crate::chat_lab::menu_icons(ui, lab);
    crate::chat_lab::answered_tabs(ui, lab);
    let samples = state.chat.get_or_insert_with(ChatSamples::new);
    section(
        ui,
        "Mentions from outside the chat",
        "Controls outside the chat insert mentions into the shown conversation's draft through a queue (RC-CHAT-4.9). Tick people in the directory and press Mention: each becomes its own pill at the caret, and focus returns to the composer. The map viewer mentions an element by its path, without an @. The people need not be participants. Backspace takes a pill whole; Send reports the text with each token's id and byte range. Switch conversations to see each keep its own draft (a request for the other one is refused), and disable the composer to see requests refused.",
        |ui| mention_sample(ui, &mut samples.mentions, &participants),
    );
    let lab = &mut state.chat_lab;
    crate::chat_lab::record_references(ui, lab);
    crate::chat_lab::records_from_sidebar(ui, lab);
    crate::chat_lab::between_two(ui, lab);
    crate::chat_lab::group(ui, lab);
    crate::chat_lab::chrome(ui, lab);
    crate::chat_lab::search_marks(ui, lab);
    crate::chat_lab::surfaces(ui, lab);
    crate::chat_lab::starting(ui, lab);
    crate::chat_lab::states(ui, lab);
    crate::chat_lab::display(ui, lab);
    crate::chat_lab::wide_content(ui, lab);
    crate::chat_lab::long_conversation(ui, lab);
    crate::chat_lab::native_embedded(ui, lab);
    crate::chat_lab::header(ui, lab);
}

/// The directory and viewer beside a chat, inserting mentions from outside it (RC-CHAT-4.9).
fn mention_sample(ui: &mut Ui, mentions: &mut MentionSamples, participants: &[ChatParticipant]) {
    let conversation = |second: bool| if second { "markers" } else { "route" };
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| {
            ui.set_width(220.0);
            caption(ui, "Directory");
            for ((_, name), picked) in DIRECTORY.iter().zip(&mut mentions.picked) {
                ui.add(Checkbox::new(picked, *name));
            }
            let chosen: Vec<MessageToken> = DIRECTORY
                .iter()
                .zip(mentions.picked)
                .filter(|(_, picked)| *picked)
                .map(|((id, name), _)| MessageToken::new(TokenKind::Mention, *id, *name))
                .collect();
            let shown = conversation(mentions.second);
            if ui
                .add_enabled(!chosen.is_empty(), Button::new("Mention"))
                .clicked()
            {
                mentions.inserts.push(Some(shown), chosen);
                mentions.picked = [false; 4];
            }
            ui.add_space(12.0);
            caption(ui, "Map viewer");
            for element in MAP_ELEMENTS {
                if ui
                    .add(Button::new(format!("Mention {element}")).start_glyph(Glyph::MapPin))
                    .clicked()
                {
                    mentions.inserts.push(
                        Some(shown),
                        [
                            MessageToken::new(TokenKind::Mention, element, element)
                                .without_trigger(),
                        ],
                    );
                }
            }
            ui.add_space(12.0);
            let other = conversation(!mentions.second);
            if ui
                .add(Button::new(format!("Mention Ada Lee in \"{other}\"")))
                .clicked()
            {
                mentions.inserts.push(
                    Some(other),
                    [MessageToken::new(TokenKind::Mention, "dir-ada", "Ada Lee")],
                );
            }
            ui.add_space(12.0);
            ui.add(SegmentedChoice::new(
                &mut mentions.second,
                [(false, "Route"), (true, "Markers")],
            ));
            ui.add(Switch::new(&mut mentions.disabled, "Disable the composer"));
        });
        ui.vertical(|ui| {
            let index = usize::from(mentions.second);
            let [route, markers] = &mut mentions.messages;
            let messages = if index == 1 { markers } else { route };
            let out = Chat::new(
                "lab-chat-mentions",
                messages,
                participants.get(..3).unwrap_or_default(),
                "me",
            )
            .conversation(conversation(index == 1))
            .preset(ChatPreset::Standard)
            .title(if index == 0 {
                "Route check"
            } else {
                "Marker batteries"
            })
            .now(CHAT_NOW)
            .height(420.0)
            .composer(true)
            .enabled(!mentions.disabled)
            .placeholder("Message the group")
            .replies(true)
            .insertions(&mut mentions.inserts)
            .show(ui);
            for (id, outcome) in &out.insertions {
                mentions.outcomes.push(match outcome {
                    InsertOutcome::Inserted => format!("request {id} inserted"),
                    other @ (InsertOutcome::OtherConversation
                    | InsertOutcome::Disabled
                    | InsertOutcome::Editing
                    | InsertOutcome::Submitting
                    | InsertOutcome::Unavailable) => {
                        format!("request {id} refused: {other:?}")
                    }
                });
            }
            if let Some(message) = out.sent {
                let tokens: Vec<String> = message
                    .tokens
                    .iter()
                    .map(|t| format!("{} {}..{}", t.id, t.range.start, t.range.end))
                    .collect();
                mentions.outcomes.push(format!(
                    "sent \"{}\" with {}",
                    message.text,
                    if tokens.is_empty() {
                        "no tokens".to_owned()
                    } else {
                        tokens.join(", ")
                    }
                ));
                let mut mine = chat_message(
                    &format!("{}{}", conversation(index == 1), messages.len() + 1),
                    Some("me"),
                    "2026-03-02T10:05:00Z",
                    &message.text,
                );
                if let Some(ChatPart::Text(part)) = mine.parts.first_mut() {
                    part.tokens = message.tokens;
                }
                mine.reply_to = message.reply_to;
                messages.push(mine);
            }
            let recent: Vec<&str> = mentions
                .outcomes
                .iter()
                .rev()
                .take(4)
                .map(String::as_str)
                .collect();
            caption(
                ui,
                &format!(
                    "Events: {}",
                    if recent.is_empty() {
                        "none yet".to_owned()
                    } else {
                        recent.join(" · ")
                    }
                ),
            );
        });
    });
}

fn record_chat(ui: &Ui, out: &ChatResponse) {
    if let Some(message) = &out.sent {
        log(ui, format!("sent \"{}\"", message.text));
    }
    if let Some(id) = &out.copied {
        log(ui, format!("copied {id}"));
    }
    if let Some((id, feedback)) = &out.feedback {
        log(ui, format!("rated {id} {:?}", feedback.rating));
    }
    if let Some((id, change)) = &out.reacted {
        log(ui, format!("reacted {} on {id}", change.emoji));
    }
    if let Some((id, _)) = &out.edited {
        log(ui, format!("edited {id}"));
    }
    if let Some(id) = &out.deleted {
        log(ui, format!("deleted {id}"));
    }
    if out.stopped {
        log(ui, "stopped".to_owned());
    }
    for (pressed, event) in [
        (out.settings_opened, "opened AI settings"),
        (out.history_opened, "opened the history"),
        (out.new_chat, "started a new chat"),
    ] {
        if pressed {
            log(ui, event.to_owned());
        }
    }
}

/// The chat list lab's conversations and selection.
#[derive(Debug)]
struct ChatListSamples {
    history: Vec<ChatConversation>,
    people: Vec<ChatConversation>,
    /// Past 100 conversations, built when first shown.
    long: Option<Vec<ChatConversation>>,
    pages: usize,
    loading_until: Option<f64>,
}

/// Untitled chats of an assistant, newest first: titles alone.
fn history_page(page: usize) -> Vec<ChatConversation> {
    let titles = [
        [
            "Trip planner",
            "Packing list for three days",
            "Coastal path timings",
            "Ferry times",
        ],
        [
            "Museum opening hours",
            "Rainy day ideas",
            "Budget for the week",
            "Bakeries near the harbour",
        ],
        [
            "Train back on Sunday",
            "Picnic spots",
            "Map of the hill trails",
            "Hostel check-in",
        ],
    ];
    cycled(&titles, page)
        .iter()
        .enumerate()
        .map(|(index, title)| {
            let id = format!("h{page}-{index}");
            let conversation = ChatConversation::new(id, *title).glyph(Glyph::ChatBubbleLeft);
            if page == 0 && index == 1 {
                conversation.status(Glyph::History, "Has earlier versions")
            } else {
                conversation
            }
        })
        .collect()
}

fn people_conversations() -> Vec<ChatConversation> {
    vec![
        ChatConversation::new("ana", "Ana Lopez")
            .participants([
                ChatListParticipant::new("ana", "Ana Lopez").presence(PresenceStatus::Active)
            ])
            .last_message("Who brings the map?")
            .time("2025-12-15T11:48:00Z")
            .unread(2),
        ChatConversation::new("walk", "Saturday walk")
            .participants([
                ChatListParticipant::new("ben", "Ben Okafor"),
                ChatListParticipant::new("sam", "Sam Rivera"),
                ChatListParticipant::new("ana", "Ana Lopez"),
            ])
            .last_message("Ben: I have the paper one. The trail app works offline too.")
            .time("2025-12-15T10:05:00Z")
            .activity("Typing"),
        ChatConversation::new("ben", "Ben Okafor")
            .participants([
                ChatListParticipant::new("ben", "Ben Okafor").presence(PresenceStatus::Away)
            ])
            .last_message("Thanks, see you at eight.")
            .time("2025-12-14T18:20:00Z"),
        ChatConversation::new("club", "Hiking club")
            .avatar(Avatar::new("Hiking club"))
            .last_message("Sam: The spring schedule is up.")
            .time("2025-12-12T09:00:00Z")
            .unread(124)
            .muted(true),
        ChatConversation::new("sam", "Sam Rivera")
            .participants([
                ChatListParticipant::new("sam", "Sam Rivera").presence(PresenceStatus::Busy)
            ])
            .last_message("Great, I'll pack the first-aid kit and snacks.")
            .time("2025-12-01T16:40:00Z"),
    ]
}

impl ChatListSamples {
    fn new() -> Self {
        Self {
            history: history_page(0),
            people: people_conversations(),
            long: None,
            pages: 1,
            loading_until: None,
        }
    }
}

/// A bordered box `width` by `height` holding a list.
fn list_box(ui: &mut Ui, width: f32, height: f32, content: impl FnOnce(&mut Ui)) {
    let theme = rusty_theme::Theme::of(ui);
    egui::Frame::new()
        .stroke(egui::Stroke::new(1.0, theme.border()))
        .corner_radius(rusty_theme::radius(theme.tokens.radius_lg))
        .show(ui, |ui| {
            ui.vertical(|ui| {
                ui.set_width(width);
                ui.set_height(height);
                content(ui);
            });
        });
}

pub fn chat_list(ui: &mut Ui, state: &mut ConversationState) {
    let samples = state.chat_lists.get_or_insert_with(ChatListSamples::new);
    let now = ui.input(|input| input.time);
    // The next page arrives a second after it was asked for.
    if let Some(until) = samples.loading_until {
        if now >= until {
            samples.history.extend(history_page(samples.pages));
            samples.pages += 1;
            samples.loading_until = None;
        } else {
            ui.ctx().request_repaint();
        }
    }
    section(
        ui,
        "Chat history and people's conversations",
        "Left, an assistant's history: titles alone under a heading, a New chat row, search (try \"map\"), a status mark and Load more. Right, conversations between people: avatars with presence, last messages, unread counts (capped at 99), a muted group and someone typing. Arrow keys move through the rows, typed letters jump to a title, Enter opens; a secondary click or Shift+F10 opens a row's menu.",
        |ui| {
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 24.0;
                let history = &mut samples.history;
                let loading = samples.loading_until.is_some();
                let more = samples.pages < 3;
                list_box(ui, 300.0, 460.0, |ui| {
                    let mut deleted = None;
                    let mut renamed = None;
                    let out = ChatList::new("history", history)
                        .heading("Recents")
                        .new_chat(true)
                        .show_search(true)
                        .load_more(more)
                        .loading(loading.then_some(ListLoading::LoadingMore))
                        .now(NOW)
                        .context_menu(|menu, conversation| {
                            if menu
                                .add(MenuItem::new("Rename").glyph(Glyph::PencilSquare))
                                .clicked()
                            {
                                renamed = Some(format!("Rename {}", conversation.title));
                            }
                            if menu
                                .add(
                                    MenuItem::new("Delete")
                                        .glyph(Glyph::Trash)
                                        .tone(Tone::Danger),
                                )
                                .clicked()
                            {
                                deleted = Some(conversation.id.clone());
                            }
                        })
                        .show(ui);
                    if let Some(event) = renamed {
                        log(ui, event);
                    }
                    if let Some(id) = out.selected {
                        log(ui, format!("Opened {id}"));
                    }
                    if out.new_chat {
                        log(ui, "New chat".to_owned());
                    }
                    if out.load_more {
                        log(ui, "Load more".to_owned());
                        samples.loading_until = Some(now + 1.0);
                        ui.ctx().request_repaint();
                    }
                    if let Some(id) = deleted {
                        history.retain(|conversation| conversation.id != id);
                        log(ui, format!("Deleted {id}"));
                    }
                });
                let people = &samples.people;
                list_box(ui, 340.0, 460.0, |ui| {
                    let out = ChatList::new("people", people)
                        .label("Messages")
                        .show_search(true)
                        .now(NOW)
                        .show(ui);
                    if let Some(id) = out.selected {
                        log(ui, format!("Opened {id}"));
                    }
                });
                list_box(ui, 260.0, 460.0, |ui| {
                    ChatList::new("loading", &[])
                        .heading("Loading")
                        .loading(Some(ListLoading::Loading))
                        .loading_rows(ChatListLoadingRows::Avatars)
                        .show(ui);
                });
            });
        },
    );
    section(
        ui,
        "A long history",
        "400 conversations: past 100 only the rows in view are drawn. End, Page Down and typed letters (try \"note 25\") still reach every row.",
        |ui| {
            let long = samples.long.get_or_insert_with(|| {
                (0..400)
                    .map(|n| ChatConversation::new(format!("note-{n}"), format!("Note {n:03}")))
                    .collect()
            });
            list_box(ui, 300.0, 300.0, |ui| {
                ChatList::new("long", long).label("Notes").now(NOW).show(ui);
            });
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    // RC-LABS-1.7, RC-CHAT-TRANSCRIPT-6.1: date dividers and messages in the fixed
    // history must line up with the renderer even when jumping far down the list.
    #[test]
    fn long_history_keys_match_the_grouped_rows() {
        let samples = TranscriptSamples::new();
        assert!(samples.long_items.len() > samples.long.len());
        assert_eq!(samples.long_entries.len(), samples.long_items.len());
        for (entry, item) in samples.long_entries.iter().zip(&samples.long_items) {
            assert_eq!(entry.key, item.key());
            if let ChatSequenceItem::Message { index, .. } = item {
                assert_eq!(entry.key, samples.long[*index].id);
            }
        }
    }
}

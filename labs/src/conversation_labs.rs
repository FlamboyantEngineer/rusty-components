//! Conversation labs: comment composers and threads, chat transcripts, message scrollers and
//! composers, and the chat.

use egui::Ui;
use rusty_components::{
    ActivityKind, CommentAuthor, CommentComposer, CommentFormat, CommentSubmission, CommentThread,
    MentionCandidate, MentionSearch, MenuEntry, Reaction, ReactionBar, ReplyOptions, Switch,
    ThreadActivity, ThreadComment, parse_mentions,
};

use crate::section::{caption, section};

/// What the conversation samples keep between frames.
#[derive(Debug, Default)]
pub struct ConversationState {
    posted: Vec<String>,
    slow_save: Option<(String, f64)>,
    fail_next: bool,
    slow_event: Option<String>,
    focus_event: Option<String>,
    mention_event: Option<String>,
    mention_asked: Option<(String, f64)>,
    threads: Option<ThreadSamples>,
}

/// The comment thread samples' comments and states.
#[derive(Debug)]
struct ThreadSamples {
    discussion: Vec<ThreadComment>,
    reactions: Vec<Vec<Reaction>>,
    resolved: bool,
    long: Vec<ThreadComment>,
    highlight: usize,
    activity: Vec<ThreadActivity>,
    expanded: bool,
    closed: bool,
    started: Vec<ThreadComment>,
    event: Option<String>,
    thread_asked: Option<(String, f64)>,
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
        let reactions = vec![
            vec![Reaction::new("👍").people(["Ana Lopez", "Chloe Martin"])],
            vec![Reaction::new("🎉").people(["Ben Okafor"]).reacted(false)],
            Vec::new(),
        ];
        let long = (1..=6)
            .map(|n| {
                let who = ["Ben Okafor", "Chloe Martin", "Dev Patel"][n % 3];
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
            highlight: 0,
            activity,
            expanded: true,
            closed: false,
            started: Vec::new(),
            event: None,
            thread_asked: None,
        }
    }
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
fn search_mentions(asked: &mut Option<(String, f64)>, now: f64, query: &str) -> MentionSearch {
    match asked {
        Some((asked, at)) if asked == query && now - *at >= 0.15 => {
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
    }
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
    let now = ui.input(|input| input.time);
    section(
        ui,
        "Pending submits",
        "The host saves for a second and a half: the button spins and the text stays editable; a failure keeps the draft.",
        |ui| {
            ui.add(Switch::new(&mut state.fail_next, "Fail the next save"));
            ui.add_space(8.0);
            let submission = match &state.slow_save {
                Some((_, started)) if now - started < 1.5 => {
                    ui.ctx().request_repaint();
                    CommentSubmission::Pending
                }
                Some((text, _)) => {
                    let failed = state.fail_next;
                    state.slow_event = Some(if failed {
                        "The save failed; the draft stays.".to_owned()
                    } else {
                        format!("Saved: {text}")
                    });
                    state.fail_next = false;
                    state.slow_save = None;
                    if failed {
                        CommentSubmission::Failed
                    } else {
                        CommentSubmission::Idle
                    }
                }
                None => CommentSubmission::Idle,
            };
            let slow = CommentComposer::new("lab-slow")
                .label("Slow reply")
                .submit_label("Send")
                .submission(submission)
                .width(420.0)
                .show(ui);
            if let Some(text) = slow.submitted {
                state.slow_save = Some((text, now));
                ui.ctx().request_repaint();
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
            let mut asked = state.mention_asked.clone();
            let mut source = |query: &str| search_mentions(&mut asked, now, query);
            let mentioned = CommentComposer::new("lab-mentions")
                .label("Reply with mentions")
                .default_value(
                    "Thanks @[Ana Lopez](1), can @group[Bakers](bakers) check the oven times?",
                )
                .mentions(&mut source)
                .width(420.0)
                .show(ui);
            state.mention_asked = asked;
            if matches!(state.mention_asked, Some((_, at)) if now - at < 0.2) {
                ui.ctx().request_repaint();
            }
            if let Some(text) = mentioned.submitted {
                let people: Vec<String> = parse_mentions(&text)
                    .into_iter()
                    .filter_map(|segment| match segment {
                        rusty_components::CommentTextSegment::Mention { name, .. } => Some(name),
                        rusty_components::CommentTextSegment::Text(_) => None,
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
}

/// The comment thread lab.
pub fn comment_thread(ui: &mut Ui, state: &mut ConversationState) {
    let now = ui.input(|input| input.time);
    let samples = state.threads.get_or_insert_with(ThreadSamples::new);
    section(
        ui,
        "Discussion",
        "A quoted anchor, a resolve button, menus to edit or delete your own comments, reactions, mentions and a reply box.",
        |ui| {
            let mut asked = samples.thread_asked.clone();
            let mut source = |query: &str| search_mentions(&mut asked, now, query);
            let reactions = std::cell::RefCell::new(std::mem::take(&mut samples.reactions));
            let ids: Vec<String> = samples.discussion.iter().map(|c| c.id.clone()).collect();
            let thread = CommentThread::new("lab-discussion", &samples.discussion)
                .quote("Bake for 25 minutes, then rest the loaf on a rack.")
                .resolvable(true)
                .resolved(samples.resolved)
                .now(NOW)
                .mentions(&mut source)
                .reply(ReplyOptions::default())
                .reactions(|ui, comment| {
                    let index = ids.iter().position(|id| *id == comment.id);
                    let mut all = reactions.borrow_mut();
                    if let Some(list) = index.and_then(|i| all.get_mut(i)) {
                        let toggled = ReactionBar::new(list).toggles(true).show(ui).toggled;
                        if let Some((emoji, on)) = toggled {
                            toggle_reaction(list, &emoji, on);
                        }
                    }
                })
                .width(460.0)
                .show(ui);
            samples.reactions = reactions.into_inner();
            samples.thread_asked = asked;
            if matches!(samples.thread_asked, Some((_, at)) if now - at < 0.2) {
                ui.ctx().request_repaint();
            }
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
        "Long thread",
        "Only the opener and the last two replies show until Show more; replies are indented and one is highlighted.",
        |ui| {
            if ui.button("Highlight the next reply").clicked() {
                samples.highlight = (samples.highlight + 1) % samples.long.len();
            }
            ui.add_space(8.0);
            let highlighted = samples.long.get(samples.highlight).map(|c| c.id.as_str());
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
        "Activity rows, an error, a resolved read-only thread, a collapsible thread and a new thread with a close button.",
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
}

/// Adds or removes the reader's reaction with `emoji`.
fn toggle_reaction(list: &mut Vec<Reaction>, emoji: &str, on: bool) {
    let me = "Ana Lopez";
    let existing = list.iter().position(|r| r.emoji() == emoji);
    let mut people: Vec<String> = existing
        .map(|i| list[i].names().to_vec())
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
        (Some(i), false) => list[i] = next,
        (None, false) => list.push(next),
        (None, true) => {}
    }
}

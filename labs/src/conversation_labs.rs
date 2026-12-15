//! Conversation labs: comment composers and threads, chat transcripts, message scrollers and
//! composers, and the chat.

use egui::Ui;
use rusty_components::{
    CommentComposer, CommentSubmission, MentionCandidate, MentionSearch, Switch, parse_mentions,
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

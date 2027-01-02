//! A card of questions an agent asks the reader: one at a time under tabs, answered by choosing
//! options, Other or their own words, then summed up once answered (`specs/CHAT-QUESTION.md`,
//! after ui-components' `ChatQuestion`).

mod answer;
mod model;
mod summary;

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use egui::{
    Align, Context, Frame, Id, Layout, Margin, Response, Sense, Stroke, Ui, accesskit::Role, vec2,
};
use rusty_theme::{Size, Theme, Weight};

pub use model::{
    ChatQuestionAnswer, ChatQuestionData, ChatQuestionItem, ChatQuestionOption, ChatQuestionStatus,
    QuestionSelection,
};

use crate::common::{
    memory::{self, memo},
    setters,
};
use crate::composer_drafts::{load_draft, store_draft};
use crate::markdown::document_plain_text;
use crate::{
    Announcer, Button, Glyph, InlineError, MarkdownBlock, MarkdownDocument, Politeness, Tabs,
    Variant, markdown_plain_text, parse_markdown, strings,
};
use model::{QuestionDraft, is_answered, normalize_draft, to_answer};

/// Where the host's handling of the last Submit or Dismiss stands (`onSubmit`'s promise).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum QuestionRequest {
    /// Nothing is in flight: the default.
    #[default]
    Idle,
    /// The host is still handling it: the card is submitting.
    Pending,
    /// The host refused it, with why when it says.
    Failed(Option<String>),
}

/// What marks an answered question's tab.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum AnsweredMark {
    /// A check before the label: the default.
    #[default]
    Icon,
    /// The success color alone.
    Style,
}

/// What a card reported this frame. The answers are the host's to record: the card stays pending
/// until its data says otherwise.
#[derive(Debug)]
pub struct ChatQuestionResponse {
    /// The card.
    pub response: Response,
    /// Submit was pressed (or Enter on the last question): one answer per question, in order.
    pub submitted: Option<Vec<ChatQuestionAnswer>>,
    /// Dismiss was pressed.
    pub dismissed: bool,
    /// The address of a link in the card the reader followed this frame, for the host to follow one of its
    /// own, such as `#record`: outside a web page a relative address is only reported.
    pub clicked_link: Option<String>,
}

/// What a card keeps between frames, by its id.
#[derive(Clone, Default)]
struct Kept {
    drafts: BTreeMap<String, QuestionDraft>,
    /// The drafts as they are saved, by question id.
    saved: BTreeMap<String, QuestionDraft>,
    /// The shown question's id.
    step: Option<String>,
    /// The link followed this frame.
    clicked_link: Option<String>,
    /// Answer fields that show their validation, by question id.
    asking: BTreeSet<String>,
    /// Move focus into the shown question's answer this frame.
    focus_answer: bool,
    /// Move focus to an option (or `OTHER`) or the Other field this frame.
    focus_option: Option<String>,
    focus_other: bool,
    /// The option focused last frame, for the preview.
    focused_option: Option<String>,
    announced: bool,
    was_pending: bool,
    /// Focus was inside the card at the end of last frame.
    focus_inside: bool,
    /// The last request was a dismissal.
    dismissing: bool,
    /// What Markdown images draw, as the host set it this frame.
    images: crate::MarkupImagePolicy,
}

impl Kept {
    /// What a card keeps when it first shows, with the drafts that were saved under `place`.
    fn restored(ctx: &Context, place: Option<Id>) -> Self {
        let saved: BTreeMap<String, QuestionDraft> = place
            .and_then(|place| load_draft(ctx, place, true))
            .unwrap_or_default();
        Self {
            drafts: saved.clone(),
            saved,
            ..Self::default()
        }
    }

    /// Saves the drafts of a `pending` card under `place` when they changed; a settled card keeps
    /// none (RC-CHAT-QUESTION-2.10).
    fn save(&mut self, ctx: &Context, place: Id, pending: bool) {
        let begun = |(id, draft): (&String, &QuestionDraft)| {
            (!draft.is_empty()).then(|| (id.clone(), draft.clone()))
        };
        let now: BTreeMap<_, _> = if pending {
            self.drafts.iter().filter_map(begun).collect()
        } else {
            BTreeMap::new()
        };
        if now != self.saved {
            self.saved.clone_from(&now);
            store_draft(ctx, place, true, (!now.is_empty()).then_some(now));
        }
    }

    /// Notes a link the reader followed in the card.
    fn follow(&mut self, link: Option<String>) {
        if link.is_some() {
            self.clicked_link = link;
        }
    }

    /// Whether the reader's draft answers `item`.
    fn answered(&self, item: &ChatQuestionItem) -> bool {
        self.drafts
            .get(&item.id)
            .is_some_and(|draft| is_answered(item, draft))
    }
}

/// The value standing for Other among a question's options.
pub(crate) const OTHER: &str = "\u{0}other";

/// A question split into its title and the blocks after it.
pub(crate) struct SplitQuestion {
    /// The words of its opening paragraph or heading, or of the whole question when it opens with
    /// another block.
    pub title: String,
    /// Whether the title is drawn as a heading; else `body` stands in its place.
    pub heads: bool,
    /// The blocks after it, which say more, or the whole question.
    pub body: Option<MarkdownDocument>,
}

/// The title of a question: the words of its opening paragraph or heading, and the blocks after
/// it, which say more. One that opens with a list, a table, a quote or code is all title: its words
/// name it and it is drawn as Markdown (RC-CHAT-QUESTION-1.2). Parsed once while the question is
/// drawn.
pub(crate) fn split_question(ctx: &Context, question: &str) -> Arc<SplitQuestion> {
    let id = Id::unique(("chat-question-split", question));
    memo(ctx, id, question, || {
        let document = parse_markdown(question);
        if let Some(MarkdownBlock::Paragraph(children) | MarkdownBlock::Heading { children, .. }) =
            document.children.first()
        {
            let title = markdown_plain_text(children).replace('\n', " ");
            let rest: Vec<MarkdownBlock> = document.children.into_iter().skip(1).collect();
            return Arc::new(SplitQuestion {
                title,
                heads: true,
                body: (!rest.is_empty()).then_some(MarkdownDocument { children: rest }),
            });
        }
        Arc::new(SplitQuestion {
            title: document_plain_text(&document),
            heads: document.children.is_empty(),
            body: (!document.children.is_empty()).then_some(document),
        })
    })
}

/// A card of questions (RC-CHAT-QUESTION-1): one question at a time under tabs, answered by
/// choosing options, Other or the reader's own words, with Back, Next, Submit and Dismiss; an
/// answered card sums the answers up and a dismissed one says so. The host records the answers
/// and the status, and reports how it handles them through [`ChatQuestion::request`].
#[must_use = "show it with `.show(ui)`"]
pub struct ChatQuestion<'a> {
    data: &'a ChatQuestionData,
    answerable: bool,
    dismissible: bool,
    mark: AnsweredMark,
    request: QuestionRequest,
    images: crate::MarkupImagePolicy,
    persist_key: Option<&'a str>,
}

impl<'a> ChatQuestion<'a> {
    /// The card of `data`.
    pub fn new(data: &'a ChatQuestionData) -> Self {
        Self {
            data,
            answerable: false,
            dismissible: false,
            mark: AnsweredMark::Icon,
            request: QuestionRequest::Idle,
            images: crate::MarkupImagePolicy::Show,
            persist_key: None,
        }
    }

    setters! {
        /// What Markdown images in the questions, options and answers draw
        /// (RC-CHAT-PARTS-2.6): the picture, fetched from its address once it comes near the view (the
        /// default), or, for writers the reader does not trust, a link, which fetches nothing until
        /// the reader follows it ([`crate::MarkupImagePolicy::Link`]).
        images(images: crate::MarkupImagePolicy) = images;
        /// Offers Submit (`onSubmit`); without it the card is read-only.
        answerable(answerable: bool) = answerable;
        /// Offers Dismiss (`onDismiss`).
        dismissible(dismissible: bool) = dismissible;
        /// What marks an answered question's tab.
        answered_mark(mark: AnsweredMark) => mark = mark;
        /// Where the host's handling of the last Submit or Dismiss stands.
        request(request: QuestionRequest) = request;
        /// Keeps what the reader chose and wrote under `key` (the conversation's) and the card's id
        /// until the card settles, in egui's memory, persisted with the `persistence` feature
        /// (RC-CHAT-QUESTION-2.10).
        persist_key(key: &'a str) = Some(key);
    }

    /// Draws the card.
    pub fn show(self, ui: &mut Ui) -> ChatQuestionResponse {
        let theme = Theme::of(ui);
        let tokens = theme.tokens;
        let id = ui.make_persistent_id(("rusty-chat-question", self.persist_key, &self.data.id));
        let place = self
            .persist_key
            .map(|key| Id::unique(("rusty-components/chat-question", key, self.data.id.as_str())));
        let mut kept: Kept =
            memory::load(ui.ctx(), id).unwrap_or_else(|| Kept::restored(ui.ctx(), place));
        let pending = self.data.status == ChatQuestionStatus::Pending;
        let mut out = ChatQuestionResponse {
            response: ui.response(),
            submitted: None,
            dismissed: false,
            clicked_link: None,
        };
        let first = self
            .data
            .questions
            .first()
            .map(|item| split_question(ui.ctx(), &item.question).title.clone())
            .unwrap_or_default();
        let name = strings::question_asked(&first, self.data.questions.len());
        // Focus that the card held, or lost with a pressed button, lands on the card once it
        // settles (RC-CHAT-QUESTION-2.6).
        let focused = ui.ctx().memory(egui::Memory::focused);
        let settle = !pending && kept.was_pending && (focused.is_none() || kept.focus_inside);
        let root_focused = focused == Some(id);
        // .ui-chat-question { gap: 12px; max-width: 640px; padding: 16px 18px; radius xl }
        let width = ui.available_width().min(640.0);
        let frame = Frame::new()
            .fill(theme.surface())
            .stroke(Stroke::new(1.0, theme.border()))
            .corner_radius(rusty_theme::radius(tokens.radius_xl))
            .inner_margin(Margin::symmetric(18, 16));
        let shown = crate::common::column(ui, width, |ui| {
            frame.show(ui, |ui| {
                // The padding and the 1 px border.
                ui.set_width((width - 38.0).max(0.0));
                ui.spacing_mut().item_spacing.y = 12.0;
                match self.data.status {
                    ChatQuestionStatus::Pending => self.pending(ui, id, &mut kept, &mut out),
                    ChatQuestionStatus::Answered => {
                        out.clicked_link = summary::answered(ui, self.data, self.images);
                    }
                    ChatQuestionStatus::Dismissed => summary::dismissed(ui, self.data),
                }
            })
        })
        .inner;
        let rect = shown.response.rect;
        let root = ui.interact(
            rect,
            id,
            if settle || root_focused {
                Sense::FOCUSABLE
            } else {
                Sense::hover()
            },
        );
        crate::common::access::info_labeled(&root, Role::Group, true, &name);
        if settle {
            root.request_focus();
        }
        if pending && !kept.announced {
            kept.announced = true;
            Announcer::new(id.with("announce")).announce(ui.ctx(), name, Politeness::Polite);
        }
        Announcer::new(id.with("announce")).show(ui);
        kept.was_pending = pending;
        kept.focus_inside = crate::focus::inside(ui, Some(rect));
        if let Some(place) = place {
            kept.save(ui.ctx(), place, pending);
        }
        memory::store(ui.ctx(), id, kept);
        out.response = root;
        out
    }

    /// A pending card: tabs, the shown question, why the last request failed, and the actions.
    fn pending(&self, ui: &mut Ui, id: Id, kept: &mut Kept, out: &mut ChatQuestionResponse) {
        let questions = &self.data.questions;
        let submitting = self.request == QuestionRequest::Pending;
        let editable = self.answerable && !submitting;
        if questions.is_empty() {
            self.actions(ui, kept, out, None, editable);
            return;
        }
        // The shown question: the kept one while it stands, else the first.
        let index = kept
            .step
            .as_ref()
            .and_then(|step| questions.iter().position(|item| item.id == *step))
            .unwrap_or(0);
        let mut step = index;
        self.tabs(ui, kept, &mut step);
        let Some(item) = questions.get(step) else {
            self.actions(ui, kept, out, None, editable);
            return;
        };
        kept.step = Some(item.id.clone());
        let draft = kept.drafts.get(&item.id).cloned().unwrap_or_default();
        let draft = normalize_draft(item, &draft);
        let enter = ui.push_id(("question", &item.id), |ui| {
            kept.images = self.images;
            answer::question(ui, id, item, draft, kept, editable)
        });
        out.clicked_link = kept.clicked_link.take();
        if let QuestionRequest::Failed(message) = &self.request {
            let message = message.clone().unwrap_or_else(|| {
                if kept.dismissing {
                    strings::ACTION_FAILED.to_owned()
                } else {
                    strings::QUESTION_SUBMIT_FAILED.to_owned()
                }
            });
            InlineError::new(message).show(ui);
        }
        self.actions(ui, kept, out, Some((step, enter.inner)), editable);
    }

    /// The tab list and the counter on one row (RC-CHAT-QUESTION-3.1, 3.2).
    fn tabs(&self, ui: &mut Ui, kept: &Kept, step: &mut usize) {
        let theme = Theme::of(ui);
        let tokens = theme.tokens;
        let questions = &self.data.questions;
        let count = questions.len();
        let counter = strings::question_counter(*step + 1, count);
        let counter_galley = crate::common::galley(
            ui,
            counter.as_str(),
            theme.font(tokens.font_size_sm, Weight::Regular),
        );
        let answered: Vec<bool> = questions.iter().map(|item| kept.answered(item)).collect();
        let labels: Vec<(usize, String)> = questions
            .iter()
            .enumerate()
            .map(|(index, item)| {
                (
                    index,
                    item.header
                        .clone()
                        .filter(|header| !header.trim().is_empty())
                        .unwrap_or_else(|| strings::question_step(index + 1)),
                )
            })
            .collect();
        let icons = answered
            .iter()
            .map(|done| answered_icon(*done, self.mark))
            .collect();
        let descriptions = answered
            .iter()
            .map(|done| done.then(|| strings::QUESTION_ANSWERED_TAB.to_owned()))
            .collect();
        let width = ui.available_width();
        // .ui-chat-question__tabs { grid-template-columns: 1fr auto; gap: 8px }
        let tabs_width = (width - counter_galley.size().x - 8.0).max(0.0);
        ui.allocate_ui_with_layout(vec2(width, 30.0), Layout::left_to_right(Align::Max), |ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            ui.allocate_ui_with_layout(
                vec2(tabs_width, 30.0),
                Layout::top_down(Align::Min),
                |ui| {
                    ui.set_width(tabs_width);
                    ui.add(
                        Tabs::new(step, labels)
                            .label(strings::QUESTION_STEPS)
                            .size(Size::Sm)
                            .icons(icons)
                            .descriptions(descriptions),
                    )
                },
            );
            // .ui-chat-question__progress { padding-bottom: 6px; muted; small }
            let (rect, counter_response) =
                ui.allocate_exact_size(vec2(counter_galley.size().x, 30.0), Sense::hover());
            ui.painter().galley(
                egui::pos2(rect.min.x, rect.max.y - 6.0 - counter_galley.size().y),
                counter_galley,
                theme.muted(),
            );
            let progress = strings::question_progress(*step + 1, count);
            crate::common::access::info_labeled(&counter_response, Role::Label, true, &progress);
        });
    }

    /// Back, Next or Submit, and Dismiss (RC-CHAT-QUESTION-2.2, 2.3, 3.4).
    fn actions(
        &self,
        ui: &mut Ui,
        kept: &mut Kept,
        out: &mut ChatQuestionResponse,
        shown: Option<(usize, bool)>,
        editable: bool,
    ) {
        let questions = &self.data.questions;
        let submitting = self.request == QuestionRequest::Pending;
        let count = questions.len();
        let all_answered = questions.iter().all(|item| kept.answered(item));
        let (step, enter) = shown.unwrap_or((0, false));
        let last = step + 1 >= count;
        let shown_answered =
            shown.is_some() && questions.get(step).is_some_and(|item| kept.answered(item));
        let stepped = count > 1;
        let has_actions = stepped || self.answerable || self.dismissible;
        if !has_actions {
            return;
        }
        let mut go: Option<usize> = None;
        let mut submit = false;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            if stepped && step > 0 {
                let back = ui.add_enabled(!submitting, Button::new(strings::BACK));
                if back.clicked() {
                    go = Some(step - 1);
                }
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                // Right to left: drawn last first, so Dismiss ends the row.
                let mut dismiss = None;
                if self.dismissible {
                    dismiss = Some(
                        ui.add(
                            Button::new(strings::DISMISS)
                                .variant(Variant::Ghost)
                                .enabled(!submitting),
                        ),
                    );
                }
                if !last && stepped {
                    let next = ui.add(
                        Button::new(strings::NEXT)
                            .variant(Variant::Primary)
                            .enabled(!self.answerable || shown_answered)
                            .focusable_when_disabled(true)
                            .tooltip(if self.answerable && !shown_answered {
                                strings::QUESTION_ANSWER_TO_CONTINUE
                            } else {
                                strings::NEXT
                            }),
                    );
                    if next.clicked() && (!self.answerable || shown_answered) {
                        go = Some(step + 1);
                    }
                } else if self.answerable && count > 0 {
                    let button = ui.add(
                        Button::new(strings::QUESTION_SUBMIT)
                            .variant(Variant::Primary)
                            .enabled(all_answered)
                            .pending(submitting)
                            .focusable_when_disabled(true)
                            .tooltip(if all_answered {
                                strings::QUESTION_SUBMIT
                            } else {
                                strings::QUESTION_ANSWER_ALL_TO_SUBMIT
                            }),
                    );
                    if button.clicked() && all_answered && !submitting {
                        submit = true;
                    }
                }
                if dismiss.is_some_and(|dismiss| dismiss.clicked()) && !submitting {
                    out.dismissed = true;
                }
            });
        });
        // Enter in an answer field goes on as the primary button would (RC-CHAT-QUESTION-2.4).
        if enter && editable && shown_answered {
            if let Some(open) = questions.iter().position(|item| !kept.answered(item)) {
                go = Some(if last { open } else { step + 1 });
            } else if last {
                submit = true;
            } else {
                go = Some(step + 1);
            }
        }
        if let Some(question) = go.and_then(|next| questions.get(next)) {
            kept.step = Some(question.id.clone());
            kept.focus_answer = true;
            ui.ctx().request_repaint();
        }
        if out.dismissed {
            kept.dismissing = true;
        }
        if submit {
            kept.dismissing = false;
            out.submitted = Some(
                questions
                    .iter()
                    .map(|item| {
                        to_answer(
                            item,
                            &kept.drafts.get(&item.id).cloned().unwrap_or_default(),
                        )
                    })
                    .collect(),
            );
        }
    }
}

/// The glyph of a question's tab: a check once answered, unless the mark is the style alone
/// (RC-CHAT-QUESTION-3.3, RC-CHAT-3.4).
fn answered_icon(answered: bool, mark: AnsweredMark) -> Option<Glyph> {
    (answered && mark == AnsweredMark::Icon).then_some(Glyph::Check)
}

#[cfg(test)]
mod tests {
    use super::*;

    // RC-CHAT-QUESTION-3.3, RC-CHAT-3.4: a check marks an answered tab unless the style alone does.
    #[test]
    fn answered_tabs_take_a_check_by_their_mark() {
        assert_eq!(answered_icon(true, AnsweredMark::Icon), Some(Glyph::Check));
        assert_eq!(answered_icon(true, AnsweredMark::Style), None);
        assert_eq!(answered_icon(false, AnsweredMark::Icon), None);
    }

    // RC-CHAT-QUESTION-1.2: the title and body, parsed once while the question is drawn.
    #[test]
    fn splits_a_question_once_while_drawn() {
        let ctx = Context::default();
        let mut split = Vec::new();
        for _ in 0..2 {
            let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
                split.push(split_question(ui.ctx(), "**Which** one?\n\nPick *one*."));
            });
            output.textures_delta.clear();
        }
        assert_eq!(split[0].title, "Which one?");
        assert!(split[0].body.is_some());
        assert!(Arc::ptr_eq(&split[0], &split[1]));
    }
}

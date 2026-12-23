//! The parts of one message, each drawn by the widget for its kind, consecutive reasoning and tool
//! calls folded into groups of steps (`specs/CHAT-PARTS.md`, after ui-components' `ChatParts`).

mod grouping;
mod part;

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};

use egui::{
    Align, Layout, Response, Sense, Ui, UiBuilder, accesskit::Role, text::TextFormat, vec2,
};
use rusty_theme::{Theme, Weight};

pub use part::{
    ChatCodePart, ChatCustomPart, ChatDiffPart, ChatFilesPart, ChatPart, ChatPlanPart,
    ChatReasoningPart, ChatSourcesPart, ChatTextFormat, ChatTextPart, ChatToolCallPart, TextStatus,
    ToolGrouping,
};

#[cfg(feature = "math")]
use crate::common::memory::memo;
use crate::{
    AnsweredMark, AttachmentList, ChatPlan, ChatQuestion, ChatQuestionAnswer, ChatReasoning,
    ChatSource, ChatSources, ChatSteps, ChatToolCall, ChatToolKind, CodeBlock, Denial, Glyph,
    Markdown, MarkdownBlock, MessageReferenceData, MessageReferencePresentation,
    MessageReferenceResolver, MessageToken, QuestionRequest, TextDiff, TokenKind, ToolCallData,
    ToolCallStatus, ToolCallVariant,
    chat_text_tokens::{
        TokenPiece, list_text_tokens, restore_token_labels, split_text_tokens, token_format,
        token_label,
    },
    message_reference::{ChipLayout, chip_text, interact_chip, paint_spans},
};
pub use grouping::{ChatToolGroup, ChatToolGroupLabels, ToolGroupLabelsFn};
pub(crate) use grouping::{PartsItem, group_chat_parts};
use grouping::{
    count_undone, describe_tool_group, is_awaiting_approval, is_step_active, steps_title,
    summarize_steps,
};

/// A question or approval within its conversation: the message and the part.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ChatRequestTarget {
    /// The message's id.
    pub message_id: String,
    /// The part's id.
    pub part_id: String,
}

/// The reader's open and closed choices: by part id, and by each group's first step's id
/// (RC-CHAT-PARTS-6).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "persistence", derive(serde::Serialize, serde::Deserialize))]
pub struct ChatPartsExpansion {
    /// Choices by part id.
    pub parts: BTreeMap<String, bool>,
    /// Choices by group id.
    pub groups: BTreeMap<String, bool>,
}

/// What a tool renderer's drawing replaces.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ToolReplaces {
    /// The card's body: the card keeps its title, status, error and approval. The default.
    #[default]
    Body,
    /// The whole card.
    Card,
}

/// A decision a tool renderer's own drawing made.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ToolDecision {
    /// Approve the call.
    Approve,
    /// Deny it, with the reader's reason.
    Deny(Denial),
    /// Always allow its tool.
    AlwaysAllow,
}

/// The host's drawing of one tool's calls; it answers a decision its own controls made.
pub type ToolRenderFn<'a> = Box<dyn FnMut(&mut Ui, &ToolCallData) -> Option<ToolDecision> + 'a>;

/// The host's drawing of a custom part.
pub type RenderPartFn<'a> = Box<dyn FnMut(&mut Ui, &ChatCustomPart) + 'a>;

/// Code the reader applied: the block's value and the part it came from, a fenced block of a
/// text part as a code part made from its fence.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppliedCode {
    /// The code.
    pub code: String,
    /// The part, or the fence as one.
    pub part: ChatCodePart,
}

/// What the parts reported this frame. Decisions are the host's: it records them in the parts.
#[derive(Debug)]
pub struct ChatPartsResponse {
    /// The parts.
    pub response: Response,
    /// A tool call the reader approved.
    pub approved: Option<ChatRequestTarget>,
    /// A tool call the reader denied, with the reason they gave.
    pub denied: Option<(ChatRequestTarget, Denial)>,
    /// A tool call whose tool the reader always allows.
    pub always_allowed: Option<ChatRequestTarget>,
    /// A failed upload whose Retry was pressed, by attachment id.
    pub retried_attachment: Option<String>,
    /// Code whose Apply was pressed.
    pub applied_code: Option<AppliedCode>,
    /// The address of a link in the text, reasoning or a question the reader followed this
    /// frame, a record reference's and a citation's included, for the host to follow one of its
    /// own, such as `#record`: outside a web page a relative address is only reported.
    pub clicked_link: Option<String>,
    /// The reader's choices changed this frame (`onExpandedPartsChange`).
    pub expansion_changed: bool,
    /// A question part the reader answered, with the answers (`onAnswerQuestion`).
    pub answered: Option<(ChatRequestTarget, Vec<ChatQuestionAnswer>)>,
    /// A question part the reader dismissed (`onDismissQuestion`).
    pub dismissed_question: Option<ChatRequestTarget>,
}

/// The parts of one message, in order, each drawn by the widget for its kind (RC-CHAT-PARTS-1).
/// Consecutive reasoning and tool calls fold into a group of steps that runs while the message
/// streams; text, reasoning, tool calls with their approvals and renderers, plans, sources,
/// files, code, diffs and custom parts draw as their own widgets. The host owns the parts and
/// records the reader's decisions, which the response reports.
#[must_use = "show it with `.show(ui)`"]
pub struct ChatParts<'a> {
    message_id: &'a str,
    parts: &'a [ChatPart],
    streaming: bool,
    text_format: ChatTextFormat,
    expands_activity: bool,
    animated_tool_glyphs: bool,
    approve: bool,
    deny: bool,
    always: bool,
    retries: bool,
    apply: Option<String>,
    glyphs: Vec<(String, Glyph)>,
    renderers: Vec<(String, ToolReplaces, ToolRenderFn<'a>)>,
    render_part: Option<RenderPartFn<'a>>,
    expansion: Option<&'a mut ChatPartsExpansion>,
    questions: Questions,
    references: Option<MessageReferenceResolver<'a>>,
    group_labels: Option<ToolGroupLabelsFn<'a>>,
    math: bool,
    images: crate::MarkupImagePolicy,
    #[cfg(feature = "math")]
    math_renderer: Option<crate::MathRenderer<'a>>,
}

/// How question parts take answers.
#[derive(Clone, Default)]
struct Questions {
    answerable: bool,
    dismissible: bool,
    mark: AnsweredMark,
    requests: Vec<(String, QuestionRequest)>,
}

impl<'a> ChatParts<'a> {
    /// The `parts` of message `message_id`, which keys their state and names them in responses.
    pub fn new(message_id: &'a str, parts: &'a [ChatPart]) -> Self {
        Self {
            message_id,
            parts,
            streaming: false,
            text_format: ChatTextFormat::Markdown,
            expands_activity: true,
            animated_tool_glyphs: true,
            approve: false,
            deny: false,
            always: false,
            retries: false,
            apply: None,
            glyphs: Vec::new(),
            renderers: Vec::new(),
            render_part: None,
            expansion: None,
            questions: Questions::default(),
            references: None,
            group_labels: None,
            math: true,
            images: crate::MarkupImagePolicy::Show,
            #[cfg(feature = "math")]
            math_renderer: None,
        }
    }

    /// Labels each automatic group of tool calls from its kinds, statuses and progress
    /// (`toolGroupLabels`, RC-CHAT-PARTS-5.4), such as "Inspecting…" then "Inspected" for a group
    /// that only reads and searches; `None` keeps a group's default labels.
    pub fn tool_group_labels(mut self, labels: ToolGroupLabelsFn<'a>) -> Self {
        self.group_labels = Some(labels);
        self
    }

    /// Draws reference tokens as record chips with what `resolve` returns for each
    /// (`getReference`, RC-CHAT-PARTS-2.4): without it, or when it returns nothing, a reference
    /// draws as a pill of its label.
    pub fn references(mut self, resolve: MessageReferenceResolver<'a>) -> Self {
        self.references = Some(resolve);
        self
    }

    /// Question parts take answers, reported in `answered` (`onAnswerQuestion`); without it they
    /// are read-only.
    pub fn answers_questions(mut self, answerable: bool) -> Self {
        self.questions.answerable = answerable;
        self
    }

    /// Question parts offer Dismiss, reported in `dismissed_question` (`onDismissQuestion`).
    pub fn dismisses_questions(mut self, dismissible: bool) -> Self {
        self.questions.dismissible = dismissible;
        self
    }

    /// What marks an answered question's tab (`questionAnsweredMark`).
    pub fn question_answered_mark(mut self, mark: AnsweredMark) -> Self {
        self.questions.mark = mark;
        self
    }

    /// Where the host's handling of question part `part_id`'s last answer or dismissal stands.
    pub fn question_request(
        mut self,
        part_id: impl Into<String>,
        request: QuestionRequest,
    ) -> Self {
        self.questions.requests.push((part_id.into(), request));
        self
    }

    /// The message still streams: a group of steps at its end runs.
    pub fn streaming(mut self, streaming: bool) -> Self {
        self.streaming = streaming;
        self
    }

    /// What Markdown images in text, reasoning and questions draw
    /// (RC-CHAT-PARTS-2.6): the picture, fetched from its address once it comes near the view (the
    /// default), or, for writers the reader does not trust, a link, which fetches nothing until
    /// the reader follows it ([`crate::MarkupImagePolicy::Link`]).
    pub fn images(mut self, images: crate::MarkupImagePolicy) -> Self {
        self.images = images;
        self
    }

    /// Whether Markdown text typesets `$…$` and `$$…$$` as math, with the comments' rules
    /// (RC-CHAT-PARTS-2.5): on by default; off keeps the dollars as text. Plain text never reads
    /// math, nor does a build without the `math` feature.
    pub fn math(mut self, math: bool) -> Self {
        self.math = math;
        self
    }

    /// Typesets math with `renderer` instead of [`crate::render_latex_math`].
    #[cfg(feature = "math")]
    pub fn math_renderer(mut self, renderer: crate::MathRenderer<'a>) -> Self {
        self.math_renderer = Some(renderer);
        self
    }

    /// How text parts without their own format draw; Markdown by default.
    pub fn text_format(mut self, format: ChatTextFormat) -> Self {
        self.text_format = format;
        self
    }

    /// Reasoning and groups open on their own while they run (the default); without it they
    /// stay closed.
    pub fn expands_activity(mut self, expands: bool) -> Self {
        self.expands_activity = expands;
        self
    }

    /// Unless false (the default is true), running tool calls and groups of steps show their
    /// kind's animated glyph in place of the spinner (`animatedToolGlyphs`, RC-GLYPH-3.4).
    pub fn animated_tool_glyphs(mut self, animates: bool) -> Self {
        self.animated_tool_glyphs = animates;
        self
    }

    /// Offers Approve while a call's approval waits (`onApprove`).
    pub fn approvable(mut self, approve: bool) -> Self {
        self.approve = approve;
        self
    }

    /// Offers Deny while a call's approval waits (`onDeny`).
    pub fn deniable(mut self, deny: bool) -> Self {
        self.deny = deny;
        self
    }

    /// Offers Always allow while a call's approval waits (`onAlwaysAllow`).
    pub fn always_allowable(mut self, always: bool) -> Self {
        self.always = always;
        self
    }

    /// Failed uploads offer Retry (`onRetryAttachment`).
    pub fn retries_attachments(mut self, retries: bool) -> Self {
        self.retries = retries;
        self
    }

    /// Code parts and fenced code in text show Apply, named `label` or "Apply" (`onApplyCode`).
    pub fn apply_code(mut self, label: Option<&str>) -> Self {
        self.apply = Some(label.unwrap_or(crate::strings::CODE_BLOCK_APPLY).to_owned());
        self
    }

    /// Shows `glyph` on calls of tool `name` once they succeed (`toolGlyphs`).
    pub fn tool_glyph(mut self, name: impl Into<String>, glyph: Glyph) -> Self {
        self.glyphs.push((name.into(), glyph));
        self
    }

    /// Draws the calls of tool `name` with `render`, in place of the card's body or the whole
    /// card (`toolRenderers`).
    pub fn tool_renderer(
        mut self,
        name: impl Into<String>,
        replaces: ToolReplaces,
        render: impl FnMut(&mut Ui, &ToolCallData) -> Option<ToolDecision> + 'a,
    ) -> Self {
        self.renderers
            .push((name.into(), replaces, Box::new(render)));
        self
    }

    /// Draws custom parts; without it they draw nothing (`renderPart`).
    pub fn render_part(mut self, render: impl FnMut(&mut Ui, &ChatCustomPart) + 'a) -> Self {
        self.render_part = Some(Box::new(render));
        self
    }

    /// Holds the reader's choices with the caller (`expandedParts`), so they outlive the
    /// widget, as in a windowed transcript.
    pub fn expansion(mut self, expansion: &'a mut ChatPartsExpansion) -> Self {
        self.expansion = Some(expansion);
        self
    }

    /// Draws the parts.
    pub fn show(self, ui: &mut Ui) -> ChatPartsResponse {
        let id = ui.make_persistent_id(("rusty-chat-parts", self.message_id));
        let held = self.expansion.is_some();
        let mut own: ChatPartsExpansion = if held {
            ChatPartsExpansion::default()
        } else {
            ui.data(|data| data.get_temp(id)).unwrap_or_default()
        };
        // Borrowed when one part holds the sources, as usual.
        let mut sources = self.parts.iter().filter_map(|part| match part {
            ChatPart::Sources(sources) => Some(sources.sources.as_slice()),
            ChatPart::Text(_)
            | ChatPart::Reasoning(_)
            | ChatPart::ToolCall(_)
            | ChatPart::Question(_)
            | ChatPart::Plan(_)
            | ChatPart::Files(_)
            | ChatPart::Code(_)
            | ChatPart::Diff(_)
            | ChatPart::Custom(_) => None,
        });
        let citations: Cow<'_, [ChatSource]> = match (sources.next(), sources.next()) {
            (None, _) => Cow::Borrowed(&[]),
            (Some(only), None) => Cow::Borrowed(only),
            (Some(first), Some(second)) => Cow::Owned(
                [first, second]
                    .into_iter()
                    .chain(sources)
                    .flatten()
                    .cloned()
                    .collect(),
            ),
        };
        let items = group_chat_parts(self.parts);
        let store = match self.expansion {
            Some(expansion) => expansion,
            None => &mut own,
        };
        let mut drawer = Drawer {
            message_id: self.message_id,
            text_format: self.text_format,
            expands_activity: self.expands_activity,
            animated_tool_glyphs: self.animated_tool_glyphs,
            approve: self.approve,
            deny: self.deny,
            always: self.always,
            retries: self.retries,
            apply: self.apply,
            glyphs: self.glyphs,
            renderers: self.renderers,
            render_part: self.render_part,
            questions: self.questions,
            references: self.references,
            group_labels: self.group_labels,
            math: self.math,
            images: self.images,
            #[cfg(feature = "math")]
            math_renderer: self.math_renderer,
            citations,
            store,
            out: Outcome::default(),
        };
        let awaiting_id = id.with("awaiting");
        let seen: BTreeSet<String> = ui
            .data(|data| data.get_temp(awaiting_id))
            .unwrap_or_default();
        let mut awaiting = BTreeSet::new();
        let count = items.len();
        // Under the message's own id: the parts of another message beside it have the same keys.
        let inner = ui.scope_builder(
            UiBuilder::new()
                .scope_id(id.with("parts"))
                .layout(Layout::top_down(Align::Min)),
            |ui| {
                // .ui-chat-parts { gap: 8px }
                ui.spacing_mut().item_spacing.y = 8.0;
                for (position, item) in items.iter().enumerate() {
                    match item {
                        PartsItem::Part {
                            index,
                            part,
                            source_start,
                        } => {
                            ui.push_id(part.key(*index), |ui| {
                                drawer.part(ui, part, *source_start);
                            });
                        }
                        PartsItem::Steps { id, steps } => {
                            // A call that starts waiting opens its group, as if the reader had
                            // (RC-CHAT-PARTS-5.3).
                            for (_, step) in steps {
                                if is_awaiting_approval(step) {
                                    let call = step.id().unwrap_or_default().to_owned();
                                    if !seen.contains(&call)
                                        && drawer.store.groups.get(*id) != Some(&true)
                                    {
                                        drawer.store.groups.insert((*id).to_owned(), true);
                                        drawer.out.expansion_changed = true;
                                    }
                                    awaiting.insert(call);
                                }
                            }
                            let running = self.streaming
                                && (position + 1 == count
                                    || steps.iter().any(|(_, step)| is_step_active(step)));
                            ui.push_id(("steps", *id), |ui| {
                                drawer.steps(ui, id, steps, running);
                            });
                        }
                    }
                }
            },
        );
        if awaiting != seen {
            ui.data_mut(|data| data.insert_temp(awaiting_id, awaiting));
        }
        let out = drawer.out;
        if !held {
            ui.data_mut(|data| data.insert_temp(id, own));
        }
        ChatPartsResponse {
            response: inner.response,
            approved: out.approved,
            denied: out.denied,
            always_allowed: out.always_allowed,
            retried_attachment: out.retried_attachment,
            applied_code: out.applied_code,
            clicked_link: out.clicked_link,
            expansion_changed: out.expansion_changed,
            answered: out.answered,
            dismissed_question: out.dismissed_question,
        }
    }
}

/// What the parts report, gathered while drawing.
#[derive(Default)]
struct Outcome {
    approved: Option<ChatRequestTarget>,
    denied: Option<(ChatRequestTarget, Denial)>,
    always_allowed: Option<ChatRequestTarget>,
    retried_attachment: Option<String>,
    applied_code: Option<AppliedCode>,
    clicked_link: Option<String>,
    expansion_changed: bool,
    answered: Option<(ChatRequestTarget, Vec<ChatQuestionAnswer>)>,
    dismissed_question: Option<ChatRequestTarget>,
}

/// What every part draws with: the message's options, the choices and what was reported.
struct Drawer<'d, 'a> {
    message_id: &'a str,
    text_format: ChatTextFormat,
    expands_activity: bool,
    animated_tool_glyphs: bool,
    approve: bool,
    deny: bool,
    always: bool,
    retries: bool,
    apply: Option<String>,
    glyphs: Vec<(String, Glyph)>,
    renderers: Vec<(String, ToolReplaces, ToolRenderFn<'a>)>,
    render_part: Option<RenderPartFn<'a>>,
    questions: Questions,
    references: Option<MessageReferenceResolver<'a>>,
    group_labels: Option<ToolGroupLabelsFn<'a>>,
    math: bool,
    images: crate::MarkupImagePolicy,
    #[cfg(feature = "math")]
    math_renderer: Option<crate::MathRenderer<'a>>,
    citations: Cow<'d, [ChatSource]>,
    store: &'d mut ChatPartsExpansion,
    out: Outcome,
}

impl Drawer<'_, '_> {
    fn target(&self, part_id: &str) -> ChatRequestTarget {
        ChatRequestTarget {
            message_id: self.message_id.to_owned(),
            part_id: part_id.to_owned(),
        }
    }

    /// Reports a link the reader followed in a part.
    fn follow(&mut self, link: Option<String>) {
        if link.is_some() {
            self.out.clicked_link = link;
        }
    }

    /// Records a reader's choice by part id.
    fn choose(&mut self, part_id: &str, toggled: Option<bool>) {
        if let Some(open) = toggled {
            self.store.parts.insert(part_id.to_owned(), open);
            self.out.expansion_changed = true;
        }
    }

    /// One part, drawn by the widget for its kind (RC-CHAT-PARTS-2 to 4).
    fn part(&mut self, ui: &mut Ui, part: &ChatPart, source_start: usize) {
        match part {
            ChatPart::Text(text) => self.text(ui, text),
            ChatPart::Reasoning(reasoning) => self.reasoning(ui, reasoning),
            ChatPart::ToolCall(call) => self.tool_call(ui, call),
            ChatPart::Question(question) => {
                let request = self
                    .questions
                    .requests
                    .iter()
                    .find(|(id, _)| *id == question.id)
                    .map(|(_, request)| request.clone())
                    .unwrap_or_default();
                let response = ChatQuestion::new(question)
                    .answerable(self.questions.answerable)
                    .dismissible(self.questions.dismissible)
                    .answered_mark(self.questions.mark)
                    .images(self.images)
                    .request(request)
                    .show(ui);
                self.follow(response.clicked_link);
                let target = self.target(&question.id);
                if let Some(answers) = response.submitted {
                    self.out.answered = Some((target.clone(), answers));
                }
                if response.dismissed {
                    self.out.dismissed_question = Some(target);
                }
            }
            ChatPart::Plan(plan) => {
                ChatPlan::new(&plan.id, &plan.steps)
                    .title(plan.title.as_deref())
                    .show(ui);
            }
            ChatPart::Sources(sources) => self.sources(ui, sources, source_start),
            ChatPart::Files(files) => {
                let response = AttachmentList::new(&files.attachments)
                    .retries(self.retries)
                    .id_salt("files")
                    .show(ui);
                if response.retried.is_some() {
                    self.out.retried_attachment = response.retried;
                }
            }
            ChatPart::Code(code) => {
                let mut block = CodeBlock::new(&code.code)
                    .id_salt("code")
                    .variant(code.variant)
                    .in_reply();
                if let Some(language) = &code.language {
                    block = block.language(language.clone());
                }
                if let Some(title) = &code.title {
                    block = block.title(title.clone());
                }
                if let Some(label) = &self.apply {
                    block = block.apply(Some(label));
                }
                if let Some(applied) = block.show(ui).applied {
                    self.out.applied_code = Some(AppliedCode {
                        code: applied,
                        part: code.clone(),
                    });
                }
            }
            ChatPart::Diff(diff) => diff_part(ui, diff),
            ChatPart::Custom(custom) => {
                if let Some(render) = &mut self.render_part {
                    render(ui, custom);
                }
            }
        }
    }

    /// A text part: Markdown with citations, code blocks and pills, or plain text with its line
    /// breaks and pills (RC-CHAT-PARTS-2).
    fn text(&mut self, ui: &mut Ui, part: &ChatTextPart) {
        let format = part.format.unwrap_or(self.text_format);
        let response = match format {
            ChatTextFormat::Plain => {
                let (response, followed) = plain_text(ui, part, self.references);
                self.follow(followed);
                response
            }
            ChatTextFormat::Markdown => {
                #[cfg(feature = "math")]
                let found = self.math.then(|| {
                    // The math is found once while the text stays as it is.
                    let id = ui.make_persistent_id("text-math");
                    memo(ui.ctx(), id, &(&part.text, &part.tokens), || {
                        std::sync::Arc::new(crate::markdown::math_tokens(&part.text, &part.tokens))
                    })
                });
                #[cfg(feature = "math")]
                let tokens: &[MessageToken] = found.as_ref().map_or(&part.tokens, |f| &f.tokens);
                #[cfg(not(feature = "math"))]
                let tokens: &[MessageToken] = {
                    // Without the `math` feature no text reads math.
                    let _ = self.math;
                    &part.tokens
                };
                // Only code blocks read them.
                let labels = std::cell::LazyCell::new(|| -> Vec<String> {
                    list_text_tokens(&part.text, tokens)
                        .into_iter()
                        .map(token_label)
                        .collect()
                });
                let apply = self.apply.clone();
                let mut applied = None;
                let mut block_index = 0;
                let mut render = |ui: &mut Ui, block: &MarkdownBlock| {
                    let MarkdownBlock::CodeBlock { language, text } = block else {
                        return false;
                    };
                    block_index += 1;
                    let restored = if labels.is_empty() {
                        Cow::Borrowed(text.as_str())
                    } else {
                        Cow::Owned(restore_token_labels(text, &labels))
                    };
                    let code = restored.strip_suffix('\n').unwrap_or(&restored);
                    let plain = language
                        .as_deref()
                        .is_none_or(|language| matches!(language, "text" | "txt" | "plain"));
                    let mut view = CodeBlock::new(code)
                        .id_salt(("fence", block_index))
                        .wrap(plain)
                        .in_reply();
                    if let Some(language) = language {
                        view = view.language(language.clone());
                    }
                    if let Some(label) = &apply {
                        view = view.apply(Some(label));
                    }
                    if let Some(value) = view.show(ui).applied {
                        applied = Some(AppliedCode {
                            code: value,
                            part: ChatCodePart {
                                code: code.to_owned(),
                                language: language.clone(),
                                ..ChatCodePart::default()
                            },
                        });
                    }
                    true
                };
                let mut markdown = Markdown::new("text", part.text.as_str())
                    .citations(&self.citations)
                    .images(self.images)
                    .tokens(tokens);
                #[cfg(feature = "math")]
                if let Some(found) = &found {
                    markdown = markdown.math(crate::markdown::MarkdownMath {
                        tokens: &found.math,
                        renderer: self.math_renderer,
                    });
                }
                if let Some(resolve) = self.references {
                    markdown = markdown.references(resolve);
                }
                let shown = markdown.render_block(&mut render).show(ui);
                self.follow(shown.clicked_link);
                if applied.is_some() {
                    self.out.applied_code = applied;
                }
                shown.response
            }
        };
        if part.status == TextStatus::Streaming {
            ui.ctx()
                .accesskit_node_builder(response.id, egui::accesskit::Node::set_busy);
        }
    }

    /// A reasoning part, keeping the reader's choice by its id.
    fn reasoning(&mut self, ui: &mut Ui, part: &ChatReasoningPart) {
        let mut choice = self.store.parts.get(&part.id).copied();
        let response = ChatReasoning::new(("reasoning", &part.id), &part.text)
            .status(part.status)
            .title(part.title.as_deref())
            .duration_ms(part.duration_ms)
            .format(part.format)
            .images(self.images)
            .expanded(&mut choice)
            .expands_automatically(self.expands_activity)
            .show(ui);
        self.choose(&part.id, response.toggled);
        self.follow(response.clicked_link);
    }

    /// A tool call as a row, or the host's drawing of it (RC-CHAT-PARTS-3).
    fn tool_call(&mut self, ui: &mut Ui, part: &ChatToolCallPart) {
        let call = &part.call;
        let target = self.target(&call.id);
        let renderer = self
            .renderers
            .iter_mut()
            .find(|(name, _, _)| *name == call.name);
        let decision = match renderer {
            Some((_, ToolReplaces::Card, render)) => render(ui, call),
            renderer => {
                let mut body_decision = None;
                let mut choice = Some(
                    self.store
                        .parts
                        .get(&call.id)
                        .copied()
                        .or(part.default_expanded)
                        .unwrap_or(call.status == ToolCallStatus::ApprovalRequested),
                );
                let glyph = self
                    .glyphs
                    .iter()
                    .find(|(name, _)| *name == call.name)
                    .map(|(_, glyph)| *glyph);
                let mut view = ChatToolCall::new(call)
                    .variant(ToolCallVariant::Row)
                    .glyph(glyph)
                    .animates_glyph(self.animated_tool_glyphs)
                    .expanded(&mut choice)
                    .approvable(self.approve)
                    .deniable(self.deny)
                    .always_allowable(self.always);
                if let Some((_, _, render)) = renderer {
                    let decided = &mut body_decision;
                    view = view.body(move |ui| *decided = render(ui, call));
                }
                let response = view.show(ui);
                let mut decision = body_decision;
                if response.approved {
                    decision = Some(ToolDecision::Approve);
                }
                if let Some(denial) = response.denied {
                    decision = Some(ToolDecision::Deny(denial));
                }
                if response.always_allowed {
                    decision = Some(ToolDecision::AlwaysAllow);
                }
                self.choose(&call.id, response.toggled);
                decision
            }
        };
        match decision {
            Some(ToolDecision::Approve) => self.out.approved = Some(target),
            Some(ToolDecision::Deny(denial)) => self.out.denied = Some((target, denial)),
            Some(ToolDecision::AlwaysAllow) => self.out.always_allowed = Some(target),
            None => {}
        }
    }

    /// A sources part, numbered on from earlier ones; collapsed until the reader opens it, the
    /// choice kept by its id when it has one (RC-CHAT-PARTS-4.2).
    fn sources(&mut self, ui: &mut Ui, part: &ChatSourcesPart, start: usize) {
        let list = ChatSources::new("sources", &part.sources).start(start);
        match &part.id {
            Some(id) => {
                let mut open = self.store.parts.get(id).copied().unwrap_or(false);
                let response = list.expanded(&mut open).show(ui);
                self.choose(id, response.toggled);
            }
            None => {
                list.show(ui);
            }
        }
    }

    /// A group of steps: open while it runs or a call in it waits for approval, unless the
    /// reader chose otherwise, and collapsed afterwards (RC-CHAT-PARTS-5).
    fn steps(&mut self, ui: &mut Ui, id: &str, steps: &[(usize, &ChatPart)], running: bool) {
        let actions = summarize_steps(steps);
        let group = describe_tool_group(steps, running);
        let labels = self.group_labels.and_then(|labels| labels(&group));
        // A host-labelled group of one kind is led by that kind's glyph.
        let glyph_kind = labels.as_ref().and_then(|labels| {
            labels.glyph_kind.or(match group.kinds.as_slice() {
                &[kind] => Some(kind),
                _ => None,
            })
        });
        let running_label = labels.as_ref().and_then(|labels| labels.running.as_deref());
        let complete_label = labels
            .as_ref()
            .and_then(|labels| labels.complete.as_deref());
        let mut choice = self.store.groups.get(id).copied();
        let response = ChatSteps::new(id)
            .running(running)
            .running_kind(running_kind(steps))
            .animates_glyph(self.animated_tool_glyphs)
            .title(running_label.or(steps_title(steps)))
            .complete_label(complete_label)
            .glyph_kind(glyph_kind)
            .actions(&actions)
            .undone_count(count_undone(steps))
            .expanded(&mut choice)
            .expands_automatically(self.expands_activity)
            .show(ui, |ui| {
                for (index, step) in steps {
                    ui.push_id(step.key(*index), |ui| match step {
                        ChatPart::Reasoning(reasoning) => self.reasoning(ui, reasoning),
                        ChatPart::ToolCall(call) => self.tool_call(ui, call),
                        ChatPart::Text(_)
                        | ChatPart::Question(_)
                        | ChatPart::Plan(_)
                        | ChatPart::Sources(_)
                        | ChatPart::Files(_)
                        | ChatPart::Code(_)
                        | ChatPart::Diff(_)
                        | ChatPart::Custom(_) => {}
                    });
                }
            });
        if let Some(open) = response.toggled {
            self.store.groups.insert(id.to_owned(), open);
            self.out.expansion_changed = true;
        }
    }
}

/// The kind of a group's latest running tool call (`findRunningKind`).
fn running_kind(steps: &[(usize, &ChatPart)]) -> Option<ChatToolKind> {
    steps.iter().rev().find_map(|(_, step)| match step {
        ChatPart::ToolCall(call) if call.call.status == ToolCallStatus::Running => {
            Some(call.call.kind)
        }
        ChatPart::Text(_)
        | ChatPart::Reasoning(_)
        | ChatPart::ToolCall(_)
        | ChatPart::Question(_)
        | ChatPart::Plan(_)
        | ChatPart::Sources(_)
        | ChatPart::Files(_)
        | ChatPart::Code(_)
        | ChatPart::Diff(_)
        | ChatPart::Custom(_) => None,
    })
}

/// Plain text with its line breaks and pills: `.ui-chat-parts__text[data-format='plain']
/// { line-height: 1.5 }`; and the address of a reference's link the reader followed.
fn plain_text(
    ui: &mut Ui,
    part: &ChatTextPart,
    references: Option<MessageReferenceResolver<'_>>,
) -> (Response, Option<String>) {
    let theme = Theme::of(ui);
    let tokens = theme.tokens;
    let size = tokens.font_size;
    let color = ui
        .style()
        .visuals
        .override_text_color
        .unwrap_or_else(|| theme.text());
    let mut plain = TextFormat::simple(theme.font(size, Weight::Regular), color);
    plain.line_height = Some(size * 1.5);
    let listed = list_text_tokens(&part.text, &part.tokens);
    let mut chip = ChipLayout::default();
    let mut chars = 0;
    let mut read = String::new();
    for piece in split_text_tokens(&part.text, &listed) {
        match piece {
            TokenPiece::Text(run) => {
                chars += run.chars().count();
                read.push_str(run);
                chip.job.append(run, 0.0, plain.clone());
            }
            TokenPiece::Token(index) => {
                let Some(&token) = listed.get(index) else {
                    continue;
                };
                if let Some(presentation) = resolve_reference(references, token) {
                    let label = presentation.label.as_deref().unwrap_or(&token.label);
                    let format = token_format(&theme, token.kind, plain.clone());
                    read.push_str(&chip_text(label, &presentation));
                    chip.append(&theme, &format, label, &presentation, true, &mut chars);
                } else {
                    let label = token_label(token);
                    chars += label.chars().count();
                    read.push_str(&label);
                    chip.job
                        .append(&label, 0.0, token_format(&theme, token.kind, plain.clone()));
                }
            }
        }
    }
    let width = ui.available_width();
    let mut job = std::mem::take(&mut chip.job);
    job.wrap.max_width = width;
    let galley = ui.fonts_mut(|fonts| fonts.layout_job(job));
    let (rect, response) = ui.allocate_exact_size(vec2(width, galley.size().y), Sense::hover());
    let id = response.id;
    paint_spans(ui, &theme, &galley, rect.min, &chip.spans);
    let followed = interact_chip(ui, &theme, &galley, rect.min, &chip, id);
    ui.painter().galley(rect.min, galley, color);
    crate::common::access::info_labeled(&response, Role::Label, true, &read);
    (response, followed)
}

/// A reference token's presentation from the host's lookup, if it is a reference and the host
/// gives one.
pub(crate) fn resolve_reference(
    references: Option<MessageReferenceResolver<'_>>,
    token: &MessageToken,
) -> Option<MessageReferencePresentation> {
    if token.kind != TokenKind::Reference {
        return None;
    }
    references?(&MessageReferenceData {
        id: token.id.clone(),
        label: token.label.clone(),
    })
}

/// A diff part: its title over a text diff it names (RC-CHAT-PARTS-4.5).
fn diff_part(ui: &mut Ui, part: &ChatDiffPart) {
    let theme = Theme::of(ui);
    let tokens = theme.tokens;
    ui.scope(|ui| {
        // .ui-chat-parts__diff { gap: 4px }
        ui.spacing_mut().item_spacing.y = 4.0;
        let mut diff = TextDiff::new(&part.old_text, &part.new_text).id_salt("diff");
        if let Some(title) = &part.title {
            // .ui-chat-parts__diff-title { muted; mono; font-size: sm }
            ui.add(
                egui::Label::new(
                    egui::RichText::new(title)
                        .font(theme.mono(tokens.font_size_sm))
                        .color(theme.muted()),
                )
                .wrap(),
            );
            diff = diff.label(title.clone());
        }
        diff.show(ui);
    });
}

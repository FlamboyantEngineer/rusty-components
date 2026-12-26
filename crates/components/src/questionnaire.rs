//! Questionnaire: a few questions in a form, all at once or one at a time, with Previous, Skip,
//! Next and Submit (`specs/QUESTIONNAIRE.md`, after ui-components' `Questionnaire`).

use std::{collections::BTreeMap, fmt};

use egui::{Align, Frame, Id, IdSalt, Margin, Response, Stroke, Ui, UiBuilder, WidgetInfo};
use rusty_theme::{Size, Theme, Weight};

use crate::common::keys::{CommitRule, commit_keys};
use crate::common::memory;
use crate::common::{
    access::{accesskit_node, widget_info},
    setters,
};
use crate::{Button, Checkbox, Input, Radio, Variant, common::row_with_trail, strings};

/// One option of a [`QuestionAnswer::Choices`] question.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QuestionChoice {
    /// The value it submits.
    pub value: String,
    /// What the reader reads.
    pub label: String,
    /// A muted line under the label.
    pub description: Option<String>,
    /// The option cannot be chosen.
    pub disabled: bool,
}

impl QuestionChoice {
    /// An option submitting `value`, read as `label`.
    #[must_use]
    pub fn new(value: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            value: value.into(),
            label: label.into(),
            description: None,
            disabled: false,
        }
    }

    setters! {
        /// A muted line under the label.
        #[must_use]
        description(description: impl Into<String>) = Some(description.into());
        /// The option cannot be chosen.
        #[must_use]
        disabled(disabled: bool) = disabled;
    }
}

/// How a question is answered.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum QuestionAnswer {
    /// Bordered options: one of them (`radiogroup`) or several (checkboxes).
    Choices {
        /// The options, in order.
        options: Vec<QuestionChoice>,
        /// Several may be chosen (`selectionMode="multiple"`).
        multiple: bool,
    },
    /// A line in the reader's own words.
    Input {
        /// Shown while the line is empty.
        placeholder: Option<String>,
    },
}

/// One question of a [`Questionnaire`] (`QuestionnaireItem`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Question {
    /// The name its answer submits under.
    pub name: String,
    /// The question, as the item's legend.
    pub title: String,
    /// More about the question, muted under the title.
    pub description: Option<String>,
    /// How it is answered.
    pub answer: QuestionAnswer,
    /// Next and Submit stop at it while it has no answer.
    pub required: bool,
    /// The question and its controls are disabled.
    pub disabled: bool,
}

impl Question {
    /// A question answered by choosing among `options`; `multiple` allows several.
    #[must_use]
    pub fn choices(
        name: impl Into<String>,
        title: impl Into<String>,
        options: impl IntoIterator<Item = QuestionChoice>,
        multiple: bool,
    ) -> Self {
        Self::with(
            name,
            title,
            QuestionAnswer::Choices {
                options: options.into_iter().collect(),
                multiple,
            },
        )
    }

    /// A question answered in the reader's own words.
    #[must_use]
    pub fn input(name: impl Into<String>, title: impl Into<String>) -> Self {
        Self::with(name, title, QuestionAnswer::Input { placeholder: None })
    }

    fn with(name: impl Into<String>, title: impl Into<String>, answer: QuestionAnswer) -> Self {
        Self {
            name: name.into(),
            title: title.into(),
            description: None,
            answer,
            required: false,
            disabled: false,
        }
    }

    /// More about the question.
    #[must_use]
    pub fn description(mut self, description: impl Into<String>) -> Self {
        self.description = Some(description.into());
        self
    }

    /// The input's placeholder; a choice question ignores it.
    #[must_use]
    pub fn placeholder(mut self, placeholder: impl Into<String>) -> Self {
        if let QuestionAnswer::Input { placeholder: held } = &mut self.answer {
            *held = Some(placeholder.into());
        }
        self
    }

    setters! {
        /// Next and Submit stop at it while it has no answer.
        #[must_use]
        required(required: bool) = required;
        /// Disables the question and its controls.
        #[must_use]
        disabled(disabled: bool) = disabled;
    }
}

/// A question's state (`data-status`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QuestionStatus {
    /// It holds a non-empty answer.
    Answered,
    /// The reader passed over it with Skip and it has no answer.
    Skipped,
    /// Neither.
    Unanswered,
}

/// The answers, by question name: the non-empty values, in order.
pub type Answers = BTreeMap<String, Vec<String>>;

/// What a questionnaire keeps between frames.
#[derive(Clone, Debug, Default)]
struct QuestionnaireMemory {
    /// The shown question, while the caller does not hold it.
    current: Option<String>,
    skipped: Vec<String>,
    invalid: Vec<String>,
    /// The question whose answer takes focus once shown.
    focus: Option<String>,
    /// The input that had focus last frame, for Enter.
    input_focus: Option<String>,
    /// An input method composes in the input.
    composing: bool,
}

/// What [`Questionnaire::show`] reports.
#[derive(Debug)]
pub struct QuestionnaireResponse {
    /// The questionnaire.
    pub response: Response,
    /// The answers, when the reader submitted them this frame (`onSubmit`): every question by
    /// name, with an empty list for one without an answer.
    pub submitted: Option<Answers>,
    /// The question shown after this frame, while stepping.
    pub current: Option<String>,
    /// An action moved to another question this frame (`onCurrentKeyChange`).
    pub moved: bool,
    /// The reader changed an answer this frame.
    pub changed: bool,
}

/// A questionnaire, as ui-components' `Questionnaire` (RC-QUESTIONNAIRE-1).
#[must_use = "show it with `.show(ui)`"]
pub struct Questionnaire<'a> {
    id_salt: IdSalt,
    questions: &'a [Question],
    answers: &'a mut Answers,
    stepping: bool,
    current: Option<&'a mut String>,
    read_only: bool,
    label: Option<String>,
}

impl fmt::Debug for Questionnaire<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Questionnaire")
            .field("questions", &self.questions)
            .field("stepping", &self.stepping)
            .finish_non_exhaustive()
    }
}

/// Whether `values` hold an answer.
fn answered(values: Option<&Vec<String>>) -> bool {
    values.is_some_and(|values| values.iter().any(|value| !value.is_empty()))
}

impl<'a> Questionnaire<'a> {
    /// A questionnaire asking `questions`, answered into `answers`, its kept state named by
    /// `id_salt`. Every question shows at once until [`Self::stepping`].
    pub fn new(
        id_salt: impl std::hash::Hash + fmt::Debug,
        questions: &'a [Question],
        answers: &'a mut Answers,
    ) -> Self {
        Self {
            id_salt: IdSalt::new(id_salt),
            questions,
            answers,
            stepping: false,
            current: None,
            read_only: false,
            label: None,
        }
    }

    setters! {
        /// Shows one question at a time, with progress (`items`, RC-QUESTIONNAIRE-1.2).
        stepping(stepping: bool) = stepping;
        /// The shown question's name, held by the caller (`currentKey`); a step sets it.
        current(current: &'a mut String) = Some(current);
        /// Shows the answers without letting the reader change them, and never submits
        /// (RC-QUESTIONNAIRE-1.4).
        read_only(read_only: bool) = read_only;
        /// Names the questionnaire (`aria-label`).
        label(label: impl Into<String>) = Some(label.into());
    }

    /// A question's status (`data-status`).
    #[must_use]
    pub fn status(
        ui: &Ui,
        id_salt: impl std::hash::Hash + fmt::Debug,
        question: &Question,
        answers: &Answers,
    ) -> QuestionStatus {
        if answered(answers.get(&question.name)) {
            return QuestionStatus::Answered;
        }
        let id = ui.make_persistent_id(egui::IdSalt::new(id_salt));
        let memory: QuestionnaireMemory = memory::load(ui.ctx(), id).unwrap_or_default();
        if memory.skipped.contains(&question.name) {
            QuestionStatus::Skipped
        } else {
            QuestionStatus::Unanswered
        }
    }

    /// Draws the questionnaire.
    pub fn show(self, ui: &mut Ui) -> QuestionnaireResponse {
        let theme = Theme::of(ui);
        let id = ui.make_persistent_id(self.id_salt);
        let mut memory: QuestionnaireMemory = memory::load(ui.ctx(), id).unwrap_or_default();
        let questions = self.questions;
        let has = |name: &str| questions.iter().any(|question| question.name == name);
        // RC-QUESTIONNAIRE-1.2: the held question, else the kept one, else the first.
        let asked = match &self.current {
            Some(current) => Some((**current).clone()),
            None => memory.current.clone(),
        };
        let index = asked
            .filter(|name| has(name))
            .and_then(|name| questions.iter().position(|question| question.name == name))
            .unwrap_or(0);
        // RC-QUESTIONNAIRE-2.2: an answer or a disabled question ends its invalid mark.
        memory.invalid.retain(|name| {
            questions.iter().any(|question| {
                question.name == *name && !question.disabled && !answered(self.answers.get(name))
            })
        });
        memory
            .skipped
            .retain(|name| !answered(self.answers.get(name)));

        let stepping = self.stepping && !questions.is_empty();
        let last = index + 1 >= questions.len();
        let read_only = self.read_only || crate::form::read_only(ui);
        let mut changed = false;
        let mut pressed = Pressed::default();
        let mut input_focus = None;
        let label = self.label.clone();
        let answers = &mut *self.answers;
        let response = ui
            .scope_builder(UiBuilder::new().id_salt(id), |ui| {
                if let Some(label) = &label {
                    accesskit_node(ui.ctx(), ui.unique_id(), &mut |node| {
                        node.set_role(egui::accesskit::Role::Form);
                        node.set_label(label.clone());
                    });
                }
                // `.ui-questionnaire { gap: 12px }`.
                ui.spacing_mut().item_spacing.y = 12.0;
                if stepping {
                    progress(ui, &theme, index + 1, questions.len());
                }
                for (position, question) in questions.iter().enumerate() {
                    if stepping && position != index {
                        continue;
                    }
                    let take = memory.focus.as_deref() == Some(question.name.as_str());
                    let invalid = memory.invalid.contains(&question.name);
                    let drawn = item(
                        ui,
                        &theme,
                        id.with(("question", &question.name)),
                        question,
                        answers,
                        Look { invalid, read_only },
                    );
                    changed |= drawn.changed;
                    if drawn.input_focused {
                        input_focus = Some(question.name.clone());
                    }
                    if take {
                        memory.focus = None;
                        // Focus stays where it is when it is already in the question.
                        if !drawn.focus_within
                            && let Some(target) = drawn.chosen.or(drawn.first)
                        {
                            ui.memory_mut(|memory| memory.request_focus(target));
                        }
                    }
                }
                // A question that did not show takes no focus when it shows later: the host held
                // the step back (RC-QUESTIONNAIRE-1.2).
                memory.focus = None;
                pressed = actions(
                    ui,
                    &theme,
                    id.with("actions"),
                    Shown {
                        stepping,
                        first: index == 0,
                        last,
                        skippable: questions
                            .get(index)
                            .is_some_and(|question| !question.required || question.disabled),
                        read_only,
                    },
                );
            })
            .response;
        // Enter in an input acts as Next, or submits from the last question (RC-QUESTIONNAIRE-1.3);
        // the one that accepts a composed word is the input method's.
        let rule = CommitRule {
            plain_enter: true,
            ..CommitRule::default()
        };
        // The input lets go of the focus as it takes Enter.
        let focused = input_focus.is_some() || memory.input_focus.is_some();
        let enter = commit_keys(ui, focused, &mut memory.composing, rule).enter;
        memory.composing &= input_focus.is_some();
        memory.input_focus = input_focus;
        if enter {
            if stepping && !last {
                pressed.next = true;
            } else if !read_only {
                pressed.submit = true;
            }
        }

        let mut moved = None;
        let mut submitted = None;
        if pressed.previous && stepping && index > 0 {
            moved = Some(index - 1);
        }
        if pressed.skip
            && stepping
            && !last
            && let Some(question) = questions.get(index)
        {
            let name = &question.name;
            if !memory.skipped.contains(name) {
                memory.skipped.push(name.clone());
            }
            moved = Some(index + 1);
        }
        if pressed.next
            && stepping
            && !last
            && let Some(question) = questions.get(index)
        {
            // RC-QUESTIONNAIRE-2.2: Next stops at a required question without an answer.
            if blocks(question, answers) {
                if !memory.invalid.contains(&question.name) {
                    memory.invalid.push(question.name.clone());
                }
                memory.focus = Some(question.name.clone());
            } else {
                moved = Some(index + 1);
            }
        }
        if pressed.submit && !read_only {
            // RC-QUESTIONNAIRE-2.3: every enabled required question needs an answer.
            let blocking: Vec<usize> = questions
                .iter()
                .enumerate()
                .filter(|(_, question)| blocks(question, answers))
                .map(|(position, _)| position)
                .collect();
            if let Some(&first) = blocking.first() {
                for question in blocking
                    .iter()
                    .filter_map(|&position| questions.get(position))
                {
                    if !memory.invalid.contains(&question.name) {
                        memory.invalid.push(question.name.clone());
                    }
                }
                memory.focus = questions.get(first).map(|question| question.name.clone());
                if stepping && first != index {
                    moved = Some(first);
                }
            } else {
                submitted = Some(
                    questions
                        .iter()
                        .map(|question| {
                            let values = answers
                                .get(&question.name)
                                .map(|values| {
                                    values
                                        .iter()
                                        .filter(|value| !value.is_empty())
                                        .cloned()
                                        .collect()
                                })
                                .unwrap_or_default();
                            (question.name.clone(), values)
                        })
                        .collect(),
                );
            }
        }
        let mut current = questions
            .get(index)
            .filter(|_| stepping)
            .map(|question| question.name.clone());
        if let Some(question) = moved.and_then(|target| questions.get(target)) {
            let name = question.name.clone();
            memory.focus = Some(name.clone());
            match self.current {
                Some(held) => held.clone_from(&name),
                None => memory.current = Some(name.clone()),
            }
            current = Some(name);
            ui.ctx().request_repaint();
        }
        if memory.focus.is_some() {
            ui.ctx().request_repaint();
        }
        memory::store(ui.ctx(), id, memory);
        QuestionnaireResponse {
            response,
            submitted,
            current,
            moved: moved.is_some(),
            changed,
        }
    }
}

/// An enabled required question without an answer.
fn blocks(question: &Question, answers: &Answers) -> bool {
    question.required && !question.disabled && !answered(answers.get(&question.name))
}

/// `.ui-questionnaire__progress`: "Question 2 of 3", muted, a `progressbar` named "Questions".
fn progress(ui: &mut Ui, theme: &Theme, position: usize, count: usize) {
    let tokens = theme.tokens;
    let text = strings::question_progress(position, count);
    let response = ui.add(
        egui::Label::new(
            crate::common::rich(
                theme,
                &text,
                theme.font(tokens.font_size_sm, Weight::Medium),
            )
            .color(theme.muted()),
        )
        .selectable(false),
    );
    widget_info(&response, &|| {
        WidgetInfo::labeled(egui::Role::ProgressIndicator, true, strings::QUESTION_STEPS)
    });
    accesskit_node(ui.ctx(), response.id, &mut |node| {
        node.set_label(strings::QUESTION_STEPS);
        node.set_min_numeric_value(1.0);
        node.set_max_numeric_value(count as f64);
        node.set_numeric_value(position as f64);
        node.set_value(text.as_str());
    });
}

/// How an item draws.
#[derive(Clone, Copy, Debug)]
struct Look {
    invalid: bool,
    read_only: bool,
}

/// What drawing an item found.
#[derive(Clone, Copy, Debug, Default)]
struct Drawn {
    changed: bool,
    /// The chosen radio.
    chosen: Option<Id>,
    /// The first enabled control.
    first: Option<Id>,
    /// Focus is in one of its controls.
    focus_within: bool,
    input_focused: bool,
}

/// `.ui-questionnaire__item`: the title, the description, the answer and the error, 8 apart.
fn item(
    ui: &mut Ui,
    theme: &Theme,
    id: Id,
    question: &Question,
    answers: &mut Answers,
    look: Look,
) -> Drawn {
    let tokens = theme.tokens;
    let mut drawn = Drawn::default();
    let enabled = !question.disabled;
    ui.scope_builder(UiBuilder::new().id_salt(id), |ui| {
        accesskit_node(ui.ctx(), ui.unique_id(), &mut |node| {
            node.set_role(egui::accesskit::Role::Group);
            node.set_label(question.title.clone());
            if let Some(description) = &question.description {
                node.set_description(description.clone());
            }
            if look.invalid {
                node.set_invalid(egui::accesskit::Invalid::True);
            }
            if question.required {
                node.set_required();
            }
            if question.disabled {
                node.set_disabled();
            }
        });
        // `.ui-questionnaire__item { gap: 8px }`.
        ui.spacing_mut().item_spacing.y = 8.0;
        crate::common::enabled_ui(ui, enabled, |ui| {
            ui.add(
                egui::Label::new(
                    crate::common::rich(
                        theme,
                        &question.title,
                        theme.font(tokens.font_size, Weight::Strong),
                    )
                    .color(theme.text()),
                )
                .selectable(false),
            );
            if let Some(description) = &question.description {
                ui.add(
                    egui::Label::new(
                        crate::common::rich_body(ui, description).color(theme.muted()),
                    )
                    .selectable(false),
                );
            }
            match &question.answer {
                QuestionAnswer::Choices { options, multiple } => {
                    choices(
                        ui, theme, question, options, *multiple, answers, look, &mut drawn,
                    );
                }
                QuestionAnswer::Input { placeholder } => {
                    let control = id.with("input");
                    let mut text = answers
                        .get(&question.name)
                        .and_then(|values| values.first().cloned())
                        .unwrap_or_default();
                    let mut input = Input::new(&mut text)
                        .label(question.title.clone())
                        .id_salt(control)
                        .invalid(look.invalid)
                        .read_only(look.read_only);
                    if let Some(placeholder) = placeholder {
                        input = input.placeholder(placeholder.clone());
                    }
                    let response = ui.add(input);
                    if response.changed() && !look.read_only {
                        drawn.changed = true;
                        answers.insert(question.name.clone(), vec![text]);
                    }
                    drawn.first = Some(response.id);
                    drawn.focus_within |= response.has_focus();
                    drawn.input_focused = response.has_focus();
                }
            }
        });
        if look.invalid {
            // `.ui-questionnaire__error`: danger, small.
            ui.add(
                egui::Label::new(
                    crate::common::rich(
                        theme,
                        strings::QUESTION_ANSWER_TO_CONTINUE,
                        theme.font(tokens.font_size_sm, Weight::Regular),
                    )
                    .color(tokens.danger.color()),
                )
                .selectable(false),
            );
        }
    });
    if !enabled {
        drawn.first = None;
        drawn.chosen = None;
    }
    drawn
}

/// `.ui-questionnaire__choices`: bordered options 6 apart, one chosen (radios) or several
/// (checkboxes).
#[expect(
    clippy::too_many_arguments,
    reason = "a drawing step of one pass, split out for length: its arguments are that pass's state, not an API"
)]
fn choices(
    ui: &mut Ui,
    theme: &Theme,
    question: &Question,
    options: &[QuestionChoice],
    multiple: bool,
    answers: &mut Answers,
    look: Look,
    drawn: &mut Drawn,
) {
    let tokens = theme.tokens;
    ui.scope(|ui| {
        accesskit_node(ui.ctx(), ui.unique_id(), &mut |node| {
            node.set_role(if multiple {
                egui::accesskit::Role::Group
            } else {
                egui::accesskit::Role::RadioGroup
            });
            node.set_label(question.title.clone());
        });
        ui.spacing_mut().item_spacing.y = 6.0;
        let line =
            ui.fonts_mut(|fonts| fonts.row_height(&theme.font(tokens.font_size, Weight::Regular)));
        let row = Size::Md.control_height(tokens);
        let inset = (8.0 - (row - line) / 2.0).max(0.0).round() as i8;
        let indent = Size::Md.mark_size(tokens) + 6.0;
        let gap = ((row - line) / 2.0).max(0.0);
        let held = answers.get(&question.name).cloned().unwrap_or_default();
        let mut next = held.clone();
        for option in options {
            let selected = held.contains(&option.value);
            let border = if look.invalid {
                tokens.danger.color()
            } else {
                theme.border()
            };
            let fill = if selected {
                Theme::mix(theme.canvas(), theme.accent(), tokens.tint_subtle)
            } else {
                egui::Color32::TRANSPARENT
            };
            // `.ui-questionnaire__choice { padding: 8px 10px; border: 1px; radius }`, less the
            // room the mark's row already leaves around the label's line.
            Frame::new()
                .inner_margin(Margin::symmetric(10, inset))
                .stroke(Stroke::new(1.0, border))
                .fill(fill)
                .corner_radius(rusty_theme::radius(tokens.radius))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.spacing_mut().item_spacing.y = 2.0;
                    let response = crate::common::enabled_ui(ui, !option.disabled, |ui| {
                        if multiple {
                            let mut on = selected;
                            let checkbox = Checkbox::new(&mut on, option.label.clone())
                                .read_only(look.read_only);
                            let response = ui.add(checkbox);
                            if on != selected {
                                if on {
                                    next.push(option.value.clone());
                                } else {
                                    next.retain(|value| *value != option.value);
                                }
                            }
                            response
                        } else {
                            let mut chosen = held.first().cloned();
                            let value = Some(option.value.clone());
                            let radio = Radio::new(&mut chosen, value, option.label.clone())
                                .read_only(look.read_only);
                            let response = ui.add(radio);
                            if response.changed() {
                                next = chosen.into_iter().collect();
                            }
                            response
                        }
                    })
                    .inner;
                    if let Some(description) = &option.description {
                        // Right under the label's line, past the mark and its 6-pixel gap.
                        ui.add_space(-gap);
                        ui.spacing_mut().interact_size.y = 0.0;
                        ui.horizontal(|ui| {
                            ui.add_space(indent);
                            ui.add(
                                egui::Label::new(
                                    crate::common::rich(
                                        theme,
                                        description,
                                        theme.font(tokens.font_size_sm, Weight::Regular),
                                    )
                                    .color(theme.muted()),
                                )
                                .selectable(false),
                            );
                        });
                    }
                    if !option.disabled && ui.is_enabled() {
                        drawn.first.get_or_insert(response.id);
                        if selected && !multiple {
                            drawn.chosen = Some(response.id);
                        }
                    }
                    drawn.focus_within |= response.has_focus();
                });
        }
        if next != held && !look.read_only {
            drawn.changed = true;
            answers.insert(question.name.clone(), next);
        }
    });
}

/// The actions a row offers.
#[derive(Clone, Copy, Debug)]
struct Shown {
    stepping: bool,
    first: bool,
    last: bool,
    skippable: bool,
    read_only: bool,
}

/// Which actions were pressed.
#[derive(Clone, Copy, Debug, Default)]
struct Pressed {
    previous: bool,
    skip: bool,
    next: bool,
    submit: bool,
}

/// `.ui-questionnaire__actions`: Previous at the start; Skip, Next or Submit at the end, 8 apart.
fn actions(ui: &mut Ui, _theme: &Theme, id: Id, shown: Shown) -> Pressed {
    let mut pressed = Pressed::default();
    row_with_trail(
        ui,
        id,
        Align::Center,
        0.0,
        8.0,
        |ui| {
            if shown.stepping && !shown.first {
                pressed.previous = ui.add(Button::new(strings::PREVIOUS)).clicked();
            }
        },
        |ui| {
            if shown.stepping && !shown.last {
                if shown.skippable {
                    pressed.skip = ui
                        .add(Button::new(strings::SKIP).variant(Variant::Ghost))
                        .clicked();
                }
                pressed.next = ui
                    .add(Button::new(strings::NEXT).variant(Variant::Primary))
                    .clicked();
            } else {
                // Read-only: unavailable but focusable (`aria-disabled`).
                pressed.submit = ui
                    .add(
                        Button::new(strings::QUESTION_SUBMIT)
                            .variant(Variant::Primary)
                            .enabled(!shown.read_only)
                            .focusable_when_disabled(true),
                    )
                    .clicked()
                    && !shown.read_only;
            }
        },
    );
    pressed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answered_ignores_empty_values() {
        assert!(!answered(None));
        assert!(!answered(Some(&vec![String::new()])));
        assert!(answered(Some(&vec![String::new(), "a".to_owned()])));
    }

    #[test]
    fn a_disabled_required_question_does_not_block() {
        let question = Question::input("q", "Q").required(true);
        let answers = Answers::new();
        assert!(blocks(&question, &answers));
        assert!(!blocks(&question.disabled(true), &answers));
    }
}

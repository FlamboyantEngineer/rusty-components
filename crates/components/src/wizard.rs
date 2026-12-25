//! Wizard: a task done in steps, with the list of steps, the current step's panel and Back,
//! Skip, Next and Finish (`specs/WIZARD.md`, after ui-components' `Wizard`).

use std::fmt;

use egui::{Align, Id, IdSalt, Layout, Response, Sense, Stroke, Ui, UiBuilder, WidgetInfo, vec2};
use rusty_theme::{Theme, Weight};

use crate::common::memory;
use crate::common::{
    access::{accesskit_node, widget_info},
    column, setters,
};
use crate::{
    Button, Form, InlineError, Step, StepStatus, Steps, Variant, common::galley, heading, strings,
};

/// One step of a [`Wizard`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WizardStep {
    /// Identifies the step.
    pub id: String,
    /// The step's name, in the list of steps and as its panel's heading.
    pub label: String,
    /// A line under the label in the list of steps.
    pub description: Option<String>,
    /// The reader may pass over the step with Skip.
    pub optional: bool,
}

impl WizardStep {
    /// A required step.
    #[must_use]
    pub fn new(id: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            description: None,
            optional: false,
        }
    }

    setters! {
        /// A line under the label in the list of steps.
        #[must_use]
        description(description: impl Into<String>) = Some(description.into());
        /// Lets the reader pass over the step with Skip.
        #[must_use]
        optional(optional: bool) = optional;
    }
}

/// What a step's check or the finish answers (`WizardValidation`, a settled promise or not).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WizardCheck {
    /// Move on, or finish.
    Pass,
    /// Stay, with no message (`false`).
    Stay,
    /// Stay and show the message.
    Fail(String),
    /// Still running: the wizard stays pending and asks again next frame.
    Pending,
}

/// A step's check: called with the step and whether the check starts this frame (`true`) or the
/// wizard is asking again while it runs (`false`).
type Check<'a> = Box<dyn FnMut(&WizardStep, bool) -> WizardCheck + 'a>;
/// The finish: called with whether it starts this frame.
type Finish<'a> = Box<dyn FnMut(bool) -> WizardCheck + 'a>;

/// The Next or Finish under way.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Attempt {
    step: String,
    finishing: bool,
}

/// What a wizard keeps between frames.
#[derive(Clone, Debug, Default)]
struct WizardMemory {
    /// The shown step, while the caller does not hold it.
    current: Option<String>,
    /// The step shown last frame.
    shown: Option<String>,
    /// The steps' ids last frame: the workflow.
    workflow: Vec<String>,
    skipped: Vec<String>,
    /// The failed step and its message.
    failure: Option<(String, Option<String>)>,
    /// The step the workflow finished on.
    finished: Option<String>,
    attempt: Option<Attempt>,
    /// The step whose heading takes focus once shown.
    focus: Option<String>,
    /// Where the step's form was last frame: what holds the focus there goes with the step.
    form: Option<egui::Rect>,
}

/// What [`Wizard::show`] reports.
#[derive(Debug)]
pub struct WizardResponse<R> {
    /// The wizard's id, which [`Wizard::reset`] takes.
    pub id: Id,
    /// What the step's content returned, when a step shows.
    pub inner: Option<R>,
    /// The wizard.
    pub response: Response,
    /// The step shown after this frame.
    pub current: Option<String>,
    /// The wizard moved to another step this frame (`onCurrentKeyChange`).
    pub moved: bool,
    /// The reader pressed Cancel (`onCancel`).
    pub cancelled: bool,
    /// The finish succeeded this frame.
    pub finished: bool,
    /// A check or finish under way was left this frame (the abort signal).
    pub aborted: bool,
    /// A check or the finish runs.
    pub pending: bool,
}

/// A multi-step task, as ui-components' `Wizard`: the list of steps, the current step's panel in
/// a form, and Back, Skip, Next and Finish (RC-WIZARD-1).
#[must_use = "show it with `.show(ui, |ui, step| …)`"]
pub struct Wizard<'a> {
    id_salt: IdSalt,
    steps: &'a [WizardStep],
    current: Option<&'a mut String>,
    vertical: bool,
    finish_label: Option<String>,
    cancel: bool,
    heading_level: Option<u8>,
    label: Option<String>,
    validate: Option<Check<'a>>,
    finish: Option<Finish<'a>>,
}

impl fmt::Debug for Wizard<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Wizard")
            .field("steps", &self.steps)
            .field("vertical", &self.vertical)
            .finish_non_exhaustive()
    }
}

impl<'a> Wizard<'a> {
    /// A wizard through `steps`, its kept state named by `id_salt`.
    pub fn new(id_salt: impl std::hash::Hash + fmt::Debug, steps: &'a [WizardStep]) -> Self {
        Self {
            id_salt: IdSalt::new(id_salt),
            steps,
            current: None,
            vertical: false,
            finish_label: None,
            cancel: false,
            heading_level: None,
            label: None,
            validate: None,
            finish: None,
        }
    }

    setters! {
        /// The shown step's id, held by the caller (`currentKey`); a moves sets it.
        current(current: &'a mut String) = Some(current);
        /// Lays the list of steps beside the panel instead of above it (RC-WIZARD-1.4).
        vertical(vertical: bool) = vertical;
        /// The last step's button; "Finish" by default.
        finish_label(label: impl Into<String>) = Some(label.into());
        /// Draws a Cancel button; [`WizardResponse::cancelled`] reports a press.
        cancellable(cancel: bool) => cancel = cancel;
    }

    /// The level of each panel's heading; one below the enclosing section's, else 3.
    pub fn heading_level(mut self, level: u8) -> Self {
        self.heading_level = Some(level.clamp(1, 6));
        self
    }

    setters! {
        /// Names the wizard's group.
        label(label: impl Into<String>) = Some(label.into());
        /// Checks a step once its fields pass, before the wizard moves on (RC-WIZARD-2.2).
        validate(validate: impl FnMut(&WizardStep, bool) -> WizardCheck + 'a)
            = Some(Box::new(validate));
        /// Runs when the last step passes (`onFinish`); passing finishes the workflow (RC-WIZARD-2.7).
        on_finish(finish: impl FnMut(bool) -> WizardCheck + 'a) => finish = Some(Box::new(finish));
    }

    /// Draws the wizard; `content` draws the shown step's panel.
    pub fn show<R>(
        self,
        ui: &mut Ui,
        content: impl FnOnce(&mut Ui, &WizardStep) -> R,
    ) -> WizardResponse<R> {
        let mut content = Some(content);
        let mut inner = None;
        let response = self.show_dyn(ui, &mut |ui, step| {
            if let Some(content) = content.take() {
                inner = Some(content(ui, step));
            }
        });
        WizardResponse {
            id: response.id,
            inner,
            response: response.response,
            current: response.current,
            moved: response.moved,
            cancelled: response.cancelled,
            finished: response.finished,
            aborted: response.aborted,
            pending: response.pending,
        }
    }

    /// Starts the wizard `id` ([`WizardResponse::id`]) over: the first step, no marks, and forms
    /// that show no validation yet (RC-WIZARD-2.8). The values, and a step held with
    /// [`Self::current`], are the caller's to clear.
    pub fn reset(ctx: &egui::Context, id: Id) {
        ctx.data_mut(|data| {
            data.remove::<WizardMemory>(id);
            *data.get_temp_mut_or_default::<u64>(id.with("run")) += 1;
        });
        ctx.request_repaint();
    }

    /// The body of [`Self::show`], compiled once.
    fn show_dyn(
        self,
        ui: &mut Ui,
        content: &mut dyn FnMut(&mut Ui, &WizardStep),
    ) -> WizardResponse<()> {
        crate::common::upright(ui, |ui| self.show_dyn_upright(ui, content))
    }

    /// [`Self::show_dyn`] in a layout that runs down from the top left.
    fn show_dyn_upright(
        mut self,
        ui: &mut Ui,
        content: &mut dyn FnMut(&mut Ui, &WizardStep),
    ) -> WizardResponse<()> {
        let theme = Theme::of(ui);
        let id = ui.make_persistent_id(self.id_salt);
        let mut memory: WizardMemory = memory::load(ui.ctx(), id).unwrap_or_default();
        let steps = self.steps;
        let workflow: Vec<String> = steps.iter().map(|step| step.id.clone()).collect();
        let mut aborted = false;
        // RC-WIZARD-2.5, RC-WIZARD-2.6: a replaced workflow drops its marks and its attempt.
        if memory.workflow != workflow {
            aborted |= memory.attempt.is_some();
            memory = WizardMemory {
                current: memory.current,
                shown: memory.shown,
                form: memory.form,
                workflow,
                ..WizardMemory::default()
            };
        }
        // RC-WIZARD-2.1: the held step, else the kept one, else the first.
        let asked = match &self.current {
            Some(current) => Some((**current).clone()),
            None => memory.current.clone(),
        };
        let has = |id: &str| steps.iter().any(|step| step.id == id);
        let shown = asked
            .filter(|key| has(key))
            .or_else(|| memory.shown.clone().filter(|key| has(key)))
            .or_else(|| steps.first().map(|step| step.id.clone()));
        // The first step took the kept one's place: a step that comes back does not take over.
        if self.current.is_none() && memory.current.as_deref().is_some_and(|key| !has(key)) {
            memory.current.clone_from(&shown);
        }
        if memory.shown != shown {
            // Another step shows: its failure, finish and attempt are over.
            if memory.attempt.take().is_some() {
                aborted = true;
            }
            memory.failure = None;
            memory.finished = None;
            // The new heading takes the focus that goes with the old step, whoever shows the new
            // one (RC-WIZARD-3.1).
            if crate::focus::inside(ui, memory.form) {
                memory.focus.clone_from(&shown);
            }
            memory.shown.clone_from(&shown);
        }
        let index = shown
            .as_ref()
            .and_then(|key| steps.iter().position(|step| &step.id == key))
            .unwrap_or(0);
        let mut moved = None;
        let mut finished_now = false;

        // A check or finish still running answers again.
        if let Some(attempt) = memory.attempt.clone()
            && let Some(step) = steps.get(index)
        {
            let outcome = if attempt.finishing {
                self.finish
                    .as_mut()
                    .map_or(WizardCheck::Pass, |finish| finish(false))
            } else {
                self.validate
                    .as_mut()
                    .map_or(WizardCheck::Pass, |validate| validate(step, false))
            };
            self.settle(
                &mut memory,
                index,
                outcome,
                attempt.finishing,
                &mut moved,
                &mut finished_now,
            );
        }
        let pending = memory.attempt.is_some();
        let finished = memory.finished.is_some() && memory.finished == shown;
        let failed = memory
            .failure
            .as_ref()
            .filter(|(step, _)| Some(step) == shown.as_ref())
            .map(|(_, message)| message.clone());

        let mut cancelled = false;
        let mut inner = None;
        let level = self
            .heading_level
            .unwrap_or_else(|| heading::next_level(ui));
        let label = self.label.clone();
        let mut submitted = false;
        let mut back = false;
        let mut skip = false;
        let mut pressed_step = None;
        // A block of its own: in a row or a grid cell the parts still stack (RC-WIZARD-1.5).
        let width = ui.available_width();
        let response = column(ui, width, |ui| {
            ui.scope_builder(UiBuilder::new().id_salt(id), |ui| {
                if let Some(label) = &label {
                    accesskit_node(ui.ctx(), ui.unique_id(), &mut |node| {
                        node.set_role(egui::accesskit::Role::Group);
                        node.set_label(label.clone());
                    });
                }
                let items: Vec<Step> = steps
                    .iter()
                    .enumerate()
                    .map(|(position, step)| {
                        let mut item =
                            Step::new(step.id.clone(), step.label.clone()).optional(step.optional);
                        if let Some(description) = &step.description {
                            item = item.description(description.clone());
                        }
                        let status = if position > index {
                            None
                        } else if position == index && !finished {
                            failed.is_some().then_some(StepStatus::Error)
                        } else if step.optional && memory.skipped.contains(&step.id) {
                            Some(StepStatus::Skipped)
                        } else {
                            Some(StepStatus::Complete)
                        };
                        match status {
                            Some(status) => item.status(status),
                            None => item,
                        }
                    })
                    .collect();
                let mut step_list = Steps::new(items)
                    .pressable(true)
                    .enabled(!pending)
                    .vertical(self.vertical);
                if finished {
                    step_list = step_list.complete(true);
                } else if let Some(shown) = &shown {
                    step_list = step_list.current(shown.clone());
                }
                let draw_steps = |ui: &mut Ui| {
                    if let Some(action) = step_list.show(ui).action {
                        pressed_step = Some(action);
                    }
                };
                let mut draw_form = |ui: &mut Ui| {
                    let Some(step) = steps.get(index) else {
                        let only_cancel = Footer {
                            cancel: self.cancel,
                            ..Footer::default()
                        };
                        cancelled = footer(ui, &theme, only_cancel).cancel;
                        return;
                    };
                    let run: u64 = memory::load(ui.ctx(), id.with("run")).unwrap_or_default();
                    let form = Form::new((id, step.id.as_str(), run)).show(ui, |ui, form| {
                        // `.ui-wizard__form { gap: 12px }`.
                        ui.spacing_mut().item_spacing.y = 12.0;
                        // `.ui-wizard__panel { gap: 8px; min-height: 64px }`, faded while pending.
                        let top = ui.cursor().min.y;
                        // While a check runs the fields hold what it checks (RC-WIZARD-2.2).
                        crate::form::lock(ui, pending, |ui| {
                            ui.spacing_mut().item_spacing.y = 8.0;
                            if pending {
                                ui.multiply_opacity(0.7);
                            }
                            accesskit_node(ui.ctx(), ui.unique_id(), &mut |node| {
                                node.set_role(egui::accesskit::Role::Group);
                                node.set_label(step.label.clone());
                            });
                            let take = memory.focus.as_deref() == Some(step.id.as_str());
                            if take {
                                memory.focus = None;
                            }
                            panel_heading(ui, &theme, &step.label, level, take);
                            content(ui, step);
                            inner = Some(());
                        });
                        let used = ui.cursor().min.y - top;
                        if used < 64.0 {
                            ui.add_space(64.0 - used);
                        }
                        if let Some(Some(message)) = &failed {
                            let _ = InlineError::new(message.clone()).show(ui);
                        }
                        let last = index + 1 >= steps.len();
                        let pressed = footer(
                            ui,
                            &theme,
                            Footer {
                                cancel: self.cancel,
                                back: index > 0,
                                skip: step.optional && !last,
                                primary: Some(if last {
                                    self.finish_label
                                        .clone()
                                        .unwrap_or_else(|| strings::FINISH.to_owned())
                                } else {
                                    strings::NEXT.to_owned()
                                }),
                                pending,
                                finished,
                            },
                        );
                        if pressed.primary {
                            form.submit();
                        }
                        cancelled |= pressed.cancel;
                        back |= pressed.back;
                        skip |= pressed.skip;
                    });
                    submitted = form.submitted;
                    memory.form = Some(form.response.rect);
                };
                if self.vertical {
                    vertical_layout(ui, &theme, id, draw_steps, draw_form);
                } else {
                    // `.ui-wizard { gap: 16px }`.
                    draw_steps(ui);
                    ui.add_space(16.0);
                    draw_form(ui);
                }
            })
            .response
        })
        .inner;

        // A step the host held back takes no focus when it shows later (RC-WIZARD-3.1).
        memory.focus = None;

        // The moves the reader made this frame.
        if pending || finished {
            submitted &= !pending && !finished;
        }
        if submitted && let Some(step) = steps.get(index) {
            let outcome = self
                .validate
                .as_mut()
                .map_or(WizardCheck::Pass, |validate| validate(step, true));
            self.settle(
                &mut memory,
                index,
                outcome,
                false,
                &mut moved,
                &mut finished_now,
            );
        }
        if !pending {
            if back && let Some(previous) = index.checked_sub(1).and_then(|at| steps.get(at)) {
                moved = Some(previous.id.clone());
            }
            if skip && let (Some(step), Some(next)) = (steps.get(index), steps.get(index + 1)) {
                if !memory.skipped.contains(&step.id) {
                    memory.skipped.push(step.id.clone());
                }
                moved = Some(next.id.clone());
            }
            if let Some(pressed) = pressed_step {
                let position = steps.iter().position(|step| step.id == pressed);
                if position
                    .is_some_and(|position| position < index || (finished && position <= index))
                {
                    moved = Some(pressed);
                }
            }
        }
        let mut current = shown;
        if let Some(target) = moved.clone() {
            memory.failure = None;
            // RC-WIZARD-2.7: a step shown again leaves the finished workflow.
            memory.finished = None;
            memory.focus = Some(target.clone());
            match self.current {
                Some(held) => held.clone_from(&target),
                None => memory.current = Some(target.clone()),
            }
            current = Some(target);
            ui.ctx().request_repaint();
        }
        let pending = memory.attempt.is_some();
        if pending {
            ui.ctx().request_repaint();
        }
        memory::store(ui.ctx(), id, memory);
        WizardResponse {
            id,
            inner,
            response,
            current,
            moved: moved.is_some(),
            cancelled,
            finished: finished_now,
            aborted,
            pending,
        }
    }

    /// Acts on a check's or the finish's answer for the step at `index`.
    fn settle(
        &mut self,
        memory: &mut WizardMemory,
        index: usize,
        outcome: WizardCheck,
        finishing: bool,
        moved: &mut Option<String>,
        finished: &mut bool,
    ) {
        let Some(step) = self.steps.get(index) else {
            return;
        };
        let fail = |memory: &mut WizardMemory, message: Option<String>| {
            memory.attempt = None;
            memory.failure = Some((step.id.clone(), message));
        };
        match outcome {
            WizardCheck::Pending => {
                // The last attempt's failure is over (RC-WIZARD-2.3).
                memory.failure = None;
                memory.attempt = Some(Attempt {
                    step: step.id.clone(),
                    finishing,
                });
            }
            WizardCheck::Stay if finishing => memory.attempt = None,
            WizardCheck::Stay => fail(memory, None),
            WizardCheck::Fail(message) => fail(memory, Some(message)),
            WizardCheck::Pass if finishing => {
                memory.attempt = None;
                memory.finished = Some(step.id.clone());
                *finished = true;
            }
            WizardCheck::Pass => {
                memory.attempt = None;
                memory.failure = None;
                // A step that passes through Next is no longer skipped.
                memory.skipped.retain(|id| *id != step.id);
                if let Some(next) = self.steps.get(index + 1) {
                    *moved = Some(next.id.clone());
                } else {
                    let outcome = self
                        .finish
                        .as_mut()
                        .map_or(WizardCheck::Pass, |finish| finish(true));
                    self.settle(memory, index, outcome, true, moved, finished);
                }
            }
        }
    }
}

/// The panel's heading: large strong text, a heading of `level`. Focus reaches it only by the
/// wizard's moves (`tabIndex={-1}`): it senses focus only while it takes or holds it, so it is
/// never a Tab stop, and it draws no ring.
fn panel_heading(ui: &mut Ui, theme: &Theme, text: &str, level: u8, take: bool) -> Response {
    let tokens = theme.tokens;
    let text_galley = galley(ui, text, theme.font(tokens.font_size_lg, Weight::Strong));
    let id = ui.next_auto_id();
    let holds = ui.memory(|memory| memory.has_focus(id));
    let sense = if take || holds {
        Sense::FOCUSABLE
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(text_galley.size(), sense);
    ui.painter().galley(rect.min, text_galley, theme.text());
    widget_info(&response, &|| {
        WidgetInfo::labeled(egui::Role::Heading, true, text)
    });
    accesskit_node(ui.ctx(), response.id, &mut |node| {
        crate::common::access::set_level(node, usize::from(level));
    });
    if take {
        response.request_focus();
    }
    response
}

/// The buttons a footer offers.
#[derive(Clone, Debug, Default)]
struct Footer {
    cancel: bool,
    back: bool,
    skip: bool,
    primary: Option<String>,
    pending: bool,
    finished: bool,
}

/// Which footer buttons were pressed.
#[derive(Clone, Copy, Debug, Default)]
struct Pressed {
    cancel: bool,
    back: bool,
    skip: bool,
    primary: bool,
}

/// `.ui-wizard__footer`: a hairline, 12 pixels, then Cancel at the start and Back, Skip and the
/// primary button at the end, 8 pixels apart.
fn footer(ui: &mut Ui, theme: &Theme, footer: Footer) -> Pressed {
    let mut pressed = Pressed::default();
    let top = ui.cursor().min.y;
    ui.painter().hline(
        ui.max_rect().x_range(),
        top + 0.5,
        Stroke::new(1.0, theme.border()),
    );
    ui.add_space(12.0);
    let id = ui.unique_id().with("wizard-footer");
    crate::common::row_with_trail(
        ui,
        id,
        Align::Center,
        0.0,
        8.0,
        |ui| {
            if footer.cancel {
                pressed.cancel = ui
                    .add(
                        Button::new(strings::CANCEL)
                            .variant(Variant::Tertiary)
                            .enabled(!footer.pending),
                    )
                    .clicked();
            }
        },
        |ui| {
            if footer.back {
                pressed.back = ui
                    .add(Button::new(strings::BACK).enabled(!footer.pending))
                    .clicked();
            }
            if footer.skip {
                pressed.skip = ui
                    .add(
                        Button::new(strings::SKIP)
                            .variant(Variant::Tertiary)
                            .enabled(!footer.pending),
                    )
                    .clicked();
            }
            if let Some(label) = footer.primary {
                pressed.primary = ui
                    .add(
                        Button::new(label)
                            .variant(Variant::Primary)
                            .pending(footer.pending)
                            .enabled(!footer.finished),
                    )
                    .clicked();
            }
        },
    );
    pressed
}

/// `.ui-wizard[data-orientation='vertical']`: the steps in a column at least 140 pixels wide with
/// a hairline after it (padding 16), 24 pixels from the panel.
fn vertical_layout(
    ui: &mut Ui,
    theme: &Theme,
    id: Id,
    steps: impl FnOnce(&mut Ui),
    form: impl FnOnce(&mut Ui),
) {
    let width_id = id.with("steps-width");
    let last: f32 = memory::load(ui.ctx(), width_id).unwrap_or(140.0);
    let column = last.max(140.0);
    let origin = ui.cursor().min;
    let total = ui.available_width();
    let mut left = ui.new_child(
        UiBuilder::new()
            .id_salt(id.with("steps"))
            .max_rect(egui::Rect::from_min_size(
                origin,
                vec2(column, f32::INFINITY),
            ))
            .layout(Layout::top_down(Align::Min)),
    );
    steps(&mut left);
    let used = left.min_rect();
    crate::common::keep_size(ui, width_id, last, used.width(), "a wizard's steps");
    let x = origin.x + column + 16.0;
    let mut right = ui.new_child(
        UiBuilder::new()
            .id_salt(id.with("form"))
            .max_rect(egui::Rect::from_min_size(
                egui::pos2(x + 1.0 + 24.0, origin.y),
                vec2((origin.x + total - x - 25.0).max(0.0), f32::INFINITY),
            ))
            .layout(Layout::top_down(Align::Min)),
    );
    right.set_width(right.available_width());
    form(&mut right);
    let bottom = used.max.y.max(right.min_rect().max.y);
    ui.painter()
        .vline(x + 0.5, origin.y..=bottom, Stroke::new(1.0, theme.border()));
    ui.allocate_rect(
        egui::Rect::from_min_max(origin, egui::pos2(origin.x + total, bottom)),
        Sense::hover(),
    );
}

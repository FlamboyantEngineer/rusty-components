//! Form: validates the fields inside it when it is submitted (`specs/FORM.md`, after
//! ui-components' `Form`).
//!
//! Every [`crate::Field`] drawn inside a form registers with it as it draws: its label, its
//! control, the validation it shows and the validation its value has. A submit shows every
//! field's validation and, while any enabled, editable field has an error or a check running,
//! blocks and focuses the first such field.

use std::fmt;
use std::sync::Arc;

use egui::{Id, IdSalt, Key, Rect, Response, Sense, Ui, UiBuilder, UiStackInfo};

use crate::common::{memory, setters};
use crate::field::{Severity, Validation, ValidationMode, ValidationStatus};

/// The tag a form puts on its ui, which the fields inside read.
const FORM_TAG: &str = "rusty-components/form";

/// What a form tells the fields inside it.
#[derive(Clone, Copy, Debug)]
struct FormScope {
    id: Id,
    mode: ValidationMode,
    revealed: bool,
    /// Counts the resets: a field drops what it keeps from an earlier count.
    generation: u64,
    /// A submit or check is decided this pass: collapsed sections draw their fields unseen.
    checking: bool,
    /// Every field inside refuses edits, whatever its own `read_only` says (RC-FORM-1.13).
    read_only: bool,
}

/// The form around `ui`, if any. A form's fields end at an overlay opened inside it, since an
/// overlay draws in a ui of its own.
fn scope(ui: &Ui) -> Option<FormScope> {
    ui.stack()
        .iter()
        .find_map(|frame| frame.tags().get_downcast::<FormScope>(FORM_TAG).copied())
}

/// When a field shows its validation: its own mode, else its form's, else from the start.
pub(crate) fn field_mode(ui: &Ui, own: Option<ValidationMode>) -> ValidationMode {
    own.or_else(|| scope(ui).map(|form| form.mode))
        .unwrap_or(ValidationMode::Immediate)
}

/// Whether the form around `ui` has been submitted, so its fields show their validation.
pub(crate) fn revealed(ui: &Ui) -> bool {
    scope(ui).is_some_and(|form| form.revealed)
}

/// Whether the fields around `ui` are locked: they keep their value and their focus and refuse
/// edits (RC-FORM-1.13).
pub(crate) fn read_only(ui: &Ui) -> bool {
    scope(ui).is_some_and(|form| form.read_only)
}

/// Draws `content` as [`Ui::scope`] does, its fields read-only while `locked`. It needs a form
/// around it.
pub(crate) fn lock<R>(ui: &mut Ui, locked: bool, content: impl FnOnce(&mut Ui) -> R) -> R {
    let mut builder = UiBuilder::new();
    if let Some(form) = scope(ui).filter(|_| locked) {
        let form = FormScope {
            read_only: true,
            ..form
        };
        builder = builder.ui_stack_info(UiStackInfo::default().with_tag_value(FORM_TAG, form));
    }
    ui.scope_builder(builder, content).inner
}

/// Whether a field shows its validation: from the start, after its form's first submit, or as
/// its own state says for the other modes; always once its form has been submitted.
pub(crate) fn shows(ui: &Ui, mode: ValidationMode, own: bool) -> bool {
    revealed(ui)
        || match mode {
            ValidationMode::Immediate => true,
            ValidationMode::Submit => false,
            ValidationMode::Change | ValidationMode::Blur => own,
        }
}

/// A field as it registers with its form.
#[derive(Clone, Debug)]
pub(crate) struct FormEntry {
    pub label: String,
    pub control_id: Option<Id>,
    /// The validation the field shows.
    pub shown: Validation,
    /// The validation its value has, shown or not.
    pub actual: Validation,
    /// Disabled and read-only fields never block.
    pub blocks: bool,
}

impl FormEntry {
    /// Whether a submit blocks on it.
    fn is_blocking(&self) -> bool {
        self.blocks
            && matches!(
                self.actual.status,
                ValidationStatus::Invalid | ValidationStatus::Pending
            )
    }
}

/// Registers a field with the form around `ui`, if any.
pub(crate) fn register(ui: &Ui, entry: FormEntry) {
    if let Some(form) = scope(ui) {
        ui.data_mut(|data| {
            let entries =
                data.get_temp_mut_or_default::<Arc<Vec<FormEntry>>>(form.id.with("collect"));
            Arc::make_mut(entries).push(entry);
        });
    }
}

/// What a field keeps under `id`, unless its form was started over since (RC-FORM-1.11).
pub(crate) fn kept<M: Clone + Send + Sync + 'static>(ui: &Ui, id: Id) -> Option<M> {
    let generation = scope(ui).map_or(0, |form| form.generation);
    let seen_id = id.with("form-generation");
    if generation != crate::common::memory::load::<u64>(ui.ctx(), seen_id).unwrap_or(0) {
        crate::common::memory::store(ui.ctx(), seen_id, generation);
        crate::common::memory::forget_settled::<M>(ui.ctx(), id);
    }
    crate::common::memory::recall_settled(ui.ctx(), id)
}

/// Whether a press flips the checkbox or switch, or picks the radio, of `response`: a click or Space. egui presses the
/// focused widget on Enter too, which in a form submits it instead (RC-FORM-1.9).
pub(crate) fn flips(ui: &Ui, response: &Response) -> bool {
    if !response.clicked() {
        return false;
    }
    let by_enter = response.has_focus()
        && !response.clicked_by(egui::PointerButton::Primary)
        && ui.input(|input| input.key_pressed(Key::Enter) && !input.key_pressed(Key::Space));
    if by_enter {
        submit_form(ui);
    }
    !by_enter
}

/// Where the control that should come into view and the time it was asked for are kept.
fn reveal_id() -> Id {
    Id::unique("rusty-components/form-reveal")
}

/// Focuses the control `target` and has its field scroll into view, as a browser does for an
/// element it focuses.
pub(crate) fn focus_field(ctx: &egui::Context, target: Id) {
    ctx.memory_mut(|memory| memory.request_focus(target));
    let now = ctx.input(|input| input.time);
    memory::store(ctx, reveal_id(), (target, now));
    ctx.request_repaint();
}

/// Scrolls the field at `rect` into view when [`focus_field`] asked for its control `target`. A
/// section opening around it moves it for a while, so it follows until it is whole in view.
pub(crate) fn reveal_field(ui: &Ui, target: Id, rect: Rect) {
    /// How long a field may take to come into view, longer than any opening.
    const PATIENCE: f64 = 0.5;
    let asked: Option<(Id, f64)> = memory::load(ui.ctx(), reveal_id());
    let Some((_, since)) = asked.filter(|(asked, _)| *asked == target) else {
        return;
    };
    let late = ui.input(|input| input.time) - since > PATIENCE;
    if late || ui.clip_rect().contains_rect(rect) || !ui.memory(|memory| memory.has_focus(target)) {
        ui.data_mut(|data| data.remove::<(Id, f64)>(reveal_id()));
    } else {
        ui.scroll_to_rect(rect, None);
        ui.ctx().request_repaint();
    }
}

/// Tells the form around `ui` that a section hides its fields, so a submit looks into it first.
/// Returns whether this pass does: the section then draws its content with [`unseen`].
pub(crate) fn collapsed(ui: &Ui) -> bool {
    scope(ui).is_some_and(|form| {
        memory::store(ui.ctx(), form.id.with("collapsed"), true);
        form.checking
    })
}

/// Draws a collapsed section's `content` out of sight, taking no room, so its fields register.
/// Returns whether the form's first blocking field is among them: the section then opens
/// (RC-FORM-1.12).
pub(crate) fn unseen(ui: &mut Ui, builder: UiBuilder, content: &mut dyn FnMut(&mut Ui)) -> bool {
    let blocked = |ui: &Ui| {
        scope(ui).is_some_and(|form| {
            memory::load::<Arc<Vec<FormEntry>>>(ui.ctx(), form.id.with("collect"))
                .is_some_and(|entries| entries.iter().any(FormEntry::is_blocking))
        })
    };
    let before = blocked(ui);
    let mut child = ui.new_child(builder);
    child.set_clip_rect(Rect::NOTHING);
    content(&mut child);
    !before && blocked(ui)
}

/// Submits what holds the single-line field Enter was pressed in: the form around `ui`, else the
/// dialog it stands in when that one asked for it (RC-DIALOG-6.4).
pub(crate) fn request_submit(ui: &Ui) {
    if !submit_form(ui) {
        crate::common::keys::note_entered(ui);
    }
}

/// Asks the form around `ui` to submit at the end of the frame; whether there is one.
fn submit_form(ui: &Ui) -> bool {
    let form = scope(ui);
    if let Some(form) = &form {
        memory::store(ui.ctx(), form.id.with("requested"), true);
    }
    form.is_some()
}

/// The problems the form around `ui` showed last frame, for a problem list inside it.
pub(crate) fn problems(ui: &Ui) -> Option<Arc<Vec<Problem>>> {
    scope(ui).map(|form| {
        memory::load::<Arc<Vec<Problem>>>(ui.ctx(), form.id.with("problems")).unwrap_or_default()
    })
}

/// One problem a [`crate::ProblemList`] lists: a message, its severity, the label of its field
/// and what focus moves to (`ProblemListItem`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Problem {
    id: String,
    message: String,
    severity: Severity,
    label: Option<String>,
    target: Option<Id>,
}

impl Problem {
    /// An error keyed `id` reading `message`.
    pub fn new(id: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            message: message.into(),
            severity: Severity::Error,
            label: None,
            target: None,
        }
    }

    setters! {
        /// How serious it is; an error by default.
        #[must_use]
        severity(severity: Severity) = severity;
        /// The label of the field it is about.
        #[must_use]
        label(label: impl Into<String>) = Some(label.into());
        /// The widget focus moves to when the problem is chosen (`targetId`).
        #[must_use]
        target(target: Id) = Some(target);
    }

    /// The problem's key.
    pub fn id(&self) -> &str {
        &self.id
    }

    /// Its message.
    pub fn message(&self) -> &str {
        &self.message
    }

    /// Its severity.
    pub fn severity_of(&self) -> Severity {
        self.severity
    }

    /// The label of its field.
    pub fn label_of(&self) -> Option<&str> {
        self.label.as_deref()
    }

    /// What focus moves to.
    pub fn target_of(&self) -> Option<Id> {
        self.target
    }
}

/// A field a submit would block on (`FormBlocker`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FormBlocker {
    /// The field's label.
    pub label: String,
    /// `Invalid` or `Pending`.
    pub status: ValidationStatus,
    /// The message the field would show.
    pub message: Option<String>,
    /// The field's control, which focus moves to.
    pub control_id: Option<Id>,
}

/// What a form's content asks of it: a submit or a deliberate check.
#[derive(Clone, Copy, Debug, Default)]
pub struct FormActions {
    submit: bool,
    validate: bool,
    reset: bool,
}

impl FormActions {
    /// Submits the form at the end of the frame, as a submit button does.
    pub fn submit(&mut self) {
        self.submit = true;
    }

    /// Shows every field's validation and focuses the first blocking field, submitting nothing
    /// (`validate()`).
    pub fn validate(&mut self) {
        self.validate = true;
    }

    /// Starts the form over from the next frame (`reset`, RC-FORM-1.11): every field forgets
    /// that it showed its validation, what it held as committed and any text it could not read.
    /// The values are the caller's to clear.
    pub fn reset(&mut self) {
        self.reset = true;
    }
}

/// What [`Form::show`] reports.
pub struct FormResponse<R> {
    /// The form's id, which [`Form::reset`] takes.
    pub id: Id,
    /// What the content returned.
    pub inner: R,
    /// The form's area.
    pub response: Response,
    /// A submit went through: no field blocked it (`onSubmit`).
    pub submitted: bool,
    /// A submit or a check found fields blocking it and focused the first.
    pub blocked: bool,
    /// The fields a submit would block on now, in order (`getBlockers()`).
    pub blockers: Vec<FormBlocker>,
    /// The problems the fields show, in order, for a problem list.
    pub problems: Vec<Problem>,
}

impl<R> fmt::Debug for FormResponse<R> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FormResponse")
            .field("submitted", &self.submitted)
            .field("blocked", &self.blocked)
            .field("blockers", &self.blockers)
            .field("problems", &self.problems)
            .finish_non_exhaustive()
    }
}

/// A form, as ui-components' `Form` (RC-FORM-1): the fields drawn inside it register with it,
/// take its validation mode (show on submit by default) and are validated together when it is
/// submitted.
///
/// ```no_run
/// # egui::__run_test_ui(|ui| {
/// # let mut name = String::new();
/// use rusty_components::{Button, Form, TextField};
/// let form = Form::new("profile").show(ui, |ui, form| {
///     TextField::new("Name", &mut name).required(true).show(ui);
///     if ui.add(Button::new("Save")).clicked() {
///         form.submit();
///     }
/// });
/// if form.submitted {
///     // Save the values.
/// }
/// # });
/// ```
#[must_use = "show it with `.show(ui, |ui, form| …)`"]
pub struct Form {
    id_salt: IdSalt,
    mode: ValidationMode,
    pending: bool,
}

impl Form {
    /// A form whose kept state is named by `id_salt`.
    pub fn new(id_salt: impl std::hash::Hash + fmt::Debug) -> Self {
        Self {
            id_salt: IdSalt::new(id_salt),
            mode: ValidationMode::Submit,
            pending: false,
        }
    }

    /// Whether a save of the form still runs (RC-FORM-1.10): Enter and [`FormActions::submit`]
    /// then do nothing, as with a browser form whose submit button is pending. The form cannot
    /// see its submit button, so the caller sets this beside the button's own `pending`.
    pub fn pending(mut self, pending: bool) -> Self {
        self.pending = pending;
        self
    }

    /// Starts the form `id` ([`FormResponse::id`]) over from its next frame, as
    /// [`FormActions::reset`] does from inside it: after a save, say, for the next record.
    pub fn reset(ctx: &egui::Context, id: Id) {
        ctx.data_mut(|data| {
            data.remove::<bool>(id.with("revealed"));
            data.remove::<FormActions>(id.with("deferred"));
            *data.get_temp_mut_or_default::<u64>(id.with("generation")) += 1;
        });
        ctx.request_repaint();
    }

    /// When the fields inside show their validation, unless a field sets its own; after the
    /// first submit by default (RC-FORM-1.4).
    pub fn validation_mode(mut self, mode: ValidationMode) -> Self {
        self.mode = mode;
        self
    }

    /// Draws the form's content.
    pub fn show<R>(
        self,
        ui: &mut Ui,
        content: impl FnOnce(&mut Ui, &mut FormActions) -> R,
    ) -> FormResponse<R> {
        let mut content = Some(content);
        let mut inner = None;
        let response = self.show_dyn(ui, &mut |ui, actions| {
            if let Some(content) = content.take() {
                inner = Some(content(ui, actions));
            }
        });
        FormResponse {
            id: response.id,
            inner: inner.unwrap_or_else(|| unreachable!("the form always draws its content")),
            response: response.response,
            submitted: response.submitted,
            blocked: response.blocked,
            blockers: response.blockers,
            problems: response.problems,
        }
    }

    /// The body of [`Self::show`], compiled once.
    fn show_dyn(
        self,
        ui: &mut Ui,
        content: &mut dyn FnMut(&mut Ui, &mut FormActions),
    ) -> FormResponse<()> {
        let id = ui.make_persistent_id(self.id_salt);
        let revealed_id = id.with("revealed");
        let revealed: bool = memory::load(ui.ctx(), revealed_id).unwrap_or(false);
        // A submit or check that waited for the fields of collapsed sections (RC-FORM-1.12).
        let deferred: Option<FormActions> = ui.data_mut(|data| {
            data.insert_temp(id.with("collect"), Arc::new(Vec::<FormEntry>::new()));
            data.insert_temp(id.with("requested"), false);
            data.insert_temp(id.with("collapsed"), false);
            data.remove_temp(id.with("deferred"))
        });
        let scope = FormScope {
            id,
            mode: self.mode,
            revealed,
            generation: memory::load(ui.ctx(), id.with("generation")).unwrap_or(0),
            checking: deferred.is_some(),
            read_only: read_only(ui),
        };
        let mut actions = FormActions::default();
        let inner = ui.scope_builder(
            UiBuilder::new()
                .id_salt(id)
                .ui_stack_info(UiStackInfo::default().with_tag_value(FORM_TAG, scope)),
            |ui| content(ui, &mut actions),
        );
        let entries: Arc<Vec<FormEntry>> =
            memory::load(ui.ctx(), id.with("collect")).unwrap_or_default();
        let implicit: bool = memory::load(ui.ctx(), id.with("requested")).unwrap_or(false);
        // A running save refuses both ways to submit (RC-FORM-1.10).
        let mut submit = (actions.submit || implicit) && !self.pending;
        let mut validate = actions.validate;
        if let Some(deferred) = deferred {
            submit |= deferred.submit;
            validate |= deferred.validate;
        } else if (submit || validate)
            && memory::load(ui.ctx(), id.with("collapsed")).unwrap_or(false)
        {
            let waiting = FormActions {
                submit,
                validate,
                reset: false,
            };
            memory::store(ui.ctx(), id.with("deferred"), waiting);
            ui.ctx().request_repaint();
            (submit, validate) = (false, false);
        }
        let blockers: Vec<FormBlocker> = entries
            .iter()
            .filter(|entry| entry.is_blocking())
            .map(|entry| FormBlocker {
                label: entry.label.clone(),
                status: entry.actual.status,
                message: entry.actual.message.clone(),
                control_id: entry.control_id,
            })
            .collect();
        let mut blocked = false;
        let mut submitted = false;
        if submit || validate {
            // Every field shows its validation from the next frame on (RC-FORM-1.2).
            if !revealed {
                memory::store(ui.ctx(), revealed_id, true);
                ui.ctx().request_repaint();
            }
            if let Some(first) = blockers.first() {
                blocked = true;
                if let Some(control) = first.control_id {
                    focus_field(ui.ctx(), control);
                }
            } else {
                submitted = submit;
            }
        }
        // The problems the fields show; once revealed, what they will show from now on.
        let problems: Vec<Problem> = entries
            .iter()
            .enumerate()
            .flat_map(|(index, entry)| {
                let validation = if submit || validate {
                    &entry.actual
                } else {
                    &entry.shown
                };
                validation
                    .issues
                    .iter()
                    .enumerate()
                    .map(move |(at, issue)| {
                        let mut problem = Problem::new(format!("{index}-{at}"), &issue.message)
                            .severity(issue.severity)
                            .label(entry.label.clone());
                        problem.target = entry.control_id;
                        problem
                    })
                    .collect::<Vec<_>>()
            })
            .collect();
        // Stored again only when they changed: a quiet frame copies nothing.
        let problems_id = id.with("problems");
        let stored: Option<Arc<Vec<Problem>>> = memory::load(ui.ctx(), problems_id);
        if stored.is_none_or(|stored| *stored != problems) {
            memory::store(ui.ctx(), problems_id, Arc::new(problems.clone()));
        }
        if actions.reset {
            Self::reset(ui.ctx(), id);
        }
        let response = ui.interact(inner.response.rect, id.with("area"), Sense::hover());
        FormResponse {
            id,
            inner: (),
            response,
            submitted,
            blocked,
            blockers,
            problems,
        }
    }
}

/// Whether a change or focus leaving the field starts showing its validation, by its mode.
pub(crate) fn starts_showing(mode: ValidationMode, changed: bool, left: bool) -> bool {
    match mode {
        ValidationMode::Change => changed || left,
        ValidationMode::Blur => left,
        ValidationMode::Immediate | ValidationMode::Submit => false,
    }
}

/// What a field shows (its validation, or nothing yet) and the validation its form blocks on
/// while it shows nothing.
pub(crate) fn split(shown: bool, actual: Validation) -> (Validation, Option<Validation>) {
    if shown {
        (actual, None)
    } else {
        (Validation::hidden(), Some(actual))
    }
}

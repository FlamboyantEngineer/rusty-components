//! Form: validates the fields inside it when it is submitted (`specs/FORM.md`, after
//! ui-components' `Form`).
//!
//! Every [`crate::Field`] drawn inside a form registers with it as it draws: its label, its
//! control, the validation it shows and the validation its value has. A submit shows every
//! field's validation and, while any enabled, editable field has an error or a check running,
//! blocks and focuses the first such field.

use std::fmt;
use std::sync::Arc;

use egui::{Id, IdSalt, Response, Sense, Ui, UiBuilder, UiStackInfo};

use crate::field::{Severity, Validation, ValidationMode, ValidationStatus};

/// The tag a form puts on its ui, which the fields inside read.
const FORM_TAG: &str = "rusty-components/form";

/// What a form tells the fields inside it.
#[derive(Clone, Copy, Debug)]
struct FormScope {
    id: Id,
    mode: ValidationMode,
    revealed: bool,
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

/// Asks the form around `ui` to submit at the end of the frame, as Enter in a text field does.
pub(crate) fn request_submit(ui: &Ui) {
    if let Some(form) = scope(ui) {
        ui.data_mut(|data| data.insert_temp(form.id.with("requested"), true));
    }
}

/// The problems the form around `ui` showed last frame, for a problem list inside it.
pub(crate) fn problems(ui: &Ui) -> Option<Arc<Vec<Problem>>> {
    scope(ui).map(|form| {
        ui.data(|data| data.get_temp::<Arc<Vec<Problem>>>(form.id.with("problems")))
            .unwrap_or_default()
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

    /// How serious it is; an error by default.
    #[must_use]
    pub fn severity(mut self, severity: Severity) -> Self {
        self.severity = severity;
        self
    }

    /// The label of the field it is about.
    #[must_use]
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// The widget focus moves to when the problem is chosen (`targetId`).
    #[must_use]
    pub fn target(mut self, target: Id) -> Self {
        self.target = Some(target);
        self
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
}

/// What [`Form::show`] reports.
pub struct FormResponse<R> {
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
}

impl Form {
    /// A form whose kept state is named by `id_salt`.
    pub fn new(id_salt: impl std::hash::Hash + fmt::Debug) -> Self {
        Self {
            id_salt: IdSalt::new(id_salt),
            mode: ValidationMode::Submit,
        }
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
        let revealed: bool = ui.data(|data| data.get_temp(revealed_id)).unwrap_or(false);
        let scope = FormScope {
            id,
            mode: self.mode,
            revealed,
        };
        ui.data_mut(|data| {
            data.insert_temp(id.with("collect"), Arc::new(Vec::<FormEntry>::new()));
            data.insert_temp(id.with("requested"), false);
        });
        let mut actions = FormActions::default();
        let inner = ui.scope_builder(
            UiBuilder::new()
                .id_salt(id)
                .ui_stack_info(UiStackInfo::default().with_tag_value(FORM_TAG, scope)),
            |ui| content(ui, &mut actions),
        );
        let entries: Arc<Vec<FormEntry>> = ui
            .data(|data| data.get_temp(id.with("collect")))
            .unwrap_or_default();
        let implicit: bool = ui
            .data(|data| data.get_temp(id.with("requested")))
            .unwrap_or(false);
        let submit = actions.submit || implicit;
        let blockers: Vec<FormBlocker> = entries
            .iter()
            .filter(|entry| {
                entry.blocks
                    && matches!(
                        entry.actual.status,
                        ValidationStatus::Invalid | ValidationStatus::Pending
                    )
            })
            .map(|entry| FormBlocker {
                label: entry.label.clone(),
                status: entry.actual.status,
                message: entry.actual.message.clone(),
                control_id: entry.control_id,
            })
            .collect();
        let mut blocked = false;
        let mut submitted = false;
        if submit || actions.validate {
            // Every field shows its validation from the next frame on (RC-FORM-1.2).
            if !revealed {
                ui.data_mut(|data| data.insert_temp(revealed_id, true));
                ui.ctx().request_repaint();
            }
            if let Some(first) = blockers.first() {
                blocked = true;
                if let Some(control) = first.control_id {
                    ui.memory_mut(|memory| memory.request_focus(control));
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
                let validation = if submit || actions.validate {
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
        let stored: Option<Arc<Vec<Problem>>> = ui.data(|data| data.get_temp(problems_id));
        if stored.is_none_or(|stored| *stored != problems) {
            ui.data_mut(|data| data.insert_temp(problems_id, Arc::new(problems.clone())));
        }
        let response = ui.interact(inner.response.rect, id.with("area"), Sense::hover());
        FormResponse {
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

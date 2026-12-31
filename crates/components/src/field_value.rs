//! What the fields that commit on every pick share: when their validation shows, their restore
//! button and their accessibility node (RC-FIELD-3.3, after ui-components' `useFieldControl`).

use egui::{Color32, Id, Response, Ui};
use rusty_theme::{Size, Theme};

use crate::common::access::accesskit_node;
use crate::{
    Button, Glyph, Issue, Validation, ValidationStatus, Validity, Variant, field::ValidationMode,
    strings,
};

/// Whether a field's validation shows yet, by its mode: from the start, once a pick changed the
/// value, or once focus left the field. Keeps what it needs under `id`.
pub(crate) fn validation_shown(
    ui: &Ui,
    id: Id,
    own: Option<ValidationMode>,
    changed: bool,
    focus_within: bool,
) -> bool {
    let mode = crate::form::field_mode(ui, own);
    let (mut shown, was_within): (bool, bool) =
        crate::form::kept(ui, id.with("shown")).unwrap_or((false, false));
    shown |= crate::form::starts_showing(mode, changed, was_within && !focus_within);
    // Nothing to come back to: the field would start the same (RC-FIELD-6.6).
    let settled = !shown && !focus_within;
    let state = (shown, focus_within);
    crate::common::memory::keep_settled(ui.ctx(), id.with("shown"), state, settled);
    crate::form::shows(ui, mode, shown)
}

/// Whether a field's validation showed last frame, before this frame's edits.
pub(crate) fn validation_was_shown(ui: &Ui, id: Id, own: Option<ValidationMode>) -> bool {
    let mode = crate::form::field_mode(ui, own);
    let own_shown =
        crate::form::kept::<(bool, bool)>(ui, id.with("shown")).is_some_and(|(shown, _)| shown);
    crate::form::shows(ui, mode, own_shown)
}

/// The first of `values` past a bound, as the issue a date field reports; `show` writes a bound.
pub(crate) fn bound_issue<T: Copy + PartialOrd>(
    values: &[T],
    (min, max): (Option<T>, Option<T>),
    show: impl Fn(T) -> String,
) -> Option<Issue> {
    values.iter().find_map(|value| {
        if let Some(min) = min.filter(|min| value < min) {
            return Some(
                Issue::error(strings::date_too_early(&show(min)))
                    .with_validity(Validity::RangeUnderflow),
            );
        }
        max.filter(|max| value > max).map(|max| {
            Issue::error(strings::date_too_late(&show(max))).with_validity(Validity::RangeOverflow)
        })
    })
}

/// A field's validation from its own `issues` and the caller's `error`: what it shows, and what
/// its form blocks on while it shows nothing. `shown` turns on once a change or focus leaving the
/// field starts showing it.
pub(crate) fn settle(
    ui: &Ui,
    options: &FieldOptions,
    shown: &mut bool,
    (changed, left): (bool, bool),
    empty: bool,
    mut issues: Vec<Issue>,
    error: Option<&String>,
) -> (Validation, Option<Validation>) {
    let mode = crate::form::field_mode(ui, options.validation_mode);
    *shown |= crate::form::starts_showing(mode, changed, left);
    issues.extend(error.map(Issue::error));
    crate::form::split(
        crate::form::shows(ui, mode, *shown),
        Validation::decide(options.required, empty, issues, false),
    )
}

/// The size one step below a field's, which its buttons take (`xs` stays `xs`).
pub(crate) fn smaller(size: Size) -> Size {
    match size {
        Size::Xs | Size::Sm => Size::Xs,
        Size::Md => Size::Sm,
        Size::Lg => Size::Md,
    }
}

/// The ghost button after a dirty control that puts the committed value back, named
/// `Restore <label>` (`showRestoreButton`).
///
/// It goes once pressed: the field calls [`crate::focus::recover`] with `id` after its control, so
/// the control takes the focus the button had (RC-FOCUS-1.5).
pub(crate) fn restore_button(ui: &mut Ui, id: Id, label: &str, size: Size) -> Response {
    let button = ui
        .push_id(id.with("restore"), |ui| {
            ui.add(
                Button::icon(Glyph::ArrowPath, strings::restore_value(label))
                    .variant(Variant::Ghost)
                    .size(smaller(size)),
            )
        })
        .inner;
    crate::focus::watch(&button, id);
    button
}

/// A caller's check of a text value.
pub(crate) type TextCheck<'a> = Box<dyn Fn(&str) -> Vec<crate::Issue> + 'a>;

/// A caller's check of a field's value.
pub(crate) type Check<'a, T> = Box<dyn Fn(T) -> Vec<crate::Issue> + 'a>;

/// The value a caller saved, which a field shows dirty against and restores.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Saved<T>(pub T);

/// The committed value a field keeps while its caller gives none, and whether focus was inside
/// the field last frame: when an edit starts, commits and is over (RC-TEXT-FIELD-2.1).
#[derive(Clone, Debug)]
pub(crate) struct Baseline<T> {
    own: Option<T>,
    /// Focus was inside the field, on its value or its buttons, last frame.
    pub focus_within: bool,
}

impl<T> Default for Baseline<T> {
    fn default() -> Self {
        Self {
            own: None,
            focus_within: false,
        }
    }
}

/// The committed value a field that commits on every pick keeps while its caller gives none. A pick
/// stays an edit until the caller gives it back as committed; a value the caller changes while the
/// field has no focus (another record, a late load) is the committed one from then on.
#[derive(Clone, Debug, Default)]
pub(crate) struct PickBaseline {
    own: Option<Vec<String>>,
    /// The value, and whether the field held the focus, as its last frame ended.
    last: Option<(Vec<String>, bool)>,
}

impl PickBaseline {
    /// The committed value for this frame, from the `value` and the one `given` by the caller.
    pub fn begin(&mut self, value: &[String], given: Option<&Vec<String>>) -> Vec<String> {
        let changed_outside = |(last, focused): &(Vec<String>, bool)| !focused && last != value;
        if self.last.as_ref().is_none_or(changed_outside) {
            self.own = Some(value.to_vec());
        }
        let committed = given.or(self.own.as_ref());
        committed.map_or_else(|| value.to_vec(), Clone::clone)
    }

    /// Notes the `value` this frame ends with and whether the field or its list has the focus.
    pub fn end(&mut self, value: &[String], focused: bool) {
        self.last = Some((value.to_vec(), focused));
    }
}

/// What a frame did to a field's value, for [`Baseline::settle`].
#[derive(Clone, Copy, Debug)]
pub(crate) struct Step {
    /// The value differs from the committed one.
    pub differs: bool,
    /// Something other than leaving commits: Enter, a finished code.
    pub now: bool,
    /// The value changed this frame.
    pub edited: bool,
    /// Focus is inside the field, on its value or its buttons.
    pub focus_within: bool,
    /// The field is read-only or disabled: it neither commits nor is dirty.
    pub locked: bool,
    /// The caller gives the committed value, so a commit leaves the field dirty until it does.
    pub given: bool,
}

/// How a frame ends for a field's value.
#[derive(Clone, Debug)]
pub(crate) struct Settled<T> {
    /// The value committed this frame.
    pub committed: Option<T>,
    pub dirty: bool,
    /// Focus left the field.
    pub left: bool,
}

impl<T: Clone + PartialEq> Baseline<T> {
    /// The committed value for this frame: the one `given` by the caller, else the field's own. A
    /// `value` that changed while no edit was under way (another record, a late load) is the
    /// committed one from then on. `focused` tells whether focus is in the field already.
    pub fn begin(&mut self, value: &T, given: Option<T>, focused: bool) -> T {
        if !self.focus_within && !focused {
            self.keep(value);
        }
        given
            .or_else(|| self.own.clone())
            .unwrap_or_else(|| value.clone())
    }

    /// Takes `value` as the field's own committed one.
    pub fn keep(&mut self, value: &T) {
        match &mut self.own {
            Some(own) => own.clone_from(value),
            None => self.own = Some(value.clone()),
        }
    }

    /// Commits a value that differs when the `step` says so, when focus left the field, and when
    /// an edit came without focus, as assistive technology makes one: no focus leaves it later.
    pub fn settle(&mut self, value: &T, step: Step) -> Settled<T> {
        let left = self.focus_within && !step.focus_within;
        self.focus_within = step.focus_within;
        let differs = step.differs && !step.locked;
        let commits = differs && (step.now || left || step.edited && !step.focus_within);
        if commits && !step.given {
            self.keep(value);
        }
        Settled {
            committed: commits.then(|| value.clone()),
            dirty: differs && (step.given || !commits),
            left,
        }
    }

    /// Nothing is kept that a field starting with `value` would not have.
    pub fn is_start(&self, value: &T) -> bool {
        !self.focus_within && self.own.as_ref() == Some(value)
    }
}

/// The field props every commit-on-pick field takes (`FieldInputProps`).
#[derive(Clone, Debug)]
pub(crate) struct FieldOptions {
    pub label: String,
    pub description: Option<String>,
    pub help: crate::FieldHelp,
    pub layout: crate::LabelLayout,
    pub required: bool,
    pub read_only: bool,
    pub enabled: bool,
    pub size: Size,
    pub density: crate::Density,
    pub width: Option<f32>,
    pub show_restore_button: bool,
    pub validation_mode: Option<ValidationMode>,
    pub id_salt: Option<egui::IdSalt>,
}

impl FieldOptions {
    pub fn new(label: String) -> Self {
        Self {
            label,
            description: None,
            help: crate::FieldHelp::default(),
            layout: crate::LabelLayout::default(),
            required: false,
            read_only: false,
            enabled: true,
            size: Size::Md,
            density: crate::Density::default(),
            width: None,
            show_restore_button: false,
            validation_mode: None,
            id_salt: None,
        }
    }

    /// The frame of a trigger whose picks commit at once, without a dirty state.
    pub fn trigger_frame(
        &self,
        focused: bool,
        status: ValidationStatus,
        disabled: bool,
    ) -> crate::FrameState {
        crate::FrameState {
            focused,
            dirty: false,
            status,
            read_only: self.read_only,
            disabled,
        }
    }

    /// The field around the control, and the salt its ids derive from. Takes the lock of the
    /// form around `ui` into `read_only` first.
    pub fn field(&mut self, ui: &Ui) -> (crate::Field, egui::IdSalt) {
        self.read_only |= crate::form::read_only(ui);
        let mut field = crate::Field::new(self.label.clone())
            .label_layout(self.layout)
            .required(self.required)
            .size(self.size)
            .density(self.density)
            .enabled(self.enabled);
        if let Some(description) = &self.description {
            field = field.description(description.clone());
        }
        field = field.with_help(&self.help);
        if let Some(width) = self.width {
            field = field.width(width);
        }
        let salt = self
            .id_salt
            .unwrap_or_else(|| crate::common::memory::own_salt(ui, &self.label));
        (field, salt)
    }
}

/// The setters of [`FieldOptions`] on a field that keeps them in `options`; `no_restore`
/// leaves out `show_restore_button` for a field without a restore button.
macro_rules! field_option_setters {
    () => {
        $crate::field_value::field_option_setters!(no_restore);

        $crate::common::setters! {
            /// Shows a button that puts the committed value back while the value differs from it.
            show_restore_button(show: bool) => options.show_restore_button = show;
        }
    };
    (no_restore) => {
        $crate::common::setters! {
            /// Help text under the control, which describes it.
            description(description: impl Into<String>) => options.description =
                Some(description.into());
            /// Help for the control, inline under it unless [`Self::help_button`] puts it in a help
            /// button's tooltip (RC-FIELD-1.7).
            help(help: impl Into<String>) => options.help.text = Some(help.into());
            /// Shows the help from a help button after the control; off by default (RC-FIELD-1.7).
            help_button(show: bool) => options.help.button = show;
            /// Where the label sits.
            label_layout(layout: $crate::LabelLayout) => options.layout = layout;
            /// Marks the field required.
            required(required: bool) => options.required = required;
            /// Shows the value and keeps the control focusable, but refuses every pick.
            read_only(read_only: bool) => options.read_only = read_only;
            /// Disables the field.
            enabled(enabled: bool) => options.enabled = enabled;
            /// The control size, which also sets the field's type.
            size(size: $crate::Size) => options.size = size;
            /// How much room the field keeps for its message.
            density(density: $crate::Density) => options.density = density;
            /// The field's width; 280 pixels by default.
            width(width: f32) => options.width = $crate::layout::bound(width);
            /// When the validation shows.
            validation_mode(mode: $crate::ValidationMode) => options.validation_mode = Some(mode);
            /// Names the field's kept state; its label by default.
            id_salt(id_salt: impl std::hash::Hash + std::fmt::Debug) => options.id_salt =
                Some(egui::IdSalt::new(id_salt));
        }
    };
}

pub(crate) use field_option_setters;

/// Draws a control with one focusable id and reports both its visible and its actual
/// validation to its field. The form lock is applied before the control takes ownership.
macro_rules! show_field_control {
    ($response:ty) => {
        /// Draws the field.
        pub fn show(mut self, ui: &mut egui::Ui) -> $response {
            let (field, salt) = self.options.field(ui);
            let read_only = self.options.read_only;
            field
                .show(ui, salt, |ui, context| {
                    let (out, actual) = self.control(ui, context.id, context.control_id);
                    let report = $crate::FieldReport::of(
                        context.control_id,
                        out.validation.clone(),
                        read_only,
                        actual,
                    );
                    (out, report)
                })
                .inner
        }
    };
}

pub(crate) use show_field_control;

/// What a field that commits on every pick reports (a boolean field, a choice group, a rating
/// field).
pub struct PickResponse<T> {
    /// The control's response; for a group, the group's.
    pub response: Response,
    /// The value changed this frame: picked or restored.
    pub changed: bool,
    /// The value a pick committed this frame (`onCommit`); a restore commits nothing.
    pub committed: Option<T>,
    /// The restore button put the committed value back this frame.
    pub restored: bool,
    /// The value differs from the committed value the caller gave.
    pub dirty: bool,
    /// The validation the field shows.
    pub validation: crate::Validation,
}

impl<T: std::fmt::Debug> std::fmt::Debug for PickResponse<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PickResponse")
            .field("changed", &self.changed)
            .field("committed", &self.committed)
            .field("restored", &self.restored)
            .field("dirty", &self.dirty)
            .field("validation", &self.validation)
            .finish_non_exhaustive()
    }
}

/// What a pick field's control drew.
pub(crate) struct Control<T> {
    /// The control's response; its id is what the field names.
    pub response: Response,
    /// The value the reader picked this frame, if any.
    pub pick: Option<T>,
    /// Focus is somewhere in the control.
    pub focus_within: bool,
    /// What a group gives focus to when its form or a problem list asks for it: its chosen
    /// option, else its first one that takes focus. A control that takes focus itself has none.
    pub stop: Option<Id>,
    /// The control's own accessible name, when it is not the field's label alone (a toggle
    /// button is named by its caption, then the label).
    pub name: Option<String>,
}

impl<T> Control<T> {
    /// A control that takes the focus itself and that the field's label names.
    pub fn of(response: Response, pick: Option<T>) -> Self {
        Self {
            focus_within: response.has_focus(),
            response,
            pick,
            stop: None,
            name: None,
        }
    }
}

/// What a pick field's control is told while it draws.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ControlState {
    /// Read-only or disabled: picks are refused.
    pub locked: bool,
    /// What the field shows of its checks.
    pub status: ValidationStatus,
    /// Read-only, by the field itself or the form around it.
    pub read_only: bool,
    /// The value differs from the committed one, in a field that offers edits.
    pub dirty: bool,
    pub enabled: bool,
}

impl ControlState {
    /// The field shows an error.
    pub fn invalid(self) -> bool {
        self.status == ValidationStatus::Invalid
    }

    /// The border the state gives a control in place of its own: danger, then the unsaved tone.
    pub fn edge(self, theme: &Theme) -> Option<Color32> {
        if self.invalid() {
            Some(theme.tokens.danger.color())
        } else {
            self.dirty.then(|| theme.tokens.dirty.color())
        }
    }

    /// [`Self::edge`] of a control that also shows a warning.
    pub fn warned_edge(self, theme: &Theme) -> Option<Color32> {
        if self.status == ValidationStatus::Warning {
            Some(theme.tokens.warning.color())
        } else {
            self.edge(theme)
        }
    }
}

/// How a pick field checks its value.
pub(crate) struct PickRules<'r, T> {
    /// The value counts as empty for the required check.
    pub empty: &'r dyn Fn(&T) -> bool,
    /// The caller's and the control's own issues.
    pub issues: &'r dyn Fn(&T) -> Vec<crate::Issue>,
    /// Work on the value still runs, such as an upload: the field is pending (`isPending`).
    pub pending: bool,
}

/// Draws a field around a control that commits every pick, with the restore button after the
/// control while it is dirty: the flow ui-components' `useFieldControl` gives a boolean field, a
/// choice group and a rating field.
pub(crate) fn show_pick_field<T: Clone + PartialEq>(
    ui: &mut Ui,
    options: &FieldOptions,
    value: &mut T,
    committed: Option<&T>,
    rules: &PickRules<'_, T>,
    draw: impl FnOnce(&mut Ui, &crate::FieldContext, &T, ControlState) -> Control<T>,
) -> PickResponse<T> {
    let mut options = options.clone();
    let (field, salt) = options.field(ui);
    let options = &options;
    let enabled = options.enabled && ui.is_enabled();
    let mut own_name = None;
    let response = field
        .show(ui, salt, |ui, context| {
            let decide = |value: &T, shown: bool| {
                if shown {
                    crate::Validation::decide(
                        options.required,
                        (rules.empty)(value),
                        (rules.issues)(value),
                        rules.pending,
                    )
                } else {
                    crate::Validation::hidden()
                }
            };
            let was_shown = validation_was_shown(ui, context.id, options.validation_mode);
            let locked = options.read_only || !enabled;
            let state = ControlState {
                locked,
                status: decide(value, was_shown).status,
                read_only: options.read_only,
                dirty: !locked && committed.is_some_and(|committed| committed != value),
                enabled,
            };
            let (control, restore) = ui
                .horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    let control = draw(ui, context, value, state);
                    let restore = (options.show_restore_button && state.dirty)
                        .then(|| restore_button(ui, context.id, &options.label, options.size));
                    (control, restore)
                })
                .inner;
            crate::focus::recover(ui, context.id, ui.min_rect(), control.stop);
            let mut changed = false;
            let mut picked = None;
            let mut restored = false;
            if let Some(pick) = control.pick
                && !state.locked
                && pick != *value
            {
                *value = pick.clone();
                changed = true;
                picked = Some(pick);
            }
            if let Some(restore) = &restore
                && restore.clicked()
                && let Some(committed) = committed
            {
                *value = committed.clone();
                changed = true;
                restored = true;
            }
            let focus_within =
                control.focus_within || restore.as_ref().is_some_and(Response::has_focus);
            let shown = validation_shown(
                ui,
                context.id,
                options.validation_mode,
                changed,
                focus_within,
            );
            let (validation, actual) = crate::form::split(shown, decide(value, true));
            let name = control.name;
            let mut response = control.response;
            if changed {
                response.mark_changed();
                ui.ctx().request_repaint();
            }
            let report = crate::FieldReport {
                focus_id: control.stop,
                ..crate::FieldReport::of(response.id, validation.clone(), options.read_only, actual)
            };
            own_name = name;
            (
                PickResponse {
                    response,
                    changed,
                    committed: picked,
                    restored,
                    dirty: !state.locked && committed.is_some_and(|committed| committed != value),
                    validation,
                },
                report,
            )
        })
        .inner;
    // The field names its control by the label; a control with a name of its own keeps it.
    if let Some(name) = own_name {
        accesskit_node(ui.ctx(), response.response.id, &mut |node| {
            node.set_label(name.as_str());
        });
    }
    response
}

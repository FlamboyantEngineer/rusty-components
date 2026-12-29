//! Combobox field: a combobox with the field's label, description, validation and dirty state
//! (RC-COMBOBOX-8).

use egui::Ui;
use rusty_theme::Size;

use super::{Combobox, ComboboxResponse};
use crate::common::{memory, setters};
use crate::field_value::{FieldOptions, PickBaseline};
use crate::{FieldReport, Issue, LabelLayout, Validation, ValidationMode};

/// What a combobox field reports.
#[derive(Debug)]
pub struct ComboboxFieldResponse {
    /// The combobox's own report.
    pub combobox: ComboboxResponse,
    /// The field's validation, as its message line shows it.
    pub validation: Validation,
}

/// What a combobox field keeps between passes.
#[derive(Clone, Debug, Default)]
struct Memory {
    baseline: PickBaseline,
    shown: bool,
}

/// A field whose control is a [`Combobox`]: its label names the input, its description
/// describes it, and it validates the chosen value (RC-COMBOBOX-8.1).
#[must_use = "show it with `.show(ui)`"]
pub struct ComboboxField<'a> {
    options: FieldOptions,
    combobox: Combobox<'a>,
    error: Option<String>,
    committed: Option<Vec<String>>,
}

impl<'a> ComboboxField<'a> {
    /// A field named `label` around `combobox`.
    pub fn new(label: impl Into<String>, combobox: Combobox<'a>) -> Self {
        Self {
            options: FieldOptions::new(label.into()),
            combobox,
            error: None,
            committed: None,
        }
    }

    /// Takes a wrapping picker's field options whole.
    pub(crate) fn with_options(mut self, options: FieldOptions) -> Self {
        self.options = options;
        self
    }

    setters! {
        /// Help text under the control.
        description(description: impl Into<String>) => options.description =
            Some(description.into());
        /// Help for the control, inline under it unless [`Self::help_button`] puts it in a help
        /// button's tooltip (RC-FIELD-1.7).
        help(help: impl Into<String>) => options.help.text = Some(help.into());
        /// Shows the help from a help button after the control; off by default (RC-FIELD-1.7).
        help_button(show: bool) => options.help.button = show;
        /// How much room the field keeps for its message (`Compact` for dense rows).
        density(density: crate::Density) => options.density = density;
        /// Where the label sits.
        label_layout(layout: LabelLayout) => options.layout = layout;
        /// An empty value is invalid with "A value is required."
        required(required: bool) => options.required = required;
        /// The size of the field and its combobox.
        size(size: Size) => options.size = size;
        /// The field's width; 280 pixels by default.
        width(width: f32) => options.width = crate::layout::bound(width);
        /// An error from outside, such as a form's.
        error(message: Option<&str>) = message.map(str::to_owned);
        /// The committed value, which marks the field dirty while the value differs. Without
        /// it, a value set while the field has no focus is the committed one.
        committed(ids: impl IntoIterator<Item = impl Into<String>>) =
            Some(ids.into_iter().map(Into::into).collect());
        /// When the field shows its validation.
        validation_mode(mode: ValidationMode) => options.validation_mode = Some(mode);
    }

    /// Draws the field.
    pub fn show(mut self, ui: &mut Ui) -> ComboboxFieldResponse {
        // The combobox says whether the field is enabled and read-only, and names its state.
        self.options.enabled = self.combobox.enabled;
        self.options.read_only = self.combobox.read_only;
        self.options.id_salt = Some(self.combobox.id_salt);
        let (field, _) = self.options.field(ui);
        let salt = self.combobox.id_salt;
        let memory_id = ui.make_persistent_id(salt).with("field");
        let mut memory: Memory = crate::form::kept(ui, memory_id).unwrap_or_default();
        let ids = self.combobox.value.ids();
        let dirty = ids != memory.baseline.begin(&ids, self.committed.as_ref());
        let label = self.options.label.clone();
        let required = self.options.required;
        let issues: Vec<Issue> = self.error.iter().map(Issue::error).collect();
        let mode = crate::form::field_mode(ui, self.options.validation_mode);
        let was_shown = crate::form::shows(ui, mode, memory.shown);
        let size = self.options.size;
        let read_only = self.options.read_only;
        let combobox = self.combobox;
        let response = field.show(ui, (salt, "field"), |ui, context| {
            let width = ui.available_width();
            let decide = |ids: &[String]| {
                Validation::decide(required, ids.is_empty(), issues.clone(), false)
            };
            let invalid_shown = was_shown && decide(&ids).is_invalid();
            let response = combobox
                .label(label)
                .size(size)
                .width(width)
                .dirty(dirty)
                .invalid(invalid_shown)
                .control_id(context.control_id)
                .show(ui);
            let left = response.open_changed.is_some_and(|(open, _)| !open)
                || response.response.lost_focus();
            let focused = response.open || ui.memory(|m| m.has_focus(context.control_id));
            memory.baseline.end(&response.value, focused);
            if crate::form::starts_showing(mode, response.changed.is_some(), left) {
                memory.shown = true;
            }
            let (validation, actual) = crate::form::split(
                crate::form::shows(ui, mode, memory.shown),
                decide(&response.value),
            );
            let report = FieldReport::of(context.control_id, validation, read_only, actual);
            (response, report)
        });
        memory::store(ui.ctx(), memory_id, memory);
        let combobox = response.inner;
        let validation = response.validation;
        ComboboxFieldResponse {
            combobox,
            validation,
        }
    }
}

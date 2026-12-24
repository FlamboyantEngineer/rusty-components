//! Combobox field: a combobox with the field's label, description, validation and dirty state
//! (RC-COMBOBOX-8).

use egui::Ui;
use rusty_theme::Size;

use super::{Combobox, ComboboxResponse};
use crate::common::memory;
use crate::{Field, FieldReport, Issue, LabelLayout, Validation, ValidationMode};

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
    committed: Option<Vec<String>>,
    shown: bool,
}

/// A field whose control is a [`Combobox`]: its label names the input, its description
/// describes it, and it validates the chosen value (RC-COMBOBOX-8.1).
#[must_use = "show it with `.show(ui)`"]
pub struct ComboboxField<'a> {
    label: String,
    combobox: Combobox<'a>,
    description: Option<String>,
    help: crate::FieldHelp,
    layout: LabelLayout,
    density: crate::Density,
    required: bool,
    size: Size,
    width: Option<f32>,
    error: Option<String>,
    committed: Option<Vec<String>>,
    validation_mode: Option<ValidationMode>,
}

impl<'a> ComboboxField<'a> {
    /// A field named `label` around `combobox`.
    pub fn new(label: impl Into<String>, combobox: Combobox<'a>) -> Self {
        Self {
            label: label.into(),
            combobox,
            description: None,
            help: crate::FieldHelp::default(),
            layout: LabelLayout::default(),
            density: crate::Density::default(),
            required: false,
            size: Size::Md,
            width: None,
            error: None,
            committed: None,
            validation_mode: None,
        }
    }

    /// Help text under the control.
    pub fn description(mut self, description: impl Into<String>) -> Self {
        self.description = Some(description.into());
        self
    }

    /// Help for the control, inline under it unless [`Self::help_button`] puts it in a help
    /// button's tooltip (RC-FIELD-1.7).
    pub fn help(mut self, help: impl Into<String>) -> Self {
        self.help.text = Some(help.into());
        self
    }

    /// Shows the help from a help button after the control; off by default (RC-FIELD-1.7).
    pub fn help_button(mut self, show: bool) -> Self {
        self.help.button = show;
        self
    }

    /// How much room the field keeps for its message (`Compact` for dense rows).
    pub fn density(mut self, density: crate::Density) -> Self {
        self.density = density;
        self
    }

    /// Where the label sits.
    pub fn label_layout(mut self, layout: LabelLayout) -> Self {
        self.layout = layout;
        self
    }

    /// An empty value is invalid with "A value is required."
    pub fn required(mut self, required: bool) -> Self {
        self.required = required;
        self
    }

    /// The size of the field and its combobox.
    pub fn size(mut self, size: Size) -> Self {
        self.size = size;
        self
    }

    /// The field's width; 280 pixels by default.
    pub fn width(mut self, width: f32) -> Self {
        self.width = Some(width);
        self
    }

    /// An error from outside, such as a form's.
    pub fn error(mut self, message: Option<&str>) -> Self {
        self.error = message.map(str::to_owned);
        self
    }

    /// The committed value, which marks the field dirty while the value differs; the value it
    /// first showed by default.
    pub fn committed(mut self, ids: impl IntoIterator<Item = impl Into<String>>) -> Self {
        self.committed = Some(ids.into_iter().map(Into::into).collect());
        self
    }

    /// When the field shows its validation.
    pub fn validation_mode(mut self, mode: ValidationMode) -> Self {
        self.validation_mode = Some(mode);
        self
    }

    /// Draws the field.
    pub fn show(self, ui: &mut Ui) -> ComboboxFieldResponse {
        let mut field = Field::new(self.label.clone())
            .label_layout(self.layout)
            .density(self.density)
            .required(self.required)
            .size(self.size)
            .enabled(self.combobox.enabled);
        if let Some(description) = &self.description {
            field = field.description(description.clone());
        }
        field = field.with_help(&self.help);
        if let Some(width) = self.width {
            field = field.width(width);
        }
        let salt = self.combobox.id_salt;
        let memory_id = ui.make_persistent_id(salt).with("field");
        let mut memory: Memory = crate::form::kept(ui, memory_id).unwrap_or_default();
        let ids = self.combobox.value.ids();
        let committed = self
            .committed
            .clone()
            .or_else(|| memory.committed.clone())
            .unwrap_or_else(|| ids.clone());
        memory.committed.get_or_insert_with(|| ids.clone());
        let dirty = ids != committed;
        let label = self.label.clone();
        let required = self.required;
        let issues: Vec<Issue> = self.error.iter().map(Issue::error).collect();
        let mode = crate::form::field_mode(ui, self.validation_mode);
        let was_shown = crate::form::shows(ui, mode, memory.shown);
        let size = self.size;
        let read_only = self.combobox.read_only;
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
            if crate::form::starts_showing(mode, response.changed.is_some(), left) {
                memory.shown = true;
            }
            let (validation, actual) = crate::form::split(
                crate::form::shows(ui, mode, memory.shown),
                decide(&response.value),
            );
            let report = FieldReport {
                validation,
                note: None,
                control_id: Some(context.control_id),
                read_only,
                actual,
                focus_id: None,
            };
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

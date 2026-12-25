//! The field around a control: its label, required marker, description, validation message and
//! the frame its input draws (`specs/FIELD.md`, after ui-components' `Field`).

use std::hash::Hash;

use egui::{
    Align, Color32, CornerRadius, Id, Layout, Painter, Rect, RichText, Sense, Shape, Stroke,
    StrokeKind, Ui, accesskit, vec2,
};
use rusty_theme::{Flavor, Size, Theme, Weight};

use crate::common::memory;
use crate::common::sort::OrderOnce as _;
use crate::common::{access::accesskit_node, setters};
use crate::{common::column, strings};

/// How serious an issue is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Severity {
    /// The value cannot be used: the field is invalid.
    #[default]
    Error,
    /// The value can be used but deserves a look.
    Warning,
}

/// The browser validity state an issue matches, so a host can word messages alike in every field
/// (ui-components `FieldValidity`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Validity {
    /// A required field is empty.
    ValueMissing,
    /// A text is shorter than its minimum length.
    TooShort,
    /// A text is longer than its maximum length.
    TooLong,
    /// A text does not have its expected format.
    PatternMismatch,
    /// An email or URL field's text is not one.
    TypeMismatch,
    /// Text that cannot be read, or a draft left incomplete.
    BadInput,
    /// A value below its minimum.
    RangeUnderflow,
    /// A value above its maximum.
    RangeOverflow,
    /// A value off its steps.
    StepMismatch,
    /// Any other rule, the caller's included.
    CustomError,
}

/// One problem with a field's value: what a validator returns (RC-FIELD-3.2).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Issue {
    /// An error makes the field invalid; a warning only shows.
    pub severity: Severity,
    /// What the field shows under its control.
    pub message: String,
    /// The validity state it matches, when one does.
    pub validity: Option<Validity>,
}

impl Issue {
    /// An error.
    pub fn error(message: impl Into<String>) -> Self {
        Self {
            severity: Severity::Error,
            message: message.into(),
            validity: None,
        }
    }

    /// A warning.
    pub fn warning(message: impl Into<String>) -> Self {
        Self {
            severity: Severity::Warning,
            message: message.into(),
            validity: None,
        }
    }

    /// Names the validity state the issue matches.
    #[must_use]
    pub fn with_validity(mut self, validity: Validity) -> Self {
        self.validity = Some(validity);
        self
    }
}

/// Where a field stands (`data-validation` in ui-components).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ValidationStatus {
    /// Nothing to report.
    #[default]
    Valid,
    /// An error.
    Invalid,
    /// A check is running.
    Pending,
    /// A warning.
    Warning,
}

/// A field's validation: its status, the message it shows and every issue (RC-FIELD-3.1).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Validation {
    /// The status.
    pub status: ValidationStatus,
    /// The message under the control, unless valid.
    pub message: Option<String>,
    /// Every issue the field shows, errors first.
    pub issues: Vec<Issue>,
}

impl Validation {
    /// Decides a field's validation as ui-components does (UIC-FIELD-3.1): a required field
    /// left empty is invalid with `valueRequired`; then an error; then pending; then a warning.
    pub fn decide(required: bool, empty: bool, issues: Vec<Issue>, pending: bool) -> Self {
        let mut issues = issues;
        if required && empty {
            issues.insert(
                0,
                Issue::error(strings::VALUE_REQUIRED).with_validity(Validity::ValueMissing),
            );
        }
        issues.order_by_key(|issue| issue.severity == Severity::Warning);
        let first = |severity| issues.iter().find(|issue| issue.severity == severity);
        let (status, message) = if let Some(error) = first(Severity::Error) {
            (ValidationStatus::Invalid, Some(error.message.clone()))
        } else if pending {
            (
                ValidationStatus::Pending,
                Some(strings::VALIDATING.to_owned()),
            )
        } else if let Some(warning) = first(Severity::Warning) {
            (ValidationStatus::Warning, Some(warning.message.clone()))
        } else {
            (ValidationStatus::Valid, None)
        };
        Self {
            status,
            message,
            issues,
        }
    }

    /// Whether the field is invalid.
    pub fn is_invalid(&self) -> bool {
        self.status == ValidationStatus::Invalid
    }

    /// Nothing shown: valid, with no message or issues.
    pub fn hidden() -> Self {
        Self::default()
    }
}

/// When a field shows its validation (`validationMode` in ui-components, RC-FIELD-3.3).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ValidationMode {
    /// From the start, the default of a field outside a form.
    #[default]
    Immediate,
    /// Once its value changes through the field, or focus leaves it.
    Change,
    /// Once focus leaves it.
    Blur,
    /// Once the [`crate::Form`] around it has been submitted: the default inside a form.
    Submit,
}

/// Where the label sits (`labelLayout` in ui-components, RC-FIELD-1.2).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum LabelLayout {
    /// The label on its own line above the control: the default.
    #[default]
    LabelControl,
    /// The control, then the label on the same row.
    ControlLabel,
    /// The label and a colon before the control on one row; description and message start under
    /// the control.
    LabelColonControl,
    /// No label drawn: it only names the control.
    ControlOnly,
}

/// How much room a field keeps for what its states add (`density`, RC-FIELD-1.5).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Density {
    /// Keeps a line under the control for the message, so a message never moves the field.
    #[default]
    Default,
    /// Takes a line for the message only while one shows: dense rows.
    Compact,
}

/// What a control tells its field once it has drawn: its validation and an optional note after
/// the description, such as a character count.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FieldReport {
    /// The validation the message line shows.
    pub validation: Validation,
    /// Text after the description (a text field's `12/100`).
    pub note: Option<String>,
    /// The control's accessibility node, which the field names and describes.
    pub control_id: Option<Id>,
    /// Whether the control is read-only, for assistive technology.
    pub read_only: bool,
    /// The validation the value has while the validation mode still hides it, which a form
    /// blocks a submit on; `None` when it is `validation`.
    pub actual: Option<Validation>,
    /// What a form focuses when the field blocks its submit; `control_id` when `None`.
    pub focus_id: Option<Id>,
}

impl FieldReport {
    /// The report of the control `control_id`, without a note and with nothing else to focus.
    pub(crate) fn of(
        control_id: Id,
        validation: Validation,
        read_only: bool,
        actual: Option<Validation>,
    ) -> Self {
        Self {
            validation,
            control_id: Some(control_id),
            read_only,
            actual,
            ..Self::default()
        }
    }
}

/// What a field hands the control it holds.
#[derive(Clone, Debug)]
pub struct FieldContext {
    /// The field's id; every part's id derives from it.
    pub id: Id,
    /// The id the control should give its focusable element (`<id>-control`).
    pub control_id: Id,
    /// The label text, which names the control.
    pub label: String,
    /// The control size.
    pub size: Size,
    /// Whether the field is required.
    pub required: bool,
    /// The reader pressed the field's label, which works the control as pressing it would
    /// (RC-FIELD-1.10): a control that flips on a press flips. The field moves focus itself.
    pub label_pressed: bool,
}

/// The help a field control keeps for its [`Field`]: the text and whether a help button shows
/// it (`help`, `showHelpButton`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FieldHelp {
    /// The help text.
    pub text: Option<String>,
    /// Whether a help button after the control shows it; off by default.
    pub button: bool,
}

/// A field's control without its type: it runs once and reports to the field (`None` only if
/// called again).
type Control<'c> = &'c mut dyn FnMut(&mut Ui, &FieldContext) -> Option<FieldReport>;

/// Runs the control once.
fn run(control: Control<'_>, ui: &mut Ui, context: &FieldContext) -> FieldReport {
    control(ui, context).unwrap_or_else(|| unreachable!("the field calls its control once"))
}

/// What [`Field::show`] returns.
pub struct FieldResponse<R> {
    /// What the control closure returned.
    pub inner: R,
    /// The field's validation, as its message line shows it.
    pub validation: Validation,
    /// The whole field.
    pub rect: Rect,
}

/// A label, a control, a description and a message line, laid out as ui-components' `Field`
/// lays them out (RC-FIELD-1). Controls such as [`crate::TextField`] build on it; a host can put
/// its own control in it too.
#[must_use = "show it with `field.show(ui, |ui, field| …)`"]
pub struct Field {
    label: String,
    layout: LabelLayout,
    description: Option<String>,
    help: Option<String>,
    help_button: bool,
    required: bool,
    size: Size,
    density: Density,
    width: Option<f32>,
    enabled: bool,
}

impl Field {
    /// A field named `label`.
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            layout: LabelLayout::default(),
            description: None,
            help: None,
            help_button: false,
            required: false,
            size: Size::Md,
            density: Density::Default,
            width: None,
            enabled: true,
        }
    }

    /// Where the label sits.
    pub fn label_layout(mut self, layout: LabelLayout) -> Self {
        self.layout = layout;
        self
    }

    /// Help text under the control, which describes it.
    pub fn description(mut self, description: impl Into<String>) -> Self {
        let description = description.into();
        self.description = (!description.is_empty()).then_some(description);
        self
    }

    /// Help for the control: inline below it, after the description, which also describes the
    /// control; or, with [`Self::help_button`], in a tooltip from a help button after the control
    /// (`help`, RC-FIELD-1.7).
    pub fn help(mut self, help: impl Into<String>) -> Self {
        let help = help.into();
        self.help = (!help.is_empty()).then_some(help);
        self
    }

    /// Draws the help as a help button after the control, named `Help for <label>`, whose tooltip
    /// shows it (`showHelpButton`); off by default, so the help shows inline (RC-FIELD-1.7).
    pub fn help_button(mut self, show: bool) -> Self {
        self.help_button = show;
        self
    }

    /// Sets the help and whether a help button shows it, as a control keeps them.
    pub(crate) fn with_help(mut self, help: &FieldHelp) -> Self {
        if let Some(text) = &help.text {
            self = self.help(text.clone());
        }
        self.help_button(help.button)
    }

    setters! {
        /// Marks the field required: an asterisk after the label (RC-FIELD-1.3).
        required(required: bool) = required;
        /// The control size, which also sets the field's type.
        size(size: Size) = size;
    }

    /// `false` draws the whole field, its label and messages too, in a disabled `Ui` and keeps it
    /// from blocking its form (RC-FORM-1.2).
    pub(crate) fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// How much room the field keeps for its message.
    pub fn density(mut self, density: Density) -> Self {
        self.density = density;
        self
    }

    /// The field's width; 280 pixels by default (`.ui-field { width: 280px }`), never wider than
    /// the space it is given.
    pub fn width(mut self, width: f32) -> Self {
        self.width = crate::layout::bound(width);
        self
    }

    /// Draws the field, calling `control` with a ui as wide as the control's slot. The control
    /// returns what it reports to the field and anything of its own.
    pub fn show<R>(
        self,
        ui: &mut Ui,
        id_salt: impl Hash + std::fmt::Debug,
        control: impl FnOnce(&mut Ui, &FieldContext) -> (R, FieldReport),
    ) -> FieldResponse<R> {
        // Only this shell depends on the control's type: the layout below is compiled once.
        let id = ui.make_persistent_id(id_salt);
        let mut control = Some(control);
        let mut inner = None;
        let (validation, rect) = self.show_dyn(ui, id, &mut |ui, context| {
            let control = control.take()?;
            let (out, report) = control(ui, context);
            inner = Some(out);
            Some(report)
        });
        FieldResponse {
            inner: inner.unwrap_or_else(|| unreachable!("the field calls its control once")),
            validation,
            rect,
        }
    }

    /// [`Field::show`] without the control's type.
    fn show_dyn(
        self,
        ui: &mut Ui,
        id: Id,
        control: &mut dyn FnMut(&mut Ui, &FieldContext) -> Option<FieldReport>,
    ) -> (Validation, Rect) {
        crate::common::upright(ui, |ui| self.show_dyn_upright(ui, id, control))
    }

    /// [`Self::show_dyn`] in a layout that runs down from the top left.
    fn show_dyn_upright(
        self,
        ui: &mut Ui,
        id: Id,
        control: &mut dyn FnMut(&mut Ui, &FieldContext) -> Option<FieldReport>,
    ) -> (Validation, Rect) {
        let theme = Theme::of(ui);
        let context = FieldContext {
            id,
            control_id: id.with("control"),
            label: self.label.clone(),
            size: self.size,
            required: self.required,
            label_pressed: ui
                .data_mut(|data| data.remove_temp::<bool>(id.with("label-pressed")))
                .unwrap_or(false),
        };
        // `.ui-field { width: 280px; max-width: 100% }`.
        let width = self.width.unwrap_or(280.0).min(ui.available_width());
        let enabled = self.enabled && ui.is_enabled();
        let inner = column(ui, width, |ui| {
            if !self.enabled {
                // The label, the messages and the control fade themselves: only once.
                let opacity = ui.opacity();
                ui.disable();
                ui.set_opacity(opacity);
            }
            ui.set_width(width);
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
            match self.layout {
                LabelLayout::LabelControl => {
                    self.paint_label(ui, &theme, id, 0.0);
                    // `.ui-field__label { margin-bottom: 4px }`; shadcn's 8.
                    ui.add_space(match theme.flavor {
                        Flavor::Reference => 4.0,
                        Flavor::Shadcn => 8.0,
                    });
                    self.control_column(ui, &theme, &context, control)
                }
                LabelLayout::ControlOnly => self.control_column(ui, &theme, &context, control),
                LabelLayout::LabelColonControl | LabelLayout::ControlLabel => {
                    self.row(ui, &theme, &context, control)
                }
            }
        });
        let rect = inner.response.rect;
        let report = inner.inner;
        let target = report.focus_id.or(report.control_id);
        if let Some(target) = target {
            let focusable = |target| {
                ui.ctx()
                    .read_response(target)
                    .is_some_and(|control| control.sense.is_focusable())
            };
            if context.label_pressed && enabled && focusable(target) {
                ui.memory_mut(|memory| memory.request_focus(target));
            }
            crate::form::reveal_field(ui, target, rect);
        }
        crate::form::register(
            ui,
            crate::form::FormEntry {
                label: self.label.clone(),
                control_id: target,
                shown: report.validation.clone(),
                actual: report
                    .actual
                    .clone()
                    .unwrap_or_else(|| report.validation.clone()),
                blocks: enabled && !report.read_only,
            },
        );
        (report.validation, rect)
    }

    /// Label and control on one row (`column-gap: 6px`), the label taking at most half the field.
    fn row(
        &self,
        ui: &mut Ui,
        theme: &Theme,
        context: &FieldContext,
        control: Control<'_>,
    ) -> FieldReport {
        let width = ui.available_width();
        let label_width = self.label_width(ui, theme).min(width / 2.0);
        let control_width = (width - label_width - 6.0).max(0.0);
        let height = self.size.control_height(theme.tokens);
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 0.0);
            let paint_label = |ui: &mut Ui| {
                ui.allocate_ui_with_layout(
                    vec2(label_width, height),
                    Layout::left_to_right(Align::Center),
                    |ui| {
                        ui.set_min_size(vec2(label_width, height));
                        self.paint_label(ui, theme, context.id, height);
                    },
                );
            };
            if self.layout == LabelLayout::LabelColonControl {
                paint_label(ui);
            }
            let out = ui
                .allocate_ui_with_layout(
                    vec2(control_width, 0.0),
                    Layout::top_down(Align::Min),
                    |ui| {
                        ui.set_width(control_width);
                        self.control_column(ui, theme, context, control)
                    },
                )
                .inner;
            if self.layout == LabelLayout::ControlLabel {
                paint_label(ui);
            }
            out
        })
        .inner
    }

    fn label_text(&self, theme: &Theme) -> RichText {
        let font = theme.control_font(self.size, Weight::Medium);
        let mut text = self.label.clone();
        if self.layout == LabelLayout::LabelColonControl {
            text.push_str(strings::LABEL_COLON);
        }
        // Its line is `line-height: 1.5` tall, as the document's (RC-THEME-3.2).
        let line = theme.line_height(font.size);
        RichText::new(text)
            .font(font)
            .color(theme.text())
            .line_height(Some(line))
    }

    fn label_width(&self, ui: &Ui, theme: &Theme) -> f32 {
        let star = if self.required { 10.0 } else { 0.0 };
        let font = theme.control_font(self.size, Weight::Medium);
        crate::common::galley(ui, self.label_text(theme), font)
            .size()
            .x
            + star
    }

    /// The label, with the required asterisk in the danger color (`margin-inline-start: 2px`), in
    /// the middle of a `row` as tall as the control beside it, or as its text for a `row` of 0.
    fn paint_label(&self, ui: &mut Ui, theme: &Theme, id: Id, row: f32) {
        // Above its control the label's line is as tall as its text: egui's interact height (a
        // control's) would push it down and away from the control (`.ui-field__label` has no
        // min-height).
        let interact = std::mem::replace(&mut ui.spacing_mut().interact_size.y, row);
        ui.horizontal(|ui| {
            ui.spacing_mut().interact_size.y = interact;
            ui.spacing_mut().item_spacing = vec2(2.0, 0.0);
            let text = if ui.is_enabled() {
                self.label_text(theme)
            } else {
                self.label_text(theme).color(theme.disabled(theme.text()))
            };
            // Pressable, but no Tab stop (RC-FIELD-1.10).
            let label = egui::Label::new(text).selectable(false).sense(Sense::CLICK);
            let mut pressed = ui.add(label).clicked();
            if self.required {
                let star = ui.add(
                    egui::Label::new(
                        RichText::new("*")
                            .font(theme.control_font(self.size, Weight::Regular))
                            .color(theme.tokens.danger.color()),
                    )
                    .selectable(false)
                    .sense(Sense::CLICK),
                );
                pressed |= star.clicked();
            }
            if pressed {
                // The control may be drawn already: it hears of the press at the next pass.
                memory::store(ui.ctx(), id.with("label-pressed"), true);
                ui.ctx().request_repaint();
            }
        });
        ui.spacing_mut().interact_size.y = interact;
    }

    /// The control, its description and its message line, then the control's names.
    fn control_column(
        &self,
        ui: &mut Ui,
        theme: &Theme,
        context: &FieldContext,
        control: Control<'_>,
    ) -> FieldReport {
        let help_button = self.help.as_ref().filter(|_| self.help_button);
        let report = match help_button {
            Some(help) => self.control_with_help(ui, theme, context, help, control),
            None => run(control, ui, context),
        };
        let small = matches!(self.size, Size::Xs | Size::Sm);
        // `.ui-field__description, .ui-field__message { font-size: var(--ref-font-size-sm) }`,
        // xs for small fields; shadcn keeps md type for medium and large fields.
        let note_size = match (small, theme.flavor) {
            (true, _) => theme.tokens.font_size_xs,
            (false, Flavor::Reference) => theme.tokens.font_size_sm,
            (false, Flavor::Shadcn) => theme.tokens.font_size_md,
        };
        let gap = if !small && theme.flavor == Flavor::Shadcn {
            8.0
        } else {
            4.0
        };
        let font = theme.font(note_size, Weight::Regular);
        let line = theme.line_height(note_size);
        let description = match (&self.description, &report.note) {
            (Some(text), Some(note)) => Some(format!("{text} {note}")),
            (Some(text), None) => Some(text.clone()),
            (None, Some(note)) => Some(note.clone()),
            (None, None) => None,
        };
        let enabled = ui.is_enabled();
        let fade = |color| theme.faded(color, enabled);
        // Help without a button shows inline on its own line before the description, as
        // ui-components draws it, and describes the control too.
        let inline_help = self.help.as_ref().filter(|_| !self.help_button);
        for text in [inline_help, description.as_ref()].into_iter().flatten() {
            ui.add_space(gap);
            ui.add(
                egui::Label::new(
                    RichText::new(text)
                        .font(font.clone())
                        .color(fade(theme.muted()))
                        .line_height(Some(line)),
                )
                .wrap(),
            );
        }
        let description = match (inline_help, description) {
            (Some(help), Some(text)) => Some(format!("{help} {text}")),
            (Some(help), None) => Some(help.clone()),
            (None, description) => description,
        };
        let validation = &report.validation;
        let message_color = match validation.status {
            ValidationStatus::Invalid => theme.tokens.danger.color(),
            ValidationStatus::Warning => theme.tokens.warning.color(),
            ValidationStatus::Pending | ValidationStatus::Valid => theme.muted(),
        };
        match (&validation.message, self.density) {
            (Some(message), _) => {
                ui.add_space(gap);
                let mut text = RichText::new(message)
                    .font(font)
                    .color(fade(message_color))
                    .line_height(Some(line));
                if validation.status == ValidationStatus::Pending {
                    text = text.italics();
                }
                ui.add(egui::Label::new(text).wrap());
            }
            // The message keeps a line while empty (`min-height: 1lh`), so a message coming
            // never moves the field or its neighbours.
            (None, Density::Default) => {
                ui.add_space(gap + line);
            }
            (None, Density::Compact) => {}
        }
        if let Some(control_id) = report.control_id {
            self.describe(ui, control_id, description.as_deref(), &report);
        }
        report
    }

    /// The control and, after it (`column-gap: 6px`), the help button one size below the field's,
    /// centred on the control's first line; the button's tooltip shows the help, which also
    /// describes it.
    fn control_with_help(
        &self,
        ui: &mut Ui,
        theme: &Theme,
        context: &FieldContext,
        help: &str,
        control: Control<'_>,
    ) -> FieldReport {
        let button_size = crate::field_value::smaller(self.size);
        let button = button_size.control_height(theme.tokens);
        let height = self.size.control_height(theme.tokens);
        let width = ui.available_width();
        let control_width = (width - button - 6.0).max(0.0);
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 0.0);
            let out = ui
                .allocate_ui_with_layout(
                    vec2(control_width, 0.0),
                    Layout::top_down(Align::Min),
                    |ui| {
                        ui.set_width(control_width);
                        run(control, ui, context)
                    },
                )
                .inner;
            ui.allocate_ui_with_layout(vec2(button, height), Layout::top_down(Align::Min), |ui| {
                ui.add_space(((height - button) / 2.0).max(0.0));
                let response = ui.add(
                    crate::Button::icon(
                        crate::Glyph::QuestionMarkCircle,
                        strings::field_help(&self.label),
                    )
                    .size(button_size)
                    .tooltip(help),
                );
                let help = help.to_owned();
                accesskit_node(ui.ctx(), response.id, &mut |node| {
                    node.set_description(help.as_str());
                });
            });
            out
        })
        .inner
    }

    /// Names the control by the label and describes it by the description and message
    /// (RC-FIELD-1.1, RC-FIELD-3.4).
    fn describe(&self, ui: &Ui, control_id: Id, description: Option<&str>, report: &FieldReport) {
        let validation = &report.validation;
        let described: Vec<&str> = description
            .into_iter()
            .chain(validation.message.as_deref())
            .collect();
        let required = self.required;
        let label = self.label.clone();
        let invalid = validation.is_invalid();
        let read_only = report.read_only;
        let enabled = ui.is_enabled();
        accesskit_node(ui.ctx(), control_id, &mut |node| {
            // A group of controls has no other place that says so.
            if !enabled {
                node.set_disabled();
            }
            node.set_label(label.as_str());
            // What the control says of itself (a switch's unset caption) comes first.
            let own = node.description().map(str::to_owned);
            let all: Vec<&str> = own
                .as_deref()
                .into_iter()
                .chain(described.iter().copied())
                .collect();
            if all.is_empty() {
                node.clear_description();
            } else {
                node.set_description(all.join(" "));
            }
            if required {
                node.set_required();
            }
            if invalid {
                node.set_invalid(accesskit::Invalid::True);
            }
            if read_only {
                node.set_read_only();
            }
        });
    }
}

/// What a control's frame shows (RC-FIELD-2).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FrameState {
    /// Focus is in the control.
    pub focused: bool,
    /// The value differs from the committed one.
    pub dirty: bool,
    /// The field's validation status.
    pub status: ValidationStatus,
    /// The field cannot be edited but its text can be read and copied.
    pub read_only: bool,
    /// The field is disabled.
    pub disabled: bool,
}

/// The frame of a text input, a number input or a group framing one: the field fill and border,
/// colored by dirty, invalid and warning, dashed while read-only, the inactive fill while
/// read-only or disabled, and the focus ring while focused (`labs/reference/text-field.css`,
/// `labs/shadcn/text-field.css`).
pub fn paint_control_frame(painter: &Painter, rect: Rect, theme: &Theme, state: FrameState) {
    painter.extend(control_frame_shapes(rect, theme, state));
}

/// The shapes [`paint_control_frame`] paints, for a control that reserves a slot behind its
/// content (`Painter::add(Shape::Noop)`) and fills it once it knows its state.
pub fn control_frame_shapes(rect: Rect, theme: &Theme, state: FrameState) -> Vec<Shape> {
    frame_shapes(rect, rusty_theme::radius(theme.tokens.radius), theme, state)
}

/// [`control_frame_shapes`] with another corner, such as a search box's full round.
pub(crate) fn frame_shapes(
    rect: Rect,
    corner: CornerRadius,
    theme: &Theme,
    state: FrameState,
) -> Vec<Shape> {
    let (mut shapes, body) = frame_parts(rect, corner, theme, state);
    shapes.extend(body);
    shapes
}

/// [`frame_shapes`] apart: the rings outside the frame, and the frame.
pub(crate) fn frame_parts(
    rect: Rect,
    corner: CornerRadius,
    theme: &Theme,
    state: FrameState,
) -> (Vec<Shape>, Vec<Shape>) {
    let tokens = theme.tokens;
    let inactive = state.read_only || state.disabled;
    let fill = if inactive {
        tokens.field_fill_inactive.color()
    } else {
        tokens.field_fill.color()
    };
    let danger = tokens.danger.color();
    let invalid = state.status == ValidationStatus::Invalid;
    let border = match state.status {
        ValidationStatus::Invalid if theme.flavor == Flavor::Shadcn && theme.dark => {
            // `border-color: color-mix(in oklab, var(--destructive) 50%, transparent)`.
            danger.gamma_multiply(0.5)
        }
        ValidationStatus::Invalid => danger,
        ValidationStatus::Warning => tokens.warning.color(),
        _ if state.dirty => tokens.dirty.color(),
        _ if state.focused => theme.focus(),
        ValidationStatus::Valid | ValidationStatus::Pending => tokens.field_border.color(),
    };
    let fade = |color| theme.faded(color, !state.disabled);
    let mut rings = Vec::new();
    let ring = |shapes: &mut Vec<Shape>, out: f32, width: f32, color: Color32| {
        shapes.push(Shape::rect_stroke(
            rect.expand(out),
            grow(corner, out),
            Stroke::new(width, color),
            StrokeKind::Inside,
        ));
    };
    if theme.flavor == Flavor::Shadcn && invalid && !state.focused && !state.disabled {
        // `box-shadow: 0 0 0 3px color-mix(in oklab, var(--destructive) 20%, transparent)`, 40%
        // in the dark. With the focus its ring takes this one's place, or the field would look the
        // same with and without the keyboard (RC-FIELD-2.1).
        let amount = if theme.dark { 0.4 } else { 0.2 };
        ring(&mut rings, 3.0, 3.0, danger.gamma_multiply(amount));
    } else if state.focused && !state.disabled {
        match theme.flavor {
            // `outline: var(--ref-focus-ring-thin)`: 1px solid focus, outside the border.
            Flavor::Reference => ring(&mut rings, 1.0, 1.0, theme.focus()),
            // `box-shadow: var(--ref-focus-halo)`, as `paint_focus_halo` draws it.
            Flavor::Shadcn => {
                ring(&mut rings, 3.0, 2.0, theme.focus().gamma_multiply(0.45));
                ring(&mut rings, 1.0, 1.0, theme.focus());
            }
        }
    }
    let mut body = vec![Shape::rect_filled(rect, corner, fade(fill))];
    let stroke = Stroke::new(1.0, fade(border));
    if state.read_only {
        dashed_frame(&mut body, rect, corner, stroke);
    } else {
        body.push(Shape::rect_stroke(rect, corner, stroke, StrokeKind::Inside));
    }
    (rings, body)
}

fn grow(corner: CornerRadius, amount: f32) -> CornerRadius {
    let add = amount.round() as u8;
    CornerRadius {
        nw: corner.nw.saturating_add(add),
        ne: corner.ne.saturating_add(add),
        sw: corner.sw.saturating_add(add),
        se: corner.se.saturating_add(add),
    }
}

/// `border-style: dashed`: 3 pixel dashes 3 pixels apart, half a pixel in from the edge
/// and along its corners.
pub(crate) fn dashed_frame(
    shapes: &mut Vec<Shape>,
    rect: Rect,
    corner: CornerRadius,
    stroke: Stroke,
) {
    let middle = rect.shrink(stroke.width / 2.0);
    shapes.extend(crate::common::dashed_rect(middle, corner, stroke, 3.0, 3.0));
}

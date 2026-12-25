//! A field for authored expression or decimal text (ui-components `ExpressionField`,
//! `specs/EXPRESSION-FIELD.md`): a single-line code editor in field chrome, kept as the string the
//! reader typed, with the host's unit, actions and evaluation after it. The field never parses,
//! rounds or evaluates the source.

use std::fmt;

use egui::{Id, Key, Modifiers, Response, RichText, Ui, WidgetInfo, vec2};
use rusty_theme::{Theme, Weight};

use crate::common::memory;
use crate::common::{
    access::{accesskit_node, widget_info},
    setters,
};
use crate::{
    CodeDiagnostic, CodeEditor, CodeTokenizer, Completion, FieldContext, FieldReport, Issue,
    Validation,
    code_editor::{CodeCompletionSource, Completions},
    field_value::{Baseline, FieldOptions, Settled, Step, TextCheck, field_option_setters},
    strings,
};

/// The host's evaluation of an expression (`ExpressionFieldResult`). Each one but `Unavailable`
/// names the `source` it was evaluated from, so a result for older source shows as stale.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ExpressionResult {
    /// The host is still evaluating `source`.
    Pending {
        /// The source being evaluated.
        source: String,
    },
    /// The host's value of `source`, as text it chose.
    Ready {
        /// The source evaluated.
        source: String,
        /// The value, shown as given.
        value: String,
    },
    /// `source` does not evaluate, for the reason `message` gives.
    Invalid {
        /// The source evaluated.
        source: String,
        /// Why it does not evaluate.
        message: String,
    },
    /// No result can be given; `message` says why, or "No result".
    Unavailable {
        /// Why there is no result.
        message: Option<String>,
    },
}

impl ExpressionResult {
    /// The state's name (`data-status`): `ready`, `pending`, `invalid` or `unavailable`.
    pub fn status(&self) -> &'static str {
        match self {
            Self::Pending { .. } => "pending",
            Self::Ready { .. } => "ready",
            Self::Invalid { .. } => "invalid",
            Self::Unavailable { .. } => "unavailable",
        }
    }

    /// Whether it was evaluated from source other than `value` (RC-EXPRESSION-FIELD-2.2).
    pub fn is_stale(&self, value: &str) -> bool {
        match self {
            Self::Pending { source }
            | Self::Ready { source, .. }
            | Self::Invalid { source, .. } => source != value,
            Self::Unavailable { .. } => false,
        }
    }

    /// The text it shows.
    fn text(&self) -> &str {
        match self {
            Self::Ready { value, .. } => value,
            Self::Pending { .. } => strings::EXPRESSION_PENDING,
            Self::Invalid { message, .. } => message,
            Self::Unavailable { message } => message
                .as_deref()
                .unwrap_or(strings::EXPRESSION_UNAVAILABLE),
        }
    }
}

/// What the field keeps between frames.
#[derive(Clone, Debug, Default)]
struct Memory {
    /// The committed source while the caller does not control it, and the focus of the edit.
    baseline: Baseline<String>,
    /// The width the unit and actions took last frame.
    trailing: f32,
}

/// The host's controls after the source.
type Actions<'a> = Box<dyn FnOnce(&mut Ui) + 'a>;

/// A field for authored expression or decimal text, as ui-components' `ExpressionField`: kept as
/// the string the reader typed, so `1e-100` or a literal with more digits than a float holds
/// survives as written. The host tokenizes, completes, marks problems and evaluates; Enter or
/// leaving the field commits, Escape restores the committed source.
#[must_use = "show it with `.show(ui)`"]
pub struct ExpressionField<'a> {
    options: FieldOptions,
    value: &'a mut String,
    committed: Option<&'a str>,
    result: Option<&'a ExpressionResult>,
    tokenize: Option<CodeTokenizer<'a>>,
    completions: Completions<'a>,
    diagnostics: &'a [CodeDiagnostic],
    unit: Option<String>,
    actions: Option<Actions<'a>>,
    placeholder: Option<String>,
    validate: Option<TextCheck<'a>>,
}

impl fmt::Debug for ExpressionField<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ExpressionField")
            .field("label", &self.options.label)
            .field("value", &self.value)
            .field("result", &self.result)
            .finish_non_exhaustive()
    }
}

/// What [`ExpressionField::show`] reports.
#[derive(Debug)]
pub struct ExpressionFieldResponse {
    /// The source editor.
    pub response: Response,
    /// The source changed this frame: typed or restored (`onChange`).
    pub changed: bool,
    /// The source the field committed this frame, on Enter or as focus left it, when it differed
    /// from the committed source (`onCommit`).
    pub committed: Option<String>,
    /// Escape or the restore button put the committed source back this frame.
    pub reverted: bool,
    /// The source differs from the committed source.
    pub dirty: bool,
    /// The validation the field shows.
    pub validation: Validation,
}

impl<'a> ExpressionField<'a> {
    /// A field named `label` editing `value` in place.
    pub fn new(label: impl Into<String>, value: &'a mut String) -> Self {
        Self {
            options: FieldOptions::new(label.into()),
            value,
            committed: None,
            result: None,
            tokenize: None,
            completions: Completions::None,
            diagnostics: &[],
            unit: None,
            actions: None,
            placeholder: None,
            validate: None,
        }
    }

    field_option_setters!();

    setters! {
        /// The committed source, which the caller controls: the field is dirty while the source
        /// differs from it. Without it the field keeps the source it last committed.
        committed(committed: &'a str) = Some(committed);
        /// The host's evaluation, shown after the source (RC-EXPRESSION-FIELD-2).
        result(result: &'a ExpressionResult) = Some(result);
        /// The expression language: splits the source into tokens for highlighting.
        tokenize(tokenize: CodeTokenizer<'a>) = Some(tokenize);
    }

    /// Names, constants or references to complete at the caret.
    pub fn completions(mut self, completions: &'a [Completion]) -> Self {
        self.completions = Completions::Vocabulary(completions);
        self
    }

    /// A source that completes at the caret.
    pub fn completion_source(mut self, source: CodeCompletionSource<'a>) -> Self {
        self.completions = Completions::Source(source);
        self
    }

    setters! {
        /// Problems the host found in the source, marked where they are; they never change the
        /// field's validity.
        diagnostics(diagnostics: &'a [CodeDiagnostic]) = diagnostics;
        /// The unit the result is in, shown after the source.
        unit(unit: impl Into<String>) = Some(unit.into());
        /// Host controls after the source, such as a button that inserts a reference.
        actions(actions: impl FnOnce(&mut Ui) + 'a) = Some(Box::new(actions));
        /// Muted text while the source is empty.
        placeholder(placeholder: impl Into<String>) = Some(placeholder.into());
        /// The caller's check of the source.
        validate(validate: impl Fn(&str) -> Vec<Issue> + 'a) = Some(Box::new(validate));
    }

    /// Draws the field.
    pub fn show(self, ui: &mut Ui) -> ExpressionFieldResponse {
        let (field, salt) = self.options.field();
        let salt = egui::IdSalt::new(("expression-field", salt));
        let enabled = self.options.enabled && ui.is_enabled();
        ui.add_enabled_ui(enabled, |ui| {
            field
                .show(ui, salt, |ui, context| self.control(ui, context, enabled))
                .inner
        })
        .inner
    }

    fn control(
        self,
        ui: &mut Ui,
        context: &FieldContext,
        enabled: bool,
    ) -> (ExpressionFieldResponse, FieldReport) {
        let Self {
            options,
            value,
            committed: controlled,
            result,
            tokenize,
            completions,
            diagnostics,
            unit,
            actions,
            placeholder,
            validate,
        } = self;
        let theme = Theme::of(ui);
        let memory_id = context.id.with("state");
        let locked = options.read_only || !enabled;
        let mut memory: Memory = crate::form::kept(ui, memory_id).unwrap_or_default();
        let had_focus = ui.memory(|m| m.has_focus(context.control_id));
        let committed = memory
            .baseline
            .begin(value, controlled.map(str::to_owned), had_focus);

        // The source row: the editor takes the room the unit and actions left last frame.
        let width = options.width.unwrap_or_else(|| ui.available_width());
        // `.ui-expression-field .ui-field__control`: `gap: 4px 6px`.
        let gap = 6.0;
        let editor_width = (width - memory.trailing).max(80.0);
        let (shown, trailing) = ui
            .horizontal(|ui| {
                ui.spacing_mut().item_spacing = vec2(gap, 4.0);
                let mut editor = CodeEditor::new(&mut *value)
                    .ids(context.id.with("editor"), context.control_id)
                    .label(options.label.clone())
                    .size(options.size)
                    .multiline(false)
                    .of_control_height()
                    .line_numbers(false)
                    .submits(true)
                    .read_only(options.read_only)
                    .enabled(enabled)
                    .diagnostics(diagnostics)
                    .list_diagnostics(false)
                    .completes_from(completions)
                    .width(editor_width);
                if let Some(tokenize) = tokenize {
                    editor = editor.tokenize(tokenize);
                }
                if let Some(placeholder) = &placeholder {
                    editor = editor.placeholder(placeholder.clone());
                }
                let shown = editor.show(ui);
                let start = ui.cursor().min.x;
                if let Some(unit) = &unit {
                    // `.ui-expression-field__unit`: muted.
                    let font = theme.control_font(options.size, Weight::Regular);
                    ui.label(RichText::new(unit).font(font).color(theme.muted()));
                }
                if let Some(actions) = actions {
                    // `.ui-expression-field__actions`: `gap: 4px`.
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        actions(ui);
                    });
                }
                let trailing = ui.min_rect().right() - start;
                (shown, if trailing > 0.0 { trailing + gap } else { 0.0 })
            })
            .inner;
        if (trailing - memory.trailing).abs() > 0.5 {
            let first = memory.trailing <= 0.0;
            memory.trailing = trailing;
            crate::common::lay_out_again(ui.ctx(), first, "an expression field's trailing part");
        }
        let mut response = shown.response;
        let mut changed = shown.changed;
        let mut reverted = false;

        // RC-EXPRESSION-FIELD-1.3: Enter (no completion list open) commits and submits the form;
        // Escape on a changed source restores the committed one and goes no further.
        let now = !locked && shown.submitted.is_some();
        if now {
            crate::form::request_submit(ui);
        }
        let escape = ui.input(|input| input.key_pressed(Key::Escape));
        if escape && had_focus && !locked && *value != committed {
            value.clone_from(&committed);
            changed = true;
            reverted = true;
            ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Escape));
            ui.memory_mut(|m| m.request_focus(context.control_id));
        }

        // Leaving the field commits.
        crate::common::leave_on_press(&response, ui.min_rect());
        let focus_within = response.has_focus() || ui.memory(|m| m.has_focus(context.control_id));
        let Settled {
            committed, dirty, ..
        } = memory.baseline.settle(
            value,
            Step {
                differs: *value != committed,
                now,
                edited: shown.changed,
                focus_within,
                locked,
                given: controlled.is_some(),
            },
        );

        if let Some(result) = result {
            // `.ui-expression-field .ui-field__control { gap: 4px 6px }`.
            ui.add_space(4.0);
            // The result describes the editor.
            let shown = show_result(ui, &theme, context.id, result, value);
            accesskit_node(ui.ctx(), context.control_id, &mut |node| {
                node.push_described_by(shown.id.accesskit_id());
            });
        }

        // RC-EXPRESSION-FIELD-1.4: diagnostics mark the source only; validity is the field's own.
        let issues = validate
            .as_ref()
            .map(|check| check(value))
            .unwrap_or_default();
        let shown_now = crate::field_value::validation_shown(
            ui,
            context.id,
            options.validation_mode,
            changed,
            focus_within,
        );
        let (validation, actual) = crate::form::split(
            shown_now,
            Validation::decide(options.required, value.trim().is_empty(), issues, false),
        );
        memory::store(ui.ctx(), memory_id, memory);
        if changed {
            response.mark_changed();
            ui.ctx().request_repaint();
        }
        let report = FieldReport::of(
            context.control_id,
            validation.clone(),
            options.read_only,
            actual,
        );
        (
            ExpressionFieldResponse {
                response,
                changed,
                committed,
                reverted,
                dirty,
                validation,
            },
            report,
        )
    }
}

/// The host's result under the source (RC-EXPRESSION-FIELD-2.1, 2.2): small monospace text,
/// muted while pending, unavailable or stale (struck through when stale), in the danger tone when
/// invalid. It reads as "Result" and its text, with "(Out of date)" when stale.
fn show_result(
    ui: &mut Ui,
    theme: &Theme,
    id: Id,
    result: &ExpressionResult,
    value: &str,
) -> Response {
    let stale = result.is_stale(value);
    let color = match result {
        ExpressionResult::Invalid { .. } => theme.tokens.danger.color(),
        ExpressionResult::Pending { .. } | ExpressionResult::Unavailable { .. } => theme.muted(),
        ExpressionResult::Ready { .. } if stale => theme.muted(),
        ExpressionResult::Ready { .. } => theme.text(),
    };
    let text = result.text();
    // `.ui-expression-field__result`: monospace, `--ref-font-size-sm`, wrapping anywhere.
    let mut rich = RichText::new(text)
        .font(theme.mono(theme.tokens.font_size_sm))
        .color(color);
    if stale {
        rich = rich.strikethrough();
    }
    let response = ui
        .push_id(id.with("result"), |ui| {
            ui.add(egui::Label::new(rich).wrap())
        })
        .inner;
    let mut name = format!("{} {text}", strings::EXPRESSION_RESULT);
    if stale {
        name = format!("{name} ({})", strings::EXPRESSION_STALE);
    }
    widget_info(&response, &|| {
        WidgetInfo::labeled(egui::Role::Label, true, &name)
    });
    response
}

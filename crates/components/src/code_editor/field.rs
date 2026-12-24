//! The code editor as a field (ui-components `CodeField`, RC-CODE-EDITOR-8 to 11): a label, the
//! editor and a message line; JSON checked as it is typed and formatted by a toolbar button; the
//! text committed when focus leaves the field, with a restore button for a dirty value.

use std::{cell::Cell, fmt, sync::Arc};

use egui::{IdSalt, Response, Ui};
use rusty_theme::Size;

use super::{CodeDiagnostic, CodeEditor, CodeHover, CodeWrap, edit::normalize_line_breaks};
use crate::{
    Button, Completion, CompletionAnswer, CompletionRequest, Density, Field, FieldContext,
    FieldReport, Issue, JsonSchema, LabelLayout, Severity, Validation, ValidationMode, Variant,
    common::memory,
    field_value::{Baseline, Settled, Step, TextCheck, restore_button, smaller},
    json, strings,
};

/// A check kept until the reading, the first line's number or the schema changes.
#[derive(Clone, Debug)]
struct KeptCheck {
    reading: Arc<JsonReading>,
    key: (usize, Option<u64>),
    check: Arc<JsonCheck>,
}

impl KeptCheck {
    /// The last check when it is of `reading` as asked, else a new one, kept in `kept`.
    fn of(
        kept: &mut Option<Self>,
        reading: &Arc<JsonReading>,
        first_line: usize,
        schema: Option<&JsonSchema>,
    ) -> Arc<JsonCheck> {
        let key = (first_line, schema.map(JsonSchema::fingerprint));
        match kept {
            Some(kept) if kept.key == key && Arc::ptr_eq(&kept.reading, reading) => {
                Arc::clone(&kept.check)
            }
            _ => {
                let check = Arc::new(check_json(reading, first_line, schema));
                *kept = Some(Self {
                    reading: Arc::clone(reading),
                    key,
                    check: Arc::clone(&check),
                });
                check
            }
        }
    }
}

/// What a JSON check found: the problems to mark and the one the field reports.
#[derive(Debug)]
struct JsonCheck {
    diagnostics: Vec<CodeDiagnostic>,
    issue: Option<Issue>,
}

/// Checks JSON text (RC-CODE-EDITOR-9, 13.1): text that does not parse has one problem where
/// parsing stops; text that parses is checked against `schema`, each problem marked where it is
/// and the first reported with its line and column. Lines count from `first_line` as the gutter
/// numbers them. Blank text has none.
fn check_json(reading: &JsonReading, first_line: usize, schema: Option<&JsonSchema>) -> JsonCheck {
    let source = reading.text.as_str();
    let none = || JsonCheck {
        diagnostics: Vec::new(),
        issue: None,
    };
    if let Some(location) = reading.error {
        let line = location.line + first_line - 1;
        let message = strings::invalid_json_at(line, location.column);
        return JsonCheck {
            diagnostics: vec![CodeDiagnostic::error(line, message.clone()).column(location.column)],
            issue: Some(Issue::error(message)),
        };
    }
    let Some((schema, tree)) = schema.zip(reading.tree.as_ref()) else {
        return none();
    };
    // The problems come in order, so each is counted from the one before.
    let mut start = (0, json::Location::START);
    let diagnostics: Vec<CodeDiagnostic> = json::schema::validate(tree, schema)
        .into_iter()
        .map(|issue| {
            start = (
                issue.start,
                start
                    .1
                    .after(source.get(start.0..issue.start).unwrap_or_default()),
            );
            let end = start
                .1
                .after(source.get(issue.start..issue.end).unwrap_or_default());
            CodeDiagnostic::error(start.1.line + first_line - 1, issue.message)
                .column(start.1.column)
                .end(end.line + first_line - 1, end.column)
        })
        .collect();
    let issue = diagnostics.first().map(|first| {
        let column = first.column.unwrap_or(1);
        Issue::error(strings::json_problem_at(first.line, column, &first.message))
    });
    JsonCheck { diagnostics, issue }
}

/// One reading of a JSON field's text, kept until the text changes so a frame neither
/// tokenizes nor parses it again (RC-CODE-EDITOR-9.1, 10.1, 13.1).
#[derive(Debug)]
struct JsonReading {
    text: String,
    indent: usize,
    /// It was read for a schema, with its tree.
    with_tree: bool,
    /// Where parsing stops, for text that does not parse.
    error: Option<json::Location>,
    /// The parsed text, read only for a field with a schema.
    tree: Option<json::tree::Node>,
    /// Format would change the text.
    formattable: bool,
}

impl JsonReading {
    fn new(text: &str, indent: usize, with_tree: bool) -> Self {
        let read = json::Read::new(text);
        Self {
            text: text.to_owned(),
            indent,
            with_tree,
            error: read.error,
            tree: with_tree.then(|| read.tree()).flatten(),
            formattable: read.can_format(indent),
        }
    }

    /// Last reading when it is of `text` as asked, else a new one, kept in `kept`.
    fn of(kept: &mut Option<Arc<Self>>, text: &str, indent: usize, with_tree: bool) -> Arc<Self> {
        match kept {
            Some(reading)
                if reading.indent == indent
                    && (reading.with_tree || !with_tree)
                    && reading.text == text =>
            {
                Arc::clone(reading)
            }
            _ => {
                let reading = Arc::new(Self::new(text, indent, with_tree));
                *kept = Some(Arc::clone(&reading));
                reading
            }
        }
    }
}

/// What a JSON field works out from its text, kept while the field is drawn.
#[derive(Clone, Debug, Default)]
struct JsonMemory {
    /// The last reading of the text.
    reading: Option<Arc<JsonReading>>,
    /// What checking it found.
    check: Option<KeptCheck>,
}

/// A labelled code editor holding a string field's value, as ui-components' `CodeEditor` in its
/// default field variant (RC-CODE-EDITOR-8.1): line numbers, long lines scrolling
/// sideways, its text committed when focus leaves the field. With `language("json")` the text is
/// checked as it is typed and a Format button lays it out.
#[must_use = "show it with `.show(ui)`"]
pub struct CodeField<'a> {
    label: String,
    value: &'a mut String,
    committed: Option<&'a str>,
    language: Option<String>,
    schema: Option<&'a JsonSchema>,
    description: Option<String>,
    layout: LabelLayout,
    required: bool,
    read_only: bool,
    enabled: bool,
    size: Size,
    density: Density,
    width: Option<f32>,
    indent: usize,
    line_numbers: bool,
    first_line_number: usize,
    wrap: CodeWrap,
    auto_close_brackets: bool,
    placeholder: Option<String>,
    diagnostics: &'a [CodeDiagnostic],
    list_diagnostics: bool,
    completions: Option<&'a [Completion]>,
    hover: Option<CodeHover<'a>>,
    show_restore_button: bool,
    validate: Option<TextCheck<'a>>,
    validation_mode: Option<ValidationMode>,
    id_salt: Option<IdSalt>,
}

impl fmt::Debug for CodeField<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CodeField")
            .field("label", &self.label)
            .field("value", &self.value)
            .field("language", &self.language)
            .finish_non_exhaustive()
    }
}

/// What [`CodeField::show`] reports.
#[derive(Debug)]
pub struct CodeFieldResponse {
    /// The text area.
    pub response: Response,
    /// The value changed this frame: typed, formatted or restored.
    pub changed: bool,
    /// The value the field committed this frame, as focus left it or the text was formatted,
    /// when it differed from the committed value (`onCommit`).
    pub committed: Option<String>,
    /// The restore button put the committed value back this frame.
    pub reverted: bool,
    /// The value differs from the committed value.
    pub dirty: bool,
    /// The validation the field shows.
    pub validation: Validation,
}

impl<'a> CodeField<'a> {
    /// A field named `label` editing `value` in place.
    pub fn new(label: impl Into<String>, value: &'a mut String) -> Self {
        Self {
            label: label.into(),
            value,
            committed: None,
            language: None,
            schema: None,
            description: None,
            layout: LabelLayout::default(),
            required: false,
            read_only: false,
            enabled: true,
            size: Size::Md,
            density: Density::default(),
            width: None,
            indent: 2,
            line_numbers: true,
            first_line_number: 1,
            wrap: CodeWrap::Off,
            auto_close_brackets: false,
            placeholder: None,
            diagnostics: &[],
            list_diagnostics: false,
            completions: None,
            hover: None,
            show_restore_button: false,
            validate: None,
            validation_mode: None,
            id_salt: None,
        }
    }

    /// The committed value, which the caller controls: the field is dirty while the text differs
    /// from it. Without it the field keeps the value it last committed.
    pub fn committed(mut self, committed: &'a str) -> Self {
        self.committed = Some(committed);
        self
    }

    /// The language that colours the text; `json` also checks and formats it.
    pub fn language(mut self, language: impl Into<String>) -> Self {
        self.language = Some(language.into());
        self
    }

    /// The JSON schema a `json` field's text follows (RC-CODE-EDITOR-13): its problems are marked
    /// and reported, and it completes keys and values and documents them in hover tips, unless
    /// the caller gives completions or hover content of its own.
    pub fn schema(mut self, schema: &'a JsonSchema) -> Self {
        self.schema = Some(schema);
        self
    }

    /// Text under the label.
    pub fn description(mut self, description: impl Into<String>) -> Self {
        self.description = Some(description.into());
        self
    }

    /// Where the label goes.
    pub fn label_layout(mut self, layout: LabelLayout) -> Self {
        self.layout = layout;
        self
    }

    /// Blank text is invalid.
    pub fn required(mut self, required: bool) -> Self {
        self.required = required;
        self
    }

    /// Keeps the text visible and selectable and refuses edits; shows no Format button.
    pub fn read_only(mut self, read_only: bool) -> Self {
        self.read_only = read_only;
        self
    }

    /// Disables the field.
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// The field's size and the editor's starting height (`sm`, `md` by default, `lg`).
    pub fn size(mut self, size: Size) -> Self {
        self.size = size;
        self
    }

    /// The field's spacing.
    pub fn density(mut self, density: Density) -> Self {
        self.density = density;
        self
    }

    /// The field's width; the room available by default.
    pub fn width(mut self, width: f32) -> Self {
        self.width = crate::layout::bound(width);
        self
    }

    /// Spaces a level, for Enter and for formatting (2 by default, at most 10 when formatting).
    pub fn indent(mut self, indent: usize) -> Self {
        self.indent = indent;
        self
    }

    /// `false` drops the gutter.
    pub fn line_numbers(mut self, on: bool) -> Self {
        self.line_numbers = on;
        self
    }

    /// The number of the first line, for an excerpt.
    pub fn first_line_number(mut self, number: usize) -> Self {
        self.first_line_number = number.max(1);
        self
    }

    /// How long lines show; they scroll sideways by default.
    pub fn wrap(mut self, wrap: CodeWrap) -> Self {
        self.wrap = wrap;
        self
    }

    /// Brackets and quotes close themselves.
    pub fn auto_close_brackets(mut self, on: bool) -> Self {
        self.auto_close_brackets = on;
        self
    }

    /// Muted text while the field is empty.
    pub fn placeholder(mut self, placeholder: impl Into<String>) -> Self {
        self.placeholder = Some(placeholder.into());
        self
    }

    /// The caller's problems, marked in the editor; the first error makes the field invalid.
    pub fn diagnostics(mut self, diagnostics: &'a [CodeDiagnostic]) -> Self {
        self.diagnostics = diagnostics;
        self
    }

    /// Lists the problems below the source too (off by default: the field shows its message).
    pub fn list_diagnostics(mut self, on: bool) -> Self {
        self.list_diagnostics = on;
        self
    }

    /// Completes the word before the caret from `completions`.
    pub fn completions(mut self, completions: &'a [Completion]) -> Self {
        self.completions = Some(completions);
        self
    }

    /// The caller's hover content at a byte offset.
    pub fn hover(mut self, hover: CodeHover<'a>) -> Self {
        self.hover = Some(hover);
        self
    }

    /// Offers a button that puts the committed value back while the text differs from it.
    pub fn show_restore_button(mut self, show: bool) -> Self {
        self.show_restore_button = show;
        self
    }

    /// The caller's check, run after the field's own JSON check.
    pub fn validate(mut self, validate: impl Fn(&str) -> Vec<Issue> + 'a) -> Self {
        self.validate = Some(Box::new(validate));
        self
    }

    /// When the validation shows.
    pub fn validation_mode(mut self, mode: ValidationMode) -> Self {
        self.validation_mode = Some(mode);
        self
    }

    /// Names the field's kept state; its label by default.
    pub fn id_salt(mut self, id_salt: impl std::hash::Hash + fmt::Debug) -> Self {
        self.id_salt = Some(IdSalt::new(id_salt));
        self
    }

    /// Draws the field.
    pub fn show(self, ui: &mut Ui) -> CodeFieldResponse {
        let salt = self
            .id_salt
            .unwrap_or_else(|| IdSalt::new(("code-field", &self.label)));
        let mut field = Field::new(self.label.clone())
            .label_layout(self.layout)
            .required(self.required)
            .size(self.size)
            .density(self.density);
        if let Some(description) = &self.description {
            field = field.description(description.clone());
        }
        if let Some(width) = self.width {
            field = field.width(width);
        }
        let enabled = self.enabled && ui.is_enabled();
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
    ) -> (CodeFieldResponse, FieldReport) {
        let memory_id = context.id.with("state");
        let locked = self.read_only || !enabled;
        if self.value.contains('\r') {
            *self.value = normalize_line_breaks(self.value);
        }
        // The committed value while the caller does not control it, and the focus of the edit.
        let mut baseline: Baseline<String> = crate::form::kept(ui, memory_id).unwrap_or_default();
        let json_id = context.id.with("json");
        let mut json_memory: JsonMemory =
            memory::recall_drawn(ui.ctx(), json_id).unwrap_or_default();
        let committed = baseline.begin(
            self.value,
            self.committed.map(str::to_owned),
            ui.memory(|memory| memory.has_focus(context.control_id)),
        );
        let is_json = self.language.as_deref() == Some("json");
        let schema = self.schema.filter(|_| is_json);
        let with_tree = schema.is_some();
        let reading = is_json
            .then(|| JsonReading::of(&mut json_memory.reading, self.value, self.indent, with_tree));
        let check = reading.as_ref().map(|reading| {
            KeptCheck::of(
                &mut json_memory.check,
                reading,
                self.first_line_number,
                schema,
            )
        });
        let diagnostics: Vec<CodeDiagnostic> = check
            .iter()
            .flat_map(|check| check.diagnostics.iter().cloned())
            .chain(self.diagnostics.iter().cloned())
            .collect();

        // The toolbar: the Format button of an editable JSON field (disabled with the field, so
        // disabling never changes its size), then the restore button of a dirty one.
        let has_format = is_json && !self.read_only;
        let formattable =
            has_format && enabled && reading.as_ref().is_some_and(|reading| reading.formattable);
        let dirty_before = !locked && *self.value != committed;
        let show_restore = self.show_restore_button && dirty_before;
        let format_pressed = Cell::new(false);
        let restore_pressed = Cell::new(false);
        let toolbar_focused = Cell::new(false);
        let label = context.label.clone();
        let size = self.size;
        let id = context.id;
        let toolbar = (has_format || show_restore).then_some(|ui: &mut Ui| {
            if has_format {
                // `.ui-code-editor__format`: an extra-small ghost button.
                let response = ui.add(
                    Button::new(strings::FORMAT)
                        .variant(Variant::Ghost)
                        .size(Size::Xs)
                        .enabled(formattable),
                );
                format_pressed.set(response.clicked());
                toolbar_focused.set(toolbar_focused.get() || response.has_focus());
            }
            if show_restore {
                let response = restore_button(ui, id, &label, smaller(size));
                restore_pressed.set(response.clicked());
                toolbar_focused.set(toolbar_focused.get() || response.has_focus());
            }
        });

        // RC-CODE-EDITOR-13.2 to 13.5: a schema completes and documents what the caller does not.
        let schema_completions = |request: &CompletionRequest<'_>| -> Option<CompletionAnswer> {
            schema.and_then(|schema| json::complete::complete(schema, request))
        };
        let schema_hover = |source: &str, offset: usize| {
            schema.and_then(|schema| json::complete::describe_at(schema, source, offset))
        };
        let invalid_before = check.as_ref().is_some_and(|check| check.issue.is_some());
        let mut editor = CodeEditor::new(&mut *self.value)
            .ids(context.id.with("editor"), context.control_id)
            .label(context.label.clone())
            .size(self.size)
            .wrap(self.wrap)
            .line_numbers(self.line_numbers)
            .first_line_number(self.first_line_number)
            .indent(self.indent)
            .auto_close_brackets(self.auto_close_brackets)
            .read_only(self.read_only)
            .enabled(enabled)
            .diagnostics(&diagnostics)
            .list_diagnostics(self.list_diagnostics)
            .invalid(invalid_before);
        if let Some(language) = &self.language {
            editor = editor.language(language.clone());
        }
        if let Some(placeholder) = &self.placeholder {
            editor = editor.placeholder(placeholder.clone());
        }
        if let Some(completions) = self.completions {
            editor = editor.completions(completions);
        } else if schema.is_some() {
            editor = editor.completion_source(&schema_completions);
        }
        if let Some(hover) = self.hover {
            editor = editor.hover(hover);
        } else if schema.is_some() {
            editor = editor.hover(&schema_hover);
        }
        if let Some(width) = self.width {
            editor = editor.width(width);
        } else {
            editor = editor.width(ui.available_width());
        }
        if let Some(toolbar) = toolbar {
            editor = editor.toolbar(toolbar);
        }
        let shown = editor.show(ui);
        let mut response = shown.response;
        let mut changed = shown.changed;
        let mut commit = false;
        let mut reverted = false;

        // RC-CODE-EDITOR-10.1: Format lays the text out and commits it.
        if format_pressed.get()
            && !locked
            && let Some(formatted) = json::format(self.value, self.indent)
            && formatted != *self.value
        {
            *self.value = formatted;
            changed = true;
            commit = true;
        }
        // RC-CODE-EDITOR-11.1: the restore button puts the committed text back; focus goes back
        // to the text as the button leaves.
        if restore_pressed.get() && !locked {
            self.value.clone_from(&committed);
            changed = true;
            reverted = true;
            ui.memory_mut(|memory| memory.request_focus(context.control_id));
        }

        // Leaving the field commits; moving between its text and its buttons does not.
        crate::common::leave_on_press(&response, ui.min_rect());
        let focus_within = response.has_focus()
            || toolbar_focused.get()
            || ui.memory(|memory| memory.has_focus(context.control_id));
        let Settled {
            committed, dirty, ..
        } = baseline.settle(
            self.value,
            Step {
                differs: *self.value != committed,
                now: commit,
                edited: shown.changed,
                focus_within,
                locked,
                given: self.committed.is_some(),
            },
        );

        // RC-CODE-EDITOR-9.1: the JSON check runs before the caller's; else the caller's first
        // error diagnostic makes the field invalid.
        // The text may have changed in the editor, by Format or by restore: read it again only
        // then.
        let check = match check {
            Some(check)
                if reading
                    .as_ref()
                    .is_some_and(|read| read.text == *self.value) =>
            {
                Some(check)
            }
            _ => is_json.then(|| {
                let reading =
                    JsonReading::of(&mut json_memory.reading, self.value, self.indent, with_tree);
                KeptCheck::of(
                    &mut json_memory.check,
                    &reading,
                    self.first_line_number,
                    schema,
                )
            }),
        };
        let mut issues: Vec<Issue> = check
            .and_then(|check| check.issue.clone())
            .into_iter()
            .collect();
        if issues.is_empty()
            && let Some(problem) = self
                .diagnostics
                .iter()
                .find(|problem| problem.severity == Severity::Error)
        {
            issues.push(Issue::error(problem.message.clone()));
        }
        if let Some(validate) = &self.validate {
            issues.extend(validate(self.value));
        }
        let shown_now = crate::field_value::validation_shown(
            ui,
            context.id,
            self.validation_mode,
            changed,
            focus_within,
        );
        let (validation, actual) = crate::form::split(
            shown_now,
            Validation::decide(self.required, self.value.trim().is_empty(), issues, false),
        );

        if is_json {
            memory::keep_drawn(ui.ctx(), json_id, json_memory);
        }
        let settled = baseline.is_start(self.value);
        memory::keep_settled(ui.ctx(), memory_id, baseline, settled);
        if changed {
            response.mark_changed();
            ui.ctx().request_repaint();
        }
        let report = FieldReport {
            validation: validation.clone(),
            note: None,
            control_id: Some(context.control_id),
            read_only: self.read_only,
            actual,
            focus_id: None,
        };
        (
            CodeFieldResponse {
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

#[cfg(test)]
mod tests {
    use super::*;

    // RC-CODE-EDITOR-9.1, 10.1, 13.1: a frame with the same text reuses the last reading; new
    // text, another indent or a schema read it again.
    #[test]
    fn reads_json_once_per_text() {
        let mut kept = None;
        let first = JsonReading::of(&mut kept, "{\"a\":1}", 2, false);
        assert!(first.formattable);
        assert!(first.error.is_none());
        assert!(Arc::ptr_eq(
            &first,
            &JsonReading::of(&mut kept, "{\"a\":1}", 2, false)
        ));
        let tree = JsonReading::of(&mut kept, "{\"a\":1}", 2, true);
        assert!(!Arc::ptr_eq(&first, &tree));
        assert!(tree.tree.is_some());
        assert!(Arc::ptr_eq(
            &tree,
            &JsonReading::of(&mut kept, "{\"a\":1}", 2, false)
        ));
        let indent = JsonReading::of(&mut kept, "{\"a\":1}", 4, false);
        assert!(!Arc::ptr_eq(&tree, &indent));
        let broken = JsonReading::of(&mut kept, "{\"a\":", 4, false);
        assert!(broken.error.is_some());
        assert!(!broken.formattable);
    }

    // RC-CODE-EDITOR-13.1: a frame with the same text and an equal schema reuses the last check.
    #[test]
    fn checks_json_once_per_text_and_schema() {
        let schema = || JsonSchema::array().items(JsonSchema::string());
        let reading = Arc::new(JsonReading::new("[1,\n \"é\", 2]", 2, true));
        let mut kept = None;
        let first = KeptCheck::of(&mut kept, &reading, 1, Some(&schema()));
        let places: Vec<_> = (first.diagnostics.iter())
            .map(|found| (found.line, found.column, found.end_line, found.end_column))
            .collect();
        assert_eq!(
            places,
            [
                (1, Some(2), Some(1), Some(3)),
                (2, Some(7), Some(2), Some(8)),
            ]
        );
        let again = KeptCheck::of(&mut kept, &reading, 1, Some(&schema()));
        assert!(Arc::ptr_eq(&first, &again));
        let other = KeptCheck::of(&mut kept, &reading, 1, Some(&JsonSchema::array()));
        assert_eq!(other.diagnostics, []);
    }
}

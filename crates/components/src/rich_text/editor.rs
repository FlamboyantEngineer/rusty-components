//! `RichTextEditor`: the field around the editable document (RC-RICH-TEXT-EDITOR-1, 4).

use std::fmt;
use std::sync::PoisonError;

use egui::{Align, IdSalt, Layout, Rect, Response, Shape, Stroke, Ui, UiBuilder, pos2, vec2};
use rusty_theme::{Size, Theme};

use super::view::{self, SurfaceOptions};
use super::{RichTextController, RichTextDocument};
use crate::field_value::{Baseline, Step, restore_button};
use crate::{
    common::setters,
    field::{
        Field, FieldContext, FieldReport, FrameState, LabelLayout, Validation, ValidationStatus,
        control_frame_shapes,
    },
};

/// Draws chrome with the editor's controller: the toolbar row, or what follows the document.
type Chrome<'a> = Box<dyn FnMut(&mut Ui, &mut RichTextController<'_>) + 'a>;

/// A field for formatted text, as ui-components' `RichTextEditor` (RC-RICH-TEXT-EDITOR-1):
/// paragraphs, headings, bullet, numbered and task lists, quotes, code blocks, dividers, hard
/// breaks and the bold, italic, underline, strike, inline code and link marks, with undo history,
/// keyboard shortcuts and Markdown shortcuts as you type. Its value is the document as
/// ProseMirror JSON ([`RichTextDocument`]).
///
/// ```no_run
/// # egui::__run_test_ui(|ui| {
/// use rusty_components::{RichTextDocument, RichTextEditor};
/// let mut notes = RichTextDocument::empty();
/// let edit = RichTextEditor::new("Notes", &mut notes)
///     .placeholder("Write something…")
///     .show(ui);
/// if let Some(committed) = edit.committed {
///     // Save `committed.json()`.
/// }
/// # });
/// ```
#[must_use = "show it with `.show(ui)`"]
pub struct RichTextEditor<'a> {
    label: String,
    value: &'a mut RichTextDocument,
    committed: Option<&'a RichTextDocument>,
    placeholder: Option<String>,
    description: Option<String>,
    help: crate::FieldHelp,
    layout: LabelLayout,
    required: bool,
    read_only: bool,
    enabled: bool,
    invalid: bool,
    width: Option<f32>,
    max_height: Option<f32>,
    show_restore_button: bool,
    toolbar: Option<Chrome<'a>>,
    chrome: Option<Chrome<'a>>,
    id_salt: Option<IdSalt>,
}

/// What [`RichTextEditor::show`] reports.
#[derive(Debug)]
pub struct RichTextEditorResponse {
    /// The document content.
    pub response: Response,
    /// The document changed this frame: an edit, an undo or a restore.
    pub changed: bool,
    /// Focus left the field with a document other than the committed one: the new committed
    /// document (RC-RICH-TEXT-EDITOR-4.2).
    pub committed: Option<RichTextDocument>,
    /// The restore button put the committed document back this frame.
    pub restored: bool,
    /// The field's validation.
    pub validation: Validation,
}

/// What the field keeps between frames.
#[derive(Clone, Debug, Default)]
struct Memory {
    /// The committed document while the caller gives none, and the focus of the edit.
    baseline: Baseline<RichTextDocument>,
    /// The value `dirty` and `empty` were worked out for.
    checked: Option<RichTextDocument>,
    dirty: bool,
    empty: bool,
}

impl<'a> RichTextEditor<'a> {
    /// A field named `label` editing `value`. Unless [`Self::committed`] says otherwise, the
    /// document it first shows is its committed document, and each commit becomes the next.
    pub fn new(label: impl Into<String>, value: &'a mut RichTextDocument) -> Self {
        Self {
            label: label.into(),
            value,
            committed: None,
            placeholder: None,
            description: None,
            help: crate::FieldHelp::default(),
            layout: LabelLayout::LabelControl,
            required: false,
            read_only: false,
            enabled: true,
            invalid: false,
            width: None,
            max_height: None,
            show_restore_button: false,
            toolbar: None,
            chrome: None,
            id_salt: None,
        }
    }

    setters! {
        /// The committed document, which the caller controls: the field is dirty while the value
        /// differs from it, and restore puts it back.
        committed(committed: &'a RichTextDocument) = Some(committed);
        /// Muted text an empty document shows (RC-RICH-TEXT-EDITOR-1.4).
        placeholder(placeholder: impl Into<String>) = Some(placeholder.into());
        /// Help text under the field.
        description(description: impl Into<String>) = Some(description.into());
        /// Help for the control, inline under it unless [`Self::help_button`] puts it in a help
        /// button's tooltip (RC-FIELD-1.7).
        help(help: impl Into<String>) => help.text = Some(help.into());
        /// Shows the help from a help button after the control; off by default (RC-FIELD-1.7).
        help_button(show: bool) => help.button = show;
        /// Where the label sits.
        label_layout(layout: LabelLayout) => layout = layout;
        /// Requires content: an empty document is invalid (RC-RICH-TEXT-EDITOR-4.1).
        required(required: bool) = required;
        /// Keeps the document readable, focusable and selectable but refuses every edit.
        read_only(read_only: bool) = read_only;
        /// Disables the editor: no edits and out of the tab sequence. `ui.add_enabled_ui` does the
        /// same.
        enabled(enabled: bool) = enabled;
        /// Marks the field invalid, as a host's own check does.
        invalid(invalid: bool) = invalid;
    }

    /// The field's width; 640 pixels by default (`.ui-field.ui-rich-text-editor { width: 640px }`),
    /// never wider than the space it is given.
    pub fn width(mut self, width: f32) -> Self {
        self.width = crate::layout::bound(width);
        self
    }

    /// Bounds the document's height: past it the document scrolls inside the field
    /// (RC-RICH-TEXT-EDITOR-12.1). Without it the field grows with its document.
    pub fn max_height(mut self, max_height: f32) -> Self {
        self.max_height = crate::layout::bound(max_height);
        self
    }

    setters! {
        /// Shows a restore button while the document differs from the committed one.
        show_restore_button(show: bool) = show;
        /// Draws a row above the document, such as a [`FormatToolbar`](super::FormatToolbar)
        /// (RC-RICH-TEXT-EDITOR-1.5), with the editor's controller (`toolbar`).
        toolbar(toolbar: impl FnMut(&mut Ui, &mut RichTextController<'_>) + 'a)
            = Some(Box::new(toolbar));
        /// Draws chrome after the document, with the editor's controller, such as a
        /// [`SelectionToolbar`](super::SelectionToolbar) (ui-components' `children`).
        chrome(chrome: impl FnMut(&mut Ui, &mut RichTextController<'_>) + 'a)
            = Some(Box::new(chrome));
    }

    /// Names the field's kept state (document, history, scroll); its label by default.
    pub fn id_salt(mut self, id_salt: impl std::hash::Hash + fmt::Debug) -> Self {
        self.id_salt = Some(IdSalt::new(id_salt));
        self
    }

    /// Draws the field and reports what happened.
    pub fn show(self, ui: &mut Ui) -> RichTextEditorResponse {
        let salt = self
            .id_salt
            .unwrap_or_else(|| IdSalt::new(("rich-text-editor", &self.label)));
        let mut field = Field::new(self.label.clone())
            .label_layout(self.layout)
            .required(self.required)
            .size(Size::Md)
            .width(self.width.unwrap_or(640.0));
        if let Some(description) = &self.description {
            field = field.description(description.clone());
        }
        field = field.with_help(&self.help);
        let enabled = self.enabled && ui.is_enabled();
        ui.add_enabled_ui(enabled, |ui| {
            field
                .show(ui, salt, |ui, context| self.control(ui, context, enabled))
                .inner
        })
        .inner
    }

    fn control(
        mut self,
        ui: &mut Ui,
        context: &FieldContext,
        enabled: bool,
    ) -> (RichTextEditorResponse, FieldReport) {
        let theme = Theme::of(ui);
        let memory_id = context.id.with("state");
        let mut memory: Memory = crate::form::kept(ui, memory_id).unwrap_or_default();
        let committed = memory.baseline.begin(
            self.value,
            self.committed.cloned(),
            ui.memory(|memory| memory.has_focus(context.control_id)),
        );

        // The frame: its shapes go in once the focus and dirty state are known.
        let frame_slot = ui.painter().add(Shape::Noop);
        let width = ui.available_width();
        let top = ui.cursor().top();
        let mut restored = false;
        let mut inner = ui.new_child(
            UiBuilder::new()
                .max_rect(Rect::from_min_size(
                    pos2(ui.cursor().left(), top),
                    vec2(width, f32::INFINITY),
                ))
                .layout(Layout::top_down(Align::Min)),
        );
        inner.spacing_mut().item_spacing = vec2(0.0, 0.0);
        let shared = view::surface_of(ui, context.control_id.with("surface"));
        let editable = enabled && !self.read_only;
        let mut focus_inside = false;
        let mut with_controller = |ui: &mut Ui, draw: &mut Chrome<'a>| {
            let mut surface = shared.lock().unwrap_or_else(PoisonError::into_inner);
            let mut controller = RichTextController::new(
                &mut surface,
                editable,
                context.control_id,
                ui.ctx().clone(),
            );
            draw(ui, &mut controller);
            focus_inside |= controller.focus_inside();
        };
        if let Some(toolbar) = &mut self.toolbar {
            // `.ui-rich-text-editor__toolbar { padding: 4px 6px; border-bottom: 1px solid border }`.
            // A top-aligned row: centring in the field's unbounded height would place the row
            // at infinity.
            let row = inner.allocate_ui_with_layout(
                vec2(width, 0.0),
                Layout::left_to_right(Align::Min),
                |ui| {
                    ui.add_space(6.0);
                    ui.vertical(|ui| {
                        ui.add_space(4.0);
                        ui.set_width(width - 12.0);
                        with_controller(ui, toolbar);
                        ui.add_space(4.0);
                    });
                },
            );
            let line = row.response.rect.bottom();
            inner.painter().line_segment(
                [
                    pos2(inner.max_rect().left(), line),
                    pos2(inner.max_rect().right(), line),
                ],
                Stroke::new(1.0, theme.border()),
            );
        }
        let missing = self.required
            && memory.empty
            && crate::field_value::validation_was_shown(ui, context.id, None);
        let options = SurfaceOptions {
            id: context.control_id,
            label: &context.label,
            placeholder: self.placeholder.as_deref(),
            read_only: self.read_only,
            disabled: !enabled,
            invalid: self.invalid || missing,
            required: self.required,
            max_height: self.max_height,
        };
        let surface = view::show(&mut inner, &shared, self.value, &options);
        if let Some(chrome) = &mut self.chrome {
            with_controller(&mut inner, chrome);
        }
        let frame = inner.min_rect();
        ui.advance_cursor_after_rect(frame);

        // Dirty and empty, worked out again only when the value changed.
        if memory
            .checked
            .as_ref()
            .is_none_or(|checked| !checked.ptr_eq(self.value))
            || self.committed.is_some()
        {
            memory.dirty = *self.value != committed;
            memory.empty = self.value.is_empty();
            memory.checked = Some(self.value.clone());
        }

        let mut own = frame;
        let mut restore_focused = false;
        // The restore button puts the committed document back.
        if self.show_restore_button && memory.dirty && enabled && !self.read_only {
            // Beside the frame's top end, where it never covers the document.
            let at = Rect::from_min_size(pos2(frame.right() + 4.0, frame.top()), vec2(28.0, 28.0));
            let mut beside = ui.new_child(UiBuilder::new().max_rect(at));
            let restore = restore_button(&mut beside, context.id, &context.label, Size::Md);
            own |= restore.rect;
            restore_focused = restore.has_focus();
            if restore.clicked() {
                *self.value = committed;
                memory.dirty = false;
                memory.empty = self.value.is_empty();
                memory.checked = Some(self.value.clone());
                restored = true;
                surface.response.request_focus();
            }
        }

        crate::focus::recover(ui, context.id, own, Some(context.control_id));

        // Focus leaving the field commits (RC-RICH-TEXT-EDITOR-4.2).
        // The press outside leaves, not the click it ends in (RC-FIELD-6.4).
        let mut focused = surface.response.has_focus() || focus_inside || restore_focused;
        focused &= !crate::common::group_left_on_press(ui, focused, own);
        let settled = memory.baseline.settle(
            self.value,
            Step {
                differs: memory.dirty,
                now: false,
                edited: surface.changed,
                focus_within: focused,
                locked: !editable,
                given: self.committed.is_some(),
            },
        );
        memory.dirty = settled.dirty;

        // The form around the field says when its validation shows (RC-FORM-1.4).
        let changed = surface.changed || restored;
        let shown = crate::field_value::validation_shown(ui, context.id, None, changed, focused);
        let (validation, actual) = crate::form::split(
            shown,
            Validation::decide(self.required, memory.empty, Vec::new(), false),
        );
        let status = if self.invalid {
            ValidationStatus::Invalid
        } else {
            validation.status
        };
        let shapes = control_frame_shapes(
            frame,
            &theme,
            FrameState {
                focused,
                dirty: memory.dirty,
                status,
                read_only: self.read_only,
                disabled: !enabled,
            },
        );
        ui.painter().set(frame_slot, Shape::Vec(shapes));
        let at_rest = memory.baseline.is_start(self.value);
        crate::common::memory::keep_settled(ui.ctx(), memory_id, memory, at_rest);

        let report = FieldReport {
            validation: validation.clone(),
            control_id: Some(context.control_id),
            read_only: self.read_only,
            actual,
            ..FieldReport::default()
        };
        (
            RichTextEditorResponse {
                response: surface.response,
                changed,
                committed: settled.committed,
                restored,
                validation,
            },
            report,
        )
    }
}

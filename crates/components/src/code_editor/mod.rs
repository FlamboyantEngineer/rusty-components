//! Code editor: source text in an egui `TextEdit` coloured by the code editor presets, with a
//! gutter of line numbers, indentation keys, bracket pairs and matching brackets
//! (`specs/CODE-EDITOR.md`, after ui-components' `CodeEditor` surface).

mod brackets;
mod complete;
mod diagnostics;
mod edit;
mod field;
mod indent;
mod keys;
mod paint;
pub(crate) mod search;
mod tools;

use std::{
    hash::{DefaultHasher, Hash, Hasher},
    ops::Range,
    sync::Arc,
};

use egui::{
    CursorIcon, Id, IdSalt, Margin, Rect, Sense, Shape, Stroke, TextEdit, Ui, accesskit, pos2,
    text::{CCursor, CCursorRange},
    text_edit::TextEditState,
    vec2,
};
use rusty_theme::{Size, Theme};

use crate::common::access::accesskit_node;
use crate::common::part::str_part;
use crate::common::{access::Describe as _, setters};
use crate::{
    CodeSyntax, CodeToken, Completion, Severity,
    code_syntax::{Reader, TokenColors, retokenize, tokenize_with},
    common::{
        memory,
        text_edit::{byte_range, byte_to_char},
    },
    field::{FrameState, ValidationStatus, control_frame_shapes},
    text_mask::changed_range,
};

pub(crate) use complete::Completions;
pub use complete::{CodeCompletionSource, CompletionAnswer, CompletionRequest};
pub use diagnostics::CodeDiagnostic;
pub use field::{CodeField, CodeFieldResponse};

/// How long lines show (`wrap`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CodeWrap {
    /// Long lines wrap; a wrapped line keeps one number.
    #[default]
    Soft,
    /// Long lines scroll sideways.
    Off,
}

/// Which way the reader may resize the editor (`resize`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CodeResize {
    /// Its height, by the grip at the bottom end.
    #[default]
    Vertical,
    /// Its height and width.
    Both,
    /// Neither.
    None,
}

/// What [`CodeEditor::show`] reports.
#[derive(Debug)]
pub struct CodeEditorResponse {
    /// The text area.
    pub response: egui::Response,
    /// The source was edited this frame (`onChange`).
    pub changed: bool,
    /// The source, when the reader submitted it (`onSubmit`): Enter in a single-line editor,
    /// Ctrl+Enter or Cmd+Enter in a multiline one.
    pub submitted: Option<String>,
    /// The selection after this frame, in bytes of the source.
    pub selection: Option<Range<usize>>,
}

/// The caller's toolbar content.
type Toolbar<'a> = Box<dyn FnOnce(&mut Ui) + 'a>;

/// The caller's hover content (`renderHover`): given the source and a byte offset of it. Read the
/// source given, not a copy: it holds what the reader typed this frame.
pub type CodeHover<'a> = &'a dyn Fn(&str, usize) -> Option<String>;

/// A caller's tokenizer of the whole source (`tokenize`).
pub type CodeTokenizer<'a> = &'a dyn Fn(&str) -> Vec<CodeToken>;

/// An editor of source text, as ui-components' `CodeEditor` surface (RC-CODE-EDITOR-1).
#[must_use = "show it with `.show(ui)`"]
pub struct CodeEditor<'a> {
    value: &'a mut String,
    id_salt: Option<IdSalt>,
    label: Option<String>,
    placeholder: Option<String>,
    language: Option<String>,
    syntax: Option<&'a CodeSyntax>,
    tokenize: Option<CodeTokenizer<'a>>,
    size: Size,
    wrap: CodeWrap,
    resize: CodeResize,
    line_numbers: bool,
    first_line_number: usize,
    multiline: bool,
    read_only: bool,
    enabled: bool,
    invalid: bool,
    indent: usize,
    tab_characters: bool,
    indent_with_tab: bool,
    auto_close_brackets: bool,
    submits: bool,
    control_height: bool,
    width: Option<f32>,
    height: Option<f32>,
    toolbar: Option<Toolbar<'a>>,
    diagnostics: &'a [CodeDiagnostic],
    list_diagnostics: bool,
    hover: Option<CodeHover<'a>>,
    allows_search: bool,
    completions: Completions<'a>,
    flip_completions: bool,
    /// The editor's id and its text area's, as a field gives them.
    ids: Option<(Id, Id)>,
}

impl std::fmt::Debug for CodeEditor<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CodeEditor")
            .field("value", &self.value)
            .field("label", &self.label)
            .field("language", &self.language)
            .field("multiline", &self.multiline)
            .finish_non_exhaustive()
    }
}

impl<'a> CodeEditor<'a> {
    /// An editor of `value`, which it edits in place.
    pub fn new(value: &'a mut String) -> Self {
        Self {
            value,
            id_salt: None,
            label: None,
            placeholder: None,
            language: None,
            syntax: None,
            tokenize: None,
            size: Size::Md,
            wrap: CodeWrap::Soft,
            resize: CodeResize::Vertical,
            line_numbers: false,
            first_line_number: 1,
            multiline: true,
            read_only: false,
            enabled: true,
            invalid: false,
            indent: 2,
            tab_characters: false,
            indent_with_tab: false,
            auto_close_brackets: false,
            submits: false,
            control_height: false,
            width: None,
            height: None,
            toolbar: None,
            diagnostics: &[],
            list_diagnostics: true,
            hover: None,
            allows_search: false,
            completions: Completions::None,
            flip_completions: true,
            ids: None,
        }
    }

    /// Gives the editor `id` and its text area `text_id`, as a field that names the control.
    pub(crate) fn ids(mut self, id: Id, text_id: Id) -> Self {
        self.ids = Some((id, text_id));
        self
    }

    setters! {
        /// Names the editor's kept state (caret, scroll, size); its label, else its place, by default.
        id_salt(id_salt: impl Hash + std::fmt::Debug) = Some(IdSalt::new(id_salt));
        /// The name assistive technology reads for the text area (`aria-label`).
        label(label: impl Into<String>) = Some(label.into());
        /// Muted text shown while the source is empty.
        placeholder(placeholder: impl Into<String>) = Some(placeholder.into());
        /// The preset that colours the source (RC-CODE-EDITOR-1.2): `json`, `javascript`,
        /// `typescript`, `html`, `css`, `sql`, `python`, `java`, `markdown`, `c`, `cpp`, `yaml`, `xml`,
        /// `shell` or their short names; plain text otherwise.
        language(language: impl Into<String>) = Some(language.into());
        /// Custom ordered rules in place of a preset (`syntax`).
        syntax(syntax: &'a CodeSyntax) = Some(syntax);
        /// The caller's tokenizer, run over the whole source on each change, in place of the syntax
        /// and the language (`tokenize`).
        tokenize(tokenize: CodeTokenizer<'a>) = Some(tokenize);
        /// The type size and starting height (RC-CODE-EDITOR-1.4).
        size(size: Size) = size;
        /// Whether long lines wrap (RC-CODE-EDITOR-1.4).
        wrap(wrap: CodeWrap) = wrap;
        /// Which way the reader may resize the editor (RC-CODE-EDITOR-1.8).
        resize(resize: CodeResize) = resize;
        /// Draws a gutter of line numbers (RC-CODE-EDITOR-2.1).
        line_numbers(on: bool) = on;
        /// The number of the first line, for an excerpt (RC-CODE-EDITOR-2.3).
        first_line_number(first: usize) = first;
        /// Keeps the source on one line (RC-CODE-EDITOR-1.7); multiline by default.
        multiline(multiline: bool) = multiline;
        /// Keeps the source selectable but refuses edits (RC-CODE-EDITOR-1.6).
        read_only(read_only: bool) = read_only;
        /// Disables the editor (RC-CODE-EDITOR-1.6). `ui.add_enabled_ui` does the same.
        enabled(enabled: bool) = enabled;
        /// Marks the editor invalid (RC-CODE-EDITOR-3.2).
        invalid(invalid: bool) = invalid;
        /// Spaces per indentation level, 2 by default (RC-CODE-EDITOR-6.2).
        indent(spaces: usize) = spaces.clamp(1, 10);
        /// A level of indentation is a tab character rather than [`CodeEditor::indent`] spaces, for
        /// tab-separated text and sources indented with tabs (RC-CODE-EDITOR-6.6): the Tab key,
        /// with [`CodeEditor::indent_with_tab`], then inserts one. Off by default.
        tab_characters(on: bool) = on;
        /// Tab and Shift+Tab indent rather than move focus (RC-CODE-EDITOR-6.3).
        indent_with_tab(on: bool) = on;
        /// Typed brackets and quotes get their partner (RC-CODE-EDITOR-6.4).
        auto_close_brackets(on: bool) = on;
        /// Reports the source as submitted on Enter (single line) or Ctrl+Enter (multiline)
        /// (RC-CODE-EDITOR-1.9).
        submits(on: bool) = on;
    }

    /// One line as high as a control of its size, in the size's type, as in an expression field.
    pub(crate) fn of_control_height(mut self) -> Self {
        self.control_height = true;
        self
    }

    fn metrics(&self, theme: &Theme) -> Metrics {
        if self.control_height {
            Metrics::of_control(theme, self.size)
        } else {
            Metrics::of(theme, self.size)
        }
    }
    setters! {
        /// The width; the available width, at most 420 points, by default.
        width(width: f32) = crate::layout::bound(width);
        /// The height of a multiline editor's source in place of its size's, at least 72 points, such
        /// as the room a document has. It is where the grip starts from; without a grip
        /// ([`CodeResize::None`]) the source keeps to it (RC-CODE-EDITOR-1.14).
        height(height: f32) = crate::layout::bound(height);
        /// Problems to mark in the source, list below it and step through with F8
        /// (RC-CODE-EDITOR-3).
        diagnostics(diagnostics: &'a [CodeDiagnostic]) = diagnostics;
        /// Whether the diagnostics are listed below the source; the marks, gutter, hover tips and F8
        /// stay either way (RC-CODE-EDITOR-3.1). On by default.
        list_diagnostics(on: bool) = on;
        /// The caller's hover tip content at a byte offset of the source (RC-CODE-EDITOR-3.6).
        hover(hover: CodeHover<'a>) = Some(hover);
        /// Ctrl+F opens a find and replace row (RC-CODE-EDITOR-7).
        allows_search(on: bool) = on;
        /// Completes the word before the caret from `completions` (RC-CODE-EDITOR-4.1): typing and
        /// caret moves open the list of matches, Ctrl+Space every completion.
        completions(completions: &'a [Completion]) = Completions::Vocabulary(completions);
        /// Completes from a source called on each edit, caret move and Ctrl+Space
        /// (RC-CODE-EDITOR-4.6).
        completion_source(source: CodeCompletionSource<'a>) => completions =
            Completions::Source(source);
    }

    /// Completes from what another field was given.
    pub(crate) fn completes_from(mut self, completions: Completions<'a>) -> Self {
        self.completions = completions;
        self
    }

    setters! {
        /// `false` keeps the completion list below the caret line, as tall as the room below allows
        /// (`shouldFlipCompletions`).
        flip_completions(flip: bool) = flip;
        /// A row above the source for the caller's label, counts and tools (RC-CODE-EDITOR-1.5).
        toolbar(toolbar: impl FnOnce(&mut Ui) + 'a) = Some(Box::new(toolbar));
    }

    /// Shows the editor.
    pub fn show(mut self, ui: &mut Ui) -> CodeEditorResponse {
        self.read_only |= crate::form::read_only(ui);
        let enabled = self.enabled && ui.is_enabled();
        crate::common::wrap_for(ui, self.width.unwrap_or_else(|| ui.available_width()));
        crate::common::enabled_ui(ui, enabled, |ui| {
            if !enabled {
                crate::common::undim(ui);
            }
            self.show_inner(ui, enabled)
        })
        .inner
    }

    fn show_inner(self, ui: &mut Ui, enabled: bool) -> CodeEditorResponse {
        crate::common::upright(ui, |ui| self.show_inner_upright(ui, enabled))
    }

    /// The ids of the editor and its text, for one no field gave them.
    fn own_ids(&self, ui: &Ui) -> (Id, Id) {
        let id = match (&self.id_salt, &self.label) {
            (Some(salt), _) => ui.make_persistent_id(salt),
            (None, Some(label)) => crate::common::memory::own_id(ui, ("code-editor", label)),
            (None, None) => ui.next_auto_id(),
        };
        (id, id.with("input"))
    }

    /// [`Self::show_inner`] in a layout that runs down from the top left.
    fn show_inner_upright(mut self, ui: &mut Ui, enabled: bool) -> CodeEditorResponse {
        let theme = Theme::of(ui);
        let (id, text_id) = self.ids.unwrap_or_else(|| self.own_ids(ui));
        let metrics = self.metrics(&theme);
        let editable = enabled && !self.read_only;

        // RC-CODE-EDITOR-1.1: imported CRLF and CR read as LF; that alone reports no edit.
        if self.value.contains('\r') {
            *self.value = edit::normalize_line_breaks(self.value);
        }
        let mut memory = Memory::load(ui, id);
        let hash = egui::util::hash(self.value.as_str());
        memory.follow_source(ui, text_id, hash);

        // RC-CODE-EDITOR-1.13: the undo steps are copies of the whole source.
        crate::common::hidden::release_when_hidden(ui.ctx(), text_id, |ctx, text_id| {
            crate::common::typing::forget_undo(ctx, text_id);
            true
        });
        crate::common::typing::settle_typing(ui.ctx(), text_id);
        let focused = ui.memory(|m| m.has_focus(text_id));
        let mut marks = self.marks(ui, id, hash);
        let mut search_replaced = false;
        let mut reveal = if focused {
            self.editor_keys(ui, text_id, &marks, &mut memory)
        } else {
            memory.escaped = false;
            None
        };
        let page = (focused && self.multiline)
            .then(|| keys::take_page(ui, &mut memory))
            .flatten();
        let outcome = if focused && editable {
            self.typing_keys(ui, text_id, &mut memory)
        } else {
            keys::Outcome::default()
        };

        let tokens = self.tokens(ui, id);
        let width = self.frame_width(ui, &memory);

        let top_left = ui.cursor().min;
        let frame_slot = ui.painter().add(Shape::Noop);
        let mut y = top_left.y;
        let mut separators = Vec::new();
        if let Some(toolbar) = self.toolbar.take() {
            y += show_toolbar(
                ui,
                &theme,
                Rect::from_min_size(pos2(top_left.x, y), vec2(width, 28.0)),
                toolbar,
            );
            separators.push(y);
        }
        if memory.search.open {
            // `.ui-code-editor__search`: `padding: 4px 8px`, the surface fill, a rule under it.
            let rect = Rect::from_min_size(pos2(top_left.x, y), vec2(width, 32.0));
            ui.painter()
                .rect_filled(rect.shrink(1.0), egui::CornerRadius::ZERO, theme.surface());
            let mut row = ui.new_child(crate::common::row_in(rect.shrink2(vec2(8.0, 4.0))));
            let (found, replaced) = self.search_bar(&mut row, text_id, editable, &mut memory);
            reveal = found.or(reveal);
            search_replaced = replaced;
            y += (row.min_rect().height() + 8.0).max(32.0);
            separators.push(y);
        }

        let surface_height = if self.multiline {
            let dragged = memory.height.filter(|_| self.resize != CodeResize::None);
            dragged
                .or(self.height)
                .unwrap_or(metrics.surface_height)
                .max(72.0)
        } else {
            metrics.line + 2.0 * metrics.pad
        };
        let surface = Rect::from_min_size(pos2(top_left.x, y), vec2(width, surface_height));
        let gutter_width = if self.line_numbers && self.multiline {
            let breaks = self.value.matches('\n').count();
            metrics.gutter_width(self.first_line_number.saturating_add(breaks))
        } else {
            0.0
        };
        let code_rect = Rect::from_min_max(
            pos2(surface.left() + gutter_width, surface.top()),
            surface.max,
        );
        let behind = ui.painter().add(Shape::Noop);

        let (output, scroll_clip) = self.text_edit(
            ui,
            text_id,
            code_rect,
            &metrics,
            &theme,
            Plan {
                tokens: &tokens,
                window: memory.window.clone(),
                reveal: if let Some(page) = page {
                    Some(Reveal::Page(page))
                } else if outcome.changed {
                    Some(Reveal::Caret)
                } else {
                    reveal.map(Reveal::Range)
                },
            },
        );
        let galley = output.galley.clone();
        let galley_pos = output.galley_pos;
        let mut response = output.response.response.clone();
        if outcome.changed || search_replaced {
            response.mark_changed();
        }
        self.keep_lines(&mut response);

        // RC-CODE-EDITOR-1.11: after an edit the problems mark the text drawn, not the one before.
        if response.changed() {
            marks = self.marks(ui, id, egui::util::hash(self.value.as_str()));
        }

        let text_focused = response.has_focus();
        let selection = output
            .cursor_range
            .map(|range| byte_range(self.value, &range));

        // What the view shows: only the marks and matches there are worked out and drawn.
        let window = paint::visible_window(&galley, galley_pos, scroll_clip, self.value);
        let near = |range: &Range<usize>| {
            window
                .as_ref()
                .is_some_and(|window| range.start <= window.end && range.end >= window.start)
        };

        // Matching brackets, behind the text (RC-CODE-EDITOR-6.5).
        let mut behind_shapes = Vec::new();
        if text_focused
            && let Some(selection) = &selection
            && selection.is_empty()
            && let Some(pair) = brackets::bracket_pair(self.value, &tokens, selection.start)
        {
            behind_shapes.extend(bracket_shapes(
                self.value, &pair, &galley, galley_pos, &theme,
            ));
        }
        if memory.search.open {
            let matches = memory.search.matches(self.value);
            let shown: Vec<(usize, Range<usize>)> = matches
                .iter()
                .cloned()
                .enumerate()
                .filter(|(_, range)| near(range))
                .collect();
            behind_shapes.extend(match_shapes(
                self.value,
                &shown,
                memory.search.current,
                (&galley, galley_pos),
                &theme,
            ));
        }
        ui.painter()
            .with_clip_rect(scroll_clip)
            .set(behind, Shape::Vec(behind_shapes));
        // RC-CODE-EDITOR-3.4: the marked ranges, with a wavy underline in their severity's tone.
        let mark_painter = ui.painter().with_clip_rect(scroll_clip);
        for mark in marks.iter().filter(|mark| near(&mark.range)) {
            let chars = mark.chars.start..mark.chars.end.max(mark.chars.start + 1);
            for rect in crate::token_text::row_rects(&galley, &chars) {
                diagnostics::squiggle(
                    &mark_painter,
                    rect.translate(galley_pos.to_vec2()),
                    severity_color(&theme, mark.severity),
                );
            }
        }

        crate::common::reveal_focus_at(&response, surface);
        if gutter_width > 0.0 {
            let gutter = Rect::from_min_size(surface.min, vec2(gutter_width, surface.height()));
            let severities = diagnostics::line_severities(self.diagnostics, self.first_line_number);
            paint::gutter(
                ui,
                &theme,
                &metrics,
                gutter,
                (&galley, galley_pos),
                self.first_line_number,
                &|line| {
                    let severity = severities.get(&line)?;
                    Some(severity_color(&theme, *severity))
                },
            );
        }
        if self.multiline && !marks.is_empty() {
            paint::scroll_marks(ui, &theme, code_rect, &galley, &marks);
        }
        self.hover_tip(
            ui,
            id,
            &theme,
            (&response, &galley, galley_pos),
            &marks,
            &mut memory,
        );

        // RC-CODE-EDITOR-1.10: only the lines within a viewport above and below the visible ones
        // draw their tokens; the rest are plain runs, which lay out the same.
        if self.multiline && memory.window != window {
            memory.window = window;
            ui.ctx().request_repaint();
        }
        if response.changed() {
            // The text area's own edits draw their tokens next frame.
            ui.ctx().request_repaint();
        }

        // RC-CODE-EDITOR-1.8: the grip resizes the surface.
        let mut bottom = surface.bottom();
        if self.multiline && self.resize != CodeResize::None {
            self.resize_grip(ui, id, surface, (width, top_left.x), &mut memory);
        }
        if self.list_diagnostics && !self.diagnostics.is_empty() {
            separators.push(bottom);
            bottom = self.diagnostic_list(ui, &theme, pos2(top_left.x, bottom), width);
        }
        if !self.diagnostics.is_empty() {
            announcement(ui, id, pos2(top_left.x, bottom - 1.0), &memory.announcement);
        }

        let invalid = self.invalid
            || self
                .diagnostics
                .iter()
                .any(|diagnostic| diagnostic.severity == Severity::Error);
        let frame_rect = Rect::from_min_max(top_left, pos2(top_left.x + width, bottom));
        let mut shapes = control_frame_shapes(
            frame_rect,
            &theme,
            FrameState {
                status: ValidationStatus::invalid_if(invalid),
                read_only: self.read_only,
                disabled: !enabled,
                focused: text_focused,
                ..FrameState::default()
            },
        );
        for y in separators {
            shapes.push(Shape::line_segment(
                [pos2(frame_rect.left(), y), pos2(frame_rect.right(), y)],
                Stroke::new(1.0, theme.border()),
            ));
        }
        ui.painter().set(frame_slot, Shape::Vec(shapes));
        ui.allocate_rect(frame_rect, Sense::hover());

        describe_text(
            ui,
            text_id,
            self.label.as_deref(),
            (invalid, self.read_only, self.multiline),
        );

        if self.completes()
            && self.after_text_area(
                ui,
                id,
                text_id,
                (text_focused, response.changed()),
                (&galley, galley_pos, selection.as_ref()),
                &mut memory,
            )
        {
            memory.said.clear();
            response.mark_changed();
        }
        memory.hash = Some(egui::util::hash(self.value.as_str()));
        memory.store(ui, id);
        CodeEditorResponse {
            changed: response.changed(),
            response,
            submitted: outcome.submitted,
            selection,
        }
    }

    /// Takes the keys the focused, editable editor handles itself: the completion's, then the
    /// editing keys.
    fn typing_keys(&mut self, ui: &Ui, text_id: Id, memory: &mut Memory) -> keys::Outcome {
        let options = keys::Options {
            multiline: self.multiline,
            indent: if self.tab_characters {
                indent::Level::TAB
            } else {
                self.indent.into()
            },
            indent_with_tab: self.indent_with_tab,
            auto_close_brackets: self.auto_close_brackets,
            submits: self.submits,
        };
        let inserted = self.completes() && self.completion_keys(ui, text_id, memory);
        let mut outcome = keys::take_keys(ui, text_id, self.value, &options, memory);
        outcome.changed |= inserted;
        outcome
    }

    /// RC-CODE-EDITOR-1.7: in a single line, line breaks that arrived another way become spaces in
    /// place. A text of several lines keeps Control+Enter from a dialog around it (RC-DIALOG-6.1).
    fn keep_lines(&mut self, response: &mut egui::Response) {
        if self.multiline {
            crate::common::keys::note_lines(response);
        } else if self.value.contains('\n') {
            *self.value = self.value.replace('\n', " ");
            response.mark_changed();
        }
    }

    /// The editor's width: the one asked for or the room up to 420, at least 120; a multiline
    /// editor that resizes both ways keeps the width it was dragged to, at least 200 and at most
    /// the room, which gives it back when it grows (RC-CODE-EDITOR-1.8).
    fn frame_width(&self, ui: &Ui, memory: &Memory) -> f32 {
        let width = self
            .width
            .unwrap_or_else(|| ui.available_width().min(420.0))
            .max(120.0);
        match self.resize {
            CodeResize::Both if self.multiline => {
                let kept = memory.width.unwrap_or(width);
                kept.min(ui.available_width()).max(200.0)
            }
            CodeResize::Vertical | CodeResize::Both | CodeResize::None => width,
        }
    }

    /// The grip at the surface's corner that resizes it, down and with [`CodeResize::Both`] also
    /// across, within the room `left` leaves (RC-CODE-EDITOR-1.8).
    fn resize_grip(
        &self,
        ui: &Ui,
        id: Id,
        surface: Rect,
        (width, left): (f32, f32),
        memory: &mut Memory,
    ) {
        let grip = Rect::from_min_size(surface.max - vec2(12.0, 12.0), vec2(12.0, 12.0));
        let handle = ui.interact(grip, id.with("grip"), Sense::DRAG);
        let handle = crate::common::drag::primary(handle);
        let icon = if self.resize == CodeResize::Both {
            CursorIcon::ResizeNwSe
        } else {
            CursorIcon::ResizeVertical
        };
        let handle = handle.on_hover_cursor(icon);
        if handle.drag_started() {
            memory.grip_from = vec2(width, surface.height());
        }
        // From where the drag began, so past a limit and back the grip meets the pointer again.
        if handle.dragged()
            && let Some(travel) = crate::common::drag::travel(&handle)
        {
            let size = memory.grip_from + travel;
            memory.height = Some(size.y.max(72.0));
            if self.resize == CodeResize::Both {
                let room = ui.available_rect_before_wrap().right() - left;
                memory.width = Some(size.x.clamp(200.0, room.max(200.0)));
            }
        }
        let painter = ui.painter();
        let stroke = Stroke::new(1.0, Theme::of(ui).muted());
        for step in [4.0, 8.0] {
            painter.line_segment(
                [
                    pos2(grip.right() - 2.0 - step, grip.bottom() - 2.0),
                    pos2(grip.right() - 2.0, grip.bottom() - 2.0 - step),
                ],
                stroke,
            );
        }
    }

    /// The ranges the diagnostics mark, kept until they or the source (of this `hash`) change.
    fn marks(&self, ui: &Ui, id: Id, hash: u64) -> Arc<Vec<diagnostics::Mark>> {
        if self.diagnostics.is_empty() {
            return Arc::default();
        }
        let inputs = (hash, self.diagnostics, self.first_line_number);
        memory::memo(ui.ctx(), id.with("marks"), &inputs, || {
            Arc::new(diagnostics::marks(
                self.value,
                self.diagnostics,
                self.first_line_number,
            ))
        })
    }

    /// The source's tokens, kept until the source or what reads it changes. After an edit a
    /// preset or custom syntax reads again only around it (RC-CODE-EDITOR-1.2); a caller's
    /// tokenizer reads the whole source.
    fn tokens(&self, ui: &Ui, id: Id) -> Arc<Vec<CodeToken>> {
        let reader = match (self.tokenize, self.syntax, &self.language) {
            (None, Some(syntax), _) => Some(Reader::Syntax(syntax)),
            (None, None, Some(language)) => Reader::for_language(language),
            _ => None,
        };
        let mut hasher = DefaultHasher::new();
        self.language.hash(&mut hasher);
        self.syntax.map(std::ptr::from_ref).hash(&mut hasher);
        self.tokenize.is_some().hash(&mut hasher);
        let reads = hasher.finish();
        let slot = id.with("tokens");
        let kept: Option<KeptTokens> = memory::recall_drawn(ui.ctx(), slot);
        let source = self.value.as_str();
        if let Some(kept) = &kept
            && kept.reads == reads
            && kept.text.as_str() == source
        {
            return kept.tokens.clone();
        }
        let tokens = if let Some(tokenize) = self.tokenize {
            tokenize(source)
        } else if let Some(reader) = reader {
            match kept.filter(|kept| kept.reads == reads) {
                Some(kept) => {
                    let (changed, old_end) = changed_range(&kept.text, source);
                    retokenize(reader, &kept.tokens, old_end, source, changed)
                }
                None => tokenize_with(reader, source),
            }
        } else {
            Vec::new()
        };
        let tokens = Arc::new(tokens);
        let kept = KeptTokens {
            reads,
            text: Arc::new(source.to_owned()),
            tokens: tokens.clone(),
        };
        memory::keep_drawn(ui.ctx(), slot, kept);
        tokens
    }

    /// The text area, coloured by `tokens`, in a scrolling area for a multiline editor. Answers
    /// its output and the rectangle its text is clipped to.
    fn text_edit(
        &mut self,
        ui: &mut Ui,
        text_id: Id,
        rect: Rect,
        metrics: &Metrics,
        theme: &Theme,
        plan: Plan<'_>,
    ) -> (egui::text_edit::TextEditOutput, Rect) {
        let Plan {
            tokens,
            window,
            reveal,
        } = plan;
        let font = theme.mono(metrics.font_size);
        let colors = TokenColors::in_editor(theme, theme.text());
        let wrap = self.multiline && self.wrap == CodeWrap::Soft;
        let line = metrics.line;
        let tokens = tokens.clone();
        let mut layouter = move |ui: &Ui, text: &dyn egui::TextBuffer, wrap_width: f32| {
            let width = if wrap { wrap_width } else { f32::INFINITY };
            let text = text.as_str();
            // egui keeps the whole layout and that of each line while every frame asks for it, by
            // the scale and the font atlas: a frame without an edit lays nothing out again, and a
            // key lays out its own line (RC-CODE-EDITOR-1.10, 1.12).
            let job = paint::job(text, &tokens, window.clone(), &font, line, &colors, width);
            ui.fonts_mut(|fonts| fonts.layout_job(job))
        };
        let (pad, pad_inline) = (metrics.pad as i8, metrics.pad_inline as i8);
        // `padding: var(--ref-code-editor-pad) var(--ref-code-editor-pad-inline)`.
        let margin = Margin {
            left: pad_inline,
            right: pad_inline,
            top: pad,
            bottom: pad,
        };
        let placeholder = self.placeholder.clone().map(|text| {
            crate::common::rich(theme, text, theme.mono(metrics.font_size)).color(theme.muted())
        });
        let filter = egui::EventFilter {
            tab: false,
            horizontal_arrows: true,
            vertical_arrows: true,
            escape: true,
        };
        let font = theme.mono(metrics.font_size);
        let look = EditLook {
            text_id,
            margin,
            font,
            filter,
            rect,
            placeholder,
            enabled: ui.is_enabled(),
        };
        let mut child = ui.new_child(crate::common::column_in(rect));
        if !ui.is_enabled() {
            // `.ui-code-editor[data-disabled] .ui-code-editor__highlight { opacity }`.
            child.multiply_opacity(theme.disabled_opacity());
        }
        let before = crate::common::typing::before_edit(ui, text_id, self.value);
        if !self.multiline {
            let mut view;
            let text: &mut dyn egui::TextBuffer = if self.read_only {
                view = self.value.as_str();
                &mut view
            } else {
                &mut *self.value
            };
            let mut output = look
                .apply(TextEdit::singleline(text))
                .return_key(None)
                .layouter(&mut layouter)
                .show(&mut child);
            before.settle(&mut output.response.response, self.value);
            return (output, rect);
        }
        let scroll = if wrap {
            egui::ScrollArea::vertical()
        } else {
            egui::ScrollArea::both()
        }
        .id_salt(text_id.with("scroll"))
        .auto_shrink([false, false])
        .max_height(rect.height())
        .min_scrolled_height(rect.height());
        let read_only = self.read_only;
        let value = &mut *self.value;
        let shown = scroll.show(&mut child, |ui| {
            let mut view;
            let text: &mut dyn egui::TextBuffer = if read_only {
                view = value.as_str();
                &mut view
            } else {
                &mut *value
            };
            let mut output = look
                .apply(TextEdit::multiline(text))
                .desired_rows(1)
                .layouter(&mut layouter)
                .show(ui);
            // The scroll area follows a reveal asked for in the same frame.
            let chars = match reveal {
                Some(Reveal::Page(page)) => {
                    let room = rect.height() - margin.sum().y;
                    move_page(ui, text_id, &mut output, page, (line, room));
                    None
                }
                Some(Reveal::Caret) => output
                    .state
                    .cursor
                    .char_range()
                    .map(|range| range.primary.index.0..range.primary.index.0),
                Some(Reveal::Range(range)) => {
                    Some(byte_to_char(value, range.start)..byte_to_char(value, range.end))
                }
                None => None,
            };
            if let Some(chars) = chars {
                let start = output.galley.pos_from_cursor(CCursor::new(chars.start));
                let end = output.galley.pos_from_cursor(CCursor::new(chars.end));
                ui.scroll_to_rect(
                    start.union(end).translate(output.galley_pos.to_vec2()),
                    None,
                );
            }
            output
        });
        // A finger scrolls the page once the text shows whole, or to its end, the way it goes.
        if let Some(area) = ui.ctx().read_response(shown.id.with("area")) {
            let most = shown.content_size - shown.inner_rect.size();
            let at = shown.state.clamped_offset();
            let drag = area.drag_delta();
            let room = [0, 1].map(|axis| {
                if drag[axis] > 0.0 {
                    at[axis] > 0.5
                } else {
                    at[axis] < most[axis] - 0.5
                }
            });
            crate::finger::drag(ui, &area, room);
        }
        let mut output = shown.inner;
        before.settle(&mut output.response.response, self.value);
        (output, shown.inner_rect)
    }
}

/// The text area's look and keys, the same in every variant.
struct EditLook {
    text_id: Id,
    margin: Margin,
    font: egui::FontId,
    filter: egui::EventFilter,
    rect: Rect,
    placeholder: Option<egui::RichText>,
    enabled: bool,
}

impl EditLook {
    fn apply<'t>(&self, edit: TextEdit<'t>) -> TextEdit<'t> {
        let edit = edit
            .id(self.text_id)
            .frame(egui::Frame::NONE.inner_margin(self.margin))
            .font(self.font.clone())
            .event_filter(self.filter)
            .interactive(self.enabled)
            .desired_width(self.rect.width())
            .min_size(vec2(self.rect.width(), self.rect.height()));
        match &self.placeholder {
            Some(text) => edit.hint_text(text.clone()),
            None => edit,
        }
    }
}

/// The source metrics every layer shares, by size (`--ref-code-editor-*`).
pub(crate) struct Metrics {
    font_size: f32,
    pad: f32,
    pad_inline: f32,
    line: f32,
    char_width: f32,
    surface_height: f32,
}

impl Metrics {
    /// The line-number gutter's width for numbers up to `last` (`width: calc(3ch + 2 * pad)`,
    /// wider for more digits).
    fn gutter_width(&self, last: usize) -> f32 {
        let digits = last.to_string().len().max(3);
        digits as f32 * self.char_width + 2.0 * self.pad
    }

    fn of(theme: &Theme, size: Size) -> Self {
        let tokens = theme.tokens;
        // `--ref-code-editor-font / -pad / -line` and the surface's starting `height`.
        let (font_size, pad, line, surface_height) = match size {
            Size::Sm | Size::Xs => (tokens.font_size_sm, 6.0, 16.0, 120.0),
            Size::Lg => (tokens.font_size, 10.0, 20.0, 280.0),
            Size::Md => (tokens.font_size_md, 8.0, 18.0, 180.0),
        };
        // Monospace digits are all one width: `1ch` is a zero's advance, about 0.6 of the size.
        let char_width = font_size * 0.6;
        Self {
            font_size,
            pad,
            pad_inline: pad,
            line,
            char_width,
            surface_height,
        }
    }

    /// `.ui-expression-field .ui-code-editor[data-single-line]`: the size's type at `1.4em`,
    /// `padding: calc((var(--ref-control-height) - 2px - 1.4em) / 2) 8px` inside a 1 px border,
    /// in whole pixels.
    fn of_control(theme: &Theme, size: Size) -> Self {
        let height = size.control_height(theme.tokens);
        let font_size = size.font_size(theme.tokens);
        let pad = ((height - 1.4 * font_size) / 2.0).round();
        Self {
            font_size,
            pad,
            pad_inline: 8.0,
            line: height - 2.0 * pad,
            char_width: font_size * 0.6,
            surface_height: height,
        }
    }
}

/// What the text area lays out and draws this frame.
struct Plan<'a> {
    tokens: &'a Arc<Vec<CodeToken>>,
    /// The bytes whose tokens are drawn.
    window: Option<Range<usize>>,
    /// What to scroll into view.
    reveal: Option<Reveal>,
}

/// What the text area scrolls into view.
enum Reveal {
    /// The caret, after an edit.
    Caret,
    /// A range of bytes: a problem F8 selected or a match.
    Range(Range<usize>),
    /// The caret once it has moved by a page, the view with it.
    Page(keys::Page),
}

/// Moves the caret of a text area drawn this frame by the lines that fit in `room` less one, and
/// scrolls as far (RC-CODE-EDITOR-6.7).
fn move_page(
    ui: &Ui,
    text_id: Id,
    output: &mut egui::text_edit::TextEditOutput,
    page: keys::Page,
    (line, room): (f32, f32),
) {
    let Some(from) = output.state.cursor.char_range() else {
        return;
    };
    let lines = ((room / line).floor() - 1.0).max(1.0);
    let travel = vec2(0.0, if page.down { lines } else { -lines } * line);
    let caret = output.galley.pos_from_cursor(from.primary);
    let column = from.h_pos.unwrap_or(caret.center().x);
    let to = output
        .galley
        .cursor_from_pos(vec2(column, caret.center().y) + travel);
    let range = CCursorRange {
        primary: to,
        secondary: if page.selects { from.secondary } else { to },
        h_pos: Some(column),
    };
    output.state.cursor.set_char_range(Some(range));
    output.state.clone().store(ui.ctx(), text_id);
    output.cursor_range = Some(range);
    // The view goes as far as the caret; a caret out of view comes back into it.
    let moved = output.galley.pos_from_cursor(to);
    let moved = moved.translate(output.galley_pos.to_vec2());
    let view = Rect::from_x_y_ranges(moved.x_range(), ui.clip_rect().y_range()).translate(travel);
    ui.scroll_to_rect(
        if view.y_range().contains(moved.center().y) {
            view
        } else {
            moved
        },
        None,
    );
    ui.ctx().request_repaint();
}

/// The hover tip: where it points, whether F8 pinned it, and when an unpinned tip goes.
#[derive(Clone, Copy, Debug)]
struct Tip {
    offset: usize,
    pinned: bool,
    hide_at: Option<f64>,
}

/// The tone of a problem: `--ui-color-danger` for errors, `--ui-color-warning` for warnings.
fn severity_color(theme: &Theme, severity: Severity) -> egui::Color32 {
    match severity {
        Severity::Error => theme.tokens.danger.color(),
        Severity::Warning => theme.tokens.warning.color(),
    }
}

/// What an editor keeps between frames.
#[derive(Clone, Debug, Default)]
pub(crate) struct Memory {
    /// The source as the editor last left it, to notice a replacement from outside.
    hash: Option<u64>,
    /// The closers the editor inserted, as distances from the end of the source.
    closers: Vec<usize>,
    /// Escape was the last key: Tab moves focus as usual.
    escaped: bool,
    /// An input method composition is open.
    composing: bool,
    /// The bytes whose tokens are drawn; all of them before the editor has been laid out.
    window: Option<Range<usize>>,
    /// The find row.
    search: search::SearchMemory,
    /// The completion list and snippet fields.
    completion: complete::CompletionMemory,
    /// The hover tip, and where it was drawn last frame.
    tip: Option<Tip>,
    tip_rect: Option<Rect>,
    /// What the caller's hover content said of the characters under the pointer and the tip.
    said: Vec<(usize, Option<String>)>,
    /// The last problem F8 read out.
    announcement: String,
    /// The reader's resized height and width.
    height: Option<f32>,
    width: Option<f32>,
    /// The surface's size when the drag of its grip began.
    grip_from: egui::Vec2,
}

impl Memory {
    /// Forgets what pointed into a source replaced from outside (of another `hash`): the closers
    /// the editor inserted, the tip, the snippet fields and the undo steps (RC-CODE-EDITOR-1.11).
    fn follow_source(&mut self, ui: &Ui, text_id: Id, hash: u64) {
        if self.hash == Some(hash) {
            return;
        }
        self.closers.clear();
        if self.hash.is_some() {
            crate::common::typing::forget_undo(ui.ctx(), text_id);
        }
        self.tip = None;
        self.said.clear();
        self.completion.snippet = None;
    }

    fn load(ui: &Ui, id: Id) -> Self {
        memory::recall_settled(ui.ctx(), id.with("memory")).unwrap_or_default()
    }

    fn store(self, ui: &Ui, id: Id) {
        // Only the reader's size and find row outlive an editor out of view (RC-CODE-EDITOR-1.13).
        let settled = self.height.is_none()
            && self.width.is_none()
            && !self.search.open
            && self.search.query.is_empty()
            && self.search.replacement.is_empty();
        memory::keep_settled(ui.ctx(), id.with("memory"), self, settled);
    }
}

/// The tokens an editor read, with the text and the reader they belong to.
#[derive(Clone)]
struct KeptTokens {
    reads: u64,
    text: Arc<String>,
    tokens: Arc<Vec<CodeToken>>,
}

/// Selects `selection` (bytes of `text`) in the text area `text_id`, recording the text before
/// and after for its undo.
pub(crate) fn apply_edit(ui: &Ui, text_id: Id, text: &mut String, edit: &indent::Edit) {
    let mut state = TextEditState::load(ui.ctx(), text_id).unwrap_or_default();
    let mut undoer = state.undoer();
    if let Some(before) = state.cursor.char_range() {
        undoer.add_undo(&(before, text.clone()));
    }
    edit.apply(text);
    let after = CCursorRange::two(
        CCursor::new(byte_to_char(text, edit.selection.start)),
        CCursor::new(byte_to_char(text, edit.selection.end)),
    );
    state.cursor.set_char_range(Some(after));
    undoer.add_undo(&(after, text.clone()));
    state.set_undoer(undoer);
    state.store(ui.ctx(), text_id);
}

/// Adds a box for each row `chars` covers of a galley at `galley_pos`: its fill, then its outline.
fn push_boxes(
    shapes: &mut Vec<Shape>,
    (galley, galley_pos): (&egui::Galley, egui::Pos2),
    chars: &Range<usize>,
    corner: egui::CornerRadius,
    (fill, outline): (egui::Color32, Option<egui::Color32>),
) {
    for rect in crate::token_text::row_rects(galley, chars) {
        let rect = rect.translate(galley_pos.to_vec2());
        shapes.push(Shape::rect_filled(rect, corner, fill));
        shapes.extend(outline.map(|outline| {
            let stroke = Stroke::new(1.0, outline);
            Shape::rect_stroke(rect, corner, stroke, egui::StrokeKind::Outside)
        }));
    }
}

/// The fills and outlines of a bracket and its partner, in the danger tone while it has none
/// (RC-CODE-EDITOR-6.5).
fn bracket_shapes(
    source: &str,
    pair: &brackets::BracketPair,
    galley: &egui::Galley,
    galley_pos: egui::Pos2,
    theme: &Theme,
) -> Vec<Shape> {
    let unmatched = pair.partner.is_none();
    let (fill, outline) = if unmatched {
        (
            Theme::mix(
                egui::Color32::TRANSPARENT,
                theme.tokens.danger.color(),
                theme.tokens.tint,
            ),
            theme.tokens.danger.color(),
        )
    } else {
        (theme.selected(), theme.border_strong())
    };
    let corner = rusty_theme::radius(theme.tokens.radius_xs);
    let mut shapes = Vec::new();
    for range in std::iter::once(pair.at.clone()).chain(pair.partner.clone()) {
        let chars = byte_to_char(source, range.start)..byte_to_char(source, range.end);
        let look = (fill, Some(outline));
        push_boxes(&mut shapes, (galley, galley_pos), &chars, corner, look);
    }
    shapes
}

/// The search matches near the view, by their index among all (`.ui-code-editor__match`), the
/// current one with a warning outline.
fn match_shapes(
    source: &str,
    shown: &[(usize, Range<usize>)],
    current: Option<usize>,
    placed: (&egui::Galley, egui::Pos2),
    theme: &Theme,
) -> Vec<Shape> {
    let corner = rusty_theme::radius(theme.tokens.radius_xs);
    let mut shapes = Vec::new();
    // The matches come in order, so each is counted from the one before.
    let (mut at, mut counted) = (0, 0);
    for (index, range) in shown {
        let is_current = current == Some(*index);
        counted += str_part(source, at..range.start).chars().count();
        at = range.start;
        let length = str_part(source, range.clone()).chars().count();
        let fill = if is_current {
            theme.tokens.highlight_current.color()
        } else {
            theme.tokens.highlight.color()
        };
        let outline = is_current.then(|| theme.tokens.warning.color());
        let chars = counted..counted + length;
        push_boxes(&mut shapes, placed, &chars, corner, (fill, outline));
    }
    shapes
}

/// Shows the toolbar in `rect` (`.ui-code-editor__toolbar`: `min-height: 28px; padding: 2px 8px;
/// gap: 8px`, a rule under it, muted small type). Gives the height it takes.
fn show_toolbar(ui: &mut Ui, theme: &Theme, rect: Rect, toolbar: Toolbar<'_>) -> f32 {
    let mut row = ui.new_child(crate::common::row_in(rect.shrink2(vec2(8.0, 2.0))));
    row.spacing_mut().item_spacing.x = 8.0;
    row.style_mut().override_text_style = None;
    row.visuals_mut().override_text_color = Some(theme.muted());
    let small = theme.font(theme.tokens.font_size_sm, rusty_theme::Weight::Regular);
    row.style_mut().override_font_id = Some(small);
    toolbar(&mut row);
    (row.min_rect().height() + 4.0).max(28.0)
}

/// Names the text area to assistive technology: its label, invalid and read-only states, and a
/// single line as a text input.
fn describe_text(
    ui: &Ui,
    text_id: Id,
    label: Option<&str>,
    (invalid, read_only, multiline): (bool, bool, bool),
) {
    accesskit_node(ui.ctx(), text_id, &mut |node| {
        if let Some(label) = label {
            node.set_label(label);
        }
        if invalid {
            node.set_invalid(accesskit::Invalid::True);
        }
        if read_only {
            node.set_read_only();
        }
        if !multiline {
            node.set_role(accesskit::Role::TextInput);
        }
    });
}

/// `.ui-code-editor__announcement`: a polite status at `at` that reads a problem out.
fn announcement(ui: &Ui, id: Id, at: egui::Pos2, text: &str) {
    let status = ui.interact(
        Rect::from_min_size(at, vec2(1.0, 1.0)),
        id.with("announcement"),
        Sense::hover(),
    );
    status.describe(&|| egui::WidgetInfo::labeled(egui::Role::Status, true, text));
    crate::common::live_region(
        ui,
        status.id,
        accesskit::Role::Status,
        accesskit::Live::Polite,
    );
}

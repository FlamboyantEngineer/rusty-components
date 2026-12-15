//! Code editor: source text in an egui `TextEdit` coloured by the code editor presets, with a
//! gutter of line numbers, indentation keys, bracket pairs and matching brackets
//! (`specs/CODE-EDITOR.md`, after ui-components' `CodeEditor` surface).

mod brackets;
mod edit;
mod keys;
mod paint;

use std::{
    hash::{DefaultHasher, Hash, Hasher},
    ops::Range,
    sync::Arc,
};

use egui::{
    Align, CursorIcon, Galley, Id, IdSalt, Layout, Margin, Rect, Sense, Shape, Stroke, TextEdit,
    Ui, UiBuilder, accesskit, pos2,
    text::{CCursor, CCursorRange, LayoutJob},
    text_edit::TextEditState,
    vec2,
};
use rusty_theme::{Size, Theme};

use crate::{
    CodeSyntax, CodeToken,
    code_syntax::{Reader, retokenize, tokenize_with},
    field::{FrameState, ValidationStatus, control_frame_shapes},
};

pub(crate) use edit::{byte_to_char, char_to_byte};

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
    indent_with_tab: bool,
    auto_close_brackets: bool,
    submits: bool,
    width: Option<f32>,
    toolbar: Option<Toolbar<'a>>,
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
            indent_with_tab: false,
            auto_close_brackets: false,
            submits: false,
            width: None,
            toolbar: None,
        }
    }

    /// Names the editor's kept state (caret, scroll, size); its label, else its place, by default.
    pub fn id_salt(mut self, id_salt: impl Hash + std::fmt::Debug) -> Self {
        self.id_salt = Some(IdSalt::new(id_salt));
        self
    }

    /// The name assistive technology reads for the text area (`aria-label`).
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// Muted text shown while the source is empty.
    pub fn placeholder(mut self, placeholder: impl Into<String>) -> Self {
        self.placeholder = Some(placeholder.into());
        self
    }

    /// The preset that colours the source (RC-CODE-EDITOR-12.1): `json`, `javascript`,
    /// `typescript`, `html`, `css`, `sql`, `python`, `java`, `markdown`, `c`, `cpp`, `yaml`, `xml`,
    /// `shell` or their short names; plain text otherwise.
    pub fn language(mut self, language: impl Into<String>) -> Self {
        self.language = Some(language.into());
        self
    }

    /// Custom ordered rules in place of a preset (`syntax`).
    pub fn syntax(mut self, syntax: &'a CodeSyntax) -> Self {
        self.syntax = Some(syntax);
        self
    }

    /// The caller's tokenizer, run over the whole source on each change, in place of the syntax
    /// and the language (`tokenize`).
    pub fn tokenize(mut self, tokenize: CodeTokenizer<'a>) -> Self {
        self.tokenize = Some(tokenize);
        self
    }

    /// The type size and starting height (RC-CODE-EDITOR-1.4).
    pub fn size(mut self, size: Size) -> Self {
        self.size = size;
        self
    }

    /// Whether long lines wrap (RC-CODE-EDITOR-1.4).
    pub fn wrap(mut self, wrap: CodeWrap) -> Self {
        self.wrap = wrap;
        self
    }

    /// Which way the reader may resize the editor (RC-CODE-EDITOR-1.8).
    pub fn resize(mut self, resize: CodeResize) -> Self {
        self.resize = resize;
        self
    }

    /// Draws a gutter of line numbers (RC-CODE-EDITOR-2.1).
    pub fn line_numbers(mut self, on: bool) -> Self {
        self.line_numbers = on;
        self
    }

    /// The number of the first line, for an excerpt (RC-CODE-EDITOR-2.3).
    pub fn first_line_number(mut self, first: usize) -> Self {
        self.first_line_number = first;
        self
    }

    /// Keeps the source on one line (RC-CODE-EDITOR-1.7); multiline by default.
    pub fn multiline(mut self, multiline: bool) -> Self {
        self.multiline = multiline;
        self
    }

    /// Keeps the source selectable but refuses edits (RC-CODE-EDITOR-1.6).
    pub fn read_only(mut self, read_only: bool) -> Self {
        self.read_only = read_only;
        self
    }

    /// Disables the editor (RC-CODE-EDITOR-1.6). `ui.add_enabled_ui` does the same.
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// Marks the editor invalid (RC-CODE-EDITOR-3.2).
    pub fn invalid(mut self, invalid: bool) -> Self {
        self.invalid = invalid;
        self
    }

    /// Spaces per indentation level, 2 by default (RC-CODE-EDITOR-6.2).
    pub fn indent(mut self, spaces: usize) -> Self {
        self.indent = spaces.clamp(1, 10);
        self
    }

    /// Tab and Shift+Tab indent rather than move focus (RC-CODE-EDITOR-6.3).
    pub fn indent_with_tab(mut self, on: bool) -> Self {
        self.indent_with_tab = on;
        self
    }

    /// Typed brackets and quotes get their partner (RC-CODE-EDITOR-6.4).
    pub fn auto_close_brackets(mut self, on: bool) -> Self {
        self.auto_close_brackets = on;
        self
    }

    /// Reports the source as submitted on Enter (single line) or Ctrl+Enter (multiline)
    /// (RC-CODE-EDITOR-1.9).
    pub fn submits(mut self, on: bool) -> Self {
        self.submits = on;
        self
    }

    /// The width; the available width, at most 420 points, by default.
    pub fn width(mut self, width: f32) -> Self {
        self.width = Some(width);
        self
    }

    /// A row above the source for the caller's label, counts and tools (RC-CODE-EDITOR-1.5).
    pub fn toolbar(mut self, toolbar: impl FnOnce(&mut Ui) + 'a) -> Self {
        self.toolbar = Some(Box::new(toolbar));
        self
    }

    /// Shows the editor.
    pub fn show(self, ui: &mut Ui) -> CodeEditorResponse {
        let enabled = self.enabled && ui.is_enabled();
        ui.add_enabled_ui(enabled, |ui| self.show_inner(ui, enabled))
            .inner
    }

    fn show_inner(mut self, ui: &mut Ui, enabled: bool) -> CodeEditorResponse {
        let theme = Theme::of(ui);
        let id = match (&self.id_salt, &self.label) {
            (Some(salt), _) => ui.make_persistent_id(salt),
            (None, Some(label)) => ui.make_persistent_id(("code-editor", label)),
            (None, None) => ui.next_auto_id(),
        };
        let text_id = id.with("input");
        let metrics = Metrics::of(&theme, self.size);
        let editable = enabled && !self.read_only;

        // RC-CODE-EDITOR-1.1: imported CRLF and CR read as LF; that alone reports no edit.
        if self.value.contains('\r') {
            *self.value = edit::normalize_line_breaks(self.value);
        }
        let mut memory = Memory::load(ui, id);
        let hash = hash_of(self.value.as_str());
        if memory.hash != Some(hash) {
            // Replaced from outside: the closers the editor inserted are forgotten.
            memory.closers.clear();
        }

        let focused = ui.memory(|m| m.has_focus(text_id));
        if !focused {
            memory.escaped = false;
        }
        let mut outcome = keys::Outcome::default();
        if focused && editable {
            let options = keys::Options {
                multiline: self.multiline,
                indent: self.indent,
                indent_with_tab: self.indent_with_tab,
                auto_close_brackets: self.auto_close_brackets,
                submits: self.submits,
            };
            outcome = keys::take_keys(ui, text_id, self.value, &options, &mut memory);
        }

        let tokens = self.tokens(ui, id);
        let width = self
            .width
            .unwrap_or_else(|| ui.available_width().min(420.0))
            .max(120.0);
        let width = match self.resize {
            CodeResize::Both if self.multiline => memory.width.unwrap_or(width).max(200.0),
            _ => width,
        };

        let top_left = ui.cursor().min;
        let frame_slot = ui.painter().add(Shape::Noop);
        let mut y = top_left.y;
        let mut separators = Vec::new();
        if let Some(toolbar) = self.toolbar.take() {
            // `.ui-code-editor__toolbar`: `min-height: 28px; padding: 2px 8px; gap: 8px`, a rule
            // under it, muted small type.
            let rect = Rect::from_min_size(pos2(top_left.x, y), vec2(width, 28.0));
            let mut row = ui.new_child(
                UiBuilder::new()
                    .max_rect(rect.shrink2(vec2(8.0, 2.0)))
                    .layout(Layout::left_to_right(Align::Center)),
            );
            row.spacing_mut().item_spacing.x = 8.0;
            row.style_mut().override_text_style = None;
            row.visuals_mut().override_text_color = Some(theme.muted());
            toolbar(&mut row);
            let height = (row.min_rect().height() + 4.0).max(28.0);
            y += height;
            separators.push(y);
        }

        let surface_height = if self.multiline {
            memory.height.unwrap_or(metrics.surface_height).max(72.0)
        } else {
            metrics.line + 2.0 * metrics.pad
        };
        let surface = Rect::from_min_size(pos2(top_left.x, y), vec2(width, surface_height));
        let gutter_width = if self.line_numbers && self.multiline {
            let digits = (self.first_line_number + self.value.matches('\n').count())
                .to_string()
                .len()
                .max(3);
            // `width: calc(3ch + 2 * pad)`, wider for more digits.
            digits as f32 * metrics.char_width + 2.0 * metrics.pad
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
            (&tokens, memory.window.clone()),
        );
        let galley = output.galley.clone();
        let galley_pos = output.galley_pos;
        let mut response = output.response.response.clone();
        if outcome.changed {
            response.mark_changed();
            scroll_to_caret(ui, &output);
        }
        if !self.multiline && self.value.contains('\n') {
            // RC-CODE-EDITOR-1.7: line breaks that arrived another way become spaces in place.
            *self.value = self.value.replace('\n', " ");
            response.mark_changed();
        }

        let text_focused = response.has_focus();
        let selection = output.cursor_range.map(|range| {
            let [start, end] = range.sorted_cursors();
            char_to_byte(self.value, start.index.0)..char_to_byte(self.value, end.index.0)
        });

        // Matching brackets, behind the text (RC-CODE-EDITOR-6.5).
        let mut behind_shapes = Vec::new();
        if text_focused
            && let Some(selection) = &selection
            && selection.is_empty()
            && let Some(pair) = brackets::bracket_pair(self.value, &tokens, selection.start)
        {
            let source = self.value.as_str();
            let unmatched = pair.partner.is_none();
            for range in std::iter::once(pair.at).chain(pair.partner) {
                let chars = byte_to_char(source, range.start)..byte_to_char(source, range.end);
                for rect in paint::range_rects(&galley, chars) {
                    let rect = rect.translate(galley_pos.to_vec2());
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
                    behind_shapes.push(Shape::rect_filled(rect, corner, fill));
                    behind_shapes.push(Shape::rect_stroke(
                        rect,
                        corner,
                        Stroke::new(1.0, outline),
                        egui::StrokeKind::Outside,
                    ));
                }
            }
        }
        ui.painter()
            .with_clip_rect(scroll_clip)
            .set(behind, Shape::Vec(behind_shapes));

        if gutter_width > 0.0 {
            let gutter = Rect::from_min_size(surface.min, vec2(gutter_width, surface.height()));
            paint::gutter(
                ui,
                &theme,
                &metrics,
                gutter,
                &galley,
                galley_pos,
                self.first_line_number,
            );
        }

        // RC-CODE-EDITOR-1.10: only the lines within a viewport above and below the visible ones
        // draw their tokens; the rest are plain runs, which lay out the same.
        if self.multiline {
            let window = paint::visible_window(&galley, galley_pos, scroll_clip, self.value);
            if memory.window != window {
                memory.window = window;
                ui.ctx().request_repaint();
            }
        }
        if response.changed() {
            // The text area's own edits draw their tokens next frame.
            ui.ctx().request_repaint();
        }

        // RC-CODE-EDITOR-1.8: the grip resizes the surface.
        let mut bottom = surface.bottom();
        if self.multiline && self.resize != CodeResize::None {
            let grip = Rect::from_min_size(surface.max - vec2(12.0, 12.0), vec2(12.0, 12.0));
            let handle = ui.interact(grip, id.with("grip"), Sense::DRAG);
            let icon = if self.resize == CodeResize::Both {
                CursorIcon::ResizeNwSe
            } else {
                CursorIcon::ResizeVertical
            };
            let handle = handle.on_hover_cursor(icon);
            if handle.dragged() {
                let delta = handle.drag_delta();
                memory.height = Some((surface_height + delta.y).max(72.0));
                if self.resize == CodeResize::Both {
                    let room = ui.available_rect_before_wrap().right() - top_left.x;
                    memory.width = Some((width + delta.x).clamp(200.0, room.max(200.0)));
                }
            }
            let painter = ui.painter();
            let stroke = Stroke::new(1.0, theme.muted());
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
        bottom = bottom.max(surface.bottom());

        let frame_rect = Rect::from_min_max(top_left, pos2(top_left.x + width, bottom));
        let mut shapes = control_frame_shapes(
            frame_rect,
            &theme,
            FrameState {
                status: if self.invalid {
                    ValidationStatus::Invalid
                } else {
                    ValidationStatus::Valid
                },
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

        let label = self.label.clone();
        let invalid = self.invalid;
        let read_only = self.read_only;
        let multiline = self.multiline;
        ui.ctx().accesskit_node_builder(text_id, |node| {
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

        memory.hash = Some(hash_of(self.value.as_str()));
        memory.store(ui, id);
        CodeEditorResponse {
            changed: response.changed(),
            response,
            submitted: outcome.submitted,
            selection,
        }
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
        let kept = ui.data(|d| d.get_temp::<KeptTokens>(slot));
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
        ui.data_mut(|d| {
            d.insert_temp(
                slot,
                KeptTokens {
                    reads,
                    text: Arc::new(source.to_owned()),
                    tokens: tokens.clone(),
                },
            );
        });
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
        (tokens, window): (&Arc<Vec<CodeToken>>, Option<Range<usize>>),
    ) -> (egui::text_edit::TextEditOutput, Rect) {
        let font = theme.mono(metrics.font_size);
        let color = if ui.is_enabled() {
            theme.text()
        } else {
            theme.disabled(theme.text())
        };
        let colors = paint::TokenColors::of(theme, color);
        let wrap = self.multiline && self.wrap == CodeWrap::Soft;
        let line = metrics.line;
        let tokens = tokens.clone();
        let slot = text_id.with("galley");
        let mut layouter = move |ui: &Ui, text: &dyn egui::TextBuffer, wrap_width: f32| {
            let width = if wrap { wrap_width } else { f32::INFINITY };
            let text = text.as_str();
            // The galley is kept until the text, its tokens, the drawn window or the look
            // change, so a frame without an edit lays nothing out again.
            let mut hasher = DefaultHasher::new();
            (
                text,
                Arc::as_ptr(&tokens),
                &window,
                width.to_bits(),
                &font,
                &colors,
            )
                .hash(&mut hasher);
            let key = hasher.finish();
            if let Some((kept, galley)) = ui.data(|d| d.get_temp::<(u64, Arc<Galley>)>(slot))
                && kept == key
            {
                return galley;
            }
            let job: LayoutJob =
                paint::job(text, &tokens, window.clone(), &font, line, &colors, width);
            let galley = ui.fonts_mut(|fonts| fonts.layout_job(job));
            ui.data_mut(|d| d.insert_temp(slot, (key, galley.clone())));
            galley
        };
        let pad = metrics.pad as i8;
        // `padding: var(--ref-code-editor-pad) var(--ref-code-editor-pad-inline)`.
        let margin = Margin {
            left: pad,
            right: pad,
            top: pad,
            bottom: pad,
        };
        let placeholder = self.placeholder.clone().map(|text| {
            egui::RichText::new(text)
                .font(theme.mono(metrics.font_size))
                .color(theme.muted())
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
        };
        let mut child = ui.new_child(
            UiBuilder::new()
                .max_rect(rect)
                .layout(Layout::top_down(Align::Min)),
        );
        if !self.multiline {
            let output = if self.read_only {
                let mut view = self.value.as_str();
                look.apply(TextEdit::singleline(&mut view))
                    .return_key(None)
                    .layouter(&mut layouter)
                    .show(&mut child)
            } else {
                look.apply(TextEdit::singleline(self.value))
                    .return_key(None)
                    .layouter(&mut layouter)
                    .show(&mut child)
            };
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
            if read_only {
                let mut view = value.as_str();
                look.apply(TextEdit::multiline(&mut view))
                    .desired_rows(1)
                    .layouter(&mut layouter)
                    .show(ui)
            } else {
                look.apply(TextEdit::multiline(value))
                    .desired_rows(1)
                    .layouter(&mut layouter)
                    .show(ui)
            }
        });
        (shown.inner, shown.inner_rect)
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
}

impl EditLook {
    fn apply<'t>(&self, edit: TextEdit<'t>) -> TextEdit<'t> {
        let edit = edit
            .id(self.text_id)
            .frame(egui::Frame::NONE.inner_margin(self.margin))
            .font(self.font.clone())
            .event_filter(self.filter)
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
    line: f32,
    char_width: f32,
    surface_height: f32,
}

impl Metrics {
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
            line,
            char_width,
            surface_height,
        }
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
    /// The reader's resized height and width.
    height: Option<f32>,
    width: Option<f32>,
}

impl Memory {
    fn load(ui: &Ui, id: Id) -> Self {
        ui.data(|d| d.get_temp::<Self>(id.with("memory")))
            .unwrap_or_default()
    }

    fn store(self, ui: &Ui, id: Id) {
        ui.data_mut(|d| d.insert_temp(id.with("memory"), self));
    }
}

/// The tokens an editor read, with the text and the reader they belong to.
#[derive(Clone)]
struct KeptTokens {
    reads: u64,
    text: Arc<String>,
    tokens: Arc<Vec<CodeToken>>,
}

/// Where `new` differs from `old`: the changed bytes of `new`, and where they end in `old`.
fn changed_range(old: &str, new: &str) -> (Range<usize>, usize) {
    let mut prefix = old
        .bytes()
        .zip(new.bytes())
        .take_while(|(a, b)| a == b)
        .count();
    while !new.is_char_boundary(prefix) || !old.is_char_boundary(prefix) {
        prefix -= 1;
    }
    let room = old.len().min(new.len()) - prefix;
    let mut suffix = old
        .bytes()
        .rev()
        .zip(new.bytes().rev())
        .take(room)
        .take_while(|(a, b)| a == b)
        .count();
    while !new.is_char_boundary(new.len() - suffix) || !old.is_char_boundary(old.len() - suffix) {
        suffix -= 1;
    }
    (prefix..new.len() - suffix, old.len() - suffix)
}

fn hash_of(text: &str) -> u64 {
    let mut hasher = DefaultHasher::new();
    text.hash(&mut hasher);
    hasher.finish()
}

/// Selects `selection` (bytes of `text`) in the text area `text_id`, recording the text before
/// and after for its undo.
pub(crate) fn apply_edit(ui: &Ui, text_id: Id, text: &mut String, edit: &alumina_code::Edit) {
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

/// Scrolls the caret into view after an edit the text area did not make itself.
fn scroll_to_caret(ui: &Ui, output: &egui::text_edit::TextEditOutput) {
    let galley: &Arc<Galley> = &output.galley;
    let Some(range) = output.state.cursor.char_range() else {
        return;
    };
    let rect = galley
        .pos_from_cursor(range.primary)
        .translate(output.galley_pos.to_vec2());
    ui.scroll_to_rect(rect, None);
}

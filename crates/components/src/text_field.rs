//! Input and text field: free text on one line or several (`specs/TEXT-FIELD.md`, after
//! ui-components' `Input` and `TextField`).

use std::fmt;

use egui::{
    Align, Frame, Id, IdSalt, Key, Layout, Margin, Rect, Response, RichText, Role, Sense, Shape,
    TextEdit, Ui, UiBuilder, Widget, WidgetInfo, pos2, vec2,
};
use rusty_theme::{Flavor, Size, Theme, Weight};

use crate::{
    Button, Glyph, Variant,
    common::focus_visible,
    common::keys::{CommitKeys, CommitRule, commit_keys},
    field::{
        FieldContext, FieldReport, FrameState, Issue, Validation, ValidationStatus, Validity,
        control_frame_shapes,
    },
    field_value::{FieldOptions, field_option_setters},
    strings,
};

/// The kind of text a single-line field takes (`type` in ui-components).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum TextFieldType {
    /// Any text: the default.
    #[default]
    Text,
    /// One email address, checked when not empty (RC-TEXT-FIELD-2.3).
    Email,
    /// Masked text: drawn as dots, never copied, cut or named to assistive technology.
    Password,
    /// A query.
    Search,
    /// A telephone number; what it means is the host's to check.
    Tel,
    /// An absolute URL, checked when not empty (RC-TEXT-FIELD-2.3).
    Url,
}

/// What the text box inside an input or a text field is given.
pub(crate) struct TextBox<'b> {
    pub control_id: Id,
    pub size: Size,
    pub placeholder: Option<&'b str>,
    pub masked: bool,
    pub multiline: bool,
    pub min_rows: usize,
    pub max_rows: Option<usize>,
    /// A multiline box takes its height from its rows, without the 64 px minimum
    /// (`data-autosize`).
    pub autosize: bool,
    pub read_only: bool,
    /// Draws the reference ring on any focus, as a field's input does, rather than only on
    /// keyboard focus, as a plain input does.
    pub ring_on_focus: bool,
    pub frame: FrameState,
    /// Colors runs of the text, as a code editor highlights its source.
    pub highlight: Option<Highlight<'b>>,
    /// Sets the text in the monospace face, as code (a merge conflict's editor).
    pub mono: bool,
    /// Draws tokens of the text as pills (a comment composer's mentions).
    pub tokens: Option<TokenBox<'b>>,
}

/// The tokens a text box draws as pills, and how.
#[derive(Clone, Copy)]
pub(crate) struct TokenBox<'t> {
    pub tokens: &'t [crate::token_text::Token],
    pub look: &'t crate::token_text::TokenLook,
}

/// Colors runs of a text box's text: byte ranges and their colors, in order.
pub(crate) type Highlight<'h> = &'h dyn Fn(&str) -> Vec<(std::ops::Range<usize>, egui::Color32)>;

/// Lays a highlighted text out: the box's type and color, with the highlighted runs colored.
fn highlighted_job(
    text: &str,
    font: &egui::FontId,
    color: egui::Color32,
    runs: &[(std::ops::Range<usize>, egui::Color32)],
    wrap_width: f32,
) -> egui::text::LayoutJob {
    let mut job = egui::text::LayoutJob::default();
    let format = |color| egui::TextFormat::simple(font.clone(), color);
    let mut at = 0;
    for (range, run_color) in runs {
        if range.start < at || range.end > text.len() || range.start > range.end {
            continue;
        }
        if range.start > at {
            job.append(
                text.get(at..range.start).unwrap_or_default(),
                0.0,
                format(color),
            );
        }
        job.append(
            text.get(range.clone()).unwrap_or_default(),
            0.0,
            format(*run_color),
        );
        at = range.end;
    }
    if at < text.len() {
        job.append(text.get(at..).unwrap_or_default(), 0.0, format(color));
    }
    job.wrap.max_width = wrap_width;
    job
}

/// Draws the field frame around an egui text edit of `value`, with `end` drawn right to left at
/// the end of the frame (the reveal and restore buttons, an end adornment) and `start` before the
/// text.
pub(crate) fn text_box(
    ui: &mut Ui,
    value: &mut String,
    width: f32,
    options: &TextBox<'_>,
    start: Option<&mut dyn FnMut(&mut Ui)>,
    end: Option<&mut dyn FnMut(&mut Ui)>,
) -> Response {
    crate::common::upright(ui, |ui| {
        text_box_upright(ui, value, width, options, start, end)
    })
}

/// [`text_box`] in a layout that runs down from the top left.
fn text_box_upright(
    ui: &mut Ui,
    value: &mut String,
    width: f32,
    options: &TextBox<'_>,
    start: Option<&mut dyn FnMut(&mut Ui)>,
    end: Option<&mut dyn FnMut(&mut Ui)>,
) -> Response {
    crate::common::typing::settle_composition(ui.ctx(), options.control_id);
    crate::common::typing::before_edit(ui, options.control_id, value);
    let theme = Theme::of(ui);
    let tokens = theme.tokens;
    let height = options.size.control_height(tokens);
    // `.ui-text-field__input { padding: 0 8px }`, shadcn 10; a framed group keeps 2 at its end.
    let pad = match theme.flavor {
        Flavor::Reference => 8.0,
        Flavor::Shadcn => 10.0,
    };
    // An end slot that draws nothing (no reveal, restore or adornment) leaves the plain padding.
    let mut pad_end = pad;
    // `.ui-text-field__group[data-framed] { gap: 6px }`.
    let gap = 6.0;
    let top_left = ui.cursor().min;
    let row = Rect::from_min_size(top_left, vec2(width, height));
    let shape = ui.painter().add(Shape::Noop);
    let remembered_height: f32 =
        crate::common::memory::recall_drawn(ui.ctx(), options.control_id.with("frame-height"))
            .unwrap_or(height);
    // The frame around the text focuses it when pressed; registered before the text and the
    // buttons, which take presses over it.
    let frame_hit = ui.interact(
        Rect::from_min_size(top_left, vec2(width, remembered_height)),
        options.control_id.with("frame"),
        // Not a tab stop of its own: the text is.
        Sense::CLICK,
    );
    if frame_hit.clicked() && ui.is_enabled() {
        ui.memory_mut(|memory| memory.request_focus(options.control_id));
    }

    let mut end_width = 0.0;
    if let Some(end) = end {
        let mut child = ui.new_child(
            UiBuilder::new()
                .max_rect(Rect::from_min_max(
                    row.min,
                    pos2(row.max.x - 2.0, row.max.y),
                ))
                .layout(Layout::right_to_left(Align::Center)),
        );
        child.spacing_mut().item_spacing = vec2(4.0, 0.0);
        end(&mut child);
        let drawn = child.min_rect().width();
        if drawn > 0.0 {
            pad_end = 2.0;
            end_width = drawn + gap;
        }
    }
    let mut start_width = 0.0;
    if let Some(start) = start {
        let mut child = ui.new_child(
            UiBuilder::new()
                .max_rect(Rect::from_min_max(
                    pos2(row.min.x + pad, row.min.y),
                    row.max,
                ))
                .layout(Layout::left_to_right(Align::Center)),
        );
        child.spacing_mut().item_spacing = vec2(4.0, 0.0);
        start(&mut child);
        // `.ui-text-field__group[data-framed] { gap }` only between drawn parts.
        let drawn = child.min_rect().width();
        if drawn > 0.0 {
            start_width = drawn + gap;
        }
    }

    let font = if options.mono {
        theme.mono(theme.control_font(options.size, Weight::Regular).size)
    } else {
        theme.control_font(options.size, Weight::Regular)
    };
    let text_color = if options.frame.disabled {
        match theme.flavor {
            Flavor::Reference => theme.muted(),
            Flavor::Shadcn => theme.disabled(theme.text()),
        }
    } else {
        theme.text()
    };
    let text_left = row.min.x + pad + start_width;
    let text_width = (row.max.x - pad_end - end_width - text_left).max(0.0);
    // `.ui-text-field[data-multiline] .ui-text-field__input { min-height: 64px; padding: 6px 8px }`.
    let vertical_pad = if options.multiline { 6.0 } else { 0.0 };
    let line = crate::common::edit_line(ui, &font);
    // A single line sits centred on the control's height, as the browser centres an input's
    // line box.
    let text_rect = if options.multiline {
        Rect::from_min_size(
            pos2(text_left, row.min.y + vertical_pad),
            vec2(text_width, f32::INFINITY),
        )
    } else {
        Rect::from_min_size(
            pos2(text_left, row.center().y - line / 2.0),
            vec2(text_width, line),
        )
    };
    let mut child = ui.new_child(
        UiBuilder::new()
            .max_rect(text_rect)
            .layout(Layout::top_down(Align::Min)),
    );
    let placeholder = options.placeholder.map(|text| {
        let color = if options.frame.disabled {
            theme.disabled(theme.muted())
        } else {
            theme.muted()
        };
        crate::common::placeholder(ui, text, &font, color)
    });
    let look = (&font, text_color, (text_width, height), placeholder);
    let mut highlighter = options.highlight.map(|highlight| {
        let font = font.clone();
        move |ui: &Ui, text: &dyn egui::TextBuffer, wrap_width: f32| {
            let text = text.as_str();
            let job = highlighted_job(text, &font, text_color, &highlight(text), wrap_width);
            ui.fonts_mut(|fonts| fonts.layout_job(job))
        }
    });
    // The text the tokens were read from, which an edit of this frame leaves behind.
    let read = options.tokens.map_or_else(String::new, |_| value.clone());
    let read = read.as_str();
    let mut tokenizer = options.tokens.map(|tokens| {
        move |ui: &Ui, text: &dyn egui::TextBuffer, wrap_width: f32| {
            let current = crate::token_text::follow_tokens(tokens.tokens, read, text.as_str());
            let measure =
                |font: &egui::FontId, c: char| ui.fonts_mut(|fonts| fonts.glyph_width(font, c));
            let mut job =
                crate::token_text::token_job(text.as_str(), &current, tokens.look, &measure);
            job.wrap.max_width = wrap_width;
            ui.fonts_mut(|fonts| fonts.layout_job(job))
        }
    });
    let layouter: Option<&mut Layouter<'_>> = match (highlighter.as_mut(), tokenizer.as_mut()) {
        (_, Some(t)) => Some(t),
        (Some(h), None) => Some(h),
        (None, None) => None,
    };
    let pills = options.tokens;
    let response = if options.multiline {
        let line = crate::common::edit_line(&child, &font);
        let mut scroll = egui::ScrollArea::vertical()
            .id_salt(options.control_id.with("scroll"))
            .auto_shrink([false, true]);
        if let Some(max_rows) = options.max_rows {
            scroll = scroll.max_height(line * max_rows as f32);
        }
        scroll
            .show(&mut child, |ui| {
                if options.read_only {
                    configure(
                        &look,
                        options,
                        TextEdit::multiline(&mut value.as_str()),
                        layouter,
                    )
                    .show(ui)
                    .response
                    .response
                } else {
                    show_edit(
                        ui,
                        configure(&look, options, TextEdit::multiline(value), layouter),
                        pills,
                        read,
                    )
                }
            })
            .inner
    } else if options.read_only {
        configure(
            &look,
            options,
            TextEdit::singleline(&mut value.as_str()),
            layouter,
        )
        .show(&mut child)
        .response
        .response
    } else {
        show_edit(
            &mut child,
            configure(&look, options, TextEdit::singleline(value), layouter),
            pills,
            read,
        )
    };
    let used_height = if options.multiline {
        // `min-height: 64px`, or none for a growing area (`.ui-text-field[data-autosize]`).
        let floor = if options.autosize { 0.0 } else { 64.0 };
        (child.min_rect().height() + vertical_pad * 2.0).max(floor)
    } else {
        height
    };
    let frame_rect = Rect::from_min_size(top_left, vec2(width, used_height));
    crate::common::memory::keep_drawn(
        ui.ctx(),
        options.control_id.with("frame-height"),
        used_height,
    );
    ui.allocate_rect(frame_rect, Sense::hover());
    crate::common::reveal_focus_at(&response, frame_rect);
    crate::common::leave_on_press(&response, frame_rect);
    crate::common::typing::leave_text(ui.ctx(), options.control_id, value);
    let focused = if options.ring_on_focus {
        response.has_focus()
    } else {
        focus_visible(&response) && response.has_focus()
    };
    ui.painter().set(
        shape,
        Shape::Vec(control_frame_shapes(
            frame_rect,
            &theme,
            FrameState {
                focused,
                ..options.frame
            },
        )),
    );
    response
}

/// Shows an editable text, with its tokens' pills painted behind the text; `read` is the text the
/// tokens were read from.
fn show_edit(ui: &mut Ui, edit: TextEdit<'_>, pills: Option<TokenBox<'_>>, read: &str) -> Response {
    let behind = pills.map(|_| ui.painter().add(Shape::Noop));
    let output = edit.show(ui);
    if let (Some(slot), Some(pills)) = (behind, pills) {
        let text = output.galley.job.text.as_str();
        let tokens = crate::token_text::follow_tokens(pills.tokens, read, text);
        let shapes = crate::token_text::pill_shapes(
            &output.galley,
            output.galley_pos,
            text,
            &tokens,
            pills.look,
        );
        ui.painter().set(slot, Shape::Vec(shapes));
        let pictures = crate::token_text::picture_rects(
            &output.galley,
            output.galley_pos,
            text,
            &tokens,
            pills.look,
        );
        for (rect, uri) in pictures {
            crate::token_text::paint_picture(ui, rect, uri, pills.look);
        }
    }
    output.response.response
}

/// Lays a text box's text out.
type Layouter<'l> = dyn FnMut(&Ui, &dyn egui::TextBuffer, f32) -> std::sync::Arc<egui::Galley> + 'l;

/// The type, text color, size and placeholder of a text box's text.
type TextLook<'f> = (
    &'f egui::FontId,
    egui::Color32,
    (f32, f32),
    Option<RichText>,
);

/// Sets an egui text edit up as the text of a text box: no frame or margin of its own, the
/// field's type, and Enter left to the field on a single line.
fn configure<'t>(
    look: &TextLook<'_>,
    options: &TextBox<'_>,
    edit: TextEdit<'t>,
    layouter: Option<&'t mut Layouter<'_>>,
) -> TextEdit<'t> {
    let &(font, text_color, (width, height), ref placeholder) = look;
    let edit = edit
        .id(options.control_id)
        .frame(Frame::NONE)
        .margin(Margin::ZERO)
        .font(font.clone())
        .text_color(text_color)
        .desired_width(width)
        .password(options.masked)
        .interactive(!options.frame.disabled);
    let edit = match placeholder {
        Some(text) => edit.hint_text(text.clone()),
        None => edit,
    };
    let edit = match layouter {
        Some(layouter) => edit.layouter(layouter),
        None => edit,
    };
    if options.multiline {
        edit.desired_rows(options.min_rows.max(1))
    } else {
        edit.return_key(None).min_size(vec2(width, height))
    }
}

/// A plain framed text input without a label, description or message, as ui-components' `Input`
/// (RC-INPUT-1). Name it from a label beside it with [`Input::label`].
#[must_use = "add it with `ui.add(input)`"]
pub struct Input<'a> {
    value: &'a mut String,
    label: Option<String>,
    placeholder: Option<String>,
    size: Size,
    width: Option<f32>,
    invalid: bool,
    masked: bool,
    read_only: bool,
    enabled: bool,
    id_salt: Option<IdSalt>,
}

impl<'a> Input<'a> {
    /// An input editing `value`.
    pub fn new(value: &'a mut String) -> Self {
        Self {
            value,
            label: None,
            placeholder: None,
            size: Size::Md,
            width: None,
            invalid: false,
            masked: false,
            read_only: false,
            enabled: true,
            id_salt: None,
        }
    }

    /// The name assistive technology reads for the input.
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// Muted text shown while the input is empty.
    pub fn placeholder(mut self, placeholder: impl Into<String>) -> Self {
        self.placeholder = Some(placeholder.into());
        self
    }

    /// The control size.
    pub fn size(mut self, size: Size) -> Self {
        self.size = size;
        self
    }

    /// The width; the space available by default.
    pub fn width(mut self, width: f32) -> Self {
        self.width = crate::layout::bound(width);
        self
    }

    /// Draws the border in the danger color and marks the input invalid.
    pub fn invalid(mut self, invalid: bool) -> Self {
        self.invalid = invalid;
        self
    }

    /// Masks the text, as a password input does.
    pub fn masked(mut self, masked: bool) -> Self {
        self.masked = masked;
        self
    }

    /// Keeps the text selectable and copyable but refuses edits.
    pub fn read_only(mut self, read_only: bool) -> Self {
        self.read_only = read_only;
        self
    }

    /// Disables the input. `ui.add_enabled` does the same.
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// Names the input's kept state (its caret and selection); its label, else its place, by
    /// default.
    pub fn id_salt(mut self, id_salt: impl std::hash::Hash + fmt::Debug) -> Self {
        self.id_salt = Some(IdSalt::new(id_salt));
        self
    }
}

impl Widget for Input<'_> {
    fn ui(self, ui: &mut Ui) -> Response {
        let control_id = match (self.id_salt, &self.label) {
            (Some(salt), _) => ui.make_persistent_id(salt),
            (None, Some(label)) => ui.make_persistent_id(label),
            (None, None) => ui.next_auto_id(),
        };
        let enabled = self.enabled && ui.is_enabled();
        let width = self.width.unwrap_or_else(|| ui.available_width());
        let options = TextBox {
            control_id,
            size: self.size,
            placeholder: self.placeholder.as_deref(),
            masked: self.masked,
            multiline: false,
            min_rows: 1,
            max_rows: None,
            autosize: false,
            read_only: self.read_only,
            ring_on_focus: false,
            highlight: None,
            mono: false,
            tokens: None,
            frame: FrameState {
                focused: false,
                dirty: false,
                status: if self.invalid {
                    ValidationStatus::Invalid
                } else {
                    ValidationStatus::Valid
                },
                read_only: self.read_only,
                disabled: !enabled,
            },
        };
        let response = ui
            .add_enabled_ui(enabled, |ui| {
                text_box(ui, self.value, width, &options, None, None)
            })
            .inner;
        let label = self.label;
        let invalid = self.invalid;
        let read_only = self.read_only;
        ui.ctx().accesskit_node_builder(control_id, |node| {
            if let Some(label) = label {
                node.set_label(label);
            }
            if invalid {
                node.set_invalid(egui::accesskit::Invalid::True);
            }
            if read_only {
                node.set_read_only();
            }
        });
        response
    }
}

/// A caller's check of a text field's value.
type Validator<'a> = Box<dyn Fn(&str) -> Vec<Issue> + 'a>;

/// Content a caller draws inside a text field's frame.
type Adornment<'a> = Box<dyn FnMut(&mut Ui) + 'a>;

/// What a text field keeps between frames.
#[derive(Clone, Default)]
struct Memory {
    /// The committed value while the caller does not control it.
    committed: Option<String>,
    /// Focus was inside the field (its text or its buttons) last frame.
    focus_within: bool,
    /// The text had focus last frame.
    control_focused: bool,
    /// An input method composition is running.
    composing: bool,
    /// The validation mode has let the validation show.
    shown: bool,
    /// The reveal state while the caller does not control it.
    revealed: bool,
    /// The validation shown last frame, which the frame's border follows (an invalid field's
    /// border takes the danger color, `.ui-field[data-validation='invalid']`).
    status: ValidationStatus,
}

/// A labelled field for a plain string, on one line or several, as ui-components' `TextField`
/// (RC-TEXT-FIELD-1): it commits on Enter and when focus leaves it, reverts an edit on Escape,
/// checks length and format, and can mask, reveal and count its text.
///
/// ```no_run
/// # egui::__run_test_ui(|ui| {
/// # let mut name = String::new();
/// use rusty_components::TextField;
/// let edit = TextField::new("Name", &mut name).required(true).max_length(40).show(ui);
/// if let Some(committed) = edit.committed {
///     // Save `committed`.
/// }
/// # });
/// ```
#[must_use = "show it with `.show(ui)`"]
pub struct TextField<'a> {
    options: FieldOptions,
    value: &'a mut String,
    committed: Option<&'a str>,
    kind: TextFieldType,
    multiline: bool,
    min_rows: usize,
    max_rows: Option<usize>,
    autosize: bool,
    placeholder: Option<String>,
    pending: bool,
    min_length: Option<usize>,
    max_length: Option<usize>,
    trim: bool,
    validate: Option<Validator<'a>>,
    show_count: bool,
    allows_reveal: bool,
    revealed: Option<&'a mut bool>,
    start_adornment: Option<Adornment<'a>>,
    end_adornment: Option<Adornment<'a>>,
    /// Colors the text, as a code editor highlights its source (the math field's editor).
    pub(crate) highlight: Option<Highlight<'a>>,
    /// Draws below the text box, inside the field's control, given the value as it stands.
    pub(crate) below: Option<Below<'a>>,
    /// Commits this frame, as a submit key does (the math field's submit).
    pub(crate) commit_now: bool,
}

/// Draws below a text field's text box, given its value.
pub(crate) type Below<'b> = Box<dyn FnMut(&mut Ui, &str) + 'b>;

impl<'a> TextField<'a> {
    /// A field named `label` editing `value`. Unless [`Self::committed`] says otherwise, the
    /// value it first shows is its committed value, and each commit becomes the next.
    pub fn new(label: impl Into<String>, value: &'a mut String) -> Self {
        Self {
            options: FieldOptions::new(label.into()),
            value,
            committed: None,
            kind: TextFieldType::Text,
            multiline: false,
            min_rows: 3,
            max_rows: None,
            autosize: false,
            placeholder: None,
            pending: false,
            min_length: None,
            max_length: None,
            trim: false,
            validate: None,
            show_count: false,
            allows_reveal: false,
            revealed: None,
            start_adornment: None,
            end_adornment: None,
            highlight: None,
            below: None,
            commit_now: false,
        }
    }

    field_option_setters!();

    /// Takes a wrapping field's props whole.
    pub(crate) fn with_options(mut self, options: FieldOptions) -> Self {
        self.options = options;
        self
    }

    /// The committed value, which the caller controls: the field is dirty while the value
    /// differs from it, Escape and restore put it back, and the field stays dirty after a commit
    /// until the caller passes the new one (RC-TEXT-FIELD-2.1).
    pub fn committed(mut self, committed: &'a str) -> Self {
        self.committed = Some(committed);
        self
    }

    /// The kind of text on a single line: email and URL check their format, password masks it.
    pub fn kind(mut self, kind: TextFieldType) -> Self {
        self.kind = kind;
        self
    }

    /// Edits several lines: Enter inserts a line break, and only leaving the field commits.
    pub fn multiline(mut self, multiline: bool) -> Self {
        self.multiline = multiline;
        self
    }

    /// With [`Self::multiline`], the rows the text area shows at least (3 by default) and at most
    /// before it scrolls (no limit by default). Rows given here size the area by its text alone,
    /// without the 64 px minimum (`data-autosize`).
    pub fn rows(mut self, min_rows: usize, max_rows: Option<usize>) -> Self {
        self.autosize = true;
        self.min_rows = min_rows.max(1);
        self.max_rows = max_rows.map(|max| max.max(self.min_rows));
        self
    }

    /// Muted text shown while the field is empty.
    pub fn placeholder(mut self, placeholder: impl Into<String>) -> Self {
        self.placeholder = Some(placeholder.into());
        self
    }

    /// Shows the field as validating: pending, with the `validating` message.
    pub fn pending(mut self, pending: bool) -> Self {
        self.pending = pending;
        self
    }

    /// The fewest characters a non-empty text may have (`tooShort`).
    pub fn min_length(mut self, min_length: usize) -> Self {
        self.min_length = Some(min_length);
        self
    }

    /// The most characters the text may have (`tooLong`). Longer text can still be typed or
    /// pasted; the field reports it instead of cutting it (RC-TEXT-FIELD-2.3).
    pub fn max_length(mut self, max_length: usize) -> Self {
        self.max_length = Some(max_length);
        self
    }

    /// Checks and counts the text without its leading and trailing whitespace.
    pub fn trim(mut self, trim: bool) -> Self {
        self.trim = trim;
        self
    }

    /// The caller's check, run after the length and format rules: the issues it returns show as
    /// the field's validation.
    pub fn validate(mut self, validate: impl Fn(&str) -> Vec<Issue> + 'a) -> Self {
        self.validate = Some(Box::new(validate));
        self
    }

    /// An error from the caller, such as a name already taken: shorthand for a validator that
    /// always returns it. `None` shows nothing.
    pub fn error(self, message: Option<&str>) -> Self {
        match message {
            Some(message) => {
                let message = message.to_owned();
                self.validate(move |_| {
                    vec![Issue::error(message.clone()).with_validity(Validity::CustomError)]
                })
            }
            None => self,
        }
    }

    /// Shows the text's length after the description, against the maximum length when set.
    pub fn show_count(mut self, show_count: bool) -> Self {
        self.show_count = show_count;
        self
    }

    /// With [`TextFieldType::Password`], draws a button that shows the text while pressed.
    pub fn allows_reveal(mut self, allows_reveal: bool) -> Self {
        self.allows_reveal = allows_reveal;
        self
    }

    /// With [`TextFieldType::Password`], whether the text shows, which the caller controls; the
    /// reveal button flips it.
    pub fn revealed(mut self, revealed: &'a mut bool) -> Self {
        self.revealed = Some(revealed);
        self
    }

    /// Content inside the frame before the text: an icon, a unit or a button.
    pub fn start_adornment(mut self, add: impl FnMut(&mut Ui) + 'a) -> Self {
        self.start_adornment = Some(Box::new(add));
        self
    }

    /// Content inside the frame after the text.
    pub fn end_adornment(mut self, add: impl FnMut(&mut Ui) + 'a) -> Self {
        self.end_adornment = Some(Box::new(add));
        self
    }

    /// Draws the field and reports what happened.
    pub fn show(self, ui: &mut Ui) -> TextFieldResponse {
        let (field, salt) = self.options.field();
        let enabled = self.options.enabled && ui.is_enabled();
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
    ) -> (TextFieldResponse, FieldReport) {
        let control_id = context.control_id;
        let memory_id = context.id.with("state");
        let locked = self.options.read_only || !enabled;
        let mut memory: Memory = crate::form::kept(ui, memory_id).unwrap_or_else(|| Memory {
            committed: Some(self.value.clone()),
            ..Memory::default()
        });
        // A value that changed while no edit was under way (another record, a late load) is the
        // committed one from then on (RC-TEXT-FIELD-2.1).
        if !memory.focus_within && !ui.memory(|memory| memory.has_focus(control_id)) {
            memory.committed = Some(self.value.clone());
        }
        let committed = self.committed.map_or_else(
            || memory.committed.clone().unwrap_or_default(),
            str::to_owned,
        );
        let masked_kind = self.kind == TextFieldType::Password;

        // Keys, read before the text edit sees them. An Enter or Escape inside an input method
        // composition is the input method's (RC-TEXT-FIELD-2.1).
        let had_focus = memory.control_focused;
        let CommitKeys { enter, escape } = commit_keys(
            ui,
            had_focus || ui.memory(|memory| memory.has_focus(control_id)),
            &mut memory.composing,
            CommitRule {
                plain_enter: true,
                first_enter: true,
                plain_escape: true,
            },
        );

        let revealed_now = self.revealed.as_deref().copied().unwrap_or(memory.revealed);
        let show_reveal = masked_kind && self.allows_reveal;
        let dirty_before = !locked && *self.value != committed;
        let show_restore = self.options.show_restore_button && dirty_before;
        let reveal_id = context.id.with("reveal");
        let restore_id = context.id.with("restore");
        let button_size = smaller(self.options.size);
        let label = self.options.label.clone();
        let mut reveal_clicked = None;
        let mut restore_clicked = None;
        let mut end_adornment = self.end_adornment.take();
        let mut end = |ui: &mut Ui| {
            if let Some(add) = end_adornment.as_mut() {
                add(ui);
            }
            if show_reveal {
                let glyph = if revealed_now {
                    Glyph::EyeSlash
                } else {
                    Glyph::Eye
                };
                let name = strings::reveal_value(&label);
                let response = ui
                    .push_id(reveal_id, |ui| {
                        ui.add(
                            Button::icon(glyph, name.clone())
                                .variant(Variant::Ghost)
                                .size(button_size)
                                .enabled(enabled),
                        )
                    })
                    .inner;
                response.widget_info(|| {
                    WidgetInfo::selected(Role::Button, enabled, revealed_now, &name)
                });
                reveal_clicked = Some(response);
            }
            if show_restore {
                let response = ui
                    .push_id(restore_id, |ui| {
                        ui.add(
                            Button::icon(Glyph::ArrowPath, strings::restore_value(&label))
                                .variant(Variant::Ghost)
                                .size(button_size),
                        )
                    })
                    .inner;
                restore_clicked = Some(response);
            }
        };
        let mut start_adornment = self.start_adornment.take();
        let mut start = |ui: &mut Ui| {
            if let Some(add) = start_adornment.as_mut() {
                add(ui);
            }
        };

        let width = ui.available_width();
        let options = TextBox {
            control_id,
            size: self.options.size,
            placeholder: self.placeholder.as_deref(),
            masked: masked_kind && !revealed_now,
            multiline: self.multiline,
            min_rows: self.min_rows,
            max_rows: self.max_rows,
            autosize: self.autosize,
            read_only: locked,
            ring_on_focus: true,
            highlight: self.highlight,
            mono: false,
            tokens: None,
            frame: FrameState {
                focused: false,
                dirty: dirty_before,
                status: memory.status,
                read_only: self.options.read_only,
                disabled: !enabled,
            },
        };
        let response = text_box(
            ui,
            self.value,
            width,
            &options,
            Some(&mut start),
            Some(&mut end),
        );
        let mut response = response;
        let mut changed = response.changed();
        let edited = changed;
        let mut reverted = false;
        let mut commit = false;

        // The reveal and restore buttons.
        let pointer_press = ui.input(|input| input.pointer.any_click());
        if let Some(reveal) = &reveal_clicked
            && reveal.clicked()
        {
            let next = !revealed_now;
            match self.revealed.as_deref_mut() {
                Some(revealed) => *revealed = next,
                None => memory.revealed = next,
            }
            if pointer_press {
                ui.memory_mut(|memory| memory.request_focus(control_id));
            }
        }
        if let Some(restore) = &restore_clicked
            && restore.clicked()
            && !locked
        {
            self.value.clone_from(&committed);
            changed = true;
            reverted = true;
            // The button leaves once the field is clean: focus goes back to the text.
            ui.memory_mut(|memory| memory.request_focus(control_id));
        }

        // Escape reverts a dirty edit and keeps focus; with nothing to revert it goes on, and
        // egui takes focus away as it does from any widget (RC-TEXT-FIELD-2.2).
        if escape && had_focus && !locked && *self.value != committed {
            self.value.clone_from(&committed);
            changed = true;
            reverted = true;
            ui.memory_mut(|memory| memory.request_focus(control_id));
            ui.input_mut(|input| input.consume_key(egui::Modifiers::NONE, Key::Escape));
        }
        let reverting = reverted && escape;

        // Enter on a single line commits; a multiline field takes it as a line break.
        if enter && (had_focus || response.has_focus()) && !self.multiline && !reverting {
            commit = true;
            // Enter in a form's text field submits it, as a browser does (RC-FORM-1.9).
            crate::form::request_submit(ui);
        }

        if self.commit_now {
            commit = true;
        }

        let control_focused = response.has_focus() || reverting;
        let focus_within = control_focused
            || reveal_clicked.as_ref().is_some_and(Response::has_focus)
            || restore_clicked.as_ref().is_some_and(Response::has_focus)
            || ui.memory(|memory| memory.has_focus(control_id));
        // Leaving the field commits; moving between its text and its buttons does not.
        // A text assistive technology sets has no focus to leave later: it commits at once.
        let left = memory.focus_within && !focus_within;
        if left || edited && !focus_within {
            commit = true;
        }

        let committed_value = if commit && !locked && *self.value != committed {
            let value = self.value.clone();
            if self.committed.is_none() {
                memory.committed = Some(value.clone());
            }
            Some(value)
        } else {
            None
        };
        let committed_now = match (&committed_value, self.committed) {
            (Some(value), None) => value.clone(),
            _ => committed,
        };
        let dirty = !locked && *self.value != committed_now;

        if let Some(below) = self.below.as_mut() {
            below(ui, self.value);
        }

        // Validation, as the mode lets it show.
        let mode = crate::form::field_mode(ui, self.options.validation_mode);
        if crate::form::starts_showing(mode, changed, left) {
            memory.shown = true;
        }
        let shown = crate::form::shows(ui, mode, memory.shown);
        let checked = if self.trim {
            self.value.trim()
        } else {
            self.value.as_str()
        };
        let mut issues = string_issues(checked, self.min_length, self.max_length);
        if issues.is_empty()
            && let Some(issue) = type_issue(self.value, self.kind)
        {
            issues.push(issue);
        }
        if let Some(validate) = &self.validate {
            issues.extend(validate(self.value));
        }
        let (validation, actual) = crate::form::split(
            shown,
            Validation::decide(
                self.options.required,
                self.value.trim().is_empty(),
                issues,
                self.pending,
            ),
        );
        let note = self
            .show_count
            .then(|| strings::character_count(checked.chars().count(), self.max_length));

        crate::common::typing::leave_text(ui.ctx(), control_id, self.value);
        memory.control_focused = control_focused;
        memory.focus_within = focus_within;
        if memory.status != validation.status {
            // The border shows the new status on the next frame.
            memory.status = validation.status;
            ui.ctx().request_repaint();
        }
        // Nothing to come back to: the field would start the same (RC-FIELD-6.6).
        let settled = !(memory.focus_within
            || memory.control_focused
            || memory.composing
            || memory.shown
            || memory.revealed)
            && memory.committed.as_ref() == Some(&*self.value);
        crate::common::memory::keep_settled(ui.ctx(), memory_id, memory, settled);
        if changed {
            response.mark_changed();
            ui.ctx().request_repaint();
        }
        let report = FieldReport {
            validation: validation.clone(),
            note,
            control_id: Some(control_id),
            read_only: self.options.read_only,
            actual,
            focus_id: None,
        };
        (
            TextFieldResponse {
                response,
                changed,
                committed: committed_value,
                reverted,
                dirty,
                validation,
                masked: masked_kind,
            },
            report,
        )
    }
}

/// The size one step below, which the field's buttons take (`xs` stays `xs`).
fn smaller(size: Size) -> Size {
    match size {
        Size::Xs | Size::Sm => Size::Xs,
        Size::Md => Size::Sm,
        Size::Lg => Size::Md,
    }
}

/// The length rules (RC-TEXT-FIELD-2.3), counted in characters (code points).
fn string_issues(text: &str, min_length: Option<usize>, max_length: Option<usize>) -> Vec<Issue> {
    let count = text.chars().count();
    let mut issues = Vec::new();
    if let Some(min) = min_length
        && count > 0
        && count < min
    {
        issues.push(Issue::error(strings::too_short(min)).with_validity(Validity::TooShort));
    }
    if let Some(max) = max_length
        && count > max
    {
        issues.push(Issue::error(strings::too_long(max)).with_validity(Validity::TooLong));
    }
    issues
}

/// The type check of an email or URL field, on the trimmed text; empty text is not checked.
fn type_issue(value: &str, kind: TextFieldType) -> Option<Issue> {
    let text = value.trim();
    if text.is_empty() {
        return None;
    }
    let message = match kind {
        TextFieldType::Email if !is_email(text) => strings::EMAIL_MISMATCH,
        TextFieldType::Url if !is_absolute_url(text) => strings::URL_MISMATCH,
        TextFieldType::Text
        | TextFieldType::Email
        | TextFieldType::Password
        | TextFieldType::Search
        | TextFieldType::Tel
        | TextFieldType::Url => return None,
    };
    Some(Issue::error(message).with_validity(Validity::TypeMismatch))
}

/// The HTML standard's valid email address: one address, no display name.
pub(crate) fn is_email(text: &str) -> bool {
    let Some((local, domain)) = text.split_once('@') else {
        return false;
    };
    let local_ok = !local.is_empty()
        && local
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || ".!#$%&'*+/=?^_`{|}~-".contains(c));
    let label_ok = |label: &str| {
        (1..=63).contains(&label.len())
            && label.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
            && !label.starts_with('-')
            && !label.ends_with('-')
    };
    local_ok && domain.split('.').all(label_ok)
}
/// Whether `text` is an absolute URL as the URL standard reads it: a scheme, and for the special
/// schemes a host it can be. Spaces after the host are taken, since the standard encodes them.
pub(crate) fn is_absolute_url(text: &str) -> bool {
    // The standard drops the controls and spaces around a URL, and tabs and line breaks in it.
    let text: String = text
        .trim_matches(|c: char| c <= ' ')
        .replace(['\t', '\n', '\r'], "");
    let Some((scheme, rest)) = text.split_once(':') else {
        return false;
    };
    let mut chars = scheme.chars();
    if !chars.next().is_some_and(|c| c.is_ascii_alphabetic())
        || !chars.all(|c| c.is_ascii_alphanumeric() || "+.-".contains(c))
    {
        return false;
    }
    match scheme.to_ascii_lowercase().as_str() {
        "http" | "https" | "ws" | "wss" | "ftp" => {
            let rest = rest.trim_start_matches(['/', '\\']);
            let authority = rest.split(['/', '?', '#', '\\']).next().unwrap_or_default();
            is_authority(authority)
        }
        _ => true,
    }
}

/// Whether the text between a special scheme and the path holds a host and, after a `:`, a port.
fn is_authority(authority: &str) -> bool {
    let host_and_port = authority.rsplit('@').next().unwrap_or_default();
    let (host, port) = match host_and_port.strip_prefix('[') {
        Some(rest) => {
            let Some((address, port)) = rest.split_once(']') else {
                return false;
            };
            if address.parse::<std::net::Ipv6Addr>().is_err() {
                return false;
            }
            (None, port)
        }
        None => match host_and_port.find(':') {
            Some(at) => (
                Some(host_and_port.get(..at).unwrap_or_default()),
                host_and_port.get(at..).unwrap_or_default(),
            ),
            None => (Some(host_and_port), ""),
        },
    };
    let port_fits = port.is_empty()
        || port.strip_prefix(':').is_some_and(|digits| {
            let significant = digits.trim_start_matches('0');
            digits.bytes().all(|byte| byte.is_ascii_digit())
                && (significant.is_empty() || significant.parse::<u16>().is_ok())
        });
    port_fits && host.is_none_or(is_host)
}

/// Whether a name can be a host: no character the standard forbids once its `%` escapes are
/// read, and an address when its last label is a number.
fn is_host(host: &str) -> bool {
    let bytes = host.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while let Some(&byte) = bytes.get(at) {
        let escaped = (byte == b'%')
            .then(|| host.get(at + 1..at + 3))
            .flatten()
            .filter(|digits| digits.bytes().all(|digit| digit.is_ascii_hexdigit()))
            .and_then(|digits| u8::from_str_radix(digits, 16).ok());
        decoded.push(escaped.unwrap_or(byte));
        at += if escaped.is_some() { 3 } else { 1 };
    }
    let host = String::from_utf8_lossy(&decoded);
    let forbidden = |c: char| c.is_control() || c.is_whitespace() || "#/:<>?@[\\]^|%".contains(c);
    if host.is_empty() || host.contains(forbidden) {
        return false;
    }
    let labels: Vec<&str> = host.strip_suffix('.').unwrap_or(&host).split('.').collect();
    let last = labels.last().copied().unwrap_or_default();
    let numeric = !last.is_empty() && last.bytes().all(|byte| byte.is_ascii_digit())
        || address_part(last).is_some();
    !numeric || is_address(&labels)
}

/// Whether the labels of an all-number host make an IPv4 address: at most four, each a byte, the
/// last filling the bytes left.
fn is_address(labels: &[&str]) -> bool {
    let Some((last, first)) = labels.split_last() else {
        return false;
    };
    let Some(left) = 4usize.checked_sub(first.len()).filter(|left| *left > 0) else {
        return false;
    };
    let below = |label: &&str, limit: u64| address_part(label).is_some_and(|part| part < limit);
    first.iter().all(|label| below(label, 256)) && below(last, 1 << (8 * left))
}

/// A number of an IPv4 address: decimal, octal after `0`, or hexadecimal after `0x`.
fn address_part(label: &str) -> Option<u64> {
    let (digits, radix) = if let Some(hex) = label
        .strip_prefix("0x")
        .or_else(|| label.strip_prefix("0X"))
    {
        (hex, 16)
    } else if label.len() > 1 && label.starts_with('0') {
        (label.get(1..).unwrap_or_default(), 8)
    } else {
        (label, 10)
    };
    if radix != 10 && digits.is_empty() {
        return Some(0);
    }
    if !digits.chars().all(|digit| digit.is_digit(radix)) {
        return None;
    }
    u64::from_str_radix(digits, radix).ok()
}

/// What [`TextField::show`] reports.
pub struct TextFieldResponse {
    /// The text control's response: focus, hover, the pointer.
    pub response: Response,
    /// The value changed this frame: typed, pasted, reverted or restored.
    pub changed: bool,
    /// The value the field committed this frame, on Enter or as focus left it, when it differed
    /// from the committed value (`onCommit`).
    pub committed: Option<String>,
    /// Escape or the restore button put the committed value back this frame.
    pub reverted: bool,
    /// The value differs from the committed value.
    pub dirty: bool,
    /// The validation the field shows.
    pub validation: Validation,
    masked: bool,
}

impl fmt::Debug for TextFieldResponse {
    /// Never prints a masked field's text (RC-TEXT-FIELD-3.2).
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let committed: Option<&dyn fmt::Debug> = match (&self.committed, self.masked) {
            (Some(_), true) => Some(&"<masked>"),
            (Some(value), false) => Some(value),
            (None, _) => None,
        };
        f.debug_struct("TextFieldResponse")
            .field("changed", &self.changed)
            .field("committed", &committed)
            .field("reverted", &self.reverted)
            .field("dirty", &self.dirty)
            .field("validation", &self.validation)
            .finish_non_exhaustive()
    }
}

//! Color field: a swatch-and-text trigger that opens a color picker, or a swatch button beside a
//! text input to type a color into (`specs/COLOR-FIELD.md`, after ui-components' `ColorField`).

mod names;
mod picker;
mod value;

use egui::{
    Id, IdSalt, Key, Modifiers, Order, Rect, Response, Sense, Shape, TextEdit, Ui, WidgetInfo,
    accesskit::Role, pos2, vec2,
};
use rusty_theme::{Size, Theme, Weight};

use crate::{
    Field, FieldReport, Issue, LabelLayout, Placement, PlacementAlign, Validation, ValidationMode,
    Validity,
    color_swatch::paint_swatch,
    common::{focus_visible, galley},
    field::{FrameState, control_frame_shapes},
    overlay::Float,
    picker::popup_frame,
    strings,
};

pub use value::ColorFormat;
use value::{Hsba, Writing, display_text, parse_color, parse_hsba, write_color};

/// The color the picker shows while the value is empty.
const EMPTY_PICKER_COLOR: Hsba = Hsba {
    hue: 0.0,
    saturation: 0.0,
    brightness: 100.0 * 128.0 / 255.0,
    alpha: 1.0,
};

/// What a color field reports.
#[derive(Debug)]
pub struct ColorFieldResponse {
    /// The trigger, or with typing, the text input.
    pub response: Response,
    /// Whether the value changed this pass.
    pub changed: bool,
    /// Whether the value was committed this pass: the picker closing after a change, a clear, or
    /// typing ending with Enter or focus leaving.
    pub committed: bool,
    /// Whether the picker opened (`Some(true)`) or closed this pass.
    pub open_changed: Option<bool>,
    /// Whether the picker is open after this pass.
    pub open: bool,
    /// The format a segment of the format choice picked this pass (`onFormatChange`).
    pub format_changed: Option<ColorFormat>,
    /// The field's validation, as its message line shows it.
    pub validation: Validation,
}

/// What a color field keeps between passes.
#[derive(Clone, Debug, Default)]
struct Memory {
    open: bool,
    /// The color the open picker edits.
    picked: Option<Hsba>,
    /// The picker offers opacity until it closes on an opaque color (RC-COLOR-FIELD-3.1).
    opacity: bool,
    /// The format, while the caller does not control it.
    format: Option<ColorFormat>,
    /// Move focus into the picker this pass.
    focus_now: bool,
    /// The value changed since the picker opened.
    changed: bool,
    /// The text of the focused picker input: its key and text.
    draft: Option<(u8, String)>,
    /// The hex input holds text that is no color.
    hex_issue: bool,
    /// With typing: the typed text, and the value the typing started from.
    typed: Option<(String, Option<String>)>,
    /// The validation mode has let the validation show.
    shown: bool,
}

/// A field for a color value, stored as lowercase `#rrggbb` text (`#rrggbbaa` with alpha, or
/// text in the chosen `value_format`) or nothing (RC-COLOR-FIELD-1).
///
/// ```no_run
/// # egui::__run_test_ui(|ui| {
/// # let mut accent = Some("#3366ff".to_owned());
/// use rusty_components::{ColorField, ColorFormat};
/// let field = ColorField::new("Accent", &mut accent)
///     .formats([ColorFormat::Hex, ColorFormat::Rgb])
///     .swatches(["#ef4444", "#22c55e", "#3b82f6"])
///     .show(ui);
/// if field.committed {
///     // Save `accent`.
/// }
/// # });
/// ```
#[must_use = "show it with `.show(ui)`"]
pub struct ColorField<'a> {
    id_salt: IdSalt,
    label: String,
    value: &'a mut Option<String>,
    formats: Vec<ColorFormat>,
    format: Option<ColorFormat>,
    default_format: ColorFormat,
    value_format: ColorFormat,
    allows_transparency: bool,
    allows_typing: bool,
    swatches: Vec<String>,
    placeholder: Option<String>,
    description: Option<String>,
    help: crate::FieldHelp,
    layout: LabelLayout,
    required: bool,
    size: Size,
    width: Option<f32>,
    enabled: bool,
    read_only: bool,
    error: Option<String>,
    validation_mode: Option<ValidationMode>,
}

impl<'a> ColorField<'a> {
    /// A field named `label` holding the color in `value`.
    pub fn new(label: impl Into<String>, value: &'a mut Option<String>) -> Self {
        let label = label.into();
        Self {
            id_salt: IdSalt::new(&label),
            label,
            value,
            formats: Vec::new(),
            format: None,
            default_format: ColorFormat::Hex,
            value_format: ColorFormat::Hex,
            allows_transparency: false,
            allows_typing: false,
            swatches: Vec::new(),
            placeholder: None,
            description: None,
            help: crate::FieldHelp::default(),
            layout: LabelLayout::default(),
            required: false,
            size: Size::Md,
            width: None,
            enabled: true,
            read_only: false,
            error: None,
            validation_mode: None,
        }
    }

    /// Names the kept state; the label by default.
    pub fn id_salt(mut self, id_salt: impl std::hash::Hash + std::fmt::Debug) -> Self {
        self.id_salt = IdSalt::new(id_salt);
        self
    }

    /// The formats the picker's format choice offers; two or more show the choice
    /// (RC-COLOR-FIELD-3.3).
    pub fn formats(mut self, formats: impl IntoIterator<Item = ColorFormat>) -> Self {
        self.formats = formats.into_iter().collect();
        self
    }

    /// The format the trigger and the picker's inputs use, owned by the caller: a pick on the
    /// format choice reports `format_changed` and changes nothing until the caller passes it.
    pub fn format(mut self, format: ColorFormat) -> Self {
        self.format = Some(format);
        self
    }

    /// The format the field starts with while the caller does not own it; hex by default.
    pub fn default_format(mut self, format: ColorFormat) -> Self {
        self.default_format = format;
        self
    }

    /// The format the value is stored in; lowercase hex by default (RC-COLOR-FIELD-3.4).
    pub fn value_format(mut self, format: ColorFormat) -> Self {
        self.value_format = format;
        self
    }

    /// Always offers opacity, and writes and stores the alpha even of an opaque color.
    pub fn allows_transparency(mut self, allows: bool) -> Self {
        self.allows_transparency = allows;
        self
    }

    /// Draws a swatch button and a text input to type a color into (RC-COLOR-FIELD-4.3).
    pub fn allows_typing(mut self, allows: bool) -> Self {
        self.allows_typing = allows;
        self
    }

    /// Preset colors the picker offers as swatches (RC-COLOR-FIELD-4.1).
    pub fn swatches<S: Into<String>>(mut self, swatches: impl IntoIterator<Item = S>) -> Self {
        self.swatches = swatches.into_iter().map(Into::into).collect();
        self
    }

    /// The text without a color; "No color" by default.
    pub fn placeholder(mut self, placeholder: impl Into<String>) -> Self {
        self.placeholder = Some(placeholder.into());
        self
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

    /// Where the label sits.
    pub fn label_layout(mut self, layout: LabelLayout) -> Self {
        self.layout = layout;
        self
    }

    /// Requires a color: no Clear button, and the clearing keys do nothing.
    pub fn required(mut self, required: bool) -> Self {
        self.required = required;
        self
    }

    /// The control size.
    pub fn size(mut self, size: Size) -> Self {
        self.size = size;
        self
    }

    /// The field's width.
    pub fn width(mut self, width: f32) -> Self {
        self.width = Some(width);
        self
    }

    /// Disables the field.
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// Keeps the trigger focusable but opens no picker.
    pub fn read_only(mut self, read_only: bool) -> Self {
        self.read_only = read_only;
        self
    }

    /// Adds a caller's error message.
    pub fn error(mut self, message: Option<&str>) -> Self {
        self.error = message.map(str::to_owned);
        self
    }

    /// Sets when validation shows.
    pub fn validation_mode(mut self, mode: ValidationMode) -> Self {
        self.validation_mode = Some(mode);
        self
    }

    /// Draws the field.
    pub fn show(self, ui: &mut Ui) -> ColorFieldResponse {
        let mut field = Field::new(self.label.clone())
            .label_layout(self.layout)
            .required(self.required)
            .size(self.size);
        if let Some(description) = &self.description {
            field = field.description(description.clone());
        }
        field = field.with_help(&self.help);
        if let Some(width) = self.width {
            field = field.width(width);
        }
        let salt = self.id_salt;
        let read_only = self.read_only;
        let response = field.show(ui, salt, |ui, context| {
            let (outcome, validation, actual) = self.control(ui, context.id, context.control_id);
            let report = FieldReport {
                validation,
                note: None,
                control_id: Some(context.control_id),
                read_only,
                actual,
                focus_id: None,
            };
            (outcome, report)
        });
        let outcome = response.inner;
        ColorFieldResponse {
            response: outcome.response,
            changed: outcome.changed,
            committed: outcome.committed,
            open_changed: outcome.open_changed,
            open: outcome.open,
            format_changed: outcome.format_changed,
            validation: response.validation,
        }
    }

    /// Writes a picked color in the stored format, and sets it when it differs.
    fn store(&mut self, color: Hsba) -> bool {
        let text = write_color(
            color,
            self.value_format,
            self.allows_transparency,
            Writing::Stored,
        );
        if self.value.as_deref() == Some(text.as_str()) {
            return false;
        }
        *self.value = Some(text);
        true
    }

    /// The trigger or the typing group, and the open picker.
    #[allow(clippy::too_many_lines)]
    fn control(
        mut self,
        ui: &mut Ui,
        id: Id,
        control_id: Id,
    ) -> (Outcome, Validation, Option<Validation>) {
        let theme = Theme::of(ui);
        let tokens = theme.tokens;
        let memory_id = id.with("color");
        let mut memory: Memory = ui.data(|data| data.get_temp(memory_id)).unwrap_or_default();
        let disabled = !self.enabled || !ui.is_enabled();
        let editable = !disabled && !self.read_only;
        let format = self.format.or(memory.format).unwrap_or(self.default_format);
        let mut outcome = Outcome {
            response: ui.interact(Rect::NOTHING, id.with("none"), Sense::hover()),
            changed: false,
            committed: false,
            open_changed: None,
            open: false,
            format_changed: None,
        };
        let mut focus_trigger = false;
        // Locking the field closes the picker; unlocking does not reopen it (RC-COLOR-FIELD-1.3).
        if !editable && memory.open {
            memory.open = false;
            outcome.open_changed = Some(false);
        }

        // The trigger (`.ui-color-field__trigger { gap: 6px; padding: 0 8px }`), or with typing
        // the group of a swatch button and a text input.
        let height = self.size.control_height(tokens);
        let readable = self.value.as_deref().and_then(parse_hsba);
        let fill = self
            .value
            .as_deref()
            .and_then(parse_color)
            .map(value::Rgba::color32);
        let text = match (&*self.value, readable) {
            (Some(text), Some(_)) => display_text(text, format, self.allows_transparency),
            _ => String::new(),
        };
        // `.ui-color-field__swatch { width: calc(var(--ref-control-height) - 10px) }`.
        let side = height - 10.0;
        let value_font = theme.mono(tokens.font_size_sm);
        let control_font = theme.control_font(self.size, Weight::Regular);
        let placeholder = self
            .placeholder
            .clone()
            .unwrap_or_else(|| strings::NO_COLOR.to_owned());
        let top_left = ui.cursor().min;
        let frame_shape = ui.painter().add(Shape::Noop);
        let (trigger, frame_rect, opener) = if self.allows_typing {
            self.typing_group(ui, &mut memory, &mut outcome, (id, control_id), format)
        } else {
            let shown = galley(
                ui,
                if text.is_empty() {
                    placeholder.as_str()
                } else {
                    text.as_str()
                },
                if text.is_empty() {
                    control_font.clone()
                } else {
                    value_font.clone()
                },
            );
            let width = (9.0 + side + 6.0 + shown.size().x + 9.0).min(ui.available_width());
            let rect = Rect::from_min_size(top_left, vec2(width, height));
            // A read-only trigger stays focusable (RC-COLOR-FIELD-1.2).
            let trigger = ui.interact(
                rect,
                control_id,
                if disabled {
                    Sense::hover()
                } else {
                    Sense::click()
                },
            );
            let label = self.label.clone();
            let current = if text.is_empty() {
                placeholder.clone()
            } else {
                text.clone()
            };
            trigger.widget_info(|| {
                let mut info = WidgetInfo::labeled(Role::Button, !disabled, &label);
                info.current_text_value = Some(current.clone());
                info
            });
            let color = if text.is_empty() || disabled {
                theme.muted()
            } else {
                theme.text()
            };
            ui.painter().with_clip_rect(rect).galley(
                pos2(
                    rect.left() + 9.0 + side + 6.0,
                    rect.center().y - shown.size().y / 2.0,
                ),
                shown,
                color,
            );
            (trigger.clone(), rect, trigger)
        };
        let swatch_rect = Rect::from_min_size(
            pos2(
                frame_rect.left() + if self.allows_typing { 5.0 } else { 9.0 },
                frame_rect.center().y - side / 2.0,
            ),
            vec2(side, side),
        );
        {
            let mut painter = ui.painter().clone();
            if disabled {
                painter.multiply_opacity(tokens.disabled_opacity);
            }
            paint_swatch(
                &painter,
                swatch_rect,
                fill,
                (tokens.radius_sm, 8.0),
                &theme,
                true,
            );
        }

        // Opening, and the clearing keys on the trigger (RC-COLOR-FIELD-1.3, RC-COLOR-FIELD-2.2).
        if opener.clicked() && editable {
            if memory.open {
                memory.open = false;
                outcome.open_changed = Some(false);
            } else {
                memory.open = true;
                memory.picked = Some(readable.unwrap_or(EMPTY_PICKER_COLOR));
                memory.opacity =
                    self.allows_transparency || readable.is_some_and(|color| color.alpha < 1.0);
                memory.focus_now = true;
                memory.changed = false;
                memory.draft = None;
                memory.hex_issue = false;
                outcome.open_changed = Some(true);
            }
        }
        if !self.allows_typing && trigger.has_focus() && !memory.open {
            let clear = ui.input_mut(|input| {
                input.consume_key(Modifiers::NONE, Key::Delete)
                    || input.consume_key(Modifiers::NONE, Key::Backspace)
            });
            if clear && !self.required && editable && self.value.is_some() {
                *self.value = None;
                outcome.changed = true;
                outcome.committed = true;
            }
        }
        if memory.open && ui.input(|input| input.key_pressed(Key::Escape)) {
            memory.open = false;
            outcome.open_changed = Some(false);
            focus_trigger = true;
        }

        // The picker.
        if memory.open {
            // A value replaced from outside moves the picker to it.
            let picked = memory.picked.unwrap_or(EMPTY_PICKER_COLOR);
            let written = write_color(
                picked,
                self.value_format,
                self.allows_transparency,
                Writing::Stored,
            );
            if self.value.is_some()
                && self.value.as_deref() != Some(written.as_str())
                && let Some(color) = readable
            {
                memory.picked = Some(color);
            }
            if memory.picked.is_some_and(|color| color.alpha < 1.0) {
                memory.opacity = true;
            }
            let float = Float {
                anchor: Some(frame_rect),
                placement: Placement::BOTTOM.align(PlacementAlign::Start),
                offset: 4.0,
                cross_offset: 0.0,
                flip: true,
                arrow: false,
                max_width: 640.0,
                min_width: 0.0,
                // `.ui-color-field__popover { padding: 12px }`.
                frame: popup_frame(&theme).inner_margin(egui::Margin::same(12)),
            };
            let mut panel = picker::Panel {
                id: id.with("picker"),
                label: self.label.clone(),
                color: memory.picked.unwrap_or(EMPTY_PICKER_COLOR),
                format,
                formats: self.formats.clone(),
                opacity: memory.opacity,
                swatches: self.swatches.clone(),
                clearable: !self.required,
                can_clear: self.value.is_some(),
                focus_now: memory.focus_now,
                draft: memory.draft.take(),
                hex_issue: memory.hex_issue,
            };
            let (report, rect, _, _) =
                float.show(ui.ctx(), id.with("popover"), Order::Foreground, |ui| {
                    panel.show(ui)
                });
            memory.focus_now = false;
            memory.draft = panel.draft;
            memory.hex_issue = panel.hex_issue;
            if let Some(next) = report.format
                && Some(next) != self.format.filter(|owned| *owned == next)
            {
                outcome.format_changed = Some(next);
                if self.format.is_none() {
                    memory.format = Some(next);
                }
            }
            if let Some(color) = report.color {
                memory.picked = Some(color);
                if self.store(color) {
                    outcome.changed = true;
                    memory.changed = true;
                }
            }
            let pressed_outside = ui.input(|input| {
                input.pointer.any_pressed()
                    && input
                        .pointer
                        .interact_pos()
                        .is_some_and(|pos| !rect.contains(pos) && !opener.rect.contains(pos))
            });
            if report.cleared {
                *self.value = None;
                outcome.changed = true;
                memory.changed = true;
                memory.open = false;
                outcome.open_changed = Some(false);
                focus_trigger = true;
            } else if pressed_outside && outcome.open_changed.is_none() {
                memory.open = false;
                outcome.open_changed = Some(false);
            }
        }
        if outcome.open_changed == Some(false) {
            // Closing commits what the picker set (RC-COLOR-FIELD-2.1).
            if memory.changed {
                outcome.committed = true;
            }
            memory.changed = false;
            memory.draft = None;
            memory.hex_issue = false;
            memory.picked = None;
            memory.opacity = false;
        }
        if focus_trigger {
            ui.memory_mut(|m| m.request_focus(opener.id));
        }

        // Validation (RC-COLOR-FIELD-2.4, RC-COLOR-FIELD-3.2, RC-COLOR-FIELD-4.4).
        let mut issues = Vec::new();
        let typed_unreadable = memory
            .typed
            .as_ref()
            .is_some_and(|(typed, _)| !typed.trim().is_empty() && parse_color(typed).is_none());
        let typed_empty = memory
            .typed
            .as_ref()
            .is_some_and(|(typed, _)| typed.trim().is_empty());
        if memory.hex_issue || typed_unreadable {
            issues.push(Issue::error(strings::COLOR_UNREADABLE));
        }
        if self
            .value
            .as_deref()
            .is_some_and(|text| !text.trim().is_empty() && parse_color(text).is_none())
        {
            issues.push(Issue::error(strings::COLOR_UNREADABLE).with_validity(Validity::BadInput));
        }
        issues.extend(self.error.iter().map(Issue::error));
        let mode = crate::form::field_mode(ui, self.validation_mode);
        if crate::form::starts_showing(
            mode,
            outcome.changed,
            trigger.lost_focus() || outcome.open_changed == Some(false),
        ) {
            memory.shown = true;
        }
        let (validation, actual) = crate::form::split(
            crate::form::shows(ui, mode, memory.shown),
            Validation::decide(
                self.required,
                self.value.is_none() || (typed_empty && self.required),
                issues,
                false,
            ),
        );

        // Painting the frame.
        let focused = memory.open
            || (if self.allows_typing {
                trigger.has_focus()
            } else {
                focus_visible(&trigger) && trigger.has_focus()
            });
        ui.painter().set(
            frame_shape,
            Shape::Vec(control_frame_shapes(
                frame_rect,
                &theme,
                FrameState {
                    focused,
                    dirty: false,
                    status: validation.status,
                    read_only: self.read_only,
                    disabled,
                },
            )),
        );
        if self.allows_typing && focus_visible(&opener) && opener.has_focus() {
            crate::common::paint_focus_halo(
                ui.painter(),
                swatch_rect.expand(2.0),
                rusty_theme::radius(tokens.radius_sm),
                &theme,
            );
        }
        ui.allocate_rect(frame_rect, Sense::hover());
        let expanded = memory.open;
        ui.ctx().accesskit_node_builder(opener.id, |node| {
            node.set_expanded(expanded);
            node.set_has_popup(egui::accesskit::HasPopup::Dialog);
        });
        outcome.open = memory.open;
        outcome.response = trigger;
        ui.data_mut(|data| data.insert_temp(memory_id, memory));
        (outcome, validation, actual)
    }

    /// With typing: the group's swatch button and text input (RC-COLOR-FIELD-4.3). Returns the
    /// input, the group's frame and the button.
    fn typing_group(
        &mut self,
        ui: &mut Ui,
        memory: &mut Memory,
        outcome: &mut Outcome,
        (id, control_id): (Id, Id),
        format: ColorFormat,
    ) -> (Response, Rect, Response) {
        let theme = Theme::of(ui);
        let tokens = theme.tokens;
        let disabled = !self.enabled || !ui.is_enabled();
        let editable = !disabled && !self.read_only;
        let height = self.size.control_height(tokens);
        let side = height - 10.0;
        // `.ui-color-field__entry { width: 12em }` beside the swatch button.
        let font = theme.mono(tokens.font_size_sm);
        let width = (12.0 * tokens.font_size_md + side + 10.0).min(ui.available_width());
        let rect = Rect::from_min_size(ui.cursor().min, vec2(width, height));
        // The swatch button: `{label} picker` (RC-COLOR-FIELD-4.3).
        let button_rect = Rect::from_min_size(rect.min, vec2(side + 10.0, height));
        let button = ui.interact(
            button_rect,
            id.with("opener"),
            if editable {
                Sense::click()
            } else {
                Sense::hover()
            },
        );
        let name = strings::color_picker(&self.label);
        button.widget_info(|| WidgetInfo::labeled(Role::Button, editable, &name));

        let shown = match &*self.value {
            Some(text) => display_text(text, format, self.allows_transparency),
            None => String::new(),
        };
        let mut text = memory
            .typed
            .as_ref()
            .map_or_else(|| shown.clone(), |(typed, _)| typed.clone());
        let before = text.clone();
        let line = ui.fonts_mut(|fonts| fonts.row_height(&font));
        let text_rect = Rect::from_min_max(
            pos2(button_rect.right() + 2.0, rect.center().y - line / 2.0),
            pos2(rect.right() - 9.0, rect.center().y + line / 2.0),
        );
        let placeholder = self
            .placeholder
            .clone()
            .unwrap_or_else(|| strings::NO_COLOR.to_owned());
        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(text_rect)
                .layout(egui::Layout::left_to_right(egui::Align::Center)),
        );
        let edit = TextEdit::singleline(&mut text)
            .id(control_id)
            .frame(egui::Frame::NONE)
            .margin(egui::Margin::ZERO)
            .font(font)
            .text_color(if disabled {
                theme.muted()
            } else {
                theme.text()
            })
            .hint_text(egui::RichText::new(placeholder).color(theme.muted()))
            .desired_width(text_rect.width())
            .return_key(None)
            .interactive(editable)
            .min_size(vec2(text_rect.width(), line));
        let response = edit.show(&mut child).response.response;
        let read_only = self.read_only;
        ui.ctx().accesskit_node_builder(control_id, |node| {
            if read_only {
                node.set_read_only();
            }
        });
        if response.has_focus() && editable {
            let (enter, escape) = ui.input(|input| {
                (
                    input.key_pressed(Key::Enter),
                    input.key_pressed(Key::Escape) && !memory.open,
                )
            });
            if text != before || memory.typed.is_some() || enter || escape {
                let start = memory
                    .typed
                    .as_ref()
                    .map_or_else(|| self.value.clone(), |(_, start)| start.clone());
                if escape {
                    // Escape puts back the value the typing started from.
                    if *self.value != start {
                        *self.value = start;
                        outcome.changed = true;
                    }
                    memory.typed = None;
                    ui.memory_mut(|m| m.request_focus(control_id));
                } else {
                    if text != before {
                        self.apply_typed(&text, outcome);
                    }
                    if enter {
                        self.end_typing(memory, &text, start, outcome);
                        outcome.committed = true;
                    } else {
                        memory.typed = Some((text.clone(), start));
                    }
                }
            }
        } else if let Some((typed, start)) = memory.typed.take() {
            // Focus left: typing ends, and the field commits.
            self.end_typing(memory, &typed, start, outcome);
            outcome.committed = true;
        }
        (response, rect, button)
    }

    /// Typed text applies as it is typed: a color sets the value, empty text clears an optional
    /// one, other text leaves it.
    fn apply_typed(&mut self, text: &str, outcome: &mut Outcome) {
        if text.trim().is_empty() {
            if !self.required && self.value.is_some() {
                *self.value = None;
                outcome.changed = true;
            }
        } else if let Some(color) = parse_hsba(text)
            && self.store(color)
        {
            outcome.changed = true;
        }
    }

    /// Ends typing: unreadable text, or empty text in a required field, puts back the value the
    /// typing started from.
    fn end_typing(
        &mut self,
        memory: &mut Memory,
        text: &str,
        start: Option<String>,
        outcome: &mut Outcome,
    ) {
        let unreadable = if text.trim().is_empty() {
            self.required
        } else {
            parse_color(text).is_none()
        };
        if unreadable && *self.value != start {
            *self.value = start;
            outcome.changed = true;
        }
        memory.typed = None;
    }
}

struct Outcome {
    response: Response,
    changed: bool,
    committed: bool,
    open_changed: Option<bool>,
    open: bool,
    format_changed: Option<ColorFormat>,
}

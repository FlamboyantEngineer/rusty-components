//! Color field: a swatch-and-text trigger that opens a color picker, or a swatch button beside a
//! text input to type a color into (`specs/COLOR-FIELD.md`, after ui-components' `ColorField`).

mod names;
mod picker;
mod value;

use egui::{
    Id, Key, Modifiers, Order, Rect, Response, Sense, Shape, TextEdit, Ui, WidgetInfo,
    accesskit::Role, pos2, vec2,
};
use rusty_theme::{Theme, Weight};

use crate::{
    FieldReport, Issue, Placement, PlacementAlign, Validation, Validity,
    color_swatch::paint_swatch,
    common::{
        focus_visible, galley,
        keys::{CommitRule, commit_keys},
    },
    field::{FrameState, control_frame_shapes},
    field_value::{FieldOptions, field_option_setters},
    overlay::{Float, abandoned},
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
    /// The picker offers opacity until it closes on an opaque color (RC-COLOR-FIELD-3.3).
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
    /// With typing: the text input had focus last pass.
    input_focused: bool,
    /// An input method composition is open in the text input.
    composing: bool,
    /// The validation mode has let the validation show.
    shown: bool,
}

impl Memory {
    /// Opens the picker on the value, `readable` (an empty value opens on a starting color), or
    /// closes it: says whether it is open now.
    fn toggle(&mut self, readable: Option<Hsba>, allows_transparency: bool) -> bool {
        if self.open {
            self.open = false;
            return false;
        }
        self.open = true;
        self.picked = Some(readable.unwrap_or(EMPTY_PICKER_COLOR));
        self.opacity = allows_transparency || readable.is_some_and(|color| color.alpha < 1.0);
        self.focus_now = true;
        self.changed = false;
        self.draft = None;
        self.hex_issue = false;
        true
    }

    /// Forgets what the closed picker held: says whether it changed the value.
    fn closed(&mut self) -> bool {
        let changed = self.changed;
        self.changed = false;
        self.draft = None;
        self.hex_issue = false;
        self.picked = None;
        self.opacity = false;
        changed
    }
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
    options: FieldOptions,
    value: &'a mut Option<String>,
    formats: Vec<ColorFormat>,
    format: Option<ColorFormat>,
    default_format: ColorFormat,
    value_format: ColorFormat,
    allows_transparency: bool,
    allows_typing: bool,
    swatches: Vec<String>,
    placeholder: Option<String>,
    error: Option<String>,
}

impl<'a> ColorField<'a> {
    /// A field named `label` holding the color in `value`.
    pub fn new(label: impl Into<String>, value: &'a mut Option<String>) -> Self {
        Self {
            options: FieldOptions::new(label.into()),
            value,
            formats: Vec::new(),
            format: None,
            default_format: ColorFormat::Hex,
            value_format: ColorFormat::Hex,
            allows_transparency: false,
            allows_typing: false,
            swatches: Vec::new(),
            placeholder: None,
            error: None,
        }
    }

    field_option_setters!(no_restore);

    /// The formats the picker's format choice offers; two or more show the choice
    /// (RC-COLOR-FIELD-3.2).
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

    /// The format the value is stored in; lowercase hex by default (RC-COLOR-FIELD-2.5).
    pub fn value_format(mut self, format: ColorFormat) -> Self {
        self.value_format = format;
        self
    }

    /// Always offers opacity, and writes and stores the alpha even of an opaque color.
    pub fn allows_transparency(mut self, allows: bool) -> Self {
        self.allows_transparency = allows;
        self
    }

    /// Draws a swatch button and a text input to type a color into (RC-COLOR-FIELD-4.1).
    pub fn allows_typing(mut self, allows: bool) -> Self {
        self.allows_typing = allows;
        self
    }

    /// Preset colors the picker offers as swatches (RC-COLOR-FIELD-3.1).
    pub fn swatches<S: Into<String>>(mut self, swatches: impl IntoIterator<Item = S>) -> Self {
        self.swatches = swatches.into_iter().map(Into::into).collect();
        self
    }

    /// The text without a color; "No color" by default.
    pub fn placeholder(mut self, placeholder: impl Into<String>) -> Self {
        self.placeholder = Some(placeholder.into());
        self
    }

    /// Adds a caller's error message.
    pub fn error(mut self, message: Option<&str>) -> Self {
        self.error = message.map(str::to_owned);
        self
    }

    /// Draws the field.
    pub fn show(self, ui: &mut Ui) -> ColorFieldResponse {
        let (field, salt) = self.options.field();
        let read_only = self.options.read_only;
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

    /// A value replaced from outside moves the open picker to it; a translucent color offers
    /// opacity.
    fn follow_value(&self, memory: &mut Memory, readable: Option<Hsba>) {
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
        memory.opacity |= memory.picked.is_some_and(|color| color.alpha < 1.0);
    }

    /// The trigger without typing: a button showing the swatch, `side` wide, and the value's
    /// text, else the placeholder. A read-only trigger stays focusable (RC-COLOR-FIELD-1.2).
    fn plain_trigger(
        &self,
        ui: &Ui,
        control_id: Id,
        (text, placeholder): (&str, String),
        side: f32,
        disabled: bool,
    ) -> (Response, Rect) {
        let theme = Theme::of(ui);
        let tokens = theme.tokens;
        let height = self.options.size.control_height(tokens);
        let empty = text.is_empty();
        let (shown, font) = if empty {
            (
                placeholder.as_str(),
                theme.control_font(self.options.size, Weight::Regular),
            )
        } else {
            (text, theme.mono(tokens.font_size_sm))
        };
        let shown_galley = galley(ui, shown, font);
        let width = (9.0 + side + 6.0 + shown_galley.size().x + 9.0).min(ui.available_width());
        let rect = Rect::from_min_size(ui.cursor().min, vec2(width, height));
        let sense = if disabled {
            Sense::hover()
        } else {
            Sense::click()
        };
        let trigger = ui.interact(rect, control_id, sense);
        let label = self.options.label.clone();
        let current = shown.to_owned();
        trigger.widget_info(|| {
            let mut info = WidgetInfo::labeled(Role::Button, !disabled, &label);
            info.current_text_value = Some(current.clone());
            info
        });
        let color = if empty || disabled {
            theme.muted()
        } else {
            theme.text()
        };
        ui.painter().with_clip_rect(rect).galley(
            pos2(
                rect.left() + 9.0 + side + 6.0,
                rect.center().y - shown_galley.size().y / 2.0,
            ),
            shown_galley,
            color,
        );
        (trigger, rect)
    }

    /// The trigger or the typing group, and the open picker.
    fn control(
        mut self,
        ui: &mut Ui,
        id: Id,
        control_id: Id,
    ) -> (Outcome, Validation, Option<Validation>) {
        let theme = Theme::of(ui);
        let tokens = theme.tokens;
        let memory_id = id.with("color");
        let mut memory: Memory = crate::form::kept(ui, memory_id).unwrap_or_default();
        let disabled = !self.options.enabled || !ui.is_enabled();
        let editable = !disabled && !self.options.read_only;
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
        if memory.open && (!editable || crate::overlay::left_open(ui.ctx(), memory_id)) {
            memory.open = false;
            outcome.open_changed = Some(false);
        }

        // The trigger (`.ui-color-field__trigger { gap: 6px; padding: 0 8px }`), or with typing
        // the group of a swatch button and a text input.
        let height = self.options.size.control_height(tokens);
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
        let placeholder = self
            .placeholder
            .clone()
            .unwrap_or_else(|| strings::NO_COLOR.to_owned());
        let frame_shape = ui.painter().add(Shape::Noop);
        let (trigger, frame_rect, opener) = if self.allows_typing {
            self.typing_group(ui, &mut memory, &mut outcome, (id, control_id), format)
        } else {
            let (trigger, rect) =
                self.plain_trigger(ui, control_id, (&text, placeholder), side, disabled);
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
            outcome.open_changed = Some(memory.toggle(readable, self.allows_transparency));
        }
        if !self.allows_typing && trigger.has_focus() && !memory.open {
            let clear = ui.input_mut(|input| {
                input.consume_key(Modifiers::NONE, Key::Delete)
                    || input.consume_key(Modifiers::NONE, Key::Backspace)
            });
            if clear && !self.options.required && editable && self.value.is_some() {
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
            self.follow_value(&mut memory, readable);
            let float = Float {
                anchor: Some(crate::common::layer::on_screen(
                    ui.ctx(),
                    ui.layer_id(),
                    frame_rect,
                )),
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
                label: self.options.label.clone(),
                color: memory.picked.unwrap_or(EMPTY_PICKER_COLOR),
                format,
                formats: self.formats.clone(),
                opacity: memory.opacity,
                swatches: self.swatches.clone(),
                clearable: !self.options.required,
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
            } else if outcome.open_changed.is_none()
                && let Some(refocus) =
                    abandoned(&opener, &[id.with("popover")], &[opener.id, control_id])
            {
                // The keyboard went on, or the trigger scrolled away (RC-OVERLAY-1.7).
                memory.open = false;
                outcome.open_changed = Some(false);
                focus_trigger = refocus;
            }
        }
        if outcome.open_changed == Some(false) {
            // Closing commits what the picker set (RC-COLOR-FIELD-2.1).
            outcome.committed |= memory.closed();
        }
        if focus_trigger {
            ui.memory_mut(|m| m.request_focus(opener.id));
        }

        // Validation (RC-COLOR-FIELD-2.3, RC-COLOR-FIELD-2.4, RC-COLOR-FIELD-4.2).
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
        let mode = crate::form::field_mode(ui, self.options.validation_mode);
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
                self.options.required,
                self.value.is_none() || (typed_empty && self.options.required),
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
                    read_only: self.options.read_only,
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
        crate::overlay::note_open(ui.ctx(), memory_id, memory.open);
        ui.data_mut(|data| data.insert_temp(memory_id, memory));
        (outcome, validation, actual)
    }

    /// With typing: the group's swatch button and text input (RC-COLOR-FIELD-4.1). Returns the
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
        let disabled = !self.options.enabled || !ui.is_enabled();
        let editable = !disabled && !self.options.read_only;
        let height = self.options.size.control_height(tokens);
        let side = height - 10.0;
        // `.ui-color-field__entry { width: 12em }` beside the swatch button.
        let font = theme.mono(tokens.font_size_sm);
        let width = (12.0 * tokens.font_size_md + side + 10.0).min(ui.available_width());
        let rect = Rect::from_min_size(ui.cursor().min, vec2(width, height));
        // The swatch button: `{label} picker` (RC-COLOR-FIELD-4.1).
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
        let name = strings::color_picker(&self.options.label);
        button.widget_info(|| WidgetInfo::labeled(Role::Button, editable, &name));

        // Escape puts back the value the typing started from and keeps focus. egui drops focus on
        // Escape before the pass, so it counts against the last pass's focus.
        let typing = memory.input_focused || ui.memory(|m| m.has_focus(control_id));
        let keys = commit_keys(
            ui,
            typing,
            &mut memory.composing,
            CommitRule {
                plain_escape: true,
                ..CommitRule::default()
            },
        );
        if keys.escape
            && memory.input_focused
            && !memory.open
            && editable
            && let Some((_, start)) = memory.typed.take()
        {
            if *self.value != start {
                *self.value = start;
                outcome.changed = true;
            }
            ui.memory_mut(|m| m.request_focus(control_id));
            ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Escape));
        }

        let shown = match &*self.value {
            Some(text) => display_text(text, format, self.allows_transparency),
            None => String::new(),
        };
        let mut text = memory
            .typed
            .as_ref()
            .map_or_else(|| shown.clone(), |(typed, _)| typed.clone());
        let before = text.clone();
        let line = crate::common::edit_line(ui, &font);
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
        let hint = crate::common::placeholder(&child, placeholder, &font, theme.muted());
        crate::common::typing::settle_composition(ui.ctx(), control_id);
        crate::common::typing::before_edit(ui, control_id, &text);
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
            .hint_text(hint)
            .desired_width(text_rect.width())
            .return_key(None)
            .interactive(editable)
            .min_size(vec2(text_rect.width(), line));
        let response = edit.show(&mut child).response.response;
        crate::common::reveal_focus_at(&response, rect);
        let read_only = self.options.read_only;
        ui.ctx().accesskit_node_builder(control_id, |node| {
            if read_only {
                node.set_read_only();
            }
        });
        if response.has_focus() && editable {
            if text != before || memory.typed.is_some() || keys.enter {
                let start = memory
                    .typed
                    .as_ref()
                    .map_or_else(|| self.value.clone(), |(_, start)| start.clone());
                if text != before {
                    self.apply_typed(&text, outcome);
                }
                if keys.enter {
                    self.end_typing(memory, &text, start, outcome);
                    outcome.committed = true;
                } else {
                    memory.typed = Some((text.clone(), start));
                }
            }
        } else if let Some((typed, start)) = memory.typed.take() {
            // Focus left: typing ends, and the field commits.
            self.end_typing(memory, &typed, start, outcome);
            outcome.committed = true;
        }
        memory.input_focused = response.has_focus();
        (response, rect, button)
    }

    /// Typed text applies as it is typed: a color sets the value, empty text clears an optional
    /// one, other text leaves it.
    fn apply_typed(&mut self, text: &str, outcome: &mut Outcome) {
        if text.trim().is_empty() {
            if !self.options.required && self.value.is_some() {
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
            self.options.required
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

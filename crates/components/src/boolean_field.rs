//! Boolean field: a true-or-false value that may be unset, drawn as a checkbox, a switch, two
//! segments, a dropdown or a toggle button (`specs/BOOLEAN-FIELD.md`, after ui-components'
//! `BooleanField`).

use egui::{
    Align2, Color32, CursorIcon, Rect, Role, Sense, Stroke, Ui, WidgetInfo, accesskit, pos2, vec2,
};
use rusty_theme::{Size, Theme, Weight};

use crate::{
    SegmentedChoice, Select,
    choice::{CheckMark, paint_checkbox_mark},
    common::{focus_visible, galley},
    field::Issue,
    field_value::{
        Check, Control, ControlState, FieldOptions, PickResponse, PickRules, Saved,
        field_option_setters, show_pick_field,
    },
    strings,
};

/// How a boolean field draws its value (`variant`, RC-BOOLEAN-FIELD-1.2).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum BooleanVariant {
    /// A checkbox, mixed while unset: the default.
    #[default]
    Checkbox,
    /// A switch, its thumb in the middle while unset.
    Switch,
    /// A false and a true segment.
    Segmented,
    /// A select of the named values.
    Dropdown,
    /// A button pressed while true, showing the current value's name.
    ToggleButton,
}

/// A labelled field for a true-or-false value that may be unset (`None`), as ui-components'
/// `BooleanField` (RC-BOOLEAN-FIELD-1): every press or pick sets and commits the value.
///
/// ```no_run
/// # egui::__run_test_ui(|ui| {
/// # let mut notify = Some(false);
/// use rusty_components::{BooleanField, BooleanVariant};
/// let edit = BooleanField::new("Notify me", &mut notify)
///     .variant(BooleanVariant::Switch)
///     .show(ui);
/// if let Some(value) = edit.committed {
///     // Save `value`.
/// }
/// # });
/// ```
#[must_use = "show it with `.show(ui)`"]
pub struct BooleanField<'a> {
    options: FieldOptions,
    value: &'a mut Option<bool>,
    committed: Option<Saved<Option<bool>>>,
    variant: BooleanVariant,
    allows_unset: bool,
    true_label: String,
    false_label: String,
    unset_label: String,
    validate: Option<Check<'a, Option<bool>>>,
}

impl<'a> BooleanField<'a> {
    /// A field named `label` editing `value`; `None` is unset.
    pub fn new(label: impl Into<String>, value: &'a mut Option<bool>) -> Self {
        Self {
            options: FieldOptions::new(label.into()),
            value,
            committed: None,
            variant: BooleanVariant::default(),
            allows_unset: false,
            true_label: strings::VALUE_TRUE.to_owned(),
            false_label: strings::VALUE_FALSE.to_owned(),
            unset_label: strings::VALUE_UNSET.to_owned(),
            validate: None,
        }
    }

    field_option_setters!();

    /// The control that draws the value.
    pub fn variant(mut self, variant: BooleanVariant) -> Self {
        self.variant = variant;
        self
    }

    /// Offers the unset value too: presses cycle unset, true, false; the segments and the
    /// dropdown list it (RC-BOOLEAN-FIELD-2.2).
    pub fn allows_unset(mut self, allows_unset: bool) -> Self {
        self.allows_unset = allows_unset;
        self
    }

    /// Names the true value; "True" by default.
    pub fn true_label(mut self, label: impl Into<String>) -> Self {
        self.true_label = label.into();
        self
    }

    /// Names the false value; "False" by default.
    pub fn false_label(mut self, label: impl Into<String>) -> Self {
        self.false_label = label.into();
        self
    }

    /// Names the unset value; "Unset" by default.
    pub fn unset_label(mut self, label: impl Into<String>) -> Self {
        self.unset_label = label.into();
        self
    }

    /// The saved value, which the field shows dirty against and restores.
    pub fn committed(mut self, committed: Option<bool>) -> Self {
        self.committed = Some(Saved(committed));
        self
    }

    /// The caller's check of the value.
    pub fn validate(mut self, validate: impl Fn(Option<bool>) -> Vec<Issue> + 'a) -> Self {
        self.validate = Some(Box::new(validate));
        self
    }

    /// Draws the field.
    pub fn show(self, ui: &mut Ui) -> PickResponse<Option<bool>> {
        // A required two-state control asks for consent: only true fills it; the others ask for
        // an answer, and false is one (RC-BOOLEAN-FIELD-1.1).
        let look = Look {
            variant: self.variant,
            allows_unset: self.allows_unset,
            true_label: self.true_label,
            false_label: self.false_label,
            unset_label: self.unset_label,
            size: self.options.size,
            label: self.options.label.clone(),
            read_only: self.options.read_only,
        };
        let two_state = look.two_state();
        let empty = move |value: &Option<bool>| {
            if two_state {
                *value != Some(true)
            } else {
                value.is_none()
            }
        };
        let validate = &self.validate;
        let issues =
            |value: &Option<bool>| validate.as_ref().map(|v| v(*value)).unwrap_or_default();
        let rules = PickRules {
            empty: &empty,
            issues: &issues,
            pending: false,
        };
        show_pick_field(
            ui,
            &self.options,
            self.value,
            self.committed.as_ref().map(|saved| &saved.0),
            &rules,
            |ui, context, value, state| {
                let value = *value;
                let id = context.control_id;
                match look.variant {
                    BooleanVariant::Checkbox => {
                        look.checkbox(ui, id, value, state, context.label_pressed)
                    }
                    BooleanVariant::Switch => {
                        look.switch(ui, id, value, state, context.label_pressed)
                    }
                    BooleanVariant::Segmented => look.segmented(ui, value, state),
                    BooleanVariant::Dropdown => look.dropdown(ui, value, state),
                    BooleanVariant::ToggleButton => look.toggle_button(ui, id, value, state),
                }
            },
        )
    }
}

/// What the control draws, apart from the field.
struct Look {
    variant: BooleanVariant,
    allows_unset: bool,
    true_label: String,
    false_label: String,
    unset_label: String,
    size: Size,
    label: String,
    read_only: bool,
}

impl Look {
    /// Two states only: a checkbox, switch or toggle button that cannot unset.
    fn two_state(&self) -> bool {
        !self.allows_unset
            && matches!(
                self.variant,
                BooleanVariant::Checkbox | BooleanVariant::Switch | BooleanVariant::ToggleButton
            )
    }

    /// The value a press gives (`cycleCheckState` with unset allowed).
    fn next(&self, value: Option<bool>) -> Option<bool> {
        match (self.allows_unset, value) {
            (true, None) => Some(true),
            (true, Some(true)) => Some(false),
            (true, Some(false)) => None,
            (false, value) => Some(value != Some(true)),
        }
    }

    /// The pointing hand over a control a press can change.
    fn with_hand(&self, response: egui::Response) -> egui::Response {
        if self.read_only {
            response
        } else {
            response.on_hover_cursor(CursorIcon::PointingHand)
        }
    }

    fn sense(state: ControlState) -> Sense {
        if state.enabled {
            Sense::click()
        } else {
            Sense::hover()
        }
    }

    fn checkbox(
        &self,
        ui: &mut Ui,
        id: egui::Id,
        value: Option<bool>,
        state: ControlState,
        label_pressed: bool,
    ) -> Control<Option<bool>> {
        let theme = Theme::of(ui);
        let size = self.size;
        let mark_side = size.mark_size(theme.tokens);
        let height = size.control_height(theme.tokens);
        let (row, _) = ui.allocate_exact_size(vec2(mark_side, height), Sense::hover());
        let mark = Rect::from_center_size(row.center(), vec2(mark_side, mark_side));
        let response =
            crate::common::press::once(ui.interact(mark.expand(2.0), id, Self::sense(state)));
        let pressed = crate::form::flips(ui, &response) || label_pressed;
        let pick = pressed.then(|| self.next(value));
        let label = self.label.clone();
        let enabled = state.enabled;
        response.widget_info(|| {
            WidgetInfo::selected(Role::CheckBox, enabled, value == Some(true), &label)
        });
        if value.is_none() {
            ui.ctx().accesskit_node_builder(id, |node| {
                node.set_toggled(accesskit::Toggled::Mixed);
            });
        }
        let corner = paint_checkbox_mark(
            ui,
            mark,
            CheckMark {
                checked: value == Some(true),
                indeterminate: value.is_none(),
                invalid: state.invalid,
                hovered: response.hovered(),
                enabled,
                read_only: self.read_only,
            },
            &theme,
        );
        if focus_visible(&response) {
            crate::choice::paint_focus_outline(ui, mark, corner, &theme);
        }
        let focus_within = response.has_focus();
        Control {
            response: self.with_hand(response),
            pick,
            focus_within,
            stop: None,
            name: None,
        }
    }

    fn switch(
        &self,
        ui: &mut Ui,
        id: egui::Id,
        value: Option<bool>,
        state: ControlState,
        label_pressed: bool,
    ) -> Control<Option<bool>> {
        let theme = Theme::of(ui);
        let size = self.size;
        // The Switch's one size scale (RC-SWITCH-1).
        let (track_width, track_height, thumb) = match size {
            Size::Xs => (22.0, 12.0, 6.0),
            Size::Sm => (26.0, 14.0, 8.0),
            Size::Md => (30.0, 18.0, 10.0),
            Size::Lg => (34.0, 20.0, 12.0),
        };
        // A switch shows its state by position; only unset gets a caption (RC-BOOLEAN-FIELD-1.3).
        let caption = value.is_none().then(|| {
            galley(
                ui,
                self.unset_label.as_str(),
                theme.control_font(size, Weight::Regular),
            )
        });
        let caption_width = caption.as_ref().map_or(0.0, |text| 8.0 + text.size().x);
        let height = size.control_height(theme.tokens);
        let (row, _) =
            ui.allocate_exact_size(vec2(track_width + caption_width, height), Sense::hover());
        let track = Rect::from_min_size(
            pos2(row.min.x, row.center().y - track_height / 2.0),
            vec2(track_width, track_height),
        );
        let response = crate::common::press::once(ui.interact(row, id, Self::sense(state)));
        let pressed = crate::form::flips(ui, &response) || label_pressed;
        let pick = pressed.then(|| self.next(value));
        let label = self.label.clone();
        let enabled = state.enabled;
        response.widget_info(|| {
            WidgetInfo::selected(Role::Switch, enabled, value == Some(true), &label)
        });
        let fade = |color: Color32| {
            if enabled {
                color
            } else {
                theme.disabled(color)
            }
        };
        let on = value == Some(true);
        let border = if state.invalid {
            theme.tokens.danger.color()
        } else if response.hovered() && !self.read_only {
            theme.accent_ink()
        } else if on {
            theme.accent()
        } else {
            theme.border_strong()
        };
        let painter = ui.painter();
        let corner = rusty_theme::radius(track_height / 2.0);
        let fill = if on { theme.accent() } else { theme.surface() };
        painter.rect_filled(track, corner, fade(fill));
        let stroke = Stroke::new(1.0, fade(border));
        crate::choice::paint_border(painter, track, corner, stroke, self.read_only);
        let inset = (track_height - 2.0 - thumb) / 2.0;
        let target = match value {
            Some(true) => 1.0,
            Some(false) => 0.0,
            None => 0.5,
        };
        let travel = crate::motion::tween(
            ui.ctx(),
            id.with("travel"),
            target,
            theme.tokens.duration_fast,
            crate::motion::Ease::Smooth,
        );
        let left = track.min.x + 1.0 + inset + travel * (track_width - 2.0 - thumb - 2.0 * inset);
        painter.circle_filled(
            pos2(left + thumb / 2.0, track.center().y),
            thumb / 2.0,
            fade(if on {
                theme.on_fill()
            } else {
                theme.border_strong()
            }),
        );
        if let Some(caption) = caption {
            let pos = Align2::LEFT_CENTER
                .anchor_size(pos2(track.max.x + 8.0, row.center().y), caption.size())
                .min;
            painter.galley(pos, caption, fade(theme.text()));
            // While unset, the caption describes the switch, which reports only on and off.
            let unset = self.unset_label.clone();
            ui.ctx()
                .accesskit_node_builder(id, |node| node.set_description(unset));
        }
        if focus_visible(&response) {
            crate::choice::paint_focus_outline(ui, track, corner, &theme);
        }
        let focus_within = response.has_focus();
        Control {
            response: self.with_hand(response),
            pick,
            focus_within,
            stop: None,
            name: None,
        }
    }

    fn segmented(
        &self,
        ui: &mut Ui,
        value: Option<bool>,
        state: ControlState,
    ) -> Control<Option<bool>> {
        let mut options = Vec::new();
        if self.allows_unset {
            options.push((None, self.unset_label.clone()));
        }
        options.push((Some(false), self.false_label.clone()));
        options.push((Some(true), self.true_label.clone()));
        let chosen = options.iter().position(|(option, _)| *option == value);
        let mut picked = value;
        let response = ui.add(
            SegmentedChoice::new(&mut picked, options)
                .label(self.label.as_str())
                .size(self.size)
                .invalid(state.invalid),
        );
        let focus_within = ui.memory(|memory| {
            memory
                .focused()
                .is_some_and(|focused| (0..3).any(|index| focused == response.id.with(index)))
        });
        Control {
            stop: Some(response.id.with(chosen.unwrap_or(0))),
            pick: response.changed().then_some(picked),
            response,
            focus_within,
            name: None,
        }
    }

    fn dropdown(
        &self,
        ui: &mut Ui,
        value: Option<bool>,
        state: ControlState,
    ) -> Control<Option<bool>> {
        let mut options = Vec::new();
        if self.allows_unset {
            options.push((None, self.unset_label.clone()));
        }
        options.push((Some(true), self.true_label.clone()));
        options.push((Some(false), self.false_label.clone()));
        let mut picked = value;
        let width = ui.available_width();
        let response = ui.add(
            Select::new(&mut picked, options)
                .label(self.label.as_str())
                .size(self.size)
                .width(width)
                .placeholder(self.unset_label.clone())
                .invalid(state.invalid)
                .read_only(self.read_only),
        );
        let focus_within = response.has_focus();
        Control {
            pick: (picked != value).then_some(picked),
            response,
            focus_within,
            stop: None,
            name: None,
        }
    }

    fn toggle_button(
        &self,
        ui: &mut Ui,
        id: egui::Id,
        value: Option<bool>,
        state: ControlState,
    ) -> Control<Option<bool>> {
        let theme = Theme::of(ui);
        let tokens = theme.tokens;
        let size = self.size;
        let font = theme.control_font(size, Weight::Regular);
        let name = match value {
            Some(true) => &self.true_label,
            Some(false) => &self.false_label,
            None => &self.unset_label,
        };
        // The caption keeps the widest name's width, so the button never resizes
        // (RC-BOOLEAN-FIELD-3.3).
        let widest = [&self.true_label, &self.false_label, &self.unset_label]
            .iter()
            .map(|text| galley(ui, text.as_str(), font.clone()).size().x)
            .fold(0.0, f32::max);
        let caption = galley(ui, name.as_str(), font);
        // `.ui-boolean-field__toggle-button { padding: 0 10px }`.
        let (rect, _) = ui.allocate_exact_size(
            vec2(widest + 20.0, size.control_height(tokens)),
            Sense::hover(),
        );
        // A read-only button stays focusable and refuses presses.
        let sense = if state.enabled {
            Sense::click()
        } else {
            Sense::hover()
        };
        let response = crate::common::press::once(ui.interact(rect, id, sense));
        let pick = response.clicked().then(|| self.next(value));
        let on = value == Some(true);
        let enabled = state.enabled;
        // Named by its caption, then the field's label.
        let accessible = format!("{name} {}", self.label);
        let named = accessible.clone();
        response.widget_info(|| WidgetInfo::selected(Role::Button, enabled, on, &named));
        let read_only = self.read_only;
        let corner = rusty_theme::radius(tokens.radius);
        let (fill, text, border) = match (on, read_only) {
            (true, true) => (theme.selected(), theme.text(), theme.accent()),
            (true, false) => (theme.accent(), theme.on_fill(), theme.accent()),
            (false, _) if response.is_pointer_button_down_on() => {
                (theme.pressed(), theme.text(), theme.border())
            }
            (false, _) if response.hovered() && enabled => {
                (theme.canvas(), theme.text(), theme.border_strong())
            }
            (false, _) => (theme.canvas(), theme.text(), theme.border()),
        };
        // Unset: `[data-indeterminate] { border-style: dashed; background: var(--ref-hover) }`.
        let unset = value.is_none();
        let fill = if unset { theme.hover() } else { fill };
        let border = if state.invalid {
            tokens.danger.color()
        } else {
            border
        };
        let fade = |color: Color32| {
            if enabled {
                color
            } else {
                theme.disabled(color)
            }
        };
        let painter = ui.painter();
        painter.rect_filled(rect, corner, fade(fill));
        let stroke = Stroke::new(1.0, fade(border));
        crate::choice::paint_border(painter, rect, corner, stroke, read_only || unset);
        let pos = Align2::CENTER_CENTER
            .anchor_size(rect.center(), caption.size())
            .min;
        painter.galley(pos, caption, fade(text));
        if focus_visible(&response) {
            crate::choice::paint_focus_outline(ui, rect, corner, &theme);
        }
        let focus_within = response.has_focus();
        Control {
            response: self.with_hand(response),
            pick,
            focus_within,
            stop: None,
            name: Some(accessible),
        }
    }
}

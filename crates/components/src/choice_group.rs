//! Choice group: a field of radios that picks one value, or of checkboxes that picks several,
//! with descriptions and a select-all box (`specs/CHOICE-GROUP.md`, after ui-components'
//! `ChoiceGroup`, `Choice` and `RadioGroup`).

use std::hash::Hash;

use egui::{
    Align2, Color32, CornerRadius, CursorIcon, Id, Key, Rect, Response, RichText, Role, Sense,
    Stroke, StrokeKind, Ui, WidgetInfo, WidgetText, accesskit, pos2, vec2,
};
use rusty_theme::{Size, Theme, Weight};

use crate::{
    choice::{CheckMark, paint_checkbox_mark, paint_focus_outline},
    common::{focus_visible, wrapping_galley},
    field::Issue,
    field_value::{
        Control, ControlState, FieldOptions, PickResponse, PickRules, Saved, field_option_setters,
        show_pick_field,
    },
};

/// One choice of a [`ChoiceGroup`] or a [`MultiChoiceGroup`] (`Choice`, RC-CHOICE-GROUP-1.2).
#[derive(Clone, Debug)]
#[must_use]
pub struct Choice<K> {
    value: K,
    label: WidgetText,
    description: Option<String>,
    disabled: bool,
}

impl<K> Choice<K> {
    /// A choice of `value` named by `label`, which may be rich text.
    pub fn new(value: K, label: impl Into<WidgetText>) -> Self {
        Self {
            value,
            label: label.into(),
            description: None,
            disabled: false,
        }
    }

    /// Text under the choice that describes it (RC-CHOICE-GROUP-1.3).
    pub fn description(mut self, description: impl Into<String>) -> Self {
        let description = description.into();
        self.description = (!description.is_empty()).then_some(description);
        self
    }

    /// Disables this choice alone: it cannot be picked and the arrow keys skip it.
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

/// A caller's check of a single choice.
type KeyCheck<'a, K> = Box<dyn Fn(Option<&K>) -> Vec<Issue> + 'a>;

/// A caller's check of a list of choices.
type ListCheck<'a, K> = Box<dyn Fn(&[K]) -> Vec<Issue> + 'a>;

/// How a group lays its choices out (`orientation`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ChoiceOrientation {
    /// In a column: the default.
    #[default]
    Vertical,
    /// In a row that wraps.
    Horizontal,
}

/// A labelled radio group picking one value or none, as ui-components' `ChoiceGroup` in single
/// mode (RC-CHOICE-GROUP-1): Tab enters it as one stop, the arrow keys move and pick, and every
/// pick commits.
///
/// ```no_run
/// # egui::__run_test_ui(|ui| {
/// # let mut plan: Option<&str> = Some("basic");
/// use rusty_components::{Choice, ChoiceGroup};
/// ChoiceGroup::new("Plan", &mut plan)
///     .choice(Choice::new("basic", "Basic"))
///     .choice(Choice::new("plus", "Plus").description("Adds sharing"))
///     .show(ui);
/// # });
/// ```
#[must_use = "show it with `.show(ui)`"]
pub struct ChoiceGroup<'a, K: Clone + PartialEq> {
    options: FieldOptions,
    value: &'a mut Option<K>,
    committed: Option<Saved<Option<K>>>,
    choices: Vec<Choice<K>>,
    orientation: ChoiceOrientation,
    validate: Option<KeyCheck<'a, K>>,
}

/// The named single-selection group (`RadioGroup`, RC-CHOICE-GROUP-1.1): the same field.
pub type RadioGroup<'a, K> = ChoiceGroup<'a, K>;

impl<'a, K: Clone + PartialEq + Hash> ChoiceGroup<'a, K> {
    /// A group named `label` picking into `value`; `None` while none is picked.
    pub fn new(label: impl Into<String>, value: &'a mut Option<K>) -> Self {
        Self {
            options: FieldOptions::new(label.into()),
            value,
            committed: None,
            choices: Vec::new(),
            orientation: ChoiceOrientation::default(),
            validate: None,
        }
    }

    field_option_setters!();

    /// Adds a choice.
    pub fn choice(mut self, choice: Choice<K>) -> Self {
        self.choices.push(choice);
        self
    }

    /// Adds choices.
    pub fn choices(mut self, choices: impl IntoIterator<Item = Choice<K>>) -> Self {
        self.choices.extend(choices);
        self
    }

    /// Lays the choices out in a column or a row.
    pub fn orientation(mut self, orientation: ChoiceOrientation) -> Self {
        self.orientation = orientation;
        self
    }

    /// The saved value, which the group shows dirty against and restores.
    pub fn committed(mut self, committed: Option<K>) -> Self {
        self.committed = Some(Saved(committed));
        self
    }

    /// The caller's check of the value.
    pub fn validate(mut self, validate: impl Fn(Option<&K>) -> Vec<Issue> + 'a) -> Self {
        self.validate = Some(Box::new(validate));
        self
    }

    /// Draws the group.
    pub fn show(self, ui: &mut Ui) -> PickResponse<Option<K>> {
        let choices = &self.choices;
        // Only listed choices count: a stored key no choice lists is shown as nothing and does
        // not fill a required group (RC-CHOICE-GROUP-3.3).
        let empty = |value: &Option<K>| {
            value
                .as_ref()
                .is_none_or(|key| !choices.iter().any(|choice| choice.value == *key))
        };
        let validate = &self.validate;
        let issues = |value: &Option<K>| {
            validate
                .as_ref()
                .map(|validate| validate(value.as_ref()))
                .unwrap_or_default()
        };
        let rules = PickRules {
            empty: &empty,
            issues: &issues,
            pending: false,
        };
        let size = self.options.size;
        let read_only = self.options.read_only;
        let orientation = self.orientation;
        let differs = self
            .committed
            .as_ref()
            .is_some_and(|saved| saved.0 != *self.value);
        show_pick_field(
            ui,
            &self.options,
            self.value,
            self.committed.as_ref().map(|saved| &saved.0),
            &rules,
            |ui, context, value, state| {
                let look = GroupLook {
                    size,
                    orientation,
                    read_only,
                    dirty: differs && !state.locked,
                };
                radios(
                    ui,
                    context.control_id,
                    choices,
                    value.as_ref(),
                    state,
                    &look,
                )
            },
        )
    }
}

/// What every choice of a group shares.
struct GroupLook {
    size: Size,
    orientation: ChoiceOrientation,
    read_only: bool,
    dirty: bool,
}

/// Lays the choices out in the box (`.ui-choice-group__box { gap: 2px; padding: 2px 0 }`, a row
/// with `column-gap: 16px`), drawing each with `each`, and outlines a dirty box.
fn choice_box<R>(
    ui: &mut Ui,
    id: Id,
    look: &GroupLook,
    role: Role,
    each: impl FnOnce(&mut Ui) -> R,
) -> (Response, R) {
    let inner = match look.orientation {
        ChoiceOrientation::Vertical => ui.vertical(|ui| {
            ui.spacing_mut().item_spacing = vec2(16.0, 2.0);
            ui.add_space(2.0);
            let out = each(ui);
            ui.add_space(2.0);
            out
        }),
        ChoiceOrientation::Horizontal => ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(16.0, 2.0);
            each(ui)
        }),
    };
    let rect = inner.response.rect;
    let theme = Theme::of(ui);
    if look.dirty {
        // `outline: var(--ref-dirty-outline); outline-offset: 4px`.
        ui.painter().rect_stroke(
            rect.expand(5.0),
            rusty_theme::radius(theme.tokens.radius),
            Stroke::new(1.0, theme.tokens.dirty.color()),
            StrokeKind::Inside,
        );
    }
    let response = ui.interact(rect, id, Sense::hover());
    let horizontal = look.orientation == ChoiceOrientation::Horizontal;
    ui.ctx().accesskit_node_builder(id, |node| {
        node.set_role(role);
        node.set_orientation(if horizontal {
            accesskit::Orientation::Horizontal
        } else {
            accesskit::Orientation::Vertical
        });
    });
    (response, inner.inner)
}

/// The radios of a single-mode group: one Tab stop, arrows that move and pick.
fn radios<K: Clone + PartialEq + Hash>(
    ui: &mut Ui,
    id: Id,
    choices: &[Choice<K>],
    value: Option<&K>,
    state: ControlState,
    look: &GroupLook,
) -> Control<Option<K>> {
    let enabled_at = |index: usize| choices.get(index).is_some_and(|c| !c.disabled);
    let selected = value.and_then(|key| choices.iter().position(|c| c.value == *key));
    let focused_index = ui.memory(|memory| {
        let focused = memory.focused()?;
        (0..choices.len()).find(|index| focused == id.with(("choice", *index)))
    });
    // Tab reaches the focused radio, else the selected one, else the first enabled one
    // (RC-CHOICE-GROUP-2.2).
    let stop = focused_index
        .or(selected.filter(|index| enabled_at(*index)))
        .or_else(|| (0..choices.len()).find(|index| enabled_at(*index)));
    let mut pick = None;
    let mut move_to = None;
    let (response, focus_within) = choice_box(ui, id, look, Role::RadioGroup, |ui| {
        let mut focus_within = false;
        for (index, choice) in choices.iter().enumerate() {
            let choice_id = id.with(("choice", index));
            let is_selected = selected == Some(index);
            let enabled = state.enabled && !choice.disabled;
            let sense = if !enabled {
                Sense::hover()
            } else if stop == Some(index) {
                Sense::click()
            } else {
                // Pressable, but not a Tab stop of its own.
                Sense::CLICK
            };
            let response = choice_row(
                ui,
                choice_id,
                choice,
                sense,
                Mark::Radio {
                    selected: is_selected,
                    invalid: state.invalid,
                    enabled,
                    read_only: look.read_only,
                },
                RowLook {
                    size: look.size,
                    enabled,
                    wrap: look.orientation == ChoiceOrientation::Vertical,
                },
            );
            response.widget_info(|| {
                WidgetInfo::selected(Role::RadioButton, enabled, is_selected, choice.label.text())
            });
            if crate::form::flips(ui, &response) && !state.locked {
                pick = Some(Some(choice.value.clone()));
                ui.memory_mut(|memory| memory.request_focus(choice_id));
            }
            if response.has_focus() {
                focus_within = true;
                crate::fit::hold_arrows_of(ui, choice_id);
                let direction = ui.input(|input| {
                    if input.key_pressed(Key::ArrowRight) || input.key_pressed(Key::ArrowDown) {
                        Some(1)
                    } else if input.key_pressed(Key::ArrowLeft) || input.key_pressed(Key::ArrowUp) {
                        Some(-1)
                    } else {
                        None
                    }
                });
                if let Some(direction) = direction {
                    move_to = next_enabled(choices, index, direction);
                }
            }
        }
        focus_within
    });
    // The arrows move focus to the next enabled radio, wrapping, and pick it; a read-only group
    // only moves focus.
    if let Some(next) = move_to {
        ui.memory_mut(|memory| memory.request_focus(id.with(("choice", next))));
        if !state.locked
            && let Some(choice) = choices.get(next)
        {
            pick = Some(Some(choice.value.clone()));
        }
    }
    Control {
        response,
        pick,
        focus_within,
        stop: stop.map(|index| id.with(("choice", index))),
        name: None,
    }
}

/// The next enabled index from `index` in direction `step`, wrapping at the ends.
fn next_enabled<K>(choices: &[Choice<K>], index: usize, step: i32) -> Option<usize> {
    let count = choices.len();
    (1..=count)
        .map(|offset| {
            let offset = if step > 0 { offset } else { count - offset };
            (index + offset) % count
        })
        .find(|next| choices.get(*next).is_some_and(|c| !c.disabled))
}

/// The indicator a choice draws.
#[derive(Clone, Copy, Debug)]
enum Mark {
    Radio {
        selected: bool,
        invalid: bool,
        enabled: bool,
        read_only: bool,
    },
    Check(CheckMark),
}

impl Mark {
    fn read_only(self) -> bool {
        match self {
            Self::Radio { read_only, .. } | Self::Check(CheckMark { read_only, .. }) => read_only,
        }
    }
}

/// How one choice's row draws: its size, whether it is enabled, whether its description wraps.
#[derive(Clone, Copy, Debug)]
struct RowLook {
    size: Size,
    enabled: bool,
    wrap: bool,
}

/// One choice: its indicator and label in a row as tall as a control, its description under the
/// label (`.ui-choice__button { gap: 6px; min-height: var(--ref-control-height) }`).
fn choice_row<K>(
    ui: &mut Ui,
    id: Id,
    choice: &Choice<K>,
    sense: Sense,
    mark: Mark,
    row: RowLook,
) -> Response {
    let RowLook {
        size,
        enabled,
        wrap,
    } = row;
    let theme = Theme::of(ui);
    let tokens = theme.tokens;
    let mark_side = size.mark_size(tokens);
    let font = theme.control_font(size, Weight::Regular);
    let label = wrapping_galley(
        ui,
        choice.label.clone(),
        font,
        ui.available_width() - mark_side - 6.0,
    );
    let has_label = !choice.label.is_empty();
    let width = mark_side + if has_label { 6.0 + label.size().x } else { 0.0 };
    let height = size.control_height(tokens).max(label.size().y);
    let response = ui
        .vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
            let response = crate::common::press::once(ui.interact(rect, id, sense));
            let mark_rect = Rect::from_min_size(
                pos2(rect.min.x, rect.center().y - mark_side / 2.0),
                vec2(mark_side, mark_side),
            );
            // A disabled choice dims its button only; its description stays readable.
            let fade = |color: Color32| {
                if enabled {
                    color
                } else {
                    theme.disabled(color)
                }
            };
            let corner = paint_mark(
                ui,
                response.id,
                mark_rect,
                mark,
                response.hovered() && enabled,
                &theme,
            );
            if has_label {
                let pos = Align2::LEFT_CENTER
                    .anchor_size(pos2(mark_rect.max.x + 6.0, rect.center().y), label.size())
                    .min;
                ui.painter().galley(pos, label, fade(theme.text()));
            }
            if focus_visible(&response) {
                paint_focus_outline(ui, mark_rect, corner, &theme);
            }
            if let Some(description) = &choice.description {
                ui.horizontal(|ui| {
                    // `margin-inline-start: calc(var(--ref-choice-group-size) + 6px)`.
                    ui.add_space(mark_side + 6.0);
                    let text = egui::Label::new(
                        RichText::new(description)
                            .font(theme.font(tokens.font_size_sm, Weight::Regular))
                            .color(theme.muted()),
                    );
                    // A choice in a row is as wide as its content; in a column it wraps.
                    ui.add(if wrap { text.wrap() } else { text.extend() });
                });
                let text = description.clone();
                ui.ctx()
                    .accesskit_node_builder(id, |node| node.set_description(text));
            }
            response
        })
        .inner;
    if enabled && !mark.read_only() {
        response.on_hover_cursor(CursorIcon::PointingHand)
    } else {
        response
    }
}

/// Paints a choice's indicator and returns its corner for the focus outline.
fn paint_mark(
    ui: &Ui,
    id: egui::Id,
    rect: Rect,
    mark: Mark,
    hovered: bool,
    theme: &Theme,
) -> CornerRadius {
    match mark {
        Mark::Check(state) => paint_checkbox_mark(ui, rect, CheckMark { hovered, ..state }, theme),
        Mark::Radio {
            selected,
            invalid,
            enabled,
            read_only,
        } => {
            let side = rect.width();
            let fade = |color: Color32| {
                if enabled {
                    color
                } else {
                    theme.disabled(color)
                }
            };
            let painter = ui.painter();
            // `transition: border-width var(--ref-duration-fast)`: the ring thickens from 1 px to
            // 30% of the mark as it is selected, and thins back; colors change at once
            // (RC-CHOICE-GROUP-1.5).
            let thickness = crate::motion::toggle(
                ui.ctx(),
                id.with("ring"),
                selected,
                theme.tokens.duration_fast,
                crate::motion::Ease::Smooth,
            );
            let width = 1.0 + thickness * (side * 0.3 - 1.0);
            if selected {
                // `border: calc(size * 0.3) solid var(--ref-accent); background: var(--ref-on-fill)`.
                painter.circle_filled(rect.center(), side / 2.0, fade(theme.accent()));
                painter.circle_filled(rect.center(), side / 2.0 - width, fade(theme.on_fill()));
            } else {
                let border = if invalid {
                    theme.tokens.danger.color()
                } else if hovered {
                    theme.accent_ink()
                } else {
                    theme.border_strong()
                };
                painter.circle_filled(rect.center(), side / 2.0, fade(theme.canvas()));
                let stroke = Stroke::new(width, fade(border));
                let radius = side / 2.0 - width / 2.0;
                if read_only {
                    // `border-style: dashed` around the ring.
                    let points: Vec<_> = (0..=32)
                        .map(|step| {
                            let angle = step as f32 / 32.0 * std::f32::consts::TAU;
                            rect.center() + radius * vec2(angle.cos(), angle.sin())
                        })
                        .collect();
                    painter.extend(egui::Shape::dashed_line(&points, stroke, 2.0, 2.0));
                } else {
                    painter.circle_stroke(rect.center(), radius, stroke);
                }
            }
            CornerRadius::from((side / 2.0) as u8)
        }
    }
}

/// A labelled group of checkboxes picking several values, as ui-components' `ChoiceGroup` in
/// multiple mode (RC-CHOICE-GROUP-4): each toggle commits the new list; an optional select-all
/// box ticks or clears every enabled choice.
#[must_use = "show it with `.show(ui)`"]
pub struct MultiChoiceGroup<'a, K: Clone + PartialEq> {
    options: FieldOptions,
    value: &'a mut Vec<K>,
    committed: Option<Saved<Vec<K>>>,
    choices: Vec<Choice<K>>,
    orientation: ChoiceOrientation,
    select_all_label: Option<String>,
    validate: Option<ListCheck<'a, K>>,
}

impl<'a, K: Clone + PartialEq + Hash> MultiChoiceGroup<'a, K> {
    /// A group named `label` ticking values into `value`.
    pub fn new(label: impl Into<String>, value: &'a mut Vec<K>) -> Self {
        Self {
            options: FieldOptions::new(label.into()),
            value,
            committed: None,
            choices: Vec::new(),
            orientation: ChoiceOrientation::default(),
            select_all_label: None,
            validate: None,
        }
    }

    field_option_setters!();

    /// Adds a choice.
    pub fn choice(mut self, choice: Choice<K>) -> Self {
        self.choices.push(choice);
        self
    }

    /// Adds choices.
    pub fn choices(mut self, choices: impl IntoIterator<Item = Choice<K>>) -> Self {
        self.choices.extend(choices);
        self
    }

    /// Lays the choices out in a column or a row.
    pub fn orientation(mut self, orientation: ChoiceOrientation) -> Self {
        self.orientation = orientation;
        self
    }

    /// Draws a select-all box first, named by `label` (RC-CHOICE-GROUP-4.4).
    pub fn select_all(mut self, label: impl Into<String>) -> Self {
        self.select_all_label = Some(label.into());
        self
    }

    /// The saved list, which the group shows dirty against and restores.
    pub fn committed(mut self, committed: Vec<K>) -> Self {
        self.committed = Some(Saved(committed));
        self
    }

    /// The caller's check of the list.
    pub fn validate(mut self, validate: impl Fn(&[K]) -> Vec<Issue> + 'a) -> Self {
        self.validate = Some(Box::new(validate));
        self
    }

    /// Draws the group.
    pub fn show(self, ui: &mut Ui) -> PickResponse<Vec<K>> {
        let choices = &self.choices;
        let empty = |value: &Vec<K>| {
            !value
                .iter()
                .any(|key| choices.iter().any(|choice| choice.value == *key))
        };
        let validate = &self.validate;
        let issues = |value: &Vec<K>| {
            validate
                .as_ref()
                .map(|validate| validate(value))
                .unwrap_or_default()
        };
        let rules = PickRules {
            empty: &empty,
            issues: &issues,
            pending: false,
        };
        let look = GroupLook {
            size: self.options.size,
            orientation: self.orientation,
            read_only: self.options.read_only,
            dirty: !self.options.read_only
                && self.options.enabled
                && ui.is_enabled()
                && self
                    .committed
                    .as_ref()
                    .is_some_and(|saved| saved.0 != *self.value),
        };
        let select_all = self.select_all_label.as_deref();
        show_pick_field(
            ui,
            &self.options,
            self.value,
            self.committed.as_ref().map(|saved| &saved.0),
            &rules,
            |ui, context, value, state| {
                checkboxes(
                    ui,
                    context.control_id,
                    choices,
                    value,
                    state,
                    &look,
                    select_all,
                )
            },
        )
    }
}

/// The checkboxes of a multiple-mode group, each a Tab stop, after the select-all box.
fn checkboxes<K: Clone + PartialEq + Hash>(
    ui: &mut Ui,
    id: Id,
    choices: &[Choice<K>],
    value: &[K],
    state: ControlState,
    look: &GroupLook,
    select_all: Option<&str>,
) -> Control<Vec<K>> {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        checkbox_column(ui, id, choices, value, state, look, select_all)
    })
    .inner
}

fn checkbox_column<K: Clone + PartialEq + Hash>(
    ui: &mut Ui,
    id: Id,
    choices: &[Choice<K>],
    value: &[K],
    state: ControlState,
    look: &GroupLook,
    select_all: Option<&str>,
) -> Control<Vec<K>> {
    let theme = Theme::of(ui);
    let ticked = |key: &K| value.contains(key);
    let enabled: Vec<&Choice<K>> = choices.iter().filter(|c| !c.disabled).collect();
    let all = !enabled.is_empty() && enabled.iter().all(|c| ticked(&c.value));
    let some = enabled.iter().any(|c| ticked(&c.value));
    let mut pick = None;
    let mut focus_within = false;
    if let Some(label) = select_all {
        // The parent box sits above the group, outside its value (RC-CHOICE-GROUP-4.4).
        let box_enabled = state.enabled && !enabled.is_empty();
        let all_id = id.with("select-all");
        let parent = Choice::new((), RichText::new(label).strong());
        let response = choice_row(
            ui,
            all_id,
            &parent,
            if box_enabled {
                Sense::click()
            } else {
                Sense::hover()
            },
            Mark::Check(CheckMark {
                checked: all,
                indeterminate: some && !all,
                enabled: box_enabled,
                read_only: look.read_only,
                ..CheckMark::default()
            }),
            RowLook {
                size: look.size,
                enabled: box_enabled,
                wrap: true,
            },
        );
        response.widget_info(|| WidgetInfo::selected(Role::CheckBox, box_enabled, all, label));
        if some && !all {
            ui.ctx().accesskit_node_builder(all_id, |node| {
                node.set_toggled(accesskit::Toggled::Mixed);
            });
        }
        focus_within |= response.has_focus();
        if crate::form::flips(ui, &response) && !state.locked {
            // Ticks every enabled choice, or clears them all once all are ticked; disabled and
            // unlisted values stay as they are, in order.
            let mut next: Vec<K> = value
                .iter()
                .filter(|key| !all || !enabled.iter().any(|c| c.value == **key))
                .cloned()
                .collect();
            if !all {
                for choice in &enabled {
                    if !next.contains(&choice.value) {
                        next.push(choice.value.clone());
                    }
                }
            }
            pick = Some(next);
        }
        // `border-bottom: 1px solid var(--ref-border)` under it.
        let y = ui.cursor().min.y + 1.0;
        let x = response.rect.min.x;
        ui.painter().hline(
            x..=x + ui.available_width(),
            y,
            Stroke::new(1.0, theme.border()),
        );
        ui.add_space(4.0);
    }
    let (response, inner_focus) = choice_box(ui, id, look, Role::Group, |ui| {
        let mut focus_within = false;
        for (index, choice) in choices.iter().enumerate() {
            let choice_id = id.with(("choice", index));
            let enabled = state.enabled && !choice.disabled;
            let checked = ticked(&choice.value);
            let response = choice_row(
                ui,
                choice_id,
                choice,
                if enabled {
                    Sense::click()
                } else {
                    Sense::hover()
                },
                Mark::Check(CheckMark {
                    checked,
                    invalid: state.invalid,
                    enabled,
                    read_only: look.read_only,
                    ..CheckMark::default()
                }),
                RowLook {
                    size: look.size,
                    enabled,
                    wrap: look.orientation == ChoiceOrientation::Vertical,
                },
            );
            response.widget_info(|| {
                WidgetInfo::selected(Role::CheckBox, enabled, checked, choice.label.text())
            });
            focus_within |= response.has_focus();
            if crate::form::flips(ui, &response) && !state.locked {
                let next = if checked {
                    value
                        .iter()
                        .filter(|key| **key != choice.value)
                        .cloned()
                        .collect()
                } else {
                    let mut next = value.to_vec();
                    next.push(choice.value.clone());
                    next
                };
                pick = Some(next);
            }
        }
        focus_within
    });
    Control {
        response,
        pick,
        focus_within: focus_within || inner_focus,
        stop: enabled
            .iter()
            .find(|choice| ticked(&choice.value))
            .or(enabled.first())
            .and_then(|stop| choices.iter().position(|choice| choice.value == stop.value))
            .map(|index| id.with(("choice", index))),
        name: None,
    }
}

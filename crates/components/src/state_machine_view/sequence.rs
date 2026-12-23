//! The sequence presentation: states as chevrons in one row in caller order, transitions as
//! inert routes in lanes above and below it with focusable labels (`StateMachineSequence`,
//! RC-STATE-MACHINE-VIEW-4 to 6).

use crate::common::access;
use std::collections::HashMap;

use egui::accesskit::{AriaCurrent, Toggled};
use egui::epaint::{Mesh, PathShape, PathStroke};
use egui::{
    Color32, CursorIcon, Id, Key, Modifiers, Pos2, Rect, Response, Sense, Stroke, StrokeKind, Ui,
    Vec2, WidgetInfo, accesskit::Role, pos2, vec2,
};
use rusty_theme::{Theme, Weight};

use super::sequence_layout::{
    LayoutInput, Measured, SequenceDensity, SequenceGeometry, SequenceLayout, SequenceSize,
    layout_sequence,
};
use super::{StateCount, StateMachineState, StateMachineTransition, describe_state};
use crate::{Badge, BadgeVariant, Glyph, Size, Tone, common::paint_focus_halo, strings};

/// `clip-path: polygon(… calc(100% - 12px) 0, 100% 50% …, 12px 50%)`: the chevron's point and
/// notch.
const CHEVRON: f32 = 12.0;
/// `.ui-state-machine-view__state-content { gap: 6px }`.
const CONTENT_GAP: f32 = 6.0;
/// The measured state adds 32 points to its content and padding (`readStatePadding`).
const STATE_EXTRA: f32 = 32.0;
/// `.ui-state-machine-view__transition-label { padding: 2px 6px; border: 1px }`.
const LABEL_PADDING: Vec2 = Vec2::new(6.0, 2.0);
/// `.ui-state-machine-view__empty { padding: 8px 12px }`.
const EMPTY_PADDING: Vec2 = Vec2::new(12.0, 8.0);

/// Who a context menu request is for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SequenceMenuTarget {
    /// A state, by the owner's id.
    State(String),
    /// A named transition's label, by the owner's id.
    Transition(String),
    /// The background or the empty note.
    Background,
}

/// A context menu request (`StateMachineContextMenuEvent`): the owner opens its own menu at
/// `anchor`, the pointer for a secondary click or the target's corner for Shift+F10.
#[derive(Clone, Debug, PartialEq)]
pub struct SequenceContextMenu {
    /// What the request reached.
    pub target: SequenceMenuTarget,
    /// Where a menu opens.
    pub anchor: Pos2,
    /// The request came from the keyboard.
    pub keyboard: bool,
}

/// What a sequence reports.
#[derive(Debug)]
pub struct StateMachineSequenceResponse {
    /// The sequence group.
    pub response: Response,
    /// A press, Enter or Space on an enabled state (`onStateAction`), the selected and the
    /// current one included.
    pub state_action: Option<String>,
    /// A press, Enter or Space on a named transition label (`onTransitionAction`).
    pub transition_action: Option<String>,
    /// The selected state changed (`onSelectionChange`), to another or to none.
    pub selection_changed: bool,
    /// The selected transition changed (`onTransitionSelectionChange`).
    pub transition_selection_changed: bool,
    /// A context menu request on a state, a label or the background.
    pub context_menu: Option<SequenceContextMenu>,
}

type StateText<'a> = Box<dyn Fn(&StateMachineState) -> Option<String> + 'a>;
type TransitionText<'a> = Box<dyn Fn(&StateMachineTransition) -> Option<String> + 'a>;
type Adornment<'a> = Box<dyn Fn(&StateMachineState) -> Option<Glyph> + 'a>;

/// A selection the sequence holds itself: unset until the first pass stores one.
#[derive(Clone, Debug, Default)]
enum Held {
    #[default]
    Unset,
    Set(Option<String>),
}

impl Held {
    fn or(&self, default: Option<&String>) -> Option<String> {
        match self {
            Self::Unset => default.cloned(),
            Self::Set(key) => key.clone(),
        }
    }
}

/// Kept between passes.
#[derive(Clone, Debug, Default)]
struct Memory {
    /// The selection while the sequence holds it.
    selected: Held,
    selected_transition: Held,
    /// The state focused last: it holds the tab stop.
    focused: Option<String>,
    /// A state held focus last pass.
    had_focus: bool,
    /// A state to focus this pass.
    pending: Option<String>,
    /// Focus the empty note this pass.
    pending_note: bool,
    /// The last focus came from the pointer: no focus ring.
    pointer_focus: bool,
    /// The states in order last pass, for focus recovery.
    order: Vec<String>,
    /// The selected state and transition were shown (and selectable) last pass.
    selected_shown: bool,
    transition_shown: bool,
}

/// A state machine as an ordered row (`StateMachineSequence`, RC-STATE-MACHINE-VIEW-4): states in
/// the caller's order as chevrons, transitions to later states in lanes above the row and to
/// earlier ones below, each named transition a focusable label. Read only: the owner keeps the
/// states and transitions; the sequence reports activations, selections and context menu
/// requests.
#[must_use = "show it with `.show(ui)`"]
pub struct StateMachineSequence<'a> {
    label: String,
    states: &'a [StateMachineState],
    transitions: &'a [StateMachineTransition],
    initial: Option<String>,
    current: Option<String>,
    size: SequenceSize,
    density: SequenceDensity,
    geometry: SequenceGeometry,
    selected: Option<&'a mut Option<String>>,
    default_selected: Option<String>,
    selected_transition: Option<&'a mut Option<String>>,
    default_selected_transition: Option<String>,
    adornment: Option<Adornment<'a>>,
    state_hint: Option<StateText<'a>>,
    transition_hint: Option<TransitionText<'a>>,
    empty_label: Option<String>,
    empty_text: Option<String>,
}

impl<'a> StateMachineSequence<'a> {
    /// A sequence of the owner's `states` and `transitions`, named "State machine".
    pub fn new(states: &'a [StateMachineState], transitions: &'a [StateMachineTransition]) -> Self {
        Self {
            label: strings::STATE_MACHINE.to_owned(),
            states,
            transitions,
            initial: None,
            current: None,
            size: SequenceSize::Md,
            density: SequenceDensity::Default,
            geometry: SequenceGeometry::default(),
            selected: None,
            default_selected: None,
            selected_transition: None,
            default_selected_transition: None,
            adornment: None,
            state_hint: None,
            transition_hint: None,
            empty_label: None,
            empty_text: None,
        }
    }

    /// Names the sequence (`aria-label`).
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = label.into();
        self
    }

    /// The state the machine starts in (`initialKey`); the first state by default.
    pub fn initial(mut self, key: impl Into<String>) -> Self {
        self.initial = Some(key.into());
        self
    }

    /// The state the machine is in (`currentKey`).
    pub fn current(mut self, key: Option<&str>) -> Self {
        self.current = key.map(str::to_owned);
        self
    }

    /// The state size, `xs` to `xl` (`size`, medium by default).
    pub fn size(mut self, size: SequenceSize) -> Self {
        self.size = size;
        self
    }

    /// The density (`density`).
    pub fn density(mut self, density: SequenceDensity) -> Self {
        self.density = density;
        self
    }

    /// The lane pitch, state gap, row spacer and corner radius (`sequenceGeometry`).
    pub fn geometry(mut self, geometry: SequenceGeometry) -> Self {
        self.geometry = geometry;
        self
    }

    /// The selected state, owned by the caller (`selectedKey`); `None` selects nothing.
    pub fn selection(mut self, selected: &'a mut Option<String>) -> Self {
        self.selected = Some(selected);
        self
    }

    /// The state selected at first while the sequence holds the selection (`defaultSelectedKey`).
    pub fn default_selection(mut self, key: impl Into<String>) -> Self {
        self.default_selected = Some(key.into());
        self
    }

    /// The selected transition, owned by the caller (`selectedTransitionKey`).
    pub fn transition_selection(mut self, selected: &'a mut Option<String>) -> Self {
        self.selected_transition = Some(selected);
        self
    }

    /// The transition selected at first while the sequence holds it
    /// (`defaultSelectedTransitionKey`).
    pub fn default_transition_selection(mut self, key: impl Into<String>) -> Self {
        self.default_selected_transition = Some(key.into());
        self
    }

    /// A decorative glyph before a state's label (`renderStateAdornment`), in its tone's color.
    pub fn adornment(
        mut self,
        adornment: impl Fn(&StateMachineState) -> Option<Glyph> + 'a,
    ) -> Self {
        self.adornment = Some(Box::new(adornment));
        self
    }

    /// A hint on a state (`getStateTooltip`): shown on hover, always read in its description.
    pub fn state_hint(mut self, hint: impl Fn(&StateMachineState) -> Option<String> + 'a) -> Self {
        self.state_hint = Some(Box::new(hint));
        self
    }

    /// A hint on a transition label (`getTransitionTooltip`).
    pub fn transition_hint(
        mut self,
        hint: impl Fn(&StateMachineTransition) -> Option<String> + 'a,
    ) -> Self {
        self.transition_hint = Some(Box::new(hint));
        self
    }

    /// The empty note's name (`emptyLabel`, "No states" by default) and its text (`emptyState`).
    pub fn empty(mut self, label: impl Into<String>, text: Option<&str>) -> Self {
        self.empty_label = Some(label.into());
        self.empty_text = text.map(str::to_owned);
        self
    }

    /// Shows the sequence.
    #[expect(
        clippy::too_many_lines,
        reason = "one pass: measure, lay out, interact, paint"
    )]
    pub fn show(self, ui: &mut Ui) -> StateMachineSequenceResponse {
        let id = ui.make_persistent_id(("state-machine-sequence", &self.label));
        let mut memory: Memory = ui.data(|data| data.get_temp(id)).unwrap_or_default();
        let theme = Theme::of(ui);
        let mut result = StateMachineSequenceResponse {
            response: ui.interact(Rect::NOTHING, id.with("none"), Sense::hover()),
            state_action: None,
            transition_action: None,
            selection_changed: false,
            transition_selection_changed: false,
            context_menu: None,
        };

        let mut selected = match &self.selected {
            Some(held) => (**held).clone(),
            None => memory.selected.or(self.default_selected.as_ref()),
        };
        let mut selected_transition = match &self.selected_transition {
            Some(held) => (**held).clone(),
            None => memory
                .selected_transition
                .or(self.default_selected_transition.as_ref()),
        };
        let selected_before = selected.clone();
        let transition_before = selected_transition.clone();

        // A selection whose target was shown and is gone (or disabled, or unnamed) is released
        // once; one not shown yet is left alone (RC-STATE-MACHINE-VIEW-5.3).
        let state_valid = |key: &Option<String>| {
            key.as_ref().is_some_and(|key| {
                self.states
                    .iter()
                    .any(|state| &state.id == key && !state.disabled)
            })
        };
        if selected.is_some() && !state_valid(&selected) && memory.selected_shown {
            selected = None;
        }
        memory.selected_shown = state_valid(&selected);

        let initial = self
            .initial
            .clone()
            .or_else(|| self.states.first().map(|state| state.id.clone()));
        let fonts = Fonts::of(&theme, self.size, self.density);
        let measured = measure(ui, &self, &fonts);
        let ids: Vec<String> = self.states.iter().map(|state| state.id.clone()).collect();
        let layout = layout_sequence(&LayoutInput {
            states: &ids,
            transitions: self.transitions,
            size: self.size,
            density: self.density,
            geometry: self.geometry,
            measured: &measured,
        });
        let named = |at: usize| {
            self.transitions
                .get(at)
                .and_then(|transition| transition.label.as_deref())
                .is_some_and(|label| !label.trim().is_empty())
        };
        let transition_valid = |key: &Option<String>| {
            key.as_ref().is_some_and(|key| {
                layout.routes.iter().any(|route| {
                    self.transitions
                        .get(route.transition)
                        .is_some_and(|transition| &transition.id == key)
                        && named(route.transition)
                })
            })
        };
        if selected_transition.is_some()
            && !transition_valid(&selected_transition)
            && memory.transition_shown
        {
            selected_transition = None;
        }
        memory.transition_shown = transition_valid(&selected_transition);

        // Focus recovery: the focused state removed or disabled hands focus to its nearest
        // surviving neighbour in the previous order, the next first, else the empty note
        // (RC-STATE-MACHINE-VIEW-5.2).
        let enabled = |key: &str| {
            self.states
                .iter()
                .any(|state| state.id == key && !state.disabled)
        };
        if memory.had_focus
            && let Some(lost) = memory.focused.clone()
            && !enabled(&lost)
        {
            let at = memory.order.iter().position(|key| *key == lost);
            let candidates: Vec<String> = match at {
                Some(at) => memory
                    .order
                    .get(at + 1..)
                    .unwrap_or_default()
                    .iter()
                    .chain(memory.order.get(..at).unwrap_or_default().iter().rev())
                    .cloned()
                    .collect(),
                None => Vec::new(),
            };
            let next = candidates.into_iter().find(|key| enabled(key)).or_else(|| {
                self.states
                    .iter()
                    .find(|state| !state.disabled)
                    .map(|state| state.id.clone())
            });
            memory.focused.clone_from(&next);
            memory.pending.clone_from(&next);
            memory.pending_note = next.is_none() && self.states.is_empty();
        }
        memory.order.clone_from(&ids);

        let tab_stop = [
            memory.focused.as_ref(),
            selected.as_ref(),
            self.current.as_ref(),
        ]
        .into_iter()
        .flatten()
        .find(|key| enabled(key))
        .cloned()
        .or_else(|| {
            self.states
                .iter()
                .find(|state| !state.disabled)
                .map(|state| state.id.clone())
        });

        let group = egui::UiBuilder::new()
            .id_salt(("state-machine-sequence", &self.label))
            .layout(egui::Layout::top_down(egui::Align::Min))
            .accessibility_role(Role::Group)
            .accessibility_label(self.label.clone());
        let viewport_width = ui.available_width();
        let mut had_focus = false;
        let group_response = ui
            .scope_builder(group, |ui| {
                if self.states.is_empty() {
                    let note = empty_note(ui, &self, &theme, &mut memory);
                    if let Some(request) = note {
                        result.context_menu = Some(request);
                    }
                    return;
                }
                egui::ScrollArea::horizontal()
                    .id_salt(id.with("viewport"))
                    .max_width(viewport_width)
                    .show(ui, |ui| {
                        let (content, background) =
                            ui.allocate_exact_size(vec2(layout.width, layout.height), Sense::CLICK);
                        if background.secondary_clicked() {
                            result.context_menu = Some(SequenceContextMenu {
                                target: SequenceMenuTarget::Background,
                                anchor: background
                                    .interact_pointer_pos()
                                    .unwrap_or(content.left_top()),
                                keyboard: false,
                            });
                        }
                        let origin = content.min.to_vec2();
                        let pass = Pass {
                            sequence: &self,
                            layout: &layout,
                            theme: &theme,
                            fonts: &fonts,
                            id,
                            origin,
                            initial: initial.as_deref(),
                        };
                        let states = state_row(
                            ui,
                            &pass,
                            &mut memory,
                            tab_stop.as_deref(),
                            &mut selected,
                            &mut result,
                        );
                        had_focus = states.iter().any(|(_, response)| response.has_focus());
                        let labels =
                            label_responses(ui, &pass, &mut selected_transition, &mut result);
                        paint_states(ui, &pass, &states, selected.as_deref(), &memory);
                        paint_routes(
                            ui,
                            &pass,
                            selected.as_deref(),
                            selected_transition.as_deref(),
                        );
                        paint_labels(
                            ui,
                            &pass,
                            &labels,
                            selected.as_deref(),
                            selected_transition.as_deref(),
                        );
                    });
            })
            .response;
        // The group's node needs the rect its widget info carries.
        access::widget_info(&group_response, &|| {
            WidgetInfo::labeled(Role::Group, true, &self.label)
        });
        memory.had_focus = had_focus;
        if !had_focus && ui.ctx().memory(|m| m.focused().is_some()) {
            // Focus left the row: the next Tab in still lands on the last focused state.
            memory.pointer_focus = false;
        }

        result.selection_changed = selected != selected_before;
        result.transition_selection_changed = selected_transition != transition_before;
        if result.selection_changed {
            memory.selected_shown = state_valid(&selected);
        }
        if result.transition_selection_changed {
            memory.transition_shown = transition_valid(&selected_transition);
        }
        match self.selected {
            Some(held) => *held = selected,
            None => memory.selected = Held::Set(selected),
        }
        match self.selected_transition {
            Some(held) => *held = selected_transition,
            None => memory.selected_transition = Held::Set(selected_transition),
        }
        ui.data_mut(|data| data.insert_temp(id, memory));
        result.response = group_response;
        result
    }
}

/// Fonts and paddings for a size and density.
struct Fonts {
    state: egui::FontId,
    label: egui::FontId,
    padding: Vec2,
}

impl Fonts {
    fn of(theme: &Theme, size: SequenceSize, density: SequenceDensity) -> Self {
        let tokens = theme.tokens;
        // `--ref-state-machine-view-padding` by size; compact keeps `padding-inline: 10px`.
        let (state, label, padding) = match size {
            SequenceSize::Xs => (tokens.font_size_xs, tokens.font_size_xs, vec2(10.0, 2.0)),
            SequenceSize::Sm => (tokens.font_size_sm, tokens.font_size_sm, vec2(14.0, 3.0)),
            SequenceSize::Md => (tokens.font_size_md, tokens.font_size_sm, vec2(18.0, 4.0)),
            SequenceSize::Lg => (tokens.font_size_lg, tokens.font_size_md, vec2(22.0, 6.0)),
            SequenceSize::Xl => (tokens.font_size_xl, tokens.font_size_lg, vec2(26.0, 8.0)),
        };
        let padding = if density == SequenceDensity::Compact {
            vec2(10.0, padding.y)
        } else {
            padding
        };
        Self {
            state: theme.font(state, Weight::Regular),
            label: theme.font(label, Weight::Regular),
            padding,
        }
    }
}

/// What every part of a pass reads.
struct Pass<'p, 'a> {
    sequence: &'p StateMachineSequence<'a>,
    layout: &'p SequenceLayout,
    theme: &'p Theme,
    fonts: &'p Fonts,
    id: Id,
    origin: Vec2,
    initial: Option<&'p str>,
}

/// A state's content row: adornment, label and count.
struct Content {
    glyph: Option<(Glyph, f32)>,
    label: std::sync::Arc<egui::Galley>,
    badge: Option<Badge>,
    badge_size: Vec2,
}

impl Content {
    fn size(&self) -> Vec2 {
        let mut width = self.label.size().x;
        let mut height = self.label.size().y;
        if let Some((_, size)) = self.glyph {
            width += size + CONTENT_GAP;
            height = height.max(size);
        }
        if self.badge.is_some() {
            width += CONTENT_GAP + self.badge_size.x;
            height = height.max(self.badge_size.y);
        }
        vec2(width, height)
    }
}

fn content(
    ui: &Ui,
    sequence: &StateMachineSequence<'_>,
    fonts: &Fonts,
    state: &StateMachineState,
) -> Content {
    let label = ui.fonts_mut(|f| {
        f.layout_no_wrap(
            state.label.clone(),
            fonts.state.clone(),
            Color32::PLACEHOLDER,
        )
    });
    let glyph = sequence
        .adornment
        .as_ref()
        .and_then(|adornment| adornment(state))
        .map(|glyph| (glyph, fonts.state.size));
    let badge = StateCount::of(state).map(|count| {
        let notification = matches!(count, StateCount::Notification(_));
        Badge::new(count.text())
            .tone(if notification {
                Tone::Danger
            } else {
                Tone::Neutral
            })
            .variant(if notification {
                BadgeVariant::Solid
            } else {
                BadgeVariant::Subtle
            })
            .size(Size::Sm)
    });
    let badge_size = badge
        .as_ref()
        .map_or(Vec2::ZERO, |badge| badge.desired_size(ui));
    Content {
        glyph,
        label,
        badge,
        badge_size,
    }
}

/// Measures each state's content and each named label as drawn (`useSequenceMeasurements`).
fn measure(ui: &Ui, sequence: &StateMachineSequence<'_>, fonts: &Fonts) -> Measured {
    let states = sequence
        .states
        .iter()
        .map(|state| {
            let size = content(ui, sequence, fonts, state).size();
            (
                state.id.clone(),
                vec2(
                    size.x + STATE_EXTRA + fonts.padding.x * 2.0,
                    size.y + fonts.padding.y * 2.0,
                ),
            )
        })
        .collect();
    let labels = sequence
        .transitions
        .iter()
        .filter_map(|transition| {
            let text = transition
                .label
                .as_deref()
                .filter(|l| !l.trim().is_empty())?;
            let galley = ui.fonts_mut(|f| {
                f.layout_no_wrap(text.to_owned(), fonts.label.clone(), Color32::PLACEHOLDER)
            });
            Some((
                transition.id.clone(),
                galley.size() + LABEL_PADDING * 2.0 + Vec2::splat(2.0),
            ))
        })
        .collect();
    Measured {
        viewport_width: ui.available_width(),
        states,
        labels,
    }
}

fn state_rect(pass: &Pass<'_, '_>, index: usize) -> Rect {
    let Some(place) = pass.layout.states.get(index) else {
        return Rect::NOTHING;
    };
    Rect::from_min_size(
        pos2(place.x, pass.layout.row_y) + pass.origin,
        vec2(place.width, pass.layout.row_height),
    )
}

/// The state buttons: one tab stop over the enabled states, arrows between them, activation
/// apart from selection, and context menu requests (RC-STATE-MACHINE-VIEW-5.1, 5.2, 5.4).
fn state_row(
    ui: &Ui,
    pass: &Pass<'_, '_>,
    memory: &mut Memory,
    tab_stop: Option<&str>,
    selected: &mut Option<String>,
    result: &mut StateMachineSequenceResponse,
) -> Vec<(usize, Response)> {
    let sequence = pass.sequence;
    let enabled: Vec<usize> = sequence
        .states
        .iter()
        .enumerate()
        .filter(|(_, state)| !state.disabled)
        .map(|(index, _)| index)
        .collect();
    let mut responses = Vec::new();
    let mut moved: Option<String> = None;
    for (index, state) in sequence.states.iter().enumerate() {
        let rect = state_rect(pass, index);
        let widget = pass.id.with(("state", &state.id));
        let is_stop = tab_stop == Some(state.id.as_str());
        let sense = if state.disabled {
            Sense::hover()
        } else if is_stop {
            Sense::click()
        } else {
            Sense::CLICK
        };
        let mut response = crate::common::press::once(ui.interact(rect, widget, sense));
        if !state.disabled {
            response = response.on_hover_cursor(CursorIcon::PointingHand);
        }
        let hint = sequence.state_hint.as_ref().and_then(|hint| hint(state));
        if let Some(text) = &hint {
            response = response.on_hover_text(text);
        }
        let current = sequence.current.as_deref() == Some(state.id.as_str());
        let is_selected = selected.as_deref() == Some(state.id.as_str()) && !state.disabled;
        access::widget_info(&response, &|| {
            WidgetInfo::labeled(Role::Button, !state.disabled, &state.label)
        });
        let mut description =
            describe_state(state, pass.initial, sequence.current.as_deref(), true);
        if let Some(text) = &hint {
            if !description.is_empty() {
                description.push(' ');
            }
            description.push_str(text);
        }
        access::accesskit_node(ui.ctx(), widget, &mut |node| {
            if !description.is_empty() {
                node.set_description(description.clone());
            }
            node.set_toggled(if is_selected {
                Toggled::True
            } else {
                Toggled::False
            });
            if current {
                node.set_aria_current(AriaCurrent::Step);
            }
        });
        if memory.pending.as_deref() == Some(state.id.as_str()) && !state.disabled {
            response.request_focus();
            memory.pending = None;
        }
        if response.gained_focus() {
            // A state reached by keyboard scrolls into a narrow row's view.
            response.scroll_to_me(None);
        }
        if response.has_focus() {
            memory.focused = Some(state.id.clone());
            if let Some(at) = enabled.iter().position(|&i| i == index) {
                let next = ui.input_mut(|input| {
                    let mut step = None;
                    if !input.modifiers.is_none() {
                        return step;
                    }
                    for (key, to) in [
                        (Key::ArrowRight, Some(at + 1)),
                        (Key::ArrowDown, Some(at + 1)),
                        (Key::ArrowLeft, at.checked_sub(1)),
                        (Key::ArrowUp, at.checked_sub(1)),
                        (Key::Home, Some(0)),
                        (Key::End, Some(enabled.len() - 1)),
                    ] {
                        if input.consume_key(Modifiers::NONE, key) {
                            // No wrapping: past an end, focus stays.
                            step = Some(to.unwrap_or(0).min(enabled.len() - 1));
                        }
                    }
                    step
                });
                if let Some(state) = next
                    .and_then(|next| enabled.get(next))
                    .and_then(|at| sequence.states.get(*at))
                {
                    moved = Some(state.id.clone());
                }
            }
            if ui.input_mut(|input| input.consume_key(Modifiers::SHIFT, Key::F10)) {
                result.context_menu = Some(SequenceContextMenu {
                    target: SequenceMenuTarget::State(state.id.clone()),
                    anchor: rect.left_bottom(),
                    keyboard: true,
                });
            }
        }
        if response.clicked() && !state.disabled {
            if !response.has_focus() {
                memory.focused = Some(state.id.clone());
                memory.pending = Some(state.id.clone());
                memory.pointer_focus = true;
            }
            if selected.as_deref() != Some(state.id.as_str()) {
                *selected = Some(state.id.clone());
            }
            result.state_action = Some(state.id.clone());
        }
        if response.secondary_clicked() {
            result.context_menu = Some(SequenceContextMenu {
                target: SequenceMenuTarget::State(state.id.clone()),
                anchor: response
                    .interact_pointer_pos()
                    .unwrap_or(rect.left_bottom()),
                keyboard: false,
            });
        }
        responses.push((index, response));
    }
    if let Some(next) = moved {
        // The arrow's target becomes the tab stop and takes focus next pass; egui's own
        // directional focus is turned away.
        ui.memory_mut(|m| m.move_focus(egui::FocusDirection::None));
        memory.focused = Some(next.clone());
        memory.pending = Some(next);
        memory.pointer_focus = false;
        ui.ctx().request_repaint();
    }
    responses
}

fn label_rect(pass: &Pass<'_, '_>, route: &super::sequence_layout::Route) -> Rect {
    Rect::from_min_size(
        pos2(route.label_x, route.label_y) + pass.origin,
        route.label_size,
    )
}

/// The transition labels: a focusable button per named transition, in the caller's order
/// (RC-STATE-MACHINE-VIEW-4.3, 5.1).
fn label_responses(
    ui: &Ui,
    pass: &Pass<'_, '_>,
    selected: &mut Option<String>,
    result: &mut StateMachineSequenceResponse,
) -> Vec<(usize, Response)> {
    let sequence = pass.sequence;
    let routes: HashMap<usize, &super::sequence_layout::Route> = pass
        .layout
        .routes
        .iter()
        .map(|route| (route.transition, route))
        .collect();
    let mut responses = Vec::new();
    for (at, transition) in sequence.transitions.iter().enumerate() {
        let Some(route) = routes.get(&at) else {
            continue;
        };
        let Some(label) = transition.label.as_deref().filter(|l| !l.trim().is_empty()) else {
            continue;
        };
        let rect = label_rect(pass, route);
        let widget = pass.id.with(("transition", &transition.id));
        let mut response = crate::common::press::once(ui.interact(rect, widget, Sense::click()))
            .on_hover_cursor(CursorIcon::PointingHand);
        let hint = sequence
            .transition_hint
            .as_ref()
            .and_then(|hint| hint(transition));
        if let Some(text) = &hint {
            response = response.on_hover_text(text);
        }
        let is_selected = selected.as_deref() == Some(transition.id.as_str());
        access::widget_info(&response, &|| {
            WidgetInfo::labeled(Role::Button, true, label)
        });
        let description = [transition.description.clone(), hint]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(" ");
        access::accesskit_node(ui.ctx(), widget, &mut |node| {
            if !description.is_empty() {
                node.set_description(description.clone());
            }
            node.set_toggled(if is_selected {
                Toggled::True
            } else {
                Toggled::False
            });
        });
        if response.clicked() {
            if !is_selected {
                *selected = Some(transition.id.clone());
            }
            result.transition_action = Some(transition.id.clone());
        }
        let keyed = response.has_focus()
            && ui.input_mut(|input| input.consume_key(Modifiers::SHIFT, Key::F10));
        if response.secondary_clicked() || keyed {
            result.context_menu = Some(SequenceContextMenu {
                target: SequenceMenuTarget::Transition(transition.id.clone()),
                anchor: if keyed {
                    rect.left_bottom()
                } else {
                    response
                        .interact_pointer_pos()
                        .unwrap_or(rect.left_bottom())
                },
                keyboard: keyed,
            });
        }
        responses.push((at, response));
    }
    responses
}

/// The chevron outline of a state button: a point on the right unless last, a notch on the
/// left unless first (`clip-path` on `.ui-state-machine-view__state`).
fn chevron(rect: Rect, first: bool, last: bool) -> Vec<Pos2> {
    let (l, r, t, b) = (rect.left(), rect.right(), rect.top(), rect.bottom());
    let middle = rect.center().y;
    let mut points = vec![pos2(l, t)];
    if last {
        points.extend([pos2(r, t), pos2(r, b)]);
    } else {
        points.extend([pos2(r - CHEVRON, t), pos2(r, middle), pos2(r - CHEVRON, b)]);
    }
    points.push(pos2(l, b));
    if !first {
        points.push(pos2(l + CHEVRON, middle));
    }
    points
}

/// Fills a chevron: the outline is star-shaped around its middle, so a fan from there covers it.
fn fill_chevron(points: &[Pos2], centre: Pos2, color: Color32) -> Mesh {
    let mut mesh = Mesh::default();
    mesh.colored_vertex(centre, color);
    for point in points {
        mesh.colored_vertex(*point, color);
    }
    #[expect(clippy::cast_possible_truncation, reason = "a handful of vertices")]
    let count = points.len() as u32;
    for at in 0..count {
        mesh.add_triangle(0, 1 + at, 1 + (at + 1) % count);
    }
    mesh
}

fn paint_states(
    ui: &Ui,
    pass: &Pass<'_, '_>,
    states: &[(usize, Response)],
    selected: Option<&str>,
    memory: &Memory,
) {
    let theme = pass.theme;
    let sequence = pass.sequence;
    let painter = ui.painter();
    let count = sequence.states.len();
    for (index, response) in states {
        let Some(state) = sequence.states.get(*index) else {
            continue;
        };
        let place = state_rect(pass, *index);
        let first = *index == 0;
        let last = *index + 1 == count;
        // `min-width: calc(100% + 12px)`: the point reaches into the next state's notch.
        let button = if last {
            place
        } else {
            Rect::from_min_size(place.min, place.size() + vec2(CHEVRON, 0.0))
        };
        let current = sequence.current.as_deref() == Some(state.id.as_str());
        let is_selected = selected == Some(state.id.as_str()) && !state.disabled;
        let fill = if current {
            theme.accent()
        } else if is_selected {
            Theme::mix(theme.raised(), theme.accent(), theme.tokens.tint)
        } else {
            theme.raised()
        };
        let ink = if current {
            theme.on_fill()
        } else if state.disabled {
            theme.muted()
        } else {
            theme.text()
        };
        let outline = if first && last {
            vec![
                button.left_top(),
                button.right_top(),
                button.right_bottom(),
                button.left_bottom(),
            ]
        } else {
            chevron(button, first, last)
        };
        painter.add(fill_chevron(&outline, button.center(), fill));
        painter.add(PathShape::closed_line(
            outline,
            PathStroke::new(1.0, theme.border_strong()),
        ));
        let parts = content(ui, sequence, pass.fonts, state);
        let size = parts.size();
        let mut x = button.center().x - size.x / 2.0;
        let middle = button.center().y;
        if let Some((glyph, glyph_size)) = parts.glyph {
            let tone = if current {
                ink
            } else {
                state.tone.map_or(ink, |tone| tone.color(theme))
            };
            glyph.paint(
                painter,
                Rect::from_min_size(pos2(x, middle - glyph_size / 2.0), Vec2::splat(glyph_size)),
                tone,
            );
            x += glyph_size + CONTENT_GAP;
        }
        let label_size = parts.label.size();
        painter.galley(pos2(x, middle - label_size.y / 2.0), parts.label, ink);
        x += label_size.x;
        if let Some(badge) = parts.badge {
            let rect = Rect::from_min_size(
                pos2(x + CONTENT_GAP, middle - parts.badge_size.y / 2.0),
                parts.badge_size,
            );
            badge.paint(ui, rect);
        }
        if response.has_focus() && !memory.pointer_focus {
            // `.ui-state-machine-view__state-position:focus-within { outline: 2px; offset 2px }`.
            paint_focus_halo(painter, place, 0.0.into(), theme);
        }
    }
}

fn paint_routes(
    ui: &Ui,
    pass: &Pass<'_, '_>,
    selected: Option<&str>,
    selected_transition: Option<&str>,
) {
    let theme = pass.theme;
    let transitions = pass.sequence.transitions;
    let priority = |route: &&super::sequence_layout::Route| {
        let Some(transition) = transitions.get(route.transition) else {
            return 0;
        };
        u8::from(Some(transition.id.as_str()) == selected_transition) * 2
            + u8::from(Some(transition.from.as_str()) == selected)
    };
    // Outgoing lines over ordinary ones, the selected line over those (RC-STATE-MACHINE-VIEW-4.4).
    let mut routes: Vec<&super::sequence_layout::Route> = pass.layout.routes.iter().collect();
    routes.sort_by_key(priority);
    let painter = ui.painter();
    for route in routes {
        let stroke = if priority(&route) > 0 {
            Stroke::new(2.0, theme.accent())
        } else {
            Stroke::new(1.5, theme.border_strong())
        };
        let shift = |points: &[Pos2]| -> Vec<Pos2> {
            points.iter().map(|point| *point + pass.origin).collect()
        };
        painter.add(PathShape::line(shift(&route.points), stroke));
        painter.add(PathShape::line(shift(&route.arrow), stroke));
    }
}

fn paint_labels(
    ui: &Ui,
    pass: &Pass<'_, '_>,
    labels: &[(usize, Response)],
    selected: Option<&str>,
    selected_transition: Option<&str>,
) {
    let theme = pass.theme;
    let painter = ui.painter();
    let routes: HashMap<usize, &super::sequence_layout::Route> = pass
        .layout
        .routes
        .iter()
        .map(|route| (route.transition, route))
        .collect();
    for (at, response) in labels {
        let (Some(transition), Some(route)) = (pass.sequence.transitions.get(*at), routes.get(at))
        else {
            continue;
        };
        let rect = label_rect(pass, route);
        let outgoing = Some(transition.from.as_str()) == selected;
        let corner = rusty_theme::radius(theme.tokens.radius_sm);
        painter.rect(
            rect,
            corner,
            if response.hovered() {
                theme.raised()
            } else if Some(transition.id.as_str()) == selected_transition {
                theme.selected()
            } else {
                theme.surface()
            },
            Stroke::new(
                1.0,
                if outgoing {
                    theme.accent()
                } else {
                    theme.border_strong()
                },
            ),
            StrokeKind::Inside,
        );
        let text = transition.label.clone().unwrap_or_default();
        let galley =
            ui.fonts_mut(|f| f.layout_no_wrap(text, pass.fonts.label.clone(), theme.text()));
        painter.galley(rect.center() - galley.size() / 2.0, galley, theme.text());
        if crate::focus_visible(response) {
            paint_focus_halo(painter, rect, corner, theme);
        }
    }
}

/// The focusable note of an empty sequence (RC-STATE-MACHINE-VIEW-6.4).
fn empty_note(
    ui: &mut Ui,
    sequence: &StateMachineSequence<'_>,
    theme: &Theme,
    memory: &mut Memory,
) -> Option<SequenceContextMenu> {
    let name = sequence
        .empty_label
        .clone()
        .unwrap_or_else(|| strings::STATE_MACHINE_EMPTY.to_owned());
    let text = sequence.empty_text.clone().unwrap_or_else(|| name.clone());
    let galley = ui.fonts_mut(|f| {
        f.layout(
            text,
            theme.font(theme.tokens.font_size_sm, Weight::Regular),
            theme.muted(),
            (ui.available_width() - EMPTY_PADDING.x * 2.0).max(1.0),
        )
    });
    let size = galley.size() + EMPTY_PADDING * 2.0;
    let (rect, response) =
        ui.allocate_exact_size(vec2(ui.available_width(), size.y), Sense::click());
    access::widget_info(&response, &|| WidgetInfo::labeled(Role::Note, true, &name));
    if let Some(text) = &sequence.empty_text {
        access::accesskit_node(ui.ctx(), response.id, &mut |node| {
            node.set_description(text.clone());
        });
    }
    if memory.pending_note {
        response.request_focus();
        memory.pending_note = false;
    }
    let corner = rusty_theme::radius(theme.tokens.radius_sm);
    let mut shapes = Vec::new();
    crate::field::dashed_frame(&mut shapes, rect, Stroke::new(1.0, theme.border_strong()));
    ui.painter().extend(shapes);
    ui.painter()
        .galley(rect.min + EMPTY_PADDING, galley, theme.muted());
    if crate::focus_visible(&response) {
        paint_focus_halo(ui.painter(), rect, corner, theme);
    }
    let keyed =
        response.has_focus() && ui.input_mut(|input| input.consume_key(Modifiers::SHIFT, Key::F10));
    (response.secondary_clicked() || keyed).then(|| SequenceContextMenu {
        target: SequenceMenuTarget::Background,
        anchor: if keyed {
            rect.left_bottom()
        } else {
            response
                .interact_pointer_pos()
                .unwrap_or(rect.left_bottom())
        },
        keyboard: keyed,
    })
}

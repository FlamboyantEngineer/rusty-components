//! State machine view: states and transitions as plain data, drawn as a graph on the diagram
//! canvas (`StateMachineGraph`) with the states laid out in layers from the initial state
//! (`specs/STATE-MACHINE-VIEW.md`).

mod graph;
mod sequence;
mod sequence_layout;

pub use graph::{StateMachineGraph, StateMachineGraphResponse};
pub use sequence::{
    SequenceContextMenu, SequenceMenuTarget, StateMachineSequence, StateMachineSequenceResponse,
};
pub use sequence_layout::{SequenceDensity, SequenceGeometry, SequenceSize};

use crate::{Tone, strings};

/// A state (`StateMachineState`).
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "persistence", derive(serde::Serialize, serde::Deserialize))]
pub struct StateMachineState {
    /// Unique among the states (a transition may share it).
    pub id: String,
    /// What the state is called.
    pub label: String,
    /// The machine can end in this state.
    pub is_final: bool,
    /// A position the reader gave the state in edit mode; without it the layout places it.
    pub position: Option<(f32, f32)>,
    /// Read after the machine status in the state's description.
    pub description: Option<String>,
    /// A sequence state that cannot be focused, selected or activated (`isDisabled`).
    pub disabled: bool,
    /// The owner's own status name, such as `pending` (`status`); the sequence reads its tone.
    pub status: Option<String>,
    /// The status's tone (`tone`): colors a sequence state's adornment.
    pub tone: Option<Tone>,
    /// A structural count after the label in the sequence, shown exactly, zero included.
    pub count: Option<u32>,
    /// A notification count, shown only when positive and capped at 9+; `count` wins.
    pub notification_count: Option<u32>,
    /// What the shown count is read as; `<n> items` by default.
    pub count_label: Option<String>,
}

impl StateMachineState {
    /// A state `id` called `label`.
    pub fn new(id: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            is_final: false,
            position: None,
            description: None,
            disabled: false,
            status: None,
            tone: None,
            count: None,
            notification_count: None,
            count_label: None,
        }
    }

    /// Makes a sequence state unavailable (`isDisabled`).
    #[must_use]
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// The owner's status name and its tone (`status`, `tone`).
    #[must_use]
    pub fn status(mut self, status: impl Into<String>, tone: Tone) -> Self {
        self.status = Some(status.into());
        self.tone = Some(tone);
        self
    }

    /// A structural count (`count`).
    #[must_use]
    pub fn count(mut self, count: u32) -> Self {
        self.count = Some(count);
        self
    }

    /// A notification count (`notificationCount`).
    #[must_use]
    pub fn notification_count(mut self, count: u32) -> Self {
        self.notification_count = Some(count);
        self
    }

    /// What the shown count is read as (`countLabel`).
    #[must_use]
    pub fn count_label(mut self, label: impl Into<String>) -> Self {
        self.count_label = Some(label.into());
        self
    }

    /// Marks a state the machine ends in (`isFinal`).
    #[must_use]
    pub fn final_state(mut self) -> Self {
        self.is_final = true;
        self
    }

    /// Places the state at `x`, `y` instead of the layout.
    #[must_use]
    pub fn at(mut self, x: f32, y: f32) -> Self {
        self.position = Some((x, y));
        self
    }

    /// Its description.
    #[must_use]
    pub fn description(mut self, description: impl Into<String>) -> Self {
        self.description = Some(description.into());
        self
    }
}

/// A transition from one state to another (`StateMachineTransition`).
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "persistence", derive(serde::Serialize, serde::Deserialize))]
pub struct StateMachineTransition {
    /// Unique among the transitions (a state may share it).
    pub id: String,
    /// The state it leaves.
    pub from: String,
    /// The state it reaches.
    pub to: String,
    /// The event or action that takes the machine across.
    pub label: Option<String>,
    /// The sequence label's description, such as its rules (`description`).
    pub description: Option<String>,
}

impl StateMachineTransition {
    /// A transition `id` from `from` to `to`.
    pub fn new(id: impl Into<String>, from: impl Into<String>, to: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            from: from.into(),
            to: to.into(),
            label: None,
            description: None,
        }
    }

    /// Its description, read on its sequence label.
    #[must_use]
    pub fn description(mut self, description: impl Into<String>) -> Self {
        self.description = Some(description.into());
        self
    }

    /// Its label.
    #[must_use]
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// Its label, unless that is blank: a transition without one draws no label.
    pub(crate) fn shown_label(&self) -> Option<&str> {
        self.label
            .as_deref()
            .filter(|label| !label.trim().is_empty())
    }
}

/// A transition the reader asks for in edit mode; the owner gives it an id and a label.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StateMachineTransitionRequest {
    /// The state it leaves.
    pub from: String,
    /// The state it reaches.
    pub to: String,
}

/// A notification count caps at this value, shown as `9+`.
pub(crate) const NOTIFICATION_COUNT_MAX: u32 = 9;

/// Which count a state shows (`getStateCount`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum StateCount {
    /// Shown exactly, zero included.
    Structural(u32),
    /// Positive, capped at 9+.
    Notification(u32),
}

impl StateCount {
    pub(crate) fn of(state: &StateMachineState) -> Option<Self> {
        if let Some(count) = state.count {
            return Some(Self::Structural(count));
        }
        state
            .notification_count
            .filter(|count| *count > 0)
            .map(Self::Notification)
    }

    pub(crate) fn value(self) -> u32 {
        match self {
            Self::Structural(count) | Self::Notification(count) => count,
        }
    }

    /// The badge text.
    pub(crate) fn text(self) -> String {
        match self {
            Self::Notification(count) if count > NOTIFICATION_COUNT_MAX => {
                format!("{NOTIFICATION_COUNT_MAX}+")
            }
            Self::Structural(_) | Self::Notification(_) => self.value().to_string(),
        }
    }
}

/// A state's description: the machine status (current, initial, final), then its own
/// description, then the shown count when `with_count` (`describeState`,
/// RC-STATE-MACHINE-VIEW-1.2, 6.1, 6.2).
pub(crate) fn describe_state(
    state: &StateMachineState,
    initial: Option<&str>,
    current: Option<&str>,
    with_count: bool,
) -> String {
    let id = Some(state.id.as_str());
    let count = with_count
        .then(|| StateCount::of(state))
        .flatten()
        .map(|count| {
            state
                .count_label
                .clone()
                .unwrap_or_else(|| strings::item_count(count.value()))
        });
    [
        (id == current).then(|| strings::STATE_MACHINE_CURRENT.to_owned()),
        (id == initial).then(|| strings::STATE_MACHINE_INITIAL.to_owned()),
        state
            .is_final
            .then(|| strings::STATE_MACHINE_FINAL.to_owned()),
        state.description.clone(),
        count,
    ]
    .into_iter()
    .flatten()
    .filter(|part| !part.is_empty())
    .collect::<Vec<_>>()
    .join(" ")
}

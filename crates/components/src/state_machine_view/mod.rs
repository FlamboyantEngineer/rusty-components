//! State machine view: states and transitions as plain data, drawn as a graph on the diagram
//! canvas (`StateMachineGraph`) with the states laid out in layers from the initial state
//! (`specs/STATE-MACHINE-VIEW.md`).

mod graph;

pub use graph::{StateMachineGraph, StateMachineGraphResponse};

use crate::strings;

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
        }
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
}

impl StateMachineTransition {
    /// A transition `id` from `from` to `to`.
    pub fn new(id: impl Into<String>, from: impl Into<String>, to: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            from: from.into(),
            to: to.into(),
            label: None,
        }
    }

    /// Its label.
    #[must_use]
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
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

/// A state's description: the machine status (current, initial, final), then its own
/// description (`describeState`, RC-STATE-MACHINE-VIEW-1.2).
pub(crate) fn describe_state(
    state: &StateMachineState,
    initial: Option<&str>,
    current: Option<&str>,
) -> String {
    let id = Some(state.id.as_str());
    [
        (id == current).then_some(strings::STATE_MACHINE_CURRENT),
        (id == initial).then_some(strings::STATE_MACHINE_INITIAL),
        state.is_final.then_some(strings::STATE_MACHINE_FINAL),
        state.description.as_deref(),
    ]
    .into_iter()
    .flatten()
    .filter(|part| !part.is_empty())
    .collect::<Vec<_>>()
    .join(" ")
}

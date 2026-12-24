//! What presses and keys do to the selection of a table, a list view and a tree (RC-TABLE-3.1,
//! RC-LIST-ROW-3.3, RC-TREE-3.2): one set of rules over a set of keys.

use std::collections::BTreeSet;

use egui::Modifiers;

use crate::{SelectionBehavior, SelectionMode};

/// The row Shift extends the selection from, and the row it last extended to.
#[derive(Clone, Debug, Default)]
pub(crate) struct Range {
    anchor: Option<String>,
    extended_to: Option<String>,
}

impl Range {
    /// A range that starts at `key`.
    fn at(key: &str) -> Self {
        Self {
            anchor: Some(key.to_owned()),
            extended_to: Some(key.to_owned()),
        }
    }
}

/// What a move of focus does to the selection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Select {
    /// The row focus reaches replaces it, where a press would.
    Follow,
    /// It extends to the row focus reaches.
    Extend,
    /// Nothing.
    Keep,
}

impl Select {
    /// What the keys that move between rows do with `modifiers` held: Shift extends, and Ctrl or
    /// Cmd moves focus alone.
    pub(crate) fn with(modifiers: Modifiers) -> Self {
        if modifiers.shift {
            Self::Extend
        } else if modifiers.command {
            Self::Keep
        } else {
            Self::Follow
        }
    }
}

/// Whether a press with `modifiers` toggles its row, rather than selecting it alone or up to it.
pub(crate) fn toggles(
    mode: SelectionMode,
    behavior: SelectionBehavior,
    modifiers: Modifiers,
) -> bool {
    match behavior {
        SelectionBehavior::Replace => modifiers.command,
        SelectionBehavior::Toggle => !(modifiers.shift && mode == SelectionMode::Multiple),
    }
}

/// The keys from `from` to `to`, either way round, in the order of `keys`; `None` unless both are
/// among them.
pub(crate) fn between(keys: &[&str], from: &str, to: &str) -> Option<Vec<String>> {
    let from = keys.iter().position(|key| *key == from)?;
    let to = keys.iter().position(|key| *key == to)?;
    let range = keys.get(from.min(to)..=from.max(to))?;
    Some(range.iter().map(|key| (*key).to_owned()).collect())
}

/// Deselects every row, as Escape does.
pub(crate) fn clear(selection: &mut Selecting<'_>) -> bool {
    *selection.range = Range::default();
    selection.set(BTreeSet::new())
}

/// A selection a press or a key changes. Each change answers whether `selected` differs after it.
pub(crate) struct Selecting<'s> {
    pub mode: SelectionMode,
    pub behavior: SelectionBehavior,
    /// The last selected row stays selected.
    pub disallow_empty: bool,
    pub range: &'s mut Range,
    pub selected: &'s mut BTreeSet<String>,
    /// The rows a range from one key to another holds; `None` where either is not shown.
    pub between: &'s dyn Fn(&str, &str) -> Option<Vec<String>>,
    pub enabled: &'s dyn Fn(&str) -> bool,
}

impl Selecting<'_> {
    /// Selects or deselects `key`; a selected one starts a range.
    pub(crate) fn toggle(&mut self, key: &str) -> bool {
        let is_last = self.selected.len() == 1 && self.selected.contains(key);
        if !(self.enabled)(key) || (self.disallow_empty && is_last) {
            return false;
        }
        let changed = self.mode.toggle(self.selected, key);
        if self.selected.contains(key) {
            *self.range = Range::at(key);
        }
        changed
    }

    /// Selects `key` alone.
    pub(crate) fn replace(&mut self, key: &str) -> bool {
        if self.mode == SelectionMode::None || !(self.enabled)(key) {
            return false;
        }
        *self.range = Range::at(key);
        self.set(BTreeSet::from([key.to_owned()]))
    }

    /// Selects the rows from the range's start to `key` in place of those selected from it last;
    /// the other selected rows stay. With no row pressed yet, or one no longer shown, the range
    /// starts at `key`.
    pub(crate) fn extend(&mut self, key: &str) -> bool {
        let anchor = self.range.anchor.as_deref().unwrap_or(key);
        let mut next = self.selected.clone();
        let rows = if let Some(rows) = (self.between)(anchor, key) {
            let last = self.range.extended_to.as_deref();
            for known in last
                .and_then(|last| (self.between)(anchor, last))
                .unwrap_or_default()
            {
                next.remove(&known);
            }
            self.range.anchor = Some(anchor.to_owned());
            self.range.extended_to = Some(key.to_owned());
            rows
        } else {
            *self.range = Range::at(key);
            vec![key.to_owned()]
        };
        next.extend(rows.into_iter().filter(|row| (self.enabled)(row)));
        self.set(next)
    }

    /// Adds `keys`, as Ctrl+A does.
    pub(crate) fn select_all(&mut self, keys: impl IntoIterator<Item = String>) -> bool {
        *self.range = Range::default();
        let before = self.selected.len();
        self.selected.extend(keys);
        self.selected.len() != before
    }

    /// A press on `key` where presses select.
    pub(crate) fn press(&mut self, modifiers: Modifiers, key: &str) -> bool {
        if toggles(self.mode, self.behavior, modifiers) {
            self.toggle(key)
        } else if modifiers.shift && self.mode == SelectionMode::Multiple {
            self.extend(key)
        } else {
            self.replace(key)
        }
    }

    /// A key moved focus to `key`: Shift extends the selection there, and where a press replaces
    /// the selection, it follows focus.
    pub(crate) fn moved(&mut self, select: Select, key: &str) -> bool {
        if select == Select::Extend && self.mode == SelectionMode::Multiple {
            self.extend(key)
        } else if select != Select::Keep && self.behavior == SelectionBehavior::Replace {
            self.replace(key)
        } else {
            false
        }
    }

    fn set(&mut self, next: BTreeSet<String>) -> bool {
        let changed = *self.selected != next;
        *self.selected = next;
        changed
    }
}

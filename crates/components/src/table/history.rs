//! A bounded undo and redo history of a table's cell edits (`useTableEditHistory`,
//! RC-TABLE-17). The owner keeps it beside its rows and hands it to [`super::Table::edit_history`];
//! the table records each commit as an entry and reports undo and redo as ordinary
//! [`super::TableResponse::cells_changed`] for the owner to apply.

use super::CellChange;

/// Which way an entry is applied: back to its `before` values, or forward to its `value`s.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Step {
    Undo,
    Redo,
}

/// Undo and redo of a table's cell edits (`TableEditHistory`), for
/// [`super::Table::edit_history`] and the owner's toolbar buttons.
#[derive(Clone, Debug)]
pub struct EditHistory {
    past: Vec<Vec<CellChange>>,
    future: Vec<Vec<CellChange>>,
    limit: usize,
    pending: Option<Step>,
}

impl Default for EditHistory {
    fn default() -> Self {
        Self::new()
    }
}

impl EditHistory {
    /// A history keeping the latest 100 entries.
    pub fn new() -> Self {
        Self::with_limit(100)
    }

    /// A history keeping the latest `limit` entries (at least one); the oldest go first
    /// (`limit`).
    pub fn with_limit(limit: usize) -> Self {
        Self {
            past: Vec::new(),
            future: Vec::new(),
            limit: limit.max(1),
            pending: None,
        }
    }

    /// An entry waits to be undone. It counts entries, not whether they still apply.
    pub fn can_undo(&self) -> bool {
        !self.past.is_empty()
    }

    /// An undone entry waits to be redone.
    pub fn can_redo(&self) -> bool {
        !self.future.is_empty()
    }

    /// Reverts the latest entry: the table holding the history reports its `before` values in
    /// [`super::TableResponse::cells_changed`], this pass if it is shown after this call, else
    /// the next.
    pub fn undo(&mut self) {
        self.pending = Some(Step::Undo);
    }

    /// Applies the latest undone entry again, as [`EditHistory::undo`] does.
    pub fn redo(&mut self) {
        self.pending = Some(Step::Redo);
    }

    /// Forgets every entry, such as when the owner replaces its rows (`clear`, `resetKey`).
    pub fn clear(&mut self) {
        self.past.clear();
        self.future.clear();
        self.pending = None;
    }

    /// Records one report of changed cells as an entry, forgetting the undone ones.
    pub(super) fn record(&mut self, changes: &[CellChange]) {
        if changes.is_empty() {
            return;
        }
        self.past.push(changes.to_vec());
        let over = self.past.len().saturating_sub(self.limit);
        self.past.drain(..over);
        self.future.clear();
    }

    /// The step waiting to be applied, taken.
    pub(super) fn take_pending(&mut self) -> Option<Step> {
        self.pending.take()
    }

    /// Asks for `step` from the table's keys.
    pub(super) fn ask(&mut self, step: Step) {
        self.pending = Some(step);
    }

    /// Steps entries from the top of one side until one applies: `apply` returns the changes of
    /// an entry it could apply, and an entry none of whose cells apply is dropped. The applied
    /// part moves to the other side and is returned.
    pub(super) fn step(
        &mut self,
        step: Step,
        mut apply: impl FnMut(&[CellChange]) -> Vec<CellChange>,
    ) -> Vec<CellChange> {
        let (from, to) = match step {
            Step::Undo => (&mut self.past, &mut self.future),
            Step::Redo => (&mut self.future, &mut self.past),
        };
        while let Some(entry) = from.pop() {
            let applied = apply(&entry);
            if !applied.is_empty() {
                to.push(applied.clone());
                return applied;
            }
        }
        Vec::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::table::CellValue;

    fn change(row: &str, before: f64, value: f64) -> CellChange {
        CellChange {
            row: row.to_owned(),
            column: "n".to_owned(),
            before: CellValue::Number(before),
            value: CellValue::Number(value),
        }
    }

    #[test]
    fn keeps_the_latest_entries_and_forgets_undone_ones_on_record() {
        // RC-TABLE-17.1, RC-TABLE-17.3
        let mut history = EditHistory::with_limit(2);
        for at in 0..3 {
            history.record(&[change("a", f64::from(at), f64::from(at + 1))]);
        }
        assert_eq!(history.past.len(), 2);
        assert_eq!(history.past[0], [change("a", 1.0, 2.0)]);
        let _ = history.step(Step::Undo, <[CellChange]>::to_vec);
        assert!(history.can_redo());
        history.record(&[change("b", 0.0, 1.0)]);
        assert!(!history.can_redo());
        history.record(&[]);
        assert_eq!(history.past.len(), 2);
    }

    #[test]
    fn an_entry_that_no_longer_applies_is_dropped() {
        // RC-TABLE-17.3
        let mut history = EditHistory::new();
        history.record(&[change("a", 0.0, 1.0)]);
        history.record(&[change("gone", 0.0, 1.0)]);
        let mut seen = Vec::new();
        let applied = history.step(Step::Undo, |entry| {
            seen.push(entry[0].row.clone());
            entry.iter().filter(|c| c.row != "gone").cloned().collect()
        });
        assert_eq!(applied, [change("a", 0.0, 1.0)]);
        assert_eq!(seen, ["gone", "a"]);
        assert!(!history.can_undo());
        assert_eq!(history.future, [vec![change("a", 0.0, 1.0)]]);
    }
}

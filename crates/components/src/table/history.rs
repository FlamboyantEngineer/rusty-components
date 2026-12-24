//! A bounded undo and redo history of a table's cell edits (`useTableEditHistory`,
//! RC-TABLE-17). The owner keeps it beside its rows and hands it to [`super::Table::edit_history`];
//! the table records each commit as an entry and reports undo and redo as ordinary
//! [`super::TableResponse::cells_changed`] for the owner to apply.

use std::collections::BTreeMap;

use super::{CellChange, CellValue};

/// Which way an entry is applied: back to its `before` values, or forward to its `value`s.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Step {
    Undo,
    Redo,
}

/// What the table reported for one cell that the owner's rows do not hold yet.
#[derive(Clone, Debug)]
struct Reported {
    /// The value the rows held at the last report or landing.
    seen: CellValue,
    /// The values reported since, oldest first.
    waiting: Vec<CellValue>,
}

impl Reported {
    /// Drops what `held`, the rows' value now, settles; false once nothing waits. A value nobody
    /// reported was set elsewhere and ends the wait.
    fn settle(&mut self, held: &CellValue) -> bool {
        if *held != self.seen {
            let landed = self.waiting.iter().position(|value| value == held);
            self.waiting
                .drain(..landed.map_or(self.waiting.len(), |at| at + 1));
            self.seen = held.clone();
        }
        !self.waiting.is_empty()
    }
}

/// The reports on their way into the owner's rows, by row key and column id.
#[derive(Clone, Debug, Default)]
struct ReportedCells(BTreeMap<(String, String), Reported>);

impl ReportedCells {
    /// The value a cell holds or, while the owner has yet to apply reports, will hold.
    fn read(&self, change: &CellChange, held: &CellValue) -> CellValue {
        self.0
            .get(&(change.row.clone(), change.column.clone()))
            .and_then(|reported| reported.waiting.last())
            .unwrap_or(held)
            .clone()
    }

    /// Notes that the value of `change` was reported for a cell where the rows hold `held`.
    fn report(&mut self, change: &CellChange, held: CellValue) {
        self.0
            .entry((change.row.clone(), change.column.clone()))
            .or_insert_with(|| Reported {
                seen: held,
                waiting: Vec::new(),
            })
            .waiting
            .push(change.value.clone());
    }

    /// Stops waiting for the value of `change`.
    fn forget(&mut self, change: &CellChange) {
        let cell = (change.row.clone(), change.column.clone());
        if let Some(reported) = self.0.get_mut(&cell) {
            if let Some(at) = reported.waiting.iter().rposition(|v| *v == change.value) {
                reported.waiting.remove(at);
            }
            if reported.waiting.is_empty() {
                self.0.remove(&cell);
            }
        }
    }
}

/// Undo and redo of a table's cell edits (`TableEditHistory`), for
/// [`super::Table::edit_history`] and the owner's toolbar buttons.
#[derive(Clone, Debug)]
pub struct EditHistory {
    past: Vec<Vec<CellChange>>,
    future: Vec<Vec<CellChange>>,
    limit: usize,
    pending: Option<Step>,
    /// The last step applied since an edit was recorded.
    stepped: Option<Step>,
    /// The values on their way into the owner's rows, by row key and column id (RC-TABLE-17.3).
    reported: ReportedCells,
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
            stepped: None,
            reported: ReportedCells::default(),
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
        self.stepped = None;
        self.reported.0.clear();
    }

    /// Takes back changes the table reported in [`super::TableResponse::cells_changed`] that the
    /// owner will not put into its rows, now or once its server answered: no undo or redo
    /// reports them again, and an edit made on top of one goes back to the value before it
    /// (`onCellsChange` answering `false`, RC-TABLE-17.4).
    pub fn refuse(&mut self, changes: &[CellChange]) {
        for change in changes {
            self.reported.forget(change);
            let undone = reversed(change);
            // An undo's report is the reverse of its entry, which waits to be redone.
            let is_undo = self.stepped == Some(Step::Undo);
            if is_undo && take_change(&mut self.future, &undone).is_some() {
                continue;
            }
            if let Some(at) = take_change(&mut self.past, change) {
                let mut later = self.past.iter_mut().skip(at + 1).flatten();
                if let Some(next) =
                    later.find(|next| next.row == change.row && next.column == change.column)
                {
                    next.before = change.before.clone();
                }
            } else if !is_undo {
                let _ = take_change(&mut self.future, &undone);
            }
        }
        for entries in [&mut self.past, &mut self.future] {
            for entry in entries.iter_mut() {
                entry.retain(|change| change.before != change.value);
            }
            entries.retain(|entry| !entry.is_empty());
        }
    }

    /// Whether a report waits for the owner's rows, or a step to be applied.
    pub(super) fn needs_rows(&self) -> bool {
        self.pending.is_some() || !self.reported.0.is_empty()
    }

    /// Compares every waiting report with the owner's rows; `held` reads a cell's value by row key
    /// and column id, or `None` when the cell is gone.
    pub(super) fn settle(&mut self, held: impl Fn(&str, &str) -> Option<CellValue>) {
        self.reported.0.retain(|(row, column), reported| {
            held(row, column).is_some_and(|held| reported.settle(&held))
        });
    }

    /// Records one report of changed cells as an entry, forgetting the undone ones. A cell whose
    /// earlier report is still on its way changes from that report's value.
    pub(super) fn record(&mut self, changes: &mut [CellChange]) {
        for change in changes.iter_mut() {
            let held = change.before.clone();
            change.before = self.reported.read(change, &held);
            self.reported.report(change, held);
        }
        let entry: Vec<CellChange> = changes
            .iter()
            .filter(|change| change.before != change.value)
            .cloned()
            .collect();
        if entry.is_empty() {
            return;
        }
        self.stepped = None;
        self.past.push(entry);
        let over = self.past.len().saturating_sub(self.limit);
        self.past.drain(..over);
        self.future.clear();
    }

    /// The step waiting to be applied, taken.
    pub(super) fn take_pending(&mut self) -> Option<Step> {
        self.pending.take()
    }

    /// Applies `step` and returns the changes to report: those of its entry whose cell `writes`
    /// takes and still holds the value the entry left, or will once the owner applies what was
    /// reported.
    pub(super) fn apply(
        &mut self,
        step: Step,
        writes: impl Fn(&CellChange) -> bool,
        held: impl Fn(&str, &str) -> Option<CellValue>,
    ) -> Vec<CellChange> {
        let mut reported = std::mem::take(&mut self.reported);
        let report = |change: &CellChange| match step {
            Step::Undo => reversed(change),
            Step::Redo => change.clone(),
        };
        let applied = self.step(step, |entry| {
            let holds = |change: &&CellChange| {
                held(&change.row, &change.column)
                    .is_some_and(|held| reported.read(change, &held) == report(change).before)
            };
            let writable = entry.iter().filter(|change| writes(change));
            writable.filter(holds).cloned().collect()
        });
        let changes: Vec<CellChange> = applied.iter().map(report).collect();
        for change in &changes {
            if let Some(held) = held(&change.row, &change.column) {
                reported.report(change, held);
            }
        }
        self.reported = reported;
        changes
    }

    /// Steps entries from the top of one side until one applies: `apply` returns the changes of
    /// an entry it could apply, and an entry none of whose cells apply is dropped. The applied
    /// part moves to the other side and is returned.
    fn step(
        &mut self,
        step: Step,
        mut apply: impl FnMut(&[CellChange]) -> Vec<CellChange>,
    ) -> Vec<CellChange> {
        self.stepped = Some(step);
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

/// The change an undo reports: `change` with its values swapped.
fn reversed(change: &CellChange) -> CellChange {
    CellChange {
        before: change.value.clone(),
        value: change.before.clone(),
        ..change.clone()
    }
}

/// Removes the latest change equal to `change` from `entries`; returns its entry's place.
fn take_change(entries: &mut [Vec<CellChange>], change: &CellChange) -> Option<usize> {
    let at = entries.iter().rposition(|entry| entry.contains(change))?;
    entries.get_mut(at)?.retain(|other| other != change);
    Some(at)
}

#[cfg(test)]
mod tests {
    use super::*;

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
            history.record(&mut [change("a", f64::from(at), f64::from(at + 1))]);
        }
        assert_eq!(history.past.len(), 2);
        assert_eq!(history.past[0], [change("a", 1.0, 2.0)]);
        let _ = history.step(Step::Undo, <[CellChange]>::to_vec);
        assert!(history.can_redo());
        history.record(&mut [change("b", 0.0, 1.0)]);
        assert!(!history.can_redo());
        history.record(&mut []);
        assert_eq!(history.past.len(), 2);
    }

    #[test]
    fn an_entry_that_no_longer_applies_is_dropped() {
        // RC-TABLE-17.3
        let mut history = EditHistory::new();
        history.record(&mut [change("a", 0.0, 1.0)]);
        history.record(&mut [change("gone", 0.0, 1.0)]);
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

    #[test]
    fn a_refusal_after_later_edits_leaves_the_values_the_rows_hold() {
        // RC-TABLE-17.4: 0 to 1 is refused once 1 to 2 was reported, then an undo is refused.
        let mut history = EditHistory::new();
        history.record(&mut [change("a", 0.0, 1.0)]);
        let mut second = [change("a", 0.0, 2.0)];
        history.record(&mut second);
        assert_eq!(second, [change("a", 1.0, 2.0)]);
        history.refuse(&[change("a", 0.0, 1.0)]);
        assert_eq!(history.past, [vec![change("a", 0.0, 2.0)]]);
        let held = |_: &str, _: &str| Some(CellValue::Number(2.0));
        history.settle(held);
        let undone = history.apply(Step::Undo, |_| true, held);
        assert_eq!(undone, [change("a", 2.0, 0.0)]);
        history.refuse(&undone);
        assert!(!history.can_undo());
        assert!(!history.can_redo());
        assert!(!history.needs_rows());
    }
}

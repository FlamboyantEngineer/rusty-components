//! The column layout: the order and hidden columns the reader set, pinned groups, moves and the
//! runs of column groups (RC-TABLE-8).

use std::collections::{BTreeSet, HashSet};

/// Which edge a column sticks to while the table scrolls sideways (`pin`, RC-TABLE-8.6).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "persistence", derive(serde::Serialize, serde::Deserialize))]
pub enum ColumnPin {
    /// Among the first columns, held at the start.
    Start,
    /// Among the last columns, held at the end.
    End,
}

/// Where a moved column lands beside another.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "persistence", derive(serde::Serialize, serde::Deserialize))]
pub enum ColumnPosition {
    /// Before the target.
    Before,
    /// After the target.
    After,
}

/// The column order and the hidden columns the reader set (`ColumnLayout`, RC-TABLE-8.2); the
/// widths live in [`crate::TableState::widths`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "persistence", derive(serde::Serialize, serde::Deserialize))]
pub struct ColumnLayout {
    /// Column ids in display order; columns it does not list follow in their declared order.
    pub order: Vec<String>,
    /// Hidden column ids.
    pub hidden: BTreeSet<String>,
}

/// The declared columns in the layout's order: listed ids first, each once, then the others in
/// declared order; unknown ids are ignored (RC-TABLE-8.2, RC-TABLE-8.8).
pub fn ordered_columns<S: AsRef<str>>(ids: &[S], layout: &ColumnLayout) -> Vec<usize> {
    let mut placed = vec![false; ids.len()];
    let mut order = Vec::with_capacity(ids.len());
    for listed in &layout.order {
        if let Some(at) = ids.iter().position(|id| id.as_ref() == listed)
            && let Some(slot) = placed.get_mut(at)
            && !*slot
        {
            *slot = true;
            order.push(at);
        }
    }
    order.extend(
        placed
            .iter()
            .enumerate()
            .filter(|(_, placed)| !**placed)
            .map(|(at, _)| at),
    );
    order
}

/// The drawn columns: the layout's order without the hidden columns, start-pinned columns first
/// and end-pinned columns last, each group keeping its order (RC-TABLE-8.6, RC-TABLE-8.8).
pub fn arrange_columns<S: AsRef<str>>(
    ids: &[S],
    pins: &[Option<ColumnPin>],
    layout: &ColumnLayout,
) -> Vec<usize> {
    let shown: Vec<usize> = ordered_columns(ids, layout)
        .into_iter()
        .filter(|at| {
            ids.get(*at)
                .is_some_and(|id| !layout.hidden.contains(id.as_ref()))
        })
        .collect();
    let group = |pin: Option<ColumnPin>| {
        shown
            .iter()
            .copied()
            .filter(move |at| pins.get(*at).copied().flatten() == pin)
    };
    group(Some(ColumnPin::Start))
        .chain(group(None))
        .chain(group(Some(ColumnPin::End)))
        .collect()
}

/// The layout with `column` placed before or after `target`, or `None` when they are pinned to
/// different edges, either is unknown, or nothing would move (RC-TABLE-8.4, RC-TABLE-8.8).
pub fn move_column<S: AsRef<str>>(
    ids: &[S],
    pins: &[Option<ColumnPin>],
    layout: &ColumnLayout,
    column: &str,
    target: &str,
    position: ColumnPosition,
) -> Option<ColumnLayout> {
    let find = |id: &str| ids.iter().position(|known| known.as_ref() == id);
    let (from, to) = (find(column)?, find(target)?);
    if from == to || pins.get(from).copied().flatten() != pins.get(to).copied().flatten() {
        return None;
    }
    let mut order = ordered_columns(ids, layout);
    let before = order.clone();
    order.retain(|at| *at != from);
    let at = order.iter().position(|at| *at == to)?;
    let at = match position {
        ColumnPosition::Before => at,
        ColumnPosition::After => at + 1,
    };
    order.insert(at, from);
    (order != before).then(|| {
        let order = order
            .iter()
            .filter_map(|at| ids.get(*at).map(|id| id.as_ref().to_owned()))
            .collect();
        ColumnLayout {
            order: with_absent(order, ids, &layout.order),
            hidden: layout.hidden.clone(),
        }
    })
}

/// How many ids of columns the table does not have now an order keeps, the last ones, so removed
/// columns do not pile up.
const ABSENT_LIMIT: usize = 200;

/// `order` with the ids of `stored` that no given column has put back, each after the id it
/// followed: a column that is away for a while comes back where the reader left it
/// (RC-TABLE-8.2).
fn with_absent<S: AsRef<str>>(mut order: Vec<String>, ids: &[S], stored: &[String]) -> Vec<String> {
    let known: HashSet<&str> = ids.iter().map(AsRef::as_ref).collect();
    let mut seen = HashSet::new();
    let stored: Vec<&String> = stored
        .iter()
        .filter(|id| seen.insert(id.as_str()))
        .collect();
    let absent = |id: &str| !known.contains(id);
    let mut over = stored
        .iter()
        .filter(|id| absent(id))
        .count()
        .saturating_sub(ABSENT_LIMIT);
    let mut previous: Option<&String> = None;
    for id in stored {
        if absent(id) {
            if over > 0 {
                over -= 1;
                continue;
            }
            let after = previous.and_then(|previous| order.iter().position(|id| id == previous));
            order.insert(after.map_or(0, |at| at + 1), id.clone());
        }
        previous = Some(id);
    }
    order
}

/// The layout with `column` moved one drawn column along (`step` -1 or 1) within its pinned
/// group, or `None` at the group's edge (RC-TABLE-8.5).
pub fn step_column<S: AsRef<str>>(
    ids: &[S],
    pins: &[Option<ColumnPin>],
    layout: &ColumnLayout,
    column: &str,
    step: isize,
) -> Option<ColumnLayout> {
    let drawn = arrange_columns(ids, pins, layout);
    let at = drawn
        .iter()
        .position(|index| ids.get(*index).is_some_and(|id| id.as_ref() == column))?;
    let next = at.checked_add_signed(step)?;
    let neighbour = *drawn.get(next)?;
    let position = if step < 0 {
        ColumnPosition::Before
    } else {
        ColumnPosition::After
    };
    move_column(
        ids,
        pins,
        layout,
        column,
        ids.get(neighbour)?.as_ref(),
        position,
    )
}

/// A group's header over a run of neighbouring drawn columns (`columnGroups`, RC-TABLE-8.7).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ColumnGroup {
    /// Identifies the group.
    pub id: String,
    /// What its header reads.
    pub header: String,
    /// The ids of its columns.
    pub columns: Vec<String>,
}

impl ColumnGroup {
    /// A group `id` headed `header` over `columns`.
    pub fn new<S: AsRef<str>>(
        id: impl Into<String>,
        header: impl Into<String>,
        columns: &[S],
    ) -> Self {
        Self {
            id: id.into(),
            header: header.into(),
            columns: columns.iter().map(|id| id.as_ref().to_owned()).collect(),
        }
    }
}

/// Runs of neighbouring lanes by group: `(group index or None, first lane, lane count)`, a run
/// breaking where the group or the pinned edge changes.
pub(crate) fn group_runs(
    lanes: &[(Option<usize>, Option<ColumnPin>)],
) -> Vec<(Option<usize>, usize, usize)> {
    let mut runs: Vec<(Option<usize>, usize, usize)> = Vec::new();
    for (at, (group, pin)) in lanes.iter().enumerate() {
        match runs.last_mut() {
            Some((last, start, count))
                if *last == *group && lanes.get(*start).is_some_and(|(_, first)| first == pin) =>
            {
                *count += 1;
            }
            _ => runs.push((*group, at, 1)),
        }
    }
    runs
}

#[cfg(test)]
mod tests {
    use super::*;

    const IDS: [&str; 5] = ["a", "b", "c", "d", "e"];

    fn layout(order: &[&str], hidden: &[&str]) -> ColumnLayout {
        ColumnLayout {
            order: order.iter().map(|id| (*id).to_owned()).collect(),
            hidden: hidden.iter().map(|id| (*id).to_owned()).collect(),
        }
    }

    #[test]
    fn listed_columns_come_first_then_pins_split_the_rest() {
        let order = ordered_columns(&IDS, &layout(&["c", "x", "a", "c"], &[]));
        assert_eq!(order, vec![2, 0, 1, 3, 4]);
        let pins = [
            None,
            Some(ColumnPin::End),
            None,
            Some(ColumnPin::Start),
            None,
        ];
        let drawn = arrange_columns(&IDS, &pins, &layout(&["c"], &["e"]));
        assert_eq!(drawn, vec![3, 2, 0, 1]);
    }

    #[test]
    fn moves_stay_within_a_pinned_group() {
        let pins = [None, None, None, Some(ColumnPin::Start), None];
        let moved = move_column(
            &IDS,
            &pins,
            &ColumnLayout::default(),
            "a",
            "c",
            ColumnPosition::After,
        );
        assert_eq!(
            moved.map(|layout| layout.order),
            Some(vec![
                "b".into(),
                "c".into(),
                "a".into(),
                "d".into(),
                "e".into()
            ])
        );
        assert_eq!(
            move_column(
                &IDS,
                &pins,
                &ColumnLayout::default(),
                "a",
                "d",
                ColumnPosition::Before
            ),
            None
        );
        assert_eq!(
            move_column(
                &IDS,
                &pins,
                &ColumnLayout::default(),
                "a",
                "b",
                ColumnPosition::Before
            ),
            None
        );
        // The start-pinned column is first drawn: a step left from `a` finds it in another group.
        assert_eq!(
            step_column(&IDS, &pins, &ColumnLayout::default(), "a", -1),
            None
        );
        let stepped = step_column(&IDS, &pins, &ColumnLayout::default(), "a", 1);
        assert_eq!(
            stepped.map(|layout| layout.order[..2].to_vec()),
            Some(vec!["b".into(), "a".into()])
        );
    }

    // RC-TABLE-8.2: a move keeps the columns that are away, each after the one it followed.
    #[test]
    fn a_move_keeps_the_place_of_columns_that_are_away() {
        let ids = ["a", "b", "c"];
        let moved = |order: &[&str]| {
            let layout = layout(order, &["y"]);
            move_column(&ids, &[None; 3], &layout, "b", "c", ColumnPosition::Before)
        };
        assert_eq!(
            moved(&["c", "x", "y", "a", "b"]),
            Some(layout(&["b", "c", "x", "y", "a"], &["y"]))
        );
        assert_eq!(
            moved(&["x", "c", "a", "b", "z"]),
            Some(layout(&["x", "b", "z", "c", "a"], &["y"]))
        );
        let gone: Vec<String> = (0..300).map(|at| format!("x{at}")).collect();
        let order: Vec<&str> = gone
            .iter()
            .map(String::as_str)
            .chain(["c", "a", "b"])
            .collect();
        let kept = moved(&order).map(|layout| layout.order).unwrap_or_default();
        assert_eq!(kept.len(), 203);
        assert_eq!(kept.first().map(String::as_str), Some("x100"));
    }

    #[test]
    fn group_runs_break_at_groups_and_pins() {
        let lanes = [
            (None, Some(ColumnPin::Start)),
            (Some(0), Some(ColumnPin::Start)),
            (Some(0), None),
            (Some(0), None),
            (Some(1), None),
            (None, None),
        ];
        assert_eq!(
            group_runs(&lanes),
            vec![
                (None, 0, 1),
                (Some(0), 1, 1),
                (Some(0), 2, 2),
                (Some(1), 4, 1),
                (None, 5, 1)
            ]
        );
    }
}

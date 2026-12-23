//! Card and column moves: what a board reports and how an owner applies it (`board-moves.ts`,
//! RC-BOARD-2.4).

use super::BoardColumn;

/// Before or after a target.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BoardPosition {
    /// Before the target.
    Before,
    /// After the target.
    After,
}

/// A card move (`reorder.onMove`): the card `key` lands in the cell of `column` and `lane`,
/// before or after `target`, or alone in a cell holding no other card (`target` `None`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BoardMove {
    /// The card moved.
    pub key: String,
    /// The column it lands in.
    pub column: String,
    /// The lane it lands in, `None` without lanes.
    pub lane: Option<String>,
    /// The card it lands beside.
    pub target: Option<String>,
    /// Which side of `target`.
    pub position: BoardPosition,
}

/// A column move (`onColumnMove`): the column `key` takes `target`'s slot.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BoardColumnMove {
    /// The column moved.
    pub key: String,
    /// The column it lands beside.
    pub target: String,
    /// Which side of `target`.
    pub position: BoardPosition,
}

/// The items after a card move, without changing them: the moved item, given its new cell by
/// `place(item, column, lane)`, lands before or after its target, or at the end without one; an
/// unknown card leaves the items as they were (`applyBoardMove`).
pub fn apply_board_move<T: Clone>(
    items: &[T],
    board_move: &BoardMove,
    key: impl Fn(&T) -> String,
    place: impl Fn(&mut T, &str, Option<&str>),
) -> Vec<T> {
    let Some(from) = items.iter().position(|item| key(item) == board_move.key) else {
        return items.to_vec();
    };
    let mut rest: Vec<T> = items.to_vec();
    let mut moved = rest.remove(from);
    place(&mut moved, &board_move.column, board_move.lane.as_deref());
    let at = board_move
        .target
        .as_ref()
        .and_then(|target| rest.iter().position(|item| key(item) == *target))
        .map_or(rest.len(), |index| match board_move.position {
            BoardPosition::Before => index,
            BoardPosition::After => index + 1,
        });
    rest.insert(at, moved);
    rest
}

/// The columns after a column move (`applyColumnMove`).
pub fn apply_column_move(
    columns: &[BoardColumn],
    column_move: &BoardColumnMove,
) -> Vec<BoardColumn> {
    let Some(from) = columns
        .iter()
        .position(|column| column.id == column_move.key)
    else {
        return columns.to_vec();
    };
    let mut rest = columns.to_vec();
    let moved = rest.remove(from);
    let Some(index) = rest
        .iter()
        .position(|column| column.id == column_move.target)
    else {
        return columns.to_vec();
    };
    let at = match column_move.position {
        BoardPosition::Before => index,
        BoardPosition::After => index + 1,
    };
    rest.insert(at, moved);
    rest
}

/// Where a card dropped among `cards` (the cell's cards, top to bottom, as `(key, top, bottom)`)
/// at `y` lands: beside the first card whose middle is below `y`, else after the last; `None`
/// when the drop leaves `dragged` where it is.
pub(super) fn drop_spot(
    cards: &[(String, f32, f32)],
    dragged: &str,
    y: f32,
) -> Option<(Option<String>, BoardPosition, f32)> {
    let spot = match cards
        .iter()
        .position(|(_, top, bottom)| y < (top + bottom) / 2.0)
    {
        Some(index) => (Some(index), BoardPosition::Before),
        None if cards.is_empty() => (None, BoardPosition::After),
        None => (Some(cards.len() - 1), BoardPosition::After),
    };
    let (index, position) = spot;
    let Some(index) = index else {
        return Some((None, position, f32::NAN));
    };
    let (target, top, bottom) = cards.get(index)?;
    // Beside itself, or just after the card before it, leaves it where it is.
    let own = cards.iter().position(|(key, _, _)| key == dragged);
    let unchanged = match (own, position) {
        (Some(own), BoardPosition::Before) => index == own || index == own + 1,
        (Some(own), BoardPosition::After) => index == own || index + 1 == own,
        (None, _) => false,
    };
    if unchanged {
        return None;
    }
    let line = match position {
        BoardPosition::Before => *top,
        BoardPosition::After => *bottom,
    };
    Some((Some(target.clone()), position, line))
}

/// The keyboard move into a neighbouring cell holding `cards`: the same place, or the end when
/// it holds fewer cards (RC-BOARD-2.3).
pub(super) fn same_place(cards: &[String], index: usize) -> (Option<String>, BoardPosition) {
    match cards.get(index) {
        Some(target) => (Some(target.clone()), BoardPosition::Before),
        None => (cards.last().cloned(), BoardPosition::After),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Clone, Debug, PartialEq)]
    struct Card {
        id: &'static str,
        column: String,
    }

    fn card(id: &'static str, column: &str) -> Card {
        Card {
            id,
            column: column.to_owned(),
        }
    }

    #[test]
    fn applying_a_card_move_places_it_beside_its_target() {
        // RC-BOARD-2.4
        let items = vec![card("a", "todo"), card("b", "todo"), card("c", "done")];
        let moved = apply_board_move(
            &items,
            &BoardMove {
                key: "a".to_owned(),
                column: "done".to_owned(),
                lane: None,
                target: Some("c".to_owned()),
                position: BoardPosition::After,
            },
            |item| item.id.to_owned(),
            |item, column, _| item.column = column.to_owned(),
        );
        assert_eq!(
            moved,
            vec![card("b", "todo"), card("c", "done"), card("a", "done")]
        );
        let unknown = apply_board_move(
            &items,
            &BoardMove {
                key: "z".to_owned(),
                column: "done".to_owned(),
                lane: None,
                target: None,
                position: BoardPosition::After,
            },
            |item| item.id.to_owned(),
            |item, column, _| item.column = column.to_owned(),
        );
        assert_eq!(unknown, items);
    }

    #[test]
    fn applying_a_column_move_takes_the_targets_slot() {
        // RC-BOARD-2.4
        let columns = vec![
            BoardColumn::new("a", "A"),
            BoardColumn::new("b", "B"),
            BoardColumn::new("c", "C"),
        ];
        let moved = apply_column_move(
            &columns,
            &BoardColumnMove {
                key: "a".to_owned(),
                target: "c".to_owned(),
                position: BoardPosition::After,
            },
        );
        let ids: Vec<&str> = moved.iter().map(|column| column.id.as_str()).collect();
        assert_eq!(ids, vec!["b", "c", "a"]);
    }

    #[test]
    fn drops_that_leave_a_card_in_place_are_refused() {
        // RC-BOARD-2.2
        let cards = vec![
            ("a".to_owned(), 0.0, 40.0),
            ("b".to_owned(), 50.0, 90.0),
            ("c".to_owned(), 100.0, 140.0),
        ];
        assert_eq!(
            drop_spot(&cards, "b", 10.0),
            Some((Some("a".to_owned()), BoardPosition::Before, 0.0))
        );
        assert_eq!(drop_spot(&cards, "b", 60.0), None);
        assert_eq!(drop_spot(&cards, "b", 110.0), None);
        assert_eq!(
            drop_spot(&cards, "b", 150.0),
            Some((Some("c".to_owned()), BoardPosition::After, 140.0))
        );
        assert_eq!(
            same_place(&["x".to_owned()], 3),
            (Some("x".to_owned()), BoardPosition::After)
        );
        assert_eq!(same_place(&[], 0), (None, BoardPosition::After));
    }
}

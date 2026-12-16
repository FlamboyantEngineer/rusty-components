//! Relations of a matrix indexed by cell, and the owner's helpers to change them
//! (`specs/RELATION-MATRIX.md`, ui-components' `relation-matrix-model.ts`).

use std::collections::{HashMap, HashSet};

/// A relation between a row item and a column item of a [`crate::RelationMatrix`]
/// (`RelationMatrixRelation`).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct MatrixRelation {
    /// The row item's id.
    pub row: String,
    /// The column item's id.
    pub column: String,
    /// The relation's kind, one of the matrix's kinds.
    pub kind: Option<String>,
}

impl MatrixRelation {
    /// A relation of `row` and `column` without a kind.
    pub fn new(row: impl Into<String>, column: impl Into<String>) -> Self {
        Self {
            row: row.into(),
            column: column.into(),
            kind: None,
        }
    }

    /// The relation's kind.
    #[must_use]
    pub fn kind(mut self, kind: impl Into<String>) -> Self {
        self.kind = Some(kind.into());
        self
    }

    fn is_cell(&self, row: &str, column: &str) -> bool {
        self.row == row && self.column == column
    }
}

/// The relations of a matrix by cell, and how many each row and column holds.
pub(crate) struct RelationIndex<'r> {
    cells: HashMap<(&'r str, &'r str), &'r MatrixRelation>,
    rows: HashMap<&'r str, usize>,
    columns: HashMap<&'r str, usize>,
}

impl<'r> RelationIndex<'r> {
    /// Indexes `relations` by cell, keeping the first relation of a cell and leaving out those
    /// whose row or column is not on the matrix (RC-RELATION-MATRIX-1.2).
    pub(crate) fn new(relations: &'r [MatrixRelation], rows: &[&str], columns: &[&str]) -> Self {
        let mut index = Self {
            cells: HashMap::new(),
            rows: HashMap::new(),
            columns: HashMap::new(),
        };
        let known_rows: HashSet<&str> = rows.iter().copied().collect();
        let known_columns: HashSet<&str> = columns.iter().copied().collect();
        for relation in relations {
            let cell = (relation.row.as_str(), relation.column.as_str());
            if !known_rows.contains(cell.0) || !known_columns.contains(cell.1) {
                continue;
            }
            if index.cells.contains_key(&cell) {
                continue;
            }
            index.cells.insert(cell, relation);
            *index.rows.entry(cell.0).or_default() += 1;
            *index.columns.entry(cell.1).or_default() += 1;
        }
        index
    }

    pub(crate) fn get(&self, row: &str, column: &str) -> Option<&'r MatrixRelation> {
        self.cells.get(&(row, column)).copied()
    }

    pub(crate) fn count_row(&self, row: &str) -> usize {
        self.rows.get(row).copied().unwrap_or(0)
    }

    pub(crate) fn count_column(&self, column: &str) -> usize {
        self.columns.get(column).copied().unwrap_or(0)
    }
}

/// `relations` with the relation of one cell added (with `kind`) or removed: an owner's way to
/// apply a cell action that toggles a relation (RC-RELATION-MATRIX-2.2).
pub fn toggle_relation(
    relations: &[MatrixRelation],
    row: &str,
    column: &str,
    kind: Option<&str>,
) -> Vec<MatrixRelation> {
    if relations
        .iter()
        .any(|relation| relation.is_cell(row, column))
    {
        return relations
            .iter()
            .filter(|relation| !relation.is_cell(row, column))
            .cloned()
            .collect();
    }
    let mut next = relations.to_vec();
    next.push(MatrixRelation {
        row: row.to_owned(),
        column: column.to_owned(),
        kind: kind.map(str::to_owned),
    });
    next
}

/// `relations` with the relation of one cell replaced by `relation`, or removed for `None`: an
/// owner's way to apply a change from the cell menu (RC-RELATION-MATRIX-2.4).
pub fn set_relation(
    relations: &[MatrixRelation],
    row: &str,
    column: &str,
    relation: Option<MatrixRelation>,
) -> Vec<MatrixRelation> {
    let mut next: Vec<MatrixRelation> = relations
        .iter()
        .filter(|other| !other.is_cell(row, column))
        .cloned()
        .collect();
    next.extend(relation);
    next
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_index_keeps_the_first_relation_of_a_cell_on_the_matrix() {
        let relations = [
            MatrixRelation::new("a", "x").kind("first"),
            MatrixRelation::new("a", "x").kind("second"),
            MatrixRelation::new("a", "gone"),
            MatrixRelation::new("b", "y"),
        ];
        let index = RelationIndex::new(&relations, &["a", "b"], &["x", "y"]);
        assert_eq!(
            index.get("a", "x").and_then(|r| r.kind.as_deref()),
            Some("first")
        );
        assert_eq!((index.count_row("a"), index.count_row("b")), (1, 1));
        assert_eq!((index.count_column("x"), index.count_column("z")), (1, 0));
    }

    #[test]
    fn toggling_and_setting_change_one_cell() {
        let relations = vec![MatrixRelation::new("a", "x")];
        let added = toggle_relation(&relations, "b", "y", Some("k"));
        assert_eq!(added[1], MatrixRelation::new("b", "y").kind("k"));
        assert_eq!(
            toggle_relation(&added, "a", "x", None),
            vec![added[1].clone()]
        );
        let set = set_relation(
            &added,
            "a",
            "x",
            Some(MatrixRelation::new("a", "x").kind("z")),
        );
        assert_eq!(set[1], MatrixRelation::new("a", "x").kind("z"));
        assert_eq!(set_relation(&set, "a", "x", None).len(), 1);
    }
}

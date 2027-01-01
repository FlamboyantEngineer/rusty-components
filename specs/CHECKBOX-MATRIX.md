# Checkbox matrix

No component of this name exists in ui-components: it lays out [checkboxes](CHOICE.md) in its tokens.

`CheckboxMatrix` asks the same yes or no questions for several cases at once, such as which messages
reach a reader at work and at home: a row for each question, a column for each case.

## RC-CHECKBOX-MATRIX-1 Layout

- **1.1** `CheckboxMatrix::new(label, columns)` is a group named by `label`. A line of the column
  names, strong and centred over their checkboxes, stands over the rows.
- **1.2** Each column is 76 points wide, or `column_width`; the row names take the rest and wrap
  there, their checkboxes in the middle of the row. The checkboxes are small, or of `size`.
- **1.3** Where less than 140 points are left for the row names, the rows stack: the name on a line of
  its own, and under it a checkbox for each column with the column's name beside it. The line of
  column names is then left out.

## RC-CHECKBOX-MATRIX-2 Values

- **2.1** `row(label, values)` adds a row whose checkboxes are bound to `values` in the order of the
  columns, and returns whether one changed. A column without a value stays empty; a value without a
  column is left alone.
- **2.2** The response of the matrix is changed in the pass a checkbox of it is.
- **2.3** A checkbox is named by its column and its row, `Work · Send a mail`, in both layouts. Each is
  a tab stop, row by row.

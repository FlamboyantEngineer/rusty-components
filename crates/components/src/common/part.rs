//! Reading a part of a text or a list by a range that may miss: a widget draws less rather than
//! stop the application in the middle of a frame.

use std::slice::SliceIndex;

/// The part of `text` at `range`; empty where the range is off a character's boundary or past the
/// end.
pub(crate) fn str_part<I: SliceIndex<str, Output = str>>(text: &str, range: I) -> &str {
    text.get(range).unwrap_or_default()
}

/// The items of `list` at `range`; none where it reaches past the end.
pub(crate) fn slice_part<T, I: SliceIndex<[T], Output = [T]>>(list: &[T], range: I) -> &[T] {
    list.get(range).unwrap_or_default()
}

//! What a character is by its Unicode general category.

use unicode_general_category::{GeneralCategory, get_general_category};

/// Whether `character` is a letter of any script.
pub(crate) fn is_letter(character: char) -> bool {
    matches!(
        get_general_category(character),
        GeneralCategory::UppercaseLetter
            | GeneralCategory::LowercaseLetter
            | GeneralCategory::TitlecaseLetter
            | GeneralCategory::ModifierLetter
            | GeneralCategory::OtherLetter
    )
}

/// Whether `character` is a combining mark.
#[cfg(any(feature = "code", feature = "compare", feature = "pdf"))]
pub(crate) fn is_mark(character: char) -> bool {
    matches!(
        get_general_category(character),
        GeneralCategory::NonspacingMark
            | GeneralCategory::SpacingMark
            | GeneralCategory::EnclosingMark
    )
}

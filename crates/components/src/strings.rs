//! The English strings fields show and name their parts with: ui-components'
//! `src/core/locales/en.json` messages of the same names (RC-FIELD-3.1).

/// `valueRequired`: the message of a required field left empty.
pub const VALUE_REQUIRED: &str = "A value is required.";

/// `validating`: the message of a field whose value is being checked.
pub const VALIDATING: &str = "Validating";

/// `emailMismatch`: an email field whose text is not one email address.
pub const EMAIL_MISMATCH: &str = "Enter an email address.";

/// `urlMismatch`: a URL field whose text is not an absolute URL.
pub const URL_MISMATCH: &str = "Enter a full URL, such as https://example.com.";

/// `labelColon`: what follows the label in the label-colon-control layout.
pub const LABEL_COLON: &str = ":";

/// `tooShort`: a text shorter than its minimum length.
pub fn too_short(min_length: usize) -> String {
    if min_length == 1 {
        "Use at least 1 character.".to_owned()
    } else {
        format!("Use at least {min_length} characters.")
    }
}

/// `tooLong`: a text longer than its maximum length.
pub fn too_long(max_length: usize) -> String {
    if max_length == 1 {
        "Use 1 character or fewer.".to_owned()
    } else {
        format!("Use {max_length} characters or fewer.")
    }
}

/// `restoreValue`: names the button that puts a field's committed value back.
pub fn restore_value(label: &str) -> String {
    format!("Restore {label}")
}

/// `revealValue`: names the button that shows a masked field's text.
pub fn reveal_value(label: &str) -> String {
    format!("Show {label}")
}

/// `characterCount`: a text's length, against its maximum length when it has one (`12/100`).
pub fn character_count(count: usize, max_length: Option<usize>) -> String {
    match max_length {
        Some(max) => format!("{count}/{max}"),
        None => count.to_string(),
    }
}

/// `clearSearch`: names a search box's clear button.
pub const CLEAR_SEARCH: &str = "Clear search";

/// `loading`: names a busy indicator.
pub const LOADING: &str = "Loading";

/// `valueTrue`: the true value of a boolean field.
pub const VALUE_TRUE: &str = "True";

/// `valueFalse`: the false value of a boolean field.
pub const VALUE_FALSE: &str = "False";

/// `valueUnset`: a boolean field's unset value.
pub const VALUE_UNSET: &str = "Unset";

/// `ratingNone`: a rating without a score.
pub const RATING_NONE: &str = "No rating";

/// `ratingValue`: a rating out of its maximum (`3 out of 5`, `2.5 out of 5`).
pub fn rating_value(value: f64, max: u32) -> String {
    let value = (value * 10.0).round() / 10.0;
    format!("{value} out of {max}")
}

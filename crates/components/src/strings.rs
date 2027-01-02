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
    format!(
        "Use at least {}.",
        counted(min_length, "character", "characters")
    )
}

/// `tooLong`: a text longer than its maximum length.
pub fn too_long(max_length: usize) -> String {
    format!(
        "Use {} or fewer.",
        counted(max_length, "character", "characters")
    )
}

/// `restoreValue`: names the button that puts a field's committed value back.
pub fn restore_value(label: &str) -> String {
    format!("Restore {label}")
}

/// `fieldHelp`: names a field's help button.
pub fn field_help(label: &str) -> String {
    format!("Help for {label}")
}

/// `revealValue`: names the button that shows a masked field's text.
pub fn reveal_value(label: &str) -> String {
    format!("Show {label}")
}

/// `characterCount`: a text's length, against its maximum length when it has one (`12/100`).
pub fn character_count(count: usize, max_length: Option<usize>) -> String {
    match max_length {
        Some(max) => format!("{}/{}", grouped(count), grouped(max)),
        None => grouped(count),
    }
}

/// `decimalUnreadable`: typed text that is no decimal number.
pub const DECIMAL_UNREADABLE: &str = "Enter a decimal number.";
/// A number field whose bounds, step and scale leave no value.
pub const DECIMAL_NO_VALUES: &str = "No value fits the configured range, step and precision.";

/// A number with more digits than a number field, or the type it edits, holds.
pub const NUMBER_TOO_LONG: &str = "This number is too large.";
/// A typed calculation that ends where a number has to follow.
pub const EXPRESSION_UNFINISHED: &str = "Something is missing at the end.";
/// A typed calculation with an open bracket.
pub const EXPRESSION_UNCLOSED: &str = "A bracket is not closed.";
/// A typed calculation nested too deep.
pub const EXPRESSION_TOO_DEEP: &str = "This has too many brackets or signs.";
/// A typed calculation that divides by zero.
pub const EXPRESSION_DIVIDED_BY_ZERO: &str = "This divides by zero.";
/// A typed calculation that divides a plain number by an amount with a unit.
pub const EXPRESSION_DIVIDED_BY_UNIT: &str = "A number cannot be divided by one with a unit.";
/// A typed calculation that multiplies two amounts with a unit.
pub const EXPRESSION_UNIT_TWICE: &str = "Only one side of a product can have a unit.";

/// A typed calculation with something in it that is not understood.
pub fn expression_unexpected(word: &str) -> String {
    format!("“{word}” is not understood here.")
}

/// A typed calculation with a word that is none of the `known` units.
pub fn expression_unknown_unit(word: &str, known: &str) -> String {
    format!("“{word}” is not a unit here. Use {known}.")
}

/// A typed calculation with a unit that cannot be added up, such as a temperature's.
pub fn expression_unit_alone(unit: &str) -> String {
    format!("A number in {unit} cannot be part of a calculation.")
}

/// `rangeUnderflow`: a number below its minimum, given the formatted minimum.
pub fn range_underflow(minimum: &str) -> String {
    format!("Enter {minimum} or more.")
}

/// `rangeOverflow`: a number above its maximum, given the formatted maximum.
pub fn range_overflow(maximum: &str) -> String {
    format!("Enter {maximum} or less.")
}

/// `stepMismatch`: a number off its step, given the formatted step.
pub fn step_mismatch(step: &str) -> String {
    format!("Enter a value in steps of {step}.")
}

/// `numberIncrease`: names a number field's increment button, before the field's label.
pub fn number_increase(label: &str) -> String {
    format!("Increase {label}")
}

/// `numberDecrease`: names a number field's decrement button, before the field's label.
pub fn number_decrease(label: &str) -> String {
    format!("Decrease {label}")
}

/// Names the button that turns a number field's angle counterclockwise, up.
pub fn number_turn_counterclockwise(label: &str) -> String {
    format!("Turn {label} counterclockwise")
}

/// Names the button that turns a number field's angle clockwise, down.
pub fn number_turn_clockwise(label: &str) -> String {
    format!("Turn {label} clockwise")
}

/// What a step button does: its name, how far a press moves the value and how far one with Shift.
pub fn number_step_hint(name: &str, by: &str, fine: Option<&str>) -> String {
    match fine {
        Some(fine) => format!("{name}: {by}, with Shift {fine}"),
        None => format!("{name}: {by}"),
    }
}

/// `attribution`: the default attribution sentence with a person.
pub const ATTRIBUTION: &str = "{time} by {person}";

/// `unnamed`: names a person whose name is blank.
pub const UNNAMED: &str = "Unnamed";

/// `unknownTime`: a missing or unreadable time in an attribution.
pub const UNKNOWN_TIME: &str = "unknown time";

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

/// The chip of a value that a multiple value select holds and none of its options has.
pub const UNLISTED_VALUE: &str = "Unlisted value";

/// `ratingNone`: a rating without a score.
pub const RATING_NONE: &str = "No rating";

/// `ratingValue`: a rating out of its maximum (`3 out of 5`, `2.5 out of 5`).
pub fn rating_value(value: f64, max: u32) -> String {
    let value = (value * 10.0).round() / 10.0;
    format!("{value} out of {max}")
}

/// `clear`: names a clear button.
pub const CLEAR: &str = "Clear";

/// `noResults`: an empty list of suggestions.
pub const NO_RESULTS: &str = "No results";

/// `showSuggestions`: names a combobox's list button.
pub const SHOW_SUGGESTIONS: &str = "Show suggestions";

/// `createOption`: the row that adds typed text as an option.
pub fn create_option(text: &str) -> String {
    format!("Add “{text}”")
}

/// `removeItem`: names a chip's remove button.
pub fn remove_item(name: &str) -> String {
    format!("Remove {name}")
}

/// `patternMismatch`: a value not in its expected format.
pub const PATTERN_MISMATCH: &str = "Enter a value in the expected format.";

/// `characterPosition`: names one cell of a pin input.
pub fn character_position(position: usize, length: usize) -> String {
    format!("Character {} of {}", grouped(position), grouped(length))
}

/// `maskIncomplete`: a masked value with empty slots.
pub const MASK_INCOMPLETE: &str = "Enter the complete value.";

/// `maskTooLong`: a paste refused because it holds more than the mask.
pub const MASK_TOO_LONG: &str = "Too long for this format. Nothing was pasted.";

/// `noColor`: names an empty color swatch.
pub const NO_COLOR: &str = "No color";

/// `colorUnreadable`: a color text that is no color.
pub const COLOR_UNREADABLE: &str = "Enter a color, such as #3366ff.";

/// `hexColor`: names a color picker's hex input.
pub const HEX_COLOR: &str = "Hex color";

/// `colorFormat`: names a color picker's format choice.
pub const COLOR_FORMAT: &str = "Color format";

/// Names a color picker's saturation and brightness area.
pub const SATURATION_BRIGHTNESS: &str = "Saturation and brightness";

/// `colorPicker`: names a typing color field's picker button, such as `Accent picker`.
pub fn color_picker(label: &str) -> String {
    format!("{label} picker")
}

/// `currentPerson`: marks the current user in a people picker.
pub const CURRENT_PERSON: &str = "(you)";

/// `recentPeople`: heads the recently chosen people in a people picker.
pub const RECENT_PEOPLE: &str = "Recent";

/// `cascaderPathSeparator`: between the options of a cascader's chosen path.
pub const CASCADER_PATH_SEPARATOR: &str = "/";

/// `cascaderOpensLevel`: describes a cascader option that opens a further level.
pub const CASCADER_OPENS_LEVEL: &str = "Opens more options";

/// `cascaderLoadFailed`: a cascader level whose options could not load.
pub const CASCADER_LOAD_FAILED: &str = "Could not load these options";

/// `retry`: tries a failed load again.
pub const RETRY: &str = "Retry";

/// `colorSwatches`: names a color swatch picker.
pub const COLOR_SWATCHES: &str = "Color swatches";

/// `gridSizePicker`: names a grid size picker.
pub const GRID_SIZE_PICKER: &str = "Table size";

/// `gridSize`: a grid size picker's readout, such as `3 × 4`.
pub fn grid_size(rows: usize, columns: usize) -> String {
    format!("{} × {}", grouped(rows), grouped(columns))
}

/// `gridSizeCell`: names a grid size picker's cell, such as `3 rows by 4 columns`.
pub fn grid_size_cell(rows: usize, columns: usize) -> String {
    let rows = counted(rows, "row", "rows");
    let columns = counted(columns, "column", "columns");
    format!("{rows} by {columns}")
}

/// `search`: placeholder of a search box.
pub const SEARCH: &str = "Search";

/// `selectPlaceholder`: an empty select field.
pub const SELECT_PLACEHOLDER: &str = "Select an option";

/// `selectedCount`: a multiple select field's summary, such as `2 selected`.
pub fn selected_count(count: usize) -> String {
    format!("{} selected", grouped(count))
}

/// `clearValue`: names a field's clear button.
pub fn clear_value(label: &str) -> String {
    format!("Clear {label}")
}

/// `filterLabel`: names a list's filter box.
pub fn filter_label(label: &str) -> String {
    format!("Filter {label}")
}

/// `save`: names an inline edit's save button.
pub const SAVE: &str = "Save";

/// `saving`: an inline edit's message while a save runs.
pub const SAVING: &str = "Saving";

/// `cancel`: names an inline edit's cancel button.
pub const CANCEL: &str = "Cancel";

/// `saveFailed`: a failed save that carries no message of its own.
pub const SAVE_FAILED: &str = "The change could not be saved.";

/// `editValue`: names an inline edit's read view, before the value it shows.
pub fn edit_value(label: &str) -> String {
    format!("Edit {label}")
}

/// `remove`: names a tag's remove button, before the tag's text.
pub const REMOVE: &str = "Remove";

/// `removeTagDescription`: describes a removable tag that has keyboard focus.
pub const REMOVE_TAG_DESCRIPTION: &str = "Press Delete to remove tag.";

/// `selectedValues`: names the tags of a tags input.
pub fn selected_values(label: &str) -> String {
    format!("{label} selected values")
}

/// `duplicateValue`: a tag the field already holds.
pub fn duplicate_value(value: &str) -> String {
    format!("“{value}” is already added.")
}

/// `tooManyValues`: a tag past the field's most values.
pub fn too_many_values(max_values: usize) -> String {
    format!("Add up to {}.", counted(max_values, "value", "values"))
}

/// `find`: names a find bar's box and landmark.
pub const FIND: &str = "Find";

/// `searching`: a find bar's status while matches are looked for.
pub const SEARCHING: &str = "Searching…";

/// `stepOfTotal`: the current match of the total.
pub fn step_of_total(current: usize, total: usize) -> String {
    format!("{} of {}", grouped(current), grouped(total))
}

/// `matchTotal`: how many matches there are.
pub fn match_total(total: usize) -> String {
    counted(total, "match", "matches")
}

/// `previousMatch`.
pub const PREVIOUS_MATCH: &str = "Previous match";

/// `nextMatch`.
pub const NEXT_MATCH: &str = "Next match";

/// `findOptions`: names a find bar's options menu.
pub const FIND_OPTIONS: &str = "Find options";

/// `replaceWith`: names the replacement box.
pub const REPLACE_WITH: &str = "Replace with";

/// `replace`.
pub const REPLACE: &str = "Replace";

/// `replaceAll`.
pub const REPLACE_ALL: &str = "Replace all";

/// `close`.
pub const CLOSE: &str = "Close";

/// Names the close button of a card over a view by the card's title.
pub fn close_named(title: &str) -> String {
    format!("{CLOSE} {title}")
}

/// `searchPrompt`: a search pane without a query.
pub const SEARCH_PROMPT: &str = "Type to search.";

/// `searchError`: a failed search.
pub const SEARCH_ERROR: &str = "The search failed.";

/// `searchFailed`: no search possible.
pub const SEARCH_FAILED: &str = "Search is unavailable.";

/// `toggleReplace`: names the button that shows and hides the replace controls.
pub const TOGGLE_REPLACE: &str = "Toggle replace";

/// `searchResults`: names a search pane's result list.
pub const SEARCH_RESULTS: &str = "Search results";

/// `notReplaceable`: marks a result that cannot be replaced.
pub const NOT_REPLACEABLE: &str = "Can’t be replaced";

/// `showEarlierResults`.
pub fn show_earlier_results(count: usize) -> String {
    format!(
        "Show {}",
        counted(count, "earlier result", "earlier results")
    )
}

/// `showLaterResults`.
pub fn show_later_results(count: usize) -> String {
    format!("Show {}", counted(count, "more result", "more results"))
}

/// `problems`: a problem list's heading.
pub const PROBLEMS: &str = "Problems";

/// `problemCount`: how many errors and warnings a problem list holds.
pub fn problem_count(errors: usize, warnings: usize) -> String {
    match (errors, warnings) {
        (0, 0) => "No problems".to_owned(),
        (0, warnings) => counted(warnings, "warning", "warnings"),
        (errors, 0) => counted(errors, "error", "errors"),
        (errors, warnings) => format!(
            "{}, {}",
            counted(errors, "error", "errors"),
            counted(warnings, "warning", "warnings")
        ),
    }
}

/// `problemSeverityLead` for an error.
pub const ERROR_LEAD: &str = "Error:";

/// `problemSeverityLead` for a warning.
pub const WARNING_LEAD: &str = "Warning:";

/// `previous`: names a previous-page button.
pub const PREVIOUS: &str = "Previous";

/// `next`: names a next-page button.
pub const NEXT: &str = "Next";

/// `back`: names a wizard's previous-step button.
pub const BACK: &str = "Back";

/// `finish`: names a wizard's last-step button.
pub const FINISH: &str = "Finish";

/// `skip`: names a wizard's or questionnaire's skip button.
pub const SKIP: &str = "Skip";

/// `questionSubmit`: names a questionnaire's submit button.
pub const QUESTION_SUBMIT: &str = "Submit";

/// `questionSteps`: names a questionnaire's progress.
pub const QUESTION_STEPS: &str = "Questions";

/// `questionAnswerToContinue`: a required question left blank.
pub const QUESTION_ANSWER_TO_CONTINUE: &str = "Answer this question to continue.";

/// `questionProgress`: "Question {position} of {count}".
#[must_use]
pub fn question_progress(position: usize, count: usize) -> String {
    format!("Question {} of {}", grouped(position), grouped(count))
}

/// `today`: the quick action that picks today.
pub const TODAY: &str = "Today";

/// `now`: the quick action that picks the current date and time.
pub const NOW: &str = "Now";

/// `timeLater`: names a time field's later step.
pub const TIME_LATER: &str = "Later";

/// `timeEarlier`: names a time field's earlier step.
pub const TIME_EARLIER: &str = "Earlier";

/// Names a date field's calendar button.
pub const CALENDAR: &str = "Calendar";

/// Names a range's first value.
pub const START_DATE: &str = "Start date";

/// Names a range's last value.
pub const END_DATE: &str = "End date";

/// `dateTooEarly`: a value before the field's minimum.
pub fn date_too_early(min: &str) -> String {
    format!("Choose a value on or after {min}.")
}

/// `dateTooLate`: a value after the field's maximum.
pub fn date_too_late(max: &str) -> String {
    format!("Choose a value on or before {max}.")
}

/// `dateUnavailable`: a value on a date the field refuses.
pub const DATE_UNAVAILABLE: &str = "Choose an available date.";

/// `dateIncomplete`: segments typed in part.
pub const DATE_INCOMPLETE: &str = "Finish entering the date.";

/// `dateUnreadable`: a value the field cannot read.
pub const DATE_UNREADABLE: &str = "Enter a valid date.";

/// `formLayoutCanvas`: names a form layout designer's canvas.
pub const FORM_LAYOUT_CANVAS: &str = "Form layout";

/// `formLayoutPalette`: names a form layout designer's palette.
pub const FORM_LAYOUT_PALETTE: &str = "Add to form";

/// `formLayoutEmpty`: the note in an empty canvas.
pub const FORM_LAYOUT_EMPTY: &str = "No fields yet. Add one from the palette.";

/// `formLayoutTopLevel`: the container an announcement names for the top level.
pub const FORM_LAYOUT_TOP_LEVEL: &str = "the form";

/// `formLayoutKeys`: describes every designer node.
pub const FORM_LAYOUT_KEYS: &str = "Alt+Arrow keys move, Delete removes.";

/// `formLayoutDropAtEnd`: names a container's end slot.
pub fn form_layout_drop_at_end(container: &str) -> String {
    format!("End of {container}")
}

/// `formLayoutMove`: names a node's drag handle.
pub fn form_layout_move(node: &str) -> String {
    format!("Move {node}")
}

/// `formLayoutRemove`: names a node's Remove button.
pub fn form_layout_remove(node: &str) -> String {
    format!("Remove {node}")
}

/// `formLayoutMoved`: announces a move.
pub fn form_layout_moved(node: &str, container: &str, position: usize) -> String {
    format!(
        "{node} moved to {container}, position {}",
        grouped(position)
    )
}

/// `formLayoutAdded`: announces an insert.
pub fn form_layout_added(node: &str, container: &str, position: usize) -> String {
    format!(
        "{node} added to {container}, position {}",
        grouped(position)
    )
}

/// `formLayoutRemoved`: announces a removal.
pub fn form_layout_removed(node: &str) -> String {
    format!("{node} removed")
}

/// `tooManyDates`: a multi date field holds more dates than it may.
pub fn too_many_dates(max_values: usize) -> String {
    format!("Choose up to {}.", counted(max_values, "date", "dates"))
}

/// `timeZoneUnknown`: a time zone field's value is no zone the database knows.
pub const TIME_ZONE_UNKNOWN: &str = "Not a known time zone";

/// `qrCodeOf`: names a QR code from the text it holds.
pub fn qr_code_of(value: &str) -> String {
    format!("QR code: {value}")
}

/// `qrCodeTooLong`: names a QR code whose text no version holds.
pub const QR_CODE_TOO_LONG: &str = "The text is too long for a QR code.";

/// `barcodeOf`: names a barcode from its format's name and the value it holds.
pub fn barcode_of(format: &str, value: &str) -> String {
    format!("{format} barcode: {value}")
}

/// `barcodeInvalid`: names a barcode whose value its format cannot hold.
pub fn barcode_invalid(format: &str) -> String {
    format!("This value cannot be encoded in {format}.")
}

/// `characterGrid`: the default name of a character grid.
pub const CHARACTER_GRID: &str = "Special characters";

/// `searchCharacters`: the name of a character grid's search field.
pub const SEARCH_CHARACTERS: &str = "Search characters";

/// `recentCharacters`: the heading of the recently chosen characters.
pub const RECENT_CHARACTERS: &str = "Recently used";

/// `emojiPicker`: the default name of an emoji picker.
pub const EMOJI_PICKER: &str = "Emoji picker";

/// `searchEmoji`: the name and hint of an emoji picker's search field.
pub const SEARCH_EMOJI: &str = "Search emoji";

/// `emojiCategories`: the name of an emoji picker's category tabs.
pub const EMOJI_CATEGORIES: &str = "Emoji categories";

/// `emojiCategory`: the name of an emoji picker's category, by its id (`recent`, `custom`,
/// `search`, `smileys` … `flags`).
pub fn emoji_category(id: &str) -> &'static str {
    match id {
        "recent" => "Recently used",
        "custom" => "Custom",
        "search" => "Search results",
        "smileys" => "Smileys & Emotion",
        "people" => "People & Body",
        "nature" => "Animals & Nature",
        "food" => "Food & Drink",
        "travel" => "Travel & Places",
        "activities" => "Activities",
        "objects" => "Objects",
        "symbols" => "Symbols",
        "flags" => "Flags",
        _ => "",
    }
}

/// `skinTone`: the name of an emoji picker's skin tone choice.
pub const SKIN_TONE: &str = "Skin tone";

/// `skinToneName`: the name of a skin tone, by its id (`default`, `light`, `medium-light`,
/// `medium`, `medium-dark`, `dark`).
pub fn skin_tone_name(id: &str) -> &'static str {
    match id {
        "light" => "Light",
        "medium-light" => "Medium-light",
        "medium" => "Medium",
        "medium-dark" => "Medium-dark",
        "dark" => "Dark",
        _ => "Default",
    }
}

/// `containsOverrides`: names the mark of a property section or card holding an overridden value.
pub const CONTAINS_OVERRIDES: &str = "Contains overridden values";

/// `inheritedValue`: introduces a property row's inherited value.
pub const INHERITED_VALUE: &str = "Inherited";

/// `resetToInherited`: names a property row's reset button.
pub const RESET_TO_INHERITED: &str = "Reset to inherited value";

/// `noPropertyMatches`: a property scope's message when nothing matches the query.
pub fn no_property_matches(query: &str) -> String {
    format!("No properties match “{query}”.")
}

/// `clearFilter`: names the button that empties a property scope's query.
pub const CLEAR_FILTER: &str = "Clear filter";

/// `linkSides` for all four sides.
pub const LINK_ALL_SIDES: &str = "Link all sides";

/// `linkSides` for the top and bottom (or block) pair.
pub const LINK_TOP_AND_BOTTOM: &str = "Link top and bottom";

/// `linkSides` for the left and right pair.
pub const LINK_LEFT_AND_RIGHT: &str = "Link left and right";

/// `linkSides` for the inline pair.
pub const LINK_START_AND_END: &str = "Link start and end";

/// `filters`: names a filter bar.
pub const FILTERS: &str = "Filters";

/// `addFilter`: names a filter bar's add menu.
pub const ADD_FILTER: &str = "Add filter";

/// `clearAllFilters`: a filter bar's clear button.
pub const CLEAR_ALL_FILTERS: &str = "Clear all";

/// `removeFilter`: names a filter chip's remove button.
#[must_use]
pub fn remove_filter(filter: &str) -> String {
    format!("Remove filter {filter}")
}

/// `filterField`: names a condition's field select.
pub const FILTER_FIELD: &str = "Field";

/// `filterCondition`: names a condition's operator select.
pub const FILTER_CONDITION: &str = "Condition";

/// `filterValue`: names a condition's value control.
pub const FILTER_VALUE: &str = "Value";

/// `rangeFrom`: names a range's first field.
pub const RANGE_FROM: &str = "From";

/// `rangeTo`: names a range's second field.
pub const RANGE_TO: &str = "To";

/// `contains`: names a text column filter's field.
pub const CONTAINS: &str = "Contains";

/// `emptyValue`: a group heading's value for rows without one, and a date segment's text while it
/// has no number.
pub const EMPTY_VALUE: &str = "Empty";

/// `groupHeading`: a group header row's heading, "Color: Red".
#[must_use]
pub fn group_heading(grouping: &str, value: &str) -> String {
    format!("{grouping}: {value}")
}

/// `summary`: names a table's summary row.
pub const SUMMARY: &str = "Summary";

/// `filterRange`: a range of numbers in a condition, "2 and 5".
#[must_use]
pub fn filter_range(start: &str, end: &str) -> String {
    format!("{start} and {end}")
}

/// `valueRange`: a range of values, "Mar 1, 2024 – Mar 5, 2024".
#[must_use]
pub fn value_range(start: &str, end: &str) -> String {
    format!("{start} – {end}")
}

/// `itemList` with the `or` type: "A, B, or C", as `Intl.ListFormat` joins a disjunction.
#[must_use]
pub fn item_list_or(items: &[&str]) -> String {
    item_list(items, "or")
}

/// Items as a sentence list: `A`, `A and B`, `A, B, and C` for the word `and`.
pub(crate) fn item_list(items: &[impl AsRef<str>], word: &str) -> String {
    match items {
        [] => String::new(),
        [one] => one.as_ref().to_owned(),
        [first, second] => format!("{} {word} {}", first.as_ref(), second.as_ref()),
        [rest @ .., last] => {
            let rest: Vec<&str> = rest.iter().map(AsRef::as_ref).collect();
            format!("{}, {word} {}", rest.join(", "), last.as_ref())
        }
    }
}

/// `conditionIncomplete`: a rule missing its value.
pub const CONDITION_INCOMPLETE: &str = "Enter a value.";

/// `conditionFieldUnavailable`: a condition whose field the host no longer lists.
#[must_use]
pub fn condition_field_unavailable(field: &str) -> String {
    format!("{field} is no longer available")
}

/// `conditions`: names a condition builder.
pub const CONDITIONS: &str = "Conditions";

/// `conditionGroup`: names a nested group of conditions.
pub const CONDITION_GROUP: &str = "Group";

/// `conditionRule`: names a rule by its position, "Rule 2".
#[must_use]
pub fn condition_rule(position: usize) -> String {
    format!("Rule {}", grouped(position))
}

/// `conditionCombinator`: names a group's all-or-any choice.
pub const CONDITION_COMBINATOR: &str = "Match";

/// `combinatorAnd`: a group that matches all of its rules.
pub const COMBINATOR_AND: &str = "All";

/// `combinatorOr`: a group that matches any of its rules.
pub const COMBINATOR_OR: &str = "Any";

/// `addRule`: adds a rule to a group.
pub const ADD_RULE: &str = "Add rule";

/// `addGroup`: adds a nested group.
pub const ADD_GROUP: &str = "Add group";

/// `noRules`: a group with no rules.
pub const NO_RULES: &str = "No rules yet.";

/// `conditionActions`: names a rule's or group's menu.
pub const CONDITION_ACTIONS: &str = "Actions";

/// `moveItem` up: moves an entry before its previous sibling.
pub const MOVE_UP: &str = "Move up";

/// `moveItem` down: moves an entry after its next sibling.
pub const MOVE_DOWN: &str = "Move down";

/// `moveItem` left: moves a tab one place toward the start.
pub const MOVE_LEFT: &str = "Move left";

/// `moveItem` right: moves a tab one place toward the end.
pub const MOVE_RIGHT: &str = "Move right";

/// `closeOtherTabs`: closes every tab but the one whose menu is open.
pub const CLOSE_OTHER_TABS: &str = "Close others";

/// `closeAllTabs`: closes every tab that can close.
pub const CLOSE_ALL_TABS: &str = "Close all";

/// `splitView` with `right`: moves a tab into a new view beside its own.
pub const SPLIT_RIGHT: &str = "Split right";

/// `splitView` with `down`: moves a tab into a new view below its own.
pub const SPLIT_DOWN: &str = "Split down";

/// `moveToView` with `previous`: moves a tab to the view before its own.
pub const MOVE_TO_PREVIOUS_VIEW: &str = "Move to previous view";

/// `moveToView` with `next`: moves a tab to the view after its own.
pub const MOVE_TO_NEXT_VIEW: &str = "Move to next view";

/// `viewOfViews`: names one of several views' tab lists, from the views' label.
pub fn view_of_views(label: &str, index: usize, count: usize) -> String {
    format!("{label}, view {} of {}", grouped(index), grouped(count))
}

/// `duplicate`: copies an entry after itself.
pub const DUPLICATE: &str = "Duplicate";

/// `delete`: deletes an entry.
pub const DELETE: &str = "Delete";

/// `actionFailed`: the fallback message of a failure that gave none.
pub const ACTION_FAILED: &str = "The action could not be completed.";

/// `attachmentList`: names a file upload's list of files.
pub const ATTACHMENTS: &str = "Attachments";

/// `browse`: the drop zone's button that opens the file chooser.
pub const BROWSE: &str = "Browse";

/// `addFile`: a single-file field's command.
pub const ADD_FILE: &str = "Add a file";

/// `addFiles`: a several-file field's command.
pub const ADD_FILES: &str = "Add files";

/// `removedFiles`: titles a file field's removed committed files.
pub const REMOVED_FILES: &str = "Removed files";

/// `fileSizeLimit`: the size limit in a file upload's description.
pub fn file_size_limit(size: &str) -> String {
    format!("Up to {size}")
}

/// `fileCountLimit`: the count limit in a file upload's description.
pub fn file_count_limit(count: usize) -> String {
    if count == 1 {
        "One file".to_owned()
    } else {
        format!("Up to {} files", grouped(count))
    }
}

/// `fileKindFamily`: an accepted MIME family (`image/*`) as readers name it.
pub fn file_kind_family(family: &str) -> String {
    match family {
        "image" => "images".to_owned(),
        "video" => "videos".to_owned(),
        "audio" => "audio files".to_owned(),
        "text" => "text files".to_owned(),
        other => format!("{other} files"),
    }
}

/// `rejectedFileType`, `rejectedFileSize`, `rejectedFileSmall`, `rejectedFileCount` and
/// `rejectedFileUnchecked`: counts the files refused for one reason (`type`, `size`, `small`,
/// `count` or `unchecked`).
pub fn rejected_files(reason: &str, count: usize) -> String {
    let (one, other) = match reason {
        "type" => ("is not an accepted type.", "are not an accepted type."),
        "size" => ("is too large.", "are too large."),
        "small" => ("is too small.", "are too small."),
        "count" => ("is over the file limit.", "are over the file limit."),
        _ => ("could not be checked.", "could not be checked."),
    };
    if count == 1 {
        format!("1 file {one}")
    } else {
        format!("{} files {other}", grouped(count))
    }
}

/// `rejectedFileNamed`: names the files refused for one reason (`type`, `size`, `small` or
/// `unchecked`); `names` is already joined as a list.
pub fn rejected_files_named(reason: &str, names: &str, count: usize) -> String {
    let (one, other) = match reason {
        "type" => ("is not an accepted type.", "are not an accepted type."),
        "size" => ("is too large.", "are too large."),
        "small" => ("is too small.", "are too small."),
        _ => ("could not be checked.", "could not be checked."),
    };
    format!("{names} {}", if count == 1 { one } else { other })
}

/// `rejectedFileReason`: a file the owner's check refused, with its message.
pub fn rejected_file_reason(name: &str, reason: &str) -> String {
    format!("{name}: {reason}")
}

/// `moveFile`: names a listed file's drag handle.
pub fn move_file(name: &str) -> String {
    format!("Move {name}")
}

/// `fileMoved`: announces a listed file's move.
pub fn file_moved(name: &str, position: usize, count: usize) -> String {
    format!(
        "{name} moved to position {} of {}",
        grouped(position),
        grouped(count)
    )
}

/// `downloadFile`: names a file's download link.
pub fn download_file(name: &str) -> String {
    format!("Download {name}")
}

/// `signatureMethod`: names a signature pad's mode choice.
pub const SIGNATURE_METHOD: &str = "Signature method";

/// `signatureDraw`, `signatureType` and `signatureImage`: the signature pad's modes.
pub const SIGNATURE_DRAW: &str = "Draw";
/// See [`SIGNATURE_DRAW`].
pub const SIGNATURE_TYPE: &str = "Type";
/// See [`SIGNATURE_DRAW`].
pub const SIGNATURE_IMAGE: &str = "Image";

/// `signatureTypePlaceholder`: the typed signature's hint.
pub const SIGNATURE_TYPE_PLACEHOLDER: &str = "Type your name";

/// `signatureStrokes`: describes the drawing area by its stroke count.
pub fn signature_strokes(count: usize) -> String {
    match count {
        0 => "Drawing area, empty".to_owned(),
        1 => "Drawing area, 1 stroke".to_owned(),
        count => format!("Drawing area, {} strokes", grouped(count)),
    }
}

/// `undoStroke`: removes a drawing's last stroke.
pub const UNDO_STROKE: &str = "Undo stroke";

/// `uploadSignatureImage`: asks for a signature image file.
pub const UPLOAD_SIGNATURE_IMAGE: &str = "Upload image";

/// `pasteSignatureImage`: takes a signature image from the clipboard.
pub const PASTE_SIGNATURE_IMAGE: &str = "Paste image";

/// `signatureImageEmpty`: the empty image area's hint.
pub const SIGNATURE_IMAGE_EMPTY: &str = "No image yet. Upload or paste one.";

/// `signatureImageType`: refuses a file that is not a PNG, JPEG, WebP or GIF image.
pub const SIGNATURE_IMAGE_TYPE: &str = "Choose a PNG, JPEG, WebP or GIF image.";

/// `signatureImageSize`: refuses an image over the size limit.
pub fn signature_image_size(size: &str) -> String {
    format!("Choose an image of {size} or less.")
}

/// `signatureImageUnreadable`: refuses an image that cannot be read.
pub const SIGNATURE_IMAGE_UNREADABLE: &str = "The image could not be read.";

/// `signatureImageNoPaste`: a paste that found no image.
pub const SIGNATURE_IMAGE_NO_PASTE: &str = "The clipboard holds no image.";

/// `assetSearch`: names the asset picker's search box.
pub const ASSET_SEARCH: &str = "Search images";

/// `assetResults`: names the asset picker's results.
pub const ASSET_RESULTS: &str = "Images";

/// `assetsEmpty`: a search that found no assets.
pub const ASSETS_EMPTY: &str = "No images found";

/// `assetThumbnailUnavailable`: in place of a thumbnail that failed to load.
pub const ASSET_THUMBNAIL_UNAVAILABLE: &str = "No preview";

/// `insert`: places the chosen item.
pub const INSERT: &str = "Insert";

/// `timelineItemColumn`: the table view's item column.
pub const TIMELINE_ITEM_COLUMN: &str = "Item";

/// `timelineRowColumn`: the table view's row column.
pub const TIMELINE_ROW_COLUMN: &str = "Row";

/// `timelineStartColumn`: the table view's first day column.
pub const TIMELINE_START_COLUMN: &str = "Start";

/// `timelineEndColumn`: the table view's last day column.
pub const TIMELINE_END_COLUMN: &str = "End";

/// `timelineProgressColumn`: the table view's progress column.
pub const TIMELINE_PROGRESS_COLUMN: &str = "Progress";

/// `timelineDates`: a bar's days.
pub fn timeline_dates(start: &str, end: &str) -> String {
    format!("{start} to {end}")
}

/// `timelineMilestone`: a milestone's day.
pub fn timeline_milestone(date: &str) -> String {
    format!("Milestone on {date}")
}

/// `timelineProgress`: a bar's progress.
pub fn timeline_progress(percent: &str) -> String {
    format!("{percent} complete")
}

/// `timelineDependsOn`: the items an item follows.
pub fn timeline_depends_on(names: &str) -> String {
    format!("Depends on {names}")
}

/// `timelineConflict`: an item that starts before an item it follows ends.
pub const TIMELINE_CONFLICT: &str = "Starts before an item it depends on ends";

/// `timelineKeyboardHint`: the keys that move an item, and change a bar's end.
pub fn timeline_keyboard_hint(bar: bool) -> &'static str {
    if bar {
        "Arrow keys move it; Shift and arrow keys change its end"
    } else {
        "Arrow keys move it"
    }
}

/// `timelineQuarter`: a quarter in the time scale.
pub fn timeline_quarter(quarter: u32) -> String {
    format!("Q{quarter}")
}

/// `commandPalette`: names a command palette's dialog.
pub const COMMAND_PALETTE: &str = "Command palette";

/// `searchCommands`: names and hints a command palette's search field.
pub const SEARCH_COMMANDS: &str = "Search commands";

/// `codeBlockTitle` for a code block.
pub const CODE_BLOCK_CODE: &str = "Code";

/// `codeBlockTitle` for a terminal block.
pub const CODE_BLOCK_TERMINAL: &str = "Terminal";

/// `codeBlockCopy`: copies a code block's code.
pub const CODE_BLOCK_COPY: &str = "Copy code";

/// `codeBlockCopyOutput`: copies a terminal block that holds only output.
pub const CODE_BLOCK_COPY_OUTPUT: &str = "Copy output";

/// `codeBlockApply`: applies a code block's code.
pub const CODE_BLOCK_APPLY: &str = "Apply";

/// `codeBlockCopyCommands`: copies a terminal block's commands, by their count.
pub fn code_block_copy_commands(count: usize) -> String {
    if count == 1 {
        "Copy command".to_owned()
    } else {
        "Copy commands".to_owned()
    }
}

/// `mathPending`: says a math preview is typesetting its source.
pub const MATH_PENDING: &str = "Typesetting\u{2026}";

/// `mathInvalid`: says a math source does not typeset, before the typesetter's own reason.
pub const MATH_INVALID: &str = "Invalid math";

/// `mathPreview`: names a math field's preview of its source.
pub const MATH_PREVIEW: &str = "Preview";

/// `mathTooLong`: says a math source is too long to preview, from the longest length previewed.
pub fn math_too_long(max_length: usize) -> String {
    format!(
        "Longer than {} characters, so not previewed.",
        grouped(max_length)
    )
}

/// `countOrMore`: how a count with more beyond it reads (`12 or more`).
pub fn count_or_more(count: usize) -> String {
    format!("{} or more", grouped(count))
}

/// A count with its thousands grouped, as `Intl.NumberFormat('en')` writes it: 10,000.
pub(crate) fn grouped(count: impl std::fmt::Display) -> String {
    crate::format::group_thousands(&count.to_string())
}

/// A count with what it counts, as the messages' `plural` writes it: "1 match", "1,200 matches".
pub(crate) fn counted(count: impl std::fmt::Display, one: &str, many: &str) -> String {
    let count = grouped(count);
    let noun = if count == "1" { one } else { many };
    format!("{count} {noun}")
}

/// `attachmentList`: names a list of attachments.
pub const ATTACHMENT_LIST: &str = "Attachments";

/// Names the button at the end of a composer's row of files that shows the next of those past its
/// end (not in ui-components).
pub fn more_attachments(count: usize) -> String {
    if count == 1 {
        "1 more file".to_owned()
    } else {
        format!("{} more files", grouped(count))
    }
}

/// `viewAttachment`: names an image attachment's preview button.
pub fn view_attachment(name: &str) -> String {
    format!("View {name}")
}

/// `attachmentUploading`: names an attachment's upload progress.
pub fn attachment_uploading(name: &str) -> String {
    format!("Uploading {name}")
}

/// `attachmentFailed`: says an attachment's upload failed.
pub fn attachment_failed(name: &str) -> String {
    format!("{name} could not be uploaded.")
}

/// `edit`: the built-in action that asks the owner to edit an item.
pub const EDIT: &str = "Edit";

/// `month`, `week`, `day` and `agenda`: a calendar view's choices.
pub const MONTH: &str = "Month";
/// See [`MONTH`].
pub const WEEK: &str = "Week";
/// See [`MONTH`].
pub const DAY: &str = "Day";
/// See [`MONTH`].
pub const AGENDA: &str = "Agenda";

/// `calendarViews`: names a calendar view's choice of view.
pub const CALENDAR_VIEWS: &str = "View";

/// `noEvents`: an agenda period without events.
pub const NO_EVENTS: &str = "No events";

/// `allDay`: the label beside a week's all-day bars, and a one-day all-day event's time.
pub const ALL_DAY: &str = "All day";

/// `previousRange`: names the button that moves a calendar back by its `unit` (month, week or
/// day).
pub fn previous_range(unit: &str) -> String {
    match unit {
        "month" => "Previous month".to_owned(),
        "day" => "Previous day".to_owned(),
        _ => "Previous week".to_owned(),
    }
}

/// `nextRange`: names the button that moves a calendar on by its `unit`.
pub fn next_range(unit: &str) -> String {
    match unit {
        "month" => "Next month".to_owned(),
        "day" => "Next day".to_owned(),
        _ => "Next week".to_owned(),
    }
}

/// `moreEvents`: a crowded day's button.
pub fn more_events(count: usize) -> String {
    format!("+{} more", grouped(count))
}

/// `calendarEvent`: an event's name, its title and when it happens.
pub fn calendar_event(title: &str, when: &str) -> String {
    format!("{title}, {when}")
}

/// `eventActions`: names an event's menu.
pub fn event_actions(title: &str) -> String {
    format!("{title} actions")
}

/// `changeEventStart`: names an event's start edge.
pub fn change_event_start(title: &str) -> String {
    format!("Change start of {title}")
}

/// `changeEventEnd`: names an event's end edge.
pub fn change_event_end(title: &str) -> String {
    format!("Change end of {title}")
}

/// `expandAll`: a tree's context menu command that expands every branch.
pub const EXPAND_ALL: &str = "Expand all";

/// `collapseAll`: a tree's context menu command that collapses every branch.
pub const COLLAPSE_ALL: &str = "Collapse all";

/// `collapsePanel`: names a toggle that collapses `panel`.
pub fn collapse_panel(panel: &str) -> String {
    format!("Collapse {panel}")
}

/// React Aria's expand button of a table row named `row`.
pub fn expand_row(row: &str) -> String {
    format!("Expand {row}")
}

/// React Aria's collapse button of a table row named `row`.
pub fn collapse_row(row: &str) -> String {
    format!("Collapse {row}")
}

/// `expandPanel`: names a toggle that expands `panel`.
pub fn expand_panel(panel: &str) -> String {
    format!("Expand {panel}")
}

/// `addCard`: a board cell's add button.
pub const ADD_CARD: &str = "Add card";

/// `noCards`: an empty board cell.
pub const NO_CARDS: &str = "No cards";

/// `cardCount`: a count of cards, read with its limit: `3 cards`, `3 cards, limit 5` or `6 cards,
/// over the limit of 5`.
pub fn card_count(count: usize, limit: Option<usize>) -> String {
    let cards = counted(count, "card", "cards");
    match limit {
        Some(limit) if count > limit => {
            format!("{cards}, over the limit of {}", grouped(limit))
        }
        Some(limit) => format!("{cards}, limit {}", grouped(limit)),
        None => cards,
    }
}

/// `cardCountOfLimit`: a count shown against its limit, `3/5`.
pub fn card_count_of_limit(count: usize, limit: usize) -> String {
    format!("{}/{}", grouped(count), grouped(limit))
}

/// `moveColumn`: names a board column's drag handle.
pub fn move_column(column: &str) -> String {
    format!("Move column {column}")
}

/// `imageLoadFailed`: an image that failed to load, named by its description or address.
pub fn image_load_failed(name: &str) -> String {
    format!("\u{201c}{name}\u{201d} could not be loaded.")
}

/// `rotateClockwise`: names the button that turns an image a quarter turn.
pub const ROTATE_CLOCKWISE: &str = "Rotate clockwise";

/// `thumbnails`: names a media viewer's thumbnail strip.
pub const THUMBNAILS: &str = "Thumbnails";

/// `previewUnavailable`: a file the viewer cannot draw.
pub const PREVIEW_UNAVAILABLE: &str = "No preview is available for this file.";

/// `mediaStage`: names a media viewer's stage after the shown file.
pub fn media_stage(name: &str) -> String {
    format!("{name}, viewer")
}

/// `textDiffSummary`: a text diff's counts of added and removed lines.
pub fn text_diff_summary(added: usize, removed: usize) -> String {
    let lines = |count: usize| counted(count, "line", "lines");
    format!("{} added, {} removed", lines(added), lines(removed))
}

/// `textDiffLine`: how a line of a text diff changed, and its numbers on the sides drawn.
pub fn text_diff_line(
    change: &str,
    old_number: Option<usize>,
    new_number: Option<usize>,
) -> String {
    let mut text = match change {
        "added" => "Added",
        "removed" => "Removed",
        _ => "Unchanged",
    }
    .to_owned();
    if let Some(number) = old_number {
        text.push_str(", old line ");
        text.push_str(&grouped(number));
    }
    if let Some(number) = new_number {
        text.push_str(", new line ");
        text.push_str(&grouped(number));
    }
    text
}

/// `textDiffShowLines`: the button that shows folded unchanged lines.
pub fn text_diff_show_lines(count: usize) -> String {
    format!("Show {}", counted(count, "more line", "more lines"))
}

/// `textDiffPreviousChange`: names the button that moves to the previous change.
pub const TEXT_DIFF_PREVIOUS_CHANGE: &str = "Previous change";

/// `textDiffNextChange`: names the button that moves to the next change.
pub const TEXT_DIFF_NEXT_CHANGE: &str = "Next change";

/// `textDiffLines`: names a unified text diff's pane.
pub const TEXT_DIFF_LINES: &str = "Lines";

/// `valueBefore`: names the earlier of two values compared.
pub const VALUE_BEFORE: &str = "Before";

/// `valueAfter`: names the later of two values compared.
pub const VALUE_AFTER: &str = "After";

/// `moveTile`: names a dashboard tile's move handle.
pub fn move_tile(tile: &str) -> String {
    format!("Move {tile}")
}

/// `resizeTile`: names a dashboard tile's resize handle.
pub fn resize_tile(tile: &str) -> String {
    format!("Resize {tile}")
}

/// `tileMoved`: where a moved dashboard tile now starts, counting columns and rows from 1.
pub fn tile_moved(tile: &str, column: u32, row: u32) -> String {
    format!(
        "{tile} moved to column {}, row {}",
        grouped(column),
        grouped(row)
    )
}

/// `tileResized`: the columns and rows a resized dashboard tile now spans.
pub fn tile_resized(tile: &str, columns: u32, rows: u32) -> String {
    let columns = counted(columns, "column", "columns");
    let rows = counted(rows, "row", "rows");
    format!("{tile} resized to {columns} by {rows}")
}

/// `removeTile`: removes a dashboard tile from the layout, from its menu.
pub fn remove_tile(tile: &str) -> String {
    format!("Remove {tile}")
}

/// `tileRemoved`: a dashboard tile removed from the layout.
pub fn tile_removed(tile: &str) -> String {
    format!("{tile} removed")
}

/// `tileActions`: names a dashboard tile's context menu.
pub fn tile_actions(tile: &str) -> String {
    format!("{tile} actions")
}

/// `contextMenu`: names a context menu that has no name of its own.
pub const CONTEXT_MENU: &str = "Context menu";

/// `rowActions`: names the context menu of a tree's row.
pub const ROW_MENU: &str = "Row actions";

/// `gridSpaceActions`: names the menu of a dashboard grid's empty space.
pub const GRID_SPACE_ACTIONS: &str = "Empty space actions";

/// `relationItems`: the corner header of a relation matrix, naming its rows.
pub const RELATION_ITEMS: &str = "Items";

/// `related`: a relation without a known kind.
pub const RELATED: &str = "Related";

/// `relationCount`: how many relations a matrix row or column holds.
pub fn relation_count(count: usize) -> String {
    match count {
        0 => "No relations".to_owned(),
        1 => "1 relation".to_owned(),
        _ => format!("{} relations", grouped(count)),
    }
}

/// `removeRelation`: removes a matrix cell's relation, from its menu.
pub const REMOVE_RELATION: &str = "Remove relation";

/// `moveItem`: moves a matrix row or column one place, `direction` being `left`, `right`, `up`
/// or `down`.
pub fn move_item(direction: &str) -> String {
    format!("Move {direction}")
}

/// `insertRelationItem`: inserts a matrix row or column beside one, `side` being `above`,
/// `below`, `left` or `right`.
pub fn insert_relation_item(side: &str) -> String {
    format!("Insert {side}")
}

/// `treeComparison`: names a tree comparison's tree.
pub const TREE_COMPARISON: &str = "Comparison";

/// `treeChangesOnly`: names the switch that keeps only differences.
pub const TREE_CHANGES_ONLY: &str = "Only differences";

/// `treePreviousChange`: names the button that steps to the previous difference.
pub const TREE_PREVIOUS_CHANGE: &str = "Previous difference";

/// `treeNextChange`: names the button that steps to the next difference.
pub const TREE_NEXT_CHANGE: &str = "Next difference";

/// `treeGoToNewPosition`: names a moved row's button at its old position.
pub const TREE_GO_TO_NEW_POSITION: &str = "Go to new position";

/// `treeGoToOldPosition`: names a moved row's button at its new position.
pub const TREE_GO_TO_OLD_POSITION: &str = "Go to old position";

/// `treeNoDifferences`: two trees that do not differ.
pub const TREE_NO_DIFFERENCES: &str = "No differences";

/// `treeAddedCount`, `treeRemovedCount`, `treeChangedCount`, `treeMovedCount`: one count of the
/// summary, by its kind (`added`, `removed`, `changed`, `moved`).
pub fn tree_change_count(kind: &str, count: usize) -> String {
    format!("{} {kind}", grouped(count))
}

/// `treeAddedRow`, `treeRemovedRow`, `treeChangedRow`, `treeMovedAwayRow`, `treeMovedHereRow`:
/// a compared row's name; `previous` is a changed row's old label when it differs.
pub fn tree_row_name(label: &str, kind: &str, previous: Option<&str>) -> String {
    match (kind, previous) {
        ("changed", Some(previous)) => format!("{label}, changed from {previous}"),
        ("moved away", _) => format!("{label}, moved away"),
        ("moved here", _) => format!("{label}, moved here"),
        _ => format!("{label}, {kind}"),
    }
}

/// `filterRows`: the table's search box.
pub const FILTER_ROWS: &str = "Filter rows";

/// `rowActions`: the table's actions column.
pub const ROW_ACTIONS: &str = "Actions";

/// `columns`: the table's columns menu.
pub const COLUMNS: &str = "Columns";

/// The checkbox that selects the row, card or item `name`.
pub fn select_named(name: &str) -> String {
    format!("Select {name}")
}

/// React Aria's select-all checkbox name.
pub const SELECT_ALL: &str = "Select All";

/// `resize`: a table column's resizer, named with the column.
pub fn resize_column(column: &str) -> String {
    format!("Resize {column}")
}

/// `paginationOf`: the pagination of a named table.
pub fn pagination_of(name: &str) -> String {
    format!("{name} pagination")
}

/// `mergeViewOurs`: titles our side of a merge.
pub const MERGE_VIEW_OURS: &str = "Ours";

/// `mergeViewBase`: titles the common base of a merge.
pub const MERGE_VIEW_BASE: &str = "Base";

/// `mergeViewTheirs`: titles their side of a merge.
pub const MERGE_VIEW_THEIRS: &str = "Theirs";

/// `mergeViewResult`: titles a merge's result.
pub const MERGE_VIEW_RESULT: &str = "Result";

/// `mergeViewConflictCount`: the unresolved conflicts of a merge.
pub fn merge_view_conflict_count(unresolved: usize, total: usize) -> String {
    match (unresolved, total) {
        (_, 0) => "No conflicts".to_owned(),
        (0, 1) => "Conflict resolved".to_owned(),
        (0, total) => format!("All {} conflicts resolved", grouped(total)),
        (unresolved, 1) => format!("{} of 1 conflict unresolved", grouped(unresolved)),
        (unresolved, total) => format!(
            "{} of {} conflicts unresolved",
            grouped(unresolved),
            grouped(total)
        ),
    }
}

/// `mergeViewConflict`: titles a conflict by its position.
pub fn merge_view_conflict(index: usize, total: usize) -> String {
    format!("Conflict {} of {}", grouped(index), grouped(total))
}

/// `mergeViewConflictResult`: names a conflict's editor.
pub fn merge_view_conflict_result(index: usize) -> String {
    format!("Result of conflict {}", grouped(index))
}

/// `mergeViewUnresolved`: a conflict not resolved yet.
pub const MERGE_VIEW_UNRESOLVED: &str = "Unresolved";

/// `mergeViewResolved`: a resolved conflict.
pub const MERGE_VIEW_RESOLVED: &str = "Resolved";

/// `mergeViewTake`: the button that resolves a conflict with one side's lines.
pub fn merge_view_take(side: &str) -> String {
    format!("Take {side}")
}

/// `mergeViewTakeBoth`: the button that takes our lines, then theirs.
pub const MERGE_VIEW_TAKE_BOTH: &str = "Take both";

/// `mergeViewPreviousConflict`: names the button that moves to the previous conflict.
pub const MERGE_VIEW_PREVIOUS_CONFLICT: &str = "Previous conflict";

/// `mergeViewNextConflict`: names the button that moves to the next conflict.
pub const MERGE_VIEW_NEXT_CONFLICT: &str = "Next conflict";

/// `mergeViewLine`: a merge line's change (`changed`, `conflict` or other) and number.
pub fn merge_view_line(change: &str, number: usize) -> String {
    match change {
        "changed" => format!("Changed, line {}", grouped(number)),
        "conflict" => format!("Conflict, line {}", grouped(number)),
        _ => format!("Line {}", grouped(number)),
    }
}

/// `redlineComparison`: names a redline compare.
pub const REDLINE_COMPARISON: &str = "Document comparison";
/// `redlineFormatChange`: notes a block whose formatting alone changed.
pub const REDLINE_FORMAT_CHANGE: &str = "Formatting changed";
/// `redlineGoToNewPosition`: a moved block's button at its old position.
pub const REDLINE_GO_TO_NEW_POSITION: &str = "Go to new position";
/// `redlineGoToOldPosition`: a moved block's button at its new position.
pub const REDLINE_GO_TO_OLD_POSITION: &str = "Go to old position";
/// `redlinePreviousChange`.
pub const REDLINE_PREVIOUS_CHANGE: &str = "Previous change";
/// `redlineNextChange`.
pub const REDLINE_NEXT_CHANGE: &str = "Next change";
/// `redlineAccept`.
pub const REDLINE_ACCEPT: &str = "Accept";
/// `redlineReject`.
pub const REDLINE_REJECT: &str = "Reject";

/// `redlineSummary`: the counts of changed blocks, those that are not zero.
pub fn redline_summary(added: usize, removed: usize, changed: usize, moved: usize) -> String {
    let parts: Vec<String> = [
        (added, "added"),
        (removed, "removed"),
        (changed, "changed"),
        (moved, "moved"),
    ]
    .into_iter()
    .filter(|(count, _)| *count > 0)
    .map(|(count, kind)| format!("{} {kind}", grouped(count)))
    .collect();
    if parts.is_empty() {
        "No differences".to_owned()
    } else {
        parts.join(", ")
    }
}

/// `redlineBlockType`: a block's kind (`heading`, `listItem`, `paragraph`, `quote`, else a code
/// block), with its level where the kind has one.
pub fn redline_block_type(kind: &str, level: Option<u32>) -> String {
    match (kind, level.unwrap_or(0)) {
        ("heading", 0) => "Heading".to_owned(),
        ("heading", level) => format!("Heading {level}"),
        ("listItem", 0 | 1) => "List item".to_owned(),
        ("listItem", level) => format!("List item, level {level}"),
        ("paragraph", _) => "Paragraph".to_owned(),
        ("quote", _) => "Quote".to_owned(),
        _ => "Code block".to_owned(),
    }
}

/// `redlineRow`: how a row's block changed (`unchanged`, `changed`, `added`, `removed`,
/// `movedFrom`, else moved here) and its kind.
pub fn redline_row(change: &str, block_type: &str) -> String {
    let change = match change {
        "unchanged" => "Unchanged",
        "changed" => "Changed",
        "added" => "Added",
        "removed" => "Removed",
        "movedFrom" => "Moved away",
        _ => "Moved here",
    };
    format!("{change}: {block_type}")
}

/// `redlineTypeChange`: a block's kind changed.
pub fn redline_type_change(old_type: &str, new_type: &str) -> String {
    format!("{old_type} became {new_type}")
}

/// `addComment`: names a comment composer's text box.
pub const ADD_COMMENT: &str = "Add a comment";
/// `comment`: a comment composer's submit button.
pub const COMMENT: &str = "Comment";
/// `suggestions`: names a composer's list of suggestions.
pub const SUGGESTIONS: &str = "Suggestions";

/// `mentionGroupCount`: how many members a group a mention names holds.
pub fn mention_group_count(count: u64) -> String {
    counted(count, "member", "members")
}

/// `removedFromMessage`: announces a pill removed from a composer.
pub fn removed_from_message(label: &str) -> String {
    format!("{label} removed")
}

/// `resolved`: a resolved thread's status.
pub const RESOLVED: &str = "Resolved";
/// `resolve`: resolves a thread.
pub const RESOLVE: &str = "Resolve";
/// `reopen`: reopens a resolved thread.
pub const REOPEN: &str = "Reopen";
/// `reply`: names a thread's reply box and its submit button.
pub const REPLY: &str = "Reply";
/// `editComment`: names a comment's editor.
pub const EDIT_COMMENT: &str = "Edit comment";
/// `deleteComment`: titles the confirmation before a comment is deleted.
pub const DELETE_COMMENT: &str = "Delete comment";
/// `deleteCommentMessage`: what deleting a comment does.
pub const DELETE_COMMENT_MESSAGE: &str = "The comment will be removed from the thread.";
/// `commentActions`: names a comment's menu.
pub const COMMENT_ACTIONS: &str = "Comment actions";
/// `moreActions`: names a menu of further actions.
pub const MORE_ACTIONS: &str = "More actions";
/// `commentThread`: names a comment thread.
pub const COMMENT_THREAD: &str = "Comment thread";
/// `edited`: marks an edited comment.
pub const EDITED: &str = "Edited";

/// `showMoreReplies`: reveals a long thread's hidden replies.
pub fn show_more_replies(count: usize) -> String {
    format!("Show {}", counted(count, "more reply", "more replies"))
}

/// `itemList` with the `and` type: "A, B, and C", as `Intl.ListFormat` joins a conjunction.
#[must_use]
pub fn item_list_and(items: &[&str]) -> String {
    item_list(items, "and")
}

/// `conversation`: names a chat transcript's feed.
pub const CONVERSATION: &str = "Conversation";
/// `jumpToLatest`: scrolls a conversation to its latest message.
pub const JUMP_TO_LATEST: &str = "Jump to latest";
/// The jump button that scrolls a message scroller back to its start.
pub const SCROLL_BACKWARD: &str = "Scroll backward";

/// `scrollForward`: names the button that pages a scrolling strip toward its end.
pub const SCROLL_FORWARD: &str = "Scroll forward";

/// `opensInNewTab`: ends the name of a link that opens in a new tab.
pub fn opens_in_new_tab(text: &str) -> String {
    format!("{text} (opens in a new tab)")
}

/// `moreItems`: names the menu of the tools that do not fit in a row.
pub fn more_items(count: usize) -> String {
    counted(count, "more item", "more items")
}
/// A message composer's text box.
pub const MESSAGE: &str = "Message";
/// A message composer's send button.
pub const SEND: &str = "Send";
/// The send button while a sent message waits for the host.
pub const SENDING: &str = "Sending";
/// The send button while a reply runs and can be stopped.
pub const STOP: &str = "Stop";
/// A message composer's attach button.
pub const ATTACH_FILES: &str = "Attach files";
/// A message composer's emoji button.
pub const INSERT_EMOJI: &str = "Insert emoji";
/// A message composer's button that opens the draft's only link.
pub const OPEN_DRAFT_LINK: &str = "Open link in draft";
/// A message composer's button that lists the draft's links to open.
pub const OPEN_DRAFT_LINKS: &str = "Open a link in draft";
/// A message composer's "+" menu button.
pub const COMPOSER_MENU: &str = "Add and more";

/// A composer select's name: its label and the current option ("Approval: Ask first").
pub fn composer_select_trigger(label: &str, value: &str) -> String {
    format!("{label}: {value}")
}
/// `jumpToUnread`: jumps to the first unread message.
pub const JUMP_TO_UNREAD: &str = "Jump";
/// `loadingOlderMessages`: names the indicator, and is announced, while older messages load.
pub const LOADING_OLDER_MESSAGES: &str = "Loading older messages";
/// `chatMessageDeleted`: replaces the content of a deleted message.
pub const CHAT_MESSAGE_DELETED: &str = "Message deleted";
/// `chatReplyFailed`: the error of a reply that failed without saying why.
pub const CHAT_REPLY_FAILED: &str = "The reply could not be finished.";

/// `chatStopped`: marks a reply the reader stopped before it finished.
pub const CHAT_STOPPED: &str = "Stopped";
/// `chatNewMessages`: marks where the messages the reader has not seen begin.
pub const CHAT_NEW_MESSAGES: &str = "New messages";

/// `chatMessageLabel`: names a message from its author and its absolute time.
#[must_use]
pub fn chat_message_label(author: Option<&str>, time: Option<&str>) -> String {
    match (author, time) {
        (Some(author), Some(time)) => format!("{author}, {time}"),
        (Some(one), None) | (None, Some(one)) => one.to_owned(),
        (None, None) => String::new(),
    }
}

/// `chatQuoteLabel`: names a quote that jumps to the quoted message.
#[must_use]
pub fn chat_quote_label(author: &str, excerpt: &str) -> String {
    format!("Quote from {author}: {excerpt}")
}

/// `chatTyping`: says who is typing (`Ana and 2 others are typing…`); empty for nobody.
#[must_use]
pub fn chat_typing(names: &[&str]) -> String {
    match names {
        [] => String::new(),
        [one] => format!("{one} is typing\u{2026}"),
        [first, second] => format!("{first} and {second} are typing\u{2026}"),
        [first, rest @ ..] => format!("{first} and {} others are typing\u{2026}", rest.len()),
    }
}

/// `chatSeenBy`: says who has seen a message (`Seen by Ana, Ben and 3 others`).
#[must_use]
pub fn chat_seen_by(names: &[&str]) -> String {
    if let [first, second, rest @ ..] = names
        && rest.len() > 1
    {
        format!("Seen by {first}, {second} and {} others", rest.len())
    } else {
        format!("Seen by {}", item_list_and(names))
    }
}

/// `newMessageAnnouncement`: announces a message from its author (none for a notice) and text.
#[must_use]
pub fn new_message_announcement(author: Option<&str>, text: &str) -> String {
    match author {
        Some(author) => format!("New message from {author}: {text}"),
        None => format!("New message: {text}"),
    }
}

/// `newMessageCount`: counts new messages, on the jump button and in announcements.
#[must_use]
pub fn new_message_count(count: usize) -> String {
    counted(count, "new message", "new messages")
}

/// `unreadMessageCount`: counts the unread messages in the unread bar.
#[must_use]
pub fn unread_message_count(count: usize) -> String {
    format!("{} unread", grouped(count))
}

/// `olderMessagesLoaded`: announces how many older messages were added above.
#[must_use]
pub fn older_messages_loaded(count: usize) -> String {
    format!(
        "{} loaded",
        counted(count, "older message", "older messages")
    )
}

/// `chatReasoningStreaming`: labels reasoning while it streams in.
pub const CHAT_REASONING_STREAMING: &str = "Thinking\u{2026}";
/// `chatStepsRunning`: labels a group of steps while its run goes on.
pub const CHAT_STEPS_RUNNING: &str = "Working\u{2026}";
/// Marks the place where the conversation is being condensed (RC-CHAT-ACTIVITY-5).
pub const CHAT_COMPACTING: &str = "Compacting the conversation\u{2026}";
/// Marks the place where the conversation was condensed.
pub const CHAT_COMPACTED: &str = "Conversation compacted";
/// Marks the place where condensing the conversation was stopped.
pub const CHAT_COMPACTION_STOPPED: &str = "Compaction stopped";
/// Marks the place where condensing the conversation failed.
pub const CHAT_COMPACTION_FAILED: &str = "The conversation could not be compacted";
/// `chatThinking`: the status line's text while the assistant thinks.
pub const CHAT_THINKING: &str = "Thinking\u{2026}";
/// `chatSearch`: names the chat's search.
pub const CHAT_SEARCH: &str = "Search this conversation";
/// `chatSettings`: names the header button that opens the host's AI settings.
pub const CHAT_SETTINGS: &str = "AI settings";
/// `chatSettingsCommand`: describes the built-in `/settings` command, which opens the same AI
/// settings.
pub const CHAT_SETTINGS_COMMAND: &str = "Open the AI settings";
/// `chatHistory`: names the header button that opens the host's earlier conversations.
pub const CHAT_HISTORY: &str = "Chat history";
/// Names and hints the search field in the chat history menu.
pub const CHAT_HISTORY_SEARCH: &str = "Search recent chats";
/// `chatNew`: names the header button that starts a new conversation.
pub const CHAT_NEW: &str = "New chat";
/// `chatReplyingTo`: leads the banner above the composer while the reader writes a reply.
pub const CHAT_REPLYING_TO: &str = "Replying to";
/// `chatCancelReply`: names the button that stops replying.
pub const CHAT_CANCEL_REPLY: &str = "Cancel reply";
/// `chatEditingMessage`: the banner above the composer while the reader edits a message.
pub const CHAT_EDITING_MESSAGE: &str = "Editing your message";
/// `chatEditingQueued`: the banner above the composer while the reader edits a queued message.
pub const CHAT_EDITING_QUEUED: &str = "Editing a queued message";
/// `chatSendOptions`: heads the composer menu's sending options.
pub const CHAT_SEND_OPTIONS: &str = "Sending";
/// `chatCommands`: heads the composer menu's commands.
pub const CHAT_COMMANDS: &str = "Commands";
/// `chatSteerWhilePending`: the option that sends during a reply instead of queuing.
pub const CHAT_STEER_WHILE_PENDING: &str = "Steer automatically";
/// `chatSteerWhilePendingNote`: what steering automatically does.
pub const CHAT_STEER_WHILE_PENDING_NOTE: &str = "Send during a reply instead of queuing";
/// `chatSendWith`: leads the option that sends with a chord.
pub const CHAT_SEND_WITH: &str = "Send with";
/// `move up`: moves a queued message one place earlier.
pub const CHAT_MOVE_UP: &str = "Move up";
/// `move down`: moves a queued message one place later.
pub const CHAT_MOVE_DOWN: &str = "Move down";

/// `chatQueuedMessages`: counts the messages waiting for the running reply to end.
pub fn chat_queued_messages(count: usize) -> String {
    counted(count, "queued message", "queued messages")
}

/// `chatSteerQueued`: names the Steer button of the queued message at `position` (from 1).
pub fn chat_steer_queued(position: usize) -> String {
    format!("Steer with queued message {}", grouped(position))
}

/// `chatEditQueued`: names the Edit item of the queued message at `position` (from 1).
pub fn chat_edit_queued(position: usize) -> String {
    format!("Edit queued message {}", grouped(position))
}

/// `chatReorderQueued`: names the drag handle of the queued message at `position` (from 1).
pub fn chat_reorder_queued(position: usize) -> String {
    format!("Reorder queued message {}", grouped(position))
}

/// `chatRemoveQueued`: names the Remove button of the queued message at `position` (from 1).
pub fn chat_remove_queued(position: usize) -> String {
    format!("Remove queued message {}", grouped(position))
}

/// `chatQueueActions`: names the menu button of the queued message at `position` (from 1).
pub fn chat_queue_actions(position: usize) -> String {
    format!("Actions for queued message {}", grouped(position))
}

/// `chatProgress`: what the chat waits for.
#[cfg(feature = "conversation")]
pub fn chat_progress(action: crate::ChatProgressAction) -> &'static str {
    use crate::ChatProgressAction;
    match action {
        ChatProgressAction::Send => "Sending\u{2026}",
        ChatProgressAction::Queue => "Queuing\u{2026}",
        ChatProgressAction::Steer => "Steering\u{2026}",
        ChatProgressAction::Save => "Saving\u{2026}",
        ChatProgressAction::Remove => "Removing\u{2026}",
    }
}
/// `chatComposerHint`: what a chord does in the composer, such as "Enter to queue".
#[cfg(feature = "conversation")]
pub fn chat_composer_hint(action: crate::ChatHintAction, shortcut: &str) -> String {
    use crate::ChatHintAction;
    let action = match action {
        ChatHintAction::Send => "send",
        ChatHintAction::Queue => "queue",
        ChatHintAction::Steer => "steer",
        ChatHintAction::Save => "save",
    };
    format!("{shortcut} to {action}")
}
/// `chatPlan`: names a plan without a title.
pub const CHAT_PLAN: &str = "Plan";

/// A duration in whole seconds as `4 s`, `1 min 5 s` or `2 min`.
pub(crate) fn whole_duration(seconds: u64) -> String {
    match (seconds / 60, seconds % 60) {
        (0, seconds) => format!("{seconds} s"),
        (minutes, 0) => format!("{minutes} min"),
        (minutes, seconds) => format!("{minutes} min {seconds} s"),
    }
}

/// `chatReasoningComplete`: labels finished reasoning by how long it took in whole seconds.
#[must_use]
pub fn chat_reasoning_complete(seconds: Option<u64>) -> String {
    match seconds {
        None | Some(0) => "Thought for a moment".to_owned(),
        Some(seconds) => format!("Thought for {}", whole_duration(seconds)),
    }
}

/// `chatStepsComplete`: sums up a group of steps from its action phrases, the first capitalized
/// (`Edited files, ran a command`); without any, by how long it took.
#[must_use]
pub fn chat_steps_complete(actions: &[String], seconds: Option<u64>) -> String {
    if actions.is_empty() {
        return match seconds {
            None | Some(0) => "Worked for a moment".to_owned(),
            Some(seconds) => format!("Worked for {}", whole_duration(seconds)),
        };
    }
    let joined = actions.join(", ");
    let mut chars = joined.chars();
    chars.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(chars).collect()
    })
}

/// `chatStepsAction`: one kind of tool call a group made, by how many (`edited files`). `kind` is
/// `read`, `edit`, `command`, `search`, `fetch` or anything else for `other`.
#[must_use]
pub fn chat_steps_action(kind: &str, count: usize) -> &'static str {
    let one = count == 1;
    match (kind, one) {
        ("read", true) => "read a file",
        ("read", false) => "read files",
        ("edit", true) => "edited a file",
        ("edit", false) => "edited files",
        ("command", true) => "ran a command",
        ("command", false) => "ran commands",
        ("search", true) => "ran a search",
        ("search", false) => "ran searches",
        ("fetch", true) => "fetched a page",
        ("fetch", false) => "fetched pages",
        (_, true) => "used a tool",
        (_, false) => "used tools",
    }
}

/// `chatStepsUndone`: how many tool calls of a group did not succeed (`1 step not done`).
#[must_use]
pub fn chat_steps_undone(count: usize) -> String {
    if count == 1 {
        "1 step not done".to_owned()
    } else {
        format!("{} steps not done", grouped(count))
    }
}

/// How far a compaction shrank the conversation, such as `182k to 24k tokens`.
#[must_use]
pub fn chat_compaction_tokens(before: u64, after: u64) -> String {
    format!("{} to {} tokens", short_count(before), short_count(after))
}

/// A count in at most four characters or so: `950`, `24k`, `1.2M`.
fn short_count(count: u64) -> String {
    if count < 1_000 {
        return count.to_string();
    }
    let thousands = count.saturating_add(500) / 1_000;
    if thousands < 1_000 {
        return format!("{thousands}k");
    }
    let tenths = count.saturating_add(50_000) / 100_000;
    match tenths % 10 {
        0 => format!("{}M", tenths / 10),
        rest => format!("{}.{rest}M", tenths / 10),
    }
}

/// `chatPlanProgress`: how many of a plan's steps are done.
#[must_use]
pub fn chat_plan_progress(done: usize, total: usize) -> String {
    format!("{} of {} done", grouped(done), grouped(total))
}

/// `chatPlanStepStatus`: the status words of a plan step. `status` is `pending`, `in-progress`,
/// `done`, `failed` or `skipped`.
#[must_use]
pub fn chat_plan_step_status(status: &str) -> &'static str {
    match status {
        "pending" => "Pending",
        "in-progress" => "In progress",
        "done" => "Done",
        "failed" => "Failed",
        _ => "Skipped",
    }
}

/// `chatPlanChange`: one plan step whose status changed (`Book the hotel: done`).
#[must_use]
pub fn chat_plan_change(label: &str, status: &str) -> String {
    format!("{label}: {}", chat_plan_step_status(status).to_lowercase())
}

/// `chatPlanChanged`: announces the plan steps whose status changed.
#[must_use]
pub fn chat_plan_changed(changes: &[String]) -> String {
    changes.join(", ")
}

/// `toolCallAutoApproved`: marks a call that ran without asking.
pub const TOOL_CALL_AUTO_APPROVED: &str = "Auto-approved";
/// `toolCallArguments`: titles a tool call's arguments.
pub const TOOL_CALL_ARGUMENTS: &str = "Arguments";
/// `toolCallResult`: titles a tool call's result.
pub const TOOL_CALL_RESULT: &str = "Result";
/// `copyToolCallPart` for the arguments.
pub const COPY_TOOL_CALL_ARGUMENTS: &str = "Copy arguments";
/// `copyToolCallPart` for the result.
pub const COPY_TOOL_CALL_RESULT: &str = "Copy result";
/// `toolCallNoDetails`: a call with neither arguments nor a result.
pub const TOOL_CALL_NO_DETAILS: &str = "No details";
/// `approve`: lets a tool run.
pub const APPROVE: &str = "Approve";
/// `toolCallDeny`: refuses to let a tool run.
pub const TOOL_CALL_DENY: &str = "Deny";
/// `toolCallDenyReason`: names the optional reason field that Deny opens.
pub const TOOL_CALL_DENY_REASON: &str = "Reason (optional)";
/// `send`: sends a form.
pub const SEND_FORM: &str = "Send";

/// `toolCallStatus`: a tool call's status words. `status` is `pending`, `running`,
/// `approval-requested`, `succeeded`, `failed`, `denied` or anything else for cancelled.
#[must_use]
pub fn tool_call_status(status: &str) -> &'static str {
    match status {
        "pending" => "Pending",
        "running" => "Running",
        "approval-requested" => "Needs approval",
        "succeeded" => "Done",
        "failed" => "Failed",
        "denied" => "Denied",
        _ => "Cancelled",
    }
}

/// `toolCallApprovalPrompt`: asks the reader to let a tool run.
#[must_use]
pub fn tool_call_approval_prompt(label: &str) -> String {
    format!("Allow \u{201c}{label}\u{201d}?")
}

/// `toolCallAlwaysAllow`: lets a tool run from now on, within the host's scope.
#[must_use]
pub fn tool_call_always_allow(scope: Option<&str>) -> String {
    match scope.filter(|scope| !scope.is_empty()) {
        Some(scope) => format!("Always allow in {scope}"),
        None => "Always allow".to_owned(),
    }
}

/// `toolCallDecision`: the decision on a resolved approval. `decision` is `approved`, `always` or
/// anything else for denied.
#[must_use]
pub fn tool_call_decision(decision: &str, reason: Option<&str>) -> String {
    match (decision, reason.filter(|reason| !reason.is_empty())) {
        ("approved", _) => "Approved".to_owned(),
        ("always", _) => "Always allowed".to_owned(),
        (_, Some(reason)) => format!("Denied: {reason}"),
        (_, None) => "Denied".to_owned(),
    }
}

/// `chatSourcesLabel`: the sources disclosure's label (`Sources (3)`).
#[must_use]
pub fn chat_sources_label(count: usize) -> String {
    format!("Sources ({})", grouped(count))
}

/// `chatCitationLabel`: names a citation marker (`Source 1: Lisbon weather`).
#[must_use]
pub fn chat_citation_label(index: usize, title: &str) -> String {
    format!("Source {}: {title}", grouped(index))
}

/// `questionOther`: names the option for the reader's own answer.
pub const QUESTION_OTHER: &str = "Other";

/// `questionOtherAnswer`: names the field for the Other answer.
pub const QUESTION_OTHER_ANSWER: &str = "Other answer";

/// `questionAnswerPlaceholder`: the hint of a question's answer field.
pub const QUESTION_ANSWER_PLACEHOLDER: &str = "Type your answer";

/// `questionRecommended`: the badge of an option the agent recommends.
pub const QUESTION_RECOMMENDED: &str = "Recommended";

/// `questionAnsweredTab`: describes the tab of an answered question.
pub const QUESTION_ANSWERED_TAB: &str = "Answered";

/// `questionAnswerAllToSubmit`: why Submit is unavailable.
pub const QUESTION_ANSWER_ALL_TO_SUBMIT: &str = "Answer every question to submit.";

/// `questionSubmitFailed`: the answers could not be sent.
pub const QUESTION_SUBMIT_FAILED: &str = "The answers could not be sent. Try again.";

/// `questionNoAnswer`: a summed-up question the reader left without an answer.
pub const QUESTION_NO_ANSWER: &str = "No answer";

/// `questionDismissed`: the status of a dismissed card of questions.
pub const QUESTION_DISMISSED: &str = "Dismissed";

/// `dismiss`: names a button that dismisses something.
pub const DISMISS: &str = "Dismiss";

/// `questionStep`: labels a question's tab when it has no header ("Question 2").
#[must_use]
pub fn question_step(position: usize) -> String {
    format!("Question {}", grouped(position))
}

/// `questionCounter`: the visible position among the questions ("2/3").
#[must_use]
pub fn question_counter(position: usize, count: usize) -> String {
    format!("{}/{}", grouped(position), grouped(count))
}

/// `questionPreview`: names an option's preview.
#[must_use]
pub fn question_preview(label: &str) -> String {
    format!("Preview of {label}")
}

/// `questionAsked`: names a card of questions by its first question and how many it holds.
#[must_use]
pub fn question_asked(question: &str, count: usize) -> String {
    if count == 1 {
        format!("Question: {question}")
    } else {
        format!("{} questions: {question}", grouped(count))
    }
}

/// `messageActions`: names a message's action bar and its context menu.
pub const MESSAGE_ACTIONS: &str = "Message actions";
/// `copy`: names a command that copies something.
pub const COPY: &str = "Copy";
/// `copied`: announces that a copy reached the clipboard.
pub const COPIED: &str = "Copied";
/// `goodResponse`: rates a reply as good (thumbs up).
pub const GOOD_RESPONSE: &str = "Good response";
/// `badResponse`: rates a reply as bad (thumbs down).
pub const BAD_RESPONSE: &str = "Bad response";
/// `feedbackReasons`: names the reasons a reader can pick in the feedback details.
pub const FEEDBACK_REASONS: &str = "Reasons";
/// `feedbackComment`: labels the optional comment in the feedback details.
pub const FEEDBACK_COMMENT: &str = "Comment (optional)";
/// `submitFeedback`: sends the feedback details with the rating.
pub const SUBMIT_FEEDBACK: &str = "Submit";
/// `addReaction`: opens the emoji to react with.
pub const ADD_REACTION: &str = "Add reaction";
/// `deleteMessage`: titles the confirmation before a message is deleted.
pub const DELETE_MESSAGE: &str = "Delete message?";
/// `deleteMessageDescription`: describes what deleting a message does.
pub const DELETE_MESSAGE_DESCRIPTION: &str = "The message will be removed from the conversation.";

/// `feedbackDetails`: titles the feedback details that follow a rating.
#[must_use]
pub fn feedback_details(good: bool) -> &'static str {
    if good {
        "What went well?"
    } else {
        "What went wrong?"
    }
}

/// `chatModel`: titles the model picker's section of models.
pub const CHAT_MODEL: &str = "Model";
/// Titles the approval picker's menu and starts its name; not in ui-components.
pub const CHAT_APPROVAL: &str = "Approval";
/// `chatEffort`: titles the model picker's section of reasoning efforts.
pub const CHAT_EFFORT: &str = "Effort";
/// `chatMoreModels`: names the model picker's item that opens the less used models.
pub const CHAT_MORE_MODELS: &str = "More models";

/// `chatSessionSection`: heads the section of the composer's "+" menu that holds the session's
/// item.
pub const CHAT_SESSION_SECTION: &str = "Session";
/// `chatSessionInfo`: names the "+" menu's item that shows the session's details, and heads the
/// details.
pub const CHAT_SESSION_INFO: &str = "Session info";
/// `chatSessionProvider`: names the row of the providers that served the models.
pub const CHAT_SESSION_PROVIDER: &str = "Provider";
/// `chatSessionModel`: names the row of the models that answered.
pub const CHAT_SESSION_MODEL: &str = "Model";
/// `chatSessionWorkTime`: names the row of how long the model worked.
pub const CHAT_SESSION_WORK_TIME: &str = "Model work time";
/// `chatSessionInputTokens`: names the row of the tokens the model read.
pub const CHAT_SESSION_INPUT_TOKENS: &str = "Input tokens";
/// `chatSessionThinkingTokens`: names the row of the tokens the model spent thinking.
pub const CHAT_SESSION_THINKING_TOKENS: &str = "Thinking tokens";
/// `chatSessionOutputTokens`: names the row of the tokens the model wrote.
pub const CHAT_SESSION_OUTPUT_TOKENS: &str = "Output tokens";
/// `chatSessionUnknown`: stands for a provider or model no reply reported.
pub const CHAT_SESSION_UNKNOWN: &str = "Not reported";

/// `chatSessionDuration`: a work time in whole hours, minutes and seconds, the larger units left
/// out while they are 0: `5 s`, `2 min 5 s`, `1 h 2 min 5 s`.
#[must_use]
pub fn chat_session_duration(hours: u64, minutes: u64, seconds: u64) -> String {
    if hours > 0 {
        format!("{hours} h {minutes} min {seconds} s")
    } else if minutes > 0 {
        format!("{minutes} min {seconds} s")
    } else {
        format!("{seconds} s")
    }
}

/// Names the approval picker's trigger: what the choice is called, then the level in force.
#[must_use]
pub fn chat_approval_trigger(label: &str, level: &str) -> String {
    format!("{label}: {level}")
}

/// `chatModelTrigger`: names the model picker's trigger by the model and, when it takes one,
/// its effort ("Model: Balanced, High effort").
#[must_use]
pub fn chat_model_trigger(model: &str, effort: Option<&str>) -> String {
    match effort {
        Some(effort) => format!("Model: {model}, {effort} effort"),
        None => format!("Model: {model}"),
    }
}

/// `loadMore`: asks a list for its next items.
pub const LOAD_MORE: &str = "Load more";

/// `conversations`: the default name of a list of conversations.
pub const CONVERSATIONS: &str = "Conversations";
/// `searchConversations`: names and hints the search field of a list of conversations.
pub const SEARCH_CONVERSATIONS: &str = "Search conversations";
/// `newChat`: starts a new conversation.
pub const NEW_CHAT: &str = "New chat";
/// `noConversations`: fills a list that has no conversations.
pub const NO_CONVERSATIONS: &str = "No conversations yet";
/// `noMatchingConversations`: fills a list whose search matches no conversation.
pub const NO_MATCHING_CONVERSATIONS: &str = "No matching conversations";
/// `loadingConversations`: announces that the conversations are loading.
pub const LOADING_CONVERSATIONS: &str = "Loading conversations";
/// `loadingMoreConversations`: announces that more conversations are loading.
pub const LOADING_MORE_CONVERSATIONS: &str = "Loading more conversations";

/// `unreadMessages`: reads a conversation's unread count.
#[must_use]
pub fn unread_messages(count: u32) -> String {
    counted(count, "unread message", "unread messages")
}

/// What a conversation row says about its conversation, in reading order
/// (`ChatConversationLabelParts`).
#[derive(Clone, Debug, Default)]
pub struct ConversationLabelParts<'a> {
    /// The conversation's title.
    pub title: &'a str,
    /// The other person's presence, in a one-to-one conversation.
    pub presence: Option<&'a str>,
    /// How many messages the reader has not read.
    pub unread_count: u32,
    /// The reader turned the conversation's notifications off.
    pub muted: bool,
    /// The host's mark on the conversation, in words.
    pub status: Option<&'a str>,
    /// What a participant is doing right now.
    pub activity: Option<&'a str>,
    /// When the last message arrived, as the row shows it.
    pub time: Option<&'a str>,
}

/// `conversationLabel`: names a conversation row from what it shows.
#[must_use]
pub fn conversation_label(parts: &ConversationLabelParts<'_>) -> String {
    let mut label = parts.title.to_owned();
    let mut add = |part: &str| {
        label.push_str(", ");
        label.push_str(part);
    };
    if let Some(presence) = parts.presence {
        add(presence);
    }
    if parts.unread_count > 0 {
        add(&unread_messages(parts.unread_count));
    }
    if parts.muted {
        add("muted");
    }
    for part in [parts.status, parts.activity, parts.time]
        .into_iter()
        .flatten()
    {
        add(part);
    }
    label
}

/// `conversationMenu`: names a conversation's context menu.
#[must_use]
pub fn conversation_menu(title: &str) -> String {
    format!("Actions for {title}")
}

/// `annotations`: names the list of annotation cards in a margin.
pub const ANNOTATIONS: &str = "Annotations";

/// `annotationMarker`: names an annotation's marker in a margin of icons, by its place and the
/// count.
pub fn annotation_marker(index: usize, total: usize) -> String {
    format!("Annotation {} of {}", grouped(index), grouped(total))
}

/// `diagramView`: names the switch between the canvas and the outline.
pub const DIAGRAM_VIEW: &str = "View";

/// `diagramCanvasView`: the canvas view's option.
pub const DIAGRAM_CANVAS_VIEW: &str = "Diagram";

/// `diagramOutlineView`: the outline view's option, and the outline's name.
pub const DIAGRAM_OUTLINE_VIEW: &str = "Outline";

/// `diagramNode`: what a diagram node is (its role description).
pub const DIAGRAM_NODE: &str = "node";

/// `diagramFit`: names the button that fits every node in view.
pub const DIAGRAM_FIT: &str = "Fit to view";

/// `diagramPalette`: names the palette of node types.
pub const DIAGRAM_PALETTE: &str = "Palette";

/// `diagramEmpty`: a diagram without nodes.
pub const DIAGRAM_EMPTY: &str = "No nodes";

/// `diagramSelected`: read after a selected node.
pub const DIAGRAM_SELECTED: &str = "Selected.";

/// `diagramLeadsTo`: labels the outline's outgoing links.
pub const DIAGRAM_LEADS_TO: &str = "Leads to";

/// `diagramComesFrom`: labels the outline's incoming links.
pub const DIAGRAM_COMES_FROM: &str = "Comes from";

/// `diagramPortLabel`: names a port by its node and its own label.
pub fn diagram_port_label(node: &str, port: &str) -> String {
    format!("{node}, {port}")
}

/// `diagramOutgoing`: the nodes a node leads to.
pub fn diagram_outgoing(labels: &str) -> String {
    format!("Leads to {labels}.")
}

/// `diagramIncoming`: the nodes a node comes from.
pub fn diagram_incoming(labels: &str) -> String {
    format!("Comes from {labels}.")
}

/// `diagramMoved`: one node moved by its label, or the count.
pub fn diagram_moved(count: usize, label: &str) -> String {
    if count == 1 {
        format!("{label} moved")
    } else {
        format!("{} nodes moved", grouped(count))
    }
}

/// `diagramConnecting`: a connection started from a port.
pub fn diagram_connecting(port: &str) -> String {
    format!(
        "Connecting from {port}. Choose a node or port and press Enter, or press Escape to cancel."
    )
}

/// `diagramConnected`: a connection made.
pub fn diagram_connected(source: &str, target: &str) -> String {
    format!("Connected {source} to {target}")
}

/// `diagramConnectCancelled`: a connection given up.
pub const DIAGRAM_CONNECT_CANCELLED: &str = "Connection cancelled";

/// `diagramRemoved`: how many nodes and edges a removal took out.
pub fn diagram_removed(count: usize) -> String {
    format!("{} removed", counted(count, "item", "items"))
}

/// `diagramRemoveConnection`: names the outline button that removes an edge.
pub fn diagram_remove_connection(source: &str, target: &str) -> String {
    format!("Remove connection from {source} to {target}")
}

/// `stateMachine`: names a state machine view.
pub const STATE_MACHINE: &str = "State machine";

/// `stateMachineCurrent`: read in the description of the current state.
pub const STATE_MACHINE_CURRENT: &str = "Current state.";

/// `stateMachineInitial`: read in the description of the initial state.
pub const STATE_MACHINE_INITIAL: &str = "Initial state.";

/// `stateMachineFinal`: read in the description of a final state.
pub const STATE_MACHINE_FINAL: &str = "Final state.";

/// `stateMachineAddTransition`: names a state's port that starts a new transition.
pub const STATE_MACHINE_ADD_TRANSITION: &str = "new transition";

/// `stateMachineEmpty`: names the note a sequence shows while it has no states.
pub const STATE_MACHINE_EMPTY: &str = "No states";

/// `itemCount`: how many items a count stands for.
pub fn item_count(count: impl std::fmt::Display) -> String {
    counted(count, "item", "items")
}

/// `format`: names a code field's Format button.
pub const FORMAT: &str = "Format";

/// `invalidJsonAt`: text that does not parse as JSON, at a line and column.
pub fn invalid_json_at(line: usize, column: usize) -> String {
    format!(
        "Enter valid JSON: check line {}, column {}.",
        grouped(line),
        grouped(column)
    )
}

/// `jsonTypeMismatch`: a JSON value of a type its schema does not allow.
pub fn json_type_mismatch(types: &[&str]) -> String {
    format!("Expected {}.", item_list_or(types))
}

/// `jsonValueMismatch`: a JSON value its schema does not list.
pub fn json_value_mismatch(values: &[&str]) -> String {
    match values {
        [one] => format!("Expected {one}."),
        _ => format!("Expected one of {}.", item_list_or(values)),
    }
}

/// `jsonMissingProperty`: an object without a property its schema requires.
pub fn json_missing_property(name: &str) -> String {
    format!("Missing property \"{name}\".")
}

/// `jsonUnknownProperty`: a property its object's schema refuses.
pub fn json_unknown_property(name: &str) -> String {
    format!("Property \"{name}\" is not allowed.")
}

/// `jsonTooFewItems`: an array shorter than its schema allows.
pub fn json_too_few_items(count: usize) -> String {
    format!("Use at least {}.", counted(count, "item", "items"))
}

/// `jsonTooManyItems`: an array longer than its schema allows.
pub fn json_too_many_items(count: usize) -> String {
    format!("Use {} or fewer.", counted(count, "item", "items"))
}

/// `jsonProblemAt`: the field's message for a schema problem, at a line and column.
pub fn json_problem_at(line: usize, column: usize, message: &str) -> String {
    format!(
        "Line {}, column {}: {message}",
        grouped(line),
        grouped(column)
    )
}

/// `pivotFields`: names the list of fields a pivot does not use.
pub const PIVOT_FIELDS: &str = "Fields";

/// `pivotRows`: names the fields that group a pivot's rows.
pub const PIVOT_ROWS: &str = "Rows";

/// `pivotColumns`: names the fields that group a pivot's columns.
pub const PIVOT_COLUMNS: &str = "Columns";

/// `pivotValues`: names the values a pivot aggregates.
pub const PIVOT_VALUES: &str = "Values";

/// `pivotTotal`: heads the totals of a pivot.
pub const PIVOT_TOTAL: &str = "Total";

/// `pivotEmptyKey`: stands for an empty group key in a pivot.
pub const PIVOT_EMPTY_KEY: &str = "(empty)";

/// `pivotNoFields`: shown in a zone of the pivot field chooser without fields.
pub const PIVOT_NO_FIELDS: &str = "No fields";

/// `pivotFieldChooser`: names the pivot field chooser.
pub const PIVOT_FIELD_CHOOSER: &str = "Pivot fields";

/// `pivotAggregate`: names a built-in aggregation (`sum`, `count`, `min`, `max`, `average`).
pub fn pivot_aggregate(name: &str) -> &'static str {
    match name {
        "sum" => "Sum",
        "count" => "Count",
        "min" => "Minimum",
        "max" => "Maximum",
        _ => "Average",
    }
}

/// `pivotValueLabel`: heads a value's columns by its aggregation and field: `Sum of Boxes`.
pub fn pivot_value_label(aggregate: &str, field: &str) -> String {
    format!("{aggregate} of {field}")
}

/// `pivotAggregationOf`: names a value's aggregation picker by its field.
pub fn pivot_aggregation_of(field: &str) -> String {
    format!("Aggregation of {field}")
}

/// `expressionResult`: names an expression field's result for assistive technology.
pub const EXPRESSION_RESULT: &str = "Result";

/// `expressionPending`: an expression field's result while the host evaluates.
pub const EXPRESSION_PENDING: &str = "Evaluating…";

/// `expressionStale`: an expression field's result for older source.
pub const EXPRESSION_STALE: &str = "Out of date";

/// `expressionUnavailable`: an expression field without a result.
pub const EXPRESSION_UNAVAILABLE: &str = "No result";

/// `userMenuFor`: the name of a collapsed dock panel's user menu button.
pub fn user_menu_for(name: &str) -> String {
    format!("Account menu for {name}")
}

/// `userActions`: the name of a dock panel's user menu.
pub const USER_ACTIONS: &str = "Account actions";

/// `appearance`: the label of a user menu's appearance row.
pub const APPEARANCE: &str = "Theme";

/// `appearanceModes`: the name of the appearance row's group of modes.
pub const APPEARANCE_MODES: &str = "Appearance mode";

/// `unsavedChanges`: the title of the unsaved changes question.
pub const UNSAVED_CHANGES: &str = "Unsaved changes";

/// `discard`: the unsaved changes question's action that drops the changes.
pub const DISCARD: &str = "Discard";

/// Opens what a row keeps under it; its name follows.
pub const SHOW_DETAILS: &str = "Show";

/// Closes what a row keeps under it; its name follows.
pub const HIDE_DETAILS: &str = "Hide";

/// The title of the question a dialog asks before what was typed in it is lost.
pub const DISCARD_DRAFT: &str = "Discard what you typed?";

/// The message of the question a dialog asks before what was typed in it is lost.
pub const DISCARD_DRAFT_MESSAGE: &str = "Your text has not been saved or sent.";

/// The action of that question that goes back to the dialog.
pub const KEEP_EDITING: &str = "Keep editing";

/// `stay`: the unsaved changes question's action that keeps editing.
pub const STAY: &str = "Stay";

/// `discardBeforeLeaving`: the unsaved changes question asked before closing with changes.
pub const DISCARD_BEFORE_LEAVING: &str = "Your changes are not saved. Leave and discard them?";

/// `settings`: a settings view's name and a settings dialog's title.
pub const SETTINGS: &str = "Settings";

/// `searchSettings`: the label of a settings view's search box.
pub const SEARCH_SETTINGS: &str = "Search settings";

/// `noSettingsMatch`: what a settings search that finds nothing says.
pub fn no_settings_match(query: &str) -> String {
    format!("No settings match “{query}”.")
}

/// `settingsPathSeparator`: what joins the section labels of a search result's heading.
pub const SETTINGS_PATH_SEPARATOR: &str = "›";

/// `addImage`: names a comment composer's add-image button.
pub const ADD_IMAGE: &str = "Add image";

/// `imageOptions`: names the menu of an image in a comment draft.
pub const IMAGE_OPTIONS: &str = "Image options";

/// `imageSizeTitle`: the title of an image menu's sizes.
pub const IMAGE_SIZE_TITLE: &str = "Size";

/// `imageSize`: the label of an image size.
#[cfg(feature = "conversation")]
pub fn image_size(size: crate::CommentImageSize) -> &'static str {
    match size {
        crate::CommentImageSize::Small => "Small",
        crate::CommentImageSize::Medium => "Medium",
        crate::CommentImageSize::Full => "Full width",
    }
}

/// `editImageDescription`: the image menu's item that edits the alt text.
pub const EDIT_IMAGE_DESCRIPTION: &str = "Edit description";

/// `imageDescription`: the title and label of the image description editor.
pub const IMAGE_DESCRIPTION: &str = "Image description";

/// `removeImage`: the image menu's item that takes the image out of the draft.
pub const REMOVE_IMAGE: &str = "Remove image";

/// `imageUploading`: names an image upload's progress.
pub const IMAGE_UPLOADING: &str = "Uploading image";

/// `imageUploadFailed`: an image upload that failed.
pub const IMAGE_UPLOAD_FAILED: &str = "The image could not be uploaded.";

/// `imageMissing`: an image whose source the host keeps nothing for, without alt text.
pub const IMAGE_MISSING: &str = "Image unavailable";

/// `imagesRefused`: files dropped on a comment composer that are not images it takes.
pub fn images_refused(count: usize) -> String {
    if count == 1 {
        "1 file is not an image this comment can take.".to_owned()
    } else {
        format!(
            "{} files are not images this comment can take.",
            grouped(count)
        )
    }
}

/// `viewImage`: names the button that opens a comment's image in the viewer.
pub fn view_image(description: &str) -> String {
    if description.is_empty() {
        "View image".to_owned()
    } else {
        format!("View image: {description}")
    }
}

/// `gitGraphRepository`: names the menu that picks one of the open repositories.
pub const GIT_GRAPH_REPOSITORY: &str = "Repository";

/// `gitGraphBranch`: names the menu that picks the branch whose history shows.
pub const GIT_GRAPH_BRANCH: &str = "Branch";

/// `gitGraphAllBranches`: the branch menu's choice that shows every branch.
pub const GIT_GRAPH_ALL_BRANCHES: &str = "All branches";

/// `gitGraphLocalBranches`: heads the branch menu's local branches.
pub const GIT_GRAPH_LOCAL_BRANCHES: &str = "Local";

/// `gitGraphRemoteBranches`: heads the branch menu's remote branches.
pub const GIT_GRAPH_REMOTE_BRANCHES: &str = "Remote";

/// `gitGraphRefresh`: reads the history again.
pub const GIT_GRAPH_REFRESH: &str = "Refresh";

/// `gitGraphEmpty`: shown while a repository has no commits to show.
pub const GIT_GRAPH_EMPTY: &str = "No commits";

/// `gitGraphLoadFailed`: shown when the history could not be read.
pub const GIT_GRAPH_LOAD_FAILED: &str = "The history could not be read.";

/// `gitGraphContributors`: heads the people in a commit's card.
pub const GIT_GRAPH_CONTRIBUTORS: &str = "Contributors";

/// `gitGraphCopyHash`: names the button that copies a commit's full hash.
pub const GIT_GRAPH_COPY_HASH: &str = "Copy commit hash";

/// `gitGraphMerge`: names a merge commit for a reader who cannot see the graph.
pub const GIT_GRAPH_MERGE: &str = "Merge";

/// `gitGraphRef`: names a ref by its kind's words (`Current branch`, `Branch`, `Remote branch`,
/// `Tag`) and its name.
pub fn git_graph_ref(kind: &str, name: &str) -> String {
    format!("{kind} {name}")
}

/// Says after a co-author's or committer's name in a commit's card what they did.
pub fn git_graph_role_note(co_author: bool) -> &'static str {
    if co_author {
        "(Co-author)"
    } else {
        "(Committer)"
    }
}

/// The long date after the relative one in a commit's card.
pub fn git_graph_date(date: &str) -> String {
    format!("({date})")
}

/// How many files a commit changed.
pub fn git_graph_files_changed(count: u32) -> String {
    counted(count, "file changed", "files changed")
}

/// How many lines a commit added.
pub fn git_graph_insertions(count: u32) -> String {
    counted(count, "insertion(+)", "insertions(+)")
}

/// How many lines a commit removed.
pub fn git_graph_deletions(count: u32) -> String {
    counted(count, "deletion(-)", "deletions(-)")
}

/// `resizeSegment`: names the separator above a dock panel segment.
pub fn resize_segment(segment: &str) -> String {
    format!("Resize {segment}")
}

/// Marks a message that was said in a voice session.
#[cfg(feature = "conversation")]
pub const CHAT_SPOKEN: &str = "Spoken";
/// What a voice session that failed says when the host gives no reason.
#[cfg(feature = "conversation")]
pub const VOICE_FAILED: &str = "Voice stopped working.";
/// Starts a voice session.
#[cfg(feature = "conversation")]
pub const VOICE_START: &str = "Start voice";
/// Why the start button rests during a session.
#[cfg(feature = "conversation")]
pub const VOICE_IS_ON: &str = "Voice is on";
/// Ends the voice session.
#[cfg(feature = "conversation")]
pub const VOICE_END: &str = "End voice";
/// The menu of providers, voices, devices and sharing.
#[cfg(feature = "conversation")]
pub const VOICE_OPTIONS: &str = "Voice options";
/// Starts a new session after one that ended by itself.
#[cfg(feature = "conversation")]
pub const VOICE_TRY_AGAIN: &str = "Start voice again";
/// Tries a lost connection again without waiting.
#[cfg(feature = "conversation")]
pub const VOICE_RECONNECT: &str = "Reconnect now";
/// Puts the voice error away.
#[cfg(feature = "conversation")]
pub const VOICE_DISMISS: &str = "Dismiss voice error";
/// Mutes the microphone.
#[cfg(feature = "conversation")]
pub const VOICE_MUTE_MICROPHONE: &str = "Mute microphone";
/// Opens the muted microphone.
#[cfg(feature = "conversation")]
pub const VOICE_UNMUTE_MICROPHONE: &str = "Unmute microphone";
/// Mutes what the assistant says.
#[cfg(feature = "conversation")]
pub const VOICE_MUTE_SPEAKER: &str = "Mute speaker";
/// Lets the assistant be heard again.
#[cfg(feature = "conversation")]
pub const VOICE_UNMUTE_SPEAKER: &str = "Unmute speaker";
/// Cuts the assistant's speech short, and nothing else.
#[cfg(feature = "conversation")]
pub const VOICE_INTERRUPT: &str = "Interrupt speech";
/// What the interrupt button does not do.
#[cfg(feature = "conversation")]
pub const VOICE_INTERRUPT_NOTE: &str = "Interrupt speech. Work in progress goes on.";
/// Why the interrupt button rests.
#[cfg(feature = "conversation")]
pub const VOICE_NOT_SPEAKING: &str = "The assistant is not speaking";
/// Why a control rests while the session is not connected.
#[cfg(feature = "conversation")]
pub const VOICE_NOT_CONNECTED: &str = "Voice is not connected";
/// The meter of the reader's voice.
#[cfg(feature = "conversation")]
pub const VOICE_INPUT_METER: &str = "Your voice";
/// The meter of the assistant's voice.
#[cfg(feature = "conversation")]
pub const VOICE_OUTPUT_METER: &str = "Assistant's voice";
/// What a turn of the reader's says while it is spoken.
#[cfg(feature = "conversation")]
pub const VOICE_HEARING: &str = "Hearing you\u{2026}";
/// What a turn of the assistant's says while it is spoken.
#[cfg(feature = "conversation")]
pub const VOICE_SPEAKING: &str = "Speaking\u{2026}";
/// The camera is shared.
#[cfg(feature = "conversation")]
pub const VOICE_CAMERA_SHARED: &str = "Camera shared";
/// The screen is shared.
#[cfg(feature = "conversation")]
pub const VOICE_SCREEN_SHARED: &str = "Screen shared";
/// What the voice menu's choices and entries are called.
#[cfg(feature = "conversation")]
pub const VOICE_PROVIDER: &str = "Provider";
/// The provider's models.
#[cfg(feature = "conversation")]
pub const VOICE_MODEL: &str = "Voice model";
/// The voices.
#[cfg(feature = "conversation")]
pub const VOICE_VOICE: &str = "Voice";
/// The microphones.
#[cfg(feature = "conversation")]
pub const VOICE_MICROPHONE: &str = "Microphone";
/// The speakers.
#[cfg(feature = "conversation")]
pub const VOICE_SPEAKER: &str = "Speaker";
/// Shares the camera.
#[cfg(feature = "conversation")]
pub const VOICE_CAMERA: &str = "Share camera";
/// Shares the screen.
#[cfg(feature = "conversation")]
pub const VOICE_SCREEN: &str = "Share screen";
/// Opens the host's voice settings.
#[cfg(feature = "conversation")]
pub const VOICE_SETTINGS: &str = "Voice settings";
/// Heads what the session used.
#[cfg(feature = "conversation")]
pub const VOICE_USAGE: &str = "This session";
/// What another provider, model or voice does to a session.
#[cfg(feature = "conversation")]
pub const VOICE_RESTARTS: &str = "Changing this ends the session and starts a new one.";

/// How much more work goes on than the line names.
#[cfg(feature = "conversation")]
pub fn voice_more_tasks(count: usize) -> String {
    format!("and {} more", grouped(count))
}

/// An estimated cost: always said to be one.
#[cfg(feature = "conversation")]
pub fn voice_cost(amount: &str, currency: &str) -> String {
    format!("Estimate {amount} {currency}")
}

/// Tokens of one kind, in and out, as far as they are known.
#[cfg(feature = "conversation")]
pub fn voice_tokens(kind: &str, input: Option<u64>, output: Option<u64>) -> Option<String> {
    let sides = [(input, "in"), (output, "out")];
    let known: Vec<String> = sides
        .into_iter()
        .filter_map(|(count, side)| Some(format!("{} {side}", grouped(count?))))
        .collect();
    (!known.is_empty()).then(|| format!("{kind} tokens: {}", known.join(", ")))
}

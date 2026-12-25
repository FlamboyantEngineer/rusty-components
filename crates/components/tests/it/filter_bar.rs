//! Behaviour of the filter bar and the filter model's matching, driven by role and label as a user
//! would.

use egui::Role;
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};

use rusty_components::{
    DateRange, Decimal, FilterBar, FilterCondition, FilterField, FilterFieldType, FilterMatcher,
    FilterOperator, FilterOption, FilterRecordValue, FilterValue, NumberBounds, SearchField,
    matches_filter_condition,
};

use super::support::{Drive as _, calendar_button, names_of};

fn fields() -> Vec<FilterField> {
    vec![
        FilterField::new("name", "Name", FilterFieldType::Text),
        FilterField::new("status", "Status", FilterFieldType::Choice).options([
            FilterOption::new("open", "Open"),
            FilterOption::new("doing", "In progress"),
            FilterOption::new("done", "Done"),
        ]),
        FilterField::new("count", "Count", FilterFieldType::Number),
        FilterField::new("due", "Due", FilterFieldType::Date),
        FilterField::new("flag", "Flagged", FilterFieldType::Boolean),
    ]
}

fn condition(field: &str, operator: FilterOperator, value: FilterValue) -> FilterCondition {
    FilterCondition {
        field: field.to_owned(),
        operator,
        value,
    }
}

fn text(value: &str) -> FilterRecordValue {
    FilterRecordValue::from(value)
}

// RC-FILTER-BAR-3.1: text matches without case or accents, as written.
#[test]
fn text_matches_without_case_or_accents() {
    let field = &fields()[0];
    let contains = condition(
        "name",
        FilterOperator::Contains,
        FilterValue::Text("CAFE".to_owned()),
    );
    assert!(matches_filter_condition(&text("Le café"), &contains, field));
    assert!(matches_filter_condition(
        &text("cafe\u{301} noir"),
        &contains,
        field
    ));
    assert!(!matches_filter_condition(&text("tea"), &contains, field));
    let not = condition(
        "name",
        FilterOperator::NotContains,
        FilterValue::Text("cafe".to_owned()),
    );
    assert!(!matches_filter_condition(&text("Café"), &not, field));
    assert!(matches_filter_condition(
        &FilterRecordValue::Null,
        &not,
        field
    ));
    let starts = condition(
        "name",
        FilterOperator::StartsWith,
        FilterValue::Text("le c".to_owned()),
    );
    assert!(matches_filter_condition(&text("Le café"), &starts, field));
}

// RC-FILTER-BAR-3.1: numbers compare as numbers, plainly written text counts, ranges include
// their ends.
#[test]
fn numbers_compare_and_ranges_include_their_ends() {
    let field = &fields()[2];
    let at_least = condition(
        "count",
        FilterOperator::AtLeast,
        FilterValue::Number(Decimal::from(3)),
    );
    assert!(matches_filter_condition(
        &FilterRecordValue::Number(3.0),
        &at_least,
        field
    ));
    assert!(matches_filter_condition(&text("2.5e2"), &at_least, field));
    assert!(!matches_filter_condition(&text("1,000"), &at_least, field));
    let between = condition(
        "count",
        FilterOperator::Between,
        FilterValue::NumberRange(NumberBounds {
            min: Some(Decimal::from(2)),
            max: Some(Decimal::from(5)),
        }),
    );
    assert!(matches_filter_condition(
        &FilterRecordValue::Number(5.0),
        &between,
        field
    ));
    assert!(!matches_filter_condition(
        &FilterRecordValue::Number(5.5),
        &between,
        field
    ));
}

// RC-FILTER-BAR-3.1, RC-FILTER-BAR-3.2: an instant falls on its day in the matcher's time zone,
// other text on its written day.
#[test]
fn dates_fall_on_their_day_in_the_time_zone() {
    let fields = fields();
    let on = condition(
        "due",
        FilterOperator::Equals,
        FilterValue::Date("2024-03-03".to_owned()),
    );
    let tokyo = FilterMatcher::new(std::slice::from_ref(&on), &fields).time_zone("Asia/Tokyo");
    assert!(tokyo.matches(|_| text("2024-03-02T23:30:00Z")));
    let utc = FilterMatcher::new(std::slice::from_ref(&on), &fields).time_zone("UTC");
    assert!(!utc.matches(|_| text("2024-03-02T23:30:00Z")));
    assert!(utc.matches(|_| text("2024-03-03 morning")));
    assert!(utc.matches(|_| text(" 2024-03-03")));
    assert!(tokyo.matches(|_| text("\t2024-03-02T23:30:00Z ")));
    let range = condition(
        "due",
        FilterOperator::Between,
        FilterValue::DateRange(DateRange::new("2024-03-01", "2024-03-03")),
    );
    assert!(matches_filter_condition(
        &text("2024-03-01"),
        &range,
        &fields[3]
    ));
    assert!(!matches_filter_condition(
        &text("next week"),
        &range,
        &fields[3]
    ));
}

// RC-FILTER-BAR-3.1, RC-FILTER-BAR-3.2: lists pass when one entry passes, a negated operator fails
// when one matches, incomplete conditions pass everything and unknown fields are left out.
#[test]
fn lists_empty_values_and_incomplete_conditions() {
    let fields = fields();
    let any = condition(
        "status",
        FilterOperator::AnyOf,
        FilterValue::List(vec!["open".to_owned()]),
    );
    let tags = FilterRecordValue::List(vec![text("done"), text("open")]);
    assert!(matches_filter_condition(&tags, &any, &fields[1]));
    let none = condition(
        "status",
        FilterOperator::NoneOf,
        FilterValue::List(vec!["open".to_owned()]),
    );
    assert!(!matches_filter_condition(&tags, &none, &fields[1]));
    let empty = condition("status", FilterOperator::Empty, FilterValue::Null);
    assert!(matches_filter_condition(
        &FilterRecordValue::List(Vec::new()),
        &empty,
        &fields[1]
    ));
    assert!(matches_filter_condition(&text(""), &empty, &fields[1]));
    let incomplete = condition(
        "status",
        FilterOperator::AnyOf,
        FilterValue::List(Vec::new()),
    );
    let unknown = condition(
        "gone",
        FilterOperator::Contains,
        FilterValue::Text("x".to_owned()),
    );
    let matcher = FilterMatcher::new(&[incomplete, unknown, any], &fields);
    assert!(matcher.matches(|id| if id == "status" {
        text("open")
    } else {
        text("")
    }));
    assert!(!matcher.matches(|id| if id == "status" {
        text("done")
    } else {
        text("")
    }));
}

struct Host {
    fields: Vec<FilterField>,
    conditions: Vec<FilterCondition>,
    changes: u32,
}

fn bar(conditions: Vec<FilterCondition>) -> Harness<'static, Host> {
    Harness::new_ui_state(
        |ui, host: &mut Host| {
            let response = FilterBar::new("filters", &host.fields, &mut host.conditions).show(ui);
            host.changes += u32::from(response.changed);
        },
        Host {
            fields: fields(),
            conditions,
            changes: 0,
        },
    )
}

// RC-FILTER-BAR-2.1, RC-FILTER-BAR-4.1: each condition is a chip button named by its text, with a
// remove button; an incomplete condition reads only its field and operator.
#[test]
fn chips_read_their_conditions() {
    let mut harness = bar(vec![
        condition(
            "status",
            FilterOperator::AnyOf,
            FilterValue::List(vec!["open".to_owned(), "doing".to_owned()]),
        ),
        condition("count", FilterOperator::AtLeast, FilterValue::Null),
        condition("flag", FilterOperator::Equals, FilterValue::Boolean(false)),
    ]);
    harness.run();
    assert!(harness.shows(Role::Group, "Filters"));
    assert!(harness.shows(Role::Button, "Status is any of Open or In progress"));
    assert!(harness.shows(Role::Button, "Count is at least"));
    assert!(harness.shows(Role::Button, "Flagged is False"));
    assert!(harness.shows(Role::Button, "Remove filter Flagged is False"));
}

// RC-FILTER-BAR-2.3, RC-FILTER-BAR-2.2: the add menu lists the fields; choosing one appends a
// condition and opens its editor, whose value edits update the chip.
#[test]
fn adding_a_field_opens_its_editor() {
    let mut harness = bar(Vec::new());
    harness.run();
    assert!(!harness.shows(Role::Button, "Clear all"));
    harness.click(Role::Button, "Add filter").run();
    harness.click_label("Name").run();
    harness.run();
    assert_eq!(harness.state().conditions.len(), 1);
    assert_eq!(
        harness.state().conditions[0].operator,
        FilterOperator::Contains
    );
    assert!(harness.shows(Role::Dialog, "Name"));
    harness.focus(Role::TextInput, "Value").run();
    harness.type_in(Role::TextInput, "Value", "plan").run();
    harness.run();
    assert_eq!(
        harness.state().conditions[0].value,
        FilterValue::Text("plan".to_owned())
    );
    assert!(harness.shows(Role::Button, "Name contains plan"));
}

// RC-FILTER-BAR-2.4: removing a chip or clearing all moves focus to the add button.
#[test]
fn removing_and_clearing_focus_the_add_button() {
    let mut harness = bar(vec![
        condition(
            "name",
            FilterOperator::Contains,
            FilterValue::Text("a".to_owned()),
        ),
        condition(
            "name",
            FilterOperator::Contains,
            FilterValue::Text("b".to_owned()),
        ),
    ]);
    harness.run();
    harness
        .click(Role::Button, "Remove filter Name contains a")
        .run();
    harness.run();
    assert_eq!(harness.state().conditions.len(), 1);
    assert_eq!(
        harness.state().conditions[0].value,
        FilterValue::Text("b".to_owned())
    );
    assert!(harness.has_focus(Role::Button, "Add filter"));
    harness.click(Role::Button, "Clear all").run();
    assert_eq!(harness.state().conditions.len(), 0);
    assert_eq!(harness.state().changes, 2);
}

// RC-FILTER-BAR-2.1: a condition on a field the host no longer lists draws an unavailable chip
// with its remove button.
#[test]
fn a_condition_on_an_unknown_field_draws_an_unavailable_chip() {
    let mut harness = bar(vec![condition(
        "owner",
        FilterOperator::AnyOf,
        FilterValue::List(vec!["ada".to_owned()]),
    )]);
    harness.run();
    assert!(harness.shows_label("owner is no longer available"));
    harness
        .click(Role::Button, "Remove filter owner is no longer available")
        .run();
    assert_eq!(harness.state().conditions.len(), 0);
}

// RC-FILTER-BAR-2.2: with the clock, an empty date opens its calendar on today's month.
#[test]
fn the_date_editors_calendar_opens_on_today() {
    // Noon, June 15, 2026.
    const NOW: f64 = 1_781_524_800.0;
    let fields = fields();
    for operator in [FilterOperator::Equals, FilterOperator::Between] {
        let conditions = vec![condition("due", operator, FilterValue::Null)];
        let mut harness = Harness::builder()
            .with_size(egui::vec2(600.0, 700.0))
            .build_ui_state(
                |ui, conditions: &mut Vec<FilterCondition>| {
                    FilterBar::new("bar", &fields, conditions).now(NOW).show(ui);
                },
                conditions,
            );
        harness.run();
        harness
            .query_all_by_role(Role::Button)
            .find(|node| {
                let label = node.accesskit_node().label();
                label.is_some_and(|label| label.starts_with("Due"))
            })
            .unwrap()
            .click();
        harness.run();
        calendar_button(&harness).click();
        harness.run();
        assert!(harness.query_all_by_label("June 2026").next().is_some());
    }
}

// RC-FILTER-BAR-2.5: the search starts at the top of the bar, and the buttons centre on it.
#[test]
fn the_search_and_the_buttons_share_a_middle() {
    let mut query = String::new();
    let mut conditions = vec![condition(
        "count",
        FilterOperator::Equals,
        FilterValue::Null,
    )];
    let mut top = 0.0;
    let mut harness = Harness::new_ui(|ui| {
        top = ui.cursor().top();
        let _ = FilterBar::new("filters", &fields(), &mut conditions)
            .show_with_search(ui, |ui| SearchField::new("Search", &mut query).show(ui));
    });
    harness.run();
    // The text sits up to 3 px below the middle of the field around it.
    let search = harness.get_by_role(Role::SearchInput).rect();
    for button in ["Count is", "Add filter", "Clear all"] {
        let button = harness.rect_of(Role::Button, button);
        let apart = search.center().y - button.center().y;
        assert!((0.0..=3.0).contains(&apart), "{search:?} {button:?}");
    }
    drop(harness);
    assert!(search.top() - top <= 8.0, "{search:?} from {top}");
}

// RC-FILTER-BAR-1.3: the bar edits the caller's list in place and reports `changed`; a condition
// on a field the bar does not list is kept, in its place, while others change.
#[test]
fn edits_in_place_and_keeps_unknown_fields() {
    let mut harness = bar(vec![
        condition(
            "owner",
            FilterOperator::AnyOf,
            FilterValue::List(vec!["ada".to_owned()]),
        ),
        condition(
            "name",
            FilterOperator::Contains,
            FilterValue::Text("a".to_owned()),
        ),
        condition(
            "name",
            FilterOperator::Contains,
            FilterValue::Text("b".to_owned()),
        ),
    ]);
    harness.run();
    assert_eq!(harness.state().changes, 0, "drawing changes nothing");
    harness
        .click(Role::Button, "Remove filter Name contains a")
        .run();
    harness.run();
    let kept: Vec<(&str, &FilterValue)> = harness
        .state()
        .conditions
        .iter()
        .map(|condition| (condition.field.as_str(), &condition.value))
        .collect();
    assert_eq!(
        kept,
        [
            ("owner", &FilterValue::List(vec!["ada".to_owned()])),
            ("name", &FilterValue::Text("b".to_owned())),
        ]
    );
    assert_eq!(harness.state().changes, 1);
}

// RC-OVERLAY-3.6: a condition's editor left open with its page comes back closed.
#[test]
fn an_editor_left_with_its_page_comes_back_closed() {
    let fields = fields();
    let mut harness = Harness::builder()
        .with_size(egui::vec2(700.0, 500.0))
        .build_ui_state(
            move |ui, (drawn, conditions): &mut (bool, Vec<FilterCondition>)| {
                if *drawn {
                    let _ = FilterBar::new("filters", &fields, conditions).show(ui);
                }
            },
            (
                true,
                vec![condition(
                    "name",
                    FilterOperator::Contains,
                    FilterValue::Text("tea".to_owned()),
                )],
            ),
        );
    harness.run();
    let shown =
        |harness: &Harness<'_, (bool, Vec<FilterCondition>)>| harness.shows(Role::Dialog, "Name");
    harness
        .get_by(|node| {
            node.role() == Role::Button
                && node
                    .label()
                    .is_some_and(|label| label.starts_with("Name") && label.contains("tea"))
        })
        .click();
    harness.run_steps(20);
    assert!(shown(&harness));
    harness.state_mut().0 = false;
    harness.run_steps(20);
    harness.state_mut().0 = true;
    harness.run_steps(20);
    assert!(!shown(&harness));
}

// RC-FILTER-BAR-2.4: a filter removed by assistive technology while its editor is open takes the
// editor with it: the next filter on the same field does not open.
#[test]
fn removing_a_filter_closes_its_editor() {
    let named = |text: &str| {
        condition(
            "name",
            FilterOperator::Contains,
            FilterValue::Text(text.to_owned()),
        )
    };
    let mut harness = bar(vec![named("one"), named("two")]);
    harness.run();
    harness.click(Role::Button, "Name contains one").run();
    harness.run();
    assert!(harness.query_by_role(Role::Dialog).is_some());
    super::assistive::ask(
        &mut harness,
        Role::Button,
        "Remove filter Name contains one",
        egui::accesskit::Action::Click,
        None,
    );
    harness.run();
    assert_eq!(harness.state().conditions, [named("two")]);
    assert!(harness.query_by_role(Role::Dialog).is_none());
    assert!(harness.has_focus(Role::Button, "Add filter"));
}

// RC-FILTER-BAR-2.1: the remove button is a whole small button inside its chip, on its middle.
#[test]
fn the_remove_button_lies_inside_its_chip() {
    let mut harness = bar(vec![condition(
        "flag",
        FilterOperator::Equals,
        FilterValue::Boolean(false),
    )]);
    harness.run();
    let remove = harness.rect_of(Role::Button, "Remove filter Flagged is False");
    let chip = crate::drawing::painted_rects(&harness.output().shapes)
        .into_iter()
        .map(|shape| shape.rect)
        .find(|rect| rect.contains(remove.center()))
        .expect("the chip's pill");
    assert_eq!(remove.size(), egui::vec2(24.0, 24.0));
    assert!(
        chip.shrink(1.0).contains_rect(remove),
        "{remove:?} in {chip:?}"
    );
    assert!((remove.center().y - chip.center().y).abs() < 0.01);
}

// RC-FILTER-BAR-2.3: Add filter is in the accent ink with the menu's chevron, Clear all muted.
#[test]
fn the_bars_buttons_are_told_apart_by_color() {
    let mut harness = bar(vec![condition(
        "flag",
        FilterOperator::Equals,
        FilterValue::Boolean(false),
    )]);
    harness.run();
    let theme = rusty_theme::Theme::of_ctx(&harness.ctx);
    let add = crate::drawing::painted_text(&harness, "Add filter");
    assert_eq!(add.color, theme.accent_ink());
    let clear = crate::drawing::painted_text(&harness, "Clear all");
    assert_eq!(clear.color, theme.muted());
    let marks = crate::drawing::points_in(&harness.output().shapes, theme.accent_ink());
    assert!(marks.iter().any(|at| at.x < add.rect.left()), "a plus");
    assert!(marks.iter().any(|at| at.x > add.rect.right()), "a chevron");
}

// RC-FILTER-BAR-2.2: a people field finds every typed word of a name, in any order and without
// accents.
#[test]
fn a_people_field_finds_every_word_of_a_name() {
    let mut harness = bar(vec![condition(
        "owner",
        FilterOperator::AnyOf,
        FilterValue::List(Vec::new()),
    )]);
    harness.state_mut().fields = vec![
        FilterField::new("owner", "Owner", FilterFieldType::Person).options([
            FilterOption::new("ana", "Ana López"),
            FilterOption::new("ben", "Ben Okafor"),
        ]),
    ];
    harness.run();
    harness.click(Role::Button, "Owner is any of").run();
    harness.focus(Role::EditableComboBox, "Value").run();
    harness
        .type_in(Role::EditableComboBox, "Value", "lopez ana")
        .run();
    harness.run();
    assert_eq!(names_of(&harness, Role::ListBoxOption), ["Ana López"]);
}

/// Which of `values` pass `operator` against `value` on the field named `field`.
fn passing(
    field: &str,
    operator: FilterOperator,
    value: &FilterValue,
    values: &[FilterRecordValue],
) -> Vec<usize> {
    let fields = fields();
    let condition = condition(field, operator, value.clone());
    let field = fields.iter().find(|known| known.id == field);
    let passes = |value: &FilterRecordValue| {
        field.is_some_and(|field| matches_filter_condition(value, &condition, field))
    };
    let all = values.iter().enumerate();
    all.filter(|(_, value)| passes(value))
        .map(|(at, _)| at)
        .collect()
}

// RC-FILTER-BAR-3.1: each number operator and each date operator passes its own side of the value.
#[test]
fn every_comparison_passes_its_own_side() {
    use FilterOperator as Operator;
    let three = FilterValue::Number(Decimal::from(3));
    let numbers = [2.0, 3.0, 4.0].map(FilterRecordValue::Number);
    let table: [(Operator, &[usize]); 6] = [
        (Operator::Equals, &[1]),
        (Operator::NotEquals, &[0, 2]),
        (Operator::LessThan, &[0]),
        (Operator::AtMost, &[0, 1]),
        (Operator::GreaterThan, &[2]),
        (Operator::AtLeast, &[1, 2]),
    ];
    for (operator, expected) in table {
        let passed = passing("count", operator, &three, &numbers);
        assert_eq!(passed, expected, "{operator:?}");
    }
    let third = FilterValue::Date("2024-03-03".to_owned());
    let days = ["2024-03-02", "2024-03-03", "2024-03-04"].map(text);
    let table = [
        (Operator::Before, 0),
        (Operator::Equals, 1),
        (Operator::After, 2),
    ];
    for (operator, expected) in table {
        assert_eq!(
            passing("due", operator, &third, &days),
            [expected],
            "{operator:?}"
        );
    }
}

// RC-FILTER-BAR-3.1: a text equals the whole value and starts with its beginning.
#[test]
fn text_equals_the_whole_and_starts_with_the_beginning() {
    let tea = FilterValue::Text("tea".to_owned());
    let texts = ["Tea", "Teapot", "Green tea"].map(text);
    let table: [(FilterOperator, &[usize]); 4] = [
        (FilterOperator::Equals, &[0]),
        (FilterOperator::NotEquals, &[1, 2]),
        (FilterOperator::StartsWith, &[0, 1]),
        (FilterOperator::Contains, &[0, 1, 2]),
    ];
    for (operator, expected) in table {
        assert_eq!(
            passing("name", operator, &tea, &texts),
            expected,
            "{operator:?}"
        );
    }
}

// RC-FILTER-BAR-2.2: the editor of a filter shows the value it is given: both ends of a number
// range, a date and a yes or no.
#[test]
fn editors_show_the_value_they_are_given() {
    let mut harness = bar(vec![
        condition(
            "count",
            FilterOperator::Between,
            FilterValue::NumberRange(NumberBounds {
                min: Some(Decimal::from(2)),
                max: Some(Decimal::from(5)),
            }),
        ),
        condition(
            "due",
            FilterOperator::Before,
            FilterValue::Date("2024-03-09".to_owned()),
        ),
        condition("flag", FilterOperator::Equals, FilterValue::Boolean(false)),
    ]);
    harness.run();
    let mut open = |at: usize| {
        let chips = harness.get_all_by_role(Role::Button);
        let chips: Vec<_> = chips
            .filter(|chip| {
                let name = chip.accesskit_node().label().unwrap_or_default();
                ["Count", "Due", "Flagged"]
                    .iter()
                    .any(|field| name.starts_with(field))
            })
            .collect();
        chips[at].click();
        harness.run();
        harness.run();
        let values: Vec<String> = harness
            .query_all_by(|node| {
                [Role::SpinButton, Role::NumberInput, Role::TextInput].contains(&node.role())
            })
            .filter_map(|node| node.value())
            .collect();
        let chosen: Vec<String> = harness
            .query_all_by_role(Role::RadioButton)
            .filter(|node| node.accesskit_node().toggled() == Some(egui::accesskit::Toggled::True))
            .filter_map(|node| node.accesskit_node().label())
            .collect();
        harness.press(egui::Key::Escape).run();
        harness.run();
        (values, chosen)
    };
    assert_eq!(open(0).0, ["2", "5"]);
    assert_eq!(open(1).0, ["3", "9", "2024"]);
    assert_eq!(open(2).1, ["False"]);
}

// RC-FILTER-BAR-2.6: the chips of a read-only bar are reached and read, and nothing changes them.
#[test]
fn a_read_only_bar_is_read_and_not_changed() {
    let conditions = vec![
        condition(
            "name",
            FilterOperator::Contains,
            FilterValue::Text("plan".to_owned()),
        ),
        condition("gone", FilterOperator::Equals, FilterValue::Null),
    ];
    let fields = fields();
    let mut harness = Harness::new_ui_state(
        move |ui, (read_only, conditions): &mut (bool, Vec<FilterCondition>)| {
            let _ = FilterBar::new("filters", &fields, conditions)
                .read_only(*read_only)
                .show(ui);
        },
        (false, conditions.clone()),
    );
    harness.run();
    harness.click(Role::Button, "Name contains plan").run();
    assert!(harness.shows(Role::Dialog, "Name"));
    harness.state_mut().0 = true;
    harness.run();
    assert!(!harness.shows(Role::Dialog, "Name"));
    assert!(harness.shows_label("gone is no longer available"));
    assert_eq!(
        names_of(&harness, Role::Button),
        ["Name contains plan", "Add filter", "Clear all"]
    );
    for name in ["Name contains plan", "Add filter", "Clear all"] {
        assert!(harness.is_disabled(Role::Button, name), "{name}");
        harness.click(Role::Button, name).run();
    }
    harness.press(egui::Key::Tab).run();
    assert!(harness.has_focus(Role::Button, "Name contains plan"));
    harness.press(egui::Key::Enter).run();
    assert!(!harness.shows(Role::Dialog, "Name"));
    assert_eq!(harness.state().1, conditions);
    harness.state_mut().0 = false;
    harness.run();
    assert!(!harness.shows(Role::Dialog, "Name"));
    assert!(harness.shows(Role::Button, "Remove filter Name contains plan"));
}

// RC-FILTER-BAR-2.1: the pill of an incomplete condition is edged in even dashes that follow its
// round ends, 3 px long and 3 px apart.
#[test]
fn an_incomplete_chip_is_edged_in_even_dashes() {
    let mut harness = bar(vec![condition(
        "count",
        FilterOperator::AtLeast,
        FilterValue::Null,
    )]);
    harness.run();
    let theme = rusty_theme::Theme::of_ctx(&harness.ctx);
    let dashes = crate::widgets::lines_in(&harness, theme.border());
    let points: Vec<egui::Pos2> = dashes.iter().flatten().copied().collect();
    let pill = egui::Rect::from_points(&points);
    let around = 2.0 * (pill.width() - pill.height()) + std::f32::consts::PI * pill.height();
    let expected = (around / 6.0).round();
    assert!(
        (dashes.len() as f32 - expected).abs() <= 1.0,
        "{} dashes on {around} px",
        dashes.len()
    );
    let lengths: Vec<f32> = dashes
        .iter()
        .map(|dash| dash.array_windows().map(|[a, b]| a.distance(*b)).sum())
        .collect();
    assert!(
        lengths.iter().all(|length| (length - 3.0).abs() < 0.3),
        "{lengths:?}"
    );
}

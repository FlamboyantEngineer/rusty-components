//! Behaviour of the simple fields (textarea, input group, inline text field, search field,
//! boolean field, choice group, rating field), driven by role and label with keys and clicks as
//! a user would.

use egui::{Key, Role};
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};
use rusty_components::{
    AddonAlign, BooleanField, BooleanVariant, Choice, ChoiceGroup, Dialog, Glyph, InlineTextField,
    InputGroup, InputGroupText, Issue, MultiChoiceGroup, Rating, RatingField, RatingStep,
    SearchField, SearchLabelLayout, Size, Textarea, ValidationStatus, rating_pick,
};

fn focus_and_type<S>(harness: &mut Harness<'_, S>, role: Role, label: &str, text: &str) {
    harness.get_by_role_and_label(role, label).focus();
    harness.run();
    harness.get_by_role_and_label(role, label).type_text(text);
    harness.run();
}

// RC-TEXTAREA-1.1: the textarea is named by its label and Enter inserts a line break.
#[test]
fn textarea_takes_line_breaks() {
    let mut harness = Harness::new_ui_state(
        |ui, text: &mut String| {
            ui.add(Textarea::new(text).label("Notes"));
        },
        String::new(),
    );
    focus_and_type(&mut harness, Role::MultilineTextInput, "Notes", "one");
    harness.key_press(Key::Enter);
    harness.run();
    harness
        .get_by_role_and_label(Role::MultilineTextInput, "Notes")
        .type_text("two");
    harness.run();
    assert_eq!(harness.state(), "one\ntwo");
}

// RC-INPUT-GROUP-1.1, RC-INPUT-GROUP-1.2: the grouped input is named, and pressing plain addon
// text focuses it.
#[test]
fn input_group_addon_text_focuses_the_input() {
    let mut harness = Harness::new_ui_state(
        |ui, text: &mut String| {
            ui.add(
                InputGroup::input(text)
                    .label("Amount")
                    .addon(AddonAlign::InlineStart, |ui| {
                        ui.add(InputGroupText::new("Price"));
                    }),
            );
        },
        String::new(),
    );
    harness.run();
    harness.get_by_label("Price").click();
    harness.run();
    harness.run();
    assert!(
        harness
            .get_by_role_and_label(Role::TextInput, "Amount")
            .is_focused()
    );
    harness
        .get_by_role_and_label(Role::TextInput, "Amount")
        .type_text("42");
    harness.run();
    assert_eq!(harness.state(), "42");
}

#[derive(Default)]
struct Inline {
    value: String,
    commits: Vec<String>,
    cancels: u32,
    dirty: bool,
}

fn inline_harness(value: &str) -> Harness<'static, Inline> {
    Harness::new_ui_state(
        |ui, state: &mut Inline| {
            let edit = InlineTextField::new("Caption", &state.value).show(ui);
            if let Some(text) = edit.committed {
                // The host stores the text trimmed.
                text.trim().clone_into(&mut state.value);
                state.commits.push(text);
            }
            if edit.cancelled {
                state.cancels += 1;
            }
            state.dirty = edit.dirty;
            ui.add(Textarea::new(&mut String::new()).label("Other"));
        },
        Inline {
            value: value.to_owned(),
            ..Inline::default()
        },
    )
}

// RC-INLINE-TEXT-FIELD-1.2: Enter commits the draft, changed or not; the blur after it commits
// nothing more.
#[test]
fn inline_enter_commits_once() {
    let mut harness = inline_harness("lake");
    harness
        .get_by_role_and_label(Role::TextInput, "Caption")
        .focus();
    harness.run();
    harness.key_press(Key::Enter);
    harness.run();
    assert_eq!(harness.state().commits, ["lake"]);
    harness
        .get_by_role_and_label(Role::TextInput, "Caption")
        .type_text(" view ");
    harness.run();
    assert!(harness.state().dirty);
    harness.key_press(Key::Enter);
    harness.run();
    harness.key_press(Key::Tab);
    harness.run();
    assert_eq!(harness.state().commits, ["lake", "lake view "]);
    // RC-INLINE-TEXT-FIELD-1.4: the draft takes the value the host stored.
    assert_eq!(harness.state().value, "lake view");
    assert!(!harness.state().dirty);
}

// RC-INLINE-TEXT-FIELD-1.3: Escape puts the value back and the blur after it commits nothing.
#[test]
fn inline_escape_cancels() {
    let mut harness = inline_harness("lake");
    focus_and_type(&mut harness, Role::TextInput, "Caption", "!");
    harness.key_press(Key::Escape);
    harness.run();
    assert_eq!(harness.state().cancels, 1);
    assert!(!harness.state().dirty);
    harness.key_press(Key::Tab);
    harness.run();
    assert_eq!(harness.state().commits.len(), 0, "nothing commits");
}

// RC-INLINE-TEXT-FIELD-1.2: focus leaving a changed draft commits it.
#[test]
fn inline_leaving_commits_a_change() {
    let mut harness = inline_harness("lake");
    focus_and_type(&mut harness, Role::TextInput, "Caption", "s");
    harness.key_press(Key::Tab);
    harness.run();
    assert_eq!(harness.state().commits, ["lakes"]);
}

#[derive(Default)]
struct Search {
    query: String,
    submitted: Vec<String>,
    cleared: u32,
    status: ValidationStatus,
}

fn search_harness(query: &str) -> Harness<'static, Search> {
    Harness::new_ui_state(
        |ui, state: &mut Search| {
            let search = SearchField::new("Search files", &mut state.query)
                .validate(|query| {
                    if query == "?" {
                        vec![Issue::error("Not a query.")]
                    } else {
                        Vec::new()
                    }
                })
                .show(ui);
            if let Some(query) = search.submitted {
                state.submitted.push(query);
            }
            if search.cleared {
                state.cleared += 1;
            }
            state.status = search.validation.status;
        },
        Search {
            query: query.to_owned(),
            ..Search::default()
        },
    )
}

// RC-SEARCH-FIELD-1.4: Enter submits the query; Escape empties it and keeps focus.
#[test]
fn search_enter_submits_and_escape_clears() {
    let mut harness = search_harness("");
    focus_and_type(&mut harness, Role::SearchInput, "Search files", "notes");
    harness.key_press(Key::Enter);
    harness.run();
    assert_eq!(harness.state().submitted, ["notes"]);
    harness.key_press(Key::Escape);
    harness.run();
    assert_eq!(harness.state().query, "");
    assert_eq!(harness.state().cleared, 1);
    assert!(
        harness
            .get_by_role_and_label(Role::SearchInput, "Search files")
            .is_focused()
    );
}

// RC-SEARCH-FIELD-1.3: the clear button shows while the box holds text and empties it.
#[test]
fn search_clear_button_empties_the_query() {
    let mut harness = search_harness("report");
    harness.run();
    harness
        .get_by_role_and_label(Role::Button, "Clear search")
        .click();
    harness.run();
    harness.run();
    assert_eq!(harness.state().query, "");
    assert_eq!(harness.state().cleared, 1);
    assert!(
        harness
            .query_by_role_and_label(Role::Button, "Clear search")
            .is_none()
    );
}

// RC-SEARCH-FIELD-2.2: `validate` marks the query invalid.
#[test]
fn search_validates_its_query() {
    let mut harness = search_harness("?");
    harness.run();
    assert_eq!(harness.state().status, ValidationStatus::Invalid);
}

/// Sets a search field's options.
type BuildSearch = fn(SearchField<'_>) -> SearchField<'_>;

/// A search field holding `query`, built by `build`, and the space it took.
fn built_search(query: &str, build: BuildSearch) -> Harness<'static, (String, egui::Rect)> {
    let mut harness = Harness::new_ui_state(
        move |ui, (query, taken): &mut (String, egui::Rect)| {
            let top = ui.cursor().min;
            let _search = build(SearchField::new("Search files", query)).show(ui);
            *taken = egui::Rect::from_min_max(top, ui.min_rect().max);
        },
        (query.to_owned(), egui::Rect::NOTHING),
    );
    harness.run();
    harness
}

// RC-SEARCH-FIELD-1.1: the box is a named search input, 240 wide; a read-only or disabled box
// keeps its query, offers no clear button and takes no typing.
#[test]
fn search_box_locks_when_read_only_or_disabled() {
    let harness = built_search("report", |search| search);
    assert!(
        (harness.state().1.width() - 240.0).abs() < 1.0,
        "{:?}",
        harness.state().1
    );
    assert!(
        harness
            .query_by_role_and_label(Role::Button, "Clear search")
            .is_some()
    );
    let locks: [BuildSearch; 2] = [
        |search| search.read_only(true),
        |search| search.enabled(false),
    ];
    for build in locks {
        let mut harness = built_search("report", build);
        assert!(
            harness
                .query_by_role_and_label(Role::Button, "Clear search")
                .is_none()
        );
        let input = harness.get_by_role_and_label(Role::SearchInput, "Search files");
        input.click();
        harness.run();
        harness
            .get_by_role_and_label(Role::SearchInput, "Search files")
            .type_text("s");
        harness.run();
        assert_eq!(harness.state().0, "report");
    }
}

// RC-SEARCH-FIELD-1.2: `size` sets the box to that size's control height.
#[test]
fn search_size_sets_the_box_height() {
    let cases: [(BuildSearch, Size); 4] = [
        (|search| search.size(Size::Xs), Size::Xs),
        (|search| search.size(Size::Sm), Size::Sm),
        (|search| search, Size::Md),
        (|search| search.size(Size::Lg), Size::Lg),
    ];
    for (build, size) in cases {
        let harness = built_search("", build);
        let got = harness.state().1.height();
        let expected = size.control_height(rusty_components::Theme::of_ctx(&harness.ctx).tokens);
        assert!((got - expected).abs() < 1.0, "{got} {expected}");
    }
}

// RC-SEARCH-FIELD-2.1: the control-only box shows no label of its own; `LabelControl` puts the
// label above the box and the description below it.
#[test]
fn search_label_layout_places_the_label() {
    let harness = built_search("", |search| search.description("By name or tag"));
    assert!(harness.query_by_label("By name or tag").is_none());
    assert!(
        harness
            .query_all_by_label("Search files")
            .all(|node| node.accesskit_node().role() == Role::SearchInput)
    );
    let harness = built_search("", |search| {
        search
            .label_layout(SearchLabelLayout::LabelControl)
            .description("By name or tag")
    });
    let input = harness
        .get_by_role_and_label(Role::SearchInput, "Search files")
        .rect();
    let label = harness
        .query_all_by_label("Search files")
        .find(|node| node.accesskit_node().role() != Role::SearchInput)
        .map(|node| node.rect());
    assert!(
        label.is_some_and(|label| label.bottom() <= input.top()),
        "{label:?} {input:?}"
    );
    assert!(harness.get_by_label("By name or tag").rect().top() >= input.bottom());
}

// RC-SEARCH-FIELD-2.3: a pending search shows "Loading" and stays editable.
#[test]
fn search_pending_shows_loading() {
    let mut harness = built_search("rep", |search| search.pending(true));
    assert!(harness.query_by_label("Loading").is_some());
    harness
        .get_by_role_and_label(Role::SearchInput, "Search files")
        .focus();
    harness.run();
    harness
        .get_by_role_and_label(Role::SearchInput, "Search files")
        .type_text("ort");
    harness.run();
    assert_eq!(harness.state().0, "report");
}

#[derive(Default)]
struct Boolean {
    value: Option<bool>,
    commits: Vec<Option<bool>>,
    status: ValidationStatus,
    dirty: bool,
}

fn boolean_harness(
    value: Option<bool>,
    build: impl Fn(BooleanField<'_>) -> BooleanField<'_> + 'static,
) -> Harness<'static, Boolean> {
    Harness::new_ui_state(
        move |ui, state: &mut Boolean| {
            let edit = build(BooleanField::new("Notify", &mut state.value)).show(ui);
            if let Some(value) = edit.committed {
                state.commits.push(value);
            }
            state.status = edit.validation.status;
            state.dirty = edit.dirty;
        },
        Boolean {
            value,
            ..Boolean::default()
        },
    )
}

// RC-BOOLEAN-FIELD-2.1: pressing the checkbox flips and commits; an unset value becomes true.
#[test]
fn boolean_checkbox_flips_and_commits() {
    let mut harness = boolean_harness(None, |field| field);
    harness
        .get_by_role_and_label(Role::CheckBox, "Notify")
        .click();
    harness.run();
    harness
        .get_by_role_and_label(Role::CheckBox, "Notify")
        .click();
    harness.run();
    assert_eq!(harness.state().commits, [Some(true), Some(false)]);
}

// RC-BOOLEAN-FIELD-2.2: with unset allowed, a switch cycles unset, true, false and unset.
#[test]
fn boolean_unset_cycle() {
    let mut harness = boolean_harness(None, |field| {
        field.variant(BooleanVariant::Switch).allows_unset(true)
    });
    for _ in 0..3 {
        harness
            .get_by_role_and_label(Role::Switch, "Notify")
            .click();
        harness.run();
    }
    assert_eq!(harness.state().commits, [Some(true), Some(false), None]);
}

/// How many rings the switch "Notify" draws inside its track while the pointer holds it.
fn pressed_rings<S>(harness: &mut Harness<'_, S>) -> usize {
    harness.run();
    let at = harness
        .get_by_role_and_label(Role::Switch, "Notify")
        .rect()
        .left_center()
        + egui::vec2(8.0, 0.0);
    harness.event(egui::Event::PointerMoved(at));
    harness.event(egui::Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Primary,
        pressed: true,
        modifiers: egui::Modifiers::NONE,
    });
    harness.run_steps(2);
    let focus = rusty_components::Theme::of_ctx(&harness.ctx).focus();
    let is_ring = |shape: &egui::Shape| {
        matches!(shape, egui::Shape::Rect(rect)
            if rect.stroke == egui::Stroke::new(2.0, focus) && rect.rect.contains(at))
    };
    let shapes = &harness.output().shapes;
    shapes.iter().filter(|clip| is_ring(&clip.shape)).count()
}

// RC-SWITCH-1.1, RC-BOOLEAN-FIELD-1.2: a boolean field's switch is the bare switch: both draw the
// ring inside the track while pressed; a read-only one draws none.
#[test]
fn a_pressed_switch_draws_its_ring_alone_and_in_a_field() {
    let mut bare = Harness::new_ui_state(
        |ui, on: &mut bool| {
            ui.add(rusty_components::Switch::new(on, "Notify"));
        },
        false,
    );
    assert_eq!(pressed_rings(&mut bare), 1);
    let mut field = boolean_harness(Some(false), |field| field.variant(BooleanVariant::Switch));
    assert_eq!(pressed_rings(&mut field), 1);
    let mut locked = boolean_harness(Some(false), |field| {
        field.variant(BooleanVariant::Switch).read_only(true)
    });
    assert_eq!(pressed_rings(&mut locked), 0);
}

// RC-BOOLEAN-FIELD-1.1: a required two-state control asks for consent: false is invalid.
#[test]
fn boolean_required_checkbox_needs_true() {
    let mut harness = boolean_harness(Some(false), |field| field.required(true));
    harness.run();
    assert_eq!(harness.state().status, ValidationStatus::Invalid);
    harness
        .get_by_role_and_label(Role::CheckBox, "Notify")
        .click();
    harness.run();
    assert_eq!(harness.state().status, ValidationStatus::Valid);
}

// RC-BOOLEAN-FIELD-1.4, 2.1: the toggle button is named by its caption and the label, and a press
// gives the other value.
#[test]
fn boolean_toggle_button_names_its_value() {
    let mut harness = boolean_harness(Some(false), |field| {
        field
            .variant(BooleanVariant::ToggleButton)
            .true_label("On")
            .false_label("Off")
    });
    harness
        .get_by_role_and_label(Role::Button, "Off Notify")
        .click();
    harness.run();
    assert_eq!(harness.state().commits, [Some(true)]);
    assert!(
        harness
            .query_by_role_and_label(Role::Button, "On Notify")
            .is_some()
    );
}

// RC-BOOLEAN-FIELD-2.3: read only refuses presses; a dirty field restores its committed value.
#[test]
fn boolean_read_only_and_restore() {
    let mut harness = boolean_harness(Some(true), |field| field.read_only(true));
    harness
        .get_by_role_and_label(Role::CheckBox, "Notify")
        .click();
    harness.run();
    assert_eq!(harness.state().commits.len(), 0, "nothing commits");

    let mut harness = boolean_harness(Some(true), |field| {
        field.committed(Some(false)).show_restore_button(true)
    });
    harness.run();
    assert!(harness.state().dirty);
    harness
        .get_by_role_and_label(Role::Button, "Restore Notify")
        .click();
    harness.run();
    harness.run();
    assert_eq!(harness.state().value, Some(false));
    assert!(!harness.state().dirty);
}

#[derive(Default)]
struct Plans {
    value: Option<&'static str>,
    commits: Vec<Option<&'static str>>,
    status: ValidationStatus,
}

fn plans_harness(
    value: Option<&'static str>,
    build: impl for<'a> Fn(ChoiceGroup<'a, &'static str>) -> ChoiceGroup<'a, &'static str> + 'static,
) -> Harness<'static, Plans> {
    Harness::new_ui_state(
        move |ui, state: &mut Plans| {
            let group = build(
                ChoiceGroup::new("Plan", &mut state.value)
                    .choice(Choice::new("basic", "Basic"))
                    .choice(Choice::new("plus", "Plus").disabled(true))
                    .choice(Choice::new("team", "Team").description("Up to 20 people")),
            )
            .show(ui);
            if let Some(value) = group.committed {
                state.commits.push(value);
            }
            state.status = group.validation.status;
        },
        Plans {
            value,
            ..Plans::default()
        },
    )
}

// RC-CHOICE-GROUP-1.1: pressing a radio picks and commits it.
#[test]
fn choice_group_press_picks() {
    let mut harness = plans_harness(None, |group| group);
    harness
        .get_by_role_and_label(Role::RadioButton, "Team")
        .click();
    harness.run();
    assert_eq!(harness.state().commits, [Some("team")]);
    assert_eq!(
        harness
            .get_by_role_and_label(Role::RadioGroup, "Plan")
            .accesskit_node()
            .role(),
        Role::RadioGroup
    );
}

// RC-CHOICE-GROUP-2.2: the arrow keys move to the next enabled radio, skipping a disabled one,
// wrapping, and pick it.
#[test]
fn choice_group_arrows_skip_disabled_and_wrap() {
    let mut harness = plans_harness(Some("basic"), |group| group);
    harness
        .get_by_role_and_label(Role::RadioButton, "Basic")
        .focus();
    harness.run();
    harness.key_press(Key::ArrowDown);
    harness.run();
    harness.run();
    assert_eq!(harness.state().value, Some("team"));
    assert!(
        harness
            .get_by_role_and_label(Role::RadioButton, "Team")
            .is_focused()
    );
    harness.key_press(Key::ArrowDown);
    harness.run();
    harness.run();
    assert_eq!(harness.state().value, Some("basic"));
}

// RC-CHOICE-GROUP-3.1, RC-CHOICE-GROUP-2.3: a required group with none picked is invalid; a
// read-only group refuses picks.
#[test]
fn choice_group_required_and_read_only() {
    let mut harness = plans_harness(None, |group| group.required(true));
    harness.run();
    assert_eq!(harness.state().status, ValidationStatus::Invalid);

    let mut harness = plans_harness(Some("basic"), |group| group.read_only(true));
    harness
        .get_by_role_and_label(Role::RadioButton, "Team")
        .click();
    harness.run();
    assert_eq!(harness.state().value, Some("basic"));
}

// RC-CHOICE-GROUP-4.4: select all ticks every enabled choice, then clears them, keeping a
// disabled one as it is.
#[test]
fn multi_choice_select_all() {
    let mut harness = Harness::new_ui_state(
        |ui, value: &mut Vec<&'static str>| {
            let _ = MultiChoiceGroup::new("Toppings", value)
                .select_all("All toppings")
                .choice(Choice::new("olives", "Olives"))
                .choice(Choice::new("onions", "Onions"))
                .choice(Choice::new("anchovies", "Anchovies").disabled(true))
                .show(ui);
        },
        vec!["anchovies"],
    );
    harness
        .get_by_role_and_label(Role::CheckBox, "All toppings")
        .click();
    harness.run();
    assert_eq!(harness.state(), &vec!["anchovies", "olives", "onions"]);
    harness
        .get_by_role_and_label(Role::CheckBox, "All toppings")
        .click();
    harness.run();
    assert_eq!(harness.state(), &vec!["anchovies"]);
    harness
        .get_by_role_and_label(Role::CheckBox, "Onions")
        .click();
    harness.run();
    assert_eq!(harness.state(), &vec!["anchovies", "onions"]);
}

// RC-RATING-FIELD-1.3: a given value reads as its pick.
#[test]
fn rating_reads_values_as_picks() {
    assert_eq!(rating_pick(Some(2.3), RatingStep::Whole, 5), Some(2.0));
    assert_eq!(rating_pick(Some(9.0), RatingStep::Whole, 5), Some(5.0));
    assert_eq!(rating_pick(Some(0.2), RatingStep::Whole, 5), None);
    assert_eq!(rating_pick(Some(2.3), RatingStep::Half, 5), Some(2.5));
    assert_eq!(rating_pick(Some(f64::NAN), RatingStep::Whole, 5), None);
}

// RC-RATING-FIELD-2.2: each radio is named `n out of max`; a press picks, the arrows step.
#[test]
fn rating_field_picks_by_press_and_arrows() {
    let mut harness = Harness::new_ui_state(
        |ui, value: &mut Option<f64>| {
            let _ = RatingField::new("Stars", value)
                .step(RatingStep::Half)
                .show(ui);
        },
        None,
    );
    harness
        .get_by_role_and_label(Role::RadioButton, "3 out of 5")
        .click();
    harness.run();
    assert_eq!(*harness.state(), Some(3.0));
    harness.key_press(Key::ArrowRight);
    harness.run();
    harness.run();
    assert_eq!(*harness.state(), Some(3.5));
    assert!(
        harness
            .get_by_role_and_label(Role::RadioButton, "3.5 out of 5")
            .is_focused()
    );
}

// RC-RATING-FIELD-4.1: a rating is one image named by its score.
#[test]
fn rating_is_one_image_named_by_its_score() {
    let harness = Harness::new_ui(|ui| {
        ui.add(Rating::new(Some(4.3)));
        ui.add(Rating::new(None));
    });
    assert!(
        harness
            .query_by_role_and_label(Role::Image, "4.3 out of 5")
            .is_some()
    );
    assert!(
        harness
            .query_by_role_and_label(Role::Image, "No rating")
            .is_some()
    );
}

// RC-RATING-FIELD-1.3: drawing a field leaves the caller's stored average as it is; a pick
// replaces it, and restoring puts the committed average back.
#[test]
fn rating_field_keeps_a_stored_average_until_a_pick() {
    let mut harness = Harness::new_ui_state(
        |ui, state: &mut (Option<f64>, Option<f64>, u32)| {
            let first = RatingField::new("Score", &mut state.0)
                .committed(Some(4.3))
                .show_restore_button(true)
                .show(ui);
            let second = RatingField::new("Past score", &mut state.1)
                .read_only(true)
                .show(ui);
            state.2 += u32::from(first.changed || second.changed);
            assert!(!second.dirty);
        },
        (Some(4.3), Some(12.0), 0),
    );
    harness.run();
    assert_eq!(*harness.state(), (Some(4.3), Some(12.0), 0));
    harness
        .get_all_by_role_and_label(Role::RadioButton, "2 out of 5")
        .next()
        .expect("the first field")
        .click();
    harness.run();
    assert_eq!(*harness.state(), (Some(2.0), Some(12.0), 1));
    harness
        .get_by_role_and_label(Role::Button, "Restore Score")
        .click();
    harness.run();
    assert_eq!(*harness.state(), (Some(4.3), Some(12.0), 2));
}

// RC-RATING-FIELD-4.1: a blank value label leaves the score as the name.
#[test]
fn a_blank_value_label_keeps_the_score() {
    for label in ["", "  "] {
        assert_eq!(
            Rating::new(Some(4.0)).value_label(label).name(),
            "4 out of 5"
        );
        assert_eq!(Rating::new(None).value_label(label).name(), "No rating");
    }
}

// RC-INLINE-TEXT-FIELD-1.2: a press outside the field commits the draft at once, so a button
// drawn before the field acts on the text typed; leaving then commits nothing more.
#[test]
fn a_button_above_an_inline_field_reads_the_typed_text() {
    let mut harness = Harness::new_ui_state(
        |ui, (value, saved, commits): &mut (String, Vec<String>, u32)| {
            if ui.add(rusty_components::Button::new("Save")).clicked() {
                saved.push(value.clone());
            }
            if let Some(text) = InlineTextField::new("Caption", value).show(ui).committed {
                *value = text;
                *commits += 1;
            }
        },
        ("lake".to_owned(), Vec::new(), 0),
    );
    focus_and_type(&mut harness, Role::TextInput, "Caption", "s");
    harness.get_by_role_and_label(Role::Button, "Save").click();
    harness.run();
    assert_eq!(harness.state().1, ["lakes"]);
    assert_eq!(harness.state().2, 1, "one commit for one edit");
}

// RC-INLINE-TEXT-FIELD-1.2: a text assistive technology sets without moving focus commits.
#[test]
fn an_inline_text_set_without_focus_commits() {
    let mut harness = inline_harness("lake");
    harness.run();
    harness
        .get_by_role_and_label(Role::TextInput, "Caption")
        .set_text_value_accesskit("pond");
    harness.run();
    assert_eq!(harness.state().commits, ["pond"]);
}

// RC-FIELD-2.1: a read-only field never shows dirty and offers no restore, so it keeps its value.
#[test]
fn a_read_only_pick_field_offers_no_restore() {
    let mut harness = boolean_harness(Some(false), |field| {
        field
            .read_only(true)
            .committed(Some(true))
            .show_restore_button(true)
    });
    harness.run();
    assert!(!harness.state().dirty);
    assert!(
        harness
            .query_by_role_and_label(Role::Button, "Restore Notify")
            .is_none()
    );
    assert_eq!(harness.state().value, Some(false));
}

// RC-CHOICE-GROUP-1.2, RC-CHOICE-GROUP-1.3, RC-CHOICE-GROUP-2.1: each radio is named by its label
// and described by its description; a disabled choice cannot be picked; the group is named and
// described by the field and reports required and invalid.
#[test]
fn choice_group_names_describes_and_holds_a_disabled_choice() {
    let mut harness = plans_harness(None, |group| {
        group.required(true).description("Billed monthly.")
    });
    harness.run();
    let group = harness.get_by_role_and_label(Role::RadioGroup, "Plan");
    assert_eq!(
        group.accesskit_node().description().as_deref(),
        Some("Billed monthly. A value is required.")
    );
    assert!(group.accesskit_node().is_required());
    assert!(group.accesskit_node().data().invalid().is_some());
    let team = harness.get_by_role_and_label(Role::RadioButton, "Team");
    assert_eq!(
        team.accesskit_node().description().as_deref(),
        Some("Up to 20 people")
    );
    let plus = harness.get_by_role_and_label(Role::RadioButton, "Plus");
    assert!(plus.accesskit_node().is_disabled());
    plus.click();
    harness.run();
    assert_eq!(harness.state().value, None);
    assert_eq!(harness.state().commits, []);
}

// RC-CHOICE-GROUP-3.3: a stored key no choice lists stays in the value, picks no radio and does
// not fill a required group.
#[test]
fn an_unlisted_key_counts_for_nothing() {
    let mut harness = plans_harness(Some("gold"), |group| group.required(true));
    harness.run();
    assert_eq!(harness.state().value, Some("gold"));
    assert_eq!(harness.state().status, ValidationStatus::Invalid);
    assert!(
        harness
            .query_all_by_role(Role::RadioButton)
            .all(|radio| radio.accesskit_node().toggled() != Some(egui::accesskit::Toggled::True))
    );
}

// RC-CHOICE-GROUP-4.1, RC-CHOICE-GROUP-4.3: each box toggles its value and commits the new list;
// a disabled box cannot be toggled; a required group with none ticked is invalid.
#[test]
fn multi_choice_toggles_commit_and_required_needs_one() {
    #[derive(Default)]
    struct Days {
        value: Vec<&'static str>,
        commits: Vec<Vec<&'static str>>,
        status: ValidationStatus,
    }
    let mut harness = Harness::new_ui_state(
        |ui, days: &mut Days| {
            let group = MultiChoiceGroup::new("Days", &mut days.value)
                .required(true)
                .choice(Choice::new("mon", "Monday"))
                .choice(Choice::new("tue", "Tuesday"))
                .choice(Choice::new("sun", "Sunday").disabled(true))
                .show(ui);
            days.commits.extend(group.committed);
            days.status = group.validation.status;
        },
        Days::default(),
    );
    harness.run();
    assert_eq!(harness.state().status, ValidationStatus::Invalid);
    harness
        .get_by_role_and_label(Role::CheckBox, "Tuesday")
        .click();
    harness.run();
    harness
        .get_by_role_and_label(Role::CheckBox, "Monday")
        .click();
    harness.run();
    harness
        .get_by_role_and_label(Role::CheckBox, "Sunday")
        .click();
    harness.run();
    assert_eq!(harness.state().commits, [vec!["tue"], vec!["tue", "mon"]]);
    assert_ne!(harness.state().status, ValidationStatus::Invalid);
}

/// A rating field's value, what it committed and how it validated.
#[derive(Default)]
struct Rated {
    value: Option<f64>,
    commits: Vec<Option<f64>>,
    status: ValidationStatus,
    dirty: bool,
}

fn rated(
    value: Option<f64>,
    build: impl for<'a> Fn(RatingField<'a>) -> RatingField<'a> + 'static,
) -> Harness<'static, Rated> {
    Harness::new_ui_state(
        move |ui, rated: &mut Rated| {
            let field = build(RatingField::new("Score", &mut rated.value)).show(ui);
            rated.commits.extend(field.committed);
            rated.status = field.validation.status;
            rated.dirty = field.dirty;
        },
        Rated {
            value,
            ..Rated::default()
        },
    )
}

// RC-RATING-FIELD-1.1, RC-RATING-FIELD-1.2: a radio group named by the label with one radio per
// position up to `max_value`; picking one sets and commits its rating.
#[test]
fn rating_field_is_a_group_of_max_radios() {
    let mut harness = rated(None, |field| field.max_value(3.0));
    harness.run();
    harness.get_by_role_and_label(Role::RadioGroup, "Score");
    let names: Vec<_> = harness
        .query_all_by_role(Role::RadioButton)
        .map(|radio| radio.accesskit_node().label().unwrap_or_default())
        .collect();
    assert_eq!(names, ["1 out of 3", "2 out of 3", "3 out of 3"]);
    harness
        .get_by_role_and_label(Role::RadioButton, "2 out of 3")
        .click();
    harness.run();
    assert_eq!(harness.state().value, Some(2.0));
    assert_eq!(harness.state().commits, [Some(2.0)]);
    let mut halves = rated(None, |field| field.max_value(2.0).step(RatingStep::Half));
    halves.run();
    assert_eq!(halves.query_all_by_role(Role::RadioButton).count(), 4);
}

// RC-RATING-FIELD-2.3: a disabled field disables every radio; a read-only one keeps them
// focusable and refuses picks.
#[test]
fn rating_field_disabled_and_read_only() {
    let mut disabled = rated(Some(2.0), |field| field.enabled(false));
    disabled.run();
    assert!(
        disabled
            .query_all_by_role(Role::RadioButton)
            .all(|radio| radio.accesskit_node().is_disabled())
    );
    let mut read_only = rated(Some(2.0), |field| field.read_only(true));
    read_only.run();
    let four = read_only.get_by_role_and_label(Role::RadioButton, "4 out of 5");
    assert!(!four.accesskit_node().is_disabled());
    four.click();
    read_only.run();
    assert_eq!(read_only.state().value, Some(2.0));
    assert_eq!(read_only.state().commits, []);
    // The keys reach the radios and pick nothing.
    let mut keyed = rated(Some(2.0), |field| field.read_only(true));
    keyed.run();
    keyed.key_press(Key::Tab);
    keyed.run();
    let focused = |harness: &Harness<'_, _>| {
        harness
            .query_by(|node| node.is_focused() && node.role() == Role::RadioButton)
            .and_then(|node| node.accesskit_node().label())
    };
    assert_eq!(focused(&keyed).as_deref(), Some("2 out of 5"));
    keyed.key_press(Key::ArrowRight);
    keyed.run();
    assert!(
        focused(&keyed).is_some(),
        "an arrow keeps the focus in the group"
    );
    assert_eq!(keyed.state().value, Some(2.0));
    assert_eq!(keyed.state().commits, []);
}

// RC-RATING-FIELD-3.1: a required field with no rating is invalid; with `committed` it is dirty
// while the rating differs, and the restore button puts it back.
#[test]
fn rating_field_required_dirty_and_restored() {
    let mut required = rated(None, |field| field.required(true));
    required.run();
    assert_eq!(required.state().status, ValidationStatus::Invalid);
    let mut harness = rated(Some(4.0), |field| {
        field.committed(Some(2.0)).show_restore_button(true)
    });
    harness.run();
    assert!(harness.state().dirty);
    harness
        .get_by_role_and_label(Role::Button, "Restore Score")
        .click();
    harness.run();
    assert_eq!(harness.state().value, Some(2.0));
    harness.run();
    assert!(!harness.state().dirty);
}

// RC-RATING-FIELD-4.2, 4.3: a score is held between 0 and the maximum; `size` sets the glyphs to
// 16, 20 or 24 px, 2 px apart.
#[test]
fn rating_bounds_and_sizes() {
    let mut harness = Harness::new_ui_state(
        |ui, widths: &mut Vec<f32>| {
            widths.clear();
            ui.add(Rating::new(Some(9.0)));
            ui.add(Rating::new(Some(-2.0)).max_value(4.0));
            for size in [Size::Sm, Size::Md, Size::Lg] {
                widths.push(ui.add(Rating::new(Some(3.0)).size(size)).rect.width());
            }
        },
        Vec::new(),
    );
    harness.run();
    harness.get_by_role_and_label(Role::Image, "5 out of 5");
    harness.get_by_role_and_label(Role::Image, "0 out of 4");
    assert_eq!(harness.state(), &[88.0, 108.0, 128.0]);
}

/// What the frame painted, as text to compare.
fn drawing<S>(harness: &Harness<'_, S>) -> String {
    format!("{:?}", harness.output().shapes)
}

// RC-RATING-FIELD-2.1: hovering a radio previews its rating; leaving shows the pick again; a
// read-only field previews nothing.
#[test]
fn rating_field_previews_on_hover() {
    let field = |read_only: bool| {
        let mut harness = Harness::new_ui_state(
            move |ui, value: &mut Option<f64>| {
                let _ = RatingField::new("Stars", value)
                    .read_only(read_only)
                    .show(ui);
                ui.label("Elsewhere");
            },
            Some(1.0),
        );
        harness.run();
        harness
    };
    let mut harness = field(false);
    harness.get_by_label("Elsewhere").hover();
    harness.run();
    let resting = drawing(&harness);
    harness
        .get_by_role_and_label(Role::RadioButton, "4 out of 5")
        .hover();
    harness.run();
    assert_ne!(drawing(&harness), resting, "the hover previews four");
    assert_eq!(*harness.state(), Some(1.0), "a preview picks nothing");
    harness.get_by_label("Elsewhere").hover();
    harness.run();
    assert_eq!(drawing(&harness), resting);
    let mut harness = field(true);
    harness.get_by_label("Elsewhere").hover();
    harness.run();
    let resting = drawing(&harness);
    harness
        .get_by_role_and_label(Role::RadioButton, "4 out of 5")
        .hover();
    harness.run();
    assert_eq!(drawing(&harness), resting, "read-only previews nothing");
}

/// What a host reading keys after an inline field saw, and what the field reported.
#[derive(Default)]
struct KeysAfter {
    enters: u32,
    escapes: u32,
    commits: Vec<String>,
    cancels: u32,
}

fn keys_after(read_only: bool) -> Harness<'static, KeysAfter> {
    let mut harness = Harness::new_ui_state(
        move |ui, seen: &mut KeysAfter| {
            let edit = InlineTextField::new("Caption", "lake")
                .read_only(read_only)
                .show(ui);
            seen.commits.extend(edit.committed);
            seen.cancels += u32::from(edit.cancelled);
            if ui.input(|input| input.key_pressed(Key::Enter)) {
                seen.enters += 1;
            }
            if ui.input(|input| input.key_pressed(Key::Escape)) {
                seen.escapes += 1;
            }
        },
        KeysAfter::default(),
    );
    harness.run();
    harness
}

// RC-INLINE-TEXT-FIELD-1.5: the field consumes the Enter and Escape it handles, so the host after
// it never acts on them.
#[test]
fn inline_field_consumes_its_keys() {
    let mut harness = keys_after(false);
    focus_and_type(&mut harness, Role::TextInput, "Caption", "!");
    harness.key_press(Key::Enter);
    harness.run();
    harness.key_press(Key::Escape);
    harness.run();
    assert_eq!(harness.state().commits, ["lake!"]);
    assert_eq!(harness.state().cancels, 1);
    assert_eq!(
        (harness.state().enters, harness.state().escapes),
        (0, 0),
        "the host saw a key the field handled"
    );
}

// RC-INLINE-TEXT-FIELD-1.6: a read-only field shows its text, takes no typing and commits or
// cancels nothing.
#[test]
fn read_only_inline_field_changes_nothing() {
    let mut harness = keys_after(true);
    focus_and_type(&mut harness, Role::TextInput, "Caption", "!");
    harness.key_press(Key::Enter);
    harness.run();
    harness.key_press(Key::Escape);
    harness.run();
    let field = harness.get_by_role_and_label(Role::TextInput, "Caption");
    assert!(field.accesskit_node().is_read_only());
    assert_eq!(field.accesskit_node().value().as_deref(), Some("lake"));
    assert_eq!(harness.state().commits, Vec::<String>::new());
    assert_eq!(harness.state().cancels, 0);
}

// RC-BOOLEAN-FIELD-1.2: each variant draws its control: a checkbox mixed while unset, a switch,
// a false and a true segment, a select, or a toggle button.
#[test]
fn boolean_variants_choose_the_control() {
    let checkbox = boolean_harness(None, |field| field);
    assert_eq!(
        checkbox
            .get_by_role_and_label(Role::CheckBox, "Notify")
            .accesskit_node()
            .toggled(),
        Some(egui::accesskit::Toggled::Mixed)
    );
    let switch = boolean_harness(Some(true), |field| field.variant(BooleanVariant::Switch));
    assert_eq!(
        switch
            .get_by_role_and_label(Role::Switch, "Notify")
            .accesskit_node()
            .toggled(),
        Some(egui::accesskit::Toggled::True)
    );
    let mut segmented = boolean_harness(Some(false), |field| {
        field.variant(BooleanVariant::Segmented)
    });
    segmented.run();
    let segments: Vec<String> = segmented
        .query_all_by_role(Role::RadioButton)
        .filter_map(|segment| segment.accesskit_node().label())
        .collect();
    assert_eq!(segments, ["False", "True"]);
    let mut dropdown = boolean_harness(Some(true), |field| field.variant(BooleanVariant::Dropdown));
    dropdown.run();
    assert!(dropdown.query_by_role(Role::ComboBox).is_some());
    let mut toggle = boolean_harness(Some(true), |field| {
        field.variant(BooleanVariant::ToggleButton)
    });
    toggle.run();
    toggle.get_by_role_and_label(Role::Button, "True Notify");
}

// RC-BOOLEAN-FIELD-1.3: the values go by True, False and Unset unless named; a switch shows
// the unset label as a caption only while unset, and it describes the switch.
#[test]
fn boolean_labels_name_the_values() {
    let mut named = boolean_harness(Some(true), |field| {
        field
            .variant(BooleanVariant::Segmented)
            .true_label("Yes")
            .false_label("No")
    });
    named.run();
    named.get_by_label("Yes");
    named.get_by_label("No");
    assert!(named.query_by_label("True").is_none());
    let mut unset = boolean_harness(None, |field| {
        field
            .variant(BooleanVariant::Switch)
            .allows_unset(true)
            .unset_label("Not chosen")
    });
    unset.run();
    assert_eq!(
        unset
            .get_by_role_and_label(Role::Switch, "Notify")
            .accesskit_node()
            .description()
            .as_deref(),
        Some("Not chosen")
    );
    let mut set = boolean_harness(Some(true), |field| {
        field
            .variant(BooleanVariant::Switch)
            .allows_unset(true)
            .unset_label("Not chosen")
    });
    set.run();
    assert_eq!(
        set.get_by_role_and_label(Role::Switch, "Notify")
            .accesskit_node()
            .description(),
        None,
        "a set switch draws no caption"
    );
    let mut toggle = boolean_harness(None, |field| {
        field
            .variant(BooleanVariant::ToggleButton)
            .allows_unset(true)
    });
    toggle.run();
    toggle.get_by_role_and_label(Role::Button, "Unset Notify");
}

// RC-BOOLEAN-FIELD-3.3: the toggle button keeps the width of its widest name.
#[test]
fn boolean_toggle_keeps_its_width() {
    let mut harness = boolean_harness(Some(false), |field| {
        field
            .variant(BooleanVariant::ToggleButton)
            .true_label("Yes")
            .false_label("Absolutely not")
    });
    harness.run();
    let before = harness
        .get_by_role_and_label(Role::Button, "Absolutely not Notify")
        .rect()
        .width();
    harness
        .get_by_role_and_label(Role::Button, "Absolutely not Notify")
        .click();
    harness.run();
    let after = harness
        .get_by_role_and_label(Role::Button, "Yes Notify")
        .rect()
        .width();
    assert!((before - after).abs() < 0.01, "{before} then {after}");
}

// RC-RATING-FIELD-1.5: the empty glyph is outlined in the muted color where the fill is not; the
// filled glyph is drawn in the warning fill, clipped to its share from the start.
#[test]
fn rating_glyphs_fill_their_share_over_the_empty_outline() {
    let mut harness = Harness::new_ui(|ui| {
        let mut value = Some(2.5);
        let _shown = RatingField::new("Score", &mut value)
            .step(RatingStep::Half)
            .icon(Glyph::Star)
            .empty_icon(Glyph::Sun)
            .show(ui);
    });
    harness.run();
    let theme = rusty_theme::Theme::of_ctx(&harness.ctx);
    let fill = theme.tokens.warning_fill.color();
    let clips = |color: egui::Color32| {
        let mut clips: Vec<egui::Rect> = Vec::new();
        for clipped in &harness.output().shapes {
            let painted = crate::drawing::outline(std::slice::from_ref(clipped), color);
            if !painted.is_empty() && !clips.contains(&clipped.clip_rect) {
                clips.push(clipped.clip_rect);
            }
        }
        clips.sort_by(|a, b| a.left().total_cmp(&b.left()));
        clips
    };
    let filled = clips(fill);
    let empty = clips(theme.muted());
    assert_eq!(filled.len(), 3, "two whole stars and a half: {filled:?}");
    assert_eq!(empty.len(), 3, "half of the third and two empty: {empty:?}");
    let whole = filled[0].width();
    assert!((filled[2].width() - whole / 2.0).abs() < 0.5, "{filled:?}");
    assert!(
        (empty[0].left() - filled[2].right()).abs() < 0.01,
        "the outline starts where the fill ends: {empty:?} after {filled:?}"
    );
    let in_clip = |clip: egui::Rect| -> Vec<egui::epaint::ClippedShape> {
        harness
            .output()
            .shapes
            .iter()
            .filter(|clipped| clipped.clip_rect == clip)
            .cloned()
            .collect()
    };
    let star = crate::drawing::outline(&in_clip(filled[0]), fill);
    let size = whole;
    let mut harness_star = Harness::new_ui(move |ui| {
        let rect = egui::Rect::from_min_size(egui::pos2(10.0, 10.0), egui::Vec2::splat(size));
        Glyph::Star.paint_filled(ui.painter(), rect, fill);
    });
    harness_star.run();
    let expected = crate::drawing::outline(&harness_star.output().shapes, fill);
    assert_eq!(
        star.len(),
        expected.len(),
        "the filled layer is the star, filled"
    );
    assert!(
        star.iter()
            .zip(&expected)
            .all(|(drawn, expected)| (*drawn - *expected).length() < 0.05),
        "the filled layer is the star, filled"
    );
    crate::drawing::assert_draws_glyph(
        &crate::drawing::outline(&in_clip(empty[2]), theme.muted()),
        Glyph::Sun,
        size,
        theme.muted(),
        "the empty layer",
    );
}

/// The stroked rectangles painted in the last frame, inside shape lists too: box and stroke.
fn stroked_rects<S>(harness: &Harness<'_, S>) -> Vec<(egui::Rect, egui::Stroke)> {
    fn walk(shape: &egui::Shape, found: &mut Vec<(egui::Rect, egui::Stroke)>) {
        if let egui::Shape::Rect(rect) = shape
            && rect.stroke.width > 0.0
        {
            found.push((rect.rect, rect.stroke));
        } else if let egui::Shape::Vec(shapes) = shape {
            for shape in shapes {
                walk(shape, found);
            }
        }
    }
    let mut found = Vec::new();
    for clipped in &harness.output().shapes {
        walk(&clipped.shape, &mut found);
    }
    found
}

// RC-INLINE-TEXT-FIELD-1.1: a borderless one-line text box that draws a border on hover, the
// focus border and thin ring on keyboard focus, and the dirty border while the draft differs; it
// never takes focus on its own.
#[test]
fn inline_text_field_borders_follow_hover_focus_and_draft() {
    let mut harness = inline_harness("lake");
    harness.run();
    let theme = rusty_theme::Theme::of_ctx(&harness.ctx);
    let field = harness.get_by_role_and_label(Role::TextInput, "Caption");
    assert!(!field.is_focused(), "it never takes focus on its own");
    let rect = field.rect();
    let around = |harness: &Harness<'_, Inline>| -> Vec<(egui::Rect, egui::Stroke)> {
        stroked_rects(harness)
            .into_iter()
            .filter(|(drawn, _)| {
                drawn.expand(1.5).contains_rect(rect) && rect.expand(1.5).contains_rect(*drawn)
            })
            .collect()
    };
    assert_eq!(around(&harness), [], "borderless at rest");
    harness
        .get_by_role_and_label(Role::TextInput, "Caption")
        .hover();
    harness.run();
    assert_eq!(
        around(&harness),
        [(rect, egui::Stroke::new(1.0, theme.border()))]
    );
    harness.key_press(Key::Tab);
    harness.run();
    assert!(
        harness
            .get_by_role_and_label(Role::TextInput, "Caption")
            .is_focused()
    );
    assert_eq!(
        around(&harness),
        [
            (rect.expand(1.0), egui::Stroke::new(1.0, theme.focus())),
            (rect, egui::Stroke::new(1.0, theme.focus())),
        ],
        "the thin ring and the focus border"
    );
    harness
        .input_mut()
        .events
        .push(egui::Event::Text("s".to_owned()));
    harness.run();
    assert!(harness.state().dirty);
    let dirty = theme.tokens.dirty.color();
    assert!(
        around(&harness).contains(&(rect, egui::Stroke::new(1.0, dirty))),
        "the dirty border: {:?}",
        around(&harness)
    );
}

/// What one pass painted: the rectangles' and circles' fills and borders, and the dashes.
#[derive(Default)]
struct Painted {
    fills: Vec<egui::Color32>,
    borders: Vec<egui::Color32>,
    dashes: Vec<egui::Color32>,
}

/// Whether `path` is a dash of an edge: the check of a ticked box is a wider line.
fn is_dash(path: &egui::epaint::PathShape) -> bool {
    (path.stroke.width - 1.0).abs() < 0.1
}

fn painted(draw: impl FnMut(&mut egui::Ui) + 'static) -> (Painted, rusty_components::Theme) {
    let mut harness = Harness::new_ui(draw);
    harness.run();
    let mut seen = Painted::default();
    for clipped in &harness.output().shapes {
        if let egui::Shape::Rect(rect) = &clipped.shape {
            seen.fills.push(rect.fill);
            if rect.stroke.width > 0.0 {
                seen.borders.push(rect.stroke.color);
            }
        } else if let egui::Shape::Circle(circle) = &clipped.shape {
            seen.fills.push(circle.fill);
            seen.borders.push(circle.stroke.color);
        } else if let egui::Shape::LineSegment { stroke, .. } = &clipped.shape {
            seen.dashes.push(stroke.color);
        } else if let egui::Shape::Path(path) = &clipped.shape
            && let egui::epaint::ColorMode::Solid(color) = path.stroke.color
            && is_dash(path)
        {
            seen.dashes.push(color);
        }
    }
    let theme = rusty_components::Theme::of_ctx(&harness.ctx);
    (seen, theme)
}

const VARIANTS: [BooleanVariant; 5] = [
    BooleanVariant::Checkbox,
    BooleanVariant::Switch,
    BooleanVariant::Segmented,
    BooleanVariant::Dropdown,
    BooleanVariant::ToggleButton,
];

// RC-BOOLEAN-FIELD-1.5: every variant borders its control in danger while the field shows an error;
// an unset toggle button is dashed over the hover fill.
#[test]
fn an_invalid_boolean_field_shows_it_in_every_variant() {
    for variant in VARIANTS {
        let (seen, theme) = painted(move |ui| {
            let mut value = None;
            let field = BooleanField::new("Notify", &mut value).variant(variant);
            let _ = field.required(true).show(ui);
        });
        let danger = theme.tokens.danger.color();
        let borders = [seen.borders, seen.dashes].concat();
        assert!(borders.contains(&danger), "{variant:?}");
    }
    let (seen, theme) = painted(|ui| {
        let mut value = None;
        let field = BooleanField::new("Notify", &mut value).variant(BooleanVariant::ToggleButton);
        let _ = field.show(ui);
    });
    assert!(seen.dashes.contains(&theme.border()));
    assert!(seen.fills.contains(&theme.hover()));
}

// RC-BOOLEAN-FIELD-2.3, RC-CHOICE-GROUP-4.1: a read-only box, track or button has a dashed edge.
#[test]
fn read_only_marks_are_dashed() {
    for variant in VARIANTS {
        let (seen, _) = painted(move |ui| {
            let mut value = Some(true);
            let field = BooleanField::new("Notify", &mut value).variant(variant);
            let _ = field.read_only(true).show(ui);
        });
        // The line between two segments is no dash.
        let dashed = seen.dashes.len() > 1;
        assert_eq!(dashed, variant != BooleanVariant::Segmented, "{variant:?}");
    }
    let days = |read_only| {
        painted(move |ui| {
            let mut days = vec!["mon"];
            let group = MultiChoiceGroup::new("Days", &mut days).choice(Choice::new("mon", "Mon"));
            let _ = group.read_only(read_only).show(ui);
        })
        .0
    };
    assert_ne!(days(true).dashes, Vec::<egui::Color32>::new());
    assert_eq!(days(false).dashes, Vec::<egui::Color32>::new());
}

/// The ends of the dashes one pass of `draw` painted.
fn dash_ends(draw: impl FnMut(&mut egui::Ui) + 'static) -> Vec<egui::Pos2> {
    fn walk(shape: &egui::Shape, ends: &mut Vec<egui::Pos2>) {
        if let egui::Shape::Vec(shapes) = shape {
            for shape in shapes {
                walk(shape, ends);
            }
        } else if let egui::Shape::LineSegment { points, .. } = shape {
            ends.extend(points);
        } else if let egui::Shape::Path(path) = shape
            && is_dash(path)
        {
            ends.extend(&path.points);
        }
    }
    let mut harness = Harness::new_ui(draw);
    harness.run();
    let mut ends = Vec::new();
    for clipped in &harness.output().shapes {
        walk(&clipped.shape, &mut ends);
    }
    ends
}

/// Asserts that dashes ending at `ends` run along a frame whose corners have `radius`.
fn assert_rounded(ends: &[egui::Pos2], radius: f32, what: &str) {
    let frame = egui::Rect::from_points(ends);
    assert!(frame.width() > 10.0 && frame.height() > 10.0, "{what}");
    // The dashes run half a pixel in from the edge.
    let radius = (radius - 0.5).min(frame.height() / 2.0);
    let straight = frame.shrink(radius);
    for end in ends {
        let from_corner = end.distance(straight.clamp(*end));
        assert!(
            (from_corner - radius).abs() < 0.6,
            "{what}: {end:?} on {frame:?} with corners of {radius}"
        );
    }
}

// RC-FIELD-2.1, RC-BOOLEAN-FIELD-2.3: a dashed edge follows the corners of what it frames: the
// pill of a switch, the corners of a checkbox and of a text field.
#[test]
fn a_dashed_edge_follows_the_corners() {
    let marks = |variant| {
        dash_ends(move |ui| {
            let mut value = Some(true);
            let field = BooleanField::new("Notify", &mut value).variant(variant);
            let _ = field.read_only(true).show(ui);
        })
    };
    let tokens = painted(|_| {}).1.tokens;
    assert_rounded(&marks(BooleanVariant::Switch), tokens.radius_full, "switch");
    assert_rounded(
        &marks(BooleanVariant::Checkbox),
        tokens.radius_sm,
        "checkbox",
    );
    let field = dash_ends(|ui| {
        let mut text = "Pear".to_owned();
        let _ = rusty_components::TextField::new("Name", &mut text)
            .read_only(true)
            .show(ui);
    });
    assert_rounded(&field, tokens.radius, "text field");
}

// RC-BOOLEAN-FIELD-2.3: a read-only dropdown keeps focus and does not open.
#[test]
fn a_read_only_boolean_dropdown_stays_closed() {
    let mut harness = boolean_harness(Some(true), |field| {
        field.variant(BooleanVariant::Dropdown).read_only(true)
    });
    harness.run();
    let combo = harness.get_by_role_and_label(Role::ComboBox, "Notify");
    assert!(combo.accesskit_node().data().is_read_only());
    combo.click();
    harness.run();
    assert!(harness.query_by_label("False").is_none());
    let combo = harness.get_by_role_and_label(Role::ComboBox, "Notify");
    combo.focus();
    harness.run();
    harness.key_press(Key::Enter);
    harness.run();
    assert!(harness.query_by_label("False").is_none());
    let combo = harness.get_by_role_and_label(Role::ComboBox, "Notify");
    assert!(combo.is_focused());
}

// RC-CHOICE-GROUP-2.3: one disabled choice of an enabled group dims its ring with its label.
#[test]
fn a_disabled_choice_dims_its_ring() {
    let (seen, theme) = painted(|ui| {
        let mut size = Some("s");
        let _ = ChoiceGroup::new("Size", &mut size)
            .choice(Choice::new("s", "Small").disabled(true))
            .choice(Choice::new("m", "Medium").disabled(true))
            .show(ui);
    });
    assert!(seen.fills.contains(&theme.disabled(theme.accent())));
    assert!(!seen.fills.contains(&theme.accent()));
    assert!(
        seen.borders
            .contains(&theme.disabled(theme.border_strong()))
    );
}

// RC-INLINE-TEXT-FIELD-1.3, 1.5: Escape with a changed draft stops at the field; with nothing to
// put back it goes on, so the dialog around the field closes.
#[test]
fn escape_in_an_unchanged_inline_field_closes_its_dialog() {
    for (typed, open) in [("!", true), ("", false)] {
        let mut harness = Harness::new_ui_state(
            |ui, (open, cancels): &mut (bool, u32)| {
                let _ = Dialog::new("rename")
                    .title("Rename")
                    .show(ui.ctx(), open, |ui, _| {
                        let edit = InlineTextField::new("Caption", "lake").show(ui);
                        *cancels += u32::from(edit.cancelled);
                    });
            },
            (true, 0),
        );
        harness.run();
        let field = harness.get_by_role_and_label(Role::TextInput, "Caption");
        field.focus();
        if !typed.is_empty() {
            field.type_text(typed);
        }
        harness.run();
        harness.key_press(Key::Escape);
        harness.run();
        assert_eq!(*harness.state(), (open, 1), "typed {typed:?}");
    }
}

// RC-FIELD-1.1: the group of a disabled field says that it is disabled, as its controls do.
#[test]
fn a_disabled_fields_group_says_so() {
    let mut harness = Harness::new_ui_state(
        |ui, enabled: &mut bool| {
            let enabled = *enabled;
            let choices = || [Choice::new(1, "One"), Choice::new(2, "Two")];
            ChoiceGroup::new("Plan", &mut None)
                .choices(choices())
                .enabled(enabled)
                .show(ui);
            MultiChoiceGroup::new("Extras", &mut Vec::new())
                .choices(choices())
                .enabled(enabled)
                .show(ui);
            RatingField::new("Score", &mut None)
                .enabled(enabled)
                .show(ui);
            rusty_components::PinInput::new("Code", &mut String::new(), 4)
                .enabled(enabled)
                .show(ui);
        },
        true,
    );
    for enabled in [true, false] {
        *harness.state_mut() = enabled;
        harness.run();
        for (role, name) in [
            (Role::RadioGroup, "Plan"),
            (Role::Group, "Extras"),
            (Role::RadioGroup, "Score"),
            (Role::Group, "Code"),
        ] {
            let group = harness.get_by_role_and_label(role, name);
            assert_eq!(group.accesskit_node().is_disabled(), !enabled, "{name}");
        }
    }
}

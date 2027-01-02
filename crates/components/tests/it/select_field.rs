//! Behaviour of the select field, driven through its accessibility tree by role and label, with
//! keys and clicks as a user would.

use egui::{Key, Role};
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};
use rusty_components::{
    PickerEntry, PickerOption, PickerSection, SelectField, SelectFieldResponse, TreeNode,
    ValidationMode, ValidationStatus, ValueDisplay,
};

use super::support::{
    Drive as _, fruits, key_event, names_of, page_of, primary, wheel_event, window_of,
};

#[derive(Default)]
struct Picks {
    value: Option<String>,
    values: Vec<String>,
    changes: usize,
    opens: Vec<bool>,
    open: bool,
    status: ValidationStatus,
}

fn record(picks: &mut Picks, response: &SelectFieldResponse) {
    if response.changed {
        picks.changes += 1;
    }
    picks.opens.extend(response.open_changed);
    picks.open = response.open;
    picks.status = response.validation.status;
}

/// A page that shows one select and keeps what it reports.
fn page(
    show: impl Fn(&mut egui::Ui, &mut Picks) -> SelectFieldResponse + 'static,
) -> Harness<'static, Picks> {
    page_of(Picks::default(), move |ui, picks| {
        let response = show(ui, picks);
        record(picks, &response);
    })
}

fn single(build: impl Fn(SelectField<'_>) -> SelectField<'_> + 'static) -> Harness<'static, Picks> {
    page(move |ui, picks| {
        build(SelectField::single("Fruit", &mut picks.value).options(fruits())).show(ui)
    })
}

fn multiple(
    build: impl Fn(SelectField<'_>) -> SelectField<'_> + 'static,
) -> Harness<'static, Picks> {
    page(move |ui, picks| {
        build(SelectField::multiple("Fruit", &mut picks.values).options(fruits())).show(ui)
    })
}

/// The options `Option 1` to `Option <count>`, with the ids `o1` and on.
fn numbered(count: usize) -> Vec<PickerEntry> {
    (1..=count)
        .map(|at| PickerOption::new(format!("o{at}"), format!("Option {at}")).into())
        .collect()
}

fn trigger_text(harness: &Harness<'_, Picks>) -> String {
    harness
        .value_of(Role::ComboBox, "Fruit")
        .unwrap_or_default()
}

fn open(harness: &mut Harness<'_, Picks>) {
    harness.click(Role::ComboBox, "Fruit").run();
}

// RC-SELECT-FIELD-1.1, RC-SELECT-FIELD-2.1: the trigger is a combobox named by the field's label
// that shows the placeholder until a value is chosen.
#[test]
fn the_trigger_shows_the_placeholder() {
    let harness = single(|select| select);
    assert_eq!(trigger_text(&harness), "Select an option");
    let harness = single(|select| select.placeholder("Pick a fruit"));
    assert_eq!(trigger_text(&harness), "Pick a fruit");
}

// RC-SELECT-FIELD-3.2, RC-SELECT-FIELD-3.3: pressing the trigger lists the options; picking one
// sets the value, shows its label and closes the list.
#[test]
fn picking_an_option_sets_the_value() {
    let mut harness = single(|select| select);
    assert_eq!(
        names_of(&harness, Role::ListBoxOption),
        Vec::<String>::new(),
        "closed at first"
    );
    open(&mut harness);
    assert!(harness.state().open);
    assert_eq!(
        names_of(&harness, Role::ListBoxOption),
        [
            "Apple", "Apricot", "Banana", "Cherry", "Mango", "Pear", "Quince"
        ]
    );
    harness.click(Role::ListBoxOption, "Cherry").run();
    assert_eq!(harness.state().value.as_deref(), Some("cherry"));
    assert_eq!(harness.state().changes, 1);
    assert!(!harness.state().open);
    assert_eq!(harness.state().opens, [true, false]);
    assert_eq!(trigger_text(&harness), "Cherry");
}

// RC-SELECT-FIELD-3.1, RC-SELECT-FIELD-3.3: arrow keys open the list and move the highlight;
// Enter picks the highlighted option and skips disabled ones.
#[test]
fn keys_open_move_and_pick() {
    let mut harness = single(|select| select);
    harness.focus(Role::ComboBox, "Fruit").run();
    harness.press(Key::ArrowDown).run();
    assert!(harness.state().open);
    harness.key_press(Key::ArrowDown);
    harness.press(Key::ArrowDown).run();
    harness.press(Key::Enter).run();
    assert_eq!(harness.state().value.as_deref(), Some("banana"));
    assert!(!harness.state().open);
    let quince = harness
        .query_all_by_role(Role::ListBoxOption)
        .find(|node| node.accesskit_node().label().as_deref() == Some("Quince"));
    assert!(quince.is_none(), "the list closed after the pick");
}

/// A short select between two buttons, the widgets the arrow keys could stray to.
fn between_buttons(read_only: bool) -> Harness<'static, Picks> {
    page(move |ui, picks| {
        let _before = ui.button("Before");
        let response = SelectField::single("Fruit", &mut picks.value)
            .options(fruits())
            .read_only(read_only)
            .show(ui);
        let _after = ui.button("After");
        response
    })
}

/// Whether the trigger has the keyboard, also while it names an option as the active one.
fn trigger_focused(harness: &Harness<'_, Picks>) -> bool {
    harness
        .get_by_role_and_label(Role::ComboBox, "Fruit")
        .accesskit_node()
        .is_focused_in_tree()
}

fn filter_focused(harness: &Harness<'_, Picks>) -> bool {
    harness
        .get_by_label("Filter Fruit")
        .accesskit_node()
        .is_focused_in_tree()
}

// RC-SELECT-FIELD-3.1: the arrow keys open the list and move its highlight while the trigger
// keeps focus, however focus reached it; they never move on to a neighbour.
#[test]
fn arrow_keys_keep_focus_on_the_trigger() {
    let mut harness = between_buttons(false);
    harness.press(Key::Tab).run();
    harness.press(Key::Tab).run();
    assert!(trigger_focused(&harness));
    for key in [Key::ArrowRight, Key::ArrowLeft] {
        harness.press(key).run();
        assert!(trigger_focused(&harness), "{key:?}");
        assert!(!harness.state().open);
    }
    for _ in 0..3 {
        harness.press(Key::ArrowDown).run();
        assert!(trigger_focused(&harness));
        assert!(harness.state().open);
    }
    harness.press(Key::ArrowUp).run();
    assert!(trigger_focused(&harness));
    harness.press(Key::Enter).run();
    assert_eq!(harness.state().value.as_deref(), Some("apricot"));
    assert!(trigger_focused(&harness));
    // The list closed with focus back on the trigger: the arrows open it again.
    harness.press(Key::ArrowUp).run();
    assert!(harness.state().open);
    assert!(trigger_focused(&harness));
}

// RC-SELECT-FIELD-1.3, RC-SELECT-FIELD-3.1: a read-only trigger keeps focus on the arrow keys
// too, and stays closed.
#[test]
fn arrow_keys_keep_focus_on_a_read_only_trigger() {
    let mut harness = between_buttons(true);
    harness.focus(Role::ComboBox, "Fruit").run();
    harness.press(Key::ArrowDown).run();
    assert!(trigger_focused(&harness));
    assert!(!harness.state().open);
}

// RC-SELECT-FIELD-3.1: pressing the trigger focuses it, so the keys work in the list it opened.
#[test]
fn a_press_focuses_the_trigger_for_the_keys() {
    let mut harness = between_buttons(false);
    open(&mut harness);
    assert!(harness.state().open);
    assert!(trigger_focused(&harness));
    harness.press(Key::ArrowDown).run();
    harness.press(Key::Enter).run();
    assert_eq!(harness.state().value.as_deref(), Some("apricot"));
    assert!(!harness.state().open);
    // A second press closes the list and leaves focus on the trigger.
    open(&mut harness);
    open(&mut harness);
    assert!(!harness.state().open);
    assert!(trigger_focused(&harness));
}

// RC-SELECT-FIELD-1.3, RC-SELECT-FIELD-3.5: focus moving from the trigger into the open list's
// search box does not leave the field, so its validation waits until the list closes.
#[test]
fn opening_a_searched_list_does_not_leave_the_field() {
    let mut harness = single(|select| {
        select
            .filterable(true)
            .required(true)
            .validation_mode(ValidationMode::Blur)
    });
    open(&mut harness);
    assert!(filter_focused(&harness));
    assert_eq!(harness.state().status, ValidationStatus::Valid);
    harness.press(Key::Escape).run();
    assert_eq!(harness.state().status, ValidationStatus::Invalid);
}

// RC-SELECT-FIELD-3.6: Escape closes the list without changing the value.
#[test]
fn escape_closes_without_a_change() {
    let mut harness = single(|select| select);
    harness.state_mut().value = Some("pear".to_owned());
    harness.run();
    open(&mut harness);
    harness.press(Key::ArrowUp).run();
    harness.press(Key::Escape).run();
    assert!(!harness.state().open);
    assert_eq!(harness.state().value.as_deref(), Some("pear"));
    assert_eq!(harness.state().changes, 0);
}

// RC-SELECT-FIELD-3.1: opening marks the chosen option as selected.
#[test]
fn the_chosen_option_is_selected_in_the_list() {
    let mut harness = single(|select| select);
    harness.state_mut().value = Some("mango".to_owned());
    harness.run();
    open(&mut harness);
    let selected: Vec<String> = harness
        .query_all_by_role(Role::ListBoxOption)
        .filter(|node| node.accesskit_node().is_selected() == Some(true))
        .filter_map(|node| node.accesskit_node().label())
        .collect();
    assert_eq!(selected, ["Mango"]);
}

// RC-SELECT-FIELD-3.5: a search box filters a long list; it shows by default past ten options.
#[test]
fn the_search_box_filters_the_options() {
    let mut harness = single(|select| select.filterable(true));
    open(&mut harness);
    assert!(filter_focused(&harness));
    harness.event(egui::Event::Text("ap".into()));
    harness.run();
    assert_eq!(
        names_of(&harness, Role::ListBoxOption),
        ["Apple", "Apricot"]
    );
    harness.event(egui::Event::Text("zz".into()));
    harness.run();
    assert_eq!(names_of(&harness, Role::ListBoxOption), [""; 0]);
    harness.get_by_label("No results");
    let mut harness = single(|select| select);
    open(&mut harness);
    assert!(!harness.shows_label("Filter Fruit"));
}

// RC-SELECT-FIELD-3.5, RC-SELECT-FIELD-3.6: returning to the trigger and typing opens
// a fresh search. The first letter is handled exactly once, then typing continues there.
#[test]
fn typing_on_the_trigger_continues_in_the_filter() {
    let mut harness = single(|select| select.filterable(true));
    open(&mut harness);
    harness.press(Key::Escape).run();
    harness.event(egui::Event::Text("a".into()));
    harness.run();
    assert!(filter_focused(&harness));
    assert_eq!(
        harness.get_by_label("Filter Fruit").value().as_deref(),
        Some("a")
    );
    harness.event(egui::Event::Text("p".into()));
    harness.run();
    assert_eq!(
        harness.get_by_label("Filter Fruit").value().as_deref(),
        Some("ap")
    );
    assert_eq!(
        names_of(&harness, Role::ListBoxOption),
        ["Apple", "Apricot"]
    );
}

// RC-SELECT-FIELD-3.4, RC-SELECT-FIELD-4.1: a multiple select toggles options and keeps its list
// open; the trigger counts the values and chips name them.
#[test]
fn multiple_toggles_options_and_shows_chips() {
    let mut harness = multiple(|select| select);
    open(&mut harness);
    harness.click(Role::ListBoxOption, "Apple").run();
    harness.click(Role::ListBoxOption, "Pear").run();
    assert!(harness.state().open);
    assert_eq!(harness.state().values, ["apple", "pear"]);
    assert_eq!(trigger_text(&harness), "2 selected");
    harness.click(Role::ListBoxOption, "Apple").run();
    assert_eq!(harness.state().values, ["pear"]);
    assert_eq!(harness.state().changes, 3, "one for each press");
    assert!(harness.shows_label("Remove Pear"));
}

// RC-SELECT-FIELD-4.2: a chip's remove button takes its value out.
#[test]
fn a_chip_removes_its_value() {
    let mut harness = multiple(|select| select);
    harness.state_mut().values = vec!["apple".to_owned(), "cherry".to_owned()];
    harness.run();
    harness.click_label("Remove Apple").run();
    assert_eq!(harness.state().values, ["cherry"]);
    assert_eq!(harness.state().changes, 1);
}

// RC-SELECT-FIELD-3.4: a mouse press on a row of an open multiple select keeps the keyboard with
// the field, so the arrows and Enter go on from that row, with and without the search.
#[test]
fn a_press_on_a_row_keeps_the_keyboard() {
    for filterable in [false, true] {
        let mut harness = multiple(move |select| select.filterable(filterable));
        open(&mut harness);
        harness.click(Role::ListBoxOption, "Banana").run();
        assert_eq!(harness.state().values, ["banana"], "{filterable}");
        assert!(
            harness.ctx.memory(egui::Memory::focused).is_some(),
            "{filterable}"
        );
        harness.press(Key::ArrowDown).run();
        harness.press(Key::Enter).run();
        assert_eq!(harness.state().values, ["banana", "cherry"], "{filterable}");
    }
}

// RC-SELECT-FIELD-3.4: the same on a page that reads the focused widget before the select draws
// (to scroll to it, say), with the press and the release in passes of their own as a mouse gives
// them: egui gives the focus up at that first reading of the release.
#[test]
fn a_press_on_a_row_keeps_the_keyboard_on_a_page_that_reads_the_focus() {
    for filterable in [false, true] {
        let mut harness = page_of(
            (Vec::new(), 0),
            move |ui, (values, read): &mut (Vec<String>, usize)| {
                let focused = ui.memory(egui::Memory::focused);
                *read += usize::from(focused.and_then(|id| ui.ctx().read_response(id)).is_some());
                SelectField::multiple("Fruit", values)
                    .options(fruits())
                    .filterable(filterable)
                    .show(ui);
            },
        );
        harness.click(Role::ComboBox, "Fruit").run();
        let row = harness.get_by_role_and_label(Role::ListBoxOption, "Banana");
        let at = row.rect().center();
        harness.event(egui::Event::PointerMoved(at));
        harness.run();
        for pressed in [true, false] {
            harness.event(primary(at, pressed));
            harness.run();
        }
        assert_eq!(harness.state().0, ["banana"], "{filterable}");
        assert!(harness.state().1 > 0, "the page read the focused widget");
        harness.press(Key::ArrowDown).run();
        harness.press(Key::Enter).run();
        assert_eq!(harness.state().0, ["banana", "cherry"], "{filterable}");
    }
}

// RC-SELECT-FIELD-8.2: once a multiple select holds its maximum, unchosen options are disabled.
#[test]
fn max_values_blocks_further_choices() {
    let mut harness = multiple(|select| select.max_values(2));
    harness.state_mut().values = vec!["apple".to_owned(), "cherry".to_owned()];
    harness.run();
    open(&mut harness);
    harness.click(Role::ListBoxOption, "Mango").run();
    assert_eq!(harness.state().values, ["apple", "cherry"]);
    harness.click(Role::ListBoxOption, "Apple").run();
    assert_eq!(harness.state().values, ["cherry"]);
}

// RC-SELECT-FIELD-8.1: a clearable select ends with a clear button while it has a value.
#[test]
fn the_clear_button_empties_the_value() {
    let mut harness = single(|select| select.clearable(true));
    assert!(!harness.shows_label("Clear Fruit"));
    harness.state_mut().value = Some("pear".to_owned());
    harness.run();
    harness.click_label("Clear Fruit").run();
    assert_eq!(harness.state().value, None);
    assert_eq!(harness.state().changes, 1);
}

// RC-SELECT-FIELD-1.3: a required field without a value is invalid; a value makes it valid.
#[test]
fn required_reports_an_empty_value() {
    let mut harness = single(|select| select.required(true));
    harness.run();
    assert_eq!(harness.state().status, ValidationStatus::Invalid);
    assert!(harness.shows_label("A value is required."));
    open(&mut harness);
    harness.click(Role::ListBoxOption, "Apple").run();
    assert_eq!(harness.state().status, ValidationStatus::Valid);
}

// RC-SELECT-FIELD-1.3: a read-only or disabled select does not open.
#[test]
fn read_only_and_disabled_do_not_open() {
    let builds: [fn(SelectField<'_>) -> SelectField<'_>; 2] = [
        |select| select.read_only(true),
        |select| select.enabled(false),
    ];
    for build in builds {
        let mut harness = single(build);
        harness.state_mut().value = Some("pear".to_owned());
        harness.run();
        open(&mut harness);
        assert!(!harness.state().open);
        assert_eq!(
            names_of(&harness, Role::ListBoxOption),
            Vec::<String>::new()
        );
    }
}

// RC-SELECT-FIELD-7.1: groups name their options under a header.
#[test]
fn groups_list_their_options() {
    let mut harness = single(|select| {
        select.options([
            PickerSection::new(
                "trees",
                [
                    PickerOption::new("fig", "Fig"),
                    PickerOption::new("plum", "Plum"),
                ],
            )
            .label("Trees"),
            PickerSection::new("herbs", [PickerOption::new("mint", "Mint")]).label("Herbs"),
        ])
    });
    open(&mut harness);
    assert_eq!(
        names_of(&harness, Role::ListBoxOption),
        ["Fig", "Plum", "Mint"]
    );
    assert!(harness.shows_label("Herbs"));
    harness.click(Role::ListBoxOption, "Mint").run();
    assert_eq!(harness.state().value.as_deref(), Some("mint"));
}

fn places() -> Vec<TreeNode> {
    vec![
        TreeNode::new("europe", "Europe").children(vec![
            TreeNode::new("norway", "Norway").children(vec![
                TreeNode::new("oslo", "Oslo"),
                TreeNode::new("bergen", "Bergen"),
            ]),
            TreeNode::new("france", "France").children(vec![TreeNode::new("paris", "Paris")]),
        ]),
        TreeNode::new("asia", "Asia").children(vec![TreeNode::new("tokyo", "Tokyo")]),
    ]
}

fn tree_single(
    build: impl Fn(SelectField<'_>) -> SelectField<'_> + 'static,
) -> Harness<'static, Picks> {
    page(move |ui, picks| {
        build(SelectField::single("Fruit", &mut picks.value).tree(places())).show(ui)
    })
}

fn tree_multiple(
    build: impl Fn(SelectField<'_>) -> SelectField<'_> + 'static,
) -> Harness<'static, Picks> {
    page(move |ui, picks| {
        build(SelectField::multiple("Fruit", &mut picks.values).tree(places())).show(ui)
    })
}

fn tree_rows(harness: &Harness<'_, Picks>) -> Vec<String> {
    names_of(harness, Role::TreeItem)
}

fn press_row(harness: &mut Harness<'_, Picks>, label: &str) {
    harness.click(Role::TreeItem, label).run();
}

// RC-SELECT-FIELD-9.2, RC-SELECT-FIELD-9.6: the open tree shows its roots; pressing a branch row
// expands and collapses it without choosing.
#[test]
fn tree_branches_expand_and_collapse() {
    let mut harness = tree_single(|select| select);
    open(&mut harness);
    assert_eq!(tree_rows(&harness), ["Europe", "Asia"]);
    press_row(&mut harness, "Europe");
    assert_eq!(tree_rows(&harness), ["Europe", "Norway", "France", "Asia"]);
    assert_eq!(harness.state().value, None);
    assert!(harness.state().open);
    let europe = harness.get_by_role_and_label(Role::TreeItem, "Europe");
    assert_eq!(europe.accesskit_node().data().is_expanded(), Some(true));
    press_row(&mut harness, "Europe");
    assert_eq!(tree_rows(&harness), ["Europe", "Asia"]);
}

// RC-SELECT-FIELD-9.3, RC-SELECT-FIELD-9.4: pressing a leaf chooses it and closes the tree; the
// path display reads its ancestors; the next opening expands them.
#[test]
fn tree_leaf_choice_reads_as_a_path() {
    let mut harness = tree_single(|select| select.value_display(ValueDisplay::Path));
    open(&mut harness);
    press_row(&mut harness, "Europe");
    press_row(&mut harness, "Norway");
    press_row(&mut harness, "Bergen");
    assert_eq!(harness.state().value.as_deref(), Some("bergen"));
    assert!(!harness.state().open);
    assert_eq!(trigger_text(&harness), "Europe/Norway/Bergen");
    open(&mut harness);
    assert_eq!(
        tree_rows(&harness),
        ["Europe", "Norway", "Oslo", "Bergen", "France", "Asia"]
    );
}

// RC-SELECT-FIELD-9.6: with selectable branches, a press on an expanded branch chooses it.
#[test]
fn tree_selectable_branches_choose_expanded_branches() {
    let mut harness = tree_single(|select| select.selectable_branches(true));
    open(&mut harness);
    press_row(&mut harness, "Asia");
    assert_eq!(harness.state().value, None);
    press_row(&mut harness, "Asia");
    assert_eq!(harness.state().value.as_deref(), Some("asia"));
    assert_eq!(trigger_text(&harness), "Asia");
}

// RC-SELECT-FIELD-9.6: Right expands the highlighted branch and steps into it; Left steps back
// to the parent and collapses it.
#[test]
fn tree_arrow_keys_expand_and_collapse() {
    let mut harness = tree_single(|select| select);
    open(&mut harness);
    harness.press(Key::ArrowRight).run();
    assert_eq!(tree_rows(&harness), ["Europe", "Norway", "France", "Asia"]);
    harness.press(Key::ArrowRight).run();
    harness.press(Key::ArrowRight).run();
    harness.press(Key::ArrowRight).run();
    harness.press(Key::Enter).run();
    assert_eq!(harness.state().value.as_deref(), Some("oslo"));
    open(&mut harness);
    harness.press(Key::ArrowLeft).run();
    harness.press(Key::ArrowLeft).run();
    assert_eq!(tree_rows(&harness), ["Europe", "Norway", "France", "Asia"]);
}

// RC-SELECT-FIELD-10.1: the search shows the matching rows with their ancestors and descendants.
#[test]
fn tree_search_shows_matches_in_place() {
    let mut harness = tree_single(|select| select);
    open(&mut harness);
    harness.get_by_label("Filter Fruit").type_text("nor");
    harness.run();
    assert_eq!(tree_rows(&harness), ["Europe", "Norway", "Oslo", "Bergen"]);
}

// RC-SELECT-FIELD-10.2, RC-SELECT-FIELD-10.3: with propagation, choosing a branch chooses its
// leaves, the branch shows as one chip, and removing that chip removes them all.
#[test]
fn tree_multiple_propagates_through_branches() {
    let mut harness = tree_multiple(|select| select);
    open(&mut harness);
    press_row(&mut harness, "Europe");
    press_row(&mut harness, "Norway");
    assert_eq!(harness.state().changes, 0, "expanding chooses nothing");
    press_row(&mut harness, "Oslo");
    press_row(&mut harness, "Bergen");
    assert_eq!(harness.state().values, ["oslo", "bergen"]);
    assert_eq!(harness.state().changes, 2);
    assert_eq!(trigger_text(&harness), "1 selected");
    let norway = harness.get_by_role_and_label(Role::TreeItem, "Norway");
    assert_eq!(norway.accesskit_node().is_selected(), Some(true));
    harness.press(Key::Escape).run();
    harness.click_label("Remove Norway").run();
    assert_eq!(harness.state().values, Vec::<String>::new());
}

// RC-SELECT-FIELD-10.2: without propagation, each node is chosen on its own.
#[test]
fn tree_multiple_without_propagation() {
    let mut harness = tree_multiple(|select| {
        select
            .selection_propagation(false)
            .selectable_branches(true)
    });
    open(&mut harness);
    press_row(&mut harness, "Asia");
    press_row(&mut harness, "Asia");
    press_row(&mut harness, "Tokyo");
    assert_eq!(harness.state().values, ["asia", "tokyo"]);
    assert_eq!(trigger_text(&harness), "2 selected");
}

// RC-OVERLAY-1.4, RC-SELECT-FIELD-3.5: the mouse wheel over an open long list scrolls it.
#[test]
fn the_wheel_scrolls_a_long_list() {
    let mut harness = window_of(
        egui::vec2(600.0, 600.0),
        None,
        |ui, value: &mut Option<String>| {
            let sections = (0..6).map(|group| {
                PickerSection::new(
                    format!("group-{group}"),
                    (0..10).map(move |item| {
                        PickerOption::new(
                            format!("{group}-{item}"),
                            format!("Option {group}-{item}"),
                        )
                    }),
                )
                .label(format!("Group {group}"))
            });
            SelectField::single("Long", value)
                .options(sections)
                .filterable(true)
                .show(ui);
        },
    );
    harness.click(Role::ComboBox, "Long").run_steps(5);
    let before = harness.rect_of_label("Option 0-3");
    harness.event(egui::Event::PointerMoved(before.center()));
    harness.run();
    for _ in 0..4 {
        harness.event(wheel_event(egui::vec2(0.0, -60.0)));
        harness.run();
    }
    harness.run_steps(30);
    let after = harness.rect_of_label("Option 0-3");
    assert!(
        after.top() < before.top() - 100.0,
        "{before:?} -> {after:?}"
    );
}

#[derive(Default)]
struct Labels {
    value: Option<String>,
    labels: Vec<String>,
}

fn trigger_width(harness: &Harness<'_, Labels>) -> f32 {
    harness.rect_of(Role::ComboBox, "Fruit").width()
}

#[test]
fn the_trigger_fits_the_widest_label_and_follows_new_labels() {
    // RC-SELECT-FIELD-2.2
    let mut harness = page_of(
        Labels {
            labels: vec!["Fig".to_owned(), "Kiwi".to_owned()],
            ..Labels::default()
        },
        |ui, state| {
            let options: Vec<PickerEntry> = state
                .labels
                .iter()
                .map(|label| PickerOption::new(label.clone(), label.clone()).into())
                .collect();
            SelectField::single("Fruit", &mut state.value)
                .placeholder("Pick")
                .options_ref(&options)
                .show(ui);
        },
    );
    harness.run();
    let narrow = trigger_width(&harness);
    for _ in 0..3 {
        harness.step();
        assert!((trigger_width(&harness) - narrow).abs() < 0.01);
    }
    harness.state_mut().labels[1] = "Kiwi from a far away orchard".to_owned();
    harness.run();
    let wide = trigger_width(&harness);
    assert!(wide > narrow + 40.0, "{narrow} -> {wide}");
    harness.state_mut().labels[1] = "Kiwi".to_owned();
    harness.run();
    assert!((trigger_width(&harness) - narrow).abs() < 0.01);
}

#[test]
fn a_full_width_trigger_is_as_wide_as_its_field() {
    // RC-SELECT-FIELD-2.3
    let mut harness = page_of(Some("Fig".to_owned()), |ui, value| {
        SelectField::single("Fruit", value)
            .options([PickerOption::new("Fig", "Fig")])
            .width(230.0)
            .full_width(true)
            .show(ui);
        SelectField::single("Clearable", value)
            .options([PickerOption::new("Fig", "Fig")])
            .width(230.0)
            .full_width(true)
            .clearable(true)
            .show(ui);
    });
    harness.run();
    let alone = harness.rect_of(Role::ComboBox, "Fruit");
    assert!((alone.width() - 230.0).abs() < 0.01, "{alone:?}");
    let beside = harness.rect_of(Role::ComboBox, "Clearable");
    let clear = harness.rect_of(Role::Button, "Clear Clearable");
    assert!(beside.right() < clear.left(), "{beside:?} {clear:?}");
    assert!((clear.right() - alone.right()).abs() < 0.01, "{clear:?}");
}

#[test]
fn a_long_list_names_every_option_and_keys_reach_the_hidden_ones() {
    // RC-SELECT-FIELD-3.1, RC-SELECT-FIELD-3.3
    let options = numbered(60);
    let mut harness = single(move |select| select.filterable(false).options(options.clone()));
    harness.run();
    harness.focus(Role::ComboBox, "Fruit").run();
    harness.press(Key::ArrowDown).run();
    for _ in 0..3 {
        harness.step();
        assert_eq!(harness.query_all_by_role(Role::ListBoxOption).count(), 60);
    }
    // Opening highlights the first option; forty steps down reach the 41st.
    for _ in 0..40 {
        harness.press(Key::ArrowDown).run();
    }
    harness.press(Key::Enter).run();
    assert_eq!(harness.state().value.as_deref(), Some("o41"));
}

// RC-SELECT-FIELD-1.2: an id stored twice goes with one pick, and every write drops repeats.
#[test]
fn a_repeated_id_is_switched_off_at_once() {
    let mut harness = multiple(|select| select);
    harness.state_mut().values = ["apple", "pear", "apple", "pear"].map(str::to_owned).into();
    harness.run();
    open(&mut harness);
    harness.click(Role::ListBoxOption, "Apple").run();
    assert_eq!(harness.state().values, ["pear"]);
}

/// The option assistive technology reads as focused.
fn active_option(harness: &Harness<'_, Picks>) -> Option<String> {
    harness
        .query_all_by_role(Role::ListBoxOption)
        .find(egui_kittest::Node::is_focused)
        .and_then(|node| node.accesskit_node().label())
}

// RC-SELECT-FIELD-3.1: whichever has the keyboard, the trigger or the search box, names the
// highlighted option as its active one.
#[test]
fn the_highlighted_option_is_the_active_one() {
    for filterable in [false, true] {
        let mut harness = single(move |select| select.filterable(filterable));
        open(&mut harness);
        assert_eq!(active_option(&harness).as_deref(), Some("Apple"));
        harness.press(Key::ArrowDown).run();
        assert_eq!(active_option(&harness).as_deref(), Some("Apricot"));
        assert_eq!(filterable, !trigger_focused(&harness));
        harness.press(Key::Escape).run();
        assert_eq!(active_option(&harness), None);
        assert!(trigger_focused(&harness));
    }
}

// RC-SELECT-FIELD-3.1: Home and End go to the first and last option, Page Up and Page Down a
// list's height, with the search box focused too.
#[test]
fn home_end_and_page_keys_move_the_highlight() {
    let options = numbered(60);
    for filterable in [false, true] {
        let options = options.clone();
        let mut harness =
            single(move |select| select.filterable(filterable).options(options.clone()));
        open(&mut harness);
        let mut press = |key: Key| {
            harness.press(key).run();
            active_option(&harness)
                .and_then(|label| label.strip_prefix("Option ")?.parse::<usize>().ok())
                .unwrap_or_default()
        };
        assert_eq!(press(Key::End), 60);
        assert_eq!(press(Key::PageDown), 60);
        let page = 60 - press(Key::PageUp);
        assert!((5..=15).contains(&page), "a page of {page}");
        assert_eq!(press(Key::Home), 1);
        assert_eq!(press(Key::PageDown), 1 + page);
    }
}

fn inside_chips(select: SelectField<'_>) -> SelectField<'_> {
    select.chip_placement(rusty_components::ChipPlacement::Inside)
}

// RC-SELECT-FIELD-4.4: chips placed inside draw in the field's frame, before its chevron; by
// default they follow under it.
#[test]
fn chips_inside_the_frame() {
    let chip_row = |build: fn(SelectField<'_>) -> SelectField<'_>| {
        let mut harness = multiple(build);
        harness.state_mut().values = vec!["apple".to_owned()];
        harness.run();
        let field = harness.rect_of(Role::ComboBox, "Fruit");
        let chip = harness.rect_of_label("Remove Apple");
        (field, chip)
    };
    let (field, chip) = chip_row(inside_chips);
    assert!(
        field.y_range().contains(chip.center().y) && chip.right() < field.right() - 16.0,
        "the chip {chip:?} is not inside {field:?} before the chevron"
    );
    let (field, chip) = chip_row(|select| select);
    assert!(
        chip.top() >= field.bottom(),
        "the chip {chip:?} is not under {field:?}"
    );
}

fn with_paris_disabled() -> Vec<TreeNode> {
    vec![
        TreeNode::new("paris", "Paris").disabled(true),
        TreeNode::new("tokyo", "Tokyo"),
    ]
}

// RC-SELECT-FIELD-9.1: a tree choice reads its nodes' labels and disabled marks, and keeps the
// field's clear button.
#[test]
fn tree_choice_keeps_the_field_around_it() {
    let mut harness = tree_single(|select| select.tree(with_paris_disabled()).clearable(true));
    open(&mut harness);
    assert_eq!(tree_rows(&harness), ["Paris", "Tokyo"]);
    let paris = harness.get_by_role_and_label(Role::TreeItem, "Paris");
    assert!(paris.accesskit_node().is_disabled());
    press_row(&mut harness, "Paris");
    assert_eq!(harness.state().value, None);
    press_row(&mut harness, "Tokyo");
    assert_eq!(harness.state().value.as_deref(), Some("tokyo"));
    assert_eq!(trigger_text(&harness), "Tokyo");
    harness.click_label("Clear Fruit").run();
    assert_eq!(harness.state().value, None);
}

// RC-SELECT-FIELD-9.5: a chosen id that no node names reads as the id itself, in italics.
#[test]
fn an_unknown_tree_id_reads_as_itself_in_italics() {
    let mut harness = tree_single(|select| select);
    harness.state_mut().value = Some("atlantis".to_owned());
    harness.run();
    assert_eq!(trigger_text(&harness), "atlantis");
    let drawn = super::drawing::painted_text(&harness, "atlantis");
    assert!(
        drawn.format.italics,
        "the unknown id is not drawn in italics"
    );
}

// RC-SELECT-FIELD-3.5: a list whose options are all disabled shows them, and is not empty.
#[test]
fn a_list_of_disabled_options_is_not_empty() {
    let mut harness =
        single(|select| select.options([PickerOption::new("a", "Quince").disabled(true)]));
    open(&mut harness);
    assert!(harness.shows_label("Quince"));
    assert!(!harness.shows_label("No results"));
}

/// Where the rows of the open long list show: 320 pixels at most, under the search box.
fn list_rect(harness: &Harness<'_, Picks>) -> egui::Rect {
    let search = harness.rect_of_label("Filter Fruit");
    let trigger = harness.rect_of(Role::ComboBox, "Fruit");
    // The search box ends 6 pixels above the rows' own border.
    egui::Rect::from_x_y_ranges(
        trigger.x_range(),
        search.bottom()..=search.bottom() + 6.0 + 1.0 + 320.0,
    )
}

/// An open select of `count` options, every seventh with a description.
fn open_long(count: usize) -> Harness<'static, Picks> {
    let options: Vec<PickerEntry> = (1..=count)
        .map(|at| {
            let option = PickerOption::new(format!("o{at}"), format!("Option {at}"));
            let described = option.clone().description("In the other warehouse");
            if at % 7 == 0 { described } else { option }.into()
        })
        .collect();
    let mut harness = window_of(
        egui::vec2(600.0, 600.0),
        Picks::default(),
        move |ui, picks| {
            let response = SelectField::single("Fruit", &mut picks.value)
                .options_ref(&options)
                .show(ui);
            record(picks, &response);
        },
    );
    open(&mut harness);
    harness
}

// RC-SELECT-FIELD-3.7: past 100 rows only the options near the view exist; the keys and the search
// box reach the others, and the highlighted one is in view.
#[test]
fn a_long_list_draws_the_options_near_the_view() {
    let drawn =
        |harness: &Harness<'_, Picks>| harness.query_all_by_role(Role::ListBoxOption).count();
    let active_in_view = |harness: &Harness<'_, Picks>| {
        let list = list_rect(harness);
        let row = harness
            .query_all_by_role(Role::ListBoxOption)
            .find(egui_kittest::Node::is_focused)
            .expect("an active option");
        assert!(
            list.contains_rect(row.rect()),
            "{:?} outside {list:?}",
            row.rect()
        );
        row.accesskit_node().label().unwrap_or_default()
    };
    assert_eq!(drawn(&open_long(100)), 100);
    let mut harness = open_long(1_000);
    assert!(drawn(&harness) < 60, "{} options", drawn(&harness));
    for (key, option) in [
        (Key::End, "Option 1000"),
        (Key::ArrowUp, "Option 999"),
        (Key::Home, "Option 1"),
        (Key::ArrowDown, "Option 2"),
    ] {
        harness.press(key).run_steps(60);
        assert_eq!(active_in_view(&harness), option);
        assert!(drawn(&harness) < 60, "{} options", drawn(&harness));
    }
    for _ in 0..3 {
        harness.press(Key::PageDown).run_steps(60);
        active_in_view(&harness);
    }
    harness.event(egui::Event::Text("432".to_owned()));
    harness.run_steps(10);
    assert_eq!(active_in_view(&harness), "Option 432");
    harness.press(Key::Enter).run();
    assert_eq!(harness.state().value.as_deref(), Some("o432"));
}

// RC-SELECT-FIELD-3.7: the wheel brings in the options out of view, and leaves the ones it passed.
#[test]
fn the_wheel_brings_in_the_options_out_of_view() {
    let mut harness = open_long(1_000);
    let list = list_rect(&harness);
    harness.event(egui::Event::PointerMoved(list.center()));
    harness.run_steps(2);
    for _ in 0..20 {
        harness.event(wheel_event(egui::vec2(0.0, -200.0)));
        harness.run_steps(4);
    }
    harness.run_steps(60);
    assert!(!harness.shows_label("Option 3"));
    let shown = harness
        .query_all_by_role(Role::ListBoxOption)
        .filter(|row| list.contains_rect(row.rect()))
        .count();
    assert!(shown >= 5, "{shown} options in the view");
}

// RC-SELECT-FIELD-3.6: letters typed on the closed trigger add up, case and accents aside, and a
// space among them is one of them.
#[test]
fn letters_on_the_closed_trigger_add_up() {
    let mut harness = page_of(None, |ui, value: &mut Option<String>| {
        let options = [
            "Avocado", "Cherry", "Carrot", "Cabbage", "New beet", "New yam", "Évora",
        ]
        .map(|name| PickerOption::new(name, name));
        SelectField::single("Food", value).options(options).show(ui);
    });
    harness.run();
    harness.focus(Role::ComboBox, "Food").run();
    let mut type_all = |letters: &str| {
        for letter in letters.chars() {
            if letter == ' ' {
                harness.event(key_event(Key::Space, egui::Modifiers::NONE));
            }
            harness.event(egui::Event::Text(letter.to_string()));
            harness.step();
        }
        // The pause that ends a search.
        harness.run_steps(80);
        harness.state().clone().unwrap_or_default()
    };
    assert_eq!(type_all("c"), "Cherry");
    assert_eq!(
        type_all("ca"),
        "Carrot",
        "`ca` starts at the letter after Cherry"
    );
    assert_eq!(type_all("cab"), "Cabbage");
    assert_eq!(type_all("new y"), "New yam");
    assert_eq!(type_all("e"), "Évora");
}

// RC-SELECT-FIELD-8.2: the maximum holds in a tree too: a branch that would choose past it is
// refused whole, and one that fits is chosen.
#[test]
fn max_values_holds_for_a_branch() {
    for (most, fits) in [(1, false), (3, true)] {
        let mut harness =
            tree_multiple(move |select| select.max_values(most).selectable_branches(true));
        open(&mut harness);
        press_row(&mut harness, "Europe");
        // The first press opens the branch, the second chooses it.
        press_row(&mut harness, "Norway");
        press_row(&mut harness, "Norway");
        let values = &harness.state().values;
        assert_eq!(!values.is_empty(), fits, "at most {most}: {values:?}");
        assert_eq!(values.iter().any(|id| id == "bergen"), fits, "{values:?}");
    }
}

// RC-SELECT-FIELD-3.7: a list too long to draw whole opens with its chosen option in view and
// stays there, whatever the length of a frame and with egui's scroll animation on or off.
#[test]
fn a_long_list_opens_at_its_chosen_option() {
    for (step, animated) in [(1.0 / 60.0, false), (1.0 / 30.0, true), (0.1, true)] {
        for chosen in [20, 60, 150, 200, 239] {
            let options = numbered(240);
            let mut harness = Harness::builder()
                .with_size(egui::vec2(400.0, 500.0))
                .with_step_dt(step)
                .build_ui_state(
                    move |ui, value: &mut Option<String>| {
                        SelectField::single("Place", value)
                            .options_ref(&options)
                            .show(ui);
                    },
                    Some(format!("o{chosen}")),
                );
            if !animated {
                harness.ctx.all_styles_mut(|style| {
                    style.scroll_animation = egui::style::ScrollAnimation::none();
                });
            }
            harness.run();
            harness.click(Role::ComboBox, "Place");
            harness.run_steps(60);
            let search = harness.rect_of_label("Filter Place").bottom();
            let list = search..=search + 6.0 + 1.0 + 320.0;
            let label = format!("Option {chosen}");
            let row = harness.rect_of(Role::ListBoxOption, &label);
            assert!(
                list.contains(&row.top()) && list.contains(&row.bottom()),
                "{label} at {step} s a frame: {row:?} in {list:?}"
            );
        }
    }
}

// RC-COMBOBOX-2.1: the highlighted row alone has the hover fill, and the chosen
// option's label alone the accent ink.
#[test]
fn the_highlighted_and_the_chosen_row_stand_out() {
    let mut harness = single(|select| select);
    harness.state_mut().value = Some("banana".to_owned());
    harness.run();
    open(&mut harness);
    harness.press(Key::ArrowDown).run();
    let theme = rusty_components::Theme::of_ctx(&harness.ctx);
    let look = |name: &str| {
        let row = harness.rect_of(Role::ListBoxOption, name);
        let rects = crate::drawing::painted_rects(&harness.output().shapes);
        let filled = rects.iter().any(|rect| {
            rect.fill == theme.hover() && (rect.rect.center() - row.center()).length() < 1.0
        });
        let texts = crate::drawing::painted_texts(&harness);
        let label = texts
            .iter()
            .find(|text| text.text == name && row.intersects(text.rect));
        (filled, label.map(|label| label.color))
    };
    assert_eq!(look("Apple"), (false, Some(theme.text())));
    assert_eq!(look("Banana"), (false, Some(theme.accent_ink())), "chosen");
    assert_eq!(look("Cherry"), (true, Some(theme.text())), "highlighted");
}

const LONG: &str = "A very long name for a kind of apple that no list has room for";

/// The elided texts drawn, each with its right end.
fn cut_texts<S>(harness: &Harness<'_, S>) -> Vec<f32> {
    super::drawing::texts(&harness.output().shapes)
        .filter(|text| text.galley.elided)
        .map(|text| text.pos.x + text.galley.rect.right())
        .collect()
}

// RC-SELECT-FIELD-2.1, RC-SELECT-1.6: a chosen name too long for the field ends in an ellipsis before the
// arrow, and the pointer shows it whole.
#[test]
fn a_long_choice_ends_in_an_ellipsis() {
    let mut harness = window_of(
        egui::vec2(260.0, 400.0),
        Some("long".to_owned()),
        |ui, value: &mut Option<String>| {
            ui.set_max_width(180.0);
            let options = [PickerOption::new("long", LONG)];
            SelectField::single("Fruit", value)
                .options(options)
                .show(ui);
            let mut pick = 1;
            ui.add(
                rusty_components::Select::new(&mut pick, [(1, LONG)])
                    .label("Kind")
                    .width(180.0),
            );
        },
    );
    harness.run();
    let ends = cut_texts(&harness);
    assert_eq!(ends.len(), 2, "both are cut");
    for name in ["Fruit", "Kind"] {
        let field = harness.rect_of(Role::ComboBox, name);
        assert!(
            ends.iter().all(|end| *end <= field.right() - 22.0),
            "{ends:?} {field:?}"
        );
        harness.hover_at(field.center());
        harness.run_steps(8);
        let whole = harness.output().shapes.iter().any(|clipped| {
            matches!(&clipped.shape, egui::Shape::Text(text)
                if text.galley.text() == LONG && !text.galley.elided)
        });
        assert!(whole, "{name}");
        harness.hover_at(egui::pos2(250.0, 390.0));
        harness.run_steps(8);
    }
}

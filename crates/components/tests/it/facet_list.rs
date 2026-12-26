//! Behaviour of the facet list, driven through its accessibility tree.

use egui::{Role, accesskit::Toggled};
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};
use rusty_components::{FacetList, FacetOption, Form, list_facet_options, order_ticked};

use super::support::{Drive as _, names_of};

fn statuses() -> Vec<FacetOption> {
    vec![
        FacetOption::new("open", "Open").count(1284),
        FacetOption::new("review", "In review").count(96),
        FacetOption::new("done", "Done"),
        FacetOption::new("archived", "Archived")
            .count(0)
            .disabled(true),
    ]
}

fn many(count: usize) -> Vec<FacetOption> {
    (0..count)
        .map(|index| FacetOption::new(format!("v{index}"), format!("Value {index}")))
        .collect()
}

fn harness(
    options: Vec<FacetOption>,
    value: &[&str],
    configure: fn(FacetList<'_>) -> FacetList<'_>,
) -> Harness<'static, Vec<String>> {
    Harness::new_ui_state(
        move |ui, value: &mut Vec<String>| {
            let _ = configure(FacetList::new("facet", "Status", &options)).show(ui, value);
        },
        value.iter().map(|entry| (*entry).to_owned()).collect(),
    )
}

fn checkboxes(harness: &Harness<'_, Vec<String>>) -> Vec<String> {
    names_of(harness, Role::CheckBox)
}

// RC-FACET-LIST-1.1, RC-FACET-LIST-2.1: a heading names a group of checkboxes, each named with
// its formatted count; a disabled value cannot be ticked.
#[test]
fn heading_group_and_counted_names() {
    let mut harness = harness(statuses(), &[], |list| list);
    harness.run();
    harness.get_by_role_and_label(Role::Heading, "Status");
    harness.get_by_role_and_label(Role::Group, "Status");
    assert_eq!(
        checkboxes(&harness),
        ["Open, 1,284", "In review, 96", "Done", "Archived, 0"]
    );
    harness.click(Role::CheckBox, "Archived, 0").run();
    assert_eq!(harness.state(), &Vec::<String>::new());
}

// RC-FACET-LIST-1.2: ticks report the values in option order, after which unknown ticked values
// keep their place.
#[test]
fn ticks_follow_option_order() {
    let mut harness = harness(statuses(), &["gone"], |list| list);
    harness.run();
    harness.click(Role::CheckBox, "Done").run();
    harness.click(Role::CheckBox, "Open, 1,284").run();
    assert_eq!(*harness.state(), ["open", "done", "gone"]);
    assert_eq!(harness.toggled(Role::CheckBox, "Done"), Some(Toggled::True));
    let ticked = ["done".to_owned(), "x".to_owned(), "open".to_owned()];
    assert_eq!(order_ticked(&statuses(), &ticked), ["open", "done", "x"]);
}

// RC-FACET-LIST-1.4: past the limit the list folds behind "Show N more", which reveals the rest
// and then reads "Show less".
#[test]
fn fold_reveals_and_folds_again() {
    let mut harness = harness(many(8), &[], |list| list);
    harness.run();
    assert_eq!(checkboxes(&harness).len(), 5);
    let toggle = harness.get_by_role_and_label(Role::Button, "Show 3 more");
    assert_eq!(toggle.accesskit_node().data().is_expanded(), Some(false));
    toggle.click();
    harness.run();
    assert_eq!(checkboxes(&harness).len(), 8);
    harness.click(Role::Button, "Show less").run();
    assert_eq!(checkboxes(&harness).len(), 5);
}

// RC-FACET-LIST-1.3: more than ten values bring a search that matches labels ignoring case and
// composition, and reads "No results" when nothing matches.
#[test]
fn search_narrows_the_values() {
    let mut options = many(11);
    options.push(FacetOption::new("cafe", "Cafe\u{301} corner"));
    let mut harness = harness(options, &[], |list| list);
    harness.run();
    let search = harness.get_by_role_and_label(Role::SearchInput, "Filter Status");
    search.focus();
    harness.run();
    harness
        .type_in(Role::SearchInput, "Filter Status", "CAFÉ")
        .run();
    assert_eq!(checkboxes(&harness), ["Cafe\u{301} corner"]);
    harness
        .type_in(Role::SearchInput, "Filter Status", "zz")
        .run();
    harness.get_by_label("No results");
    let small = harness_small();
    assert!(small.query_by_role(Role::SearchInput).is_none());
}

fn harness_small() -> Harness<'static, Vec<String>> {
    let mut harness = harness(statuses(), &[], |list| list);
    harness.run();
    harness
}

// RC-FACET-LIST-1.5: ticked values come first in option order; the order is the frozen one.
#[test]
fn selected_first_orders_ticked_values() {
    let options = many(4);
    let first = ["v2".to_owned()];
    let page = list_facet_options(&options, "", Some(&first), 5, 0);
    let labels: Vec<&str> = page
        .shown
        .iter()
        .map(|option| option.label.as_str())
        .collect();
    assert_eq!(labels, ["Value 2", "Value 0", "Value 1", "Value 3"]);
    let mut harness = harness(options, &["v3"], |list| list.selected_first(true));
    harness.run();
    assert_eq!(checkboxes(&harness)[0], "Value 3");
    // Ticking while focus is inside moves nothing under the reader.
    harness.click(Role::CheckBox, "Value 1").run();
    assert_eq!(
        checkboxes(&harness),
        ["Value 3", "Value 0", "Value 1", "Value 2"]
    );
    assert_eq!(*harness.state(), ["v1", "v3"]);
}

// RC-FACET-LIST-1.3, RC-FACET-LIST-1.4: a query shows a page of 100 matches, more behind the fold.
#[test]
fn query_pages_by_hundred() {
    let options = many(250);
    let page = list_facet_options(&options, "value", None, 5, 0);
    assert_eq!(
        (page.shown.len(), page.hidden, page.next, page.matches),
        (100, 150, 100, 250)
    );
    let page = list_facet_options(&options, "", None, 5, 2);
    assert_eq!((page.shown.len(), page.next), (205, 45));
}

// RC-FORM-1.9, RC-FACET-LIST-1.2: Enter on a value submits its form and ticks nothing; Space ticks.
#[test]
fn enter_on_a_value_submits_the_form() {
    let options = statuses();
    let mut harness = Harness::new_ui_state(
        move |ui, (value, submitted): &mut (Vec<String>, u32)| {
            let form = Form::new("filters").show(ui, |ui, _| {
                let _ = FacetList::new("facet", "Status", &options).show(ui, value);
            });
            *submitted += u32::from(form.submitted);
        },
        (Vec::new(), 0),
    );
    harness.run();
    harness.focus(Role::CheckBox, "Done").run();
    harness.press(egui::Key::Enter).run();
    assert_eq!(harness.state(), &(Vec::new(), 1));
    harness.press(egui::Key::Space).run();
    assert_eq!(harness.state(), &(vec!["done".to_owned()], 1));
}

// RC-FOCUS-1.4, RC-FACET-LIST-1.1: holding Space ticks a value once.
#[test]
fn a_held_space_ticks_a_value_once() {
    let mut harness = harness_small();
    harness.focus(Role::CheckBox, "Done").run();
    for repeat in [false, true] {
        harness.event(egui::Event::Key {
            key: egui::Key::Space,
            physical_key: None,
            pressed: true,
            repeat,
            modifiers: egui::Modifiers::NONE,
        });
        harness.run();
    }
    assert_eq!(*harness.state(), ["done"]);
}

// RC-FACET-LIST-1.3: the search finds every word, in any order, without accents; one without words
// narrows nothing.
#[test]
fn search_finds_every_word_without_accents() {
    let options: Vec<FacetOption> = ["Café", "New York", "Saint-Étienne"]
        .map(|label| FacetOption::new(label, label))
        .to_vec();
    let found = |query: &str| -> Vec<String> {
        let page = list_facet_options(&options, query, None, 5, 0);
        page.shown
            .iter()
            .map(|option| option.label.clone())
            .collect()
    };
    assert_eq!(found("cafe"), ["Café"]);
    assert_eq!(found("york new"), ["New York"]);
    assert_eq!(found("new  york"), ["New York"]);
    assert_eq!(found("saint etienne"), ["Saint-Étienne"]);
    assert_eq!(found("york paris"), [""; 0]);
    assert_eq!(found(" - ").len(), 3);
}

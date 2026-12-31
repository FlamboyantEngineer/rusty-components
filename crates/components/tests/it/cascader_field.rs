//! Behaviour of the cascader field, driven through its accessibility tree by role and label, with
//! keys and clicks as a user would.

use egui::{Key, Role};
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};
use rusty_components::{CascaderField, CascaderOption};

use super::support::{Drive as _, page_of};

struct State {
    value: Option<Vec<String>>,
    options: Vec<CascaderOption>,
    changes: usize,
    open: bool,
    loads: Vec<Vec<String>>,
}

fn options() -> Vec<CascaderOption> {
    vec![
        CascaderOption::new("north", "North").children([
            CascaderOption::new("lakes", "Lakes").children([
                CascaderOption::new("mere", "Mere"),
                CascaderOption::new("fell", "Fellside").disabled(true),
                CascaderOption::new("tarn", "Tarn End"),
            ]),
            CascaderOption::new("moor", "Moor"),
        ]),
        CascaderOption::new("south", "South").children([CascaderOption::new("coast", "Coast")
            .children([CascaderOption::new("harbour", "Pine Harbour")])]),
        CascaderOption::new("west", "West").disabled(true),
        CascaderOption::new("islands", "Islands").has_children(true),
    ]
}

fn field(
    value: Option<&[&str]>,
    build: impl Fn(CascaderField<'_>) -> CascaderField<'_> + 'static,
) -> Harness<'static, State> {
    page_of(
        State {
            value: value.map(|path| path.iter().map(|id| (*id).to_owned()).collect()),
            options: options(),
            changes: 0,
            open: false,
            loads: Vec::new(),
        },
        move |ui, state| {
            let response =
                build(CascaderField::new("Place", &mut state.value).options(&state.options))
                    .show(ui);
            state.changes += usize::from(response.changed);
            state.open = response.open;
            state.loads.extend(response.load_requested);
        },
    )
}

fn path<'h>(harness: &'h Harness<'_, State>) -> Option<Vec<&'h str>> {
    harness
        .state()
        .value
        .as_ref()
        .map(|path| path.iter().map(String::as_str).collect())
}

fn open(harness: &mut Harness<'_, State>) {
    harness.click(Role::Button, "Place").run();
    harness.run();
}

fn focused(harness: &Harness<'_, State>, name: &str) -> bool {
    harness.has_focus(Role::ListBoxOption, name)
}

fn press(harness: &mut Harness<'_, State>, key: Key) {
    harness.press(key).run();
    harness.run();
}

/// RC-CASCADER-FIELD-1.1: the trigger shows the path, an unknown id as itself, or the
/// placeholder.
#[test]
fn trigger_shows_the_path() {
    let value =
        |harness: &Harness<'_, State>| harness.value_of(Role::Button, "Place").unwrap_or_default();
    let harness = field(Some(&["south", "coast", "harbour"]), |field| field);
    assert_eq!(value(&harness), "South / Coast / Pine Harbour");
    let harness = field(Some(&["north", "gone"]), |field| field);
    assert_eq!(value(&harness), "North / gone");
    let harness = field(None, |field| field);
    assert_eq!(value(&harness), "Select an option");
}

/// RC-CASCADER-FIELD-2.1: opening starts at the chosen value, with each level a listbox named by
/// its parent, and focus on the leaf.
#[test]
fn opens_at_the_chosen_value() {
    let mut harness = field(Some(&["north", "lakes", "tarn"]), |field| field);
    open(&mut harness);
    assert!(harness.state().open);
    harness.get_by_role_and_label(Role::Dialog, "Place");
    harness.get_by_role_and_label(Role::ListBox, "Place");
    harness.get_by_role_and_label(Role::ListBox, "North");
    harness.get_by_role_and_label(Role::ListBox, "Lakes");
    assert!(focused(&harness, "Tarn End"));
    let north = harness.get_by_role_and_label(Role::ListBoxOption, "North");
    assert_eq!(north.accesskit_node().is_selected(), Some(true));
    assert_eq!(
        north.accesskit_node().description().as_deref(),
        Some("Opens more options")
    );
}

/// RC-CASCADER-FIELD-1.2, RC-CASCADER-FIELD-2.1, RC-CASCADER-FIELD-3.1.
/// A stored path still displays its labels but never opens or loads a disabled branch.
#[test]
fn disabled_branches_in_a_saved_path_stay_closed() {
    for (branch, leaf, label, fallback) in [
        ("north", "moor", "North / Moor", "South"),
        ("islands", "outer", "Islands / outer", "North"),
    ] {
        let mut harness = field(Some(&[branch, leaf]), |field| field);
        for option in &mut harness.state_mut().options {
            option.disabled |= option.id == branch;
        }
        open(&mut harness);
        assert_eq!(
            harness.value_of(Role::Button, "Place").as_deref(),
            Some(label)
        );
        assert!(focused(&harness, fallback));
        assert_eq!(harness.query_all_by_role(Role::ListBox).count(), 1);
        assert_eq!(harness.state().loads.len(), 0);
        assert_eq!(path(&harness), Some(vec![branch, leaf]));
        assert_eq!(harness.state().changes, 0);
    }
}

/// RC-CASCADER-FIELD-1.2, 2.1: an option or a parent disabled while the panels are open
/// hands the keyboard back to an enabled option without committing a different path.
#[test]
fn disabling_the_focused_path_keeps_the_keys_working() {
    let mut h = field(Some(&["north", "lakes", "tarn"]), |field| field);
    open(&mut h);
    assert!(focused(&h, "Tarn End"));
    let north = &mut h.state_mut().options[0];
    let lakes = &mut north.children.as_mut().expect("towns")[0];
    lakes.children.as_mut().expect("lakes")[2].disabled = true;
    h.run_steps(3);
    assert!(focused(&h, "Lakes"));
    press(&mut h, Key::ArrowRight);
    assert!(focused(&h, "Mere"));

    h.state_mut().options[0].disabled = true;
    h.run_steps(3);
    assert_eq!(h.query_all_by_role(Role::ListBox).count(), 1);
    assert!(focused(&h, "South"));
    press(&mut h, Key::ArrowDown);
    assert!(focused(&h, "Islands"));
    assert_eq!(path(&h), Some(vec!["north", "lakes", "tarn"]));
    assert_eq!(h.state().changes, 0);
    assert_eq!(h.state().loads.len(), 0);
}

/// RC-CASCADER-FIELD-2.1: Up and Down skip disabled options, Right opens a branch and moves into
/// it, Left goes back, typing moves to a match, Escape closes.
#[test]
fn keys_move_through_the_levels() {
    let mut harness = field(None, |field| field);
    open(&mut harness);
    assert!(focused(&harness, "North"));
    press(&mut harness, Key::ArrowDown);
    assert!(focused(&harness, "South"));
    press(&mut harness, Key::ArrowDown);
    // West is disabled.
    assert!(focused(&harness, "Islands"));
    press(&mut harness, Key::Home);
    assert!(focused(&harness, "North"));
    press(&mut harness, Key::ArrowRight);
    assert!(focused(&harness, "Lakes"));
    press(&mut harness, Key::ArrowRight);
    assert!(focused(&harness, "Mere"));
    press(&mut harness, Key::ArrowDown);
    assert!(focused(&harness, "Tarn End"));
    press(&mut harness, Key::ArrowLeft);
    assert!(focused(&harness, "Lakes"));
    harness.type_in(Role::ListBoxOption, "Lakes", "m").run();
    harness.run();
    assert!(focused(&harness, "Moor"));
    press(&mut harness, Key::Escape);
    assert!(!harness.state().open);
    assert!(harness.has_focus(Role::Button, "Place"));
}

/// RC-CASCADER-FIELD-2.2: a press on a branch opens its level; a press on a leaf chooses the
/// path, closes and returns focus to the trigger.
#[test]
fn choosing_a_leaf() {
    let mut harness = field(None, |field| field);
    open(&mut harness);
    harness.click(Role::ListBoxOption, "South").run();
    harness.click(Role::ListBoxOption, "Coast").run();
    harness.click(Role::ListBoxOption, "Pine Harbour").run();
    harness.run();
    assert_eq!(path(&harness), Some(vec!["south", "coast", "harbour"]));
    assert_eq!(harness.state().changes, 1);
    assert!(!harness.state().open);
    assert!(harness.has_focus(Role::Button, "Place"));
}

/// RC-CASCADER-FIELD-1.3: Delete clears an optional value; a required field keeps it.
#[test]
fn clears_an_optional_value() {
    let mut harness = field(Some(&["north", "moor"]), |field| field);
    harness.focus(Role::Button, "Place").run();
    press(&mut harness, Key::Delete);
    assert_eq!(path(&harness), None);
    assert_eq!(harness.state().changes, 1);
    let mut harness = field(Some(&["north", "moor"]), |field| field.required(true));
    harness.focus(Role::Button, "Place").run();
    press(&mut harness, Key::Backspace);
    assert_eq!(path(&harness), Some(vec!["north", "moor"]));
}

/// RC-CASCADER-FIELD-1.1: a read-only field's trigger stays focusable but opens nothing.
#[test]
fn read_only_opens_nothing() {
    let mut harness = field(Some(&["north", "moor"]), |field| field.read_only(true));
    open(&mut harness);
    assert!(!harness.state().open);
}

/// RC-CASCADER-FIELD-3.1: a branch with children to load asks once per opening, shows Loading
/// with focus waiting on it, moves focus in once they arrive, and offers Retry after a failure.
#[test]
fn loads_children() {
    let mut harness = field(None, |field| field);
    open(&mut harness);
    press(&mut harness, Key::End);
    assert!(focused(&harness, "Islands"));
    press(&mut harness, Key::ArrowRight);
    assert_eq!(harness.state().loads, vec![vec!["islands".to_owned()]]);
    harness.get_by_role_and_label(Role::Status, "Loading");
    assert!(focused(&harness, "Islands"));
    harness.state_mut().options[3].load_failed = true;
    harness.run();
    harness.get_by_role_and_label(Role::Status, "Could not load these options");
    harness.click(Role::Button, "Retry").run();
    assert_eq!(harness.state().loads.len(), 2);
    let islands = &mut harness.state_mut().options[3];
    islands.load_failed = false;
    islands.children = Some(vec![CascaderOption::new("outer", "Outer isles")]);
    harness.run();
    harness.run();
    harness.get_by_role_and_label(Role::ListBox, "Islands");
    harness.get_by_role_and_label(Role::ListBoxOption, "Outer isles");
}

// RC-CASCADER-FIELD-2.1: a space typed inside a search is part of it.
#[test]
fn a_space_in_a_search_is_part_of_it() {
    let mut harness = field(None, |field| field);
    harness.state_mut().options = vec![
        CascaderOption::new("apples", "Apples"),
        CascaderOption::new("nj", "New Jersey"),
        CascaderOption::new("ny", "New York"),
    ];
    open(&mut harness);
    for c in "new y".chars() {
        if c == ' ' {
            harness.key_down(Key::Space);
        }
        harness.event(egui::Event::Text(c.to_string()));
        harness.run_steps(2);
    }
    assert_eq!(path(&harness), None);
    assert!(focused(&harness, "New York"));
}

/// RC-CASCADER-FIELD-3.1: a branch that is loading, or whose load failed, holds neither the keys
/// nor the pointer, also when it is on the way to the chosen value.
#[test]
fn a_waiting_branch_lets_go() {
    for (value, failed) in [
        (None, false),
        (None, true),
        (Some(&["islands", "outer"][..]), false),
        (Some(&["islands", "outer"][..]), true),
    ] {
        let mut harness = field(value, |field| field);
        harness.state_mut().options[3].load_failed = failed;
        open(&mut harness);
        if value.is_none() {
            press(&mut harness, Key::End);
            press(&mut harness, Key::ArrowRight);
        }
        assert!(focused(&harness, "Islands"), "{value:?} {failed}");
        press(&mut harness, Key::ArrowUp);
        assert!(focused(&harness, "South"), "{value:?} {failed}");
        harness.click(Role::ListBoxOption, "North").run();
        harness.run();
        harness.get_by_role_and_label(Role::ListBox, "North");
        // The children arriving later do not pull the reader back.
        let islands = &mut harness.state_mut().options[3];
        islands.load_failed = false;
        islands.children = Some(vec![CascaderOption::new("outer", "Outer isles")]);
        harness.run();
        harness.run();
        harness.get_by_role_and_label(Role::ListBox, "North");
        assert!(focused(&harness, "North"), "{value:?} {failed}");
    }
}

/// RC-CASCADER-FIELD-3.1: Tab reaches Retry after a failed load, and Retry waits again: focus
/// moves into the level once it loads.
#[test]
fn retry_is_reached_with_tab() {
    let mut harness = field(None, |field| field);
    harness.state_mut().options[3].load_failed = true;
    open(&mut harness);
    press(&mut harness, Key::End);
    press(&mut harness, Key::ArrowRight);
    press(&mut harness, Key::Tab);
    assert!(harness.has_focus(Role::Button, "Retry"));
    press(&mut harness, Key::Enter);
    let islands = &mut harness.state_mut().options[3];
    islands.load_failed = false;
    islands.children = Some(vec![CascaderOption::new("outer", "Outer isles")]);
    harness.run();
    harness.run();
    assert!(focused(&harness, "Outer isles"));
}

/// RC-CASCADER-FIELD-1.2: ids are compared within their level; a disabled option is marked and
/// never chosen; an option shows its icon, label and description, and a branch its forward glyph
/// and "Opens more options" outside its name.
#[test]
fn rc_cascader_field_1_2_options_within_their_level() {
    let mut harness = field(Some(&["a", "a"]), |field| field);
    harness.state_mut().options = vec![
        CascaderOption::new("a", "Upper")
            .icon(rusty_components::Glyph::Folder)
            .description("The first level")
            .children([
                CascaderOption::new("a", "Lower"),
                CascaderOption::new("b", "Closed").disabled(true),
            ]),
    ];
    harness.run();
    assert_eq!(
        harness.value_of(Role::Button, "Place").as_deref(),
        Some("Upper / Lower"),
        "the same id at two levels"
    );
    open(&mut harness);
    assert!(
        focused(&harness, "Lower"),
        "opens at the leaf of the second level"
    );
    let upper = harness.get_by_role_and_label(Role::ListBoxOption, "Upper");
    assert_eq!(
        upper.accesskit_node().description().as_deref(),
        Some("The first level. Opens more options"),
        "its description, then the branch's"
    );
    assert_eq!(
        upper.accesskit_node().label().as_deref(),
        Some("Upper"),
        "outside its name"
    );
    let painted: Vec<String> = crate::drawing::painted_texts(&harness)
        .into_iter()
        .map(|text| text.text)
        .collect();
    assert!(
        painted.iter().any(|text| text == "The first level"),
        "{painted:?}"
    );
    let theme = rusty_theme::Theme::of_ctx(&harness.ctx);
    let rect = upper.rect();
    let ink: Vec<egui::Pos2> = [theme.muted(), theme.text()]
        .into_iter()
        .flat_map(|color| crate::drawing::points_in(&harness.output().shapes, color))
        .filter(|point| rect.contains(*point))
        .collect();
    assert!(
        ink.iter().any(|point| point.x < rect.left() + 30.0),
        "the icon at the start"
    );
    assert!(
        ink.iter().any(|point| point.x > rect.right() - 30.0),
        "the forward glyph at the end"
    );
    let closed = harness.get_by_role_and_label(Role::ListBoxOption, "Closed");
    assert!(closed.accesskit_node().is_disabled(), "marked disabled");
    closed.click();
    harness.run();
    harness.run();
    assert_eq!(harness.state().changes, 0, "never chosen");
    harness.focus(Role::ListBoxOption, "Lower").run();
    press(&mut harness, Key::ArrowDown);
    assert!(!focused(&harness, "Closed"), "the arrows skip it");
}

/// RC-CASCADER-FIELD-2.3: a level of more than 100 options draws those in view, and the keys reach
/// every one.
#[test]
fn a_long_level_draws_the_options_in_view() {
    let mut harness = field(None, |field| field);
    harness.state_mut().options = (0..150)
        .map(|n| CascaderOption::new(format!("o{n}"), format!("Option {n}")))
        .collect();
    harness.run();
    open(&mut harness);
    assert!(focused(&harness, "Option 0"));
    let drawn = |harness: &Harness<'_, State>| {
        harness
            .get_all_by_role(Role::ListBoxOption)
            .map(|option| option.accesskit_node().label().unwrap_or_default())
            .collect::<Vec<_>>()
    };
    assert!((9..20).contains(&drawn(&harness).len()));
    press(&mut harness, Key::End);
    harness.run();
    assert!(focused(&harness, "Option 149"));
    let last = drawn(&harness);
    assert!((9..20).contains(&last.len()), "{last:?}");
    assert!(!last.contains(&"Option 100".to_owned()), "{last:?}");
    press(&mut harness, Key::Enter);
    assert_eq!(path(&harness), Some(vec!["o149"]));
}

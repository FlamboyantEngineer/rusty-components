//! Behaviour of the settings view and dialog, driven through the accessibility tree as a user
//! would.

use egui::{Response, Role, Ui, pos2, vec2};
use egui_kittest::{Harness, HarnessBuilder, kittest::Queryable as _};
use rusty_components::{
    Button, Input, SelectField, SettingsApplyMode, SettingsDialog, SettingsDialogResponse,
    SettingsDialogState, SettingsError, SettingsItem, SettingsPage, SettingsPane, SettingsSection,
    SettingsView, SettingsViewState, Switch,
};

use super::support::{Drive as _, primary, wheel_event, window, window_of};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Values {
    wifi: bool,
    bluetooth: bool,
    motion: bool,
}

fn sections() -> Vec<SettingsSection> {
    vec![
        SettingsSection::new("network", "Network")
            .description("Connections to other devices.")
            .settings(vec![
                SettingsItem::new("wifi", "Wi-Fi").keywords(["wireless"]),
                SettingsItem::new("bluetooth", "Bluetooth")
                    .description("Nearby accessories.")
                    .group("Radios"),
            ]),
        SettingsSection::new("device", "Device")
            .category("Hardware")
            .children(vec![SettingsSection::new("display", "Display").settings(
                vec![SettingsItem::new("motion", "Reduce motion").description("Fewer animations")],
            )]),
        SettingsSection::new("about", "About")
            .category("Hardware")
            .custom_page(true)
            .settings(vec![SettingsItem::new("name", "Device name").wide(true)]),
    ]
}

fn control(ui: &mut Ui, setting: &SettingsItem, values: &mut Values) -> Response {
    match setting.id.as_str() {
        "wifi" => ui.add(Switch::new(&mut values.wifi, "")),
        "bluetooth" => ui.add(Switch::new(&mut values.bluetooth, "")),
        "motion" => ui.add(Switch::new(&mut values.motion, "")),
        _ => ui.add(Button::new("Rename")),
    }
}

fn page(page: &mut SettingsPage<'_, '_, Values>) {
    page.ui().label("Built in a custom layout.");
    assert!(page.setting("name"), "a known setting is drawn");
    assert!(!page.setting("missing"), "an unknown setting is not");
}

#[derive(Default)]
struct ViewLab {
    sections: Vec<SettingsSection>,
    state: SettingsViewState,
    values: Values,
    changes: Vec<String>,
}

fn view_harness(width: f32, setup: impl FnOnce(&mut ViewLab)) -> Harness<'static, ViewLab> {
    let mut lab = ViewLab {
        sections: sections(),
        ..ViewLab::default()
    };
    setup(&mut lab);
    let mut harness = window_of(vec2(width, 520.0), lab, |ui, lab: &mut ViewLab| {
        let response = SettingsView::new("settings", &lab.sections)
            .label("Preferences")
            .show_with_pages(ui, &mut lab.state, &mut lab.values, control, page);
        lab.changes.extend(response.changed);
    });
    harness.run();
    harness
}

// RC-SETTINGS-DIALOG-1.1, 1.2: the search box, the named tree and the first page; a section
// without a page opens its first descendant's.
#[test]
fn tree_opens_pages_and_branches_stand_for_their_first_page() {
    let mut harness = view_harness(800.0, |_| {});
    harness.get_by_role_and_label(Role::SearchInput, "Search settings");
    harness.get_by_role_and_label(Role::Tree, "Preferences");
    harness.get_by_role_and_label(Role::Heading, "Network");
    // RC-FOCUS-2.2: the view, its tree and its groups tell their place.
    super::assistive::assert_placed(
        &harness,
        &[Role::Region, Role::Navigation, Role::Tree, Role::Group],
    );
    harness.get_by_label("Connections to other devices.");
    harness.get_by_role_and_label(Role::TreeItem, "Display");
    harness.get_by_label("Hardware");
    harness.click(Role::TreeItem, "Device").run();
    harness.get_by_role_and_label(Role::Heading, "Display");
    assert_eq!(harness.state().state.current.as_deref(), Some("display"));
}

// RC-SETTINGS-DIALOG-1.3, 3.1: rows show the label, description and control, grouped; a change
// reaches the values and names its setting, and a control that names nothing takes the label.
#[test]
fn rows_carry_their_controls_and_report_changes() {
    let mut harness = view_harness(800.0, |_| {});
    harness.get_by_label("Nearby accessories.");
    harness.get_by_role_and_label(Role::Group, "Radios");
    harness.click(Role::Switch, "Bluetooth").run();
    assert!(harness.state().values.bluetooth);
    assert_eq!(harness.state().changes, ["bluetooth"]);
}

// RC-SETTINGS-DIALOG-1.4: a custom page draws its own content and its settings as default rows.
#[test]
fn custom_page_mixes_its_content_with_rows() {
    let mut harness = view_harness(800.0, |lab| {
        lab.state.open(&lab.sections, "about");
    });
    harness.get_by_role_and_label(Role::Heading, "About");
    harness.get_by_label("Built in a custom layout.");
    harness.get_by_label("Device name");
    harness.click(Role::Button, "Rename").run();
}

// RC-SETTINGS-DIALOG-2.1, 2.2: a query lists matching rows of every page under their section
// path, with live controls, and narrows the tree; a tree row empties the query.
#[test]
fn search_lists_matching_rows_of_every_page() {
    let mut harness = view_harness(800.0, |lab| lab.state.query = "motion".to_owned());
    harness.get_by_role_and_label(Role::Group, "Search results");
    harness.get_by_role_and_label(Role::Group, "Device › Display");
    assert!(!harness.shows(Role::TreeItem, "Network"));
    harness.click(Role::Switch, "Reduce motion").run();
    assert!(harness.state().values.motion);
    harness.click(Role::TreeItem, "Display").run();
    assert_eq!(harness.state().state.query, "");
    harness.get_by_role_and_label(Role::Heading, "Display");
}

// RC-SETTINGS-DIALOG-2.2: a query nothing matches says so, leaves out the tree and offers to
// clear the search.
#[test]
fn no_match_offers_to_clear_the_search() {
    let mut harness = view_harness(800.0, |lab| lab.state.query = "quince".to_owned());
    assert!(
        harness
            .query_all_by_label("No settings match “quince”.")
            .next()
            .is_some()
    );
    assert!(harness.query_by_role(Role::Tree).is_none());
    // The search box's own clear button comes first; the notice's is the last.
    harness
        .get_all_by_role_and_label(Role::Button, "Clear search")
        .last()
        .expect("the notice offers Clear search")
        .click();
    harness.run();
    assert_eq!(harness.state().state.query, "");
    harness.get_by_role_and_label(Role::Heading, "Network");
}

// RC-SETTINGS-DIALOG-5.1: a narrow view shows the tree, then the page with Back, which returns.
#[test]
fn narrow_view_shows_one_part_at_a_time() {
    let mut harness = view_harness(340.0, |_| {});
    assert!(!harness.shows(Role::Heading, "Network"));
    harness.click(Role::TreeItem, "Network").run();
    assert_eq!(harness.state().state.pane, SettingsPane::Page);
    assert!(harness.query_by_role(Role::Tree).is_none());
    harness.get_by_role_and_label(Role::Heading, "Network");
    harness.click(Role::Button, "Back").run();
    assert_eq!(harness.state().state.pane, SettingsPane::Nav);
    harness.get_by_role_and_label(Role::Tree, "Preferences");
    let wide = view_harness(800.0, |_| {});
    assert!(!wide.shows(Role::Button, "Back"));
}

#[derive(Default)]
struct DialogLab {
    sections: Vec<SettingsSection>,
    state: SettingsDialogState<Values>,
    values: Values,
    saves: usize,
    closes: usize,
    refusals: Vec<SettingsError>,
}

/// The dialog `draw` shows for `sections`, open in a window of `builder`.
fn opened(
    builder: HarnessBuilder<DialogLab>,
    sections: Vec<SettingsSection>,
    mut draw: impl FnMut(&mut Ui, &mut DialogLab) -> SettingsDialogResponse + 'static,
) -> Harness<'static, DialogLab> {
    let mut lab = DialogLab {
        sections,
        ..DialogLab::default()
    };
    lab.state.open = true;
    let page = move |ui: &mut Ui, lab: &mut DialogLab| {
        let response = draw(ui, lab);
        lab.saves += usize::from(response.saved);
        lab.closes += usize::from(response.closed);
        lab.refusals.extend(response.refused);
    };
    let mut harness = builder.build_ui_state(page, lab);
    harness.run();
    harness
}

fn roomy() -> HarnessBuilder<DialogLab> {
    let size = vec2(1000.0, 760.0);
    Harness::builder().with_size(size).with_max_steps(12)
}

fn dialog_harness(mode: SettingsApplyMode) -> Harness<'static, DialogLab> {
    opened(roomy(), sections(), move |ui, lab| {
        SettingsDialog::new(("dialog", mode == SettingsApplyMode::Save), &lab.sections)
            .apply_mode(mode)
            .show(ui.ctx(), &mut lab.state, &mut lab.values, control)
    })
}

// RC-SETTINGS-DIALOG-4.1: a titled dialog with a close button and no footer; changes apply at
// once.
#[test]
fn dialog_applies_changes_at_once() {
    let mut harness = dialog_harness(SettingsApplyMode::Immediate);
    harness.get_by_role_and_label(Role::Dialog, "Settings");
    assert!(!harness.shows(Role::Button, "Save"));
    harness.click(Role::Switch, "Wi-Fi").run();
    assert!(harness.state().values.wifi);
    harness.click(Role::Button, "Close").run();
    assert!(!harness.state().state.open);
    assert_eq!(harness.state().closes, 1);
}

// RC-SETTINGS-DIALOG-4.2: controls edit a draft; Save writes it and closes.
#[test]
fn save_mode_writes_the_draft_on_save() {
    let mut harness = dialog_harness(SettingsApplyMode::Save);
    assert!(!harness.shows(Role::Button, "Close"));
    harness.click(Role::Switch, "Wi-Fi").run();
    assert!(!harness.state().values.wifi, "the values wait for Save");
    assert_eq!(
        harness.state().state.draft().map(|draft| draft.wifi),
        Some(true)
    );
    harness.click(Role::Button, "Save").run();
    assert!(harness.state().values.wifi);
    assert_eq!(harness.state().saves, 1);
    assert!(!harness.state().state.open);
}

// RC-SETTINGS-DIALOG-4.2: Cancel with a changed draft asks; Stay keeps the draft, Discard drops
// it and closes.
#[test]
fn save_mode_asks_before_dropping_changes() {
    let mut harness = dialog_harness(SettingsApplyMode::Save);
    harness.click(Role::Switch, "Wi-Fi").run();
    harness.click(Role::Button, "Cancel").run();
    assert!(harness.state().state.open);
    harness.get_by_role_and_label(Role::AlertDialog, "Unsaved changes");
    harness.click(Role::Button, "Stay").run();
    assert!(harness.state().state.open);
    assert_eq!(
        harness.state().state.draft().map(|draft| draft.wifi),
        Some(true)
    );
    harness.click(Role::Button, "Cancel").run();
    harness.click(Role::Button, "Discard").run();
    assert!(!harness.state().state.open);
    assert!(!harness.state().values.wifi);
    assert!(harness.state().state.draft().is_none());
}

/// Two sections of 30 settings each.
fn long_sections() -> Vec<SettingsSection> {
    let page = |key: usize| {
        let settings = (0..30)
            .map(|n| SettingsItem::new(format!("{key}-{n}"), format!("Setting {key}-{n}")))
            .collect();
        SettingsSection::new(format!("s{key}"), format!("Section {key}")).settings(settings)
    };
    vec![page(0), page(1)]
}

/// Turns the wheel over the page, right of the tree.
fn scroll_page(harness: &mut Harness<'_, ViewLab>) {
    harness.hover_at(pos2(600.0, 300.0));
    harness.run();
    harness.event(wheel_event(vec2(0.0, -600.0)));
    harness.run();
}

/// Asserts that the setting labelled `label` stands in the upper half of the view.
fn assert_near_the_top(harness: &Harness<'_, ViewLab>, label: &str) {
    let top = harness.rect_of_label(label).top();
    assert!((0.0..200.0).contains(&top), "{label} at {top}");
}

// RC-SETTINGS-DIALOG-1.2: another section, a search and the page after it each show from the top.
#[test]
fn a_page_and_a_search_show_from_their_top() {
    let mut harness = view_harness(800.0, |lab| lab.sections = long_sections());
    scroll_page(&mut harness);
    let scrolled = harness.query_by_label("Setting 0-0");
    assert!(scrolled.is_none_or(|row| row.rect().top() < 0.0));
    harness.state_mut().state.query = "Setting".to_owned();
    harness.run();
    assert_near_the_top(&harness, "Setting 0-0");
    scroll_page(&mut harness);
    harness.state_mut().state.query.clear();
    harness.run();
    assert_near_the_top(&harness, "Setting 0-0");
    scroll_page(&mut harness);
    for (section, first) in [
        ("Section 1", "Setting 1-0"),
        ("Section 0", "Setting 0-0"),
        ("Section 1", "Setting 1-0"),
    ] {
        harness.click(Role::TreeItem, section).run();
        assert_near_the_top(&harness, first);
        scroll_page(&mut harness);
    }
}

// RC-SETTINGS-DIALOG-5.1: opening a section in a narrow view hides the tree and its focused row:
// the page's heading takes focus, and Tab goes on into the page. Beside the page the tree keeps it.
#[test]
fn a_page_that_replaces_the_tree_takes_focus_on_its_heading() {
    for (width, role, label, next) in [
        (400.0, Role::Heading, "Network", Some("Wi-Fi")),
        (800.0, Role::TreeItem, "Network", None),
    ] {
        let mut harness = view_harness(width, |_| {});
        harness.focus(Role::TreeItem, "Network").run();
        harness.press(egui::Key::Enter).run();
        harness.run();
        assert!(harness.has_focus(role, label), "at {width}");
        if let Some(next) = next {
            harness.press(egui::Key::Tab).run();
            assert!(harness.has_focus(Role::Switch, next));
        }
    }
}

// RC-SETTINGS-DIALOG-1.2: the branches of sections that load later start open too, and those above
// a section the host makes current open; a branch the reader closed stays closed until then.
#[test]
fn branches_that_load_later_start_open() {
    let mut harness = view_harness(800.0, |lab| lab.sections.truncate(1));
    harness.state_mut().sections = sections();
    harness.run();
    harness.get_by_role_and_label(Role::TreeItem, "Display");
    harness.state_mut().state.tree.expanded.remove("device");
    harness.run();
    harness.run();
    assert!(
        !harness.shows(Role::TreeItem, "Display"),
        "the reader's closing stands"
    );
    harness.state_mut().state.current = Some("display".to_owned());
    harness.run();
    harness.get_by_role_and_label(Role::TreeItem, "Display");
}

// RC-SETTINGS-DIALOG-4.2: the dialog stays under the question, so Stay gives the keyboard back to
// the control that had it, each time.
#[test]
fn stay_returns_the_focus_to_the_control() {
    let sections =
        vec![SettingsSection::new("a", "Alpha").settings(vec![SettingsItem::new("n", "Name")])];
    let mut state = SettingsDialogState::<String>::default();
    state.open = true;
    let mut harness = window_of(
        vec2(1000.0, 760.0),
        (state, String::new()),
        move |ui, (state, value): &mut (SettingsDialogState<String>, String)| {
            SettingsDialog::new("stay", &sections)
                .apply_mode(SettingsApplyMode::Save)
                .show(ui.ctx(), state, value, |ui, _, value| {
                    ui.add(Input::new(value).label("Name"))
                });
        },
    );
    harness.run_steps(12);
    harness.focus(Role::TextInput, "Name").run_steps(4);
    harness.event(egui::Event::Text("x".to_owned()));
    harness.run_steps(4);
    for _ in 0..2 {
        harness.press(egui::Key::Escape).run_steps(12);
        assert!(harness.state().0.asking());
        harness.click(Role::Button, "Stay").run_steps(12);
        assert!(harness.state().0.open && !harness.state().0.asking());
        assert!(harness.has_focus(Role::TextInput, "Name"));
    }
    // Escape in the question answers it with Stay.
    harness.press(egui::Key::Escape).run_steps(12);
    harness.press(egui::Key::Escape).run_steps(12);
    assert!(harness.state().0.open && !harness.state().0.asking());
    assert!(harness.has_focus(Role::TextInput, "Name"));
}

// RC-SETTINGS-DIALOG-4.3: Bluetooth may not turn on with reduced motion; the refusal stays open
// on the Display page.
fn checked_harness() -> Harness<'static, DialogLab> {
    opened(roomy(), sections(), |ui, lab| {
        SettingsDialog::new("checked", &lab.sections)
            .apply_mode(SettingsApplyMode::Save)
            .validate(|draft: &mut Values| {
                if draft.bluetooth && draft.motion {
                    Err(SettingsError::new(
                        "display",
                        "Reduced motion needs Bluetooth off.",
                    ))
                } else {
                    Ok(())
                }
            })
            .show(ui.ctx(), &mut lab.state, &mut lab.values, control)
    })
}

// RC-SETTINGS-DIALOG-4.3: a refused Save keeps the dialog and its draft, opens the named section
// and shows the message there; changing a setting clears it and a valid Save writes the draft.
#[test]
fn a_refused_save_stays_on_the_named_section() {
    let mut harness = checked_harness();
    harness
        .get_by_role_and_label(Role::Switch, "Bluetooth")
        .click();
    harness.run();
    harness
        .get_by_role_and_label(Role::TreeItem, "Display")
        .click();
    harness.run();
    harness
        .get_by_role_and_label(Role::Switch, "Reduce motion")
        .click();
    harness.run();
    harness
        .get_by_role_and_label(Role::TreeItem, "Network")
        .click();
    harness.run();
    harness.state_mut().state.view.query = "network".to_owned();
    harness.run();
    harness.get_by_role_and_label(Role::Button, "Save").click();
    harness.run();
    assert!(
        harness.state().state.open,
        "a refused Save keeps the dialog"
    );
    assert_eq!(harness.state().saves, 0);
    assert_eq!(harness.state().values, Values::default());
    assert_eq!(
        harness.state().refusals,
        vec![SettingsError::new(
            "display",
            "Reduced motion needs Bluetooth off."
        )]
    );
    assert_eq!(
        harness.state().state.draft().map(|draft| draft.motion),
        Some(true),
        "the draft stays"
    );
    assert_eq!(
        harness.state().state.view.query,
        "",
        "the search that would hide the section is over"
    );
    harness.get_by_role_and_label(Role::Heading, "Display");
    harness.get_by_role_and_label(Role::Alert, "Reduced motion needs Bluetooth off.");
    harness
        .get_by_role_and_label(Role::Switch, "Reduce motion")
        .click();
    harness.run();
    assert!(
        harness
            .query_by_role_and_label(Role::Alert, "Reduced motion needs Bluetooth off.")
            .is_none(),
        "a change clears the refusal"
    );
    harness.get_by_role_and_label(Role::Button, "Save").click();
    harness.run();
    assert_eq!(harness.state().saves, 1);
    assert!(harness.state().values.bluetooth);
    assert!(!harness.state().state.open);
}

// RC-SETTINGS-DIALOG-3.1: two settings whose controls name nothing are two controls, beside their
// labels or under them.
#[test]
fn controls_without_a_name_of_their_own_stay_apart() {
    use rusty_components::{PickerOption, SelectField};
    for wide in [false, true] {
        let sections = vec![SettingsSection::new("place", "Place").settings(vec![
            SettingsItem::new("language", "Language").wide(wide),
            SettingsItem::new("region", "Region").wide(wide),
        ])];
        let mut state = SettingsViewState::default();
        let mut harness = window(vec2(800.0, 520.0), move |ui| {
            let _ = SettingsView::new("settings", &sections).show(
                ui,
                &mut state,
                &mut [None::<String>, None],
                |ui, setting, values| {
                    let place = usize::from(setting.id == "region");
                    SelectField::single("", &mut values[place])
                        .options(vec![PickerOption::new("a", "Alpha")])
                        .show(ui)
                        .response
                },
            );
        });
        harness.run();
        for name in ["Language", "Region"] {
            harness.get_by_role_and_label(Role::ComboBox, name);
        }
    }
}

/// A save mode dialog of a long page, a branch and a custom page that switches Reduce motion,
/// whose Save is always refused for section `refused`.
fn refusing(refused: &'static str) -> Harness<'static, DialogLab> {
    let settings: Vec<_> = (0..30)
        .map(|n| SettingsItem::new(format!("s{n}"), format!("Setting {n}")))
        .chain([SettingsItem::new("wifi", "Wi-Fi")])
        .collect();
    let sections = vec![
        SettingsSection::new("general", "General").settings(settings),
        SettingsSection::new("device", "Device").children(vec![
            SettingsSection::new("display", "Display").custom_page(true),
        ]),
    ];
    let builder = Harness::builder().with_size(vec2(1000.0, 700.0));
    let mut harness = opened(builder, sections, move |ui, lab| {
        SettingsDialog::new("refusing", &lab.sections)
            .apply_mode(SettingsApplyMode::Save)
            .validate(|_| Err(SettingsError::new(refused, "Pick another value.")))
            .show_with_pages(ui.ctx(), &mut lab.state, &mut lab.values, control, |page| {
                let mut motion = page.values().motion;
                page.ui().add(Switch::new(&mut motion, "Fewer animations"));
                page.values().motion = motion;
            })
    });
    harness
        .get_by_role_and_label(Role::Switch, "Wi-Fi")
        .scroll_to_me();
    harness.run();
    harness.click(Role::Switch, "Wi-Fi").run();
    harness.click(Role::Button, "Save").run();
    assert_eq!(harness.state().refusals.len(), 1, "one refusal");
    harness
}

// RC-SETTINGS-DIALOG-4.3: a refusal shows wherever its section leads: on the page a branch
// opens, and on the current page when no section has its id.
#[test]
fn a_refusal_shows_for_a_branch_and_an_unknown_section() {
    for (refused, heading) in [("device", "Display"), ("nowhere", "General")] {
        let harness = refusing(refused);
        assert!(harness.shows(Role::Heading, heading), "{refused}");
        assert!(
            harness.shows(Role::Alert, "Pick another value."),
            "{refused}"
        );
        let kept = harness.state().state.refusal();
        assert_eq!(kept.map(|error| error.section.as_str()), Some(refused));
    }
}

// RC-SETTINGS-DIALOG-4.3: a refusal on a page scrolled down shows, and the page's heading takes
// the focus.
#[test]
fn a_refusal_shows_on_a_scrolled_page() {
    let harness = refusing("general");
    let alert = harness.rect_of(Role::Alert, "Pick another value.");
    assert!(alert.top() > 0.0 && alert.bottom() < 300.0, "{alert:?}");
    assert!(harness.has_focus(Role::Heading, "General"));
}

// RC-SETTINGS-DIALOG-4.3: a change made on a custom page, which reports none, clears the message.
#[test]
fn a_change_on_a_custom_page_clears_the_refusal() {
    let mut harness = refusing("display");
    assert!(harness.shows(Role::Alert, "Pick another value."));
    harness.click(Role::Switch, "Fewer animations").run();
    assert!(!harness.shows(Role::Alert, "Pick another value."));
    assert!(harness.state().state.refusal().is_none());
}

// RC-SETTINGS-DIALOG-3.1: a setting edited with a field whose list picks its value is reported,
// as one edited with a switch is.
#[test]
fn a_select_field_reports_its_setting() {
    let sections = [SettingsSection::new("general", "General")
        .settings(vec![SettingsItem::new("language", "Language")])];
    let mut state = SettingsViewState::default();
    let mut harness = window_of(
        vec2(900.0, 520.0),
        (None, Vec::new()),
        move |ui, (value, changes): &mut (Option<String>, Vec<String>)| {
            let shown = SettingsView::new("settings", &sections).show(
                ui,
                &mut state,
                value,
                |ui, _, value| {
                    SelectField::single("Tongue", value)
                        .options(super::support::fruits())
                        .show(ui)
                        .response
                },
            );
            changes.extend(shown.changed);
        },
    );
    harness.run();
    harness.click(Role::ComboBox, "Tongue").run_steps(6);
    harness.click(Role::ListBoxOption, "Cherry").run_steps(6);
    assert_eq!(harness.state().0.as_deref(), Some("cherry"));
    assert_eq!(harness.state().1, ["language"]);
}

// RC-SETTINGS-DIALOG-4.1: a dialog opened again shows its page from the top.
#[test]
fn a_dialog_opens_again_at_the_top() {
    let mut harness = opened(roomy(), long_sections(), |ui, lab| {
        SettingsDialog::new("again", &lab.sections).show(
            ui.ctx(),
            &mut lab.state,
            &mut lab.values,
            control,
        )
    });
    let top = harness.rect_of_label("Setting 0-0").top();
    harness.hover_at(pos2(600.0, 400.0));
    harness.run();
    harness.event(wheel_event(vec2(0.0, -600.0)));
    harness.run();
    let scrolled = harness.query_by_label("Setting 0-0");
    assert!(scrolled.is_none_or(|row| row.rect().top() < top - 100.0));
    harness.click(Role::Button, "Close").run();
    harness.state_mut().state.open = true;
    harness.run();
    assert!((harness.rect_of_label("Setting 0-0").top() - top).abs() < 1.0);
}

// RC-OVERLAY-3.2: the question stays over its dialog when it opens again at a click that egui gets
// whole in one frame, which brings the dialog to the top in the same pass.
#[test]
fn the_question_opens_over_its_dialog_again() {
    let mut harness = dialog_harness(SettingsApplyMode::Save);
    harness.click(Role::Switch, "Wi-Fi").run();
    harness.click(Role::Button, "Cancel").run();
    harness.click(Role::Button, "Stay").run();
    // A press in the dialog puts it over the place the question had.
    harness.click(Role::Heading, "Network").run();
    let cancel = harness.rect_of(Role::Button, "Cancel").center();
    harness.hover_at(cancel);
    harness.run();
    for pressed in [true, false] {
        harness.input_mut().events.push(primary(cancel, pressed));
    }
    harness.step();
    harness.run();
    assert!(harness.state().state.asking());
    harness.click(Role::Button, "Discard").run();
    assert!(
        !harness.state().state.open,
        "the press reached the question"
    );
}

// RC-SETTINGS-DIALOG-4.2: a host that is about to close learns of changed settings as of any draft,
// and asks about them in the dialog's own words.
#[test]
fn changed_settings_are_a_draft_to_the_host() {
    use std::{cell::Cell, rc::Rc};
    let (ask, holds) = (Rc::new(Cell::new(false)), Rc::new(Cell::new(false)));
    let (asks, held) = (Rc::clone(&ask), Rc::clone(&holds));
    let waits = Rc::new(Cell::new(false));
    let waiting = Rc::clone(&waits);
    let mut harness = opened(roomy(), sections(), move |ui, lab| {
        held.set(rusty_components::has_draft(ui.ctx()));
        waiting.set(rusty_components::is_draft_asked_about(ui.ctx()));
        if asks.take() {
            assert!(rusty_components::ask_about_draft(ui.ctx()));
        }
        SettingsDialog::new("host", &lab.sections)
            .apply_mode(SettingsApplyMode::Save)
            .show(ui.ctx(), &mut lab.state, &mut lab.values, control)
    });
    harness.run();
    assert!(!holds.get(), "nothing changed yet");
    harness.click(Role::Switch, "Wi-Fi").run();
    harness.run();
    assert!(holds.get());
    ask.set(true);
    harness.run();
    assert!(harness.state().state.open && harness.state().state.asking());
    assert!(waits.get());
    harness.click(Role::Button, "Stay").run();
    assert!(harness.state().state.open && !harness.state().state.asking());
    assert!(!waits.get() && holds.get(), "the draft stays");
    ask.set(true);
    harness.run();
    harness.click(Role::Button, "Discard").run();
    assert!(!waits.get() && !holds.get(), "the host can go on");
}

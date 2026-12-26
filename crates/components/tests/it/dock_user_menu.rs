//! Behaviour of a dock panel's user menu, driven through its accessibility tree as a user would.

use egui::{Key, Role, accesskit::Toggled, vec2};
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};
use rusty_components::{
    AppearanceMode, DockPane, DockPanel, DockPosition, DockUserAppearance, DockUserMenu, MenuItem,
};

use super::support::Drive as _;

#[derive(Default)]
struct Person {
    expanded: bool,
    mode: AppearanceMode,
    picked: Vec<String>,
    appearance_changes: usize,
}

/// A start panel named Navigation with the person's menu at its foot.
fn show(ui: &mut egui::Ui, person: &mut Person, id: &str, expanded: bool, overlay_below: f32) {
    let mut mode = person.mode;
    let mut picked = Vec::new();
    let mut changes = 0;
    let response = DockPanel::new(id, "Navigation")
        .position(DockPosition::Start)
        .default_expanded(expanded)
        .overlay_below(overlay_below)
        .pane(DockPane::new("projects", "Projects"))
        .user_menu(
            DockUserMenu::new("Maria Santos", |menu| {
                menu.section("Maria Santos");
                let appearance = menu.ui().add(DockUserAppearance::new(&mut mode));
                changes += usize::from(appearance.changed());
                if menu.add(MenuItem::new("Logout")).clicked() {
                    picked.push("Logout".to_owned());
                }
            })
            .description("Engineer")
            .badge("--"),
        )
        .show(ui, |pane| pane.content(|ui| drop(ui.label("Projects"))));
    person.expanded = response.state.expanded;
    person.mode = mode;
    person.picked.extend(picked);
    person.appearance_changes += changes;
}

fn harness(
    id: &'static str,
    expanded: bool,
    width: f32,
    overlay_below: f32,
) -> Harness<'static, Person> {
    sized(id, expanded, vec2(width, 480.0), overlay_below)
}

fn sized(
    id: &'static str,
    expanded: bool,
    size: egui::Vec2,
    overlay_below: f32,
) -> Harness<'static, Person> {
    Harness::builder().with_size(size).build_ui_state(
        move |ui, person: &mut Person| show(ui, person, id, expanded, overlay_below),
        Person::default(),
    )
}

// RC-DOCK-PANEL-5.1, 5.2: the expanded foot names its button by the person; a press opens the
// menu above it, and a row closes it.
#[test]
fn user_menu_opens_from_the_expanded_foot() {
    let mut harness = harness("test-user-open", true, 900.0, 0.0);
    harness.run();
    assert!(!harness.shows_label("Logout"));
    harness.click(Role::Button, "Maria Santos Engineer").run();
    let foot = harness.rect_of(Role::Button, "Maria Santos Engineer");
    let logout = harness.get_by_label("Logout");
    assert!(
        logout.rect().max.y <= foot.min.y,
        "the menu opens above the foot"
    );
    logout.click();
    harness.run();
    assert_eq!(harness.state().picked, ["Logout"]);
    assert!(!harness.shows_label("Logout"));
}

// RC-DOCK-PANEL-5.2: opened from the docked rail, the menu expands the panel and stays open.
#[test]
fn user_menu_expands_the_rail_it_opens_from() {
    let mut harness = harness("test-user-rail", false, 900.0, 0.0);
    harness.run();
    assert!(!harness.state().expanded);
    harness
        .click(Role::Button, "Account menu for Maria Santos")
        .run();
    assert!(harness.state().expanded);
    assert!(harness.shows_label("Logout"));
    assert!(harness.shows(Role::Button, "Maria Santos Engineer"));
}

// RC-DOCK-PANEL-5.2: in a drawer layout the rail stays a rail.
#[test]
fn user_menu_leaves_a_drawer_rail_collapsed() {
    let mut harness = harness("test-user-drawer", true, 500.0, 600.0);
    harness.run();
    harness
        .click(Role::Button, "Account menu for Maria Santos")
        .run();
    assert!(harness.shows_label("Logout"));
    assert!(!harness.shows(Role::Button, "Maria Santos Engineer"));
}

// RC-DOCK-PANEL-5.3: a mode's item picks its appearance and keeps the menu open.
#[test]
fn user_appearance_picks_a_mode_and_keeps_the_menu_open() {
    let mut harness = harness("test-user-appearance", true, 900.0, 0.0);
    harness.run();
    harness.click(Role::Button, "Maria Santos Engineer").run();
    harness.get_by_role_and_label(Role::Group, "Theme");
    harness.click(Role::MenuItemRadio, "Dark appearance").run();
    assert_eq!(harness.state().mode, AppearanceMode::Dark);
    assert_eq!(harness.state().appearance_changes, 1);
    assert!(harness.shows_label("Logout"));
}

// RC-DOCK-PANEL-5.2: the menu grows the foot inside the panel: as wide as the foot, its bottom on
// the foot's edge, and in a panel shorter than it, below the panel's top, its rows scrolling.
#[test]
fn user_menu_stays_inside_a_short_panel() {
    let mut harness = sized("test-user-short", true, vec2(900.0, 140.0), 0.0);
    harness.run();
    harness.click(Role::Button, "Maria Santos Engineer").run();
    let foot = harness.rect_of(Role::Button, "Maria Santos Engineer");
    let title = harness.rect_of_label("Maria Santos");
    assert!(title.min.y >= 0.0, "the menu stays below the panel's top");
    assert!(title.max.y <= foot.min.y, "the menu stays above the foot");
    let logout = harness.rect_of_label("Logout");
    assert!(
        logout.max.y > foot.min.y - 8.0,
        "rows past the room scroll out under the foot's edge: {logout:?}"
    );
}

// RC-DOCK-PANEL-5.2: with motion, the closed menu keeps drawing while it sinks and fades out,
// then goes.
#[test]
fn user_menu_sinks_back_when_it_closes() {
    // Steps of a 60 Hz display, so the 0.2 s motion spans several of them.
    let mut harness = Harness::builder()
        .with_size(vec2(900.0, 480.0))
        .with_step_dt(1.0 / 60.0)
        .build_ui_state(
            |ui, person: &mut Person| show(ui, person, "test-user-leave", true, 0.0),
            Person::default(),
        );
    harness.run();
    harness.click(Role::Button, "Maria Santos Engineer").run();
    let duration = rusty_theme::Theme::of_ctx(&harness.ctx).tokens.duration;
    harness
        .ctx
        .all_styles_mut(|style| style.animation_time = duration);
    let open = harness.rect_of_label("Logout");
    harness.key_press(egui::Key::Escape);
    for _ in 0..3 {
        harness.step();
    }
    let leaving = harness.rect_of_label("Logout");
    assert!(
        leaving.min.y > open.min.y,
        "it sinks towards the foot: {open:?} then {leaving:?}"
    );
    harness.run_steps(30);
    assert!(!harness.shows_label("Logout"));
}

// RC-DOCK-PANEL-5.3: the modes are checkable items of the menu: Home, End and typing move among
// them and the rows, and Enter checks one and keeps the menu open.
#[test]
fn the_appearance_modes_are_items_of_the_menu() {
    let mut harness = harness("test-user-keys", true, 900.0, 0.0);
    harness.run();
    harness.focus(Role::Button, "Maria Santos Engineer").run();
    harness.press(Key::Enter).run();
    let mode = |harness: &Harness<'_, Person>, name: &str| {
        let item = harness.get_by_role_and_label(Role::MenuItemRadio, name);
        let checked = item.accesskit_node().toggled() == Some(Toggled::True);
        (item.is_focused(), checked)
    };
    harness.press(Key::End).run();
    assert!(harness.get_by_label("Logout").is_focused());
    harness.press(Key::Home).run();
    assert_eq!(mode(&harness, "Light appearance"), (true, false));
    assert_eq!(mode(&harness, "System appearance"), (false, true));
    harness.event(egui::Event::Text("d".to_owned()));
    harness.run();
    assert_eq!(mode(&harness, "Dark appearance"), (true, false));
    harness.press(Key::Enter).run();
    assert_eq!(harness.state().mode, AppearanceMode::Dark);
    assert_eq!(mode(&harness, "Dark appearance"), (true, true));
    assert_eq!(mode(&harness, "System appearance"), (false, false));
}

// RC-DOCK-PANEL-5.3: the chosen appearance mode alone is ringed in the text color.
#[test]
fn the_chosen_appearance_mode_is_ringed() {
    let mut harness = harness("test-user-ring", true, 900.0, 0.0);
    harness.run();
    harness.click(Role::Button, "Maria Santos Engineer").run();
    let text = rusty_components::Theme::of_ctx(&harness.ctx).text();
    for name in ["Dark appearance", "Light appearance"] {
        harness.click(Role::MenuItemRadio, name).run();
        let item = harness.rect_of(Role::MenuItemRadio, name);
        let mut rings = crate::drawing::rings_in(&harness.output().shapes, text);
        // The 14 px glyph and 3 px around it.
        rings.retain(|(ring, _)| (ring.width() - 20.0).abs() < 1.5);
        assert!(
            matches!(rings[..], [(ring, _)] if (ring.center() - item.center()).length() < 1.0),
            "{name} at {item:?}: {rings:?}"
        );
    }
}

// RC-DOCK-PANEL-5.2: the open menu stays inside the panel, clear of the separator on its inner
// edge, beside either side edge: its rows and the menu's 4 px padding around them.
#[test]
fn user_menu_stays_clear_of_the_separator() {
    for (position, id) in [
        (DockPosition::Start, "test-user-clear-start"),
        (DockPosition::End, "test-user-clear-end"),
    ] {
        let mut harness = Harness::builder()
            .with_size(vec2(900.0, 480.0))
            .build_ui(move |ui| {
                DockPanel::new(id, "Navigation")
                    .position(position)
                    .pane(DockPane::new("projects", "Projects"))
                    .user_menu(DockUserMenu::new("Maria Santos", |menu| {
                        drop(menu.add(MenuItem::new("Logout")));
                    }))
                    .show(ui, |pane| pane.content(|ui| drop(ui.label("Projects"))));
            });
        harness.run();
        harness.click(Role::Button, "Maria Santos").run();
        let row = harness.rect_of(Role::MenuItem, "Logout");
        let separator = harness.rect_of(Role::Splitter, "Resize Navigation");
        let gap = match position {
            DockPosition::Start => separator.min.x - row.max.x,
            DockPosition::End | DockPosition::Bottom => row.min.x - separator.max.x,
        };
        assert!(
            gap >= 4.0,
            "the menu ends before the separator: {row:?} {separator:?}"
        );
    }
}

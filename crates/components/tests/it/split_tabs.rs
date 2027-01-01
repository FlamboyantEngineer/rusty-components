//! Split tabs: views side by side or stacked, tabs moved between them (`specs/SPLIT-TABS.md`).

use egui::{Event, Key, Modifiers, Rect, Role, pos2};
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};
use rusty_components::{
    DropPosition, Orientation, SplitTabs, SplitTabsDrop, SplitTabsMove, SplitTabsNode, StatusDot,
    Tone,
};

use super::support::{Drive as _, click_with, drag, focused_label, primary, window_of};

type Layout = SplitTabsNode<&'static str>;

fn two_views() -> Layout {
    SplitTabsNode::split(
        "root",
        Orientation::Horizontal,
        vec![
            SplitTabsNode::group("left", vec!["Notes", "Drafts", "Ideas"]),
            SplitTabsNode::group("right", vec!["Later"]),
        ],
    )
}

fn tabs_of(layout: &Layout) -> Vec<Vec<&'static str>> {
    layout
        .groups()
        .iter()
        .map(|group| group.tabs.clone())
        .collect()
}

fn move_tab(key: &'static str, drop: SplitTabsDrop<&'static str>) -> SplitTabsMove<&'static str> {
    SplitTabsMove { key, drop }
}

struct Surface {
    layout: Layout,
    removed: Vec<&'static str>,
}

fn harness(layout: Layout) -> Harness<'static, Surface> {
    window_of(
        egui::vec2(800.0, 400.0),
        Surface {
            layout,
            removed: Vec::new(),
        },
        |ui, surface| {
            let out = SplitTabs::new("test", &mut surface.layout)
                .label("Notes")
                .closable(true)
                .empty("Nothing here")
                .status(|tab| {
                    (*tab == "Later").then(|| StatusDot::new(Tone::Warning, "Unsaved changes"))
                })
                .show(
                    ui,
                    |tab| (*tab).into(),
                    |ui, tab| {
                        ui.label(format!("Panel {tab}"));
                    },
                );
            surface.removed.extend(out.removed);
        },
    )
}

fn tab_rect(harness: &Harness<'_, Surface>, tab: &str) -> Rect {
    harness.rect_of(Role::Tab, tab)
}

// RC-SPLIT-TABS-1.2, 1.4: a tab moves beside a tab of another view; the emptied view closes and its
// neighbour takes its share.
#[test]
fn moving_the_last_tab_closes_its_view() {
    let mut layout = two_views();
    assert!(layout.move_tab(&move_tab(
        "Later",
        SplitTabsDrop::Tab {
            target: "Notes",
            position: DropPosition::Before,
        },
    )));
    assert_eq!(
        tabs_of(&layout),
        vec![vec!["Later", "Notes", "Drafts", "Ideas"]]
    );
    assert!(matches!(layout, SplitTabsNode::Group(_)));
}

// RC-SPLIT-TABS-1.2, 1.4: a drop on a view's edge splits it; a split in the same direction folds
// into its parent.
#[test]
fn edge_drop_splits_and_folds() {
    let mut layout = two_views();
    assert!(layout.move_tab(&move_tab(
        "Ideas",
        SplitTabsDrop::Split {
            group: "left".into(),
            orientation: Orientation::Horizontal,
            position: DropPosition::After,
        },
    )));
    assert_eq!(
        tabs_of(&layout),
        vec![vec!["Notes", "Drafts"], vec!["Ideas"], vec!["Later"]]
    );
    let SplitTabsNode::Split(split) = &layout else {
        panic!("expected a split");
    };
    assert_eq!(split.children.len(), 3);
    let sum: f32 = split.shares().iter().sum();
    assert!((sum - 100.0).abs() < 0.01);
    assert!(layout.move_tab(&move_tab(
        "Drafts",
        SplitTabsDrop::Split {
            group: "left".into(),
            orientation: Orientation::Vertical,
            position: DropPosition::After,
        },
    )));
    let SplitTabsNode::Split(split) = &layout else {
        panic!("expected a split");
    };
    assert!(
        matches!(&split.children[0], SplitTabsNode::Split(inner) if inner.orientation == Orientation::Vertical)
    );
}

// RC-SPLIT-TABS-1.2: a view cannot split off its only tab, and a tab cannot land beside itself.
#[test]
fn moves_that_change_nothing_are_refused() {
    let layout = two_views();
    assert!(!layout.can_move(&move_tab(
        "Later",
        SplitTabsDrop::Split {
            group: "right".into(),
            orientation: Orientation::Vertical,
            position: DropPosition::After,
        },
    )));
    assert!(!layout.can_move(&move_tab(
        "Notes",
        SplitTabsDrop::Tab {
            target: "Notes",
            position: DropPosition::After,
        },
    )));
}

// RC-SPLIT-TABS-1.4: closing tabs prunes emptied views but keeps the root view.
#[test]
fn removing_tabs_keeps_a_root_view() {
    let mut layout = two_views();
    assert!(layout.remove_tabs(&["Later"]));
    assert_eq!(tabs_of(&layout), vec![vec!["Notes", "Drafts", "Ideas"]]);
    assert!(layout.remove_tabs(&["Notes", "Drafts", "Ideas"]));
    assert_eq!(tabs_of(&layout), vec![Vec::<&str>::new()]);
}

// RC-SPLIT-TABS-1.3, 2.5: each view is a tab list named by its place among the views, and
// shows its selected tab's panel.
#[test]
fn views_are_named_tab_lists() {
    let harness = harness(two_views());
    harness.get_by_role_and_label(Role::TabList, "Notes, view 1 of 2");
    harness.get_by_role_and_label(Role::TabList, "Notes, view 2 of 2");
    harness.get_by_label("Panel Notes");
    harness.get_by_label("Panel Later");
}

// RC-SPLIT-TABS-2.1: dragging a tab onto a tab of another view moves it there.
#[test]
fn dragging_a_tab_to_another_view() {
    let mut harness = harness(two_views());
    let from = tab_rect(&harness, "Drafts").center();
    let onto = tab_rect(&harness, "Later");
    drag(
        &mut harness,
        from,
        pos2(onto.right() - 4.0, onto.center().y),
        8,
    );
    assert_eq!(
        tabs_of(&harness.state().layout),
        vec![vec!["Notes", "Ideas"], vec!["Later", "Drafts"]]
    );
}

// RC-SPLIT-TABS-2.2: dragging a tab onto the bottom edge of a view splits it top-bottom.
#[test]
fn dragging_a_tab_to_an_edge_splits_the_view() {
    let mut harness = harness(two_views());
    let from = tab_rect(&harness, "Ideas").center();
    let later = tab_rect(&harness, "Later");
    drag(&mut harness, from, pos2(later.center().x + 40.0, 390.0), 8);
    let layout = &harness.state().layout;
    assert_eq!(
        tabs_of(layout),
        vec![vec!["Notes", "Drafts"], vec!["Later"], vec!["Ideas"]]
    );
    let SplitTabsNode::Split(root) = layout else {
        panic!("expected a split");
    };
    assert!(
        matches!(&root.children[1], SplitTabsNode::Split(inner) if inner.orientation == Orientation::Vertical)
    );
}

// RC-SPLIT-TABS-2.3: the tab menu splits a tab right and moves it to the next view.
#[test]
fn menu_splits_and_moves() {
    let mut harness = harness(two_views());
    harness.focus(Role::Tab, "Drafts").run();
    harness.press_with(Modifiers::SHIFT, Key::F10).run();
    harness.click(Role::MenuItem, "Split right").run();
    assert_eq!(
        tabs_of(&harness.state().layout),
        vec![vec!["Notes", "Ideas"], vec!["Drafts"], vec!["Later"]]
    );
    harness.focus(Role::Tab, "Notes").run();
    harness.press_with(Modifiers::SHIFT, Key::F10).run();
    harness.click(Role::MenuItem, "Move to next view").run();
    assert_eq!(
        tabs_of(&harness.state().layout),
        vec![vec!["Ideas"], vec!["Drafts", "Notes"], vec!["Later"]]
    );
}

// RC-SPLIT-TABS-2.4: closing a view's last tab closes the view and reports the tab.
#[test]
fn closing_the_last_tab_closes_the_view() {
    let mut harness = harness(two_views());
    harness.focus(Role::Tab, "Later").run();
    harness.press(Key::Delete).run();
    assert_eq!(harness.state().removed, vec!["Later"]);
    assert_eq!(
        tabs_of(&harness.state().layout),
        vec![vec!["Notes", "Drafts", "Ideas"]]
    );
}

// RC-SPLIT-TABS-2.4: a view without tabs shows its empty state.
#[test]
fn empty_view_shows_its_empty_state() {
    let layout = SplitTabsNode::split(
        "root",
        Orientation::Vertical,
        vec![
            SplitTabsNode::group("top", vec!["Notes"]),
            SplitTabsNode::group("bottom", vec![]),
        ],
    );
    let harness = harness(layout);
    assert_eq!(harness.query_all_by_role(Role::TabList).count(), 1);
}

// RC-SPLIT-TABS-2.4: the focus of a view that closes goes to the view before it, after it for the
// first, and to the body of the empty view that stays.
#[test]
fn closing_a_view_hands_its_focus_on() {
    let mut harness = harness(SplitTabsNode::split(
        "root",
        Orientation::Horizontal,
        vec![
            SplitTabsNode::group("left", vec!["Notes"]),
            SplitTabsNode::group("middle", vec!["Drafts", "Ideas"]),
            SplitTabsNode::group("right", vec!["Later"]),
        ],
    ));
    let mut close = |tab: &str| {
        harness.focus(Role::Tab, tab).run();
        harness.press(Key::Delete).run();
        focused_label(&harness)
    };
    assert_eq!(close("Later").as_deref(), Some("Drafts"), "the view before");
    assert_eq!(close("Notes").as_deref(), Some("Drafts"), "the view after");
    assert_eq!(close("Drafts").as_deref(), Some("Ideas"), "its own row");
    assert_eq!(close("Ideas").as_deref(), Some("Nothing here"), "the body");
}

// RC-SPLIT-TABS-2.4: a tab closed from its menu hands its focus on too, and one closed by its mark
// leaves the keyboard in a view that stays.
#[test]
fn closing_a_view_from_the_menu_or_by_its_mark() {
    let mut by_menu = harness(two_views());
    by_menu.focus(Role::Tab, "Later").run();
    by_menu.press_with(Modifiers::SHIFT, Key::F10).run();
    by_menu.click(Role::MenuItem, "Close").run();
    assert_eq!(by_menu.state().removed, vec!["Later"]);
    assert_eq!(focused_label(&by_menu).as_deref(), Some("Notes"));

    let mut elsewhere = harness(two_views());
    elsewhere.click(Role::Tab, "Drafts").run();
    elsewhere.focus(Role::Tab, "Drafts").run();
    let later = tab_rect(&elsewhere, "Later");
    let mark = later.right_center() - egui::vec2(14.0, 0.0);
    // At once: a press held for long is no click.
    elsewhere.event(Event::PointerMoved(mark));
    for pressed in [true, false] {
        elsewhere.event(primary(mark, pressed));
    }
    elsewhere.run();
    assert_eq!(elsewhere.state().removed, vec!["Later"]);
    assert_eq!(focused_label(&elsewhere).as_deref(), Some("Drafts"));
}

// RC-SPLIT-TABS-1.1: twelve views each keep their share and can be resized.
#[test]
fn many_views_in_a_row_keep_their_room() {
    let names = ["A", "B", "C", "D", "E", "F", "G", "H", "I", "J", "K", "L"];
    let views = names.map(|name| SplitTabsNode::group(name, vec![name]));
    let layout = SplitTabsNode::split("root", Orientation::Horizontal, views.to_vec());
    let mut harness = harness(layout);
    harness.set_size(egui::vec2(1400.0, 300.0));
    harness.run();
    let lefts: Vec<f32> = names
        .iter()
        .map(|name| tab_rect(&harness, name).left())
        .collect();
    let steps: Vec<f32> = lefts.array_windows().map(|[a, b]| b - a).collect();
    let equal = 1400.0 / 12.0;
    assert!(
        steps.iter().all(|step| (step - equal).abs() < 2.0),
        "{lefts:?}"
    );
    let splitter = harness.get_all_by_role(Role::Splitter).next();
    splitter.expect("a splitter between the views").focus();
    harness.run();
    harness.press(Key::ArrowRight).run();
    let after = tab_rect(&harness, "B").left();
    assert!(after > lefts[1] + 10.0, "{after} from {}", lefts[1]);
    assert!((tab_rect(&harness, "C").left() - lefts[2]).abs() < 2.0);
}

// RC-SPLIT-TABS-2.4: a view that the host's layout closes hands its focus on as one the reader
// closes: to the view beside it, or to the one that took its tabs.
#[test]
fn a_view_the_host_closes_hands_its_focus_on() {
    let both = vec!["Notes", "Later"];
    for (left, takes) in [(vec!["Notes", "Drafts"], "Notes"), (both, "Later")] {
        let mut harness = harness(two_views());
        harness.run();
        harness.focus(Role::Tab, "Later").run();
        let mut group = SplitTabsNode::group("left", left);
        assert!(group.select(&takes) || takes == "Notes");
        harness.state_mut().layout = group;
        harness.run_steps(8);
        assert_eq!(focused_label(&harness).as_deref(), Some(takes));
    }
}

// RC-SPLIT-TABS-2.4: a view without tabs shows the `empty` text, muted, small and centred.
#[test]
fn a_view_without_tabs_shows_its_empty_text() {
    let empty = SplitTabsNode::group("only", Vec::new());
    let mut harness = harness(empty);
    harness.run();
    let theme = rusty_components::Theme::of_ctx(&harness.ctx);
    let text = crate::drawing::painted_text(&harness, "Nothing here");
    assert_eq!(text.color, theme.muted());
    assert!((text.format.font_id.size - theme.tokens.font_size_sm).abs() < 0.01);
    assert!(
        (text.rect.center().x - 400.0).abs() < 2.0,
        "{:?}",
        text.rect
    );
    let mut full = self::harness(two_views());
    full.run();
    let texts = crate::drawing::painted_texts(&full);
    assert!(texts.iter().all(|text| text.text != "Nothing here"));
}

// RC-SPLIT-TABS-2.7: a view's tabs show the dot the caller gives them, and close with a middle
// click.
#[test]
fn tabs_in_views_show_a_status_and_close_with_a_middle_click() {
    let mut harness = harness(two_views());
    harness.run();
    let description = |harness: &Harness<'_, Surface>, tab: &str| {
        let node = harness.get_by_role_and_label(Role::Tab, tab);
        node.accesskit_node()
            .data()
            .description()
            .map(str::to_owned)
    };
    assert_eq!(
        description(&harness, "Later").as_deref(),
        Some("Unsaved changes")
    );
    assert_eq!(description(&harness, "Notes"), None);
    let drafts = harness.rect_of(Role::Tab, "Drafts").left_center() + egui::vec2(20.0, 0.0);
    click_with(&mut harness, egui::PointerButton::Middle, drafts);
    harness.run_steps(6);
    assert_eq!(harness.state().removed, ["Drafts"]);
    assert_eq!(
        tabs_of(&harness.state().layout),
        [vec!["Notes", "Ideas"], vec!["Later"]]
    );
}

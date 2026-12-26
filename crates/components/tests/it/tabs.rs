//! Tabs that reorder and close (`specs/CHOICE.md`, RC-TABS-2 and RC-TABS-3).

use egui::{Event, Key, Modifiers, Pos2, Role, pos2};
use egui_kittest::Harness;
use rusty_components::{DropPosition, TabMove, TabRemoval, TabRemovalKind, Tabs};

use super::support::{Drive as _, press_at, wheel_event};

struct Strip {
    tabs: Vec<&'static str>,
    current: &'static str,
    reorder: bool,
    closable: bool,
    pinned: Vec<bool>,
    moves: Vec<TabMove<&'static str>>,
    removals: Vec<TabRemoval<&'static str>>,
    extra: u32,
}

impl Strip {
    fn new(reorder: bool, closable: bool) -> Self {
        Self {
            tabs: vec!["Notes", "Drafts", "Ideas", "Later"],
            current: "Notes",
            reorder,
            closable,
            pinned: Vec::new(),
            moves: Vec::new(),
            removals: Vec::new(),
            extra: 0,
        }
    }
}

/// Shows the strip and applies what it reports, as an owner does.
fn harness(strip: Strip) -> Harness<'static, Strip> {
    Harness::builder()
        .with_size(egui::vec2(640.0, 320.0))
        .build_ui_state(
            |ui, strip: &mut Strip| {
                let tabs: Vec<_> = strip.tabs.iter().map(|tab| (*tab, *tab)).collect();
                let extra = &mut strip.extra;
                let out = Tabs::new(&mut strip.current, tabs)
                    .reorder(strip.reorder)
                    .closable(strip.closable)
                    .pinned(strip.pinned.clone())
                    .menu(|menu, _| {
                        if menu.item("Pin").clicked() {
                            *extra += 1;
                        }
                    })
                    .show(ui);
                if let Some(tab_move) = out.moved {
                    let from = strip.tabs.iter().position(|t| *t == tab_move.key).unwrap();
                    let tab = strip.tabs.remove(from);
                    let target = strip
                        .tabs
                        .iter()
                        .position(|t| *t == tab_move.target)
                        .unwrap();
                    let at = match tab_move.position {
                        DropPosition::Before => target,
                        DropPosition::After => target + 1,
                    };
                    strip.tabs.insert(at, tab);
                    strip.moves.push(tab_move);
                }
                if let Some(removal) = out.removal {
                    strip.tabs.retain(|tab| !removal.keys.contains(tab));
                    strip.removals.push(removal);
                }
            },
            strip,
        )
}

fn move_to(harness: &mut Harness<'_, Strip>, at: Pos2) {
    harness.event(Event::PointerMoved(at));
    harness.run();
}

/// The centre of a tab's close mark: 16 px wide, 8 px from the tab's end (medium padding 12
/// less the mark's -4 margin).
fn close_mark(harness: &Harness<'_, Strip>, tab: &str) -> Pos2 {
    let rect = harness.rect_of(Role::Tab, tab);
    pos2(rect.right() - 16.0, rect.center().y)
}

// RC-TABS-3.1: pressing a tab's close mark asks to close that tab without selecting it.
#[test]
fn close_mark_requests_close() {
    let mut harness = harness(Strip::new(false, true));
    let mark = close_mark(&harness, "Ideas");
    move_to(&mut harness, mark);
    press_at(&mut harness, mark, true);
    press_at(&mut harness, mark, false);
    let strip = harness.state();
    assert_eq!(
        strip.removals,
        vec![TabRemoval {
            kind: TabRemovalKind::Close,
            key: "Ideas",
            keys: vec!["Ideas"],
        }]
    );
    assert_eq!(strip.tabs, vec!["Notes", "Drafts", "Later"]);
    assert_eq!(strip.current, "Notes");
}

// RC-TABS-3.2, 3.5: Delete closes the focused tab; the selection moves to the tab after it.
#[test]
fn delete_closes_focused_tab_and_selects_the_next() {
    let mut harness = harness(Strip::new(false, true));
    harness.focus(Role::Tab, "Notes").run();
    harness.press(Key::Delete).run();
    assert_eq!(harness.state().tabs, vec!["Drafts", "Ideas", "Later"]);
    assert_eq!(harness.state().current, "Drafts");
    // The last tab closes toward the one before it.
    harness.state_mut().current = "Later";
    harness.run();
    harness.focus(Role::Tab, "Later").run();
    harness.press(Key::Backspace).run();
    assert_eq!(harness.state().current, "Ideas");
}

// RC-TABS-3.1: without `closable`, tabs draw no close mark and Delete closes nothing.
#[test]
fn tabs_do_not_close_by_default() {
    let mut harness = harness(Strip::new(false, false));
    harness.focus(Role::Tab, "Notes").run();
    harness.press(Key::Delete).run();
    assert_eq!(harness.state().removals, []);
    assert_eq!(harness.state().tabs.len(), 4);
}

// RC-TABS-3.3: Shift+F10 opens the tab's menu; Close others closes every other tab.
#[test]
fn menu_closes_other_tabs() {
    let mut harness = harness(Strip::new(false, true));
    harness.focus(Role::Tab, "Drafts").run();
    harness.press_with(Modifiers::SHIFT, Key::F10).run();
    harness.click(Role::MenuItem, "Close others").run();
    let strip = harness.state();
    assert_eq!(strip.removals[0].kind, TabRemovalKind::CloseOthers);
    assert_eq!(strip.removals[0].keys, vec!["Notes", "Ideas", "Later"]);
    assert_eq!(strip.tabs, vec!["Drafts"]);
    assert_eq!(strip.current, "Drafts");
}

// RC-TABS-3.3, 3.4: Close all leaves pinned tabs; the caller's entries follow the standard ones.
#[test]
fn menu_close_all_keeps_pinned_tabs() {
    let mut strip = Strip::new(false, true);
    strip.pinned = vec![true];
    let mut harness = harness(strip);
    harness.focus(Role::Tab, "Ideas").run();
    harness.press_with(Modifiers::SHIFT, Key::F10).run();
    assert!(harness.shows_label("Pin"));
    harness.click(Role::MenuItem, "Close all").run();
    assert_eq!(harness.state().tabs, vec!["Notes"]);
    assert_eq!(harness.state().current, "Notes");
}

// RC-TABS-3.4: a pinned tab draws no close mark and Delete leaves it.
#[test]
fn pinned_tab_does_not_close() {
    let mut strip = Strip::new(false, true);
    strip.pinned = vec![true];
    let mut harness = harness(strip);
    harness.focus(Role::Tab, "Notes").run();
    harness.press(Key::Delete).run();
    assert_eq!(harness.state().removals, []);
}

// RC-TABS-2.2: Alt+Arrow moves the focused tab one place; at an end nothing moves.
#[test]
fn alt_arrows_move_the_focused_tab() {
    let mut harness = harness(Strip::new(true, false));
    harness.focus(Role::Tab, "Notes").run();
    harness.press_with(Modifiers::ALT, Key::ArrowLeft).run();
    assert_eq!(harness.state().moves, []);
    // With another modifier held too, the keys are not the tabs'.
    for more in [Modifiers::SHIFT, Modifiers::CTRL] {
        harness
            .press_with(Modifiers::ALT | more, Key::ArrowRight)
            .run();
        assert_eq!(harness.state().moves, [], "{more:?}");
    }
    harness.focus(Role::Tab, "Notes").run();
    harness.press_with(Modifiers::ALT, Key::ArrowRight).run();
    assert_eq!(
        harness.state().moves,
        vec![TabMove {
            key: "Notes",
            target: "Drafts",
            position: DropPosition::After,
        }]
    );
    assert_eq!(
        harness.state().tabs,
        vec!["Drafts", "Notes", "Ideas", "Later"]
    );
    // Focus followed the tab, and the selection did not change.
    harness.press_with(Modifiers::ALT, Key::ArrowRight).run();
    assert_eq!(
        harness.state().tabs,
        vec!["Drafts", "Ideas", "Notes", "Later"]
    );
    assert_eq!(harness.state().current, "Notes");
}

// RC-TABS-2.1: dragging a tab onto the far half of another moves it after that tab.
#[test]
fn dragging_a_tab_moves_it() {
    let mut harness = harness(Strip::new(true, false));
    let from = harness.rect_of(Role::Tab, "Notes");
    let onto = harness.rect_of(Role::Tab, "Ideas");
    move_to(&mut harness, from.center());
    press_at(&mut harness, from.center(), true);
    for step in 1..=6 {
        let t = step as f32 / 6.0;
        move_to(
            &mut harness,
            from.center()
                .lerp(pos2(onto.right() - 4.0, onto.center().y), t),
        );
    }
    press_at(
        &mut harness,
        pos2(onto.right() - 4.0, onto.center().y),
        false,
    );
    assert_eq!(
        harness.state().tabs,
        vec!["Drafts", "Ideas", "Notes", "Later"]
    );
    assert_eq!(harness.state().moves[0].position, DropPosition::After);
}

// RC-TABS-2.1: a drop that would leave the tab where it is asks nothing.
#[test]
fn drop_in_place_is_refused() {
    let mut harness = harness(Strip::new(true, false));
    let from = harness.rect_of(Role::Tab, "Drafts");
    let onto = harness.rect_of(Role::Tab, "Ideas");
    move_to(&mut harness, from.center());
    press_at(&mut harness, from.center(), true);
    let end = pos2(onto.left() + 4.0, onto.center().y);
    for step in 1..=4 {
        move_to(&mut harness, from.center().lerp(end, step as f32 / 4.0));
    }
    press_at(&mut harness, end, false);
    assert_eq!(harness.state().moves, []);
}

// RC-TABS-2.3: with both, the menu moves a tab too.
#[test]
fn menu_moves_a_tab() {
    let mut harness = harness(Strip::new(true, true));
    harness.focus(Role::Tab, "Ideas").run();
    harness.press_with(Modifiers::SHIFT, Key::F10).run();
    harness.click(Role::MenuItem, "Move left").run();
    assert_eq!(
        harness.state().tabs,
        vec!["Notes", "Ideas", "Drafts", "Later"]
    );
}

// RC-TABS-1.4: tabs that do not fit scroll, and the selected tab comes into view.
#[test]
fn overflowing_tabs_reveal_the_selected_tab() {
    let mut harness = Harness::builder()
        .with_size(egui::vec2(260.0, 120.0))
        .build_ui_state(
            |ui, current: &mut usize| {
                let _ = ui.add(Tabs::new(
                    current,
                    (0..8).map(|index| (index, format!("Section {index}"))),
                ));
            },
            0,
        );
    harness.run();
    assert!(harness.rect_of(Role::Tab, "Section 7").left() > 260.0);
    harness.focus(Role::Tab, "Section 0").run();
    harness.press(Key::End).run_steps(30);
    assert_eq!(*harness.state(), 7);
    let last = harness.rect_of(Role::Tab, "Section 7");
    assert!(last.right() <= 260.0 && last.left() >= 0.0, "{last:?}");
}

// RC-TABS-1.4: the vertical wheel over an overflowing strip scrolls it sideways.
#[test]
fn vertical_wheel_scrolls_overflowing_tabs() {
    let mut harness = Harness::builder()
        .with_size(egui::vec2(260.0, 120.0))
        .build_ui_state(
            |ui, current: &mut usize| {
                let _ = ui.add(Tabs::new(
                    current,
                    (0..8).map(|index| (index, format!("Section {index}"))),
                ));
            },
            0,
        );
    harness.run();
    let before = harness.rect_of(Role::Tab, "Section 3");
    harness.event(Event::PointerMoved(pos2(130.0, before.center().y)));
    harness.run();
    for _ in 0..4 {
        harness.event(wheel_event(egui::vec2(0.0, -60.0)));
        harness.run();
    }
    harness.run_steps(30);
    let after = harness.rect_of(Role::Tab, "Section 3");
    assert!(
        after.left() < before.left() - 100.0,
        "{before:?} -> {after:?}"
    );
}

/// Tabs (`count` of them) at the top of a page that scrolls down.
fn page_with_tabs(count: usize) -> Harness<'static, usize> {
    Harness::builder()
        .with_size(egui::vec2(260.0, 200.0))
        .build_ui_state(
            move |ui, current: &mut usize| {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    let _ = ui.add(Tabs::new(
                        current,
                        (0..count).map(|index| (index, format!("Section {index}"))),
                    ));
                    ui.add_space(800.0);
                });
            },
            0,
        )
}

fn wheel_down(harness: &mut Harness<'_, usize>, at: Pos2, turns: usize) {
    harness.event(Event::PointerMoved(at));
    harness.run();
    for _ in 0..turns {
        harness.event(wheel_event(egui::vec2(0.0, -80.0)));
        harness.run();
    }
    harness.run_steps(30);
}

// RC-TABS-1.4: past the end of an overflowing strip the wheel stays with it: the page around
// it does not scroll from under the pointer.
#[test]
fn overflowing_strip_holds_the_wheel_at_its_end() {
    let mut harness = page_with_tabs(8);
    harness.run();
    let top = harness.rect_of(Role::Tab, "Section 0").top();
    wheel_down(&mut harness, pos2(130.0, top + 10.0), 30);
    let last = harness.rect_of(Role::Tab, "Section 7");
    assert!(last.right() <= 260.0, "the strip reached its end: {last:?}");
    assert!((last.top() - top).abs() < 0.5, "the page did not scroll");
}

// RC-TABS-1.4: tabs that fit leave the wheel to the page.
#[test]
fn fitting_tabs_leave_the_wheel_to_the_page() {
    let mut harness = page_with_tabs(2);
    harness.run();
    let top = harness.rect_of(Role::Tab, "Section 0").top();
    wheel_down(&mut harness, pos2(60.0, top + 10.0), 4);
    let moved = harness.rect_of(Role::Tab, "Section 0").top();
    assert!(moved < top - 50.0, "the page scrolled: {top} -> {moved}");
}

// RC-TABS-1.8: a disabled tab refuses presses, and the arrows wrap past it.
#[test]
fn disabled_tabs_are_skipped_and_refused() {
    let mut harness = Harness::builder()
        .with_size(egui::vec2(640.0, 120.0))
        .build_ui_state(
            |ui, current: &mut &'static str| {
                Tabs::new(
                    current,
                    [("Notes", "Notes"), ("Drafts", "Drafts"), ("Ideas", "Ideas")],
                )
                .disabled(vec![false, true, false])
                .counts(vec![3, 0, 120])
                .show(ui);
            },
            "Notes",
        );
    harness.run();
    harness.click(Role::Tab, "Drafts").run();
    assert_eq!(*harness.state(), "Notes");
    harness.focus(Role::Tab, "Notes").run();
    harness.press(Key::ArrowRight).run();
    assert_eq!(*harness.state(), "Ideas");
    harness.press(Key::ArrowRight).run();
    assert_eq!(*harness.state(), "Notes");
    harness.press(Key::End).run();
    assert_eq!(*harness.state(), "Ideas");
}

// RC-TABS-1.7: a count is written with its thousands grouped, also in its largest.
#[test]
fn counts_group_their_thousands() {
    let mut harness = Harness::new_ui_state(
        |ui, current: &mut &'static str| {
            Tabs::new(current, [("new", "New"), ("old", "Old")])
                .counts(vec![1_234, 12_345])
                .count_max(9_999)
                .show(ui);
        },
        "new",
    );
    harness.run();
    for count in ["1,234", "9,999+"] {
        super::drawing::assert_painted(&harness, count);
    }
}

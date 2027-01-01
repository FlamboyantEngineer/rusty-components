//! Tabs that reorder and close (`specs/CHOICE.md`, RC-TABS-2 and RC-TABS-3).

use egui::{Event, Key, Modifiers, Pos2, Role, pos2};
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};
use rusty_components::{
    DropPosition, Size, StatusDot, TabMove, TabRemoval, TabRemovalKind, Tabs, Theme, Tone,
};

use super::drawing::{circles, painted_texts};
use super::support::{Drive as _, click_with, drag, page_of, press_at, wheel_event, window_of};

struct Strip {
    tabs: Vec<&'static str>,
    current: &'static str,
    reorder: bool,
    closable: bool,
    pinned: Vec<bool>,
    disabled: Vec<bool>,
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
            disabled: Vec::new(),
            moves: Vec::new(),
            removals: Vec::new(),
            extra: 0,
        }
    }
}

/// Shows the strip and applies what it reports, as an owner does.
fn harness(strip: Strip) -> Harness<'static, Strip> {
    window_of(egui::vec2(640.0, 320.0), strip, |ui, strip: &mut Strip| {
        let tabs: Vec<_> = strip.tabs.iter().map(|tab| (*tab, *tab)).collect();
        let extra = &mut strip.extra;
        let out = Tabs::new(&mut strip.current, tabs)
            .reorder(strip.reorder)
            .closable(strip.closable)
            .pinned(strip.pinned.clone())
            .disabled(strip.disabled.clone())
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
            let mut disabled = strip.disabled.iter();
            strip.disabled = strip
                .tabs
                .iter()
                .filter_map(|tab| Some((tab, *disabled.next()?)))
                .filter(|(tab, _)| !removal.keys.contains(tab))
                .map(|(_, flag)| flag)
                .collect();
            strip.tabs.retain(|tab| !removal.keys.contains(tab));
            strip.removals.push(removal);
        }
    })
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

// RC-TABS-3.3, 3.4 (UIC-TABS-3.5): Close all from an enabled tab's menu leaves a disabled tab,
// which refuses its own presses too.
#[test]
fn menu_close_all_keeps_disabled_tabs() {
    let mut strip = Strip::new(false, true);
    strip.disabled = vec![false, false, true, false];
    let mut harness = harness(strip);
    harness.focus(Role::Tab, "Notes").run();
    harness.press_with(Modifiers::SHIFT, Key::F10).run();
    harness.click(Role::MenuItem, "Close all").run();
    assert_eq!(
        harness.state().removals[0].keys,
        vec!["Notes", "Drafts", "Later"]
    );
    assert_eq!(harness.state().tabs, vec!["Ideas"]);
}

// RC-TABS-3.5: closing the selected tab selects the next tab that stays and is not disabled.
#[test]
fn closing_the_selected_tab_passes_over_a_disabled_one() {
    let mut strip = Strip::new(false, true);
    strip.disabled = vec![false, true, false, false];
    let mut harness = harness(strip);
    harness.focus(Role::Tab, "Notes").run();
    harness.press(Key::Delete).run();
    assert_eq!(harness.state().current, "Ideas");
    assert!(
        harness
            .get_by_role_and_label(Role::Tab, "Ideas")
            .is_focused()
    );
}

// RC-TABS-3.2 (UIC-TABS-2.8): Delete and Backspace with Shift or Alt held close nothing.
#[test]
fn modified_delete_keeps_the_tab() {
    let mut harness = harness(Strip::new(false, true));
    harness.focus(Role::Tab, "Drafts").run();
    harness.press_with(Modifiers::SHIFT, Key::Delete).run();
    harness.press_with(Modifiers::ALT, Key::Backspace).run();
    assert_eq!(harness.state().removals, []);
    harness.press(Key::Backspace).run();
    assert_eq!(harness.state().tabs, vec!["Notes", "Ideas", "Later"]);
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
    let to = pos2(onto.right() - 4.0, onto.center().y);
    drag(&mut harness, from.center(), to, 6);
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
    let to = pos2(onto.left() + 4.0, onto.center().y);
    drag(&mut harness, from.center(), to, 4);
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

/// Eight tabs in a window too narrow for them.
fn eight_tabs() -> Harness<'static, usize> {
    let mut harness = window_of(egui::vec2(260.0, 120.0), 0, |ui, current: &mut usize| {
        let _ = ui.add(Tabs::new(
            current,
            (0..8).map(|index| (index, format!("Section {index}"))),
        ));
    });
    harness.run();
    harness
}

// RC-TABS-1.4: tabs that do not fit scroll, and the selected tab comes into view.
#[test]
fn overflowing_tabs_reveal_the_selected_tab() {
    let mut harness = eight_tabs();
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
    let mut harness = eight_tabs();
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
    window_of(
        egui::vec2(260.0, 200.0),
        0,
        move |ui, current: &mut usize| {
            egui::ScrollArea::vertical().show(ui, |ui| {
                let _ = ui.add(Tabs::new(
                    current,
                    (0..count).map(|index| (index, format!("Section {index}"))),
                ));
                ui.add_space(800.0);
            });
        },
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
    let mut harness = window_of(
        egui::vec2(640.0, 120.0),
        "Notes",
        |ui, current: &mut &'static str| {
            Tabs::new(
                current,
                [("Notes", "Notes"), ("Drafts", "Drafts"), ("Ideas", "Ideas")],
            )
            .disabled(vec![false, true, false])
            .counts(vec![3, 0, 120])
            .show(ui);
        },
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
    let mut harness = page_of("new", |ui, current: &mut &'static str| {
        Tabs::new(current, [("new", "New"), ("old", "Old")])
            .counts(vec![1_234, 12_345])
            .count_max(9_999)
            .show(ui);
    });
    harness.run();
    for count in ["1,234", "9,999+"] {
        super::drawing::assert_painted(&harness, count);
    }
}

// RC-TABS-3.6: a middle click on a tab, or on its mark, asks to close it as the mark does, and
// selects nothing; a pinned tab stays.
#[test]
fn a_middle_click_closes_a_tab() {
    let mut harness = harness(Strip {
        pinned: vec![false, false, false, true],
        ..Strip::new(false, true)
    });
    harness.run();
    let middle = egui::PointerButton::Middle;
    let pinned = harness.rect_of(Role::Tab, "Later").center();
    click_with(&mut harness, middle, pinned);
    let ideas = harness.rect_of(Role::Tab, "Ideas").left_center() + egui::vec2(20.0, 0.0);
    click_with(&mut harness, middle, ideas);
    let mark = close_mark(&harness, "Drafts");
    click_with(&mut harness, middle, mark);
    let close = |key| TabRemoval {
        kind: TabRemovalKind::Close,
        key,
        keys: vec![key],
    };
    assert_eq!(harness.state().removals, [close("Ideas"), close("Drafts")]);
    assert_eq!(harness.state().current, "Notes");
    // The selected one hands the selection on, as with its mark.
    let notes = harness.rect_of(Role::Tab, "Notes").left_center() + egui::vec2(20.0, 0.0);
    click_with(&mut harness, middle, notes);
    assert_eq!(harness.state().current, "Later");
}

// RC-TABS-3.6: tabs that do not close leave the middle click alone.
#[test]
fn a_middle_click_does_nothing_on_tabs_that_stay() {
    let mut harness = harness(Strip::new(true, false));
    harness.run();
    let ideas = harness.rect_of(Role::Tab, "Ideas").center();
    click_with(&mut harness, egui::PointerButton::Middle, ideas);
    assert_eq!(harness.state().removals, []);
    assert_eq!(harness.state().current, "Notes");
}

// RC-TABS-1.13, RC-STATUS-DOT-1.1, 1.2: a status draws a dot in the tab's padding that moves
// nothing, described after the tab's own description.
#[test]
fn a_status_dot_shows_beside_a_label_that_stays() {
    for size in [Size::Sm, Size::Md, Size::Lg] {
        let mut harness = window_of(
            egui::vec2(640.0, 120.0),
            false,
            move |ui, dirty: &mut bool| {
                let mut current = "Notes";
                let status = dirty.then(|| StatusDot::new(Tone::Warning, "Unsaved changes"));
                Tabs::new(&mut current, [("Notes", "Notes"), ("Later", "Later")])
                    .size(size)
                    .descriptions(vec![Some("notes.txt".to_owned())])
                    .statuses(vec![None, status.clone()])
                    .show(ui);
                Tabs::new(&mut current, [("Notes", "Third")])
                    .descriptions(vec![Some("third.txt".to_owned())])
                    .statuses(vec![status])
                    .show(ui);
            },
        );
        harness.run();
        let described = |harness: &Harness<'_, bool>, tab: &str| {
            let node = harness.get_by_role_and_label(Role::Tab, tab);
            node.accesskit_node()
                .data()
                .description()
                .map(str::to_owned)
        };
        let label_of = |harness: &Harness<'_, bool>| {
            super::drawing::text_boxes(&harness.output().shapes)
                .find(|(text, _, _)| *text == "Later")
                .map(|(_, _, place)| place)
        };
        let gold = Tone::Warning.fill(&Theme::of_ctx(&harness.ctx));
        let dots = |harness: &Harness<'_, bool>| -> Vec<egui::Rect> {
            circles(&harness.output().shapes)
                .filter(|circle| circle.fill == gold)
                .map(egui::epaint::CircleShape::visual_bounding_rect)
                .collect()
        };
        let before = (harness.rect_of(Role::Tab, "Later"), label_of(&harness));
        assert!(before.1.is_some() && dots(&harness).is_empty());
        assert_eq!(described(&harness, "Later"), None);
        *harness.state_mut() = true;
        harness.run();
        let after = (harness.rect_of(Role::Tab, "Later"), label_of(&harness));
        assert_eq!(before, after, "nothing moves");
        assert_eq!(
            described(&harness, "Later").as_deref(),
            Some("Unsaved changes")
        );
        assert_eq!(
            described(&harness, "Third").as_deref(),
            Some("third.txt, Unsaved changes")
        );
        let found = dots(&harness);
        assert_eq!(found.len(), 2);
        let label = after.1.expect("the label is drawn");
        assert!(after.0.contains_rect(found[0]) && found[0].right() <= label.left());
    }
}

/// Closable tabs, the first with a long name, in a strip as wide as the state's width.
fn long_tabs(width: f32) -> Harness<'static, (f32, usize)> {
    let mut harness = window_of(
        egui::vec2(900.0, 160.0),
        (width, 0),
        |ui, (width, current): &mut (f32, usize)| {
            ui.allocate_ui(egui::vec2(*width, 40.0), |ui| {
                ui.set_width(*width);
                let names = [
                    "a-very-long-name-of-a-report-about-the-orchards-of-the-valley.txt",
                    "Notes",
                    "Drafts",
                    "Ideas",
                ];
                let _ = Tabs::new(current, names.into_iter().enumerate())
                    .closable(true)
                    .show(ui);
            });
        },
    );
    harness.run_steps(4);
    harness
}

// RC-TABS-3.7: the name of a closable tab is cut, so that its close mark stays in sight, and the
// whole name shows under the pointer.
#[test]
fn a_long_name_leaves_its_close_mark_in_sight() {
    const NAME: &str = "a-very-long-name-of-a-report-about-the-orchards-of-the-valley.txt";
    for width in [150.0, 800.0] {
        let mut harness = long_tabs(width);
        let tab = harness.rect_of(Role::Tab, NAME);
        assert!(tab.width() <= width.min(240.0) + 0.5, "{width}: {tab:?}");
        assert!(tab.left() >= 0.0 && tab.right() <= width + 8.5, "{tab:?}");
        let drawn = painted_texts(&harness);
        assert!(
            drawn.iter().any(|run| run.shown.ends_with('…')),
            "the name is cut"
        );
        harness.hover_at(tab.center() - egui::vec2(20.0, 0.0));
        harness.run_steps(90);
        let drawn = painted_texts(&harness);
        assert!(drawn.iter().any(|run| run.text == NAME), "{width}");
    }
}

// RC-TABS-1.4: the selected tab stays in sight when the strip gets narrower.
#[test]
fn a_narrower_strip_keeps_the_selected_tab_in_sight() {
    let mut harness = long_tabs(800.0);
    harness.click(Role::Tab, "Ideas").run_steps(4);
    harness.state_mut().0 = 260.0;
    harness.run_steps(30);
    let tab = harness.rect_of(Role::Tab, "Ideas");
    assert!(tab.left() >= 0.0 && tab.right() <= 268.5, "{tab:?}");
}

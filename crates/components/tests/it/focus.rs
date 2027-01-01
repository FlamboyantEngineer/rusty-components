//! What takes focus shows, in every scrolling place (specs/FOCUS.md).

use std::collections::BTreeSet;

use egui::{Key, Modifiers, Rect, Role, vec2};
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};
use rusty_components::{
    Accordion, Button, CharacterCategory, CharacterGrid, Dialog, GridCharacter, Input, ListView,
    ListViewEntry, ListViewItem, Menubar, MultiDateField, NumberField, Outline, OutlineHeading,
    PinInput, ScrollRegion, SearchField, SegmentedChoice, TextField, Theme, ToolbarRow, Tree,
    TreeNode, TreeState,
};

use super::drawing::rects;
#[cfg(feature = "conversation")]
use super::support::key_event;
use super::support::{Drive as _, page_of, wheel_event, window, window_of};

fn focused(harness: &Harness<'_, impl Sized>) -> Option<(String, Rect)> {
    harness
        .query_by(|node| node.is_focused() && node.label().is_some())
        .map(|node| {
            let label = node.accesskit_node().label().unwrap_or_default();
            (label, node.rect())
        })
}

// RC-FOCUS-1.3: Tab through a dialog taller than the window keeps the focused field on screen.
#[test]
fn a_dialog_scrolls_to_the_field_that_takes_focus() {
    let mut harness = window_of(
        vec2(600.0, 400.0),
        vec![String::new(); 14],
        |ui, values: &mut Vec<String>| {
            let mut open = true;
            Dialog::new("d")
                .title("Record")
                .show(ui.ctx(), &mut open, |ui, _| {
                    for (index, value) in values.iter_mut().enumerate() {
                        TextField::new(format!("f{index}"), value).show(ui);
                    }
                });
        },
    );
    harness.run();
    let mut seen = Vec::new();
    for _ in 0..16 {
        harness.press(Key::Tab).run();
        if let Some((label, rect)) = focused(&harness)
            && label.starts_with('f')
        {
            assert!(
                rect.top() >= 0.0 && rect.bottom() <= 400.0,
                "{label} has focus out of view, at {rect:?}"
            );
            seen.push(label);
        }
    }
    assert!(seen.contains(&"f13".to_owned()), "{seen:?}");
}

// RC-FOCUS-1.3: the same in a scroll region, in both directions, for each kind of control.
#[test]
fn a_scroll_region_scrolls_to_what_takes_focus() {
    let mut harness = window_of(
        vec2(400.0, 300.0),
        (String::new(), String::new(), String::new(), None),
        |ui, (text, search, pin, number): &mut (String, String, String, _)| {
            ScrollRegion::new("Page").max_height(280.0).show(ui, |ui| {
                for index in 0..9 {
                    ui.add(Button::new(format!("b{index}")));
                }
                TextField::new("Text", text).show(ui);
                for index in 10..19 {
                    ui.add(Button::new(format!("b{index}")));
                }
                SearchField::new("Search", search).show(ui);
                for index in 20..29 {
                    ui.add(Button::new(format!("b{index}")));
                }
                PinInput::new("Pin", pin, 4).show(ui);
                for index in 30..39 {
                    ui.add(Button::new(format!("b{index}")));
                }
                NumberField::new("Number", number).show(ui);
            });
        },
    );
    harness.run();
    let mut count = 0;
    for (modifiers, steps) in [(Modifiers::NONE, 44), (Modifiers::SHIFT, 40)] {
        for _ in 0..steps {
            harness.press_with(modifiers, Key::Tab).run();
            if let Some((label, rect)) = focused(&harness)
                && label != "Page"
            {
                assert!(
                    rect.top() >= -0.5 && rect.bottom() <= 300.0,
                    "{label} has focus out of view, at {rect:?}"
                );
                count += 1;
            }
        }
    }
    assert!(count > 70, "{count}");
}

// RC-FOCUS-1.3: a link in the text of a Markdown document, in a paragraph, a list or at the
// end of a long text, scrolls into view too, in both directions.
#[cfg(feature = "conversation")]
#[test]
fn a_page_scrolls_to_the_link_that_takes_focus() {
    let filler = "Plain words.\n\n".repeat(12);
    let words = "word ".repeat(60);
    let text = format!(
        "[one](https://example.com/1)\n\n{filler}{words}[two](https://example.com/2)\n\n{filler}\
         - an item\n- [three](https://example.com/3)\n\n{filler}\
         [four](https://example.com/4)"
    );
    let mut harness = window(vec2(400.0, 300.0), move |ui| {
        egui::ScrollArea::vertical()
            .max_height(280.0)
            .show(ui, |ui| {
                let _ = rusty_components::Markdown::new("page", &text).show(ui);
            });
    });
    harness.run();
    let mut seen = Vec::new();
    for modifiers in [Modifiers::NONE, Modifiers::SHIFT] {
        for _ in 0..8 {
            harness.press_with(modifiers, Key::Tab).run();
            if let Some((label, rect)) = focused(&harness) {
                assert!(
                    egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(400.0, 300.0))
                        .expand(0.5)
                        .contains_rect(rect),
                    "{label} has focus out of view, at {rect:?}"
                );
                seen.push(label);
            }
        }
    }
    for label in ["one", "two", "three", "four"] {
        assert!(
            seen.iter().filter(|seen| *seen == label).count() >= 2,
            "{label} in {seen:?}"
        );
    }
}

#[cfg(feature = "conversation")]
/// A page whose last field, far below the edge, takes focus as it is first drawn. The state is
/// whether it is drawn and how often it still asks for focus.
fn page_with_a_focused_end(asks_after: bool) -> Harness<'static, (bool, u8)> {
    window_of(
        vec2(400.0, 300.0),
        (false, 3),
        move |ui, (drawn, asks): &mut (bool, u8)| {
            egui::ScrollArea::vertical()
                .max_height(280.0)
                .show(ui, |ui| {
                    if ui.add(Button::new("Add")).clicked() {
                        *drawn = true;
                    }
                    ui.add_space(900.0);
                    if !*drawn {
                        return;
                    }
                    let id = egui::Id::unique("end");
                    // More than once: a clicked button takes focus back as its click ends.
                    let ask = *asks > 0;
                    *asks = asks.saturating_sub(1);
                    if ask && !asks_after {
                        ui.memory_mut(|memory| memory.request_focus(id));
                    }
                    rusty_components::MessageComposer::new("end-composer")
                        .label("End")
                        .input_id(id)
                        .show(ui);
                    if ask && asks_after {
                        ui.memory_mut(|memory| memory.request_focus(id));
                    }
                });
        },
    )
}

// RC-FOCUS-1.3: a field that takes focus by itself as the page opens leaves the page at its top,
// whether it asks before or after it draws; Tab then scrolls as ever.
#[cfg(feature = "conversation")]
#[test]
fn a_page_stays_at_its_top_when_a_field_takes_focus_as_it_opens() {
    for asks_after in [false, true] {
        for steps_before in [0, 5] {
            let mut harness = page_with_a_focused_end(asks_after);
            harness.run_steps(steps_before);
            harness.state_mut().0 = true;
            harness.run_steps(12);
            let field = harness.get_by_role_and_label(Role::MultilineTextInput, "End");
            assert!(field.is_focused());
            assert!(field.rect().top() > 800.0, "{:?}", field.rect());
            harness.press_with(Modifiers::SHIFT, Key::Tab).run();
            harness.press(Key::Tab).run();
            let field = harness.get_by_role_and_label(Role::MultilineTextInput, "End");
            assert!(field.is_focused());
            assert!(field.rect().bottom() <= 300.0, "{:?}", field.rect());
        }
    }
}

// RC-FOCUS-1.3: a field that a press adds and focuses scrolls into view.
#[cfg(feature = "conversation")]
#[test]
fn a_field_added_by_a_press_scrolls_into_view() {
    for asks_after in [false, true] {
        let mut harness = page_with_a_focused_end(asks_after);
        harness.run();
        harness.click_label("Add").run();
        let field = harness.get_by_role_and_label(Role::MultilineTextInput, "End");
        assert!(field.is_focused());
        assert!(field.rect().bottom() <= 300.0, "{:?}", field.rect());
    }
}

// RC-FOCUS-1.3: a press focuses a control that is partly out of view without moving it.
#[test]
fn a_press_does_not_move_the_control_it_focuses() {
    let mut harness = window_of(vec2(400.0, 300.0), String::new(), |ui, text| {
        egui::ScrollArea::vertical()
            .max_height(100.0)
            .show(ui, |ui| {
                ui.add_space(55.0);
                TextField::new("Text", text).show(ui);
                ui.add_space(200.0);
            });
    });
    harness.run();
    let before = harness.rect_of(Role::TextInput, "Text");
    let at = egui::pos2(before.center().x, before.top() + 4.0);
    assert!(
        before.bottom() > 108.0 && before.top() < 104.0,
        "{before:?}"
    );
    harness.hover_at(at);
    harness.drag_at(at);
    harness.run();
    harness.drop_at(at);
    harness.run();
    assert!(harness.has_focus(Role::TextInput, "Text"));
    assert_eq!(harness.rect_of(Role::TextInput, "Text"), before);
}

/// A toolbar of every kind of control between two buttons.
fn toolbar() -> Harness<'static, (String, i32)> {
    let mut harness = window_of(
        vec2(900.0, 200.0),
        ("ab".to_owned(), 0),
        |ui, (text, side): &mut (String, i32)| {
            ui.add(Button::new("before"));
            ToolbarRow::new("tools").label("Tools").show(ui, |row| {
                row.leading(|ui| {
                    ui.add(Button::new("Undo"));
                    ui.add(Button::new("Redo"));
                    ui.add(Input::new(text).label("Name").width(80.0));
                    ui.add(SegmentedChoice::new(side, [(0, "Left"), (1, "Right")]));
                    ui.add(Button::new("Print"));
                });
                row.trailing(|ui| ui.add(Button::new("Share")));
            });
            ui.add(Button::new("after"));
        },
    );
    harness.run();
    harness
}

/// The names focus is on after each of `keys`.
fn walk<S>(harness: &mut Harness<'_, S>, keys: &[(Modifiers, Key)]) -> Vec<String> {
    let mut seen = Vec::new();
    for (modifiers, key) in keys {
        harness.press_with(*modifiers, *key).run_steps(4);
        seen.push(focused(harness).map(|(label, _)| label).unwrap_or_default());
    }
    seen
}

const TAB: (Modifiers, Key) = (Modifiers::NONE, Key::Tab);
const BACK: (Modifiers, Key) = (Modifiers::SHIFT, Key::Tab);
const RIGHT: (Modifiers, Key) = (Modifiers::NONE, Key::ArrowRight);
const LEFT: (Modifiers, Key) = (Modifiers::NONE, Key::ArrowLeft);

// RC-FOCUS-1.6, RC-LAYOUT-2.6: a toolbar is one Tab stop, where focus was last; the arrows walk
// its controls and stop at its ends.
#[test]
fn a_toolbar_is_one_tab_stop() {
    let mut harness = toolbar();
    assert_eq!(
        walk(&mut harness, &[TAB, TAB, TAB, BACK, RIGHT, TAB, BACK, BACK]),
        [
            "before", "Undo", "after", "Undo", "Redo", "after", "Redo", "before"
        ]
    );
    assert_eq!(
        walk(&mut harness, &[TAB, LEFT, LEFT]),
        ["Redo", "Undo", "Undo"]
    );
}

// RC-FOCUS-1.1, RC-FOCUS-1.6: a control that an arrow or Tab brought focus to shows its ring.
#[test]
fn a_toolbar_shows_the_ring_of_the_control_with_focus() {
    let mut harness = toolbar();
    let ring = |harness: &Harness<'_, (String, i32)>, name: &str| {
        let around = harness.rect_of_label(name).expand(6.0);
        let color = Theme::of_ctx(&harness.ctx).focus();
        rects(&harness.output().shapes)
            .any(|rect| rect.stroke.color == color && around.contains_rect(rect.rect))
    };
    walk(&mut harness, &[TAB, TAB, RIGHT]);
    assert!(ring(&harness, "Redo"));
    walk(&mut harness, &[TAB, BACK]);
    assert!(ring(&harness, "Redo"));
    assert!(!ring(&harness, "Undo"));
}

// RC-FOCUS-1.6: a text field and a group of radios keep the arrows; an arrow that points out of
// the text, and Tab, go on to the next control, so every control is in reach.
#[test]
fn a_toolbar_leaves_the_arrows_to_controls_that_use_them() {
    let mut harness = toolbar();
    walk(&mut harness, &[TAB, TAB, RIGHT, RIGHT]);
    assert_eq!(
        focused(&harness).map(|(label, _)| label).as_deref(),
        Some("Name")
    );
    walk(&mut harness, &[(Modifiers::NONE, Key::End)]);
    assert_eq!(walk(&mut harness, &[LEFT, LEFT]), ["Name", "Name"]);
    assert_eq!(walk(&mut harness, &[LEFT]), ["Redo"]);
    assert_eq!(walk(&mut harness, &[RIGHT, TAB]), ["Name", "Left"]);
    assert_eq!(walk(&mut harness, &[RIGHT]), ["Right"]);
    assert_eq!(harness.state().1, 1);
    assert_eq!(
        walk(&mut harness, &[TAB, RIGHT, RIGHT, TAB, BACK]),
        ["Print", "Share", "Share", "after", "Share"]
    );
}

// RC-FOCUS-1.6: Tab goes round the page from a toolbar at its end, either way.
#[test]
fn tab_goes_round_from_a_toolbar_at_the_edge_of_the_page() {
    let mut harness = window(vec2(400.0, 200.0), |ui| {
        for name in ["first", "last"] {
            ToolbarRow::new(name).show(ui, |row| {
                row.leading(|ui| {
                    ui.add(Button::new(format!("{name} a")));
                    ui.add(Button::new(format!("{name} b")));
                });
            });
        }
    });
    harness.run();
    assert_eq!(
        walk(&mut harness, &[TAB, TAB, TAB, BACK, BACK]),
        ["first a", "last a", "first a", "last a", "first a"]
    );
}

/// The scrolling control whose text starts with `name`.
#[cfg(all(feature = "compare", feature = "math"))]
fn scroller<'t>(harness: &'t Harness<'_>, name: &'t str, role: Role) -> egui_kittest::Node<'t> {
    let by = egui_kittest::kittest::By::new().role(role);
    harness.get(by.predicate(move |node| {
        let text = node.label().or_else(|| node.value());
        text.is_some_and(|text| text.starts_with(name))
    }))
}

/// Whether the control with focus keeps it while `keys` scroll it, with a button on every side.
#[cfg(all(feature = "compare", feature = "math"))]
fn assert_keeps_focus(
    show: impl Fn(&mut egui::Ui) + 'static,
    name: &str,
    role: Role,
    keys: &[Key],
) {
    let mut harness = window(vec2(900.0, 700.0), move |ui| {
        ui.add(Button::new("above"));
        ui.horizontal(|ui| {
            ui.add(Button::new("left"));
            ui.allocate_ui(vec2(500.0, 300.0), |ui| ui.vertical(&show));
            ui.add(Button::new("right"));
        });
        ui.add(Button::new("below"));
    });
    harness.run();
    scroller(&harness, name, role).focus();
    harness.run();
    assert!(scroller(&harness, name, role).is_focused(), "{name}");
    for key in keys {
        harness.press(*key).run();
        let kept = scroller(&harness, name, role).is_focused();
        assert!(kept, "{name} lost the focus to {key:?}");
    }
}

// RC-FOCUS-1.7: the arrows that scroll focused code, math, a diff or a merge side leave the focus
// on it.
#[cfg(all(feature = "compare", feature = "math"))]
#[test]
fn arrows_that_scroll_leave_the_focus() {
    let long = "a long line of plain words that goes on ".repeat(12);
    let sides = [Key::ArrowRight, Key::ArrowLeft];
    let all = [
        Key::ArrowRight,
        Key::ArrowLeft,
        Key::ArrowDown,
        Key::ArrowUp,
    ];
    let text = long.clone();
    assert_keeps_focus(
        move |ui| {
            let _ = rusty_components::CodeBlock::new(&text).show(ui);
        },
        "a long line",
        Role::Label,
        &sides,
    );
    let source = "x + ".repeat(120) + "x";
    assert_keeps_focus(
        move |ui| {
            let _ = rusty_components::MathPreview::new(&source).show(ui);
        },
        "x + x",
        Role::Math,
        &sides,
    );
    let new = format!("{long}\nmore");
    let old = long.clone();
    assert_keeps_focus(
        move |ui| {
            let _ = rusty_components::TextDiff::new(&old, &new)
                .layout(rusty_components::TextDiffLayout::Split)
                .show(ui);
        },
        "Before",
        Role::Group,
        &all,
    );
    assert_keeps_focus(
        move |ui| {
            let ours = format!("{long} ours");
            let theirs = format!("{long} theirs");
            let _ = rusty_components::MergeView::new("merge", &long, &ours, &theirs).show(ui);
        },
        "Ours",
        Role::Group,
        &all,
    );
}

fn tabbed_to<S>(harness: &mut Harness<'_, S>, label: &str) -> Rect {
    for _ in 0..6 {
        harness.press(Key::Tab).run();
        if focused(harness).is_some_and(|(name, _)| name == label) {
            break;
        }
    }
    let (name, rect) = focused(harness).unwrap_or((String::new(), Rect::NOTHING));
    assert_eq!(name, label, "tabbed to {label}");
    rect
}

// RC-FOCUS-1.2: a free-standing control draws the 2 px ring clear of its box (shadcn: a 1 px ring
// and a translucent 3 px halo); a row that fills its container draws the 2 px ring inside; a
// checkbox draws a 2 px outline 2 px off its mark.
#[test]
fn focus_rings_take_their_place() {
    for flavor in [rusty_theme::Flavor::Reference, rusty_theme::Flavor::Shadcn] {
        let mut harness = Harness::new_ui(|ui| {
            let _ = ui.add(Button::new("Save"));
        });
        rusty_theme::set_flavor(&harness.ctx, flavor);
        harness.run();
        let button = tabbed_to(&mut harness, "Save");
        let focus = Theme::of_ctx(&harness.ctx).focus();
        let shapes = &harness.output().shapes;
        match flavor {
            rusty_theme::Flavor::Reference => {
                assert_eq!(
                    crate::drawing::rings_in(shapes, focus),
                    [(button.expand(4.0), 2.0)]
                );
            }
            rusty_theme::Flavor::Shadcn => {
                assert_eq!(
                    crate::drawing::rings_in(shapes, focus),
                    [(button.expand(1.0), 1.0)]
                );
                assert_eq!(
                    crate::drawing::rings_in(shapes, focus.gamma_multiply(0.45)),
                    [(button.expand(3.0), 2.0)]
                );
            }
        }
    }
    let mut tabs = page_of(0, |ui, current: &mut usize| {
        ui.add(rusty_components::Tabs::new(
            current,
            [(0, "Overview"), (1, "Activity")],
        ));
    });
    tabs.run();
    let tab = tabbed_to(&mut tabs, "Overview");
    let focus = Theme::of_ctx(&tabs.ctx).focus();
    assert_eq!(
        crate::drawing::rings_in(&tabs.output().shapes, focus),
        [(tab, 2.0)],
        "inside the tab"
    );
    let mut check = page_of(false, |ui, on: &mut bool| {
        ui.add(rusty_components::Checkbox::new(on, "Remember me"));
    });
    check.run();
    let row = tabbed_to(&mut check, "Remember me");
    let theme = Theme::of_ctx(&check.ctx);
    let mark = rusty_components::Size::Md.mark_size(theme.tokens);
    let rings = crate::drawing::rings_in(&check.output().shapes, theme.focus());
    let [(ring, width)] = rings.as_slice() else {
        panic!("one outline: {rings:?}");
    };
    assert!((width - 2.0).abs() < 0.01);
    assert!(
        (ring.width() - (mark + 8.0)).abs() < 0.01 && (ring.height() - (mark + 8.0)).abs() < 0.01,
        "2 px off the {mark} px mark: {ring:?}"
    );
    assert!(
        (ring.left() - (row.left() - 4.0)).abs() < 0.5,
        "{ring:?} by {row:?}"
    );
}

/// The place of a control with keyboard focus, or of the active descendant of a grid with it.
fn focused_place(harness: &Harness<'_>) -> Option<(String, Rect)> {
    let node = harness.query_by(|node| node.is_focused() && node.label().is_some())?;
    let label = node.accesskit_node().label().unwrap_or_default();
    if let Some(active) = node.accesskit_node().active_descendant() {
        let name = active.label()?;
        let place = harness.query_by_label(&name)?.rect();
        return Some((name, place));
    }
    Some((label, node.rect()))
}

/// Shows `widget` below the edge of a page 60 points high, moves focus into it with Tab and on
/// with `keys`, and checks that the page shows what has focus each time.
fn assert_page_follows(name: &str, widget: impl Fn(&mut egui::Ui) + 'static, keys: &[Key]) {
    let mut harness = window(vec2(400.0, 300.0), move |ui| {
        egui::ScrollArea::vertical()
            .max_height(60.0)
            .show(ui, |ui| {
                ui.add(Button::new("above"));
                ui.add_space(120.0);
                widget(ui);
            });
    });
    harness.run();
    harness.focus_label("above").run();
    let mut seen = Vec::new();
    for key in std::iter::once(&Key::Tab).chain(keys) {
        harness.press(*key).run();
        let Some((label, rect)) = focused_place(&harness) else {
            continue;
        };
        assert!(
            rect.top() >= -0.5 && rect.center().y <= 68.0,
            "{name}: {key:?} gave {label} focus out of view, at {rect:?}"
        );
        seen.push(label);
    }
    assert_eq!(seen.len(), keys.len() + 1, "{name}: {seen:?}");
}

// RC-FOCUS-1.3: a widget that scrolls its own content leaves the page around it to scroll.
#[test]
fn a_page_scrolls_to_what_takes_focus_in_a_widget_that_scrolls() {
    use rusty_components::{
        ListView, ListViewItem, NavigationRail, RailItem, Tabs, Tree, TreeNode, TreeState,
    };
    assert_page_follows(
        "Tabs",
        |ui| {
            let mut tab = 0;
            let _ = Tabs::new(&mut tab, [(0, "One"), (1, "Two"), (2, "Three")]).show(ui);
        },
        &[Key::ArrowRight, Key::Home],
    );
    assert_page_follows(
        "ListView",
        |ui| {
            let rows = ["Apples", "Pears", "Plums"].map(|name| ListViewItem::new(name, name));
            let entries: Vec<_> = rows.into_iter().map(Into::into).collect();
            let _ = ListView::new("list").show(
                ui,
                &entries,
                &mut std::collections::BTreeSet::new(),
                |_, _| {},
            );
        },
        &[Key::ArrowDown, Key::End, Key::Home],
    );
    #[cfg(feature = "data-views")]
    {
        use rusty_components::{SelectionMode, Table, TableColumn, TableState};
        assert_page_follows(
            "Table",
            |ui| {
                let rows = ["Row 1", "Row 2", "Row 3", "Row 4"];
                let columns = [TableColumn::new("name", "Name", |row: &&str| (*row).into())];
                let _ = Table::new("Rows", &rows, &columns, |row| (*row).to_owned())
                    .selection_mode(SelectionMode::Multiple)
                    .show(ui, &mut TableState::default());
            },
            &[Key::ArrowDown, Key::End],
        );
    }
    assert_page_follows(
        "NavigationRail",
        |ui| {
            ui.set_max_height(150.0);
            let _ = NavigationRail::new("rail", "Main", &mut false).show(ui, |rail| {
                let _ = rail.item(RailItem::new("Inbox"));
                let _ = rail.item(RailItem::new("Sent"));
            });
        },
        &[Key::ArrowDown],
    );
    assert_page_follows(
        "Tree",
        |ui| {
            let nodes = ["Ash", "Beech", "Cedar"].map(|name| TreeNode::new(name, name));
            let _ = Tree::new("tree", "Trees").max_height(90.0).show(
                ui,
                &nodes,
                &mut TreeState::default(),
                |_, _| {},
            );
        },
        &[Key::ArrowDown, Key::End],
    );
}

// RC-FOCUS-1.3: Down from the emoji search shows the emoji it reaches, and so do the arrows.
#[test]
fn a_page_scrolls_to_the_emoji_that_takes_focus() {
    let mut harness = window(vec2(500.0, 500.0), |ui| {
        egui::ScrollArea::vertical()
            .max_height(60.0)
            .show(ui, |ui| {
                ui.add_space(120.0);
                let _ = rusty_components::EmojiPicker::new("emoji").show(ui);
            });
    });
    harness.run();
    harness.get_by_role(Role::SearchInput).focus();
    harness.run();
    for key in [Key::ArrowDown, Key::ArrowDown, Key::ArrowRight] {
        // The reader scrolls the page away in between.
        harness.event(egui::Event::PointerMoved(egui::pos2(20.0, 20.0)));
        harness.event(wheel_event(vec2(0.0, 500.0)));
        harness.run();
        harness.press(key).run();
        let (label, rect) = focused_place(&harness).expect("an active emoji");
        assert!(
            rect.top() >= -0.5 && rect.center().y <= 68.0,
            "{label} is out of view, at {rect:?}"
        );
    }
}

// RC-FOCUS-1.3: a widget that scrolls, after the control that took focus, leaves the page alone.
#[test]
fn a_list_after_the_focused_control_does_not_move_the_page() {
    let mut harness = window(vec2(400.0, 300.0), |ui| {
        egui::ScrollArea::vertical()
            .max_height(100.0)
            .show(ui, |ui| {
                for index in 0..8 {
                    ui.add(Button::new(format!("b{index}")));
                }
                let _ = rusty_components::ScrollRegion::new("After")
                    .max_height(60.0)
                    .show(ui, |ui| ui.add_space(300.0));
            });
    });
    harness.run();
    for index in 0..8 {
        harness.press(Key::Tab).run();
        let (label, rect) = focused(&harness).expect("a focused button");
        assert_eq!(label, format!("b{index}"));
        assert!(
            rect.top() >= -0.5 && rect.bottom() <= 108.5,
            "{label} at {rect:?}"
        );
    }
}

/// The focus rings on screen.
fn rings<S>(harness: &Harness<'_, S>) -> Vec<Rect> {
    let color = Theme::of_ctx(&harness.ctx).focus();
    let shapes = &harness.output().shapes;
    rects(shapes)
        .filter(|rect| rect.stroke.color == color)
        .map(|rect| rect.rect)
        .collect()
}

/// Checks that Tab, then each of `keys`, leaves one ring, at the control with focus, and that a
/// press on that control takes it away.
fn assert_rings_follow(name: &str, keys: &[Key], show: impl FnMut(&mut egui::Ui) + 'static) {
    let mut harness = window(vec2(600.0, 400.0), show);
    harness.run();
    assert_eq!(rings(&harness), [], "{name} before a key");
    let mut last = Rect::NOTHING;
    for key in [Key::Tab].iter().chain(keys) {
        harness.press(*key).run();
        let ring = rings(&harness);
        assert_eq!(ring.len(), 1, "{name} after {key:?}: {ring:?}");
        assert_ne!(ring[0], last, "{name} after {key:?}: the ring moves");
        last = ring[0];
        let (_, rect) = focused(&harness).expect("a control with focus");
        assert!(ring[0].intersects(rect), "{name}: {ring:?} at {rect:?}");
    }
    harness.hover_at(last.center());
    harness.drag_at(last.center());
    harness.run();
    harness.drop_at(last.center());
    harness.run();
    assert_eq!(rings(&harness), [], "{name} after a press");
}

// RC-FOCUS-1.1: a key that moves focus within a group shows the ring where it goes, a press none.
#[test]
fn the_ring_follows_the_arrows_in_every_group() {
    use rusty_components::{
        CardGrid, CardGridItem, ListView, ListViewEntry, ListViewItem, RatingField, SelectionMode,
        Tabs,
    };
    let right = [Key::ArrowRight, Key::ArrowRight, Key::ArrowLeft];
    let down = [Key::ArrowDown, Key::ArrowDown, Key::ArrowUp];
    let mut tab = 0;
    assert_rings_follow("tabs", &right, move |ui| {
        ui.add(Tabs::new(&mut tab, [(0, "One"), (1, "Two"), (2, "Three")]));
    });
    let mut side = 0;
    assert_rings_follow("segmented choice", &right, move |ui| {
        let options = [(0, "One"), (1, "Two"), (2, "Three")];
        ui.add(SegmentedChoice::new(&mut side, options));
    });
    let mut rating = Some(1.0);
    assert_rings_follow("rating", &right, move |ui| {
        let _ = RatingField::new("Rating", &mut rating).show(ui);
    });
    let mut chosen = std::collections::BTreeSet::new();
    let rows = ["a", "b", "c"].map(|key| ListViewEntry::from(ListViewItem::new(key, key)));
    assert_rings_follow("list", &down, move |ui| {
        let _ = ListView::new("list")
            .label("Rows")
            .show(ui, &rows, &mut chosen, |_, _| {});
    });
    let mut chosen = std::collections::BTreeSet::new();
    let cards = ["a", "b", "c"].map(|key| CardGridItem::new(key, key));
    assert_rings_follow("cards", &right, move |ui| {
        let _ = CardGrid::new("cards")
            .label("Cards")
            .selection_mode(SelectionMode::Multiple)
            .min_item_width(150.0)
            .show(ui, &cards, &mut chosen, |ui, _, _| {
                ui.label("bed");
            });
    });
}

/// Checks that `key` moves the focus within the group `name`, which `tabs` Tabs reach, and that it
/// moves nothing while a modifier is held.
fn assert_only_a_bare_key_moves(
    name: &str,
    tabs: usize,
    key: Key,
    show: impl FnMut(&mut egui::Ui) + 'static,
) {
    let mut harness = Harness::builder()
        .with_size(vec2(600.0, 400.0))
        // The emoji picker's pictures come in over about ten frames (RC-EMOJI-PICKER-1.6).
        .with_max_steps(16)
        .build_ui(show);
    harness.run();
    for _ in 0..tabs {
        harness.press(Key::Tab).run();
    }
    let (first, _) = focused(&harness).expect("the group takes focus");
    for modifiers in [Modifiers::COMMAND, Modifiers::ALT, Modifiers::SHIFT] {
        harness.press_with(modifiers, key).run();
        let (now, _) = focused(&harness).expect("the focus stays in the group");
        assert_eq!(now, first, "{name} with {modifiers:?}");
    }
    harness.press(key).run();
    let (now, _) = focused(&harness).expect("the focus stays in the group");
    assert_ne!(now, first, "{name} moves with the key alone");
}

// RC-FOCUS-1.8: an arrow, Home or End held with a modifier is somebody else's shortcut.
#[test]
fn a_group_leaves_an_arrow_with_a_modifier_alone() {
    use rusty_components::{NavigationRail, RailItem, RatingField, Tabs};
    let options = [(0, "One"), (1, "Two"), (2, "Three")];
    for key in [Key::ArrowRight, Key::End] {
        let mut tab = 0;
        assert_only_a_bare_key_moves("tabs", 1, key, move |ui| {
            ui.add(Tabs::new(&mut tab, options));
        });
    }
    let mut side = 0;
    assert_only_a_bare_key_moves("segments", 1, Key::ArrowRight, move |ui| {
        ui.add(SegmentedChoice::new(&mut side, options));
    });
    let mut rating = Some(1.0);
    assert_only_a_bare_key_moves("a rating", 1, Key::ArrowUp, move |ui| {
        let _ = RatingField::new("Rating", &mut rating).show(ui);
    });
    for key in [Key::ArrowDown, Key::End] {
        assert_only_a_bare_key_moves("a rail", 2, key, |ui| {
            let _ = NavigationRail::new("rail", "Main", &mut false).show(ui, |rail| {
                let _ = rail.item(RailItem::new("Inbox"));
                let _ = rail.item(RailItem::new("Archive"));
            });
        });
    }
}

/// Checks that a click on `item` of a group leaves the focus there without a ring, on a page that
/// reads the focus before the group draws, that `key` then moves on to `next`, and that Tab leaves
/// for the control after the group.
fn assert_a_click_keeps_focus(
    item: (Role, &str),
    key: Key,
    next: &str,
    mut show: impl FnMut(&mut egui::Ui) + 'static,
) {
    let mut harness = window_of(vec2(600.0, 400.0), 0, move |ui, read: &mut usize| {
        let focused = ui.memory(egui::Memory::focused);
        *read += usize::from(focused.and_then(|id| ui.ctx().read_response(id)).is_some());
        ui.add(Button::new("Before"));
        show(ui);
        ui.add(Button::new("After"));
    });
    harness.run();
    // The focus stands in the group already, or on nothing.
    for tabs in [0, 2] {
        for _ in 0..tabs {
            harness.press(Key::Tab).run();
        }
        harness.click(item.0, item.1).run();
        // The border of a box under the pointer has the color of the ring.
        harness.hover_at(egui::pos2(590.0, 390.0));
        harness.run();
        let place = focused(&harness).map(|(label, _)| label);
        assert_eq!(place.as_deref(), Some(item.1), "after {tabs} Tabs");
        assert_eq!(rings(&harness), [], "a click shows no ring on {}", item.1);
        harness.press(key).run();
        let place = focused(&harness).map(|(label, _)| label);
        assert_eq!(place.as_deref(), Some(next), "{key:?} after the click");
        harness.ctx.memory_mut(|memory| {
            if let Some(id) = memory.focused() {
                memory.surrender_focus(id);
            }
        });
        harness.run();
    }
    assert!(*harness.state() > 0, "the page read the focused control");
}

// RC-FOCUS-1.9: a click on a tab, a segment, a grid cell or a group's checkbox focuses it.
#[test]
fn a_click_in_a_group_leaves_the_focus_on_what_was_clicked() {
    use rusty_components::{Choice, GridSizePicker, MultiChoiceGroup, Tabs};
    let options = [(0, "One"), (1, "Two"), (2, "Three")];
    let mut tab = 0;
    assert_a_click_keeps_focus((Role::Tab, "Two"), Key::ArrowRight, "Three", move |ui| {
        ui.add(Tabs::new(&mut tab, options));
    });
    let mut side = 0;
    assert_a_click_keeps_focus(
        (Role::RadioButton, "Two"),
        Key::ArrowRight,
        "Three",
        move |ui| {
            ui.add(SegmentedChoice::new(&mut side, options));
        },
    );
    assert_a_click_keeps_focus(
        (Role::Cell, "2 rows by 2 columns"),
        Key::ArrowRight,
        "2 rows by 3 columns",
        |ui| {
            let _ = GridSizePicker::new().show(ui);
        },
    );
    // The host keeps nothing ticked: a ticked box's border has the color of the ring.
    assert_a_click_keeps_focus((Role::CheckBox, "Tue"), Key::Tab, "After", |ui| {
        let _ = MultiChoiceGroup::new("Days", &mut Vec::new())
            .choice(Choice::new("mon", "Mon"))
            .choice(Choice::new("tue", "Tue"))
            .show(ui);
    });
}

// RC-FOCUS-1.9: a plain button and a checkbox of its own take no focus from a click.
#[test]
fn a_click_on_a_plain_button_takes_no_focus() {
    let mut harness = page_of(false, |ui, ticked: &mut bool| {
        ui.add(Button::new("Save"));
        ui.add(rusty_components::Checkbox::new(ticked, "Done"));
    });
    harness.run();
    for name in ["Save", "Done"] {
        harness.click_label(name).run();
        assert_eq!(focused(&harness), None, "{name}");
    }
    assert!(*harness.state());
}

// RC-FOCUS-1.2: 2 px of the page's color stand between a control and its ring, so that the ring
// shows around a button filled with the accent, which the light theme draws in the ring's color.
#[test]
fn a_gap_parts_the_ring_from_a_filled_button() {
    let mut harness = Harness::new_ui(|ui| {
        let _ = ui.add(Button::new("Save").variant(rusty_components::Variant::Primary));
    });
    harness.run();
    let button = tabbed_to(&mut harness, "Save");
    let theme = Theme::of_ctx(&harness.ctx);
    let shapes = &harness.output().shapes;
    assert_eq!(
        crate::drawing::rings_in(shapes, theme.canvas()),
        [(button.expand(2.0), 2.0)]
    );
    assert_eq!(
        crate::drawing::rings_in(shapes, theme.focus()),
        [(button.expand(4.0), 2.0)]
    );
}

/// Focus on the button "Act k3" of the item `k3` stays on it when the item before leaves and when
/// one arrives.
fn check_focus_stays_in_its_item(what: &str, show: fn(&mut egui::Ui, &[String])) {
    let items: Vec<String> = (0..6).map(|item| format!("k{item}")).collect();
    let mut harness = window_of(
        egui::vec2(900.0, 700.0),
        items,
        move |ui, items: &mut Vec<String>| show(ui, items),
    );
    harness.run();
    harness.focus(Role::Button, "Act k3").run();
    harness.state_mut().remove(0);
    harness.run();
    let left = focused(&harness).map(|(name, _)| name);
    assert_eq!(left.as_deref(), Some("Act k3"), "{what}: k0 left");
    harness.state_mut().insert(0, "new".to_owned());
    harness.run();
    let arrived = focused(&harness).map(|(name, _)| name);
    assert_eq!(arrived.as_deref(), Some("Act k3"), "{what}: one arrived");
}

fn act(ui: &mut egui::Ui, key: &str) {
    let _ = ui.add(Button::new(format!("Act {key}")));
}

// RC-FOCUS-1.10: a control inside an item of a list keeps focus while items before it come and go.
#[test]
fn focus_stays_in_an_item_while_others_come_and_go() {
    check_focus_stays_in_its_item("list", |ui, items| {
        let entries: Vec<rusty_components::ListViewEntry> = items
            .iter()
            .map(|key| rusty_components::ListViewItem::new(key.clone(), key.clone()).into())
            .collect();
        rusty_components::ListView::new("list").show(
            ui,
            &entries,
            &mut std::collections::BTreeSet::new(),
            |ui, item| act(ui, item.key()),
        );
    });
    check_focus_stays_in_its_item("tree", |ui, items| {
        let nodes: Vec<rusty_components::TreeNode> = items
            .iter()
            .map(|key| rusty_components::TreeNode::new(key.clone(), key.clone()))
            .collect();
        rusty_components::Tree::new("tree", "Items").show(
            ui,
            &nodes,
            &mut rusty_components::TreeState::default(),
            |ui, node| act(ui, &node.id),
        );
    });
    check_focus_stays_in_its_item("card grid", |ui, items| {
        let cards: Vec<rusty_components::CardGridItem> = items
            .iter()
            .map(|key| rusty_components::CardGridItem::new(key.clone(), key.clone()))
            .collect();
        rusty_components::CardGrid::new("cards")
            .label("Items")
            .show(
                ui,
                &cards,
                &mut std::collections::BTreeSet::new(),
                |ui, item, _| act(ui, item.key()),
            );
    });
    check_focus_stays_in_its_item("overflow list", |ui, items| {
        rusty_components::OverflowList::new("row").show(
            ui,
            items,
            Clone::clone,
            |ui, key, _| act(ui, key),
            |_, _| {},
        );
    });
}

#[cfg(feature = "data-views")]
#[test]
fn focus_stays_in_a_card_while_others_come_and_go() {
    check_focus_stays_in_its_item("board", |ui, items| {
        let columns = [rusty_components::BoardColumn::new("todo", "To do")];
        rusty_components::Board::new("Chores", &columns, items, Clone::clone, |_: &String| {
            "todo".to_owned()
        })
        .show(ui, |ui, card, _| act(ui, card));
    });
}

/// Checks that Alt with `key` changes nothing in the group `name`, which `tabs` Tabs reach, and
/// that the page can still read it; then that the key alone does something.
fn assert_alt_is_left_to_the_page(
    name: &str,
    tabs: usize,
    key: Key,
    mut show: impl FnMut(&mut egui::Ui) + 'static,
) {
    let mut harness = window_of(vec2(600.0, 400.0), 0, move |ui, left: &mut usize| {
        show(ui);
        *left += usize::from(ui.input(|input| input.key_pressed(key)));
    });
    harness.run();
    for _ in 0..tabs {
        harness.press(Key::Tab).run();
    }
    let seen = |harness: &Harness<'_, usize>| -> Vec<_> {
        harness
            .query_all_by(|node| node.label().is_some() || node.value().is_some())
            .map(|node| {
                let shown = node.accesskit_node();
                (
                    shown.label(),
                    shown.value(),
                    node.is_focused(),
                    shown.data().is_expanded(),
                )
            })
            .collect()
    };
    let before = seen(&harness);
    assert!(before.iter().any(|(_, _, focused, _)| *focused), "{name}");
    harness.press_with(Modifiers::ALT, key).run();
    assert_eq!(seen(&harness), before, "{name} with Alt");
    assert!(*harness.state() > 0, "{name} leaves the key");
    harness.press(key).run();
    assert_ne!(seen(&harness), before, "{name} with the key alone");
}

// RC-FOCUS-1.8: a key of a group held with a modifier is left to the page, which may read it as a
// shortcut of its own: nothing moves, folds or steps, and the key is still there.
#[test]
fn a_group_leaves_a_key_with_alt_to_the_page() {
    let mut open = std::collections::BTreeSet::new();
    let mut state = TreeState::default();
    let nodes = [TreeNode::new("a", "Fruit").children(vec![TreeNode::new("b", "Pears")])];
    assert_alt_is_left_to_the_page("a tree", 1, Key::ArrowRight, move |ui| {
        let _ = Tree::new("tree", "Food").show(ui, &nodes, &mut state, |_, _| {});
    });
    assert_alt_is_left_to_the_page("an outline", 2, Key::ArrowLeft, |ui| {
        let headings = [
            OutlineHeading::new("a", "Fruit", 1),
            OutlineHeading::new("b", "Pears", 2),
        ];
        let _ = Outline::new("outline", &headings).show(ui);
    });
    assert_alt_is_left_to_the_page("menubar titles", 1, Key::ArrowRight, |ui| {
        Menubar::new().show(ui, |bar| {
            for title in ["File", "Edit"] {
                bar.menu(title, |menu| {
                    let _ = menu.item("New");
                });
            }
        });
    });
    assert_alt_is_left_to_the_page("an accordion", 1, Key::ArrowDown, |ui| {
        Accordion::new("sections").show(ui, |group| {
            for title in ["One", "Two"] {
                let _ = group.item(title, title, |ui| ui.label("Body"));
            }
        });
    });
    assert_alt_is_left_to_the_page("a character grid", 2, Key::ArrowRight, |ui| {
        let marks = [("§", "Section sign"), ("¶", "Pilcrow sign")];
        let marks = marks.map(|(mark, name)| GridCharacter::new(mark, name));
        let categories = [CharacterCategory::new("marks", "Marks", marks)];
        let _ = CharacterGrid::new("symbols", &categories).show(ui);
    });
    let mut days = vec!["2026-03-06".to_owned()];
    assert_alt_is_left_to_the_page("a calendar", 3, Key::ArrowRight, move |ui| {
        let _ = MultiDateField::new("Days", &mut days).show(ui);
    });
    let rows = ["a", "b", "c"].map(|key| ListViewEntry::Item(ListViewItem::new(key, key)));
    assert_alt_is_left_to_the_page("a list", 1, Key::PageDown, move |ui| {
        let _ = ListView::new("list").show(ui, &rows, &mut open, |_, _| {});
    });
}

/// The names of a group's five items, without the one the application removed.
struct Five {
    gone: Option<&'static str>,
    draw: fn(&mut egui::Ui, &[&'static str]),
}

fn five(draw: fn(&mut egui::Ui, &[&'static str])) -> Harness<'static, Five> {
    window_of(vec2(700.0, 700.0), Five { gone: None, draw }, |ui, five| {
        let names = ["Alpha", "Bravo", "Charlie", "Delta", "Echo"];
        let left: Vec<_> = names
            .into_iter()
            .filter(|name| five.gone != Some(name))
            .collect();
        ui.add(Button::new("Before"));
        ui.allocate_ui(vec2(600.0, 500.0), |ui| (five.draw)(ui, &left));
        ui.add(Button::new("After"));
    })
}

/// A collection's name, its items' role, their names' prefix and what draws the items given.
type Collection = (
    &'static str,
    Role,
    &'static str,
    fn(&mut egui::Ui, &[&'static str]),
);

/// The collections that hand focus on, each with the role and the prefix of its items' names.
const COLLECTIONS: &[Collection] = &[
    ("CardGrid", Role::Row, "", |ui, names| {
        let items: Vec<_> = names
            .iter()
            .map(|name| rusty_components::CardGridItem::new(*name, *name))
            .collect();
        let _ = rusty_components::CardGrid::new("cards").show(
            ui,
            &items,
            &mut BTreeSet::new(),
            |ui, item, _| {
                ui.label(format!("About {}", item.key()));
            },
        );
    }),
    #[cfg(feature = "conversation")]
    ("ChatList", Role::Row, "", |ui, names| {
        let chats: Vec<_> = names
            .iter()
            .map(|name| rusty_components::ChatConversation::new(*name, *name))
            .collect();
        let _ = rusty_components::ChatList::new("chats", &chats).show(ui);
    }),
    ("TagGroup", Role::Row, "", |ui, names| {
        let tags: Vec<_> = names
            .iter()
            .map(|name| rusty_components::Tag::new(*name, *name))
            .collect();
        let _ = rusty_components::TagGroup::new("Labels").show(ui, &tags, &mut BTreeSet::new());
    }),
    #[cfg(feature = "data-views")]
    ("Timeline", Role::Button, "", |ui, names| {
        let rows = [rusty_components::TimelineRow::new("row", "Row")];
        let items: Vec<_> = names
            .iter()
            .zip(1..)
            .map(|(name, at)| {
                let day = rusty_components::Date::from_days(20_000 + at * 2);
                rusty_components::TimelineItem::bar(*name, "row", *name, day, day)
            })
            .collect();
        let _ = rusty_components::Timeline::new("Plan", &rows, &items).show(ui);
    }),
    #[cfg(feature = "data-views")]
    ("DashboardGrid", Role::Button, "Resize ", |ui, names| {
        let mut layout: Vec<_> = names
            .iter()
            .zip(0..)
            .map(|(name, at)| rusty_components::DashboardItem::new(*name, 0, at, 2, 1))
            .collect();
        let _ = rusty_components::DashboardGrid::new("Overview", &mut layout)
            .columns(4)
            .row_height(60.0)
            .editing(true)
            .show(ui, |ui, item| {
                ui.label(format!("About {}", item.id));
            });
    }),
];

/// Focuses an item, by a press where assistive technology's focus reaches the tab stop only.
fn assert_takes_focus<S>(harness: &mut Harness<'_, S>, role: Role, label: &str) {
    harness.focus(role, label).run_steps(3);
    if !harness.has_focus(role, label) {
        harness.click(role, label).run_steps(3);
    }
    assert!(harness.has_focus(role, label), "{label} has the focus");
}

// RC-FOCUS-1.5, RC-CARD-5.1, RC-CHAT-LIST-5.2, RC-TAG-GROUP-1.3, RC-TIMELINE-2.4,
// RC-DASHBOARD-GRID-2.2: the item after the focused one takes its focus when the application
// removes that, or the one before it at the end.
#[test]
fn an_item_the_application_removes_hands_its_focus_on() {
    for &(widget, role, prefix, draw) in COLLECTIONS {
        for (removed, next) in [("Charlie", "Delta"), ("Echo", "Delta")] {
            let mut harness = five(draw);
            harness.run_steps(3);
            assert_takes_focus(&mut harness, role, &format!("{prefix}{removed}"));
            harness.state_mut().gone = Some(removed);
            harness.run_steps(4);
            let label = focused(&harness).map(|(label, _)| label);
            assert_eq!(
                label.as_deref(),
                Some(format!("{prefix}{next}").as_str()),
                "{widget} without {removed}"
            );
        }
    }
}

// RC-FOCUS-1.5: focus that went elsewhere stays there, also in the pass that removes the item, and
// an item that comes back does not take it.
#[test]
fn a_removed_item_leaves_the_focus_of_others_alone() {
    for &(widget, role, prefix, draw) in COLLECTIONS {
        let mut harness = five(draw);
        harness.run_steps(3);
        assert_takes_focus(&mut harness, role, &format!("{prefix}Charlie"));
        let after = harness.get_by_role_and_label(Role::Button, "After");
        after.focus();
        harness.state_mut().gone = Some("Charlie");
        harness.run_steps(4);
        harness.state_mut().gone = None;
        harness.run_steps(4);
        let label = focused(&harness).map(|(label, _)| label);
        assert_eq!(label.as_deref(), Some("After"), "{widget}");
    }
}

// RC-CHAT-LIST-5.2: Delete in a row's menu leaves the keyboard on the row that took its place.
#[cfg(feature = "conversation")]
#[test]
fn a_chat_deleted_in_its_menu_hands_its_focus_on() {
    use rusty_components::{ChatConversation, ChatList, MenuItem};
    let mut harness = window_of(
        vec2(360.0, 500.0),
        vec!["Alpha", "Bravo", "Charlie"],
        |ui, names: &mut Vec<&'static str>| {
            let chats: Vec<_> = names
                .iter()
                .map(|name| ChatConversation::new(*name, *name))
                .collect();
            let mut deleted = None;
            ui.allocate_ui(vec2(300.0, 300.0), |ui| {
                let _ = ChatList::new("chats", &chats)
                    .context_menu(|menu, chat| {
                        if menu.add(MenuItem::new("Delete")).clicked() {
                            deleted = Some(chat.id.clone());
                        }
                    })
                    .show(ui);
            });
            names.retain(|name| deleted.as_deref() != Some(name));
            ui.add(Button::new("After"));
        },
    );
    harness.run_steps(3);
    assert_takes_focus(&mut harness, Role::Row, "Bravo");
    let open_menu = key_event(Key::F10, Modifiers::SHIFT);
    harness.input_mut().events.push(open_menu);
    harness.run_steps(6);
    harness.click(Role::MenuItem, "Delete").run_steps(8);
    assert_eq!(*harness.state(), ["Alpha", "Charlie"]);
    assert_eq!(
        focused(&harness).map(|found| found.0).as_deref(),
        Some("Charlie")
    );
}

// RC-FOCUS-1.5, RC-STEPS-2.1: a step pressed to go back becomes the current one and hands its focus
// to the step beside it, so Tab goes on from there.
#[test]
fn going_back_a_step_keeps_the_place() {
    use rusty_components::{Step, Steps};
    for vertical in [false, true] {
        let mut harness = page_of("Three".to_owned(), move |ui, current: &mut String| {
            let _before = ui.button("Before");
            let names = ["One", "Two", "Three"];
            let steps = Steps::new(names.map(|name| Step::new(name, name)))
                .current(current.clone())
                .pressable(true)
                .vertical(vertical);
            if let Some(step) = steps.show(ui).action {
                *current = step;
            }
            let _after = ui.button("After");
        });
        harness.run();
        harness.focus(Role::Button, "Two Completed").run();
        harness.press(Key::Enter).run();
        assert_eq!(harness.state(), "Two");
        assert!(harness.has_focus(Role::Button, "One Completed"));
        harness.press(Key::Tab).run();
        assert!(harness.has_focus(Role::Button, "After"));
    }
}

// RC-FOCUS-1.5, RC-RELATION-COLUMNS-2.1: a walk started anew from an item with nothing on its side
// goes on in the middle column, as one cut back by a crumb does.
#[test]
#[cfg(feature = "data-views")]
fn a_walk_from_a_leaf_keeps_the_focus() {
    use rusty_components::{RelationColumns, RelationDirection, RelationItem, RelationPath};
    let next = |of: &RelationItem, direction: RelationDirection| {
        let links = [("need", "goal"), ("goal", "check"), ("check", "end")];
        links
            .iter()
            .filter_map(|(from, to)| match direction {
                RelationDirection::Upstream => (*to == of.id).then_some(*from),
                RelationDirection::Downstream => (*from == of.id).then_some(*to),
            })
            .map(|id| RelationItem::new(id, id))
            .collect()
    };
    let mut harness = window_of(
        vec2(1400.0, 500.0),
        (RelationItem::new("goal", "goal"), RelationPath::default()),
        move |ui, (start, path): &mut (RelationItem, RelationPath)| {
            let shown = RelationColumns::new("walk", "Links", start).show(ui, path, next);
            if let Some(id) = shown.action {
                *start = RelationItem::new(id.clone(), id);
                *path = RelationPath::default();
            }
        },
    );
    harness.run();
    harness.focus(Role::Row, "need, 0 upstream").run();
    harness.press(Key::Enter).run();
    assert_eq!(harness.state().0.id, "need");
    assert!(harness.has_focus(Role::Row, "need"));

    harness.focus(Role::Row, "goal, 1 downstream").run();
    harness.press(Key::Space).run();
    harness.click(Role::Row, "check, 1 downstream").run();
    harness.focus(Role::Link, "goal").run();
    harness.press(Key::Enter).run();
    assert_eq!(harness.state().1.downstream, ["goal"]);
    assert!(harness.has_focus(Role::Row, "need"));
}

// RC-FOCUS-1.3: a widget with a scroll area of its own, further down a page, scrolls the page to
// what takes focus inside it.
#[cfg(feature = "canvas")]
#[test]
fn a_page_scrolls_to_a_state_that_takes_focus() {
    use rusty_components::{StateMachineSequence, StateMachineState, StateMachineTransition};

    let states = [
        StateMachineState::new("draft", "Draft"),
        StateMachineState::new("done", "Done"),
    ];
    let transitions = [StateMachineTransition::new("go", "draft", "done").label("go")];
    let mut harness = window(vec2(600.0, 400.0), move |ui| {
        egui::ScrollArea::vertical().show(ui, |ui| {
            ui.add(Button::new("before"));
            ui.add_space(900.0);
            let _ = StateMachineSequence::new(&states, &transitions)
                .label("Flow")
                .show(ui);
            ui.add_space(900.0);
        });
    });
    harness.run();
    harness.press(Key::Tab).run();
    for _ in 0..2 {
        harness.press(Key::Tab).run();
        let (label, rect) = focused(&harness).expect("something in the sequence has the focus");
        assert_ne!(label, "before");
        assert!(
            rect.top() >= 0.0 && rect.bottom() <= 400.0,
            "{label} has focus out of view, at {rect:?}"
        );
    }
}

// RC-FOCUS-1.2: a radio and a switch draw the checkbox's outline, 2 px wide and 2 px off their
// mark, when the keyboard focuses them.
#[test]
fn radios_and_switches_draw_the_outline_too() {
    let mut harness = page_of((0, false), |ui, (choice, on): &mut (u8, bool)| {
        ui.add(rusty_components::Radio::new(choice, 0, "Weekly"));
        ui.add(rusty_components::Switch::new(on, "Reminders"));
    });
    harness.run();
    let focus = Theme::of_ctx(&harness.ctx).focus();
    for name in ["Weekly", "Reminders"] {
        let control = tabbed_to(&mut harness, name);
        let rings = crate::drawing::rings_in(&harness.output().shapes, focus);
        let [(ring, width)] = rings[..] else {
            panic!("one outline around {name}: {rings:?}");
        };
        assert!((width - 2.0).abs() < 0.01, "{name}: {width}");
        assert!(ring.expand(4.0).intersects(control), "{ring:?} {control:?}");
    }
}

// RC-FOCUS-1.8: the emoji picker's tabs, an accordion, a sequence's states and a chat list leave an
// arrow held with a modifier alone.
#[test]
fn tabs_titles_states_and_chats_move_with_a_bare_arrow_only() {
    assert_only_a_bare_key_moves("an accordion", 1, Key::ArrowDown, |ui| {
        Accordion::new("sections").show(ui, |group| {
            for title in ["One", "Two"] {
                let _ = group.item(title, title, |ui| ui.label("Body"));
            }
        });
    });
    assert_only_a_bare_key_moves("the emoji tabs", 2, Key::ArrowRight, |ui| {
        let _ = rusty_components::EmojiPicker::new("emoji").show(ui);
    });
    #[cfg(feature = "canvas")]
    assert_only_a_bare_key_moves("states", 1, Key::ArrowRight, |ui| {
        use rusty_components::{StateMachineSequence, StateMachineState};
        let states = ["Draft", "Ready"].map(|name| StateMachineState::new(name, name));
        let _ = StateMachineSequence::new(&states, &[]).show(ui);
    });
    #[cfg(feature = "conversation")]
    assert_only_a_bare_key_moves("a chat list", 2, Key::ArrowDown, |ui| {
        let chats =
            ["Fruit", "Pears"].map(|name| rusty_components::ChatConversation::new(name, name));
        let _ = rusty_components::ChatList::new("chats", &chats).show(ui);
    });
}

/// A row of tools wider than its window, in a page that scrolls both ways, whose last tool is cut by
/// the window's edge.
fn cut_tools(ui: &mut egui::Ui, (value, offset): &mut (Option<String>, egui::Vec2)) {
    use rusty_components::{DropdownMenu, PickerOption, SelectField};
    let page = egui::ScrollArea::both().show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.add_space(210.0);
            DropdownMenu::new("Playback speed").show(ui, |menu| {
                menu.item("Double");
            });
        });
        ui.horizontal(|ui| {
            ui.add_space(210.0);
            SelectField::single("Fruit", value)
                .options([PickerOption::new("a", "Apple")])
                .width(200.0)
                .show(ui);
        });
        ui.allocate_space(vec2(600.0, 600.0));
    });
    *offset = page.state.clamped_offset();
}

// RC-FOCUS-1.3, RC-OVERLAY-3.3: focus that goes back to the trigger of a menu or a select as it closes
// leaves the page where it is, also when the trigger is partly out of view.
#[test]
fn focus_that_goes_back_to_a_trigger_scrolls_nothing() {
    for (role, label, item_role, item) in [
        (Role::Button, "Playback speed", Role::MenuItem, "Double"),
        (Role::ComboBox, "Fruit", Role::ListBoxOption, "Apple"),
    ] {
        for by_key in [false, true] {
            let mut harness = window_of(vec2(300.0, 300.0), (None, vec2(0.0, 0.0)), cut_tools);
            harness.run();
            let case = format!("{label}, by key {by_key}");
            let trigger = harness.rect_of(role, label);
            assert!(trigger.right() > 300.0, "{case}: the trigger is cut");
            harness.event(egui::Event::PointerMoved(egui::pos2(
                trigger.left() + 10.0,
                trigger.center().y,
            )));
            for pressed in [true, false] {
                let at = egui::pos2(trigger.left() + 10.0, trigger.center().y);
                harness.event(super::support::primary(at, pressed));
                harness.run();
            }
            assert!(harness.shows(item_role, item), "{case}: it opened");
            if by_key {
                harness.press(Key::Escape).run();
            } else {
                harness.click(item_role, item).run();
            }
            assert!(!harness.shows(item_role, item), "{case}: it closed");
            assert!(harness.has_focus(role, label), "{case}");
            assert_eq!(harness.state().1, vec2(0.0, 0.0), "{case}");
        }
    }
}

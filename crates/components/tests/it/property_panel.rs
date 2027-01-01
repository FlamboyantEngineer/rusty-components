//! Behaviour of the property panel family and the four-side property strip, driven by role and
//! label with keys and clicks as a user would.

use egui::{Key, Role, accesskit::Toggled};
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};

use rusty_components::{
    BoxSide, Button, FourSideLink, FourSidePropertyStrip, FourSides, Glyph, Input, PropertyCard,
    PropertyDetails, PropertyGroup, PropertyIconGroup, PropertyInheritance, PropertyPanel,
    PropertyRow, PropertyScope, PropertySection, PropertyStrip, PropertyStripCell, Variant,
};

use super::drawing::texts;
use super::support::{Drive as _, page_of, window, window_of};

/// A host of one panel: a layout section, a typography section with an overridden size in a
/// group, and a card.
#[derive(Default)]
struct Host {
    query: String,
    width: String,
    height: String,
    size: String,
    overridden: bool,
    resets: u32,
    actions: u32,
    accordion: bool,
    disabled: bool,
    exact: bool,
    width_px: f32,
    query_changes: u32,
}

fn input(ui: &mut egui::Ui, label: &str, value: &mut String) {
    ui.add(Input::new(value).label(label).width(ui.available_width()));
}

fn harness(host: Host) -> Harness<'static, Host> {
    let width = if host.width_px > 0.0 {
        host.width_px
    } else {
        520.0
    };
    window_of(egui::vec2(width, 900.0), host, |ui, host: &mut Host| {
        let mut panel = PropertyPanel::new("box")
            .label("Box")
            .searchable(true)
            .query(&mut host.query)
            .accordion(host.accordion)
            .enabled(!host.disabled);
        if host.exact {
            panel = panel.filter(|text, query| text.split(' ').any(|word| word == query));
        }
        let response = panel.show(ui, |ui| {
            let _ = PropertySection::new("Layout").show(ui, |ui| {
                let _ = PropertyRow::new("Width")
                    .unit("px")
                    .show(ui, |ui| input(ui, "Width", &mut host.width));
                let _ = PropertyRow::new("Height")
                    .keywords(["tall"])
                    .show(ui, |ui| input(ui, "Height", &mut host.height));
            });
            let _ = PropertySection::new("Typography")
                .actions(|ui| {
                    if ui
                        .add(
                            Button::icon(Glyph::ArrowPath, "Reset typography")
                                .variant(Variant::Ghost),
                        )
                        .clicked()
                    {
                        host.actions += 1;
                    }
                })
                .show(ui, |ui| {
                    PropertyGroup::new().title("Font").show(ui, |ui| {
                        let size = PropertyRow::new("Size")
                            .overridden(host.overridden)
                            .inherited(PropertyInheritance::new("16 px").source("Body"))
                            .resettable(true)
                            .show(ui, |ui| input(ui, "Size", &mut host.size));
                        if size.reset {
                            host.resets += 1;
                            host.overridden = false;
                        }
                    });
                    let _ = PropertyCard::new("Shadow").summary("4 px").show(ui, |ui| {
                        let _ = PropertyRow::new("Blur").show(ui, |ui| ui.label("4"));
                    });
                });
        });
        host.query_changes += u32::from(response.query_changed);
    })
}

fn type_query(harness: &mut Harness<'_, Host>, text: &str) {
    harness.focus(Role::SearchInput, "Filter Box").run();
    harness.type_in(Role::SearchInput, "Filter Box", text).run();
}

// RC-PROPERTY-PANEL-1.1, RC-PROPERTY-PANEL-4.1: the panel is a region named by its label with a
// "Filter <label>" search box; each row's control is a group named by the row's label.
#[test]
fn the_panel_names_its_region_search_box_and_rows() {
    let harness = harness(Host::default());
    assert!(harness.shows(Role::Region, "Box"));
    assert!(harness.shows(Role::SearchInput, "Filter Box"));
    for label in ["Width", "Height", "Size"] {
        assert!(harness.shows(Role::Group, label), "{label}");
        assert!(harness.shows(Role::TextInput, label), "{label}");
    }
    assert!(harness.shows(Role::Group, "Font"));
}

// RC-PROPERTY-PANEL-2.1, RC-PROPERTY-PANEL-2.2: a section's trigger is an expanded button named by
// its title and count, the number of properties inside; pressing it closes the section.
#[test]
fn a_section_counts_its_properties_and_collapses() {
    let mut harness = harness(Host::default());
    let trigger = harness.get_by_role_and_label(Role::Button, "Layout 2");
    assert_eq!(trigger.accesskit_node().data().is_expanded(), Some(true));
    trigger.click();
    harness.run();
    assert_eq!(harness.is_expanded(Role::Button, "Layout 2"), Some(false));
    assert!(!harness.shows(Role::TextInput, "Width"));
    // A card counts as one property of its section.
    assert!(harness.shows(Role::Button, "Typography 2"));
}

// RC-PROPERTY-PANEL-2.3: actions after a trigger never toggle the section.
#[test]
fn section_actions_do_not_toggle() {
    let mut harness = harness(Host::default());
    harness.click(Role::Button, "Reset typography").run();
    assert_eq!(harness.state().actions, 1);
    assert_eq!(
        harness.is_expanded(Role::Button, "Typography 2"),
        Some(true)
    );
}

// RC-PROPERTY-PANEL-2.4: an accordion panel opens one section at a time, the first that starts
// open.
#[test]
fn an_accordion_opens_one_section_at_a_time() {
    let mut harness = harness(Host {
        accordion: true,
        ..Host::default()
    });
    let expanded =
        |harness: &Harness<'_, Host>, name: &str| harness.is_expanded(Role::Button, name);
    assert_eq!(expanded(&harness, "Layout 2"), Some(true));
    assert_eq!(expanded(&harness, "Typography 2"), Some(false));
    harness.click(Role::Button, "Typography 2").run();
    assert_eq!(expanded(&harness, "Layout 2"), Some(false));
    assert_eq!(expanded(&harness, "Typography 2"), Some(true));
}

// RC-PROPERTY-PANEL-3.2: a card is closed at first and opens from its trigger, named by its title
// and summary.
#[test]
fn a_card_opens_from_its_trigger() {
    let mut harness = harness(Host::default());
    assert!(!harness.shows(Role::Group, "Blur"));
    harness.click(Role::Button, "Shadow 4 px").run();
    assert!(harness.shows(Role::Group, "Blur"));
}

// RC-PROPERTY-PANEL-4.2: an overridden row marks its section and offers a reset button; the
// inherited value shows under the control.
#[test]
fn an_overridden_row_marks_its_section_and_resets() {
    let mut harness = harness(Host {
        overridden: true,
        ..Host::default()
    });
    assert!(harness.shows(Role::Button, "Typography Contains overridden values 2"));
    assert!(harness.shows(Role::Image, "Contains overridden values"));
    assert!(
        harness
            .query_all_by_role(Role::Label)
            .any(|node| node.accesskit_node().value().as_deref() == Some("Inherited 16 px Body"))
    );
    harness
        .click(Role::Button, "Reset to inherited value")
        .run();
    harness.run();
    assert_eq!(harness.state().resets, 1);
    assert!(!harness.shows(Role::Button, "Reset to inherited value"));
    assert!(harness.shows(Role::Button, "Typography 2"));
}

// RC-PROPERTY-PANEL-5.1: a query hides rows whose section, group, card, label and keywords miss a
// term, and sections without a match; a section title matches every row inside.
#[test]
fn a_query_filters_rows_and_sections() {
    let mut harness = harness(Host::default());
    type_query(&mut harness, "tall");
    assert_eq!(harness.state().query, "tall");
    assert!(harness.state().query_changes > 0);
    assert!(harness.shows(Role::TextInput, "Height"));
    assert!(!harness.shows(Role::TextInput, "Width"));
    assert!(!harness.shows(Role::Button, "Typography 2"));

    let mut harness = self::harness(Host {
        query: "font".to_owned(),
        ..Host::default()
    });
    harness.run();
    assert!(harness.shows(Role::TextInput, "Size"));
    assert!(!harness.shows(Role::Group, "Blur"));
    assert!(!harness.shows(Role::TextInput, "Width"));

    // A card matching the query opens.
    let mut harness = self::harness(Host {
        query: "blur".to_owned(),
        ..Host::default()
    });
    harness.run();
    assert!(harness.shows(Role::Group, "Blur"));
    assert!(!harness.shows(Role::TextInput, "Size"));
}

// RC-PROPERTY-PANEL-5.2: the caller's filter replaces the term matching.
#[test]
fn a_filter_replaces_the_term_matching() {
    let mut harness = harness(Host {
        exact: true,
        query: "Wid".to_owned(),
        ..Host::default()
    });
    harness.run();
    assert!(!harness.shows(Role::TextInput, "Width"));
    harness.state_mut().query = "Width".to_owned();
    harness.run();
    assert!(harness.shows(Role::TextInput, "Width"));
}

// RC-PROPERTY-PANEL-5.3: a query nothing matches says so and offers to clear the filter, which
// empties the query and returns focus to the search box.
#[test]
fn no_match_says_so_and_clears() {
    let mut harness = harness(Host {
        query: "zzz".to_owned(),
        ..Host::default()
    });
    harness.run();
    assert!(
        harness
            .query_all_by_role(Role::Label)
            .any(|node| node.accesskit_node().value().as_deref()
                == Some("No properties match “zzz”."))
    );
    harness.click(Role::Button, "Clear filter").run();
    harness.run();
    assert_eq!(harness.state().query, "");
    assert!(harness.shows(Role::TextInput, "Width"));
    assert!(harness.has_focus(Role::SearchInput, "Filter Box"));
}

// RC-PROPERTY-PANEL-1.3: a disabled panel disables its rows' controls and keeps its triggers.
#[test]
fn a_disabled_panel_keeps_its_triggers() {
    let mut harness = harness(Host {
        disabled: true,
        ..Host::default()
    });
    assert!(harness.is_disabled(Role::TextInput, "Width"));
    harness.click(Role::Button, "Layout 2").run();
    assert!(!harness.shows(Role::TextInput, "Width"));
}

// RC-PROPERTY-PANEL-4.3, RC-PROPERTY-PANEL-4.4: rows in a container share one label column, as
// wide as the longest label; below 360 pixels labels stack over their controls.
#[test]
fn rows_share_a_label_column_and_stack_when_narrow() {
    let harness = harness(Host::default());
    let left = |name: &str| harness.rect_of(Role::TextInput, name).left();
    assert!((left("Width") - left("Height")).abs() < 0.5);

    let narrow = self::harness(Host {
        width_px: 320.0,
        ..Host::default()
    });
    let label = narrow
        .query_all_by_role(Role::Label)
        .find(|node| node.accesskit_node().value().as_deref() == Some("Width"))
        .map_or_else(|| panic!("the Width label"), |node| node.rect());
    let control = narrow.rect_of(Role::TextInput, "Width");
    assert!(label.bottom() <= control.top() + 0.5);
}

/// A scope on its own over a group and an icon group.
#[test]
fn a_scope_filters_without_a_panel_and_icon_groups_are_named() {
    // RC-PROPERTY-PANEL-5.4, RC-PROPERTY-PANEL-6.2.
    let mut harness = page_of(String::new(), |ui, query| {
        let _ = PropertyScope::new("scope", query).show(ui, |ui| {
            PropertyGroup::new().title("Text").show(ui, |ui| {
                let _ = PropertyRow::new("Alignment").show(ui, |ui| {
                    let _ = PropertyIconGroup::new("Alignment")
                        .button(Button::icon(Glyph::Bars3BottomLeft, "Align start"))
                        .button(Button::icon(Glyph::Bars3, "Justify"))
                        .show(ui);
                });
                let _ = PropertyRow::new("Color").show(ui, |ui| ui.label("Black"));
            });
        });
    });
    assert!(has_any(&harness, Role::Group, "Alignment"));
    assert!(harness.shows(Role::Button, "Justify"));
    *harness.state_mut() = "color".to_owned();
    harness.run();
    harness.run();
    assert!(!harness.shows(Role::Button, "Justify"));
    assert!(has_any(&harness, Role::Group, "Color"));
}

fn has_any<S>(harness: &Harness<'_, S>, role: Role, label: &str) -> bool {
    harness
        .query_all_by_role_and_label(role, label)
        .next()
        .is_some()
}

/// A host of one strip.
struct Strip {
    values: [String; 4],
    linked: [bool; 2],
    link: Option<FourSideLink>,
    sides: FourSides,
    errors: [Option<String>; 4],
    changes: u32,
}

impl Default for Strip {
    fn default() -> Self {
        Self {
            values: ["1", "2", "3", "4"].map(str::to_owned),
            linked: [false, false],
            link: Some(FourSideLink::Pairs),
            sides: FourSides::Physical,
            errors: Default::default(),
            changes: 0,
        }
    }
}

fn strip(host: Strip) -> Harness<'static, Strip> {
    window_of(egui::vec2(520.0, 300.0), host, |ui, host: &mut Strip| {
        let _ = PropertyPanel::new("spacing")
            .label("Spacing")
            .show(ui, |ui| {
                let mut strip = FourSidePropertyStrip::new("Margin", &mut host.values)
                    .sides(host.sides)
                    .linked(&mut host.linked)
                    .errors(host.errors.clone());
                if let Some(link) = host.link {
                    strip = strip.link(link);
                }
                host.changes += u32::from(strip.show(ui).changed);
            });
    })
}

// RC-FOUR-SIDE-1.1, RC-FOUR-SIDE-1.2: a box per side, named by the row and the side; logical
// sides read top, bottom, start and end.
#[test]
fn a_strip_has_a_box_per_side() {
    let harness = strip(Strip::default());
    assert!(has_any(&harness, Role::Group, "Margin"));
    for side in BoxSide::PHYSICAL {
        let name = format!("Margin {}", side.name().to_lowercase());
        assert!(harness.shows(Role::TextInput, &name), "{name}");
    }
    let logical = strip(Strip {
        sides: FourSides::Logical,
        ..Strip::default()
    });
    for name in ["Margin top", "Margin bottom", "Margin start", "Margin end"] {
        assert!(logical.shows(Role::TextInput, name), "{name}");
    }
}

// RC-FOUR-SIDE-2.1, RC-FOUR-SIDE-2.2: a toggle per pair links its sides; an edit then sets both.
#[test]
fn linked_sides_take_one_edit() {
    let mut harness = strip(Strip::default());
    let toggle = harness.get_by_role_and_label(Role::Button, "Link top and bottom");
    assert_eq!(toggle.accesskit_node().toggled(), Some(Toggled::False));
    toggle.click();
    harness.run();
    assert_eq!(harness.state().linked, [true, false]);
    assert_eq!(
        harness.toggled(Role::Button, "Link top and bottom"),
        Some(Toggled::True)
    );
    harness.focus(Role::TextInput, "Margin top").run();
    harness.type_in(Role::TextInput, "Margin top", "0").run();
    assert_eq!(harness.state().values, ["10", "10", "3", "4"]);
    assert!(harness.state().changes > 0);

    // One toggle links all four.
    let mut harness = strip(Strip {
        link: Some(FourSideLink::All),
        ..Strip::default()
    });
    harness.click(Role::Button, "Link all sides").run();
    assert_eq!(harness.state().linked, [true, true]);
    harness.focus(Role::TextInput, "Margin left").run();
    harness.type_in(Role::TextInput, "Margin left", "5").run();
    assert_eq!(harness.state().values, ["35", "35", "35", "35"]);
}

// RC-FOUR-SIDE-3.1: wrong sides are invalid and each distinct message shows once.
#[test]
fn wrong_sides_show_each_message_once() {
    let harness = strip(Strip {
        errors: [
            None,
            Some("Enter a number.".to_owned()),
            Some("Enter a number.".to_owned()),
            Some("Too large.".to_owned()),
        ],
        ..Strip::default()
    });
    let invalid = |name: &str| harness.is_invalid(Role::TextInput, name);
    assert!(!invalid("Margin top"));
    assert!(invalid("Margin bottom"));
    assert!(invalid("Margin right"));
    let messages: Vec<String> = harness
        .query_all_by_role(Role::Label)
        .filter_map(|node| node.accesskit_node().value())
        .filter(|text| text == "Enter a number." || text == "Too large.")
        .collect();
    assert_eq!(messages, ["Enter a number.", "Too large."]);
}

// RC-PROPERTY-PANEL-5.1: a strip's side names are words a query matches.
#[test]
fn side_names_match_a_query() {
    let harness = page_of(Default::default(), |ui, values: &mut [String; 4]| {
        let mut query = "left".to_owned();
        let _ = PropertyPanel::new("q").query(&mut query).show(ui, |ui| {
            let _ = FourSidePropertyStrip::new("Margin", values).show(ui);
            let _ = PropertyRow::new("Width").show(ui, |ui| ui.label("1"));
        });
    });
    assert!(has_any(&harness, Role::Group, "Margin"));
    assert!(!has_any(&harness, Role::Group, "Width"));
}

// RC-LAYOUT-4.1
#[test]
fn stands_in_its_place_from_the_first_frame() {
    super::first_frame::assert_stands_from_its_first_frame(
        "PropertyPanel",
        &mut harness(Host::default()),
    );
}

/// A panel without a search box, its query `query`, with a hidden section when `hide` is set,
/// or its own query when `query` is none.
fn plain_panel(query: Option<&str>, hide: bool) -> Harness<'static, (Option<String>, String)> {
    let mut harness = window_of(
        egui::vec2(520.0, 900.0),
        (query.map(str::to_owned), String::new()),
        move |ui, (query, value): &mut (Option<String>, String)| {
            let mut panel = PropertyPanel::new("plain").label("Plain");
            panel = match query {
                Some(query) => panel.query(query),
                None => panel.searchable(true),
            };
            let _ = panel.show(ui, |ui| {
                let _ = PropertySection::new("Layout").show(ui, |ui| {
                    let _ = PropertyRow::new("Width").show(ui, |ui| input(ui, "Width", value));
                });
                let _ = PropertySection::new("Spacing").hidden(hide).show(ui, |ui| {
                    let _ = PropertyRow::new("Gap").show(ui, |ui| ui.label("8"));
                });
            });
        },
    );
    harness.run();
    harness
}

// RC-PROPERTY-PANEL-1.2: the caller's query filters without a search box; a searchable panel
// without one keeps a query of its own.
#[test]
fn the_query_is_the_callers_or_the_panels() {
    let harness = plain_panel(Some("gap"), false);
    assert!(harness.query_by_role(Role::SearchInput).is_none());
    assert!(!harness.shows(Role::TextInput, "Width"));
    harness.get_by_label("8");
    let mut harness = plain_panel(None, false);
    harness.get_by_role(Role::SearchInput).focus();
    harness.run();
    harness.get_by_role(Role::SearchInput).type_text("gap");
    harness.run();
    assert!(!harness.shows(Role::TextInput, "Width"));
    harness.get_by_label("8");
}

// RC-PROPERTY-PANEL-2.5: a hidden section draws nothing and its rows match no query.
#[test]
fn a_hidden_section_leaves_the_panel() {
    let harness = plain_panel(Some(""), true);
    assert!(!harness.shows(Role::Button, "Spacing"));
    assert!(!harness.shows_label("8"));
    let harness = plain_panel(Some("gap"), true);
    assert!(!harness.shows_label("8"));
    assert!(!harness.shows(Role::TextInput, "Width"));
}

// RC-PROPERTY-PANEL-3.1: a titled group is a group named by its title, its heading in capitals
// above its rows.
#[test]
fn a_titled_group_is_named_by_its_title() {
    let mut harness = harness(Host::default());
    harness.run();
    harness.get_by_role_and_label(Role::Group, "Font");
    let size = harness.rect_of(Role::TextInput, "Size");
    let heading = texts(&harness.output().shapes)
        .find(|text| text.galley.text() == "FONT")
        .map(|text| text.pos.y);
    assert!(
        heading.is_some_and(|top| top < size.top()),
        "{heading:?} {size:?}"
    );
}

/// The dashes and the plain stroked frames of the box drawn around `at`.
fn box_strokes(harness: &Harness<'_, Strip>, at: egui::Pos2) -> (usize, usize) {
    let mut found = (0, 0);
    for clipped in &harness.output().shapes {
        let egui::Shape::Vec(shapes) = &clipped.shape else {
            continue;
        };
        let around = shapes.iter().any(|shape| {
            if let egui::Shape::Rect(frame) = shape {
                frame.fill != egui::Color32::TRANSPARENT && frame.rect.contains(at)
            } else {
                false
            }
        });
        if !around {
            continue;
        }
        for shape in shapes {
            if let egui::Shape::LineSegment { .. } = shape {
                found.0 += 1;
            } else if let egui::Shape::Rect(frame) = shape
                && frame.stroke.width > 0.0
            {
                found.1 += 1;
            }
        }
    }
    found
}

// RC-FOUR-SIDE-2.3: linked boxes draw a dashed border, unlinked ones a solid one.
#[test]
fn linked_boxes_draw_a_dashed_border() {
    let mut harness = strip(Strip::default());
    harness.run();
    let area = harness.rect_of(Role::TextInput, "Margin top").center();
    let (dashes, solid) = box_strokes(&harness, area);
    assert_eq!(dashes, 0, "an unlinked box has no dashes");
    assert!(solid >= 1, "an unlinked box has a solid frame");
    harness.click(Role::Button, "Link top and bottom").run();
    harness.run();
    let (dashes, _) = box_strokes(&harness, area);
    assert!(dashes >= 8, "a linked box is drawn in dashes: {dashes}");
    let left = harness.rect_of(Role::TextInput, "Margin left").center();
    assert_eq!(
        box_strokes(&harness, left).0,
        0,
        "the unlinked pair stays solid"
    );
}

// RC-PROPERTY-PANEL-6.1: a strip lays small controls inline, 8 px apart, wrapping; each cell draws
// its letter (muted, extra small, its full name as a tooltip, not read out) 4 px before its
// control.
#[test]
fn strip_cells_lay_letters_before_their_controls() {
    // A field's text area sits inside its frame: measure from the frame around it.
    let mut harness = window_of(
        egui::vec2(260.0, 200.0),
        [String::new(), String::new(), String::new()],
        |ui, values: &mut [String; 3]| {
            let [top, right, bottom] = values;
            PropertyStrip::new().show(ui, |ui| {
                for (letter, label, value) in [
                    ("T", "Top", top),
                    ("R", "Right", right),
                    ("B", "Bottom", bottom),
                ] {
                    PropertyStripCell::new(letter, label).show(ui, |ui| {
                        ui.add(Input::new(value).label(label).width(80.0));
                    });
                }
            });
        },
    );
    harness.run();
    let theme = rusty_theme::Theme::of_ctx(&harness.ctx);
    let frames: Vec<egui::Rect> = super::drawing::painted_rects(&harness.output().shapes)
        .into_iter()
        .filter(|rect| rect.stroke.width > 0.0)
        .map(|rect| rect.rect)
        .collect();
    let input = |label: &str| {
        let text = harness.rect_of(Role::TextInput, label);
        frames
            .iter()
            .copied()
            .filter(|frame| {
                frame.x_range().contains(text.left())
                    && frame.x_range().contains(text.right())
                    && frame.contains(text.center())
            })
            .min_by(|a, b| a.area().total_cmp(&b.area()))
            .unwrap_or(text)
    };
    let letter = |text: &str| crate::drawing::painted_text(&harness, text);
    for (text, label) in [("T", "Top"), ("R", "Right"), ("B", "Bottom")] {
        let painted = letter(text);
        assert_eq!(painted.color, theme.muted(), "{text} muted");
        assert!((painted.format.font_id.size - theme.tokens.font_size_xs).abs() < 0.01);
        assert!(
            (input(label).left() - painted.rect.right() - 4.0).abs() < 0.5,
            "{text}: 4 px before: {:?} {:?}",
            painted.rect,
            input(label)
        );
        assert!(!harness.shows_label(text), "{text} is not read out");
    }
    assert!(
        (letter("R").rect.left() - input("Top").right() - 8.0).abs() < 0.5,
        "8 px apart"
    );
    assert!(
        (input("Right").top() - input("Top").top()).abs() < 0.5,
        "cells on one line line up: {:?} {:?}",
        input("Top"),
        input("Right")
    );
    assert!(
        input("Bottom").top() > input("Top").bottom(),
        "the third wraps below: {:?} {:?}",
        input("Top"),
        input("Bottom")
    );
    harness.hover_at(letter("T").rect.center());
    harness.run_steps(30);
    assert_eq!(
        harness.query_all_by_label("Top").count(),
        2,
        "the field and the tooltip"
    );
}

// RC-FOUR-SIDE-2.2, RC-FIELD-3.5: a key that edits nothing in a linked side leaves the other
// side its own value.
#[test]
fn a_key_that_edits_nothing_leaves_the_linked_side() {
    let mut harness = strip(Strip {
        linked: [true, false],
        ..Strip::default()
    });
    harness.focus(Role::TextInput, "Margin top").run();
    harness.press(Key::End).run();
    harness.press(Key::Delete).run();
    assert_eq!(harness.state().values, ["1", "2", "3", "4"]);
    assert_eq!(harness.state().changes, 0);
}

// RC-FOUR-SIDE-1.1, RC-FOUR-SIDE-2.1: a value stands level with the letter of its side, and the
// rules between two linked sides lie on whole rows of pixels.
#[test]
fn a_strip_draws_level_and_sharp() {
    let mut harness = strip(Strip::default());
    harness.run();
    let text = |text| super::drawing::painted_text(&harness, text).rect.center().y;
    assert!(
        (text("1") - text("T")).abs() <= 1.0,
        "{} {}",
        text("1"),
        text("T")
    );
    let mut rules = 0;
    for clipped in &harness.output().shapes {
        if let egui::Shape::LineSegment { points, stroke } = &clipped.shape
            && (points[0].y - points[1].y).abs() < 0.01
            && (stroke.width - 1.0).abs() < 0.01
        {
            rules += 1;
            assert_eq!(points[0].y.fract(), 0.5, "{points:?}");
        }
    }
    assert!(rules > 0, "the unlinked pairs have dashed rules");
}

// RC-PROPERTY-PANEL-6.1, RC-LAYOUT-1.4: a strip's cells and a grid's keep controls of the same name
// apart.
#[test]
fn controls_of_one_name_in_two_cells_stay_apart() {
    fn like(ui: &mut egui::Ui, name: &str) {
        let id = ui.scope_id().with("like");
        let (_, rect) = ui.allocate_space(egui::vec2(40.0, 20.0));
        let label = format!("Like {name}");
        ui.interact(rect, id, egui::Sense::click())
            .widget_info(|| egui::WidgetInfo::labeled(Role::Button, true, label.as_str()));
    }
    let mut harness = Harness::new_ui(|ui| {
        PropertyStrip::new().show(ui, |ui| {
            for (letter, label) in [("W", "Width"), ("H", "Height")] {
                PropertyStripCell::new(letter, label).show(ui, |ui| like(ui, label));
            }
        });
        rusty_components::Grid::new(rusty_components::Columns::Count(2)).show(ui, |grid| {
            for name in ["One", "Two"] {
                grid.cell(|ui| like(ui, name));
            }
        });
    });
    harness.run();
    for name in ["Width", "Height", "One", "Two"] {
        harness.get_by_role_and_label(Role::Button, &format!("Like {name}"));
    }
}

// RC-PROPERTY-PANEL-6.1: two strips of one place may hold cells of one name; each keeps the width
// of its own, so the page comes to rest.
#[test]
fn strips_with_cells_of_one_name_come_to_rest() {
    let mut harness = window(egui::vec2(400.0, 300.0), |ui| {
        for value in ["1", "1000000"] {
            PropertyStrip::new().show(ui, |ui| {
                PropertyStripCell::new("W", "Width").show(ui, |ui| ui.button(value));
            });
        }
    });
    harness.run_steps(12);
    let output = &harness.output().viewport_output;
    let rest = output[&egui::ViewportId::ROOT].repaint_delay;
    assert!(rest > std::time::Duration::from_secs(1), "{rest:?}");
}

// RC-PROPERTY-PANEL-1.1: the search box takes the rest of the header's line after the content,
// or a line of its own when less than 192 pixels are left; the panel stays in its place.
#[test]
fn header_content_and_the_search_box_share_the_line() {
    for (width, one_line) in [(250.0, false), (400.0, true), (800.0, true)] {
        let mut harness = window(egui::vec2(width, 300.0), |ui| {
            let room = ui.available_width();
            let shown = PropertyPanel::new("tools")
                .label("Tools")
                .searchable(true)
                .header(|ui| {
                    ui.label("Garden tools");
                })
                .show(ui, |_| {});
            let used = shown.response.rect.width();
            assert!(used <= room + 0.5, "{used} in {room}");
        });
        harness.run();
        let text = harness.rect_of_label("Garden tools");
        let search = harness.rect_of(Role::SearchInput, "Filter Tools");
        assert_eq!(
            text.y_range().intersects(search.y_range()),
            one_line,
            "{width}"
        );
        assert!(search.right() <= width, "{search:?}");
    }
}

/// A panel that fills its window, on the values of a chosen subject.
struct Page {
    subject: &'static str,
    to_top: bool,
}

fn filling(page: Page) -> Harness<'static, Page> {
    let mut harness = window_of(egui::vec2(360.0, 300.0), page, |ui, page: &mut Page| {
        let _ = PropertyPanel::new("page")
            .label("Properties")
            .title(page.subject)
            .header(|ui| {
                ui.add(Button::new("Duplicate"));
            })
            .fill(true)
            .scroll_to_top(std::mem::take(&mut page.to_top))
            .show(ui, |ui| {
                let _ = PropertySection::new("Values").show(ui, |ui| {
                    for index in 0..30 {
                        let name = format!("Value {index}");
                        let _ = PropertyRow::new(&name)
                            .show(ui, |ui| ui.add(Button::new(format!("Set {index}"))));
                    }
                });
            });
    });
    harness.run();
    harness
}

// RC-PROPERTY-PANEL-1.4, RC-PROPERTY-PANEL-1.5, RC-PROPERTY-PANEL-1.6: the title and the actions stay
// while the parts scroll; the place is kept for other values and goes to the top when asked.
#[test]
fn a_filling_panel_scrolls_under_its_header() {
    let mut harness = filling(Page {
        subject: "Red chair",
        to_top: false,
    });
    let top = |harness: &Harness<'_, Page>, name: &str| harness.rect_of(Role::Button, name).top();
    let title = harness.get_by_role_and_label(Role::Heading, "Red chair");
    assert_eq!(title.accesskit_node().level(), Some(1), "counted from 0");
    let title = title.rect();
    assert!(harness.rect_of(Role::Region, "Properties").bottom() <= 300.0);
    let (action, first) = (top(&harness, "Duplicate"), top(&harness, "Set 0"));
    assert!(title.bottom() <= action && action < first);

    harness.event(egui::Event::PointerMoved(egui::pos2(100.0, 200.0)));
    harness.run();
    harness.event(super::support::wheel_event(egui::vec2(0.0, -200.0)));
    harness.run();
    let scrolled = top(&harness, "Set 5");
    assert!(top(&harness, "Set 5") < first + 5.0 * 32.0, "{scrolled}");
    assert_eq!(harness.rect_of(Role::Heading, "Red chair"), title);
    assert!((top(&harness, "Duplicate") - action).abs() < 0.5);

    harness.state_mut().subject = "Blue chair";
    harness.run();
    assert!((top(&harness, "Set 5") - scrolled).abs() < 0.5);
    harness.state_mut().to_top = true;
    harness.run();
    assert!((top(&harness, "Set 0") - first).abs() < 0.5);
}

// RC-PROPERTY-PANEL-1.4: a title too long for its line is cut and still names the heading.
#[test]
fn a_long_panel_title_stays_on_one_line() {
    let long = "A chair with a name far too long for the narrow panel that shows its values";
    let harness = filling(Page {
        subject: long,
        to_top: false,
    });
    let title = harness.rect_of(Role::Heading, long);
    assert!(title.width() <= 360.0 && title.height() < 40.0, "{title:?}");
}

/// A row with a hint, another button and details, over a second row.
fn detailed(style: PropertyDetails, hint: bool) -> Harness<'static, u32> {
    let mut harness = page_of(0_u32, move |ui, pressed| {
        ui.set_width(400.0);
        let mut row = PropertyRow::new("Voltage")
            .actions(|ui| {
                if ui.add(Button::icon(Glyph::ArrowPath, "Edit")).clicked() {
                    *pressed += 1;
                }
            })
            .details("the source of Voltage", |ui| {
                ui.label("From the data sheet");
            })
            .details_style(style);
        if hint {
            row = row.hint("Data sheet, page 4");
        }
        row.show(ui, |ui| ui.label("3.3 V"));
        PropertyRow::new("Current").show(ui, |ui| ui.label("2 A"));
    });
    harness.run();
    harness
}

const SHOW: &str = "Show the source of Voltage";
const HIDE: &str = "Hide the source of Voltage";
const DETAILS: &str = "From the data sheet";

/// Opens and closes details that stand under the row; returns where they and their button were.
fn open_under(harness: &mut Harness<'static, u32>) -> (egui::Rect, egui::Rect) {
    assert_eq!(
        harness.is_expanded(Role::Button, SHOW),
        Some(false),
        "it starts closed"
    );
    assert!(!harness.shows_label(DETAILS), "it starts closed");
    let before = harness.rect_of_label("2 A");
    harness.click(Role::Button, SHOW).run();
    assert_eq!(
        harness.is_expanded(Role::Button, HIDE),
        Some(true),
        "the press opens it"
    );
    let details = harness.rect_of_label(DETAILS);
    let button = harness.rect_of(Role::Button, HIDE);
    assert!(details.top() >= button.bottom(), "{details:?} {button:?}");
    assert!(
        harness.rect_of_label("2 A").top() > before.top() + details.height(),
        "the next row makes room"
    );
    harness.click(Role::Button, "Edit").run();
    assert_eq!(*harness.state(), 1, "the row's other buttons stay");
    harness.click(Role::Button, HIDE).run();
    assert!(!harness.shows_label(DETAILS), "the second press closes it");
    assert_eq!(harness.rect_of_label("2 A"), before, "the next row is back");
    (details, button)
}

// RC-PROPERTY-PANEL-4.5, 4.6: the label with its arrow opens the details under the value, whose
// first line it stands level with.
#[test]
fn the_label_of_a_row_opens_its_details() {
    let mut harness = detailed(PropertyDetails::Arrow, true);
    let value = harness.rect_of_label("3.3 V");
    let (details, button) = open_under(&mut harness);
    assert!(button.right() < value.left(), "{button:?} {value:?}");
    assert!((button.center().y - value.center().y).abs() < 1.5);
    assert!((details.left() - value.left() - 12.0).abs() < 1.5);
}

// RC-PROPERTY-PANEL-4.6: the hint is the button, and the details take a box across the panel. A row
// without a hint shows the button's name there.
#[test]
fn the_hint_of_a_row_opens_its_details() {
    let mut harness = detailed(PropertyDetails::Hint, true);
    let value = harness.rect_of_label("3.3 V");
    let (details, button) = open_under(&mut harness);
    assert!(button.top() >= value.bottom(), "{button:?} {value:?}");
    assert!((button.left() - value.left()).abs() < 1.5);
    assert!(details.left() < value.left() - 50.0, "across the panel");

    let harness = detailed(PropertyDetails::Hint, false);
    let shapes = &harness.output().shapes;
    assert!(texts(shapes).any(|text| text.galley.text() == SHOW));
}

// RC-PROPERTY-PANEL-4.6: a card opens over the panel and no row moves.
#[test]
fn a_button_of_a_row_opens_its_details_in_a_card() {
    let mut harness = detailed(PropertyDetails::Card, true);
    let edit = harness.rect_of(Role::Button, "Edit");
    let button = harness.rect_of(Role::Button, SHOW);
    assert!(button.left() >= edit.right(), "after the other actions");
    let before = harness.rect_of_label("2 A");
    harness.click(Role::Button, SHOW).run();
    assert!(harness.shows_label(DETAILS));
    assert_eq!(harness.rect_of_label("2 A"), before);
    harness.key_press(Key::Escape);
    harness.run();
    assert!(!harness.shows_label(DETAILS));
    harness.click(Role::Button, "Edit").run();
    assert_eq!(*harness.state(), 1);
}

//! Behaviour of the property panel family and the four-side property strip, driven by role and
//! label with keys and clicks as a user would.

use egui::{Role, accesskit::Toggled};
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};

use rusty_components::{
    BoxSide, Button, FourSideLink, FourSidePropertyStrip, FourSides, Glyph, Input, PropertyCard,
    PropertyGroup, PropertyIconGroup, PropertyInheritance, PropertyPanel, PropertyRow,
    PropertyScope, PropertySection, PropertyStrip, PropertyStripCell, Variant,
};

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
    Harness::builder()
        .with_size(egui::vec2(width, 900.0))
        .build_ui_state(
            |ui, host: &mut Host| {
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
            },
            host,
        )
}

fn has(harness: &Harness<'_, Host>, role: Role, label: &str) -> bool {
    harness.query_by_role_and_label(role, label).is_some()
}

fn type_query(harness: &mut Harness<'_, Host>, text: &str) {
    harness
        .get_by_role_and_label(Role::SearchInput, "Filter Box")
        .focus();
    harness.run();
    harness
        .get_by_role_and_label(Role::SearchInput, "Filter Box")
        .type_text(text);
    harness.run();
}

// RC-PROPERTY-PANEL-1.1, RC-PROPERTY-PANEL-4.1: the panel is a region named by its label with a
// "Filter <label>" search box; each row's control is a group named by the row's label.
#[test]
fn the_panel_names_its_region_search_box_and_rows() {
    let harness = harness(Host::default());
    assert!(has(&harness, Role::Region, "Box"));
    assert!(has(&harness, Role::SearchInput, "Filter Box"));
    for label in ["Width", "Height", "Size"] {
        assert!(has(&harness, Role::Group, label), "{label}");
        assert!(has(&harness, Role::TextInput, label), "{label}");
    }
    assert!(has(&harness, Role::Group, "Font"));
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
    assert_eq!(
        harness
            .get_by_role_and_label(Role::Button, "Layout 2")
            .accesskit_node()
            .data()
            .is_expanded(),
        Some(false)
    );
    assert!(!has(&harness, Role::TextInput, "Width"));
    // A card counts as one property of its section.
    assert!(has(&harness, Role::Button, "Typography 2"));
}

// RC-PROPERTY-PANEL-2.3: actions after a trigger never toggle the section.
#[test]
fn section_actions_do_not_toggle() {
    let mut harness = harness(Host::default());
    harness
        .get_by_role_and_label(Role::Button, "Reset typography")
        .click();
    harness.run();
    assert_eq!(harness.state().actions, 1);
    assert_eq!(
        harness
            .get_by_role_and_label(Role::Button, "Typography 2")
            .accesskit_node()
            .data()
            .is_expanded(),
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
    let expanded = |harness: &Harness<'_, Host>, name: &str| {
        harness
            .get_by_role_and_label(Role::Button, name)
            .accesskit_node()
            .data()
            .is_expanded()
    };
    assert_eq!(expanded(&harness, "Layout 2"), Some(true));
    assert_eq!(expanded(&harness, "Typography 2"), Some(false));
    harness
        .get_by_role_and_label(Role::Button, "Typography 2")
        .click();
    harness.run();
    assert_eq!(expanded(&harness, "Layout 2"), Some(false));
    assert_eq!(expanded(&harness, "Typography 2"), Some(true));
}

// RC-PROPERTY-PANEL-3.2: a card is closed at first and opens from its trigger, named by its title
// and summary.
#[test]
fn a_card_opens_from_its_trigger() {
    let mut harness = harness(Host::default());
    assert!(!has(&harness, Role::Group, "Blur"));
    harness
        .get_by_role_and_label(Role::Button, "Shadow 4 px")
        .click();
    harness.run();
    assert!(has(&harness, Role::Group, "Blur"));
}

// RC-PROPERTY-PANEL-4.2: an overridden row marks its section and offers a reset button; the
// inherited value shows under the control.
#[test]
fn an_overridden_row_marks_its_section_and_resets() {
    let mut harness = harness(Host {
        overridden: true,
        ..Host::default()
    });
    assert!(has(
        &harness,
        Role::Button,
        "Typography Contains overridden values 2"
    ));
    assert!(has(&harness, Role::Image, "Contains overridden values"));
    assert!(
        harness
            .query_all_by_role(Role::Label)
            .any(|node| node.accesskit_node().value().as_deref() == Some("Inherited 16 px Body"))
    );
    harness
        .get_by_role_and_label(Role::Button, "Reset to inherited value")
        .click();
    harness.run();
    harness.run();
    assert_eq!(harness.state().resets, 1);
    assert!(!has(&harness, Role::Button, "Reset to inherited value"));
    assert!(has(&harness, Role::Button, "Typography 2"));
}

// RC-PROPERTY-PANEL-5.1: a query hides rows whose section, group, card, label and keywords miss a
// term, and sections without a match; a section title matches every row inside.
#[test]
fn a_query_filters_rows_and_sections() {
    let mut harness = harness(Host::default());
    type_query(&mut harness, "tall");
    assert_eq!(harness.state().query, "tall");
    assert!(harness.state().query_changes > 0);
    assert!(has(&harness, Role::TextInput, "Height"));
    assert!(!has(&harness, Role::TextInput, "Width"));
    assert!(!has(&harness, Role::Button, "Typography 2"));

    let mut harness = self::harness(Host {
        query: "font".to_owned(),
        ..Host::default()
    });
    harness.run();
    assert!(has(&harness, Role::TextInput, "Size"));
    assert!(!has(&harness, Role::Group, "Blur"));
    assert!(!has(&harness, Role::TextInput, "Width"));

    // A card matching the query opens.
    let mut harness = self::harness(Host {
        query: "blur".to_owned(),
        ..Host::default()
    });
    harness.run();
    assert!(has(&harness, Role::Group, "Blur"));
    assert!(!has(&harness, Role::TextInput, "Size"));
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
    assert!(!has(&harness, Role::TextInput, "Width"));
    harness.state_mut().query = "Width".to_owned();
    harness.run();
    assert!(has(&harness, Role::TextInput, "Width"));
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
    harness
        .get_by_role_and_label(Role::Button, "Clear filter")
        .click();
    harness.run();
    harness.run();
    assert_eq!(harness.state().query, "");
    assert!(has(&harness, Role::TextInput, "Width"));
    assert!(
        harness
            .get_by_role_and_label(Role::SearchInput, "Filter Box")
            .is_focused()
    );
}

// RC-PROPERTY-PANEL-1.3: a disabled panel disables its rows' controls and keeps its triggers.
#[test]
fn a_disabled_panel_keeps_its_triggers() {
    let mut harness = harness(Host {
        disabled: true,
        ..Host::default()
    });
    assert!(
        harness
            .get_by_role_and_label(Role::TextInput, "Width")
            .accesskit_node()
            .is_disabled()
    );
    harness
        .get_by_role_and_label(Role::Button, "Layout 2")
        .click();
    harness.run();
    assert!(!has(&harness, Role::TextInput, "Width"));
}

// RC-PROPERTY-PANEL-4.3, RC-PROPERTY-PANEL-4.4: rows in a container share one label column, as
// wide as the longest label; below 360 pixels labels stack over their controls.
#[test]
fn rows_share_a_label_column_and_stack_when_narrow() {
    let harness = harness(Host::default());
    let left = |name: &str| {
        harness
            .get_by_role_and_label(Role::TextInput, name)
            .rect()
            .left()
    };
    assert!((left("Width") - left("Height")).abs() < 0.5);

    let narrow = self::harness(Host {
        width_px: 320.0,
        ..Host::default()
    });
    let label = narrow
        .query_all_by_role(Role::Label)
        .find(|node| node.accesskit_node().value().as_deref() == Some("Width"))
        .map_or_else(|| panic!("the Width label"), |node| node.rect());
    let control = narrow
        .get_by_role_and_label(Role::TextInput, "Width")
        .rect();
    assert!(label.bottom() <= control.top() + 0.5);
}

/// A scope on its own over a group and an icon group.
#[test]
fn a_scope_filters_without_a_panel_and_icon_groups_are_named() {
    // RC-PROPERTY-PANEL-5.4, RC-PROPERTY-PANEL-6.2.
    let mut harness = Harness::new_ui_state(
        |ui, query: &mut String| {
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
        },
        String::new(),
    );
    assert!(has_any(&harness, Role::Group, "Alignment"));
    assert!(
        harness
            .query_by_role_and_label(Role::Button, "Justify")
            .is_some()
    );
    *harness.state_mut() = "color".to_owned();
    harness.run();
    harness.run();
    assert!(
        harness
            .query_by_role_and_label(Role::Button, "Justify")
            .is_none()
    );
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
    Harness::builder()
        .with_size(egui::vec2(520.0, 300.0))
        .build_ui_state(
            |ui, host: &mut Strip| {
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
            },
            host,
        )
}

// RC-FOUR-SIDE-1.1, RC-FOUR-SIDE-1.2: a box per side, named by the row and the side; logical
// sides read top, bottom, start and end.
#[test]
fn a_strip_has_a_box_per_side() {
    let harness = strip(Strip::default());
    assert!(has_any(&harness, Role::Group, "Margin"));
    for side in BoxSide::PHYSICAL {
        let name = format!("Margin {}", side.name().to_lowercase());
        assert!(
            harness
                .query_by_role_and_label(Role::TextInput, &name)
                .is_some(),
            "{name}"
        );
    }
    let logical = strip(Strip {
        sides: FourSides::Logical,
        ..Strip::default()
    });
    for name in ["Margin top", "Margin bottom", "Margin start", "Margin end"] {
        assert!(
            logical
                .query_by_role_and_label(Role::TextInput, name)
                .is_some(),
            "{name}"
        );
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
        harness
            .get_by_role_and_label(Role::Button, "Link top and bottom")
            .accesskit_node()
            .toggled(),
        Some(Toggled::True)
    );
    harness
        .get_by_role_and_label(Role::TextInput, "Margin top")
        .focus();
    harness.run();
    harness
        .get_by_role_and_label(Role::TextInput, "Margin top")
        .type_text("0");
    harness.run();
    assert_eq!(harness.state().values, ["10", "10", "3", "4"]);
    assert!(harness.state().changes > 0);

    // One toggle links all four.
    let mut harness = strip(Strip {
        link: Some(FourSideLink::All),
        ..Strip::default()
    });
    harness
        .get_by_role_and_label(Role::Button, "Link all sides")
        .click();
    harness.run();
    assert_eq!(harness.state().linked, [true, true]);
    harness
        .get_by_role_and_label(Role::TextInput, "Margin left")
        .focus();
    harness.run();
    harness
        .get_by_role_and_label(Role::TextInput, "Margin left")
        .type_text("5");
    harness.run();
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
    let invalid = |name: &str| {
        harness
            .get_by_role_and_label(Role::TextInput, name)
            .accesskit_node()
            .data()
            .invalid()
            .is_some()
    };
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
    let harness = Harness::new_ui_state(
        |ui, values: &mut [String; 4]| {
            let mut query = "left".to_owned();
            let _ = PropertyPanel::new("q").query(&mut query).show(ui, |ui| {
                let _ = FourSidePropertyStrip::new("Margin", values).show(ui);
                let _ = PropertyRow::new("Width").show(ui, |ui| ui.label("1"));
            });
        },
        Default::default(),
    );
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
    let mut harness = Harness::builder()
        .with_size(egui::vec2(520.0, 900.0))
        .build_ui_state(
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
            (query.map(str::to_owned), String::new()),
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
    assert!(!has_in(&harness, Role::TextInput, "Width"));
    harness.get_by_label("8");
    let mut harness = plain_panel(None, false);
    harness.get_by_role(Role::SearchInput).focus();
    harness.run();
    harness.get_by_role(Role::SearchInput).type_text("gap");
    harness.run();
    assert!(!has_in(&harness, Role::TextInput, "Width"));
    harness.get_by_label("8");
}

fn has_in<S>(harness: &Harness<'_, S>, role: Role, label: &str) -> bool {
    harness.query_by_role_and_label(role, label).is_some()
}

// RC-PROPERTY-PANEL-2.5: a hidden section draws nothing and its rows match no query.
#[test]
fn a_hidden_section_leaves_the_panel() {
    let harness = plain_panel(Some(""), true);
    assert!(!has_in(&harness, Role::Button, "Spacing"));
    assert!(harness.query_by_label("8").is_none());
    let harness = plain_panel(Some("gap"), true);
    assert!(harness.query_by_label("8").is_none());
    assert!(!has_in(&harness, Role::TextInput, "Width"));
}

// RC-PROPERTY-PANEL-3.1: a titled group is a group named by its title, its heading in capitals
// above its rows.
#[test]
fn a_titled_group_is_named_by_its_title() {
    let mut harness = harness(Host::default());
    harness.run();
    harness.get_by_role_and_label(Role::Group, "Font");
    let size = harness
        .get_by_role_and_label(Role::TextInput, "Size")
        .rect();
    let heading = harness.output().shapes.iter().find_map(|clipped| {
        if let egui::Shape::Text(text) = &clipped.shape
            && text.galley.text() == "FONT"
        {
            Some(text.pos.y)
        } else {
            None
        }
    });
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
    let area = harness
        .get_by_role_and_label(Role::TextInput, "Margin top")
        .rect()
        .center();
    let (dashes, solid) = box_strokes(&harness, area);
    assert_eq!(dashes, 0, "an unlinked box has no dashes");
    assert!(solid >= 1, "an unlinked box has a solid frame");
    harness
        .get_by_role_and_label(Role::Button, "Link top and bottom")
        .click();
    harness.run();
    harness.run();
    let (dashes, _) = box_strokes(&harness, area);
    assert!(dashes >= 8, "a linked box is drawn in dashes: {dashes}");
    let left = harness
        .get_by_role_and_label(Role::TextInput, "Margin left")
        .rect()
        .center();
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
    fn walk(shape: &egui::Shape, found: &mut Vec<egui::Rect>) {
        if let egui::Shape::Rect(rect) = shape
            && rect.stroke.width > 0.0
        {
            found.push(rect.rect);
        } else if let egui::Shape::Vec(shapes) = shape {
            for shape in shapes {
                walk(shape, found);
            }
        }
    }
    let mut harness = Harness::builder()
        .with_size(egui::vec2(260.0, 200.0))
        .build_ui_state(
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
            [String::new(), String::new(), String::new()],
        );
    harness.run();
    let theme = rusty_theme::Theme::of_ctx(&harness.ctx);
    let mut frames = Vec::new();
    for clipped in &harness.output().shapes {
        walk(&clipped.shape, &mut frames);
    }
    let input = |label: &str| {
        let text = harness.get_by_role_and_label(Role::TextInput, label).rect();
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
        assert!(
            harness.query_by_label(text).is_none(),
            "{text} is not read out"
        );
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

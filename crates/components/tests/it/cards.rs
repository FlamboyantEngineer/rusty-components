//! Behaviour of the card and the card grid, driven through their accessibility tree as a user
//! would: by role and label, with clicks and keys.

use std::collections::BTreeSet;

use egui::{Key, Role};
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};
use rusty_components::{
    Button, Card, CardGrid, CardGridItem, Presentation, PresentationStep, PresentationSteps,
    SelectionMode,
};

use super::support::{Drive as _, focused_label, primary};

// RC-CARD-1.1, RC-CARD-1.2, RC-CARD-1.3: a card is a region named by its title, a heading, with
// its description, actions, body and footer.
#[test]
fn a_card_is_a_region_named_by_its_title() {
    let harness = Harness::new_ui(|ui| {
        Card::new("row")
            .title("Orchard row")
            .description("Twelve trees")
            .heading_level(2)
            .actions(|ui| {
                ui.add(Button::new("Water"));
            })
            .footer(|ui| {
                ui.label("Updated Monday");
            })
            .show(ui, |ui| {
                ui.label("Body text");
            });
    });
    assert!(harness.shows(Role::Region, "Orchard row"));
    let heading = harness.get_by_role_and_label(Role::Heading, "Orchard row");
    assert_eq!(heading.accesskit_node().level(), Some(1));
    for text in ["Twelve trees", "Body text", "Updated Monday"] {
        assert!(harness.shows_label(text), "{text}");
    }
    assert!(harness.shows(Role::Button, "Water"));
}

// RC-CARD-3.1, RC-CARD-3.2: an action card's title is a button, and a press anywhere on the card
// that no inner control takes runs the action.
#[test]
fn a_press_on_an_action_card_activates_it() {
    let mut harness = Harness::new_ui_state(
        |ui, presses: &mut usize| {
            let response = Card::new("open")
                .title("Catalogue")
                .action()
                .actions(|ui| {
                    ui.add(Button::new("Inner"));
                })
                .show(ui, |ui| {
                    ui.label("Body text");
                });
            *presses += usize::from(response.activated);
        },
        0,
    );
    harness.click(Role::Button, "Catalogue").run();
    assert_eq!(*harness.state(), 1);
    // A pointer press on plain text in the body reaches the card.
    let at = harness.rect_of_label("Body text").center();
    let pos = egui::pos2(at.x, at.y);
    harness.event(egui::Event::PointerMoved(pos));
    for pressed in [true, false] {
        harness.event(primary(pos, pressed));
        harness.run();
    }
    assert_eq!(*harness.state(), 2);
    harness.click(Role::Button, "Inner").run();
    assert_eq!(*harness.state(), 2);
}

// RC-CARD-6.1, RC-CARD-6.2: the toggle, named Details and the title, hides the body and shows the
// summary; a controlled card reports the request and follows its owner.
#[test]
fn the_toggle_collapses_the_card() {
    let mut harness = Harness::new_ui_state(
        |ui, expanded: &mut bool| {
            let response = Card::new("harvest")
                .title("Harvest")
                .collapsible(true)
                .expanded(*expanded)
                .summary(|ui| {
                    ui.label("Forty percent");
                })
                .show(ui, |ui| {
                    ui.label("Body text");
                });
            if let Some(state) = response.expand_requested {
                *expanded = state;
            }
        },
        true,
    );
    let toggle = harness.get_by_role_and_label(Role::Button, "Details Harvest");
    assert_eq!(toggle.accesskit_node().data().is_expanded(), Some(true));
    assert!(!harness.shows_label("Forty percent"));
    toggle.click();
    harness.run();
    assert!(!*harness.state());
    assert!(!harness.shows_label("Body text"));
    assert!(harness.shows_label("Forty percent"));
}

// RC-CARD-4.2: a loading card draws placeholders in place of its body and is busy.
#[test]
fn a_loading_card_hides_its_body() {
    let harness = Harness::new_ui(|ui| {
        Card::new("weather")
            .title("Weather")
            .loading(true)
            .show(ui, |ui| {
                ui.label("Body text");
            });
    });
    assert!(!harness.shows_label("Body text"));
    assert!(
        harness
            .get_by_role_and_label(Role::Region, "Weather")
            .accesskit_node()
            .is_busy()
    );
}

// RC-CARD-7.1, RC-CARD-7.2: below its compact breakpoint the card moves its description behind
// More, which reveals it.
#[test]
fn a_narrow_card_moves_regions_behind_more() {
    let mut harness = Harness::builder()
        .with_size(egui::vec2(240.0, 400.0))
        .build_ui_state(
            |ui, presentation: &mut Option<Presentation>| {
                let response = Card::new("adaptive")
                    .title("Orchard row")
                    .description("Twelve trees")
                    .presentation_steps(PresentationSteps {
                        compact: Some(PresentationStep::width(360.0)),
                        minimal: None,
                    })
                    .show(ui, |ui| {
                        ui.label("Body text");
                    });
                *presentation = Some(response.presentation);
            },
            None,
        );
    harness.run();
    assert_eq!(*harness.state(), Some(Presentation::Compact));
    assert!(!harness.shows_label("Twelve trees"));
    harness.click(Role::Button, "Show more Orchard row").run();
    assert!(harness.shows_label("Twelve trees"));
}

/// The card grid sample's state.
#[derive(Default)]
struct Grid {
    selection: BTreeSet<String>,
    actions: Vec<String>,
}

fn bed_grid(ui: &mut egui::Ui, grid: &mut Grid) {
    let items: Vec<CardGridItem> = ["North", "South", "East", "West"]
        .iter()
        .map(|title| CardGridItem::new(title.to_lowercase(), *title))
        .collect();
    let response = CardGrid::new("beds")
        .selection_mode(SelectionMode::Multiple)
        .actions(true)
        .min_item_width(150.0)
        .show(ui, &items, &mut grid.selection, |ui, item, slot| {
            let mut card = Card::new(item.key()).title(item.key());
            if let Some(selection) = slot.selection {
                card = card.grid_selection(selection);
            }
            card.show(ui, |_| ());
        });
    grid.actions.extend(response.action);
}

// RC-CARD-5.1: the arrow keys move between cards in two dimensions.
#[test]
fn arrows_move_through_the_grid() {
    let mut harness = Harness::builder()
        .with_size(egui::vec2(340.0, 400.0))
        .build_ui_state(bed_grid, Grid::default());
    harness.run();
    harness.focus(Role::Row, "North").run();
    harness.press(Key::ArrowRight).run();
    assert_eq!(focused_label(&harness).as_deref(), Some("South"));
    harness.press(Key::ArrowDown).run();
    assert_eq!(focused_label(&harness).as_deref(), Some("West"));
    harness.press(Key::Home).run();
    assert_eq!(focused_label(&harness).as_deref(), Some("North"));
}

// RC-CARD-5.1: Up in the first row has no card above and stays.
#[test]
fn up_in_the_first_row_stays() {
    let mut harness = Harness::builder()
        .with_size(egui::vec2(340.0, 400.0))
        .build_ui_state(bed_grid, Grid::default());
    harness.run();
    harness.focus(Role::Row, "South").run();
    harness.press(Key::ArrowUp).run();
    assert_eq!(focused_label(&harness).as_deref(), Some("South"));
}

// RC-CARD-5.1: a typed letter moves to the next card whose text starts with it.
#[test]
fn typed_letters_move_through_the_grid() {
    let mut harness = Harness::builder()
        .with_size(egui::vec2(340.0, 400.0))
        .build_ui_state(bed_grid, Grid::default());
    harness.run();
    harness.focus(Role::Row, "North").run();
    harness.type_in(Role::Row, "North", "w").run();
    assert_eq!(focused_label(&harness).as_deref(), Some("West"));
}

// RC-CARD-5.3, RC-CARD-5.4: a press opens a card while none is selected; the checkbox selects,
// and then presses select.
#[test]
fn cards_open_until_some_are_selected() {
    let mut harness = Harness::new_ui_state(bed_grid, Grid::default());
    harness.run();
    harness.click(Role::Heading, "north").run();
    assert_eq!(harness.state().actions, vec!["north".to_owned()]);
    harness.click(Role::CheckBox, "Select south").run();
    harness.click(Role::Heading, "east").run();
    let selected: Vec<&str> = harness
        .state()
        .selection
        .iter()
        .map(String::as_str)
        .collect();
    assert_eq!(selected, ["east", "south"]);
    assert_eq!(
        harness
            .get_by_role_and_label(Role::Row, "South")
            .accesskit_node()
            .is_selected(),
        Some(true)
    );
}

/// The card's frame as painted: the 1 px stroked rect in the raised or surface fill.
fn card_frame<S>(harness: &Harness<'_, S>) -> Option<egui::epaint::RectShape> {
    let theme = rusty_components::Theme::of_ctx(&harness.ctx);
    let tinted = theme.tint(theme.accent(), theme.tokens.tint);
    harness.output().shapes.iter().find_map(|clipped| {
        if let egui::Shape::Rect(rect) = &clipped.shape
            && [theme.raised(), theme.surface(), tinted].contains(&rect.fill)
            && (rect.stroke.width - 1.0).abs() < f32::EPSILON
        {
            Some(rect.clone())
        } else {
            None
        }
    })
}

/// A card built by `build` with a body that records where its `Ui` starts, after `passes`.
fn built_card(build: fn(Card<'_>) -> Card<'_>) -> Harness<'static, egui::Pos2> {
    let mut harness = Harness::new_ui_state(
        move |ui, body: &mut egui::Pos2| {
            build(Card::new("card")).show(ui, |ui| {
                *body = ui.max_rect().min;
                ui.label("Body text");
            });
        },
        egui::Pos2::ZERO,
    );
    harness.run();
    harness
}

fn as_is(card: Card<'_>) -> Card<'_> {
    card
}

fn panel(card: Card<'_>) -> Card<'_> {
    card.variant(rusty_components::CardVariant::Panel)
}

fn selected(card: Card<'_>) -> Card<'_> {
    card.selected(true)
}

fn interactive_flush(card: Card<'_>) -> Card<'_> {
    card.interactive(true).flush(true)
}

fn comfortable(card: Card<'_>) -> Card<'_> {
    card.density(rusty_components::CardDensity::Comfortable)
}

fn compact(card: Card<'_>) -> Card<'_> {
    card.density(rusty_components::CardDensity::Compact)
}

fn tight(card: Card<'_>) -> Card<'_> {
    card.density(rusty_components::CardDensity::Tight)
}

fn small(card: Card<'_>) -> Card<'_> {
    card.size(rusty_components::Size::Sm)
}

// RC-CARD-2.1: a card draws on the raised surface, a panel card on the muted one.
#[test]
fn panel_cards_draw_on_the_muted_surface() {
    let harness = built_card(as_is);
    let theme = rusty_components::Theme::of_ctx(&harness.ctx);
    assert_eq!(
        card_frame(&harness).map(|frame| frame.fill),
        Some(theme.raised())
    );
    let harness = built_card(panel);
    assert_eq!(
        card_frame(&harness).map(|frame| frame.fill),
        Some(theme.surface())
    );
}

// RC-CARD-2.3: a selected card fills with the accent tint and keeps its border.
#[test]
fn selected_cards_fill_with_the_accent_tint() {
    let harness = built_card(selected);
    let theme = rusty_components::Theme::of_ctx(&harness.ctx);
    assert_eq!(
        card_frame(&harness).map(|frame| (frame.fill, frame.stroke.color)),
        Some((
            theme.tint(theme.accent(), theme.tokens.tint),
            theme.border()
        ))
    );
}

// RC-CARD-2.4: an interactive card strengthens its border under the pointer; a flush card has
// square corners.
#[test]
fn interactive_cards_strengthen_their_border_on_hover() {
    let mut harness = built_card(interactive_flush);
    let theme = rusty_components::Theme::of_ctx(&harness.ctx);
    let frame = card_frame(&harness);
    assert_eq!(
        frame.as_ref().map(|frame| frame.stroke.color),
        Some(theme.border())
    );
    assert_eq!(
        frame.as_ref().map(|frame| frame.corner_radius),
        Some(egui::CornerRadius::ZERO)
    );
    let rect = frame.map_or(egui::Rect::NOTHING, |frame| frame.rect);
    harness.hover_at(rect.center());
    harness.run();
    assert_eq!(
        card_frame(&harness).map(|frame| frame.stroke.color),
        Some(theme.border_strong())
    );
    let rounded = card_frame(&built_card(as_is)).map(|frame| frame.corner_radius);
    assert!(rounded.is_some_and(|corner| corner.nw > 0), "{rounded:?}");
}

/// How far into the card's frame its body starts.
fn body_inset(build: fn(Card<'_>) -> Card<'_>) -> egui::Vec2 {
    let harness = built_card(build);
    let frame = card_frame(&harness).map_or(egui::Rect::NOTHING, |frame| frame.rect);
    *harness.state() - frame.min
}

// RC-CARD-2.2, RC-CARD-2.6: a density gives the card one interior padding (10, 8 or 6 by 4 px)
// in place of the parts' insets; a small card insets its body 12 by 8 px instead of 16 by 12. The
// frame's 1 px border comes before either.
#[test]
fn densities_and_sizes_inset_the_body() {
    let near = |inset: egui::Vec2, x: f32, y: f32| {
        assert!(
            (inset.x - x - 1.0).abs() < 0.01 && (inset.y - y - 1.0).abs() < 0.01,
            "{inset:?} for {x} by {y}"
        );
    };
    near(body_inset(as_is), 16.0, 12.0);
    near(body_inset(small), 12.0, 8.0);
    near(body_inset(comfortable), 10.0, 10.0);
    near(body_inset(compact), 8.0, 8.0);
    near(body_inset(tight), 6.0, 4.0);
}

// RC-CARD-4.1: media draws first, edge to edge across the card's interior padding.
#[test]
fn media_spans_the_card_edge_to_edge() {
    type Seen = (Option<egui::Rect>, Option<egui::Rect>);
    let mut harness = Harness::new_ui_state(
        |ui, seen: &mut Seen| {
            Card::new("card")
                .title("Orchard row")
                .density(rusty_components::CardDensity::Comfortable)
                .media(|ui| {
                    seen.0 = Some(ui.max_rect());
                    ui.label("Media");
                })
                .show(ui, |ui| {
                    seen.1 = Some(ui.max_rect());
                    ui.label("Body text");
                });
        },
        (None, None),
    );
    harness.run();
    let frame = card_frame(&harness).map_or(egui::Rect::NOTHING, |frame| frame.rect);
    let (media, body) = *harness.state();
    let media = media.unwrap_or(egui::Rect::NOTHING);
    let body = body.unwrap_or(egui::Rect::NOTHING);
    assert!(
        (media.left() - frame.left() - 1.0).abs() < 0.01
            && (media.top() - frame.top() - 1.0).abs() < 0.01,
        "media {media:?} in {frame:?}"
    );
    assert!(
        (media.width() - (frame.width() - 2.0)).abs() < 0.01,
        "{media:?}"
    );
    let title = harness.rect_of(Role::Heading, "Orchard row");
    assert!(
        title.top() > media.top() && body.top() > title.top(),
        "media is not first"
    );
}

/// One selectable card in a grid, with leading content, a toggle and actions, at `width`.
fn full_header(ui: &mut egui::Ui, selection: &mut BTreeSet<String>, compact: bool) {
    let items = [CardGridItem::new("north", "North")];
    let _grid = CardGrid::new("header")
        .selection_mode(SelectionMode::Multiple)
        .show(ui, &items, selection, |ui, item, slot| {
            let mut card = Card::new(item.key())
                .title("North bed")
                .description("Twelve rows")
                .collapsible(true)
                .leading(|ui| {
                    let _pin = ui.add(Button::new("Pin"));
                })
                .actions(|ui| {
                    let _water = ui.add(Button::new("Water"));
                });
            if compact {
                card = card.presentation_steps(PresentationSteps {
                    compact: Some(PresentationStep::width(2000.0)),
                    minimal: None,
                });
            }
            if let Some(selection) = slot.selection {
                card = card.grid_selection(selection);
            }
            card.show(ui, |ui| {
                ui.label("Body text");
            });
        });
}

// RC-CARD-6.3: the header row runs grid checkbox, leading content, title block, toggle and More;
// actions follow on their own line.
#[test]
fn the_header_row_keeps_its_order() {
    let mut harness = Harness::new_ui_state(
        |ui, selection: &mut BTreeSet<String>| full_header(ui, selection, false),
        BTreeSet::new(),
    );
    harness.run();
    let rect = |role: Role, label: &str| harness.rect_of(role, label);
    let row = [
        rect(Role::CheckBox, "Select North bed"),
        rect(Role::Button, "Pin"),
        rect(Role::Heading, "North bed"),
        rect(Role::Button, "Details North bed"),
    ];
    for pair in row.windows(2) {
        assert!(
            pair[0].right() <= pair[1].left() + 0.5,
            "in order: {pair:?}"
        );
        assert!(
            pair[0].y_range().intersects(pair[1].y_range()),
            "on one row: {pair:?}"
        );
    }
    let water = rect(Role::Button, "Water");
    assert!(water.top() >= row[2].bottom(), "actions on their own line");
    let mut compact = Harness::new_ui_state(
        |ui, selection: &mut BTreeSet<String>| full_header(ui, selection, true),
        BTreeSet::new(),
    );
    compact.run();
    let toggle = compact.rect_of(Role::Button, "Details North bed");
    let more = compact.rect_of(Role::Button, "Show more North bed");
    assert!(toggle.right() <= more.left() + 0.5, "More ends the row");
    assert!(toggle.y_range().intersects(more.y_range()));
}

// RC-CARD-6.5: the toggle's chevron turns half a turn while the card is expanded.
#[test]
fn the_toggle_chevron_turns_while_expanded() {
    for expanded in [false, true] {
        let mut harness = Harness::new_ui(move |ui| {
            Card::new("harvest")
                .title("Harvest")
                .collapsible(true)
                .default_expanded(expanded)
                .show(ui, |ui| {
                    ui.label("Body text");
                });
        });
        harness.run();
        let theme = rusty_components::Theme::of_ctx(&harness.ctx);
        let toggle = harness.rect_of(Role::Button, "Details Harvest");
        let inside: Vec<egui::epaint::ClippedShape> = harness
            .output()
            .shapes
            .iter()
            .filter(|clipped| toggle.contains_rect(clipped.shape.visual_bounding_rect()))
            .cloned()
            .collect();
        let turns = if expanded { 0.5 } else { 0.0 };
        crate::drawing::assert_draws_turned_glyph(
            &crate::drawing::outline(&inside, theme.text()),
            (rusty_components::Glyph::ChevronDown, turns),
            rusty_components::Size::Sm.icon_size(theme.tokens),
            theme.text(),
            if expanded { "expanded" } else { "collapsed" },
        );
    }
}

// RC-CARD-7.1, RC-CARD-7.2: what More shows does not change the presentation, which would swing
// back and forth; a presentation changes back only 8 points past its breakpoint, and closes More.
#[test]
fn a_card_with_more_open_keeps_its_presentation() {
    let mut harness = Harness::builder()
        .with_size(egui::vec2(700.0, 500.0))
        .build_ui_state(
            |ui, (width, height, seen): &mut (f32, f32, Vec<Presentation>)| {
                ui.set_max_width(*width);
                let response = Card::new("orchard")
                    .title("Orchard")
                    .description("Twelve trees")
                    .actions(|ui| {
                        let _button = ui.button("Prune");
                    })
                    .presentation_steps(PresentationSteps {
                        compact: Some(PresentationStep {
                            width: Some(300.0),
                            height: Some(*height),
                        }),
                        minimal: None,
                    })
                    .show(ui, |ui| ui.add_space(40.0));
                seen.push(response.presentation);
            },
            (500.0, 0.0, Vec::new()),
        );
    harness.run_steps(4);
    assert_eq!(harness.state().2.last(), Some(&Presentation::Full));
    // A breakpoint just above the full card's height.
    harness.state_mut().1 = harness.rect_of(Role::Region, "Orchard").height() + 1.0;
    harness.run_steps(4);
    harness
        .click(Role::Button, "Show more Orchard")
        .run_steps(2);
    assert!(harness.shows_label("Twelve trees"));
    harness.state_mut().2.clear();
    harness.run_steps(10);
    assert_eq!(harness.state().2, [Presentation::Compact; 10]);

    // By width alone: narrow, then 4 and 9 points past the breakpoint.
    harness.state_mut().1 = 0.0;
    for (width, presentation) in [
        (290.0, Presentation::Compact),
        (304.0, Presentation::Compact),
        (309.0, Presentation::Full),
        (304.0, Presentation::Full),
    ] {
        harness.state_mut().0 = width;
        harness.run_steps(4);
        assert_eq!(harness.state().2.last(), Some(&presentation), "at {width}");
    }
    harness.state_mut().0 = 290.0;
    harness.run_steps(4);
    assert!(
        !harness.shows_label("Twelve trees"),
        "More closed meanwhile"
    );
}

// RC-CARD-1.2: a title alone stands at the top of the card and a footer is as tall as its text, as
// in ui-components; beside a control the title centres on it.
#[test]
fn a_title_and_a_footer_take_no_more_than_their_lines() {
    let height = |draw: fn(&mut egui::Ui)| {
        let mut harness = Harness::builder()
            .with_size(egui::vec2(400.0, 300.0))
            .build_ui(draw);
        harness.run_steps(3);
        harness.rect_of(Role::Region, "Orchard").height()
    };
    let title = height(|ui| {
        Card::new("orchard").title("Orchard").show(ui, |_| {});
    });
    let small = height(|ui| {
        Card::new("orchard")
            .title("Orchard")
            .size(rusty_components::Size::Sm)
            .show(ui, |_| {});
    });
    // The title's line of 1.4 times its size, not the 28 px of a row of controls.
    assert!(title < 74.0 && small < 54.0, "{title}, {small}");
    let footer = height(|ui| {
        Card::new("orchard")
            .title("Orchard")
            .footer(|ui| {
                ui.label("Twelve trees");
            })
            .show(ui, |_| {});
    });
    // 8 px of padding around an 18 px line and the rule over it.
    assert!((footer - title - 35.0).abs() < 1.5, "{footer} over {title}");
}

// RC-CARD-6.2: a card that holds its own state starts as `default_expanded` says, and its toggle
// hides the footer with the body.
#[test]
fn a_card_that_holds_its_state_starts_collapsed() {
    let mut harness = Harness::new_ui(|ui| {
        Card::new("own")
            .title("Harvest")
            .collapsible(true)
            .default_expanded(false)
            .footer(|ui| {
                ui.label("Footer text");
            })
            .show(ui, |ui| {
                ui.label("Body text");
            });
    });
    harness.run();
    for shown in [false, true, false] {
        assert_eq!(harness.shows_label("Body text"), shown);
        assert_eq!(harness.shows_label("Footer text"), shown);
        harness.click(Role::Button, "Details Harvest").run();
    }
}

// RC-CARD-7.1, RC-CARD-7.2: a card lower than its compact height is compact; a minimal one shows
// its abbreviation in place of the title.
#[test]
fn a_minimal_card_shows_its_abbreviation() {
    let mut harness = Harness::builder()
        .with_size(egui::vec2(240.0, 400.0))
        .build_ui(|ui| {
            Card::new("minimal")
                .title("Orchard row")
                .abbreviation("OR")
                .summary(|ui| {
                    ui.label("Twelve trees");
                })
                .presentation_steps(PresentationSteps {
                    compact: None,
                    minimal: Some(PresentationStep::width(360.0)),
                })
                .show(ui, |ui| {
                    ui.label("Body text");
                });
        });
    harness.run();
    let painted: Vec<String> = crate::drawing::painted_texts(&harness)
        .into_iter()
        .map(|painted| painted.text)
        .collect();
    assert!(painted.iter().any(|text| text == "OR"), "{painted:?}");
    assert!(!painted.iter().any(|text| text == "Orchard row"));
    assert!(!painted.iter().any(|text| text == "Twelve trees"));
}

// RC-CARD-2.4: `fill` gives the body the card's whole interior, within its border.
#[test]
fn a_filled_card_insets_nothing() {
    let inset = body_inset(|card| card.fill(true));
    assert!((inset - egui::vec2(1.0, 1.0)).length() < 0.01, "{inset:?}");
}

/// A grid of numbered cards in a scroll area 400 px high.
struct Many {
    count: usize,
    virtualized: Option<bool>,
    /// The cards drawn in the last frame.
    drawn: usize,
}

fn many(count: usize, virtualized: Option<bool>) -> Harness<'static, Many> {
    let mut harness = Harness::builder()
        .with_size(egui::vec2(340.0, 400.0))
        .build_ui_state(
            |ui, state: &mut Many| {
                state.drawn = 0;
                let items: Vec<CardGridItem> = (0..state.count)
                    .map(|n| CardGridItem::new(format!("c{n}"), format!("Card {n}")))
                    .collect();
                egui::ScrollArea::vertical().show(ui, |ui| {
                    let _ = CardGrid::new("many")
                        .label("Many")
                        .min_item_width(150.0)
                        .virtualized(state.virtualized)
                        .show(ui, &items, &mut BTreeSet::new(), |ui, item, _| {
                            state.drawn += 1;
                            // Rows differ in height.
                            let lines = if item.key().ends_with('7') { 4 } else { 1 };
                            Card::new(item.key()).title(item.key()).show(ui, |ui| {
                                for _ in 0..lines {
                                    ui.label("Line");
                                }
                                let _ = ui.add(Button::new(format!("Open {}", item.key())));
                            });
                        });
                });
            },
            Many {
                count,
                virtualized,
                drawn: 0,
            },
        );
    harness.run();
    harness.step();
    harness
}

// RC-CARD-5.5: past 100 cards only the rows near the view draw; `virtualized` says otherwise.
#[test]
fn a_long_grid_draws_the_rows_near_the_view() {
    let cases = [
        (100, None, 100..=100),
        (101, None, 2..=20),
        (1000, None, 2..=20),
        (1000, Some(false), 1000..=1000),
        (40, Some(true), 2..=20),
    ];
    for (count, virtualized, expected) in cases {
        let harness = many(count, virtualized);
        let drawn = harness.state().drawn;
        assert!(expected.contains(&drawn), "{count}: {drawn} drawn");
        let grid = harness.get_by_role_and_label(Role::Grid, "Many");
        assert_eq!(grid.accesskit_node().data().size_of_set(), Some(count));
    }
}

// RC-CARD-5.5: End, an arrow and typed text move to cards out of view and scroll them in; the
// place of each card among all is told.
#[test]
fn focus_moves_scroll_a_card_of_a_long_grid_in() {
    let mut harness = many(1000, None);
    harness.focus(Role::Row, "Card 0").run();
    let expect_shown = |harness: &Harness<'_, Many>, name: &str, place: usize| {
        assert_eq!(focused_label(harness).as_deref(), Some(name));
        let card = harness.get_by_role_and_label(Role::Row, name);
        let rect = card.rect();
        assert!(
            rect.min.y >= -1.0 && rect.max.y <= 401.0,
            "{name} at {rect:?}"
        );
        assert_eq!(card.accesskit_node().data().position_in_set(), Some(place));
    };
    harness.press(Key::End).run();
    expect_shown(&harness, "Card 999", 999);
    assert!(harness.state().drawn <= 24, "{}", harness.state().drawn);
    harness.press(Key::ArrowUp).run();
    harness.press(Key::ArrowUp).run();
    harness.press(Key::ArrowUp).run();
    harness.press(Key::ArrowUp).run();
    expect_shown(&harness, "Card 991", 991);
    harness.press(Key::Home).run();
    expect_shown(&harness, "Card 0", 0);
    harness.event(egui::Event::Text("Card 5".to_owned()));
    harness.run();
    expect_shown(&harness, "Card 5", 5);
}

// RC-CARD-5.5: a card whose control has the focus stays drawn while the reader scrolls on.
#[test]
fn a_card_with_the_focus_inside_stays_drawn() {
    let mut harness = many(1000, None);
    harness.focus(Role::Button, "Open c3").run();
    harness.event(egui::Event::PointerMoved(egui::pos2(100.0, 200.0)));
    for _ in 0..10 {
        harness.event(super::support::wheel_event(egui::vec2(0.0, -400.0)));
        harness.run();
    }
    assert_eq!(focused_label(&harness).as_deref(), Some("Open c3"));
    let card = harness.get_by_role_and_label(Role::Row, "Card 3");
    assert!(card.rect().max.y < 0.0, "scrolled away: {:?}", card.rect());
}

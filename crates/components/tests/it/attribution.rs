//! Behaviour of attributions, driven through their accessibility tree.

use egui::Role;
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};
use rusty_components::{
    Attribution, AttributionSegment, CardTrigger, Person, parse_attribution_template,
};

use super::support::Drive as _;

/// Noon, Dec 14, 2026 UTC.
const NOW: f64 = 1_797_249_600.0;

fn maria() -> Person {
    Person::new("  Maria Santos ").color_key("maria")
}

/// The text read out, its pieces joined by single spaces.
fn read_text(harness: &Harness<'_>) -> String {
    harness
        .query_all_by_role(Role::Label)
        .filter_map(|node| node.accesskit_node().value())
        .map(|text| text.trim().to_owned())
        .collect::<Vec<_>>()
        .join(" ")
}

// RC-ATTRIBUTION-1.1: tokens split the template; other braces stay literal.
#[test]
fn templates_split_into_text_and_tokens() {
    assert_eq!(
        parse_attribution_template("Edited {time} by {person} {x}"),
        vec![
            AttributionSegment::Text("Edited "),
            AttributionSegment::Time,
            AttributionSegment::Text(" by "),
            AttributionSegment::Person,
            AttributionSegment::Text(" {x}"),
        ]
    );
    assert_eq!(
        parse_attribution_template("{person}{time}"),
        vec![AttributionSegment::Person, AttributionSegment::Time]
    );
}

// RC-ATTRIBUTION-1.1, RC-ATTRIBUTION-1.2, RC-ATTRIBUTION-1.3: the default sentence starts with the
// capitalized time and names the trimmed person.
#[test]
fn default_sentence_reads_time_by_person() {
    let mut harness = Harness::new_ui(|ui| {
        Attribution::new("2026-12-13", NOW).person(maria()).show(ui);
    });
    harness.run();
    assert_eq!(read_text(&harness), "Yesterday by Maria Santos");
}

// RC-ATTRIBUTION-1.2: inside the sentence the time keeps its mid-sentence form; a missing time
// reads as unknown, capitalized only at the start; a blank name reads Unnamed.
#[test]
fn time_is_capitalized_only_at_the_start() {
    let mut harness = Harness::new_ui(|ui| {
        Attribution::new("2026-12-13", NOW)
            .person(maria())
            .template("Edited {time} by {person}")
            .show(ui);
        Attribution::new("", NOW).person(Person::new(" ")).show(ui);
        Attribution::new("2026-10-02", NOW)
            .template("Due {time}")
            .show(ui);
    });
    harness.run();
    assert_eq!(
        read_text(&harness),
        "Edited yesterday by Maria Santos Unknown time by Unnamed Due Oct 2, 2026"
    );
}

// RC-ATTRIBUTION-1.2: a time zone reads each time on its own half of the year's clock.
#[cfg(any(feature = "conversation", feature = "data-views"))]
#[test]
fn a_time_zone_reads_each_half_of_the_year() {
    let paris = jiff::tz::TimeZone::get("Europe/Paris").expect("a known zone");
    let mut harness = Harness::new_ui(|ui| {
        Attribution::new("2026-07-01T22:30:00Z", NOW)
            .time_zone(paris.clone())
            .show(ui);
        Attribution::new("2026-11-01T22:30:00Z", NOW)
            .time_zone(paris.clone())
            .show(ui);
    });
    harness.run();
    assert_eq!(
        read_text(&harness),
        "Jul 2, 2026, 12:30 AM Nov 1, 2026, 11:30 PM"
    );
}

// RC-ATTRIBUTION-1.1, RC-ATTRIBUTION-1.3, RC-ATTRIBUTION-1.5: without a person the sentence is the
// time alone; the avatar is decorative and nothing is a tab stop without a card.
#[test]
fn plain_sentence_has_no_tab_stop() {
    let mut harness = Harness::new_ui(|ui| {
        Attribution::new("2026-12-14T11:42:00Z", NOW).show(ui);
        Attribution::new("2026-12-14T11:42:00Z", NOW)
            .person(maria())
            .show_avatar(true)
            .show(ui);
    });
    harness.run();
    assert_eq!(
        read_text(&harness),
        "18 minutes ago 18 minutes ago by Maria Santos"
    );
    assert!(harness.query_by_role(Role::Image).is_none());
    assert!(harness.query_by_role(Role::Button).is_none());
}

// RC-ATTRIBUTION-1.4: with a card, the name is a button that opens it on press, in a popover
// named by the person, and reports it as expanded.
#[test]
fn name_opens_the_card_on_press() {
    let mut harness = Harness::new_ui(|ui| {
        Attribution::new("2026-12-13", NOW)
            .person(maria())
            .card(|ui| {
                ui.label("Field research");
            })
            .show(ui);
    });
    harness.run();
    let name = harness.get_by_role_and_label(Role::Button, "Maria Santos");
    assert_eq!(name.accesskit_node().data().is_expanded(), Some(false));
    name.click();
    harness.run();
    harness.get_by_label("Field research");
    harness.get_by_role_and_label(Role::Dialog, "Maria Santos");
    let name = harness.get_by_role_and_label(Role::Button, "Maria Santos");
    assert_eq!(name.accesskit_node().data().is_expanded(), Some(true));
}

// RC-ATTRIBUTION-1.4: a hover card opens when keyboard focus reaches the name, after its delay.
#[test]
fn hover_card_opens_on_focus() {
    let mut harness = Harness::new_ui(|ui| {
        Attribution::new("2026-12-13", NOW)
            .person(maria())
            .card_trigger(CardTrigger::Hover)
            .card(|ui| {
                ui.label("Field research");
            })
            .show(ui);
    });
    harness.run();
    assert!(!harness.shows_label("Field research"));
    // The time, which tells its date on focus, then the name.
    harness.press(egui::Key::Tab).run();
    harness.press(egui::Key::Tab).run();
    // Egui's clock advances by the harness step: past the 600 ms opening delay.
    harness.run_steps(10);
    harness.get_by_label("Field research");
    let name = harness.get_by_role_and_label(Role::Button, "Maria Santos");
    assert!(name.accesskit_node().is_focused());
}

// RC-ATTRIBUTION-1.3: the small avatar's initials have the size of a small avatar's.
#[test]
fn the_initials_fit_the_small_avatar() {
    let mut harness = Harness::new_ui(|ui| {
        Attribution::new("2026-12-14T11:42:00Z", NOW)
            .person(maria())
            .show_avatar(true)
            .show(ui);
    });
    harness.run();
    let theme = rusty_theme::Theme::of_ctx(&harness.ctx);
    let initials = crate::drawing::painted_text(&harness, "MS");
    assert_eq!(initials.format.font_id.size, theme.tokens.font_size_2xs);
}

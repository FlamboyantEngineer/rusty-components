//! Behaviour of avatars, avatar groups, user identities, steps, description lists and relative
//! times, driven through their accessibility tree.

use egui::Role;
use egui_kittest::{Harness, kittest::Queryable as _};
use rusty_components::{
    Avatar, AvatarGroup, DescriptionList, DescriptionRow, PresenceStatus, Relation, RelativeTime,
    Step, StepStatus, Steps, UserIdentity, color_index, describe_relative_time, initials,
};

// RC-AVATAR-1.2: initials come from the first and last words, else the first two characters.
#[test]
fn initials_from_names() {
    assert_eq!(initials("Ada  Byron Lovelace "), "AL");
    assert_eq!(initials("grace"), "GR");
    assert_eq!(initials("   "), "?");
}

// RC-AVATAR-1.3: the color slot is ui-components' rolling hash, so both libraries agree.
#[test]
fn color_slots_match_ui_components() {
    assert_eq!(color_index("Ada Lovelace", 8), 3);
    assert_eq!(color_index("Grace Hopper", 8), 4);
    assert_eq!(color_index(" x ", 8), 0);
    assert_eq!(color_index("😀", 8), 3);
    assert_eq!(color_index("anything", 0), 0);
}

// RC-AVATAR-3.1, RC-AVATAR-11.2: an avatar is an image named by the person, with the status.
#[test]
fn avatar_is_a_named_image() {
    let mut harness = Harness::new_ui(|ui| {
        ui.add(Avatar::new("Ada Lovelace").status(PresenceStatus::Away));
        ui.add(Avatar::new("Grace Hopper").decorative(true));
        ui.add(Avatar::new(" "));
    });
    harness.run();
    harness.get_by_role_and_label(Role::Image, "Ada Lovelace, Away");
    harness.get_by_role_and_label(Role::Image, "Unnamed");
    assert!(
        harness
            .query_by_role_and_label(Role::Image, "Grace Hopper")
            .is_none(),
        "a decorative avatar is not read"
    );
}

// RC-AVATAR-GROUP-1.2, RC-AVATAR-GROUP-2.1: past the maximum a count stands for the rest, and the
// group is named by everyone.
#[test]
fn avatar_group_counts_the_hidden_people() {
    let mut harness = Harness::new_ui(|ui| {
        ui.add(
            AvatarGroup::new(
                [
                    "Ada Lovelace",
                    "Grace Hopper",
                    "Alan Turing",
                    "Edsger Dijkstra",
                ]
                .map(Avatar::new),
            )
            .max_visible(2),
        );
    });
    harness.run();
    harness.get_by_role_and_label(
        Role::Group,
        "Ada Lovelace, Grace Hopper, Alan Turing, Edsger Dijkstra",
    );
    harness.get_by_role_and_label(Role::Image, "2 more people: Alan Turing, Edsger Dijkstra");
    assert_eq!(harness.query_all_by_role(Role::Image).count(), 3);
}

// RC-USER-IDENTITY-1.5, RC-USER-IDENTITY-1.7: the name identifies the person, the avatar is
// decorative and the status is read after them.
#[test]
fn user_identity_reads_name_then_status() {
    let mut harness = Harness::new_ui(|ui| {
        ui.add(
            UserIdentity::new(Avatar::new("Ada Lovelace"))
                .description("Analyst")
                .status(PresenceStatus::Busy),
        );
    });
    harness.run();
    harness.get_by_label("Ada Lovelace");
    harness.get_by_label("Analyst");
    harness.get_by_role_and_label(Role::Image, "Busy");
    assert!(
        harness
            .query_by_role_and_label(Role::Image, "Ada Lovelace")
            .is_none()
    );
}

fn import_steps() -> Vec<Step> {
    vec![
        Step::new("upload", "Upload"),
        Step::new("prepare", "Prepare").description("Match the columns"),
        Step::new("review", "Review").optional(true),
        Step::new("import", "Import"),
    ]
}

// RC-STEPS-1.2: steps before the current one are complete and after it upcoming; an error on the
// current step wins.
#[test]
fn steps_resolve_their_status() {
    let steps = Steps::new(import_steps()).current("review");
    assert_eq!(
        steps.statuses(),
        [
            StepStatus::Complete,
            StepStatus::Complete,
            StepStatus::Current,
            StepStatus::Upcoming
        ]
    );
    let failed = Steps::new([
        Step::new("a", "A").status(StepStatus::Skipped),
        Step::new("b", "B").status(StepStatus::Error),
    ])
    .current("b");
    assert_eq!(failed.statuses(), [StepStatus::Skipped, StepStatus::Error]);
    let done = Steps::new(import_steps()).complete(true);
    assert!(
        done.statuses()
            .iter()
            .all(|status| *status == StepStatus::Complete)
    );
}

#[derive(Default)]
struct Pressed {
    step: Option<String>,
}

// RC-STEPS-2.1, RC-STEPS-3.2: settled steps other than the current one are buttons named with
// their status words; pressing one reports it.
#[test]
fn settled_steps_can_be_returned_to() {
    let mut harness = Harness::new_ui_state(
        |ui, pressed: &mut Pressed| {
            let response = Steps::new(import_steps())
                .current("review")
                .pressable(true)
                .show(ui);
            if let Some(step) = response.action {
                pressed.step = Some(step);
            }
        },
        Pressed::default(),
    );
    harness.run();
    harness.get_by_role_and_label(Role::List, "Steps");
    harness
        .get_by_role_and_label(Role::Button, "Prepare Completed Match the columns")
        .click();
    harness.run();
    assert_eq!(harness.state().step.as_deref(), Some("prepare"));
    assert!(
        harness
            .query_by_role_and_label(Role::Button, "Review Optional")
            .is_none(),
        "the current step is not a button"
    );
    harness.get_by_role_and_label(Role::ListItem, "Import");
}

// RC-DESCRIPTION-LIST-1.1, RC-DESCRIPTION-LIST-1.2: each row reads its label, value and second
// definition; empty values stay.
#[test]
fn description_rows_read_label_and_values() {
    let mut harness = Harness::new_ui(|ui| {
        ui.add(
            DescriptionList::new([
                DescriptionRow::new("Owner", "Ada Lovelace").secondary("Since March"),
                DescriptionRow::new("Pages", "0"),
            ])
            .name("Details"),
        );
    });
    harness.run();
    harness.get_by_role_and_label(Role::List, "Details");
    harness.get_by_role_and_label(Role::ListItem, "Owner Ada Lovelace Since March");
    harness.get_by_role_and_label(Role::ListItem, "Pages 0");
}

/// 2026-12-14 12:00:00 UTC.
const NOON: f64 = 1_797_249_600.0;

// RC-RELATIVE-TIME-1.2: minutes within an hour, rounded hours within a day, days within a week,
// the absolute date farther.
#[test]
fn relative_words() {
    let words = |value: &str| {
        describe_relative_time(value, NOON, 0, 7)
            .map(|description| description.text)
            .unwrap_or_default()
    };
    assert_eq!(words("2026-12-14T11:59:30Z"), "Now");
    assert_eq!(words("2026-12-14T11:58:59Z"), "1 minute ago");
    assert_eq!(words("2026-12-14T11:55:00Z"), "5 minutes ago");
    assert_eq!(words("2026-12-14T14:00:00+00:00"), "In 2 hours");
    assert_eq!(words("2026-12-13"), "Yesterday");
    assert_eq!(words("2026-12-17"), "In 3 days");
    assert_eq!(words("2026-11-01"), "Nov 1, 2026");
    assert_eq!(words("2026-11-01T09:30"), "Nov 1, 2026, 9:30 AM");
    assert_eq!(describe_relative_time("soon", NOON, 0, 7), None);
    let past = describe_relative_time("2026-12-13", NOON, 0, 7).map(|d| d.relation);
    assert_eq!(past, Some(Relation::Past));
}

// RC-RELATIVE-TIME-1.4, RC-RELATIVE-TIME-3.1: the words are read, the absolute date describes
// them; an unreadable value shows its placeholder.
#[test]
fn relative_time_reads_its_words() {
    let mut harness = Harness::new_ui(|ui| {
        ui.add(RelativeTime::new("2026-12-14T11:55:00Z", NOON));
        ui.add(RelativeTime::new("", NOON).placeholder("Never"));
    });
    harness.run();
    harness.get_by_label("5 minutes ago");
    harness.get_by_label("Never");
}

// RC-RELATIVE-TIME-1.5, RC-RELATIVE-TIME-3.2: mid-sentence words keep their lower case, an
// absolute date is never re-cased, and without a tooltip the words stay a plain label.
#[test]
fn relative_time_mid_sentence_form() {
    // Noon, Dec 14, 2026 UTC.
    let now = 1_797_249_600.0;
    let mut harness = Harness::new_ui(|ui| {
        ui.add(
            RelativeTime::new("2026-12-13", now)
                .capitalize(false)
                .show_tooltip(false),
        );
        ui.add(RelativeTime::new("2026-10-02", now).capitalize(false));
        ui.add(RelativeTime::new("soon", now).placeholder("not set"));
    });
    harness.run();
    harness.get_by_role_and_label(Role::Label, "yesterday");
    harness.get_by_role_and_label(Role::Label, "Oct 2, 2026");
    harness.get_by_role_and_label(Role::Label, "Not set");
}

/// Where `text` is painted.
fn painted(harness: &Harness<'_>, text: &str) -> egui::Rect {
    harness
        .output()
        .shapes
        .iter()
        .find_map(|clipped| match &clipped.shape {
            egui::Shape::Text(shape) if shape.galley.job.text == text => {
                Some(shape.galley.rect.translate(shape.pos.to_vec2()))
            }
            _ => None,
        })
        .unwrap_or_else(|| panic!("{text} is not painted"))
}

// RC-DESCRIPTION-LIST-1.2: a label too long for its column wraps in it and never reaches its
// value.
#[test]
fn a_long_description_label_wraps_beside_its_value() {
    let label = "Approved by the finance department on";
    for (width, columns) in [(240.0, 1), (320.0, 1), (720.0, 4), (1000.0, 4)] {
        let harness = Harness::builder()
            .with_size(egui::vec2(width, 300.0))
            .build_ui(|ui| {
                ui.add(
                    DescriptionList::new([
                        DescriptionRow::new(label, "4 May"),
                        DescriptionRow::new("Owner", "Ana Lima"),
                    ])
                    .columns(columns),
                );
            });
        let (label, value) = (painted(&harness, label), painted(&harness, "4 May"));
        assert!(
            label.max.x <= value.min.x,
            "at {width}: the label ends at {} and the value starts at {}",
            label.max.x,
            value.min.x
        );
    }
}

// RC-AVATAR-1.2: a character is what a reader sees as one: a flag, a family, a letter with its
// accent or vowel sign.
#[test]
fn initials_keep_characters_whole() {
    assert_eq!(initials("\u{1f1f5}\u{1f1f9} Team"), "\u{1f1f5}\u{1f1f9}T");
    let family = "\u{1f468}\u{200d}\u{1f469}\u{200d}\u{1f467}";
    assert_eq!(initials(&format!("{family} Costa")), format!("{family}C"));
    assert_eq!(initials("e\u{301}va"), "E\u{301}V");
    assert_eq!(
        initials("\u{915}\u{93f}\u{930}\u{923}"),
        "\u{915}\u{93f}\u{930}"
    );
}

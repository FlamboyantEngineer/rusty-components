//! Behaviour of avatars, avatar groups, user identities, steps, description lists and relative
//! times, driven through their accessibility tree.

use crate::drawing::{
    assert_draws_glyph, assert_painted, circles, outline, painted_text, segments,
};
use egui::Role;
use egui_kittest::{Harness, kittest::Queryable as _};
use rusty_components::Size;
use rusty_components::{
    Avatar, AvatarGroup, AvatarKind, AvatarShape, AvatarVariant, Date, DescriptionList,
    DescriptionRow, Glyph, PresenceStatus, Relation, RelativeTime, RowSpan, Step, StepStatus,
    Steps, UserIdentity, color_index, describe_relative_time, initials,
};

use super::support::{Drive as _, page_of, window, window_of};

// RC-AVATAR-1.2: initials come from the first and last words, else the first two characters.
#[test]
fn initials_from_names() {
    assert_eq!(initials("Ada  Byron Lovelace "), "AL");
    assert_eq!(initials("grace"), "GR");
    assert_eq!(initials("   "), "?");
}

// RC-AVATAR-1.2: initials take each word's first letter or digit, skip words without one and keep
// a letter whose capital is two letters, as ui-components' getInitials.
#[test]
fn initials_take_letters_as_ui_components() {
    assert_eq!(initials("Ana Lopez (Guest)"), "AG");
    assert_eq!(initials("(Guest)"), "GU");
    assert_eq!(initials("Ana \u{1f389}"), "AN");
    assert_eq!(initials("Ana -"), "AN");
    assert_eq!(initials("\u{df}en Ort"), "\u{df}O");
    assert_eq!(initials("\u{df}"), "SS");
    assert_eq!(initials("\u{1f389} -"), "\u{1f389}-");
    assert_eq!(initials("--"), "--");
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
        !harness.shows(Role::Image, "Grace Hopper"),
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
    // Without a maximum everyone shows.
    let mut everyone = Harness::new_ui(|ui| {
        let people = (1..=7).map(|at| Avatar::new(format!("Person {at}")));
        ui.add(AvatarGroup::new(people));
    });
    everyone.run();
    assert_eq!(everyone.query_all_by_role(Role::Image).count(), 7);
    assert!(everyone.query_by_label_contains("more people").is_none());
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
    assert!(!harness.shows(Role::Image, "Ada Lovelace"));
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
    let mut harness = page_of(Pressed::default(), |ui, pressed| {
        let response = Steps::new(import_steps())
            .current("review")
            .pressable(true)
            .show(ui);
        if let Some(step) = response.action {
            pressed.step = Some(step);
        }
    });
    harness.run();
    harness.get_by_role_and_label(Role::List, "Steps");
    harness
        .click(Role::Button, "Prepare Completed Match the columns")
        .run();
    assert_eq!(harness.state().step.as_deref(), Some("prepare"));
    assert!(
        !harness.shows(Role::Button, "Review Optional"),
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
    let long = describe_relative_time("2023-02-07", NOON, 0, 5_000).map(|d| d.text);
    assert_eq!(long.as_deref(), Some("1,406 days ago"));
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

// RC-DESCRIPTION-LIST-1.2: a label too long for its column wraps in it and never reaches its
// value.
#[test]
fn a_long_description_label_wraps_beside_its_value() {
    let label = "Approved by the finance department on";
    for (width, columns) in [(240.0, 1), (320.0, 1), (720.0, 4), (1000.0, 4)] {
        let harness = window(egui::vec2(width, 300.0), |ui| {
            ui.add(
                DescriptionList::new([
                    DescriptionRow::new(label, "4 May"),
                    DescriptionRow::new("Owner", "Ana Lima"),
                ])
                .columns(columns),
            );
        });
        let (label, value) = (
            assert_painted(&harness, label),
            assert_painted(&harness, "4 May"),
        );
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
    assert_eq!(
        initials("\u{1f1f5}\u{1f1f9} \u{1f1e7}\u{1f1f7}"),
        "\u{1f1f5}\u{1f1f9}\u{1f1e7}\u{1f1f7}"
    );
    let family = "\u{1f468}\u{200d}\u{1f469}\u{200d}\u{1f467}";
    assert_eq!(
        initials(&format!("{family} \u{2014}")),
        format!("{family}\u{2014}")
    );
    assert_eq!(initials("e\u{301}va"), "E\u{301}V");
    assert_eq!(
        initials("\u{915}\u{93f}\u{930}\u{923}"),
        "\u{915}\u{93f}\u{930}"
    );
}

/// The moment `ahead` seconds after [`NOON`], as a date and time in UTC.
fn stamp(ahead: i64) -> String {
    let seconds = NOON as i64 + ahead;
    let (day, time) = (seconds.div_euclid(86_400), seconds.rem_euclid(86_400));
    format!(
        "{}T{:02}:{:02}:{:02}Z",
        Date::from_days(day),
        time / 3600,
        time / 60 % 60,
        time % 60
    )
}

// RC-RELATIVE-TIME-1.3: the words stay until `next_change` and no longer, for a coming moment
// too: it reads in days until 23.5 hours are left, and an absolute date turns into words.
#[test]
fn next_change_tells_when_the_words_change() {
    let described = |value: &str, passed: i64| {
        describe_relative_time(value, NOON + passed as f64, 0, 2)
            .map(|description| (description.text, description.next_change))
            .unwrap_or_default()
    };
    let (words, next) = described(&stamp(61), 0);
    assert_eq!(words, "In 1 minute");
    assert!(next <= 2.0, "{next}");
    let (words, next) = described(&stamp(24 * 3600), 0);
    assert_eq!(words, "Tomorrow");
    assert!((next - 1800.0).abs() < 2.0, "{next}");
    for ahead in (-90_000..400_000_i64).step_by(617) {
        let value = stamp(ahead);
        let (words, next) = described(&value, 0);
        let wait = next.ceil() as i64;
        for passed in [1, wait / 3, wait / 2, wait - 1] {
            if (1..wait).contains(&passed) {
                assert_eq!(described(&value, passed).0, words, "{ahead} after {passed}");
            }
        }
    }
}

// RC-RELATIVE-TIME-1.3: an absolute date still ahead asks for the frame that turns it into words,
// and looks at the clock once a minute until then, as a sleep moves that moment.
#[test]
fn a_coming_absolute_date_asks_for_a_frame() {
    let ctx = egui::Context::default();
    let mut delay = std::time::Duration::MAX;
    for _ in 0..4 {
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            ui.add(RelativeTime::new("2026-12-24", NOON));
        });
        out.textures_delta.clear();
        delay = out.viewport_output[&egui::ViewportId::ROOT].repaint_delay;
    }
    assert_eq!(delay, std::time::Duration::from_mins(1));
}

// RC-RELATIVE-TIME-1.1: an offset is `Z`, `±HH`, `±HHMM` or `±HH:MM`, a clock part has two
// digits, and a named zone needs its offset beside it.
#[test]
fn offsets_and_clocks_are_read_strictly() {
    let words =
        |value: &str| describe_relative_time(value, NOON, 0, 7).map(|description| description.text);
    let hour_ago = Some("1 hour ago".to_owned());
    for value in [
        "2026-12-14T16:00:00+05",
        "2026-12-14T16:00:00+0500",
        "2026-12-14T16:00:00+05:00",
        "2026-12-14T06:00-05",
        "2026-12-14T11:00:00.250Z",
        "2026-12-14T16:30:00+05:30[Asia/Kolkata]",
        "2026-12-14 11:00",
    ] {
        assert_eq!(words(value), hour_ago, "{value}");
    }
    for value in [
        "2026-12-14T11:00:00+99:00",
        "2026-12-14T11:00:00+05:60",
        "2026-12-14T11:00:00+a05:30",
        "2026-12-14T11:00:00+5",
        "2026-12-14T11:00:00+05:3",
        "2026-12-14T11:00:60Z",
        "2026-12-14T9:5",
        "2026-12-14T11:00:5Z",
        "2026-12-14T+1:00",
        "2026-12-14T11:00:00[Asia/Tokyo]",
        "2026-12-14T11:00:00:00Z",
    ] {
        assert_eq!(words(value), None, "{value}");
    }
}

// RC-RELATIVE-TIME-1.1: a time zone gives each instant its own offset: a summer time read in
// winter keeps its summer hour and day.
#[cfg(feature = "conversation")]
#[test]
fn a_time_zone_reads_each_half_of_the_year() {
    use rusty_components::{
        ChatConversation, ChatDateSeparator, ChatList, describe_relative_time_in,
    };

    let paris = jiff::tz::TimeZone::get("Europe/Paris").expect("a bundled zone");
    let absolute = |value: &str| {
        describe_relative_time_in(value, NOON, &paris, 7).map(|description| description.absolute)
    };
    assert_eq!(
        absolute("2026-07-01T12:00:00Z").as_deref(),
        Some("Jul 1, 2026, 2:00 PM")
    );
    assert_eq!(
        absolute("2026-07-01T22:30:00Z").as_deref(),
        Some("Jul 2, 2026, 12:30 AM")
    );
    assert_eq!(
        absolute("2026-12-01T22:30:00Z").as_deref(),
        Some("Dec 1, 2026, 11:30 PM")
    );
    // Without an offset a value is on the reader's own clock: 12:30 in Paris is 11:30 UTC.
    assert_eq!(
        describe_relative_time_in("2026-12-14T12:30:00", NOON, &paris, 7).map(|d| d.text),
        Some("30 minutes ago".to_owned())
    );
    let mut harness = Harness::new_ui(move |ui| {
        ui.add(RelativeTime::new("2026-07-01T22:30:00Z", NOON).time_zone(paris.clone()));
        ui.add(ChatDateSeparator::new("2026-07-01T22:30:00Z", NOON).time_zone(paris.clone()));
        let row = ChatConversation::new("a", "Harbour").time("2026-07-01T22:30:00Z");
        ChatList::new("chats", &[row])
            .now(NOON)
            .time_zone(paris.clone())
            .show(ui);
    });
    harness.run();
    harness.get_by_role_and_label(Role::Label, "Jul 2, 2026, 12:30 AM");
    harness.get_by_label("Thursday, July 2, 2026");
    harness
        .query_all_by_label_contains("Jul 2, 2026, 12:30 AM")
        .find(|node| egui_kittest::kittest::NodeT::accesskit_node(node).role() == Role::Row)
        .expect("the row reads its time");
}

/// The import's steps as `build` sets them up.
fn steps(build: fn(Steps) -> Steps) -> Harness<'static> {
    let mut harness = Harness::new_ui(move |ui| {
        let _ = build(Steps::new(import_steps())).show(ui);
    });
    harness.run();
    harness
}

/// The texts the frame painted.
fn words(harness: &Harness<'_>) -> Vec<String> {
    let texts = super::drawing::painted_texts(harness);
    texts.into_iter().map(|text| text.text).collect()
}

/// The steps' list items, in reading order, with their places.
fn step_items(harness: &Harness<'_>) -> Vec<(String, egui::Rect)> {
    harness
        .query_all_by_role(Role::ListItem)
        .map(|item| {
            (
                egui_kittest::kittest::NodeT::accesskit_node(&item)
                    .label()
                    .unwrap_or_default(),
                item.rect(),
            )
        })
        .collect()
}

// RC-STEPS-1.1: steps are a named list of items in order, side by side or stacked; compact steps
// show only the current step's label.
#[test]
fn steps_lay_out_in_order() {
    let harness = steps(|steps| steps.current("prepare").name("Import"));
    harness.get_by_role_and_label(Role::List, "Import");
    let across = step_items(&harness);
    assert_eq!(across.len(), 4);
    assert!(
        across
            .windows(2)
            .all(|pair| pair[1].1.left() > pair[0].1.left()),
        "{across:?}"
    );
    let down = step_items(&steps(|steps| steps.current("prepare").vertical(true)));
    assert!(
        down.windows(2)
            .all(|pair| pair[1].1.top() >= pair[0].1.bottom() - 0.5),
        "{down:?}"
    );
    let words = words(&steps(|steps| steps.current("prepare").compact(true)));
    assert!(words.iter().any(|word| word == "Prepare"), "{words:?}");
    assert!(
        !words
            .iter()
            .any(|word| word == "Upload" || word == "Import"),
        "{words:?}"
    );
}

// RC-STEPS-1.4: the current step is the current step to assistive technology, and only it.
#[test]
fn the_current_step_is_marked() {
    let harness = steps(|steps| steps.current("review"));
    let current: Vec<String> = harness
        .query_all_by_role(Role::ListItem)
        .filter(|item| {
            egui_kittest::kittest::NodeT::accesskit_node(item)
                .data()
                .aria_current()
                == Some(egui::accesskit::AriaCurrent::Step)
        })
        .map(|item| {
            egui_kittest::kittest::NodeT::accesskit_node(&item)
                .label()
                .unwrap_or_default()
        })
        .collect();
    assert_eq!(current.len(), 1, "{current:?}");
    assert!(
        current.iter().all(|name| name.starts_with("Review")),
        "{current:?}"
    );
}

/// What the frame painted: filled rectangles, circles and text with their colors.
#[derive(Debug, Default)]
struct Drawn {
    fills: Vec<(egui::Rect, egui::Color32, egui::CornerRadius)>,
    strokes: Vec<(egui::Rect, egui::Color32)>,
    circles: Vec<(egui::Pos2, f32, egui::Color32)>,
    text: Vec<(String, egui::Color32)>,
}

fn drawn(harness: &Harness<'_>) -> Drawn {
    let mut found = Drawn::default();
    let page = harness.ctx.global_style().visuals.panel_fill;
    for clipped in &harness.output().shapes {
        if let egui::Shape::Rect(rect) = &clipped.shape {
            // The avatar's own fills, not the page behind it.
            if rect.fill != egui::Color32::TRANSPARENT && rect.fill != page {
                found.fills.push((rect.rect, rect.fill, rect.corner_radius));
            }
            if rect.stroke.width > 0.0 {
                found.strokes.push((rect.rect, rect.stroke.color));
            }
        }
        if let egui::Shape::Circle(circle) = &clipped.shape {
            found
                .circles
                .push((circle.center, circle.radius, circle.fill));
        }
        if let egui::Shape::Text(text) = &clipped.shape {
            found
                .text
                .push((text.galley.text().to_owned(), text.fallback_color));
        }
    }
    found
}

// RC-AVATAR-2.1: avatars are 20, 24, 32 and 40 px.
#[test]
fn avatar_sizes() {
    let mut harness = Harness::new_ui(|ui| {
        for size in [Size::Xs, Size::Sm, Size::Md, Size::Lg] {
            ui.add(Avatar::new(format!("{size:?} Person")).size(size));
        }
    });
    harness.run();
    let side = |label: &str| harness.rect_of(Role::Image, label).width();
    for (label, width) in [
        ("Xs Person", 20.0),
        ("Sm Person", 24.0),
        ("Md Person", 32.0),
        ("Lg Person", 40.0),
    ] {
        assert!((side(label) - width).abs() < f32::EPSILON, "{label}");
    }
}

// RC-AVATAR-1.1, 2.2: a filled avatar draws on-color initials over its slot color; an outlined
// one rings it and draws the initials in the text color; a group draws no initials.
#[test]
fn avatar_variants_and_group() {
    let mut harness = Harness::new_ui(|ui| {
        ui.add(Avatar::new("Ada Lovelace"));
    });
    harness.run();
    let theme = rusty_components::Theme::of_ctx(&harness.ctx);
    let filled = drawn(&harness);
    assert_eq!(filled.text, [("AL".to_owned(), theme.on_fill())]);
    assert_eq!(filled.fills.len(), 1, "{:?}", filled.fills);
    let mut harness = Harness::new_ui(|ui| {
        ui.add(Avatar::new("Ada Lovelace").variant(AvatarVariant::Outlined));
    });
    harness.run();
    let outlined = drawn(&harness);
    assert_eq!(outlined.text, [("AL".to_owned(), theme.text())]);
    assert_eq!(outlined.strokes.len(), 1);
    assert_eq!(outlined.fills.len(), 0);
    let mut harness = Harness::new_ui(|ui| {
        ui.add(Avatar::new("Team").initials("TM").kind(AvatarKind::Group));
    });
    harness.run();
    assert_eq!(drawn(&harness).text, Vec::<(String, egui::Color32)>::new());
}

// RC-AVATAR-2.3: circles, rounded and square corners.
#[test]
fn avatar_shapes() {
    let corner = |shape: AvatarShape| {
        let mut harness = Harness::new_ui(move |ui| {
            ui.add(Avatar::new("Ada Lovelace").shape(shape));
        });
        harness.run();
        drawn(&harness)
            .fills
            .first()
            .map_or(255, |(_, _, corner)| corner.nw)
    };
    assert_eq!(corner(AvatarShape::Circle), 16);
    assert_eq!(corner(AvatarShape::Rounded), 8);
    assert_eq!(corner(AvatarShape::Square), 0);
}

// RC-AVATAR-11.1: a status dot sits on the bottom end corner in its tone.
#[test]
fn avatar_status_dots() {
    let mut harness = Harness::new_ui(|ui| {
        ui.add(Avatar::new("Ada Lovelace").status(PresenceStatus::Busy));
    });
    harness.run();
    let theme = rusty_components::Theme::of_ctx(&harness.ctx);
    let avatar = harness.rect_of(Role::Image, "Ada Lovelace, Busy");
    let dots = drawn(&harness).circles;
    assert!(
        dots.iter()
            .any(|(center, _, fill)| *fill == theme.tokens.danger.color()
                && center.x > avatar.center().x
                && center.y > avatar.center().y),
        "{dots:?} {avatar:?}"
    );
}

// RC-AVATAR-GROUP-1.1: grouped avatars overlap by 10 px at Md; a strip spaces them 4 px apart.
#[test]
fn avatar_groups_overlap_or_space() {
    let lefts = |strip: bool| {
        let mut harness = Harness::new_ui(move |ui| {
            ui.add(
                AvatarGroup::new(["Ada Lovelace", "Grace Hopper"].map(Avatar::new)).strip(strip),
            );
        });
        harness.run();
        let rect = |label: &str| harness.rect_of(Role::Image, label);
        rect("Grace Hopper").left() - rect("Ada Lovelace").right()
    };
    assert!((lefts(false) + 10.0).abs() < 0.5, "{}", lefts(false));
    assert!((lefts(true) - 4.0).abs() < 0.5, "{}", lefts(true));
}

// RC-USER-IDENTITY-1.1: the name stands 8 px after a decorative avatar, the description under it.
#[test]
fn user_identity_lays_out_name_and_description() {
    let mut harness = Harness::new_ui(|ui| {
        ui.add(UserIdentity::new(Avatar::new("Ada Lovelace")).description("Analyst"));
    });
    harness.run();
    assert!(
        harness.query_by_role(Role::Image).is_none(),
        "the avatar is decorative"
    );
    let name = harness.rect_of_label("Ada Lovelace");
    let description = harness.rect_of_label("Analyst");
    assert!((name.left() - 8.0 - 32.0 - 8.0).abs() < 1.0, "{name:?}");
    assert!(description.top() >= name.bottom() - 0.5);
}

/// The circles the last frame painted: centre, radius, fill and stroke.
fn painted_circles(shapes: &[egui::epaint::ClippedShape]) -> Vec<egui::epaint::CircleShape> {
    circles(shapes).copied().collect()
}

/// The horizontal lines the last frame painted, by their left end.
fn painted_hlines(shapes: &[egui::epaint::ClippedShape]) -> Vec<([egui::Pos2; 2], egui::Stroke)> {
    let mut lines: Vec<_> = segments(shapes)
        .filter(|(points, _)| {
            (points[0].y - points[1].y).abs() < 0.01 && (points[0].x - points[1].x).abs() > 20.0
        })
        .map(|(points, stroke)| (*points, *stroke))
        .collect();
    lines.sort_by(|a, b| a.0[0].x.total_cmp(&b.0[0].x));
    lines
}

// RC-STEPS-1.3: markers are 20 px: a check on the accent for complete, the number ringed in the
// accent for current, a ringed number for upcoming, a danger ring and glyph for errors, a dashed
// ring for skipped; connectors after complete steps take the accent.
#[test]
fn step_markers_draw_each_status() {
    let mut harness = window(egui::vec2(1016.0, 200.0), |ui| {
        let _shown = Steps::new([
            Step::new("a", "Upload").status(StepStatus::Complete),
            Step::new("b", "Prepare"),
            Step::new("c", "Review"),
            Step::new("d", "Import").status(StepStatus::Error),
            Step::new("e", "Notify").status(StepStatus::Skipped),
        ])
        .current("b")
        .name("Import steps")
        .show(ui);
    });
    harness.run();
    let theme = rusty_theme::Theme::of_ctx(&harness.ctx);
    let danger = theme.tokens.danger.color();
    let shapes = harness.output().shapes.clone();
    let circles = painted_circles(&shapes);
    let rings: Vec<_> = circles
        .iter()
        .filter(|circle| circle.stroke.width > 0.0)
        .map(|circle| {
            (
                circle.center.x.round() as i32,
                (circle.radius + circle.stroke.width) * 2.0,
                circle.stroke,
            )
        })
        .collect();
    let left = rings.first().map_or(0, |ring| ring.0) - 100;
    // Each ring's outer edge is 20 px across, whatever its width: egui strokes a circle outside the
    // radius it is given. The skipped step has no solid ring.
    assert_eq!(
        rings,
        [
            (left + 100, 20.0, egui::Stroke::new(1.0, theme.accent())),
            (left + 300, 20.0, egui::Stroke::new(2.0, theme.accent_ink())),
            (
                left + 500,
                20.0,
                egui::Stroke::new(1.0, theme.border_strong())
            ),
            (left + 700, 20.0, egui::Stroke::new(1.0, danger)),
        ]
    );
    let accent_fill: Vec<_> = circles
        .iter()
        .filter(|circle| circle.fill == theme.accent())
        .map(|circle| (circle.center.x.round() as i32, circle.radius.round() as i32))
        .collect();
    assert_eq!(
        accent_fill,
        [(left + 100, 10)],
        "only the complete marker is filled"
    );
    let glyphs: Vec<_> = shapes
        .iter()
        .filter(|clipped| !matches!(&clipped.shape, egui::Shape::Circle(circle) if circle.radius >= 9.0))
        .cloned()
        .collect();
    assert_draws_glyph(
        &outline(&glyphs, theme.on_fill()),
        Glyph::Check,
        14.0,
        theme.on_fill(),
        "the complete marker",
    );
    assert_draws_glyph(
        &outline(&glyphs, danger),
        Glyph::ExclamationCircle,
        14.0,
        danger,
        "the error marker",
    );
    let current = painted_text(&harness, "2");
    assert_eq!(current.color, theme.accent_ink(), "the current number");
    assert!((current.rect.center().x - (left + 300) as f32).abs() < 1.0);
    let upcoming = painted_text(&harness, "3");
    assert_eq!(upcoming.color, theme.muted(), "the upcoming number");
    // The skipped marker: a dashed ring of short strokes around its centre.
    let middle = egui::pos2((left + 900) as f32, rings_y(&circles));
    let dashes: Vec<_> = crate::widgets::lines_in(&harness, theme.border_strong())
        .into_iter()
        .filter(|dash| {
            dash.iter()
                .all(|at| (at.distance(middle) - 9.5).abs() < 1.0)
        })
        .collect();
    // 3 px on 3 px round a ring 19 px across.
    assert_eq!(dashes.len(), 10, "the skipped ring is dashed: {dashes:?}");
    let connectors: Vec<_> = painted_hlines(&shapes)
        .into_iter()
        .map(|(_, stroke)| stroke)
        .collect();
    assert_eq!(
        connectors,
        [
            egui::Stroke::new(1.0, theme.accent()),
            egui::Stroke::new(1.0, theme.border_strong()),
            egui::Stroke::new(1.0, theme.border_strong()),
            egui::Stroke::new(1.0, theme.border_strong()),
        ]
    );
}

/// The height of the markers' centres.
fn rings_y(circles: &[egui::epaint::CircleShape]) -> f32 {
    circles.first().map_or(0.0, |circle| circle.center.y)
}

/// The tops and lefts of the values `texts` in a description list `width` wide.
fn description_places(width: f32, rows: Vec<DescriptionRow>, texts: &[&str]) -> Vec<(i32, i32)> {
    let harness = window(egui::vec2(width, 400.0), move |ui| {
        ui.add(DescriptionList::new(rows.clone()).columns(4));
    });
    texts
        .iter()
        .map(|text| {
            let rect = assert_painted(&harness, text);
            (rect.min.y.round() as i32, rect.min.x.round() as i32)
        })
        .collect()
}

// RC-DESCRIPTION-LIST-1.3: `columns` 1 to 4 split the rows; below 704 px one column. `RowSpan`
// lets a row take several columns or the full width.
#[test]
fn description_columns_split_rows_and_spans_take_room() {
    let rows = || {
        vec![
            DescriptionRow::new("One", "v1"),
            DescriptionRow::new("Two", "v2"),
            DescriptionRow::new("Three", "v3"),
            DescriptionRow::new("Four", "v4"),
            DescriptionRow::new("Five", "v5"),
        ]
    };
    let values = ["v1", "v2", "v3", "v4", "v5"];
    let wide = description_places(1000.0, rows(), &values);
    let tops: Vec<i32> = wide.iter().map(|place| place.0).collect();
    assert!(
        tops[..4].iter().all(|top| *top == tops[0]),
        "four on one line: {tops:?}"
    );
    assert!(tops[4] > tops[0], "the fifth wraps: {tops:?}");
    assert!(
        wide.windows(2).take(3).all(|pair| pair[1].1 > pair[0].1),
        "{wide:?}"
    );
    assert_eq!(wide[4].1, wide[0].1, "the fifth starts the next line");
    let narrow = description_places(700.0, rows(), &values);
    assert!(
        narrow.windows(2).all(|pair| pair[1].0 > pair[0].0),
        "below 704 px each row has its own line: {narrow:?}"
    );
    assert!(
        narrow.iter().all(|place| place.1 == narrow[0].1),
        "{narrow:?}"
    );
    // The width at which the columns start, whatever margin the page has around the list.
    let margin = 1000.0 - list_width(1000.0);
    let lines = |width: f32| {
        let places = description_places(width + margin, rows(), &values);
        places.iter().filter(|place| place.0 == places[0].0).count()
    };
    assert_eq!((lines(703.0), lines(704.0)), (1, 4));
    let spans = description_places(
        1000.0,
        vec![
            DescriptionRow::new("One", "v1"),
            DescriptionRow::new("Two", "v2").span(RowSpan::Columns(2)),
            DescriptionRow::new("Three", "v3"),
            DescriptionRow::new("Four", "v4").span(RowSpan::Full),
            DescriptionRow::new("Five", "v5"),
        ],
        &values,
    );
    assert_eq!(spans[1].0, spans[0].0, "two columns fit beside the first");
    assert_eq!(spans[2].0, spans[0].0, "and the third column after them");
    assert!(spans[3].0 > spans[0].0, "a full row starts its own line");
    assert!(spans[4].0 > spans[3].0, "and keeps it to itself");
    assert_eq!(spans[3].1, spans[0].1);
    assert_eq!(spans[4].1, spans[0].1);
}

// RC-DESCRIPTION-LIST-1.4: a truncated value is cut to the row and shown whole in a tooltip; one
// that fits shows none.
#[test]
fn a_truncated_value_shows_whole_in_a_tooltip() {
    const ADDRESS: &str = "Flat 4, 221 Long Meadow Road, Riverside Business Park, Northfield";
    let mut harness = window(egui::vec2(320.0, 200.0), |ui| {
        ui.add(DescriptionList::new([
            DescriptionRow::new("Address", ADDRESS).truncate(true),
            DescriptionRow::new("City", "Northfield").truncate(true),
        ]));
    });
    harness.run();
    let name = format!("Address {ADDRESS}");
    let row = harness.get_by_role_and_label(Role::ListItem, &name);
    assert!(row.rect().height() < 24.0, "the value stays on one line");
    row.hover();
    harness.run_steps(8);
    harness.get_by_label(ADDRESS);
    let city = harness.get_by_role_and_label(Role::ListItem, "City Northfield");
    city.hover();
    harness.run_steps(8);
    assert!(
        harness.query_by_label(ADDRESS).is_none(),
        "a value that fits shows no tooltip"
    );
    assert!(
        harness.query_by_label("Northfield").is_none(),
        "a value that fits shows no tooltip"
    );
}

// RC-RELATIVE-TIME-1.4, RC-RELATIVE-TIME-3.1, RC-RELATIVE-TIME-3.3: the words are read, and an
// unreadable value shows its placeholder; words with an exact date in their tooltip show it by a
// dotted line, and the keyboard reaches the tooltip; words without one are plain text and no tab
// stop.
#[test]
fn relative_time_shows_that_it_tells_more() {
    let mut harness = Harness::new_ui(|ui| {
        ui.add_space(60.0);
        ui.add(RelativeTime::new("2026-12-14T11:55:00Z", NOON));
        ui.add(RelativeTime::new("2026-10-02", NOON));
        ui.add(RelativeTime::new("", NOON).placeholder("Never"));
    });
    harness.run();
    let muted = rusty_components::Theme::of_ctx(&harness.ctx).muted();
    let dots = |under: &str| {
        let words = harness.rect_of_label(under);
        let shapes = harness.output().shapes.iter();
        shapes
            .filter(|clipped| {
                let at = clipped.shape.visual_bounding_rect();
                matches!(&clipped.shape, egui::Shape::LineSegment { stroke, .. } if stroke.color == muted)
                    && words.expand(1.0).contains_rect(at)
            })
            .count()
    };
    assert!(dots("5 minutes ago") > 10, "{}", dots("5 minutes ago"));
    assert_eq!(dots("Oct 2, 2026"), 0);
    assert_eq!(dots("Never"), 0);
    assert_eq!(painted_text(&harness, "Never").color, muted);
    harness.press(egui::Key::Tab).run();
    assert!(harness.has_focus(Role::Label, "5 minutes ago"));
    harness.run_steps(6);
    assert!(harness.shows_label("Dec 14, 2026, 11:55 AM"));
    harness.press(egui::Key::Tab).run();
    assert!(
        harness.has_focus(Role::Label, "5 minutes ago"),
        "the only tab stop, Tab comes round to it"
    );
}

// RC-DESCRIPTION-LIST-1.2: two lists in one place keep a row of the same label each.
#[test]
fn two_description_lists_keep_their_rows() {
    let mut harness = Harness::new_ui(|ui| {
        for owner in ["Ada", "Grace"] {
            ui.add(DescriptionList::new([DescriptionRow::new("Owner", owner)]));
        }
    });
    harness.run();
    for row in ["Owner Ada", "Owner Grace"] {
        harness.get_by_role_and_label(Role::ListItem, row);
    }
}

/// How far below the middle of the texts `first` to `last` the picture showing `initials` stands.
fn picture_offset(harness: &Harness<'_>, initials: &str, first: &str, last: &str) -> f32 {
    let painted = |text| crate::drawing::assert_painted(harness, text);
    let texts = painted(first).union(painted(last));
    painted(initials).center().y - texts.center().y
}

// RC-USER-IDENTITY-1.1, RC-COMMENT-THREAD-1.1: the avatar stands at the middle of the text
// beside it, one line or two, taller or shorter than the avatar.
#[test]
fn an_avatar_stands_at_the_middle_of_its_text() {
    for size in [Size::Xs, Size::Sm, Size::Md, Size::Lg] {
        for described in [false, true] {
            let mut harness = Harness::new_ui(move |ui| {
                let mut identity = UserIdentity::new(Avatar::new("Ada Lovelace")).size(size);
                if described {
                    identity = identity.description("Analyst");
                }
                ui.add(identity);
            });
            harness.run();
            let last = if described { "Analyst" } else { "Ada Lovelace" };
            let offset = picture_offset(&harness, "AL", "Ada Lovelace", last);
            assert!(offset.abs() < 1.6, "{size:?} {described}: {offset}");
        }
    }
}

// RC-DESCRIPTION-LIST-1.4: the lines of a truncated value read as one, joined by spaces, and the
// tooltip shows the value whole.
#[test]
fn a_truncated_value_joins_its_lines() {
    const ADDRESS: &str = "Flat 4\n221 Long Meadow Road\nNorthfield, a long way out";
    let mut harness = window(egui::vec2(320.0, 200.0), |ui| {
        ui.add(DescriptionList::new([DescriptionRow::new(
            "Address", ADDRESS,
        )
        .truncate(true)]));
    });
    harness.run();
    let painted = painted_text(&harness, &ADDRESS.replace('\n', " "));
    assert!(painted.shown.ends_with('…'), "{}", painted.shown);
    assert!(!painted.shown.contains('\n'));
    let name = format!("Address {ADDRESS}");
    let row = harness.get_by_role_and_label(Role::ListItem, &name);
    assert!(row.rect().height() < 24.0, "the value stays on one line");
    row.hover();
    harness.run_steps(8);
    harness.get_by_label(ADDRESS);
}

// RC-DESCRIPTION-LIST-1.2, RC-DESCRIPTION-LIST-1.4: two rows with one label are two items, each with its own tooltip.
#[test]
fn rows_with_one_label_stay_apart() {
    const FIRST: &str = "Flat 4, 221 Long Meadow Road, Riverside Business Park";
    const SECOND: &str = "Unit 9, 14 Short Orchard Lane, Hillside Industrial Estate";
    let mut harness = window(egui::vec2(320.0, 400.0), |ui| {
        ui.add(DescriptionList::new([FIRST, SECOND].map(|address| {
            DescriptionRow::new("Address", address).truncate(true)
        })));
    });
    harness.run();
    for (value, other) in [(FIRST, SECOND), (SECOND, FIRST)] {
        harness
            .get_by_role_and_label(Role::ListItem, &format!("Address {value}"))
            .hover();
        harness.run_steps(8);
        assert!(harness.shows_label(value), "{value}");
        assert!(!harness.shows_label(other), "{other}");
    }
}

// RC-AVATAR-11.1: active is a success dot, away a warning one, busy a danger one, idle a hollow one
// ringed in the muted color.
#[test]
fn each_status_draws_its_own_dot() {
    let theme = |harness: &Harness<'_>| rusty_components::Theme::of_ctx(&harness.ctx);
    for status in PresenceStatus::ALL {
        let mut harness = Harness::new_ui(move |ui| {
            ui.add(Avatar::new("Ada Lovelace").status(status));
        });
        harness.run();
        let theme = theme(&harness);
        let expected = match status {
            PresenceStatus::Active => (theme.canvas(), theme.tokens.success.color()),
            PresenceStatus::Away => (theme.canvas(), theme.tokens.warning_fill.color()),
            PresenceStatus::Busy => (theme.canvas(), theme.tokens.danger.color()),
            PresenceStatus::Idle => (theme.muted(), theme.canvas()),
        };
        let circles = drawn(&harness).circles;
        let [.., (_, _, ring), (_, _, fill)] = circles[..] else {
            panic!("{status:?}: a ring and a dot, {circles:?}");
        };
        assert_eq!((ring, fill), expected, "{status:?}");
    }
}

// RC-AVATAR-2.1: the initials grow with the avatar.
#[test]
fn initials_grow_with_the_avatar() {
    for size in [Size::Xs, Size::Sm, Size::Md, Size::Lg] {
        let mut harness = Harness::new_ui(move |ui| {
            ui.add(Avatar::new("Ada Lovelace").size(size));
        });
        harness.run();
        let tokens = rusty_components::Theme::of_ctx(&harness.ctx).tokens;
        let expected = match size {
            Size::Xs | Size::Sm => tokens.font_size_2xs,
            Size::Md => tokens.font_size_md,
            Size::Lg => tokens.font_size_lg,
        };
        let drawn = painted_text(&harness, "AL").format.font_id.size;
        assert!((drawn - expected).abs() < 0.01, "{size:?}: {drawn}");
    }
}

// RC-AVATAR-GROUP-1.1: grouped avatars overlap by 6, 6, 10 and 12 px by size, each with a 2 px ring
// in the canvas color around it.
#[test]
fn grouped_avatars_overlap_by_their_size() {
    for (size, overlap) in [
        (Size::Xs, 6.0),
        (Size::Sm, 6.0),
        (Size::Md, 10.0),
        (Size::Lg, 12.0),
    ] {
        let mut harness = Harness::new_ui(move |ui| {
            ui.add(AvatarGroup::new(["Ada Lovelace", "Grace Hopper"].map(Avatar::new)).size(size));
        });
        harness.run();
        let ada = harness.rect_of(Role::Image, "Ada Lovelace");
        let grace = harness.rect_of(Role::Image, "Grace Hopper");
        let apart = grace.left() - ada.right();
        assert!((apart + overlap).abs() < 0.5, "{size:?}: {apart}");
        let canvas = rusty_components::Theme::of_ctx(&harness.ctx).canvas();
        let rings = super::drawing::fills_in(&harness, canvas);
        for avatar in [ada, grace] {
            assert!(rings.contains(&avatar.expand(2.0)), "{avatar:?} {rings:?}");
        }
    }
}

// RC-STEPS-1.1: compact steps say "Completed" once all are done, side by side; stacked they show
// the current step's text beside its marker.
#[test]
fn compact_steps_say_where_they_are() {
    let done = words(&steps(|steps| steps.compact(true).complete(true)));
    assert!(done.contains(&"Completed".to_owned()), "{done:?}");
    let down = words(&steps(|steps| {
        steps.compact(true).current("prepare").vertical(true)
    }));
    for text in ["Prepare", "Match the columns"] {
        assert!(down.contains(&text.to_owned()), "{down:?}");
    }
    assert!(!down.contains(&"Review".to_owned()), "{down:?}");
}

/// The width a widget has on a page `page` wide.
fn list_width(page: f32) -> f32 {
    let mut harness = window_of(egui::vec2(page, 400.0), 0.0, |ui, width: &mut f32| {
        *width = ui.available_width();
    });
    harness.run();
    *harness.state()
}

// RC-DESCRIPTION-LIST-1.6: the reader drags over a value and copies it.
#[test]
fn a_value_of_a_selectable_list_can_be_copied() {
    let copied = |selectable: bool| {
        let mut harness = window(egui::vec2(320.0, 200.0), move |ui| {
            ui.add(
                DescriptionList::new([DescriptionRow::new("City", "Northfield")])
                    .quiet(true)
                    .selectable(selectable),
            );
        });
        harness.run();
        let row = harness.get_by_role_and_label(Role::ListItem, "City Northfield");
        let y = row.rect().top() + 8.0;
        let (from, to) = (
            egui::pos2(row.rect().left(), y),
            egui::pos2(row.rect().right(), y),
        );
        harness.drag_at(from);
        harness.run();
        harness.hover_at(to);
        harness.run();
        harness.event(egui::Event::Copy);
        harness.step();
        harness
            .output()
            .platform_output
            .commands
            .iter()
            .any(|command| matches!(command, egui::OutputCommand::CopyText(text) if text == "Northfield"))
    };
    assert!(copied(true));
    assert!(!copied(false));
}

// RC-DESCRIPTION-LIST-1.5: the labels of a quiet list step back behind its values.
#[test]
fn the_labels_of_a_quiet_list_are_fainter_than_its_values() {
    for quiet in [false, true] {
        let mut harness = window(egui::vec2(320.0, 200.0), move |ui| {
            ui.add(DescriptionList::new([DescriptionRow::new("City", "Northfield")]).quiet(quiet));
        });
        harness.run();
        let label = painted_text(&harness, "City").color;
        let value = painted_text(&harness, "Northfield").color;
        assert_eq!(label != value, quiet, "{label:?} {value:?}");
    }
}

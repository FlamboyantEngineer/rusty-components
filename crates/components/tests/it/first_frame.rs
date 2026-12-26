//! What appears stands in its place from the first frame shown (specs/LAYOUT.md).

use egui::{Rect, Ui, vec2};
use egui_kittest::{Harness, kittest::NodeT as _, kittest::Queryable as _};
use rusty_components::{
    Banner, Button, Dialog, FeedbackAction, List, ListRow, SectionHeader, Wizard, WizardStep,
};

use super::right_to_left::{Show, widgets};

/// Every named part and text of the last frame and where it stands.
fn places<S>(harness: &Harness<'_, S>) -> Vec<(String, Rect)> {
    harness
        .query_all_by(|node| {
            (node.label().is_some() || node.value().is_some()) && node.raw_bounds().is_some()
        })
        .map(|node| {
            let named = node.accesskit_node();
            let label = named.label().or_else(|| named.value()).unwrap_or_default();
            (format!("{:?} {label}", named.role()), node.rect())
        })
        .collect()
}

/// Takes from egui what the widgets of `harness` measured, so that they appear anew; says which
/// parts the first frame after shows elsewhere than the frames that follow do.
fn jumps<S>(name: &str, harness: &mut Harness<'_, S>) -> Vec<String> {
    harness.run_steps(6);
    harness.ctx.data_mut(egui::util::IdTypeMap::clear);
    jumps_from_here(name, harness)
}

/// Which parts the next frame shows elsewhere than the frames that follow do.
fn jumps_from_here<S>(name: &str, harness: &mut Harness<'_, S>) -> Vec<String> {
    harness.step();
    let first = places(harness);
    assert!(!first.is_empty(), "{name} shows nothing");
    let mut jumps = Vec::new();
    for frame in 2..6 {
        harness.step();
        let now = places(harness);
        if first.len() != now.len() {
            jumps.push(format!("{name}: other parts in frame {frame}"));
        }
        for ((label, was), (other, is)) in first.iter().zip(&now) {
            let moved = (was.min - is.min).abs().max((was.max - is.max).abs());
            if label != other || moved.max_elem() >= 1.0 {
                jumps.push(format!(
                    "{name}: {label} {was:?}, frame {frame}: {other} {is:?}"
                ));
            }
        }
    }
    jumps
}

#[track_caller]
pub(super) fn assert_stands_from_its_first_frame<S>(name: &str, harness: &mut Harness<'_, S>) {
    let jumps = jumps(name, harness);
    assert!(jumps.is_empty(), "{jumps:#?}");
}

/// [`assert_stands_from_its_first_frame`] of what appears in the next frame.
#[cfg(feature = "canvas")]
#[track_caller]
pub(super) fn assert_stands_from_here<S>(name: &str, harness: &mut Harness<'_, S>) {
    let jumps = jumps_from_here(name, harness);
    assert!(jumps.is_empty(), "{jumps:#?}");
}

fn page(show: Show) -> Harness<'static> {
    Harness::builder()
        .with_size(vec2(1000.0, 700.0))
        .build_ui(show)
}

// RC-LAYOUT-4.1
#[test]
fn a_widget_stands_in_its_place_from_the_first_frame() {
    let more: [(&str, Show); 5] = [
        ("Banner with a dismiss button", |ui: &mut Ui| {
            Banner::new("banner")
                .title("Saved")
                .action(FeedbackAction::new("undo", "Undo"))
                .dismiss_label("Dismiss")
                .show(ui);
        }),
        ("ListRow with a button", |ui| {
            List::new("list").show(ui, |list| {
                list.row_with(ListRow::new("a", "One"), |ui| {
                    ui.add(Button::new("Open"));
                });
            });
        }),
        ("SectionHeader with two buttons", |ui| {
            SectionHeader::new("Files").show(ui, |ui| {
                ui.add(Button::new("Add"));
                ui.add(Button::new("Remove"));
            });
        }),
        ("Wizard with a body", |ui| {
            let steps = [WizardStep::new("a", "First"), WizardStep::new("b", "Next")];
            Wizard::new("steps", &steps).show(ui, |ui, _| ui.label("Body"));
        }),
        ("Dialog", |ui| {
            Dialog::new("dialog")
                .title("Record")
                .show(ui.ctx(), &mut true, |ui, _| ui.label("Body"));
        }),
    ];
    let jumps: Vec<String> = widgets()
        .into_iter()
        .chain(more)
        .flat_map(|(name, show)| jumps(name, &mut page(show)))
        .collect();
    assert!(jumps.is_empty(), "{jumps:#?}");
}

/// Asserts that every one of `shown` stands from its first frame, and names those that do not.
#[track_caller]
fn assert_all_stand(shown: impl IntoIterator<Item = (&'static str, Show)>) {
    let jumps: Vec<String> = shown
        .into_iter()
        .flat_map(|(name, show)| jumps(name, &mut page(show)))
        .collect();
    assert!(jumps.is_empty(), "{jumps:#?}");
}

// RC-LAYOUT-4.1: a card with steps, a dialog's footer and a vertical wizard's steps are measured
// before the first frame shows, too.
#[test]
fn a_card_a_footer_and_a_wizard_are_measured_before_they_show() {
    use rusty_components::{Card, DialogAction, PresentationStep, PresentationSteps};
    let shown: [(&str, Show); 3] = [
        ("Card with steps", |ui| {
            ui.set_max_width(300.0);
            Card::new("adaptive")
                .title("Orchard row")
                .description("Twelve trees")
                .presentation_steps(PresentationSteps {
                    compact: Some(PresentationStep::width(360.0)),
                    minimal: None,
                })
                .show(ui, |ui| ui.label("Body"));
        }),
        ("Dialog with a tall body and a footer", |ui| {
            Dialog::new("footer")
                .title("Record")
                .footer_content(|ui| {
                    ui.label("3 files");
                })
                .cancel_action(Some(DialogAction::new("Not now")))
                .primary_action(DialogAction::new("Send all of them"))
                .show(ui.ctx(), &mut true, |ui, _| {
                    ui.allocate_space(vec2(100.0, 2000.0));
                });
        }),
        ("Wizard in a column", |ui| {
            let steps = [
                WizardStep::new("a", "Choose the vegetables of the first bed"),
                WizardStep::new("b", "Next"),
            ];
            Wizard::new("upright", &steps)
                .vertical(true)
                .show(ui, |ui, _| ui.label("Body"));
        }),
    ];
    assert_all_stand(shown);
}

// RC-LAYOUT-4.1: the buttons at the end of a comment and of its thread stand there from the start.
#[test]
#[cfg(feature = "conversation")]
fn comment_buttons_are_measured_before_they_show() {
    use rusty_components::{CommentAuthor, CommentComposer, CommentThread, ThreadComment};
    let shown: [(&str, Show); 2] = [
        ("CommentComposer", |ui| {
            let _ = CommentComposer::new("reply")
                .label("Reply")
                .cancellable(true)
                .width(360.0)
                .show(ui);
        }),
        ("CommentThread", |ui| {
            let comments = [ThreadComment::new("1", CommentAuthor::new("Ben"), "Now?")
                .time("2025-12-15T10:00:00Z")];
            let _ = CommentThread::new("thread", &comments)
                .quote("the second step")
                .resolvable(true)
                .closable(true)
                .now(1_765_800_000.0)
                .width(480.0)
                .show(ui);
        }),
    ];
    assert_all_stand(shown);
}

// RC-LAYOUT-4.1: so does a calendar's choice of view, which nothing else would draw again.
#[test]
#[cfg(feature = "data-views")]
fn a_calendar_toolbar_is_measured_before_it_shows() {
    use rusty_components::{CalendarView, CalendarViewState, Date};
    let shown: [(&str, Show); 1] = [("CalendarView", |ui| {
        if let Some(today) = Date::new(2026, 3, 11) {
            let mut state = CalendarViewState::new(today);
            let _ = CalendarView::new("Team", &[], &mut state)
                .today(today)
                .show(ui);
        }
    })];
    assert_all_stand(shown);
}

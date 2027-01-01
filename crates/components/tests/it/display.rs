//! Behaviour of the display widgets (markers, labels, meta lines, skeletons, bubbles, messages,
//! feedback, sections and expand toggles), driven through their accessibility tree.

use egui::{Role, accesskit::Live};
use egui_kittest::{
    Harness, Node,
    kittest::{NodeT as _, Queryable as _},
};
use rusty_components::{
    Banner, Bubble, Button, CopyButton, EmptyState, EmptyVariant, ExpandToggle, FeedbackAction,
    Glyph, InlineError, Label, LabelStyle, Marker, MarkerVariant, Message, MessageAlign, MetaItem,
    MetaLine, SavePhase, SaveStatus, Section, SectionHeader, Skeleton, SkeletonText, Tone,
    format_meta_line,
};

use super::drawing::{circles_in, rects, texts};
use super::support::{Drive as _, page_of, window, window_of};

fn is_hidden(node: &Node<'_>) -> bool {
    node.accesskit_node().is_hidden()
}

fn is_busy(node: &Node<'_>) -> bool {
    node.accesskit_node().is_busy()
}

fn live(node: &Node<'_>) -> Live {
    node.accesskit_node().live()
}

fn level(node: &Node<'_>) -> Option<usize> {
    // accesskit counts from 0.
    node.accesskit_node().level().map(|level| level + 1)
}

fn expanded(node: &Node<'_>) -> Option<bool> {
    node.accesskit_node().data().is_expanded()
}

#[derive(Default)]
struct Events {
    log: Vec<String>,
}

// RC-MARKER-1.1: a marker reads its text; the separator and border variants span the width.
#[test]
fn marker_reads_its_text_and_spans_the_width() {
    let mut harness = Harness::new_ui(|ui| {
        ui.set_width(400.0);
        ui.add(Marker::new("Today"));
        ui.add(Marker::new("New messages").variant(MarkerVariant::Separator));
    });
    harness.run();
    let plain = harness.get_by_role_and_label(Role::Label, "Today");
    let separator = harness.get_by_role_and_label(Role::Label, "New messages");
    let plain_width = plain.rect().width();
    let separator_width = separator.rect().width();
    assert!(plain_width < 100.0, "a plain marker is as wide as its text");
    assert!(
        separator_width > 390.0,
        "a separator marker spans the width"
    );
}

// RC-LABEL-1.1, RC-LABEL-1.4: a label is named by its text, also when only its glyph shows.
#[test]
fn label_is_named_by_its_text() {
    let mut harness = Harness::new_ui(|ui| {
        ui.add(Label::new("Shared").glyph(rusty_components::Glyph::Users));
        ui.add(
            Label::new("Starred")
                .glyph(rusty_components::Glyph::Star)
                .hide_label(true),
        );
    });
    harness.run();
    harness.get_by_role_and_label(Role::Label, "Shared");
    let hidden = harness.get_by_role_and_label(Role::Label, "Starred");
    assert!(
        hidden.rect().width() <= 17.0,
        "only the 16 px glyph shows when the text is hidden"
    );
}

// RC-LABEL-1.6: a cut label keeps its full text as its name.
#[test]
fn truncated_label_keeps_its_full_text() {
    let text = "A rather long label that cannot fit in the narrow column";
    let mut harness = Harness::new_ui(|ui| {
        ui.set_max_width(120.0);
        ui.add(Label::new(text).truncate(true));
    });
    harness.run();
    let label = harness.get_by_role_and_label(Role::Label, text);
    assert!(
        label.rect().width() <= 120.5,
        "the label is cut to the column"
    );
}

// RC-META-LINE-1.1, RC-META-LINE-1.4: blank entries are skipped and zero is kept.
#[test]
fn meta_line_text_form_skips_blank_entries() {
    assert_eq!(
        format_meta_line(["Ada", "", "  ", "0", "3 min"]),
        "Ada · 0 · 3 min"
    );
    assert_eq!(format_meta_line(Vec::<&str>::new()), "");
}

// RC-META-LINE-1.6: a named meta line is a group of its entries.
#[test]
fn named_meta_line_is_a_group() {
    let mut harness = Harness::new_ui(|ui| {
        ui.add(MetaLine::new(["Ada", "", "2 replies"]).name("Details"));
    });
    harness.run();
    harness.get_by_role_and_label(Role::Group, "Details");
    harness.get_by_role_and_label(Role::Label, "Ada");
    harness.get_by_role_and_label(Role::Label, "2 replies");
    assert_eq!(
        harness.query_all_by_role(Role::Label).count(),
        2,
        "the blank entry draws nothing"
    );
}

// RC-SKELETON-2.1, RC-SKELETON-4.1: loading content is hidden and busy, and shows when loaded.
#[test]
fn skeleton_hides_content_while_loading() {
    let mut harness = page_of(true, |ui, loading: &mut bool| {
        Skeleton::new().loading(*loading).show(ui, |ui| {
            ui.add(Button::new("Open"));
        });
        ui.add(SkeletonText::new(2));
    });
    harness.run_steps(2);
    let hidden = harness
        .query_by_role_and_label(Role::Button, "Open")
        .is_none_or(|button| is_hidden(&button));
    assert!(hidden, "loading content is hidden");
    *harness.state_mut() = false;
    harness.run_steps(2);
    let button = harness.get_by_role_and_label(Role::Button, "Open");
    assert!(!is_hidden(&button), "loaded content shows");
}

// RC-BUBBLE-1.1: an end-aligned bubble sits at the end of the row and fits its content.
#[test]
fn end_bubble_sits_at_the_end() {
    let mut harness = Harness::new_ui(|ui| {
        ui.set_width(500.0);
        Bubble::new().align(MessageAlign::End).show(ui, |ui| {
            ui.label("Hello");
        });
    });
    harness.run();
    let text = harness.get_by_label("Hello");
    assert!(text.rect().max.x > 450.0, "the bubble's text is at the end");
}

// RC-MESSAGE-1.1: a message is an article named by the caller, busy while it streams.
#[test]
fn message_is_a_named_article() {
    let mut harness = Harness::new_ui(|ui| {
        ui.set_width(500.0);
        Message::new("Message from Ada")
            .avatar("AL")
            .header("Ada")
            .streaming(true)
            .show(ui, |ui| {
                Bubble::new().show(ui, |ui| {
                    ui.label("Good morning");
                });
            });
    });
    harness.run();
    let article = harness.get_by_role_and_label(Role::Article, "Message from Ada");
    assert!(is_busy(&article), "a streaming message is busy");
    harness.get_by_label("Good morning");
}

// RC-INLINE-ERROR-1.1, RC-INLINE-ERROR-2.1: a danger message is an assertive alert; a warning a
// polite status.
#[test]
fn inline_error_message_is_the_live_region() {
    let mut harness = Harness::new_ui(|ui| {
        let _ = InlineError::new("Could not save").show(ui);
        let _ = InlineError::new("Name is long")
            .tone(Tone::Warning)
            .show(ui);
    });
    harness.run();
    let alert = harness.get_by_role_and_label(Role::Alert, "Could not save");
    assert_eq!(live(&alert), Live::Assertive);
    let status = harness.get_by_role_and_label(Role::Status, "Name is long");
    assert_eq!(live(&status), Live::Polite);
}

// RC-INLINE-ERROR-1.3, RC-INLINE-ERROR-1.6: Retry and suggested actions report activation.
#[test]
fn inline_error_reports_retry_and_actions() {
    let mut harness = page_of(Events::default(), |ui, events| {
        let response = InlineError::new("Could not load")
            .retry()
            .action(FeedbackAction::new("details", "Show details"))
            .show(ui);
        if response.retry {
            events.log.push("retry".to_owned());
        }
        if let Some(action) = response.action {
            events.log.push(action);
        }
    });
    harness.click(Role::Button, "Retry").run();
    harness.click(Role::Button, "Show details").run();
    assert_eq!(harness.state().log, ["retry", "details"]);
}

// RC-BANNER-2.1, RC-BANNER-1.3: a banner's content is its live region and dismiss reports.
#[test]
fn banner_announces_and_dismisses() {
    let mut harness = page_of(Events::default(), |ui, events| {
        let response = Banner::new("offline")
            .tone(Tone::Danger)
            .title("Offline")
            .description("Changes are kept until you reconnect.")
            .dismissible(true)
            .show(ui);
        if response.dismissed {
            events.log.push("dismissed".to_owned());
        }
    });
    harness.run();
    let alert =
        harness.get_by_role_and_label(Role::Alert, "Offline Changes are kept until you reconnect.");
    assert_eq!(live(&alert), Live::Assertive);
    harness.click(Role::Button, "Dismiss").run();
    assert_eq!(harness.state().log, ["dismissed"]);
}

// RC-SAVE-STATUS-1.1 to 1.3: the label follows the phase; Retry shows only after a failure.
#[test]
fn save_status_words_each_phase() {
    let mut harness = page_of(SavePhase::Saving, |ui, phase: &mut SavePhase| {
        let _ = SaveStatus::new("status", *phase).retry(true).show(ui);
    });
    harness.run();
    harness.get_by_role(Role::Status);
    harness.get_by_label("Saving…");
    assert!(!harness.shows_label("Retry"));
    *harness.state_mut() = SavePhase::Error;
    harness.run();
    harness.get_by_label("Not saved");
    harness.get_by_role_and_label(Role::Button, "Retry");
}

// RC-SAVE-STATUS-1.4: the saved label leaves after `hide_saved_after`.
#[test]
fn saved_label_leaves_on_schedule() {
    let mut harness = Harness::builder().with_step_dt(0.1).build_ui(|ui| {
        let _ = SaveStatus::new("status", SavePhase::Saved)
            .hide_saved_after(1.0)
            .show(ui);
    });
    harness.run_steps(2);
    harness.get_by_label("Saved");
    harness.run_steps(20);
    assert!(!harness.shows_label("Saved"), "the label left");
}

// RC-EMPTY-STATE-1.1, RC-EMPTY-STATE-1.4: the title is a heading one below the section's; a
// loading notice is a polite status.
#[test]
fn empty_state_heading_and_loading_status() {
    let mut harness = Harness::new_ui(|ui| {
        let _ = Section::new("Files").heading_level(2).show(
            ui,
            |_| {},
            |ui| {
                EmptyState::new("No files yet")
                    .description("Upload a file to start.")
                    .show(ui, |_| {});
            },
        );
        EmptyState::new("Loading files")
            .variant(EmptyVariant::Loading)
            .show(ui, |_| {});
    });
    harness.run_steps(3);
    let heading = harness.get_by_role_and_label(Role::Heading, "No files yet");
    assert_eq!(level(&heading), Some(3));
    let status = harness.get_by_role_and_label(Role::Status, "Loading files");
    assert_eq!(live(&status), Live::Polite);
}

// RC-SECTION-HEADER-1.3, RC-SECTION-HEADER-2.1: a section is a region named by its title; headings
// take one level below the enclosing section, 3 outside any.
#[test]
fn sections_nest_heading_levels() {
    let mut harness = Harness::new_ui(|ui| {
        let _ = Section::new("Settings").show(
            ui,
            |_| {},
            |ui| {
                let _ = Section::new("Display").show(
                    ui,
                    |_| {},
                    |ui| {
                        ui.label("Theme");
                    },
                );
            },
        );
        SectionHeader::new("Standalone").show(ui, |_| {});
    });
    harness.run_steps(3);
    harness.get_by_role_and_label(Role::Region, "Settings");
    let outer = harness.get_by_role_and_label(Role::Heading, "Settings");
    let inner = harness.get_by_role_and_label(Role::Heading, "Display");
    let alone = harness.get_by_role_and_label(Role::Heading, "Standalone");
    assert_eq!(level(&outer), Some(3));
    assert_eq!(level(&inner), Some(4));
    assert_eq!(level(&alone), Some(3));
}

// RC-SECTION-HEADER-2.2: a collapsible section's title toggles its content.
#[test]
fn collapsible_section_toggles_its_content() {
    let mut harness = Harness::new_ui(|ui| {
        let _ = Section::new("Advanced")
            .collapsible(true)
            .default_expanded(false)
            .show(
                ui,
                |_| {},
                |ui| {
                    ui.label("Hidden option");
                },
            );
    });
    harness.run_steps(2);
    assert!(!harness.shows_label("Hidden option"));
    let trigger = harness.get_by_role_and_label(Role::Button, "Advanced");
    assert_eq!(expanded(&trigger), Some(false));
    trigger.click();
    harness.run_steps(2);
    harness.get_by_label("Hidden option");
    let trigger = harness.get_by_role_and_label(Role::Button, "Advanced");
    assert_eq!(expanded(&trigger), Some(true));
}

// RC-EXPAND-TOGGLE-1.1, RC-EXPAND-TOGGLE-1.2: the toggle flips its state and is named for the
// next action.
#[test]
fn expand_toggle_flips_and_renames() {
    let mut harness = page_of(false, |ui, expanded: &mut bool| {
        ui.add(ExpandToggle::new(expanded));
    });
    harness.run();
    let toggle = harness.get_by_role_and_label(Role::Button, "Expand");
    assert_eq!(expanded(&toggle), Some(false));
    toggle.click();
    harness.run();
    assert!(*harness.state());
    let toggle = harness.get_by_role_and_label(Role::Button, "Collapse");
    assert_eq!(expanded(&toggle), Some(true));
}

// RC-EXPAND-TOGGLE-1.5: a row that cannot expand keeps an empty box and no button.
#[test]
fn leaf_expand_toggle_draws_no_button() {
    let mut harness = page_of(false, |ui, expanded: &mut bool| {
        ui.add(ExpandToggle::new(expanded).expandable(false));
    });
    harness.run();
    assert_eq!(harness.query_all_by_role(Role::Button).count(), 0);
}

// RC-COPY-BUTTON-1.1: pressing copies the value and reads "Copied".
#[test]
fn copy_button_copies_and_announces() {
    let mut harness = page_of(Events::default(), |ui, events| {
        if CopyButton::new("  token-42 ").show(ui).copied {
            events.log.push("copied".to_owned());
        }
    });
    harness.click(Role::Button, "Copy").run_steps(2);
    assert_eq!(harness.state().log, ["copied"]);
    let status = harness.get_by_role_and_label(Role::Status, "Copied");
    assert_eq!(live(&status), Live::Polite);
}

// RC-COPY-BUTTON-1.5: two copy buttons with the same name keep their own "Copied" state.
#[test]
fn copy_buttons_with_one_name_announce_apart() {
    let mut harness = page_of(Events::default(), |ui, events| {
        for value in ["first value", "second value"] {
            if CopyButton::new(value).show(ui).copied {
                events.log.push(value.to_owned());
            }
        }
    });
    harness
        .query_all_by_role_and_label(Role::Button, "Copy")
        .nth(1)
        .expect("two copy buttons")
        .click();
    harness.run_steps(2);
    assert_eq!(harness.state().log, ["second value"]);
    assert_eq!(
        harness
            .query_all_by_role_and_label(Role::Status, "Copied")
            .count(),
        1
    );
}

// RC-EMPTY-STATE-1.1: the title takes a `line-height: 1.5` line of the body size.
#[test]
fn empty_state_title_takes_a_css_line() {
    let mut harness = page_of(0.0, |ui, line: &mut f32| {
        let theme = rusty_theme::Theme::of(ui);
        *line = theme.line_height(theme.tokens.font_size);
        EmptyState::new("No files yet").show(ui, |_| {});
    });
    harness.run();
    let line = *harness.state();
    let title = harness.rect_of(Role::Heading, "No files yet");
    assert!((title.height() - line).abs() < 0.01, "{title:?} vs {line}");
}

// RC-SAVE-STATUS-1.4, RC-MOTION-1.3: with reduced motion the saved label leaves at once.
#[test]
fn saved_label_leaves_at_once_with_reduced_motion() {
    let mut harness = Harness::builder().with_step_dt(0.1).build_ui(|ui| {
        let _ = SaveStatus::new("status", SavePhase::Saved)
            .hide_saved_after(1.0)
            .show(ui);
    });
    harness
        .ctx
        .all_styles_mut(|style| style.animation_time = 0.0);
    harness.run_steps(4);
    harness.get_by_label("Saved");
    for _ in 0..10 {
        harness.step();
        let delay = harness.output().viewport_output[&egui::ViewportId::ROOT].repaint_delay;
        assert!(delay > std::time::Duration::ZERO, "it fades");
    }
    assert!(!harness.shows_label("Saved"), "the label left");
}

// RC-INLINE-ERROR-1.4, RC-INLINE-ERROR-2.2: a pending message is a polite status whatever its
// tone; a pending action and a disabled one report nothing when pressed.
#[test]
fn a_pending_message_is_polite_and_held_actions_do_nothing() {
    let mut harness = page_of(Events::default(), |ui, events| {
        let pending = InlineError::new("Saving the draft")
            .pending(true)
            .action(FeedbackAction::new("wait", "Waiting").pending(true))
            .show(ui);
        let held = InlineError::new("Could not load")
            .action(FeedbackAction::new("open", "Open").enabled(false))
            .show(ui);
        events
            .log
            .extend(pending.action.into_iter().chain(held.action));
    });
    harness.run();
    let status = harness.get_by_role_and_label(Role::Status, "Saving the draft");
    assert_eq!(live(&status), Live::Polite);
    assert!(!harness.shows(Role::Alert, "Saving the draft"));
    harness.click_label("Waiting").run();
    harness.click_label("Open").run();
    assert!(harness.state().log.is_empty(), "{:?}", harness.state().log);
}

// RC-BANNER-1.1, RC-BANNER-3.1: a banner without a description reads its title alone, and a
// pending one is busy.
#[test]
fn a_banner_reads_what_it_has_and_a_pending_one_is_busy() {
    let harness = Harness::new_ui(|ui| {
        let _ = Banner::new("offline")
            .tone(Tone::Danger)
            .title("Offline")
            .show(ui);
        let _ = Banner::new("sync")
            .title("Syncing")
            .description("Your changes are on their way.")
            .pending(true)
            .show(ui);
    });
    harness.get_by_role_and_label(Role::Alert, "Offline");
    harness.get_by_label("Syncing Your changes are on their way.");
    // The busy mark sits on the banner's frame, around its live region.
    let busy: Vec<_> = harness
        .query_all(egui_kittest::kittest::By::new().predicate(marked_busy))
        .collect();
    assert_eq!(busy.len(), 1);
    assert!(
        busy[0]
            .query_by_label("Syncing Your changes are on their way.")
            .is_some()
    );
}

fn marked_busy(node: &egui_kittest::kittest::AccessKitNode<'_>) -> bool {
    node.is_busy()
}

// RC-EMPTY-STATE-1.2, RC-EMPTY-STATE-1.5: the empty and error notices are plain text, with no
// live region, and take no focus.
#[test]
fn empty_and_error_notices_are_plain_text() {
    let mut harness = Harness::new_ui(|ui| {
        EmptyState::new("No files yet").show(ui, |_| {});
        EmptyState::new("Files could not load")
            .variant(EmptyVariant::Error)
            .show(ui, |_| {});
        let _after = ui.button("After");
    });
    harness.run();
    harness.get_by_label("No files yet");
    harness.get_by_label("Files could not load");
    assert_eq!(harness.query_all_by_role(Role::Status).count(), 0);
    assert_eq!(harness.query_all_by_role(Role::Alert).count(), 0);
    harness.press(egui::Key::Tab).run();
    assert!(
        harness.has_focus(Role::Button, "After"),
        "the first Tab passes the notices"
    );
}

// RC-COPY-BUTTON-1.3, RC-COPY-BUTTON-1.4: `label` names the button, and a disabled one copies
// nothing.
#[test]
fn a_copy_button_takes_its_name_and_can_be_disabled() {
    let mut harness = page_of(Events::default(), |ui, events| {
        if CopyButton::new("token-42")
            .label("Copy the token")
            .show(ui)
            .copied
        {
            events.log.push("token".to_owned());
        }
        if CopyButton::new("link")
            .label("Copy the link")
            .id_salt("link")
            .enabled(false)
            .show(ui)
            .copied
        {
            events.log.push("link".to_owned());
        }
    });
    harness.run();
    let link = harness.get_by_role_and_label(Role::Button, "Copy the link");
    assert!(link.accesskit_node().is_disabled());
    link.click();
    harness.run_steps(2);
    assert_eq!(harness.state().log, Vec::<String>::new());
    harness.click(Role::Button, "Copy the token").run_steps(2);
    assert_eq!(harness.state().log, ["token"]);
}

/// The filled rectangles the frame painted, with their fills.
fn filled_rects<S>(harness: &Harness<'_, S>) -> Vec<(egui::Rect, egui::Color32)> {
    rects(&harness.output().shapes)
        .map(|rect| (rect.rect, rect.fill))
        .collect()
}

// RC-LABEL-1.2: `size` sets the glyph and the gap after it: Sm 12/4, Md 16/8, Lg 20/12.
#[test]
fn label_size_sets_its_glyph_and_gap() {
    let mut harness = page_of(Vec::new(), |ui, widths: &mut Vec<f32>| {
        widths.clear();
        widths.push(ui.add(Label::new("Notes")).rect.width());
        for size in [
            rusty_components::Size::Sm,
            rusty_components::Size::Md,
            rusty_components::Size::Lg,
        ] {
            let label = Label::new("Notes")
                .glyph(rusty_components::Glyph::Check)
                .size(size);
            widths.push(ui.add(label).rect.width());
        }
    });
    harness.run();
    let theme = rusty_components::Theme::of_ctx(&harness.ctx);
    let tokens = theme.tokens;
    let widths = harness.state().clone();
    let text = widths[0];
    let expected = [
        tokens.icon_size_sm + 4.0,
        tokens.icon_size_md + 8.0,
        tokens.icon_size_lg + 12.0,
    ];
    for (got, extra) in widths[1..].iter().zip(expected) {
        assert!((got - text - extra).abs() < 0.01, "{widths:?}");
    }
}

// RC-LABEL-1.3: a truncated label keeps to the width it has and offers its text in a tooltip; a
// growing one takes the row's free width.
#[test]
fn label_truncates_and_grows() {
    let mut harness = page_of(Vec::new(), |ui, widths: &mut Vec<f32>| {
        widths.clear();
        ui.set_width(120.0);
        widths.push(
            ui.add(Label::new("A label far too long for its narrow row").truncate(true))
                .rect
                .width(),
        );
        widths.push(ui.add(Label::new("Short").grow(true)).rect.width());
        widths.push(ui.available_width());
    });
    harness.run();
    let widths = harness.state().clone();
    assert!(widths[0] <= 120.0 + 0.01, "{widths:?}");
    assert!((widths[1] - widths[2]).abs() < 0.01, "{widths:?}");
    harness
        .get_by_label("A label far too long for its narrow row")
        .hover();
    harness.run();
    assert!(
        harness
            .query_all_by_label("A label far too long for its narrow row")
            .count()
            >= 2,
        "the tooltip repeats the text"
    );
}

// RC-SKELETON-1.1, 1.2: a still placeholder fills in the border color and reaches no assistive
// technology; a rectangle spans the width at 48 px, a text line is 0.8 em with 0.35 em above
// and below, a circle 40 px across, and `size` replaces them.
#[test]
fn skeleton_shapes_and_fill() {
    use rusty_components::SkeletonShape;
    let mut harness = page_of(Vec::new(), |ui, rects: &mut Vec<egui::Rect>| {
        rects.clear();
        ui.set_width(300.0);
        for skeleton in [
            Skeleton::new(),
            Skeleton::new().shape(SkeletonShape::Text),
            Skeleton::new().shape(SkeletonShape::Circle),
            Skeleton::new().size(egui::vec2(60.0, 10.0)),
        ] {
            rects.push(ui.add(skeleton.animated(false)).rect);
        }
    });
    harness.run();
    let theme = rusty_components::Theme::of_ctx(&harness.ctx);
    let em = theme.tokens.font_size;
    let rects = harness.state().clone();
    let painted: Vec<(egui::Rect, egui::Color32)> = filled_rects(&harness)
        .into_iter()
        .filter(|(_, fill)| *fill == theme.border())
        .collect();
    assert_eq!(painted.len(), 4, "{painted:?}");
    let sizes: Vec<egui::Vec2> = painted.iter().map(|(rect, _)| rect.size()).collect();
    assert!(
        (sizes[0] - egui::vec2(300.0, 48.0)).length() < 0.01,
        "{sizes:?}"
    );
    assert!(
        (sizes[1] - egui::vec2(300.0, 0.8 * em)).length() < 0.01,
        "{sizes:?}"
    );
    assert!((rects[1].height() - 1.5 * em).abs() < 0.01, "{rects:?}");
    assert!(
        (sizes[2] - egui::vec2(40.0, 40.0)).length() < 0.01,
        "{sizes:?}"
    );
    assert!(
        (sizes[3] - egui::vec2(60.0, 10.0)).length() < 0.01,
        "{sizes:?}"
    );
    assert_eq!(
        harness
            .query_all(egui_kittest::kittest::By::new().predicate(hidden_node))
            .count(),
        4,
        "each placeholder is hidden from assistive technology"
    );
}

fn hidden_node(node: &egui_kittest::kittest::AccessKitNode<'_>) -> bool {
    node.is_hidden()
}

// RC-SKELETON-3.1: skeleton text draws three lines by default, the last 60% wide.
#[test]
fn skeleton_text_lines() {
    let mut harness = Harness::new_ui(|ui| {
        ui.set_width(200.0);
        ui.add(SkeletonText::default().animated(false));
        ui.add(SkeletonText::new(0).animated(false));
    });
    harness.run();
    let theme = rusty_components::Theme::of_ctx(&harness.ctx);
    let widths: Vec<f32> = filled_rects(&harness)
        .iter()
        .filter(|(_, fill)| *fill == theme.border())
        .map(|(rect, _)| rect.width())
        .collect();
    assert_eq!(
        widths,
        [200.0, 200.0, 120.0, 200.0],
        "three lines, then one"
    );
}

// RC-SKELETON-2.2: content shown after loading works and keeps its state.
#[test]
fn skeleton_content_keeps_its_state() {
    let mut harness = page_of(false, |ui, loading: &mut bool| {
        Skeleton::new().loading(*loading).show(ui, |ui| {
            egui::CollapsingHeader::new("More").show(ui, |ui| {
                ui.label("Inside");
            });
        });
    });
    harness.run();
    harness.click_label("More").run();
    harness.get_by_label("Inside");
    *harness.state_mut() = true;
    harness.run();
    *harness.state_mut() = false;
    harness.run();
    harness.get_by_label("Inside");
    harness.click_label("More").run();
    assert!(!harness.shows_label("Inside"), "it still works");
}

// RC-EXPAND-TOGGLE-1.4, 1.8: a disabled toggle takes no press; a pending one refuses presses and
// adds "Loading" to its name.
#[test]
fn expand_toggle_disabled_and_pending() {
    let mut harness = page_of((false, false), |ui, (first, second): &mut (bool, bool)| {
        ui.add(ExpandToggle::new(first).label("Details").enabled(false));
        ui.add(ExpandToggle::new(second).label("History").pending(true));
    });
    harness.run();
    let details = harness.get_by_role_and_label(Role::Button, "Details");
    assert!(details.accesskit_node().is_disabled());
    details.click();
    harness.run();
    harness.click(Role::Button, "History Loading").run();
    assert_eq!(*harness.state(), (false, false));
}

// RC-EXPAND-TOGGLE-1.6: sizes take the control heights.
#[test]
fn expand_toggle_sizes() {
    use rusty_components::Size;
    let mut harness = page_of(Vec::new(), |ui, heights: &mut Vec<f32>| {
        heights.clear();
        for size in [Size::Xs, Size::Sm, Size::Md, Size::Lg] {
            let mut open = false;
            heights.push(
                ui.add(ExpandToggle::new(&mut open).size(size))
                    .rect
                    .height(),
            );
        }
    });
    harness.run();
    let tokens = rusty_components::Theme::of_ctx(&harness.ctx).tokens;
    let expected: Vec<f32> = [Size::Xs, Size::Sm, Size::Md, Size::Lg]
        .into_iter()
        .map(|size| size.control_height(tokens))
        .collect();
    assert_eq!(harness.state(), &expected);
}

// RC-EXPAND-TOGGLE-1.9: `glyph` replaces the chevron in both states.
#[test]
fn expand_toggle_glyph() {
    let draw = |expanded: bool| {
        let mut harness = page_of(expanded, move |ui, open: &mut bool| {
            ui.add(ExpandToggle::new(open).glyph(rusty_components::Glyph::Plus));
        });
        harness.run();
        let plain = page_of(expanded, move |ui, open: &mut bool| {
            ui.add(ExpandToggle::new(open));
        });
        (harness, plain)
    };
    for expanded in [false, true] {
        let (mut custom, mut plain) = draw(expanded);
        custom.run();
        plain.run();
        let shapes = |harness: &Harness<'_, bool>| format!("{:?}", harness.output().shapes);
        assert_ne!(
            shapes(&custom),
            shapes(&plain),
            "the glyph replaces the chevron"
        );
    }
}

// RC-SECTION-HEADER-1.1, 1.6: the actions follow the title, which keeps the width they leave; in a
// narrow header they drop below it.
#[test]
fn section_header_actions_follow_or_drop_below() {
    let header = |width: f32| {
        let mut harness = Harness::new_ui(move |ui| {
            ui.set_width(width);
            SectionHeader::new("Members")
                .description("Who can see it")
                .show(ui, |ui| {
                    ui.add(Button::new("Invite"));
                    ui.add(Button::new("Export"));
                });
        });
        harness.run();
        let title = harness.rect_of(Role::Heading, "Members");
        let invite = harness.rect_of(Role::Button, "Invite");
        let export = harness.rect_of(Role::Button, "Export");
        (title, invite, export)
    };
    let (title, invite, export) = header(600.0);
    assert!(
        invite.left() >= title.right() + 16.0 - 0.5,
        "{title:?} {invite:?}"
    );
    assert!(
        (export.left() - invite.right() - 8.0).abs() < 0.5,
        "{invite:?} {export:?}"
    );
    assert!(invite.top() < title.bottom(), "beside the title");
    let (title, invite, _) = header(240.0);
    assert!(
        invite.top() >= title.bottom(),
        "below the title: {title:?} {invite:?}"
    );
}

// RC-SECTION-HEADER-1.2: `heading_level` sets the heading's level.
#[test]
fn section_header_heading_level() {
    let mut harness = Harness::new_ui(|ui| {
        SectionHeader::new("Plain").show(ui, |_| {});
        SectionHeader::new("Fifth")
            .heading_level(5)
            .show(ui, |_| {});
    });
    harness.run();
    assert_eq!(
        level(&harness.get_by_role_and_label(Role::Heading, "Fifth")),
        Some(5)
    );
    assert_ne!(
        level(&harness.get_by_role_and_label(Role::Heading, "Plain")),
        Some(5)
    );
}

// RC-COPY-BUTTON-1.2: egui's clipboard takes every copy, so a press always reads "Copied" and never
// "Copy failed".
#[test]
fn copy_button_never_reads_a_failed_copy() {
    let mut harness = Harness::new_ui(|ui| {
        let _copy = CopyButton::new("token-42").show(ui);
    });
    harness.click(Role::Button, "Copy").step();
    let copied = harness
        .output()
        .platform_output
        .commands
        .iter()
        .any(|command| *command == egui::OutputCommand::CopyText("token-42".to_owned()));
    assert!(copied, "the clipboard took the value");
    harness.run_steps(2);
    harness.get_by_role_and_label(Role::Status, "Copied");
    assert!(!harness.shows_label("Copy failed"));
}

// RC-META-LINE-1.2, RC-META-LINE-1.7: entries are joined by a space, a muted middot and a space,
// drawn and not a node; a label entry is a small muted label with its glyph.
#[test]
fn meta_line_draws_muted_separators_and_small_labels() {
    let mut harness = Harness::new_ui(|ui| {
        ui.add(
            MetaLine::new([
                MetaItem::from("Ada"),
                MetaItem::from(Label::new("3 min").glyph(Glyph::Clock)),
                MetaItem::from("2 replies"),
            ])
            .name("Details"),
        );
    });
    harness.run();
    let theme = rusty_theme::Theme::of_ctx(&harness.ctx);
    let tokens = theme.tokens;
    let texts = crate::drawing::painted_texts(&harness);
    let shown: Vec<&str> = texts.iter().map(|text| text.text.as_str()).collect();
    assert_eq!(shown, ["Ada", " · ", "3 min", " · ", "2 replies"]);
    for text in &texts {
        assert_eq!(text.color, theme.muted(), "{} is muted", text.text);
        assert!(
            (text.format.font_id.size - tokens.font_size_sm).abs() < 0.01,
            "{} is small",
            text.text
        );
    }
    assert!(
        texts
            .windows(2)
            .all(|pair| pair[0].rect.max.x <= pair[1].rect.min.x + 0.5),
        "the entries and separators follow each other"
    );
    assert_eq!(
        harness.query_all_by_role(Role::Label).count(),
        3,
        "the separators are no nodes"
    );
    for label in ["Ada", "3 min", "2 replies"] {
        harness.get_by_role_and_label(Role::Label, label);
    }
    let glyph = crate::drawing::outline(
        &harness
            .output()
            .shapes
            .iter()
            .filter(|clipped| !matches!(clipped.shape, egui::Shape::Text(_)))
            .cloned()
            .collect::<Vec<_>>(),
        theme.muted(),
    );
    crate::drawing::assert_draws_glyph(
        &glyph,
        Glyph::Clock,
        tokens.icon_size_sm,
        theme.muted(),
        "the label's glyph",
    );
}

// RC-MESSAGE-1.2: a group stacks messages 8 px apart; the avatar's initials sit in a 28 px round
// surface slot at the content's bottom, 8 px away, on the start side (the end side for an end
// message); without one the content takes the width; the header is a muted small medium line;
// the footer lays out after the body, 4 px apart, at the end edge for an end message.
#[test]
fn messages_place_their_avatar_header_and_footer() {
    let mut harness = window(egui::vec2(520.0, 500.0), |ui| {
        rusty_theme::install(ui.ctx(), rusty_theme::Flavor::Reference);
        ui.set_width(500.0);
        rusty_components::message_group(ui, |ui| {
            Message::new("From Ada")
                .avatar("AL")
                .header("Ada")
                .show(ui, |ui| drop(ui.label("Good morning")));
            Message::new("From you")
                .align(MessageAlign::End)
                .avatar("ME")
                .footer(|ui| {
                    ui.label("Read");
                    ui.label("09:40");
                })
                .show(ui, |ui| drop(ui.label("Hello")));
            Message::new("Plain").show(ui, |ui| drop(ui.label("No avatar")));
            Message::new("Seen by them")
                .align(MessageAlign::End)
                .avatar("ME")
                .footer(|ui| drop(ui.label("Seen")))
                .show(ui, |ui| drop(ui.label("Fine")));
        });
    });
    harness.run_steps(2);
    let theme = rusty_theme::Theme::of_ctx(&harness.ctx);
    let slots = circles_in(&harness, theme.surface());
    let [(ada, radius), (mine, _), _] = slots[..] else {
        panic!("three avatar slots: {slots:?}");
    };
    assert!((radius - 14.0).abs() < 0.01, "28 px round");
    let left = 8.0;
    let right = 8.0 + 500.0;
    assert!((ada.x - (left + 14.0)).abs() < 0.5, "start side: {ada:?}");
    assert!((mine.x - (right - 14.0)).abs() < 0.5, "end side: {mine:?}");
    let morning = crate::drawing::painted_text(&harness, "Good morning").rect;
    assert!(
        (morning.left() - (left + 28.0 + 8.0)).abs() < 0.5,
        "8 px from the slot"
    );
    assert!(
        ada.y + 14.0 >= morning.bottom() - 0.5,
        "at the content's bottom edge"
    );
    let initials = crate::drawing::painted_text(&harness, "AL");
    assert_eq!(initials.color, theme.muted());
    let header = crate::drawing::painted_text(&harness, "Ada");
    assert_eq!(header.color, theme.muted());
    assert_eq!(
        header.format.font_id,
        theme.font(theme.tokens.font_size_sm, rusty_theme::Weight::Medium)
    );
    let hello = crate::drawing::painted_text(&harness, "Hello").rect;
    assert!(
        (hello.right() - (right - 28.0 - 8.0)).abs() < 0.5,
        "{hello:?}"
    );
    // A footer of one item, given exactly the room it took last frame, stays on the end edge.
    let seen = crate::drawing::painted_text(&harness, "Seen").rect;
    assert!(
        (seen.right() - hello.right()).abs() < 0.5,
        "{seen:?} {hello:?}"
    );
    let read = crate::drawing::painted_text(&harness, "Read").rect;
    let time = crate::drawing::painted_text(&harness, "09:40").rect;
    assert!(read.top() > hello.bottom(), "after the body");
    // A wrapped row's label starts its galley at the row's start: read where its glyphs start.
    let time_ink = texts(&harness.output().shapes)
        .filter(|text| text.galley.text() == "09:40")
        .find_map(|text| {
            let placed = text.galley.rows.first()?;
            let glyph = placed.row.glyphs.first()?;
            Some(text.pos.x + placed.pos.x + glyph.pos.x)
        })
        .expect("the time paints");
    assert!(
        (time_ink - read.right() - 4.0).abs() < 1.0,
        "4 px apart: {read:?} {time_ink} {hello:?}"
    );
    assert!(
        (time.right() - hello.right()).abs() < 0.5,
        "at the end edge: {time:?} {hello:?}"
    );
    let plain = crate::drawing::painted_text(&harness, "No avatar").rect;
    assert!(
        (plain.left() - left).abs() < 0.5,
        "the content takes the width"
    );
    // Article nodes carry no rect: the first message ends at its avatar, the second starts at
    // its body.
    let ada_bottom = (ada.y + 14.0).max(morning.bottom());
    let mine_top = hello.top();
    assert!(
        (mine_top - ada_bottom - 8.0).abs() < 0.5,
        "8 px apart: {ada_bottom} {mine_top}"
    );
}

// RC-PROGRESS-2.1: the percentage reads 100% only once the work is done.
#[test]
fn a_progress_bar_reads_100_only_when_done() {
    for (value, text) in [
        (299.0 / 300.0, "99%"),
        (0.985, "99%"),
        (0.5, "50%"),
        (1.0, "100%"),
    ] {
        let harness = Harness::new_ui(move |ui| {
            ui.add(rusty_components::ProgressBar::new(value).label("Copy"));
        });
        assert_eq!(painted_percentages(&harness), [text], "{value}");
    }
}

/// The texts that end in a percent sign, as painted.
fn painted_percentages(harness: &Harness<'_>) -> Vec<String> {
    texts(&harness.output().shapes)
        .map(|text| text.galley.text().to_owned())
        .filter(|text| text.ends_with('%'))
        .collect()
}

/// The words announced as `harness` goes from one frame to the next that `change` leads to.
fn announced<S>(harness: &mut Harness<'_, S>, change: impl FnOnce(&mut S)) -> Vec<String> {
    let before = super::support::spoken(harness);
    change(harness.state_mut());
    harness.run_steps(3);
    super::support::spoken(harness)
        .into_iter()
        .filter(|said| !before.contains(said))
        .map(|(_, text)| text)
        .collect()
}

// RC-INLINE-ERROR-1.8, RC-BANNER-2.2: a message is announced once, when it appears or its words
// change, not again when the widgets around it change. Two errors of the same words are two.
#[test]
fn a_message_is_announced_once() {
    struct Page {
        above: usize,
        error: &'static str,
    }
    let page = Page {
        above: 0,
        error: "Enter a name.",
    };
    let mut harness = page_of(page, |ui, page: &mut Page| {
        for line in 0..page.above {
            ui.label(format!("Line {line}"));
        }
        InlineError::new(page.error).show(ui);
        InlineError::new("Enter a name.").show(ui);
        Banner::new("offline")
            .title("Saved offline")
            .description("Changes are sent later.")
            .show(ui);
        SaveStatus::new("save", SavePhase::Saved).show(ui);
        EmptyState::new("Loading fruit")
            .description("One moment.")
            .variant(EmptyVariant::Loading)
            .show(ui, |_| {});
    });
    harness.run_steps(3);
    let mut first: Vec<_> = super::support::spoken(&harness)
        .into_iter()
        .map(|(_, text)| text)
        .collect();
    first.sort();
    let once = [
        "Enter a name.",
        "Enter a name.",
        "Loading fruit One moment.",
        "Saved",
        "Saved offline Changes are sent later.",
    ];
    assert_eq!(first, once, "whole, not whole and in parts");
    for above in [2, 1, 0] {
        let again = announced(&mut harness, |page| page.above = above);
        assert_eq!(again, Vec::<String>::new(), "{above} lines above");
    }
    let changed = announced(&mut harness, |page| page.error = "Enter a longer name.");
    assert_eq!(changed, ["Enter a longer name."]);
}

// RC-FILE-UPLOAD-3.1: a file's error is not announced again when a file above it goes.
#[test]
fn a_file_error_is_announced_once() {
    use rusty_components::{FileUpload, FileUploadItem};
    let files = ["one.pdf", "two.pdf", "three.pdf"].map(|name| {
        let file = FileUploadItem::new(name, name).size(10);
        file.error("The server refused the file.")
    });
    let mut harness = page_of(files.to_vec(), |ui, files: &mut Vec<FileUploadItem>| {
        FileUpload::new("Upload files").files(files).show(ui);
    });
    harness.run_steps(3);
    let again = announced(&mut harness, |files| {
        *files = files.split_off(1);
    });
    assert_eq!(again, Vec::<String>::new());
}

/// Where each run of `texts` ends, a message `align`ed in a 200 px column drawing them as the
/// labels of its footer; the message arrives in an application that was at rest.
fn late_footer(align: MessageAlign, texts: &'static [&'static str]) -> Vec<egui::Rect> {
    let mut harness = window_of(
        egui::vec2(600.0, 200.0),
        false,
        move |ui, arrived: &mut bool| {
            ui.set_max_width(200.0);
            if *arrived {
                Message::new("Late")
                    .align(align)
                    .footer(|ui| {
                        for text in texts {
                            ui.label(*text);
                        }
                    })
                    .show(ui, |ui| drop(ui.label("Body")));
            }
        },
    );
    harness.run();
    *harness.state_mut() = true;
    // Every frame the message asks for, and none beyond.
    harness.run();
    let painted = crate::drawing::painted_texts(&harness);
    texts
        .iter()
        .filter_map(|text| painted.iter().find(|painted| painted.text == *text))
        .map(|painted| painted.rect)
        .collect()
}

// RC-MESSAGE-1.2: a text wider than the message wraps inside its footer, on either side, and a
// footer of more items than one line holds wraps with the frames the message asks for itself.
#[test]
fn a_message_footer_wraps_inside_the_message() {
    let long = &["Delivered to everybody in the walking group yesterday evening at nine"];
    let several = &[
        "Delivered this noon",
        "Read by four people",
        "Edited two times",
    ];
    for align in [MessageAlign::Start, MessageAlign::End] {
        let rects = late_footer(align, long);
        assert_eq!(rects.len(), 1, "{align:?}: the footer draws");
        assert!(rects[0].right() <= 208.5, "{align:?}: {:?}", rects[0]);
        assert!(rects[0].height() > 25.0, "{align:?}: {:?}", rects[0]);
        let rects = late_footer(align, several);
        assert_eq!(rects.len(), 3, "{align:?}: the footer draws");
        for rect in &rects {
            assert!(rect.right() <= 208.5, "{align:?}: {rects:?}");
        }
        assert!(
            rects[2].bottom() > rects[0].bottom() + 5.0,
            "{align:?}: {rects:?}"
        );
    }
}

// RC-SKELETON-1.1: a rectangle and a text line have the small radius, a circle half its side.
#[test]
fn skeletons_are_rounded() {
    use rusty_components::SkeletonShape;
    let mut harness = Harness::new_ui(|ui| {
        for shape in [
            SkeletonShape::Rectangle,
            SkeletonShape::Text,
            SkeletonShape::Circle,
        ] {
            ui.add(Skeleton::new().shape(shape).animated(false));
        }
    });
    harness.run();
    let theme = rusty_components::Theme::of_ctx(&harness.ctx);
    let corners: Vec<egui::CornerRadius> = crate::drawing::painted_rects(&harness.output().shapes)
        .into_iter()
        .filter(|rect| rect.fill == theme.border())
        .map(|rect| rect.corner_radius)
        .collect();
    let small = rusty_theme::radius(theme.tokens.radius_sm);
    assert!(small.nw > 0);
    assert_eq!(corners, [small, small, egui::CornerRadius::same(20)]);
}

// RC-LABEL-1.8: a label with a spinner is a busy, polite status whose text stands where the one of a
// label with a glyph does.
#[test]
fn a_label_with_a_spinner_tells_that_it_is_busy() {
    let mut harness = window(egui::vec2(400.0, 200.0), |ui| {
        ui.add(Label::new("Searching…").spinner(true));
        ui.add(Label::new("Found").glyph(Glyph::Check));
    });
    harness.run_steps(3);
    let busy = harness.get_by_role_and_label(Role::Status, "Searching…");
    assert!(is_busy(&busy));
    assert_eq!(live(&busy), Live::Polite);
    let found = harness.get_by_role_and_label(Role::Label, "Found");
    assert!(!is_busy(&found));
    assert!((busy.rect().height() - found.rect().height()).abs() < 0.5);
    let start = |text: &str| crate::drawing::assert_painted(&harness, text).left();
    assert!((start("Searching…") - start("Found")).abs() < 0.5);
}

// RC-LABEL-1.7, RC-LABEL-1.9: the muted style is small and muted, and wraps only when asked; the
// overline draws capitals and reads as it was written.
#[test]
fn label_styles_set_the_look_and_wrapping_is_opt_in() {
    let long = "Changes apply to the documents you open from now on, not to those open already.";
    let mut harness = window(egui::vec2(200.0, 300.0), move |ui| {
        ui.add(Label::new(long).style(LabelStyle::Muted).wrap(true));
        ui.add(Label::new("One line").style(LabelStyle::Muted));
        ui.add(Label::new("Colors").style(LabelStyle::Overline));
        let row = "Another text that goes on over the lines of a wrapping row";
        ui.horizontal_wrapped(|ui| {
            ui.add(Label::new("Read this:"));
            ui.add(Label::new(row).wrap(true));
        });
    });
    harness.run();
    let line = harness.rect_of(Role::Label, "One line").height();
    let wrapped = harness.rect_of(Role::Label, long);
    assert!(wrapped.height() > 2.0 * line && wrapped.width() <= 200.0);
    let theme = rusty_theme::Theme::of_ctx(&harness.ctx);
    let drawn = crate::drawing::painted_texts(&harness);
    let of = |text: &str| drawn.iter().find(|drawn| drawn.text == text);
    let muted = of("One line").expect("drawn");
    assert_eq!(muted.color, theme.muted());
    assert!(of("COLORS").is_some() && of("Colors").is_none());
    assert!(harness.shows(Role::Label, "Colors"));
    let row = harness.rect_of(
        Role::Label,
        "Another text that goes on over the lines of a wrapping row",
    );
    let lead = harness.rect_of(Role::Label, "Read this:");
    assert!(row.left() <= lead.left() + 0.5, "{row:?} beside {lead:?}");
}

// RC-LABEL-1.10: a selectable label's text can be dragged over and copied, and is no Tab stop.
#[test]
fn a_selectable_label_can_be_copied() {
    let mut harness = window(egui::vec2(300.0, 100.0), |ui| {
        ui.add(
            Label::new("Order 4711")
                .style(LabelStyle::Muted)
                .selectable(true),
        );
        ui.add(Button::new("Next"));
    });
    harness.run();
    let rect = harness.rect_of(Role::Label, "Order 4711");
    let (from, to) = (
        rect.left_center(),
        rect.right_center() + egui::vec2(4.0, 0.0),
    );
    harness.event(egui::Event::PointerMoved(from));
    harness.event(super::support::primary(from, true));
    harness.run();
    harness.event(egui::Event::PointerMoved(to));
    harness.run();
    harness.event(super::support::primary(to, false));
    harness.run();
    harness.event(egui::Event::Copy);
    harness.step();
    let commands = &harness.output().platform_output.commands;
    assert!(
        commands.iter().any(
            |command| matches!(command, egui::OutputCommand::CopyText(text) if text == "Order 4711")
        ),
        "{commands:?}"
    );
    harness.press(egui::Key::Tab).run();
    assert!(harness.has_focus(Role::Button, "Next"));
}

// RC-LABEL-1.11: a label can be a heading, read as it was given though it draws capitals.
#[test]
fn a_label_can_be_a_heading() {
    let harness = page_of((), |ui, ()| {
        let label = rusty_components::Label::new("Rules");
        ui.add(
            label
                .style(rusty_components::LabelStyle::Overline)
                .heading(3),
        );
    });
    assert!(harness.shows(Role::Heading, "Rules"));
}

// RC-LABEL-1.7, RC-LABEL-1.12: a tone colors the text whatever its style, a color of the label's own
// wins, and code draws in the monospace font.
#[test]
fn a_tone_colors_a_label() {
    let mut harness = window(egui::vec2(300.0, 300.0), |ui| {
        ui.add(Label::new("Late").tone(Tone::Warning));
        ui.add(
            Label::new("Lost")
                .style(LabelStyle::Muted)
                .tone(Tone::Danger),
        );
        ui.add(Label::new("Plain").tone(Tone::Neutral));
        let own = egui::Color32::from_rgb(1, 2, 3);
        ui.add(Label::new("Own").tone(Tone::Danger).color(own));
        ui.add(Label::new("Name").style(LabelStyle::Strong));
        ui.add(Label::new("iiii").style(LabelStyle::Code));
        ui.add(Label::new("WWWW").style(LabelStyle::Code));
    });
    harness.run();
    let theme = rusty_theme::Theme::of_ctx(&harness.ctx);
    let drawn = crate::drawing::painted_texts(&harness);
    let color = |text: &str| {
        let found = drawn.iter().find(|drawn| drawn.text == text);
        found.expect("drawn").color
    };
    assert_eq!(color("Late"), Tone::Warning.color(&theme));
    assert_eq!(color("Lost"), Tone::Danger.color(&theme));
    assert_eq!(color("Plain"), theme.text());
    assert_eq!(color("Name"), theme.text());
    assert_eq!(color("Own"), egui::Color32::from_rgb(1, 2, 3));
    let width = |text: &str| harness.rect_of(Role::Label, text).width();
    assert!((width("iiii") - width("WWWW")).abs() < 0.5);
}

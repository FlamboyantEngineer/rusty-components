//! Behaviour of the overlays, driven through their accessibility tree as a user would: by role and
//! label, with clicks and keys.

use egui::{Event, Key, Modifiers, Pos2, Rect, Role, Sense, vec2};
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};
use rusty_components::{
    Accordion, Announcer, Button, CloseReason, ConfirmDialog, ConfirmOutcome, Dialog, DialogAction,
    DialogActionKind, DialogSize, Disclosure, Drawer, HoverCard, LeaveCheck, LeaveDecision,
    LoadingCard, LoadingRegion, PickerOption, Politeness, Popover, SelectField, ToastContent,
    ToastKey, ToastOptions, ToastQueue, ToastRegion, Tone, Tour, TourStep, TourTarget,
    UnsavedChangesGuard, UnsavedEditor,
};

use super::drawing::{assert_painted, fills_in, rects, texts};
use super::support::{Drive as _, focused_label, names_of, page_of, primary, window, window_of};

fn harness<S>(state: S, app: impl FnMut(&mut egui::Ui, &mut S) + 'static) -> Harness<'static, S> {
    let mut harness = window_of(vec2(900.0, 700.0), state, app);
    harness.run();
    harness
}

/// A harness for a page with a spinner, which repaints for ever: it runs a fixed number of passes.
fn spinning<S>(state: S, app: impl FnMut(&mut egui::Ui, &mut S) + 'static) -> Harness<'static, S> {
    let mut harness = window_of(vec2(900.0, 700.0), state, app);
    harness.run_steps(PASSES);
    harness
}

const PASSES: usize = 6;

// --- Disclosure ---------------------------------------------------------------------------------

// RC-DISCLOSURE-1.1, RC-DISCLOSURE-1.2, RC-DISCLOSURE-1.3: the trigger is a button whose expanded
// state follows presses, and the panel's content shows only while expanded.
#[test]
fn disclosure_toggles_its_panel() {
    let mut harness = harness((), |ui, ()| {
        Disclosure::new("details", "Details").show(ui, |ui| {
            ui.label("Hidden text");
        });
    });
    let trigger = harness.get_by_role_and_label(Role::Button, "Details");
    assert_eq!(trigger.accesskit_node().data().is_expanded(), Some(false));
    assert!(!harness.shows_label("Hidden text"));
    trigger.click();
    harness.run();
    let trigger = harness.get_by_role_and_label(Role::Button, "Details");
    assert_eq!(trigger.accesskit_node().data().is_expanded(), Some(true));
    assert!(harness.shows_label("Hidden text"));
    trigger.focus();
    harness.run();
    harness.press(Key::Space).run();
    assert!(!harness.shows_label("Hidden text"));
}

// RC-DISCLOSURE-1.5, RC-DISCLOSURE-1.6: the trigger names its heading level; a disabled one does not
// toggle.
#[test]
fn disabled_disclosure_keeps_its_state() {
    let mut harness = harness((), |ui, ()| {
        Disclosure::new("details", "Details")
            .default_expanded(true)
            .heading_level(2)
            .enabled(false)
            .show(ui, |ui| {
                ui.label("Shown text");
            });
    });
    let trigger = harness.get_by_role_and_label(Role::Button, "Details");
    assert_eq!(trigger.accesskit_node().level(), Some(1));
    trigger.click();
    harness.run();
    assert!(harness.shows_label("Shown text"));
}

// RC-DISCLOSURE-2.2: controls beside the trigger never toggle it.
#[test]
fn header_actions_do_not_toggle() {
    let mut harness = harness(0_u32, |ui, presses| {
        Disclosure::new("files", "Files")
            .actions(|ui| {
                if ui.add(Button::new("Add file")).clicked() {
                    *presses += 1;
                }
            })
            .show(ui, |ui| {
                ui.label("File list");
            });
    });
    harness.click(Role::Button, "Add file").run();
    assert_eq!(*harness.state(), 1);
    assert!(!harness.shows_label("File list"));
}

fn accordion(ui: &mut egui::Ui, multiple: bool) {
    Accordion::new("faq")
        .allows_multiple_expanded(multiple)
        .show(ui, |group| {
            group.item("one", "First", |ui| {
                ui.label("First answer");
            });
            group.item("two", "Second", |ui| {
                ui.label("Second answer");
            });
            group.item("three", "Third", |ui| {
                ui.label("Third answer");
            });
        });
}

// RC-DISCLOSURE-3.1, RC-DISCLOSURE-3.2: one disclosure of an accordion is expanded at a time by
// default; with several allowed, they stay expanded together.
#[test]
fn an_accordion_expands_one_or_several() {
    for several in [false, true] {
        let mut harness = harness((), move |ui, ()| accordion(ui, several));
        harness.click(Role::Button, "First").run();
        harness.click(Role::Button, "Second").run();
        assert_eq!(harness.shows_label("First answer"), several);
        assert!(harness.shows_label("Second answer"));
    }
}

// RC-DISCLOSURE-4.2: arrows move between the triggers, wrapping; Home and End go to the ends.
#[test]
fn accordion_arrows_move_between_triggers() {
    let mut harness = harness((), |ui, ()| accordion(ui, false));
    harness.focus(Role::Button, "First").run();
    harness.press(Key::ArrowDown).run();
    assert_eq!(focused_label(&harness).as_deref(), Some("Second"));
    harness.press(Key::End).run();
    assert_eq!(focused_label(&harness).as_deref(), Some("Third"));
    harness.press(Key::ArrowDown).run();
    assert_eq!(focused_label(&harness).as_deref(), Some("First"));
    harness.press(Key::ArrowUp).run();
    assert_eq!(focused_label(&harness).as_deref(), Some("Third"));
    harness.press(Key::Home).run();
    assert_eq!(focused_label(&harness).as_deref(), Some("First"));
}

// --- Popover ------------------------------------------------------------------------------------

#[derive(Default)]
struct PopoverSeen {
    closed: Option<CloseReason>,
    applied: bool,
}

fn filters(ui: &mut egui::Ui, seen: &mut PopoverSeen) {
    let trigger = ui.add(Button::new("Filters"));
    ui.add(Button::new("Elsewhere"));
    let response = Popover::new("filters")
        .title("Filter results")
        .show_close_button(true)
        .show(&trigger, |ui, close| {
            if ui.add(Button::new("Apply")).clicked() {
                seen.applied = true;
                close.close();
            }
        });
    if response.closed.is_some() {
        seen.closed = response.closed;
    }
}

// RC-POPOVER-1.1, RC-POPOVER-3.1, RC-OVERLAY-3.1: the trigger opens a dialog named by its title,
// and focus moves to the dialog.
#[test]
fn popover_opens_as_a_named_dialog() {
    let mut harness = harness(PopoverSeen::default(), filters);
    harness.click(Role::Button, "Filters").run();
    let _ = harness.get_by_role_and_label(Role::Dialog, "Filter results");
    assert_eq!(focused_label(&harness).as_deref(), Some("Filter results"));
}

// RC-POPOVER-2.1, RC-OVERLAY-3.3: Escape closes it and focus returns to the trigger.
#[test]
fn escape_closes_the_popover_and_returns_focus() {
    let mut harness = harness(PopoverSeen::default(), filters);
    harness.focus(Role::Button, "Filters").run();
    harness.press(Key::Enter).run();
    assert!(harness.shows(Role::Dialog, "Filter results"));
    harness.press(Key::Escape).run();
    assert!(!harness.shows(Role::Dialog, "Filter results"));
    assert_eq!(harness.state().closed, Some(CloseReason::Escape));
    assert_eq!(focused_label(&harness).as_deref(), Some("Filters"));
}

// RC-POPOVER-1.5, RC-POPOVER-3.2: the close button and the content's Close close it and report why.
#[test]
fn popover_closes_from_its_button_and_content() {
    let mut harness = harness(PopoverSeen::default(), filters);
    harness.click(Role::Button, "Filters").run();
    harness.click(Role::Button, "Close").run();
    assert_eq!(harness.state().closed, Some(CloseReason::CloseButton));
    harness.click(Role::Button, "Filters").run();
    harness.click(Role::Button, "Apply").run();
    assert!(harness.state().applied);
    assert_eq!(harness.state().closed, Some(CloseReason::Content));
    assert!(!harness.shows(Role::Dialog, "Filter results"));
}

// RC-POPOVER-2.2, RC-OVERLAY-3.2: a modal popover keeps Tab inside it.
#[test]
fn modal_popover_traps_tab() {
    let mut harness = harness(PopoverSeen::default(), filters);
    harness.click(Role::Button, "Filters").run();
    for _ in 0..4 {
        harness.press(Key::Tab).run();
        let label = focused_label(&harness);
        assert!(
            matches!(label.as_deref(), Some("Filter results" | "Close" | "Apply")),
            "focus left the popover: {label:?}"
        );
    }
}

// --- Dialog -------------------------------------------------------------------------------------

#[derive(Default)]
struct DialogSeen {
    open: bool,
    actions: Vec<DialogActionKind>,
    closed: Option<CloseReason>,
}

fn invite(ui: &mut egui::Ui, seen: &mut DialogSeen) {
    if ui.add(Button::new("Invite")).clicked() {
        seen.open = true;
    }
    let response = Dialog::new("invite")
        .title("Invite people")
        .description("They get a link.")
        .primary_action(DialogAction::new("Send invites"))
        .show(ui.ctx(), &mut seen.open, |ui, _| {
            ui.add(Button::new("Add a note"));
        });
    if let Some(action) = response.action {
        seen.actions.push(action);
    }
    if response.closed.is_some() {
        seen.closed = response.closed;
    }
}

// RC-DIALOG-1.1, RC-DIALOG-4.1, RC-DIALOG-3.1, RC-DIALOG-5.1: a named, described dialog whose focus
// starts on the body's first stop, with Cancel before the primary action.
#[test]
fn dialog_is_named_and_focuses_its_body() {
    let mut harness = harness(DialogSeen::default(), invite);
    harness.click(Role::Button, "Invite").run();
    let dialog = harness.get_by_role_and_label(Role::Dialog, "Invite people");
    assert_eq!(
        dialog.accesskit_node().description().as_deref(),
        Some("They get a link.")
    );
    assert_eq!(focused_label(&harness).as_deref(), Some("Add a note"));
    let cancel = harness.get_by_role_and_label(Role::Button, "Cancel");
    let send = harness.get_by_role_and_label(Role::Button, "Send invites");
    let cancel_x = cancel.accesskit_node().raw_bounds().expect("bounds").x0;
    let send_x = send.accesskit_node().raw_bounds().expect("bounds").x0;
    assert!(cancel_x < send_x);
}

// RC-DIALOG-2.1, RC-DIALOG-5.4: Cancel closes it; the primary action reports itself and leaves it
// open for the caller.
#[test]
fn dialog_actions_report_and_cancel_closes() {
    let mut harness = harness(DialogSeen::default(), invite);
    harness.click(Role::Button, "Invite").run();
    harness.click(Role::Button, "Send invites").run();
    assert_eq!(harness.state().actions, [DialogActionKind::Primary]);
    assert!(harness.state().open);
    harness.click(Role::Button, "Cancel").run();
    assert!(!harness.state().open);
    assert!(!harness.shows_label("Invite people"));
}

// RC-DIALOG-2.1, RC-OVERLAY-3.3: Escape closes it and focus returns to the opener.
#[test]
fn escape_closes_the_dialog_and_returns_focus() {
    let mut harness = harness(DialogSeen::default(), invite);
    harness.focus(Role::Button, "Invite").run();
    harness.press(Key::Enter).run();
    assert!(harness.state().open);
    harness.press(Key::Escape).run();
    assert!(!harness.state().open);
    assert_eq!(harness.state().closed, Some(CloseReason::Escape));
    assert_eq!(focused_label(&harness).as_deref(), Some("Invite"));
}

// RC-DIALOG-6.1: Control+Enter runs the primary action.
#[test]
fn command_enter_runs_the_primary_action() {
    let mut harness = harness(DialogSeen::default(), invite);
    harness.click(Role::Button, "Invite").run();
    harness.press_with(Modifiers::COMMAND, Key::Enter).run();
    assert_eq!(harness.state().actions, [DialogActionKind::Primary]);
}

// RC-DIALOG-3.2: Tab stays inside a modal dialog.
#[test]
fn dialog_traps_tab() {
    let mut harness = harness(DialogSeen::default(), invite);
    harness.click(Role::Button, "Invite").run();
    for _ in 0..5 {
        harness.press(Key::Tab).run();
        let label = focused_label(&harness);
        assert!(
            matches!(
                label.as_deref(),
                Some("Invite people" | "Add a note" | "Cancel" | "Send invites")
            ),
            "focus left the dialog: {label:?}"
        );
    }
}

// RC-DIALOG-2.3, RC-DIALOG-5.2: a dialog refusing dismissal ignores Escape and disables Cancel; a
// pending action refuses presses.
#[test]
fn dismiss_disabled_dialog_stays_open() {
    let mut harness = spinning((true, 0), |ui, (open, saved)| {
        let out = Dialog::new("locked")
            .title("Saving")
            .dismiss_disabled(true)
            .primary_action(DialogAction::new("Save").pending(true))
            .show(ui.ctx(), open, |ui, _| {
                ui.label("Please wait");
            });
        *saved += usize::from(out.action.is_some());
    });
    harness.press(Key::Escape).run_steps(PASSES);
    assert!(harness.state().0);
    let save = harness.get_by(|node| {
        let label = node.label().unwrap_or_default();
        node.role() == Role::Button && label.starts_with("Save")
    });
    save.focus();
    let at = save.rect().center();
    harness.run_steps(PASSES);
    harness.press(Key::Enter).run_steps(PASSES);
    harness.hover_at(at);
    harness.run_steps(PASSES);
    harness.drag_at(at);
    harness.run_steps(1);
    harness.drop_at(at);
    harness.run_steps(PASSES);
    assert_eq!(*harness.state(), (true, 0), "a pending action ran");
    assert!(harness.is_disabled(Role::Button, "Cancel"));
}

// RC-DIALOG-5.3, RC-DIALOG-5.5: an error is an alert and a status is a status in the footer.
#[test]
fn dialog_footer_messages_are_announced() {
    let harness = harness(true, |ui, open| {
        Dialog::new("messages")
            .title("Upload")
            .status("Two files left")
            .primary_action(DialogAction::new("Upload"))
            .show(ui.ctx(), open, |ui, _| {
                ui.label("Files");
            });
        Dialog::new("failed")
            .title("Failed")
            .error(Some("Could not upload"))
            .primary_action(DialogAction::new("Retry"))
            .show(ui.ctx(), open, |ui, _| {
                ui.label("Files");
            });
    });
    let _ = harness.get_by_role_and_label(Role::Status, "Two files left");
    let _ = harness.get_by_role_and_label(Role::Alert, "Could not upload");
}

// RC-DIALOG-21.1, RC-DIALOG-21.3: a confirmation focuses Cancel and reports the outcome.
#[test]
fn confirmation_focuses_cancel_and_reports() {
    let mut harness = harness((true, None::<ConfirmOutcome>), |ui, (open, outcome)| {
        if let Some(chosen) = ConfirmDialog::new("delete", "Delete this project?")
            .message("This cannot be undone.")
            .tone(Tone::Danger)
            .confirm_label("Delete")
            .show(ui.ctx(), open)
        {
            *outcome = Some(chosen);
            // The host closes it once the deletion is done.
            *open = false;
        }
    });
    let dialog = harness.get_by_role_and_label(Role::AlertDialog, "Delete this project?");
    assert_eq!(
        dialog.accesskit_node().description().as_deref(),
        Some("This cannot be undone."),
        "the message describes it"
    );
    assert_eq!(focused_label(&harness).as_deref(), Some("Cancel"));
    harness.click(Role::Button, "Delete").run();
    assert_eq!(harness.state().1, Some(ConfirmOutcome::Confirm));
    assert!(!harness.shows_label("Delete this project?"));
}

// RC-DIALOG-21.4, RC-DIALOG-21.8: Escape cancels; without Cancel only the confirm action shows.
#[test]
fn confirmation_escape_cancels() {
    let mut harness = harness((true, None::<ConfirmOutcome>), |ui, (open, outcome)| {
        if let Some(chosen) = ConfirmDialog::new("news", "Exports are faster")
            .cancel_label(None::<String>)
            .confirm_label("Got it")
            .show(ui.ctx(), open)
        {
            *outcome = Some(chosen);
        }
    });
    assert!(!harness.shows_label("Cancel"));
    harness.press(Key::Escape).run();
    assert_eq!(harness.state().1, Some(ConfirmOutcome::Cancel));
}

// --- Unsaved changes ----------------------------------------------------------------------------

#[derive(Default)]
struct Guarded {
    notes_dirty: bool,
    sheet_dirty: bool,
    check: Option<LeaveCheck>,
    decision: Option<LeaveDecision>,
}

fn guarded(ui: &mut egui::Ui, state: &mut Guarded) {
    let guard = UnsavedChangesGuard::new("guard");
    guard.register(
        ui.ctx(),
        "notes",
        UnsavedEditor::new(state.notes_dirty, "Notes"),
    );
    guard.register(
        ui.ctx(),
        "sheet",
        UnsavedEditor::new(state.sheet_dirty, "Sheet").can_save(false),
    );
    if ui.add(Button::new("Leave")).clicked() {
        state.check = Some(guard.confirm_leave(ui.ctx()));
    }
    if let Some(decision) = guard.show(ui.ctx()) {
        if let LeaveDecision::Save(_) = &decision {
            guard.finish_save(ui.ctx(), Ok(()));
        }
        state.decision = Some(decision);
    }
}

// RC-UNSAVED-2.1: nothing dirty, nothing asked.
#[test]
fn clean_editors_leave_at_once() {
    let mut harness = harness(Guarded::default(), guarded);
    harness.click(Role::Button, "Leave").run();
    assert_eq!(harness.state().check, Some(LeaveCheck::Clean));
    assert!(!harness.shows_label("Unsaved changes"));
}

// RC-UNSAVED-1.2, RC-UNSAVED-2.2, RC-UNSAVED-2.3: dirty editors that can save are offered Save,
// which reports them and then leaves.
#[test]
fn dirty_editors_can_save_then_leave() {
    let mut harness = harness(
        Guarded {
            notes_dirty: true,
            ..Guarded::default()
        },
        guarded,
    );
    harness.click(Role::Button, "Leave").run();
    assert_eq!(harness.state().check, Some(LeaveCheck::Asking));
    assert!(harness.shows_label("• Notes"));
    harness.click(Role::Button, "Save").run();
    assert_eq!(harness.state().decision, Some(LeaveDecision::Leave));
}

// RC-UNSAVED-2.4, RC-UNSAVED-2.5: an editor that cannot save gets Discard and Stay only.
#[test]
fn unsaveable_editor_offers_discard_or_stay() {
    let mut harness = harness(
        Guarded {
            sheet_dirty: true,
            ..Guarded::default()
        },
        guarded,
    );
    harness.click(Role::Button, "Leave").run();
    assert!(!harness.shows_label("Save"));
    harness.click(Role::Button, "Stay").run();
    assert_eq!(harness.state().decision, Some(LeaveDecision::Stay));
    harness.click(Role::Button, "Leave").run();
    harness.click(Role::Button, "Discard").run();
    assert_eq!(
        harness.state().decision,
        Some(LeaveDecision::Discard(vec!["sheet".to_owned()]))
    );
}

// --- Drawer -------------------------------------------------------------------------------------

// RC-DRAWER-1.1, RC-DRAWER-4.1, RC-DRAWER-2.1: a drawer is a dialog named by its title; Escape and
// its close button close it.
#[test]
fn drawer_closes_by_escape_and_button() {
    let mut harness = harness(true, |ui, open| {
        if ui.add(Button::new("Details")).clicked() {
            *open = true;
        }
        Drawer::new("details")
            .title("Order details")
            .show_close_button(true)
            .show(ui.ctx(), open, |ui, _| {
                ui.label("Order body");
            });
    });
    let _ = harness.get_by_role_and_label(Role::Dialog, "Order details");
    harness.press(Key::Escape).run();
    assert!(!*harness.state());
    harness.click(Role::Button, "Details").run();
    harness.click(Role::Button, "Close").run();
    assert!(!*harness.state());
}

// RC-DRAWER-2.4: a drawer refusing dismissal ignores Escape.
#[test]
fn dismiss_disabled_drawer_ignores_escape() {
    let mut harness = harness(true, |ui, open| {
        Drawer::new("locked")
            .title("Locked")
            .dismiss_disabled(true)
            .show(ui.ctx(), open, |ui, _| {
                ui.label("Body");
            });
    });
    harness.press(Key::Escape).run();
    assert!(*harness.state());
}

// --- Toast --------------------------------------------------------------------------------------

// RC-TOAST-1.1, RC-TOAST-2.2, RC-TOAST-2.3: toasts show newest first as live regions, polite for
// success and assertive for danger.
#[test]
fn toasts_are_live_regions_newest_first() {
    let queue = ToastQueue::new();
    queue.add(
        ToastContent::new("Saved").tone(Tone::Success),
        ToastOptions::default(),
    );
    queue.add(
        ToastContent::new("Failed").tone(Tone::Danger),
        ToastOptions::default(),
    );
    let shown = queue.clone();
    let harness = harness((), move |ui, ()| {
        let _ = ToastRegion::new(&shown).show(ui.ctx());
    });
    let _ = harness.get_by_role_and_label(Role::Status, "Saved");
    let _ = harness.get_by_role_and_label(Role::Alert, "Failed");
    let titles: Vec<String> = queue
        .toasts()
        .into_iter()
        .map(|(_, content)| content.title)
        .collect();
    assert_eq!(titles, ["Failed", "Saved"]);
}

// RC-TOAST-1.3, RC-TOAST-1.5: an id replaces an open toast, and update changes it in place.
#[test]
fn toast_ids_replace_and_update_changes() {
    let queue = ToastQueue::new();
    let first = queue.add(
        ToastContent::new("Uploading").pending(true),
        ToastOptions {
            id: Some("upload".to_owned()),
            ..ToastOptions::default()
        },
    );
    let second = queue.add(
        ToastContent::new("Still uploading").pending(true),
        ToastOptions {
            id: Some("upload".to_owned()),
            ..ToastOptions::default()
        },
    );
    let open = queue.toasts();
    assert_eq!(open.len(), 1);
    assert_eq!(open[0].0, second);
    assert!(
        queue.take_closed().is_empty(),
        "the replaced toast leaves silently"
    );
    queue.update(second, ToastContent::new("Uploaded"), None);
    assert_eq!(queue.toasts()[0].1.title, "Uploaded");
    queue.update(first, ToastContent::new("Gone"), None);
    assert_eq!(queue.toasts()[0].1.title, "Uploaded");
}

// RC-TOAST-3.2, RC-TOAST-1.4: Dismiss closes a toast and reports it.
#[test]
fn dismiss_closes_a_toast() {
    let queue = ToastQueue::new();
    let key = queue.add(ToastContent::new("Saved"), ToastOptions::default());
    let mut harness = toasts(&queue);
    harness.click(Role::Button, "Dismiss").run();
    assert_eq!(*harness.state(), [key]);
    assert!(queue.toasts().iter().all(|(open, _)| *open != key));
}

// RC-TOAST-4.1, RC-TOAST-4.2: a toast in a region follows a drag toward the end, springs back
// when released short of 50 px, and a later swipe far enough dismisses it. Dragging once locked
// the context twice (the drag delta was read inside `data_mut`), so the first drag hung.
#[test]
fn swiping_a_toast_springs_back_then_dismisses() {
    let (queue, key) = saved_toast();
    let mut harness = toasts(&queue);
    let title = harness.rect_of(Role::Status, "Saved");
    let start = toast_grip(&harness);

    swipe(&mut harness, start, 30.0);
    assert!(harness.state().is_empty(), "released short, it is kept");
    assert!(queue.toasts().iter().any(|(open, _)| *open == key));
    assert_eq!(
        harness.rect_of(Role::Status, "Saved"),
        title,
        "released short, it springs back"
    );

    let again = toast_grip(&harness);
    swipe(&mut harness, again, 80.0);
    assert_eq!(
        *harness.state(),
        [key],
        "swiped far enough, it is dismissed"
    );
    assert!(queue.toasts().iter().all(|(open, _)| *open != key));
}

// RC-TOAST-4.2: what a toast keeps between passes (its text height, its swipe) goes with it, so
// closed toasts leave nothing behind in egui's memory.
#[test]
fn closed_toasts_leave_no_state() {
    let queue = ToastQueue::new();
    let mut harness = toasts(&queue);
    let round = |harness: &mut Harness<'_, Vec<ToastKey>>, count: usize| {
        for at in 0..count {
            let content = ToastContent::new(format!("Saved {at}"));
            let key = queue.add(content, ToastOptions::default().timeout(0));
            harness.run_steps(3);
            assert!(harness.shows(Role::Status, &format!("Saved {at}")));
            queue.close(key);
            harness.run_steps(40);
        }
        harness.ctx.data(egui::util::IdTypeMap::len)
    };
    let warm = round(&mut harness, 5);
    assert_eq!(round(&mut harness, 20), warm, "20 more toasts keep no more");
}

/// Shows `queue` and notes the toasts dismissed.
fn toasts(queue: &ToastQueue) -> Harness<'static, Vec<ToastKey>> {
    let queue = queue.clone();
    harness(Vec::new(), move |ui, dismissed| {
        dismissed.extend(ToastRegion::new(&queue).show(ui.ctx()).dismissed);
    })
}

/// A toast named "Saved" that stays, in its queue.
fn saved_toast() -> (ToastQueue, ToastKey) {
    let queue = ToastQueue::new();
    let key = queue.add(
        ToastContent::new("Saved"),
        ToastOptions::default().timeout(0),
    );
    (queue, key)
}

/// The start padding of the toast's card, left of its glyph: no button or selectable text there.
fn toast_grip<S>(harness: &Harness<'_, S>) -> Pos2 {
    let title = harness.rect_of(Role::Status, "Saved");
    Pos2::new(harness.ctx.content_rect().right() - 412.0, title.center().y)
}

/// Presses at `from`, drags `distance` toward the end in four moves, and releases.
fn swipe<S>(harness: &mut Harness<'_, S>, from: Pos2, distance: f32) {
    let press = |harness: &mut Harness<'_, S>, pos: Pos2, pressed: bool| {
        harness.event(primary(pos, pressed));
        harness.run_steps(2);
    };
    harness.event(Event::PointerMoved(from));
    harness.run_steps(2);
    press(harness, from, true);
    let to = from + vec2(distance, 0.0);
    for step in 1..=4 {
        harness.event(Event::PointerMoved(
            from + vec2(distance * step as f32 / 4.0, 0.0),
        ));
        harness.run_steps(2);
    }
    press(harness, to, false);
    harness.run_steps(PASSES);
}

// --- Announcer ----------------------------------------------------------------------------------

// RC-ANNOUNCER-1.1, RC-ANNOUNCER-1.2, RC-ANNOUNCER-1.3: each message is a status or an alert, again
// when repeated; without messages there is neither.
#[test]
fn announcer_adds_its_messages_and_nothing_else() {
    let mut harness = harness(0_u32, |ui, presses| {
        let announcer = Announcer::new("announcer");
        if ui.add(Button::new("Announce")).clicked() {
            *presses += 1;
            announcer.announce(ui.ctx(), "Copied", Politeness::Polite);
            announcer.announce(ui.ctx(), "Connection lost", Politeness::Assertive);
        }
        announcer.show(ui);
    });
    assert!(harness.query_by_role(Role::Status).is_none());
    assert!(harness.query_by_role(Role::Alert).is_none());
    harness.click(Role::Button, "Announce").run();
    harness.click(Role::Button, "Announce").run();
    let ctx = harness.ctx.clone();
    let announcer = Announcer::new("announcer");
    assert_eq!(
        announcer.messages(&ctx, Politeness::Polite),
        ["Copied", "Copied"]
    );
    assert_eq!(
        announcer.messages(&ctx, Politeness::Assertive),
        ["Connection lost", "Connection lost"]
    );
    let count = |role, label| harness.query_all_by_role_and_label(role, label).count();
    assert_eq!(count(Role::Status, "Copied"), 2);
    assert_eq!(count(Role::Alert, "Connection lost"), 2);
}

// --- Loading ------------------------------------------------------------------------------------

// RC-LOADING-1.2, RC-LOADING-1.3, RC-LOADING-1.4: the card is a status naming what loads, its
// percentage and its step.
#[test]
fn loading_card_is_a_status() {
    let harness = harness((), |ui, ()| {
        ui.add(
            LoadingCard::new()
                .label("Importing")
                .progress(0.42)
                .step(2, 3),
        );
    });
    let _ = harness.get_by_role_and_label(Role::Status, "Importing");
    assert!(harness.shows_label("42%"));
    assert!(harness.shows_label("2 of 3"));
}

// RC-LOADING-3.1: a loading region disables its content.
#[test]
fn loading_region_blocks_its_content() {
    let mut harness = spinning((true, 0_u32), |ui, (loading, presses)| {
        let (pressed, _) = LoadingRegion::new("region")
            .loading(*loading)
            .show(ui, |ui| ui.add(Button::new("Refresh")).clicked());
        if pressed {
            *presses += 1;
        }
    });
    let refresh = harness.get_by_role_and_label(Role::Button, "Refresh");
    assert!(refresh.accesskit_node().is_disabled());
    harness.state_mut().0 = false;
    harness.run_steps(PASSES);
    harness.click(Role::Button, "Refresh").run_steps(PASSES);
    assert_eq!(harness.state().1, 1);
}

/// The painted shapes of one pass of `app` at `time` seconds, as egui hands them to a renderer.
fn painted(
    ctx: &egui::Context,
    time: f64,
    mut app: impl FnMut(&mut egui::Ui),
) -> Vec<egui::epaint::ClippedShape> {
    let input = egui::RawInput {
        time: Some(time),
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            vec2(600.0, 400.0),
        )),
        ..Default::default()
    };
    let mut output = ctx.run_ui(input, |ui| app(ui));
    output.textures_delta.clear();
    output.shapes
}

/// How the text `needle` is painted: `Some(n)` as `n` copies, `None` when it is not painted.
fn copies_of(shapes: &[egui::epaint::ClippedShape], needle: &str) -> Option<usize> {
    let total = texts(shapes)
        .filter(|text| text.galley.text() == needle)
        .count();
    (total > 0).then_some(total)
}

// RC-LOADING-2.4: while the overlay covers a region, the content beneath it is drawn blurred, as
// spread copies; what lies outside stays sharp, and so does the content once loading ends.
#[test]
fn loading_overlay_blurs_what_it_covers() {
    let ctx = egui::Context::default();
    let page = |loading: bool| {
        move |ui: &mut egui::Ui| {
            ui.label("Outside");
            let _ = LoadingRegion::new("blurred")
                .loading(loading)
                .show(ui, |ui| {
                    ui.set_width(300.0);
                    ui.label("Covered")
                });
        }
    };
    let mut shapes = Vec::new();
    for pass in 0..30 {
        shapes = painted(&ctx, f64::from(pass) * 0.05, page(true));
    }
    let blurred = copies_of(&shapes, "Covered").expect("the covered text is painted");
    assert!(blurred > 1, "drawn as {blurred} copies");
    assert_eq!(copies_of(&shapes, "Outside"), Some(1));
    for pass in 30..60 {
        shapes = painted(&ctx, f64::from(pass) * 0.05, page(false));
    }
    assert_eq!(copies_of(&shapes, "Covered"), Some(1));
}

// RC-LOADING-2.4: a fullscreen overlay blurs the whole window under it, including what is
// painted after it is shown.
#[test]
fn fullscreen_loading_blurs_the_window() {
    let ctx = egui::Context::default();
    let mut shapes = Vec::new();
    for pass in 0..30 {
        shapes = painted(&ctx, f64::from(pass) * 0.05, |ui| {
            let _ = LoadingRegion::new("everything")
                .loading(true)
                .fullscreen(true)
                .show(ui, |ui| ui.label("Before"));
            ui.label("After");
        });
    }
    assert!(copies_of(&shapes, "Before").is_some_and(|copies| copies > 1));
    assert!(copies_of(&shapes, "After").is_some_and(|copies| copies > 1));
    // The card above the blur stays sharp.
    assert_eq!(copies_of(&shapes, "Loading"), Some(1));
}

// --- Tour ---------------------------------------------------------------------------------------

struct TourState {
    open: bool,
    step: usize,
    finished: bool,
    skipped: bool,
}

fn tour(ui: &mut egui::Ui, state: &mut TourState) {
    let create = ui.add(Button::new("New document"));
    let steps = [
        TourStep::new("Create", "Start a document.").target(TourTarget::Widget(create.id)),
        TourStep::new("Done", "That is all."),
    ];
    let response = Tour::new("tour", &steps).show(ui.ctx(), &mut state.open, &mut state.step);
    state.finished |= response.finished;
    state.skipped |= response.skipped.is_some();
}

fn tour_harness() -> Harness<'static, TourState> {
    let mut harness = harness(
        TourState {
            open: true,
            step: 0,
            finished: false,
            skipped: false,
        },
        tour,
    );
    harness.run();
    harness
}

// RC-TOUR-1.2, RC-TOUR-2.1, RC-TOUR-2.2, RC-TOUR-2.4: Next moves on, the last step finishes, and
// Back shows from the second step.
#[test]
fn tour_moves_through_its_steps() {
    let mut harness = tour_harness();
    let _ = harness.get_by_role_and_label(Role::Dialog, "Create");
    assert!(harness.shows_label("1 of 2"));
    assert!(!harness.shows_label("Back"));
    harness.click(Role::Button, "Next").run();
    assert_eq!(harness.state().step, 1);
    assert!(harness.shows_label("Back"));
    harness.click(Role::Button, "Finish").run();
    assert!(harness.state().finished);
    assert!(!harness.state().open);
    assert_eq!(harness.state().step, 0);
}

// RC-TOUR-2.3: Escape skips the tour.
#[test]
fn escape_skips_the_tour() {
    let mut harness = tour_harness();
    harness.press(Key::Escape).run();
    assert!(harness.state().skipped);
    assert!(!harness.state().open);
}

// RC-DRAWER-2.3: a drawer the host closes during a swipe opens in its place next time.
#[test]
fn a_drawer_closed_during_a_swipe_opens_in_place() {
    let mut harness = harness(true, |ui, open| {
        Drawer::new("details")
            .title("Order details")
            .show(ui.ctx(), open, |ui, _| {
                ui.label("Order body");
            });
    });
    let body = harness.rect_of_label("Order body");
    let start = body.center() + vec2(0.0, 200.0);
    harness.event(egui::Event::PointerMoved(start));
    harness.event(primary(start, true));
    harness.run();
    let end = start + vec2(80.0, 0.0);
    harness.event(egui::Event::PointerMoved(end));
    harness.run();
    assert!(harness.rect_of_label("Order body").min.x > body.min.x + 40.0);
    *harness.state_mut() = false;
    harness.run();
    harness.event(primary(end, false));
    harness.run();
    *harness.state_mut() = true;
    harness.run();
    assert_eq!(harness.rect_of_label("Order body"), body);
}

// RC-FOCUS-3.1, 3.2
#[test]
fn only_the_primary_button_swipes_a_toast_or_a_drawer_away() {
    super::drags::assert_only_the_primary_button_drags(
        "toast",
        || toasts(&saved_toast().0),
        |harness| {
            let from = toast_grip(harness);
            (from, from + vec2(120.0, 0.0))
        },
        |harness| harness.state().len().to_string(),
    );
    super::drags::assert_only_the_primary_button_drags(
        "drawer",
        || {
            harness(true, |ui, open| {
                Drawer::new("details")
                    .title("Order details")
                    .show(ui.ctx(), open, |ui, _| {
                        ui.label("Order body");
                    });
            })
        },
        |harness| {
            let from = harness.rect_of_label("Order body").center() + vec2(0.0, 200.0);
            (from, from + vec2(250.0, 0.0))
        },
        |harness| harness.state().to_string(),
    );
}

/// A press at `pos` and its release.
fn press_at(harness: &mut Harness<'_, impl Sized>, pos: Pos2) {
    harness.event(Event::PointerMoved(pos));
    for pressed in [true, false] {
        harness.event(primary(pos, pressed));
        harness.run();
    }
}

/// An open dialog with the ways out given, and why it closed.
fn closable(
    alert: bool,
    (escape_off, outside_off): (bool, bool),
    pending: bool,
) -> Harness<'static, DialogSeen> {
    spinning(
        DialogSeen {
            open: true,
            ..DialogSeen::default()
        },
        move |ui, seen| {
            let mut dialog = Dialog::new("rules")
                .title("Rename")
                .alert(alert)
                .escape_dismiss_disabled(escape_off)
                .show_close_button(true);
            if outside_off {
                dialog = dialog.outside_dismiss_disabled(true);
            }
            let response = dialog
                .primary_action(DialogAction::new("Rename").pending(pending))
                .show(ui.ctx(), &mut seen.open, |ui, _| {
                    ui.label("A new name");
                });
            if response.closed.is_some() {
                seen.closed = response.closed;
            }
        },
    )
}

// RC-DIALOG-2.2, RC-DIALOG-4.2: each dismissal can be refused on its own, an alert dialog refuses
// outside presses, and the close button is named "Close".
#[test]
fn each_way_out_can_be_refused() {
    let corner = Pos2::new(4.0, 4.0);
    let mut escape_off = closable(false, (true, false), false);
    escape_off.press(Key::Escape).run_steps(PASSES);
    assert!(escape_off.state().open, "Escape is refused");
    press_at(&mut escape_off, corner);
    assert_eq!(escape_off.state().closed, Some(CloseReason::Outside));

    let mut outside_off = closable(false, (false, true), false);
    press_at(&mut outside_off, corner);
    assert!(outside_off.state().open, "an outside press is refused");
    outside_off.press(Key::Escape).run_steps(PASSES);
    assert_eq!(outside_off.state().closed, Some(CloseReason::Escape));

    let mut alert = closable(true, (false, false), false);
    let _ = alert.get_by_role_and_label(Role::AlertDialog, "Rename");
    press_at(&mut alert, corner);
    assert!(
        alert.state().open,
        "an alert dialog refuses outside presses"
    );
    alert.click(Role::Button, "Close").run_steps(PASSES);
    assert_eq!(alert.state().closed, Some(CloseReason::CloseButton));
}

// RC-DIALOG-2.4: while an action is pending an outside press leaves the dialog open; Escape, Cancel
// and the close button close it.
#[test]
fn a_pending_action_can_be_left() {
    for (way_out, reason) in [
        ("Escape", CloseReason::Escape),
        ("Cancel", CloseReason::CloseButton),
        ("Close", CloseReason::CloseButton),
    ] {
        let mut harness = closable(false, (false, false), true);
        press_at(&mut harness, Pos2::new(4.0, 4.0));
        harness.run_steps(PASSES);
        assert!(harness.state().open, "a press outside is refused");
        if way_out == "Escape" {
            harness.key_press(Key::Escape);
        } else {
            harness.click(Role::Button, way_out);
        }
        harness.run_steps(PASSES);
        assert_eq!(harness.state().closed, Some(reason), "{way_out}");
        assert!(!harness.state().open);
    }
}

// RC-DIALOG-5.6, RC-DIALOG-6.3: the caller's footer content comes before the actions; the content
// can run the primary action and close the dialog.
#[test]
fn the_content_runs_the_primary_action_and_closes() {
    let mut harness = harness(
        DialogSeen {
            open: true,
            ..DialogSeen::default()
        },
        |ui, seen| {
            let response = Dialog::new("export")
                .title("Export")
                .footer_content(|ui| {
                    ui.label("3 files");
                })
                .primary_action(DialogAction::new("Export"))
                .show(ui.ctx(), &mut seen.open, |ui, control| {
                    if ui.button("Export now").clicked() {
                        control.run_primary_action();
                    }
                    if ui.button("Done").clicked() {
                        control.close();
                    }
                });
            seen.actions.extend(response.action);
            if response.closed.is_some() {
                seen.closed = response.closed;
            }
        },
    );
    let note = harness.rect_of_label("3 files");
    let cancel = harness.rect_of(Role::Button, "Cancel");
    assert!(note.max.x <= cancel.min.x, "{note:?} {cancel:?}");
    harness.click(Role::Button, "Export now").run();
    assert_eq!(harness.state().actions, [DialogActionKind::Primary]);
    assert!(harness.state().open);
    harness.click(Role::Button, "Done").run();
    assert!(!harness.state().open);
    assert_eq!(harness.state().closed, Some(CloseReason::Content));
}

// RC-DIALOG-21.5, RC-DIALOG-21.6: a third action sits between Cancel and confirm; a pending
// confirmation refuses presses, and an error is an alert.
#[test]
fn a_confirmation_with_a_third_action_pending_and_failed() {
    let mut harness = spinning(
        (true, Vec::<ConfirmOutcome>::new()),
        |ui, (open, outcomes)| {
            outcomes.extend(
                ConfirmDialog::new("leave", "Leave with unsaved changes?")
                    .confirm_label("Save")
                    .secondary_action_label("Don't save")
                    .pending(true)
                    .error(Some("Could not save"))
                    .show(ui.ctx(), open),
            );
        },
    );
    let x = |label: &str| harness.rect_of(Role::Button, label).center().x;
    assert!(x("Cancel") < x("Don't save") && x("Don't save") < x("Save"));
    let _ = harness.get_by_role_and_label(Role::Alert, "Could not save");
    harness.click(Role::Button, "Save").run_steps(PASSES);
    assert_eq!(harness.state().1, []);
    assert!(harness.state().0);
    // RC-DIALOG-2.4: Cancel still answers it.
    harness.click(Role::Button, "Cancel").run_steps(PASSES);
    assert_eq!(harness.state().1, [ConfirmOutcome::Cancel]);
    assert!(!harness.state().0);
}

/// Where a popover opened against a trigger lands, with `build` setting its placement options.
fn placed_popover(build: impl Fn(Popover) -> Popover + 'static) -> (egui::Rect, egui::Rect) {
    let mut harness = harness((), move |ui, ()| {
        ui.add_space(100.0);
        ui.horizontal(|ui| {
            ui.add_space(200.0);
            let trigger = ui.add(Button::new("Filters for the results"));
            let _ =
                build(Popover::new("placed").title("Filter results")).show(&trigger, |ui, _| {
                    ui.add(Button::new("Apply"));
                });
        });
    });
    harness.click(Role::Button, "Filters for the results").run();
    (
        harness.rect_of(Role::Button, "Filters for the results"),
        harness.rect_of(Role::Button, "Apply"),
    )
}

// RC-POPOVER-1.3: `offset` moves the popover away from its trigger and `cross_offset` along it.
#[test]
fn popover_placement_options() {
    let (trigger, base) = placed_popover(|popover| popover);
    assert!(base.top() > trigger.bottom(), "{trigger:?} {base:?}");
    let (_, far) = placed_popover(|popover| popover.offset(20.0));
    assert!(
        (far.top() - base.top() - 12.0).abs() < 1.0,
        "{base:?} {far:?}"
    );
    let (_, shifted) = placed_popover(|popover| popover.cross_offset(30.0));
    assert!(
        (shifted.left() - base.left() - 30.0).abs() < 1.0,
        "{base:?} {shifted:?}"
    );
}

// RC-POPOVER-1.2, RC-POPOVER-2.4: a controlled popover shows against any rectangle while `open`;
// `InitialFocus::First` focuses its first control instead of the panel.
#[test]
fn a_controlled_popover_focuses_its_first_control() {
    let mut harness = harness(false, |ui, open| {
        let anchor = egui::Rect::from_min_size(egui::pos2(300.0, 200.0), vec2(40.0, 20.0));
        let _ = Popover::new("anchored")
            .title("Pick a color")
            .initial_focus(rusty_components::InitialFocus::First)
            .show_open(ui.ctx(), open, None, anchor, |ui, _| {
                ui.add(Button::new("Red"));
                ui.add(Button::new("Blue"));
            });
    });
    assert!(!harness.shows_label("Pick a color"));
    *harness.state_mut() = true;
    harness.run();
    harness.get_by_role_and_label(Role::Dialog, "Pick a color");
    let panel = harness.rect_of(Role::Button, "Red");
    assert!(panel.top() >= 220.0, "{panel:?}");
    assert_eq!(focused_label(&harness).as_deref(), Some("Red"));
}

// RC-TOUR-2.5, RC-TOUR-3.1: a step takes focus and closing returns it to the opener; with a
// persist key, finishing is remembered until reset.
#[test]
fn tour_returns_focus_and_remembers_it_was_done() {
    let mut harness = harness((false, 0_usize), |ui, (open, step)| {
        if ui.add(Button::new("Show me around")).clicked() {
            *open = true;
        }
        let steps = [TourStep::new("Only step", "That is all.")];
        let _ = Tour::new("remembered", &steps)
            .persist_key("intro")
            .show(ui.ctx(), open, step);
    });
    assert!(!Tour::completed(&harness.ctx, "intro"));
    harness.focus(Role::Button, "Show me around").run();
    harness.press(Key::Enter).run();
    harness.run();
    assert_ne!(focused_label(&harness).as_deref(), Some("Show me around"));
    harness.click(Role::Button, "Finish").run();
    harness.run();
    assert_eq!(focused_label(&harness).as_deref(), Some("Show me around"));
    assert!(Tour::completed(&harness.ctx, "intro"));
    Tour::reset_completed(&harness.ctx, "intro");
    assert!(!Tour::completed(&harness.ctx, "intro"));
}

// RC-TOUR-3.2: a non-modal tour leaves the page usable.
#[test]
fn a_non_modal_tour_leaves_the_page_usable() {
    let mut harness = harness((true, 0_usize, 0_u32), |ui, (open, step, presses)| {
        let target = ui.add(Button::new("Try me"));
        if target.clicked() {
            *presses += 1;
        }
        let steps =
            [TourStep::new("Try it", "Press the button.").target(TourTarget::Widget(target.id))];
        let _ = Tour::new("try", &steps)
            .non_modal(true)
            .show(ui.ctx(), open, step);
    });
    harness.run();
    harness.click(Role::Button, "Try me").run();
    assert_eq!(harness.state().2, 1);
    assert!(harness.state().0);
}

/// Two people's names, each with a hover card, `step` seconds a frame.
fn hover_cards(enabled: bool) -> Harness<'static, ()> {
    let mut harness = Harness::builder()
        .with_size(vec2(900.0, 700.0))
        .with_step_dt(0.05)
        .build_ui_state(
            move |ui, ()| {
                ui.add_space(40.0);
                for name in ["Ana Lopez", "Ben Okafor"] {
                    let trigger = ui.add(Button::new(name));
                    let _ = HoverCard::new(name).enabled(enabled).show(&trigger, |ui| {
                        ui.label(format!("About {name}"));
                    });
                    ui.add_space(120.0);
                }
            },
            (),
        );
    harness.run_steps(2);
    harness
}

fn rest_on(harness: &Harness<'_, ()>, name: &str) {
    let at = harness.rect_of(Role::Button, name).center();
    harness.event(Event::PointerMoved(at));
}

// RC-HOVER-CARD-1.1, RC-HOVER-CARD-1.2: the card shows 600 ms after the pointer rests on its
// trigger and hides 200 ms after it leaves; moving to another trigger soon after shows that card
// at once, and one card shows at a time.
#[test]
fn hover_card_waits_then_shows_and_switches_at_once() {
    let mut harness = hover_cards(true);
    rest_on(&harness, "Ana Lopez");
    harness.run_steps(8);
    assert!(!harness.shows_label("About Ana Lopez"), "not before 600 ms");
    harness.run_steps(6);
    harness.get_by_label("About Ana Lopez");
    rest_on(&harness, "Ben Okafor");
    harness.run_steps(2);
    harness.get_by_label("About Ben Okafor");
    assert!(!harness.shows_label("About Ana Lopez"));
    harness.event(Event::PointerMoved(Pos2::new(890.0, 690.0)));
    harness.run_steps(2);
    harness.get_by_label("About Ben Okafor");
    harness.run_steps(6);
    assert!(!harness.shows_label("About Ben Okafor"));
}

// RC-HOVER-CARD-1.4: a disabled hover card never opens.
#[test]
fn a_disabled_hover_card_never_opens() {
    let mut harness = hover_cards(false);
    rest_on(&harness, "Ana Lopez");
    harness.run_steps(20);
    assert!(!harness.shows_label("About Ana Lopez"));
}

// RC-DRAWER-2.2, RC-DRAWER-4.2: each dismissal can be refused on its own; the footer follows the
// body and can close the drawer.
#[test]
fn drawer_refusals_and_its_footer() {
    let drawer = |escape_off: bool, outside_off: bool| {
        harness(true, move |ui, open| {
            let mut drawer = Drawer::new("refusing")
                .title("Order details")
                .footer(|ui, close| {
                    if ui.add(Button::new("Done")).clicked() {
                        close.close();
                    }
                });
            if escape_off {
                drawer = drawer.escape_dismiss_disabled(true);
            }
            if outside_off {
                drawer = drawer.outside_dismiss_disabled(true);
            }
            let _ = drawer.show(ui.ctx(), open, |ui, _| {
                ui.label("Order body");
            });
        })
    };
    let mut escape_off = drawer(true, false);
    escape_off.press(Key::Escape).run();
    assert!(*escape_off.state());
    let body = escape_off.rect_of_label("Order body");
    let done = escape_off.rect_of(Role::Button, "Done");
    assert!(done.top() > body.bottom());
    press_at(&mut escape_off, Pos2::new(4.0, 4.0));
    assert!(!*escape_off.state(), "an outside press closes it");
    let mut outside_off = drawer(false, true);
    press_at(&mut outside_off, Pos2::new(4.0, 4.0));
    assert!(*outside_off.state());
    outside_off.click(Role::Button, "Done").run();
    assert!(!*outside_off.state());
}

// RC-LOADING-2.1, RC-LOADING-3.2: presses on the cover reach nothing beneath it; loading shorter
// than the delay never shows the overlay.
#[test]
fn the_cover_takes_presses_and_a_short_load_shows_nothing() {
    let mut harness = spinning((true, 0_u32), |ui, (loading, presses)| {
        let (pressed, _) = LoadingRegion::new("cover")
            .loading(*loading)
            .show(ui, |ui| ui.add(Button::new("Refresh")).clicked());
        *presses += u32::from(pressed);
    });
    let refresh = harness.rect_of(Role::Button, "Refresh");
    press_at(&mut harness, refresh.center());
    harness.run_steps(PASSES);
    assert_eq!(harness.state().1, 0);
    let mut delayed = Harness::builder()
        .with_size(vec2(900.0, 700.0))
        .with_step_dt(0.05)
        .build_ui_state(
            |ui, loading: &mut bool| {
                let _ = LoadingRegion::new("delayed")
                    .loading(*loading)
                    .delay(500)
                    .show(ui, |ui| ui.label("Rows"));
            },
            true,
        );
    delayed.run_steps(4);
    assert!(
        delayed.query_by_role(Role::Status).is_none(),
        "not within the delay"
    );
    *delayed.state_mut() = false;
    delayed.run_steps(20);
    assert!(delayed.query_by_role(Role::Status).is_none());
}

// RC-TOAST-2.1: the region is a landmark named by its label showing the five newest toasts, at
// most 400 px wide, 16 px from the bottom end of the screen.
#[test]
fn the_toast_region_shows_the_newest_five() {
    let queue = ToastQueue::new();
    for n in 1..=6 {
        let _ = queue.add(
            ToastContent::new(format!("Note {n}")),
            ToastOptions::default().timeout(0),
        );
    }
    let shown = queue;
    let mut harness = window(vec2(900.0, 700.0), move |ui| {
        let _ = ToastRegion::new(&shown).show(ui.ctx());
    });
    harness.run_steps(PASSES);
    harness.get_by_label("Notifications");
    // Piled, only the newest is whole; the pointer over the pile spreads it.
    harness
        .get_by_role_and_label(Role::Status, "Note 6")
        .hover();
    harness.run_steps(PASSES);
    let titles: Vec<String> = names_of(&harness, Role::Status);
    assert_eq!(titles.len(), 5, "{titles:?}");
    assert!(!titles.iter().any(|title| title == "Note 1"), "{titles:?}");
    let title = harness.rect_of(Role::Status, "Note 6");
    let newest = crate::drawing::painted_rects(&harness.output().shapes)
        .into_iter()
        .rev() // The card over its shadows.
        .map(|card| card.rect)
        .filter(|card| card.contains_rect(title) && card.width() > 100.0)
        .min_by(|a, b| a.area().total_cmp(&b.area()))
        .expect("the newest toast's card");
    assert!((newest.bottom() - (700.0 - 16.0)).abs() < 1.0, "{newest:?}");
    assert!((newest.width() - 400.0).abs() < 1.0, "{newest:?}");
    assert!(newest.right() <= 900.0 - 16.0 + 0.5, "{newest:?}");
    assert!(newest.left() >= 900.0 - 16.0 - 400.0 - 0.5, "{newest:?}");
}

/// The room a dialog's body had, shown open in a 1400 by 900 window with `build`.
fn dialog_body(build: fn(Dialog<'_>) -> Dialog<'_>) -> egui::Rect {
    let mut harness = window_of(
        vec2(1400.0, 900.0),
        (true, egui::Rect::NOTHING),
        move |ui, (open, body): &mut (bool, egui::Rect)| {
            let _ = build(Dialog::new("sized").title("Sized")).show(ui.ctx(), open, |ui, _| {
                *body =
                    egui::Rect::from_min_size(ui.max_rect().min, vec2(ui.available_width(), 1.0));
                ui.label("Body");
            });
        },
    );
    harness.run();
    harness.state().1
}

// RC-DIALOG-1.4: dialogs are 400, 560, 800 and 1120 px wide, or the screen less 16 px a side,
// centred; the body pads 16 px on each side.
/// Builds one dialog size case.
type DialogCase = fn(Dialog<'_>) -> Dialog<'_>;

#[test]
fn dialog_sizes() {
    let cases: [(DialogCase, f32); 5] = [
        (|dialog| dialog.size(DialogSize::Sm), 400.0),
        (|dialog| dialog, 560.0),
        (|dialog| dialog.size(DialogSize::Lg), 800.0),
        (|dialog| dialog.size(DialogSize::Xl), 1120.0),
        (|dialog| dialog.size(DialogSize::Full), 1400.0 - 32.0),
    ];
    for (build, width) in cases {
        let body = dialog_body(build);
        assert!(
            (body.width() - (width - 32.0)).abs() < 1.5,
            "{width} {body:?}"
        );
        assert!((body.center().x - 700.0).abs() < 1.5, "{width} {body:?}");
    }
}

// RC-DIALOG-8.3: a sheet stands against its edge at its width, or across the whole width on the
// top or bottom.
#[test]
fn sheets_stand_against_their_edge() {
    let right = dialog_body(|dialog| dialog.sheet(rusty_components::Edge::Right));
    assert!((1400.0 - 16.0 - right.right()).abs() < 1.5, "{right:?}");
    assert!((right.width() - (560.0 - 32.0)).abs() < 1.5, "{right:?}");
    let top = dialog_body(|dialog| dialog.sheet(rusty_components::Edge::Top));
    assert!((top.width() - (1400.0 - 32.0)).abs() < 1.5, "{top:?}");
}

/// The fill and border painted under a button.
fn fill_under<S>(harness: &Harness<'_, S>, label: &str) -> Option<(egui::Color32, egui::Color32)> {
    let button = harness.rect_of(Role::Button, label);
    rects(&harness.output().shapes)
        .filter(|rect| {
            rect.fill != egui::Color32::TRANSPARENT
                && (rect.rect.center() - button.center()).length() < 1.0
        })
        .map(|rect| (rect.fill, rect.stroke.color))
        .next_back()
}

// RC-DIALOG-4.3, RC-DIALOG-21.2: danger makes the primary action destructive; other tones keep
// it primary.
#[test]
fn danger_makes_the_action_destructive() {
    let fill = |tone: Tone| {
        let mut harness = harness(true, move |ui, open| {
            let _ = ConfirmDialog::new("remove", "Remove the file?")
                .tone(tone)
                .confirm_label("Remove")
                .show(ui.ctx(), open);
        });
        harness.run();
        let theme = rusty_components::Theme::of_ctx(&harness.ctx);
        (fill_under(&harness, "Remove"), theme)
    };
    let (danger, theme) = fill(Tone::Danger);
    assert_eq!(
        danger.map(|(_, border)| border),
        Some(theme.tokens.danger.color())
    );
    let (info, _) = fill(Tone::Info);
    assert_eq!(info.map(|(fill, _)| fill), Some(theme.accent()));
}

// RC-DISCLOSURE-1.4: the indicator sits before the title by default, so the title starts after
// it, or at the row's end, so the title starts at the trigger's padding.
#[test]
fn disclosure_indicator_sits_at_the_start_or_the_end() {
    use rusty_components::IndicatorPosition;
    for (position, inset) in [
        (IndicatorPosition::Start, 6.0 + 16.0 + 6.0),
        (IndicatorPosition::End, 6.0),
    ] {
        let harness = self::harness((), move |ui, ()| {
            Disclosure::new("details", "Details")
                .indicator_position(position)
                .show(ui, |ui| {
                    ui.label("Hidden text");
                });
        });
        let trigger = harness.rect_of(Role::Button, "Details");
        let left = assert_painted(&harness, "Details").left() - trigger.left();
        assert!(
            (left - inset).abs() < 1.0,
            "{position:?}: the title starts {left} px into the trigger"
        );
    }
}

// RC-DISCLOSURE-3.3: a disabled accordion disables every disclosure in it, which then ignore
// presses.
#[test]
fn disabled_accordion_disables_its_disclosures() {
    let mut harness = harness((), |ui, ()| {
        Accordion::new("faq").enabled(false).show(ui, |group| {
            group.item("one", "First", |ui| {
                ui.label("First answer");
            });
            group.item("two", "Second", |ui| {
                ui.label("Second answer");
            });
        });
    });
    for name in ["First", "Second"] {
        let trigger = harness.get_by_role_and_label(Role::Button, name);
        assert!(trigger.accesskit_node().is_disabled(), "{name} is enabled");
    }
    harness.click(Role::Button, "First").run();
    assert!(!harness.shows_label("First answer"));
}

// RC-DISCLOSURE-4.1: Tab moves through the triggers and the content of the expanded panels, in
// order.
#[test]
fn tab_runs_through_triggers_and_open_panels() {
    let mut harness = harness((), |ui, ()| {
        Accordion::new("faq")
            .allows_multiple_expanded(true)
            .default_expanded_keys(["one"])
            .show(ui, |group| {
                group.item("one", "First", |ui| {
                    ui.add(Button::new("Inside first"));
                });
                group.item("two", "Second", |ui| {
                    ui.add(Button::new("Inside second"));
                });
                group.item("three", "Third", |ui| {
                    ui.label("Third answer");
                });
            });
    });
    let mut order = Vec::new();
    for _ in 0..4 {
        harness.press(Key::Tab).run();
        order.extend(focused_label(&harness));
    }
    assert_eq!(order, ["First", "Inside first", "Second", "Third"]);
}

/// The drawer's painted panel: its raised fill, and the rounding of its corners.
fn drawer_panel(harness: &Harness<'_, bool>) -> Option<(egui::Rect, egui::CornerRadius)> {
    let raised = rusty_components::Theme::of_ctx(&harness.ctx).raised();
    rects(&harness.output().shapes)
        .find(|rect| rect.fill == raised)
        .map(|rect| (rect.rect, rect.corner_radius))
}

fn drawer_at(
    width: f32,
    edge: rusty_components::Edge,
    size: rusty_components::DrawerSize,
) -> Harness<'static, bool> {
    let mut harness = window_of(vec2(width, 700.0), true, move |ui, open| {
        Drawer::new("details")
            .title("Order details")
            .side(edge)
            .size(size)
            .show(ui.ctx(), open, |ui, _| {
                ui.label("Order body");
            });
    });
    harness.run();
    harness
}

// RC-DRAWER-1.2, RC-DRAWER-1.3: the drawer rests against the end (right) edge by default, or the
// one asked for; beside a side it is 320, 400 or 560 px wide, at most 48 px short of the screen,
// and against the top or bottom 30, 50 or 80 percent of the screen high, rounded away from its
// edge.
#[test]
fn drawer_edges_and_sizes() {
    use rusty_components::{DrawerSize, Edge};
    let close = |a: f32, b: f32| (a - b).abs() < 0.5;
    let found = |width, side, size| drawer_panel(&drawer_at(width, side, size));
    let right = found(900.0, Edge::End, DrawerSize::Md);
    assert!(
        right.is_some_and(|(rect, _)| close(rect.right(), 900.0) && close(rect.width(), 400.0)),
        "{right:?}"
    );
    for (size, width) in [(DrawerSize::Sm, 320.0), (DrawerSize::Lg, 560.0)] {
        let panel = found(900.0, Edge::Right, size);
        assert!(
            panel.is_some_and(|(rect, _)| close(rect.width(), width)),
            "{size:?}: {panel:?}"
        );
    }
    for side in [Edge::Start, Edge::Left] {
        let panel = found(900.0, side, DrawerSize::Md);
        assert!(
            panel.is_some_and(|(rect, corner)| close(rect.left(), 0.0)
                && close(rect.height(), 700.0)
                && corner == egui::CornerRadius::ZERO),
            "{side:?}: {panel:?}"
        );
    }
    let narrow = found(500.0, Edge::End, DrawerSize::Lg);
    assert!(
        narrow.is_some_and(|(rect, _)| close(rect.width(), 452.0)),
        "{narrow:?}"
    );
    for (size, share) in [
        (DrawerSize::Sm, 0.3),
        (DrawerSize::Md, 0.5),
        (DrawerSize::Lg, 0.8),
    ] {
        let top = found(900.0, Edge::Top, size);
        assert!(
            top.is_some_and(|(rect, corner)| close(rect.top(), 0.0)
                && close(rect.height(), 700.0 * share)
                && close(rect.width(), 900.0)
                && corner.nw == 0
                && corner.sw > 0
                && corner.se > 0),
            "top {size:?}: {top:?}"
        );
        let bottom = found(900.0, Edge::Bottom, size);
        assert!(
            bottom.is_some_and(|(rect, corner)| close(rect.bottom(), 700.0)
                && close(rect.height(), 700.0 * share)
                && corner.se == 0
                && corner.nw > 0
                && corner.ne > 0),
            "bottom {size:?}: {bottom:?}"
        );
    }
}

/// Where the content of a popover opened under a 200 px trigger lays out, and the trigger.
fn popover_content(build: fn(Popover) -> Popover) -> (egui::Rect, egui::Rect) {
    type Seen = Option<(egui::Rect, egui::Rect)>;
    let mut harness = harness(Seen::None, move |ui, seen: &mut Seen| {
        let trigger = ui.add_sized([200.0, 32.0], Button::new("Columns"));
        build(Popover::new("columns").label("Columns")).show(&trigger, |ui, _| {
            ui.label("A column list");
            *seen = Some((ui.max_rect(), trigger.rect));
        });
    });
    harness.click(Role::Button, "Columns").run();
    harness
        .state()
        .unwrap_or((egui::Rect::NOTHING, egui::Rect::NOTHING))
}

fn unchanged(popover: Popover) -> Popover {
    popover
}

fn matched(popover: Popover) -> Popover {
    popover.match_trigger_width(true)
}

fn flush(popover: Popover) -> Popover {
    popover.flush(true)
}

// RC-POPOVER-1.6: `match_trigger_width` makes the panel as wide as its trigger: its content then
// spans the trigger less the body's padding and the panel's 1 px border.
#[test]
fn popover_can_match_its_trigger_width() {
    let (content, trigger) = popover_content(matched);
    assert!(
        (content.width() + 24.0 + 2.0 - trigger.width()).abs() < 0.5,
        "content {content:?} under trigger {trigger:?}"
    );
    let (fitted, _) = popover_content(unchanged);
    assert!(
        (fitted.width() + 24.0 - trigger.width()).abs() > 10.0,
        "{fitted:?}"
    );
}

// RC-POPOVER-1.7: `flush` lays the content against the panel's border, without the body's 12 px
// padding: it starts 12 px higher and spans 24 px more of the same 320 px panel.
#[test]
fn flush_popover_drops_the_body_padding() {
    let (padded, _) = popover_content(unchanged);
    let (flush, _) = popover_content(flush);
    assert!(
        (flush.width() - padded.width() - 24.0).abs() < 0.5
            && (padded.top() - flush.top() - 12.0).abs() < 0.5,
        "padded {padded:?}, flush {flush:?}"
    );
}

/// The spotlight's ring: a 4 px stroke in the accent ink, as painted.
pub(super) fn spotlight_ring<S>(harness: &Harness<'_, S>) -> Option<egui::Rect> {
    let ink = rusty_components::Theme::of_ctx(&harness.ctx).accent_ink();
    rects(&harness.output().shapes)
        .find(|rect| (rect.stroke.width - 4.0).abs() < f32::EPSILON && rect.stroke.color == ink)
        .map(|rect| rect.rect)
}

/// The scrim's fills, as painted.
fn scrim_fills<S>(harness: &Harness<'_, S>) -> Vec<egui::Rect> {
    fills_in(
        harness,
        rusty_components::Theme::of_ctx(&harness.ctx)
            .tokens
            .scrim
            .color(),
    )
}

const SPOT: egui::Rect = egui::Rect {
    min: Pos2::new(300.0, 300.0),
    max: Pos2::new(400.0, 340.0),
};

fn one_step(step: TourStep) -> Harness<'static, (bool, usize)> {
    let mut harness = harness((true, 0_usize), move |ui, (open, index)| {
        let steps = [step.clone()];
        let _ = Tour::new("tour", &steps).show(ui.ctx(), open, index);
    });
    harness.run();
    harness
}

// RC-TOUR-1.1: a step has a title naming its dialog, its content, a target and a placement: a
// step above a rectangle sits over it, below it under it, and one without a target at the
// screen's centre.
#[test]
fn tour_steps_place_against_their_target() {
    let next = |harness: &Harness<'_, (bool, usize)>| harness.rect_of(Role::Button, "Finish");
    let above = one_step(
        TourStep::new("Above", "Over the box.")
            .target(TourTarget::Rect(SPOT))
            .placement(rusty_components::Placement::TOP),
    );
    let _ = above.get_by_role_and_label(Role::Dialog, "Above");
    assert!(above.shows_label("Over the box."));
    assert!(next(&above).bottom() < SPOT.top(), "{:?}", next(&above));
    let below = one_step(TourStep::new("Below", "Under the box.").target(TourTarget::Rect(SPOT)));
    assert!(next(&below).top() > SPOT.bottom(), "{:?}", next(&below));
    let centred = one_step(TourStep::new("Centred", "Nowhere in particular."));
    let content = assert_painted(&centred, "Nowhere in particular.");
    assert!(
        (content.center().x - 450.0).abs() < 160.0 && (content.center().y - 350.0).abs() < 120.0,
        "{content:?}"
    );
}

// RC-TOUR-1.3: the spotlight dims the screen but the target, ringed 4 px in the accent ink;
// without a target the whole screen dims.
#[test]
fn tour_spotlight_dims_around_its_target() {
    let spotted = one_step(TourStep::new("Box", "This box.").target(TourTarget::Rect(SPOT)));
    assert_eq!(spotlight_ring(&spotted), Some(SPOT.expand(2.0)));
    let fills = scrim_fills(&spotted);
    assert_eq!(fills.len(), 4, "{fills:?}");
    assert!(
        fills.iter().all(|fill| !fill.intersects(SPOT.shrink(0.5))),
        "the scrim covers the target"
    );
    let covered: f32 = fills.iter().map(egui::Rect::area).sum();
    assert!(
        (covered + SPOT.area() - 900.0 * 700.0).abs() < 1.0,
        "{covered}"
    );
    let plain = one_step(TourStep::new("Nothing", "No target."));
    assert_eq!(spotlight_ring(&plain), None);
    assert_eq!(
        scrim_fills(&plain),
        [egui::Rect::from_min_size(Pos2::ZERO, vec2(900.0, 700.0))]
    );
}

/// Every shape of the last pass, nested ones included, with the index of the top-level shape it
/// is part of: its place in paint order.
fn flat_shapes<S>(harness: &Harness<'_, S>) -> Vec<(usize, egui::Shape)> {
    fn walk(index: usize, shape: &egui::Shape, out: &mut Vec<(usize, egui::Shape)>) {
        if let egui::Shape::Vec(shapes) = shape {
            for shape in shapes {
                walk(index, shape, out);
            }
        } else {
            out.push((index, shape.clone()));
        }
    }
    let mut out = Vec::new();
    for (index, clipped) in harness.output().shapes.iter().enumerate() {
        walk(index, &clipped.shape, &mut out);
    }
    out
}

/// The loading card's frame: the raised fill with a 1 px border.
fn raised_frame<S>(harness: &Harness<'_, S>) -> Option<egui::Rect> {
    let theme = rusty_components::Theme::of_ctx(&harness.ctx);
    rects(&harness.output().shapes)
        .find(|rect| rect.fill == theme.raised() && (rect.stroke.width - 1.0).abs() < f32::EPSILON)
        .map(|rect| rect.rect)
}

// RC-LOADING-1.1: the card says "Loading" by default, is a raised card at most 400 px wide, border
// included, padded 16 px, and truncates its hint to one line.
#[test]
fn loading_card_defaults_and_hint() {
    let hint = "Reading every row of the sheet and checking each value against the rules";
    let harness = harness((), move |ui, ()| {
        ui.add(LoadingCard::new().hint(hint));
    });
    let _ = harness.get_by_role_and_label(Role::Status, "Loading");
    let frame = raised_frame(&harness).unwrap_or(egui::Rect::NOTHING);
    assert!((frame.width() - 400.0).abs() < 0.5, "{frame:?}");
    let title = assert_painted(&harness, "Loading");
    assert!(
        // The 16 px padding inside the 1 px border; the title's line sits within its row.
        (title.left() - frame.left() - 17.0).abs() < 0.5 && title.top() - frame.top() >= 17.0,
        "{title:?} in {frame:?}"
    );
    let rows = texts(&harness.output().shapes)
        .find(|text| text.galley.job.text == hint)
        .map(|text| text.galley.rows.len());
    assert_eq!(rows, Some(1), "the hint is not one line");
    let narrow = self::harness((), |ui, ()| {
        ui.set_max_width(300.0);
        ui.add(LoadingCard::new());
    });
    let frame = raised_frame(&narrow).unwrap_or(egui::Rect::NOTHING);
    assert!((frame.width() - 300.0).abs() < 0.5, "{frame:?}");
}

// RC-LOADING-2.3: a fullscreen overlay covers the whole window, above an open modal dialog.
#[test]
fn fullscreen_loading_covers_an_open_dialog() {
    let harness = spinning((), |ui, ()| {
        let mut open = true;
        let _ = Dialog::new("settings")
            .title("Settings")
            .show(ui.ctx(), &mut open, |ui, _| {
                ui.label("Dialog body");
            });
        let _ = LoadingRegion::new("everything")
            .loading(true)
            .fullscreen(true)
            .show(ui, |ui| ui.label("Page"));
    });
    let theme = rusty_components::Theme::of_ctx(&harness.ctx);
    let scrim = theme.canvas().gamma_multiply(theme.tokens.tint_solid);
    let shapes = flat_shapes(&harness);
    let cover = shapes.iter().find_map(|(index, shape)| {
        if let egui::Shape::Rect(rect) = shape
            && rect.fill == scrim
            && rect.rect == harness.ctx.content_rect()
        {
            Some(*index)
        } else {
            None
        }
    });
    // The dialog is blurred under the cover: its text is painted as faint copies, all before it.
    let dialog = shapes
        .iter()
        .filter_map(|(index, shape)| {
            if let egui::Shape::Text(text) = shape
                && text.galley.text() == "Dialog body"
            {
                Some(*index)
            } else {
                None
            }
        })
        .max();
    assert!(cover.is_some(), "no cover over the whole window");
    assert!(
        cover
            .zip(dialog)
            .is_some_and(|(cover, dialog)| cover > dialog),
        "the dialog paints over the cover: {cover:?}, {dialog:?}"
    );
}

// RC-DIALOG-6.1: Control+Enter runs the primary action from a control that plain Enter presses or
// opens, and leaves the control alone.
#[test]
fn control_enter_in_a_dialog_leaves_the_focused_control_alone() {
    use rusty_components::{DropdownMenu, PickerOption, SelectField};
    #[derive(Default)]
    struct Seen {
        ran: usize,
        pressed: usize,
        open: bool,
        value: Option<String>,
    }
    for (role, label) in [
        (Role::ComboBox, "Fruit"),
        (Role::Button, "More"),
        (Role::Button, "Note"),
        (Role::Button, "Cancel"),
    ] {
        let mut harness = page_of(Seen::default(), |ui, seen| {
            let response = Dialog::new("dialog")
                .title("New plan")
                .primary_action(DialogAction::new("Create"))
                .show(ui.ctx(), &mut true, |ui, _| {
                    let field = SelectField::single("Fruit", &mut seen.value)
                        .options([PickerOption::new("a", "Apple")])
                        .show(ui);
                    let menu = DropdownMenu::new("More").show(ui, |menu| {
                        menu.item("Open");
                    });
                    seen.open |= field.open || menu.1.is_some();
                    seen.pressed += usize::from(ui.add(Button::new("Note")).clicked());
                });
            seen.ran += usize::from(response.action == Some(DialogActionKind::Primary));
            seen.pressed += usize::from(response.closed.is_some());
        });
        harness.run_steps(PASSES);
        harness.focus(role, label).run_steps(2);
        harness
            .press_with(egui::Modifiers::COMMAND, Key::Enter)
            .run_steps(3);
        let seen = harness.state();
        assert_eq!(
            (seen.ran, seen.pressed, seen.open),
            (1, 0, false),
            "{label}"
        );
    }
}

// RC-TOAST-4.2, RC-FOCUS-3.2: Escape gives a toast's swipe up, however far it went; let go, the
// same swipe dismisses the toast.
#[test]
fn escape_gives_up_a_toasts_swipe() {
    for (escape, dismissed) in [(false, 1), (true, 0)] {
        let mut harness = toasts(&saved_toast().0);
        let from = toast_grip(&harness);
        let to = from + vec2(80.0, 0.0);
        for event in [
            Event::PointerMoved(from),
            primary(from, true),
            Event::PointerMoved(from + vec2(20.0, 0.0)),
            Event::PointerMoved(to),
        ] {
            harness.event(event);
            harness.run_steps(2);
        }
        if escape {
            harness.press(Key::Escape).run_steps(2);
        }
        harness.event(primary(to, false));
        harness.run_steps(PASSES);
        assert_eq!(harness.state().len(), dismissed, "escape: {escape}");
    }
}

// RC-DISCLOSURE-1.1, RC-DISCLOSURE-3.1: the page's spacing stays out of a disclosure and between
// the rows of an accordion, and inside a panel it is the page's.
#[test]
fn the_page_spacing_stays_out_of_a_disclosure() {
    let heights = |gap: f32| {
        let mut harness = window_of(
            egui::vec2(400.0, 500.0),
            0.0,
            move |ui, inside: &mut f32| {
                ui.spacing_mut().item_spacing.y = gap;
                rusty_components::Accordion::new("faq").show(ui, |group| {
                    for name in ["One", "Two", "Three"] {
                        group.item(name, name, |ui| {
                            ui.label("Text");
                        });
                    }
                });
                rusty_components::Disclosure::new("d", "Alone")
                    .default_expanded(true)
                    .show(ui, |ui| {
                        *inside = ui.spacing().item_spacing.y;
                        ui.label("Shown")
                    });
            },
        );
        harness.run();
        assert_eq!(*harness.state(), gap, "the content keeps the page's");
        let top = |name| {
            harness
                .get_by_role_and_label(Role::Button, name)
                .rect()
                .top()
        };
        let title = harness.get_by_role_and_label(Role::Button, "Alone").rect();
        let shown = crate::drawing::painted_text(&harness, "Shown").rect.top();
        [
            top("Two") - top("One"),
            top("Three") - top("Two"),
            shown - title.bottom(),
        ]
    };
    assert_eq!(heights(8.0), heights(0.0));
    assert_eq!(heights(20.0), heights(0.0));
}

// RC-FOCUS-3.2, RC-DRAWER-2.3: Escape during a swipe puts the drawer back, whether Escape closes it
// or not.
#[test]
fn escape_gives_up_a_drawers_swipe() {
    for escape_closes in [true, false] {
        let mut harness = window_of(
            egui::vec2(900.0, 600.0),
            true,
            move |ui, open: &mut bool| {
                let _ = rusty_components::Drawer::new("d")
                    .title("Filters")
                    .escape_dismiss_disabled(!escape_closes)
                    .show(ui.ctx(), open, |ui, _| ui.label("Body"));
            },
        );
        harness.run_steps(30);
        let label = crate::drawing::painted_text(&harness, "Body").rect;
        let start = egui::pos2(label.left() + 20.0, 400.0);
        harness.event(egui::Event::PointerMoved(start));
        harness.event(primary(start, true));
        harness.run_steps(2);
        for step in 1..=5 {
            harness.event(egui::Event::PointerMoved(
                start + egui::vec2(50.0 * step as f32, 0.0),
            ));
            harness.run_steps(1);
        }
        harness.press(Key::Escape).run_steps(20);
        assert!(*harness.state(), "it stays open");
        let back = crate::drawing::painted_text(&harness, "Body").rect;
        assert!(
            (back.left() - label.left()).abs() < 1.0,
            "{back:?} from {label:?}"
        );
        harness.event(primary(start, false));
        harness.run_steps(20);
        assert!(*harness.state(), "its release does nothing");
    }
}

// RC-TOUR-2.4: a tour the host closes starts over when it opens again.
#[test]
fn a_tour_the_host_closed_starts_over() {
    let steps = ["One", "Two"].map(|name| rusty_components::TourStep::new(name, "Text"));
    let mut harness = window_of(
        egui::vec2(600.0, 500.0),
        (true, 0),
        move |ui, (open, step): &mut (bool, usize)| {
            let _ = rusty_components::Tour::new("t", &steps).show(ui.ctx(), open, step);
        },
    );
    harness.run_steps(4);
    harness.click(Role::Button, "Next").run_steps(4);
    assert_eq!(harness.state().1, 1);
    harness.state_mut().0 = false;
    harness.run_steps(4);
    assert_eq!(harness.state().1, 0);
    // The step a host sets while the tour is closed is where it opens.
    harness.state_mut().1 = 1;
    harness.run_steps(2);
    harness.state_mut().0 = true;
    harness.run_steps(4);
    assert_eq!(*harness.state(), (true, 1));
}

// RC-LOADING-1.1: the title's row and the row of the step are as tall as their text.
#[test]
fn a_loading_cards_rows_are_as_tall_as_their_text() {
    let height = |step: bool| {
        let mut harness = harness((), move |ui, ()| {
            let card = LoadingCard::new().label("Importing").progress(0.42);
            ui.add(if step { card.step(2, 3) } else { card });
        });
        harness.run_steps(2);
        raised_frame(&harness).map_or(0.0, |frame| frame.height())
    };
    let (plain, stepped) = (height(false), height(true));
    // Padding and border 34, a title of 21, a gap of 8 and the bar.
    assert!((64.0..=70.0).contains(&plain), "{plain}");
    assert!(
        (22.0..=28.0).contains(&(stepped - plain)),
        "{stepped} {plain}"
    );
}

// RC-TOUR-3.1: skipping a tour is remembered like finishing it.
#[test]
fn a_skipped_tour_is_remembered() {
    let mut harness = harness((true, 0_usize), |ui, (open, step)| {
        let steps = [
            TourStep::new("First step", "Start here."),
            TourStep::new("Last step", "That is all."),
        ];
        let _ = Tour::new("skipped", &steps)
            .persist_key("skipped")
            .show(ui.ctx(), open, step);
    });
    assert!(!Tour::completed(&harness.ctx, "skipped"));
    harness.click(Role::Button, "Skip").run();
    assert!(!harness.state().0);
    assert!(Tour::completed(&harness.ctx, "skipped"));
}

// RC-HOVER-CARD-1.1: the pointer may move into the card, which stays while it is there.
#[test]
fn a_hover_card_stays_under_the_pointer() {
    let mut harness = hover_cards(true);
    rest_on(&harness, "Ana Lopez");
    harness.run_steps(14);
    let card = harness.rect_of_label("About Ana Lopez");
    harness.event(Event::PointerMoved(card.center()));
    harness.run_steps(20);
    harness.get_by_label("About Ana Lopez");
    harness.event(Event::PointerMoved(Pos2::new(890.0, 690.0)));
    harness.run_steps(8);
    assert!(!harness.shows_label("About Ana Lopez"));
}

// RC-DIALOG-4.3: an info, success or warning dialog draws its tone's glyph before the title,
// neutral and danger none; `icon` replaces the glyph or removes it.
#[test]
fn a_dialogs_tone_draws_its_glyph() {
    use rusty_components::Glyph;
    let cases = [
        (Tone::Neutral, None, None),
        (Tone::Info, None, Some(Glyph::InformationCircle)),
        (Tone::Success, None, Some(Glyph::CheckCircle)),
        (Tone::Warning, None, Some(Glyph::WarningTriangle)),
        (Tone::Danger, None, None),
        (Tone::Info, Some(None), None),
        (Tone::Info, Some(Some(Glyph::Users)), Some(Glyph::Users)),
    ];
    let mut plain = f32::NAN;
    for (tone, icon, drawn) in cases {
        let harness = harness(true, move |ui, open| {
            let mut dialog = Dialog::new("toned").title("Move the files?").tone(tone);
            if let Some(icon) = icon {
                dialog = dialog.icon(icon);
            }
            let _ = dialog.show(ui.ctx(), open, |ui, _| ui.label("Body"));
        });
        let theme = rusty_components::Theme::of_ctx(&harness.ctx);
        let title = assert_painted(&harness, "Move the files?");
        if tone == Tone::Neutral {
            plain = title.left();
        }
        let side = theme.tokens.icon_size_lg;
        let shift = if drawn.is_some() { side + 6.0 } else { 0.0 };
        let moved = title.left() - plain;
        assert!((moved - shift).abs() < 0.5, "{tone:?} {icon:?}: {moved}");
        let Some(glyph) = drawn else { continue };
        let color = tone.color(&theme);
        let area = egui::Rect::from_center_size(
            egui::pos2(plain + side / 2.0, title.center().y),
            egui::Vec2::splat(side + 4.0),
        );
        let mut shapes = harness.output().shapes.clone();
        shapes.retain(|clipped| area.contains_rect(clipped.shape.visual_bounding_rect()));
        super::drawing::assert_draws_glyph(
            &super::drawing::outline(&shapes, color),
            glyph,
            side,
            color,
            "the tone",
        );
    }
}

// RC-POPOVER-1.3: a popover without room under its trigger flips above it, unless
// `should_flip(false)`.
#[test]
fn a_popover_flips_only_when_it_may() {
    for flip in [true, false] {
        let mut harness = harness((), move |ui, ()| {
            ui.add_space(650.0);
            let trigger = ui.add(Button::new("Filters"));
            let _ = Popover::new("low")
                .title("Filter results")
                .should_flip(flip)
                .show(&trigger, |ui, _| {
                    ui.set_min_height(80.0);
                    ui.label("Columns");
                });
        });
        harness.click(Role::Button, "Filters").run_steps(PASSES);
        let trigger = harness.rect_of(Role::Button, "Filters");
        let panel = raised_frame(&harness).expect("the open panel");
        assert_eq!(
            panel.bottom() <= trigger.top(),
            flip,
            "{trigger:?} {panel:?}"
        );
    }
}

// RC-DIALOG-21.4: a press outside a confirmation cancels it only when the application allows it, in
// the terms a dialog uses.
#[test]
fn a_confirmation_takes_an_outside_press_when_allowed() {
    let confirmation = |refused: Option<bool>| {
        let mut harness = spinning(None::<ConfirmOutcome>, move |ui, outcome| {
            let mut dialog = ConfirmDialog::new("remove", "Remove the file?");
            if let Some(refused) = refused {
                dialog = dialog.outside_dismiss_disabled(refused);
            }
            let chosen = dialog.show(ui.ctx(), &mut true);
            *outcome = chosen.or(*outcome);
        });
        press_at(&mut harness, Pos2::new(4.0, 4.0));
        *harness.state()
    };
    assert_eq!(confirmation(None), None);
    assert_eq!(confirmation(Some(true)), None);
    assert_eq!(confirmation(Some(false)), Some(ConfirmOutcome::Cancel));
}

/// What a dialog that submits on Enter saw.
#[derive(Default)]
struct Naming {
    name: String,
    note: String,
    plain: String,
    fruit: Option<String>,
    count: Option<rusty_components::Decimal>,
    ran: usize,
    /// The name as the action ran.
    named: String,
    disabled: bool,
    off: bool,
    pressed: usize,
}

fn naming(ui: &mut egui::Ui, seen: &mut Naming) {
    use rusty_components::{
        Combobox, ComboboxField, NumberField, PickerOption, TextField, Textarea,
    };
    let response = Dialog::new("naming")
        .title("Save as")
        .show_close_button(true)
        .submit_on_enter(!seen.off)
        .primary_action(DialogAction::new("Save").enabled(!seen.disabled))
        .show(ui.ctx(), &mut true, |ui, _| {
            TextField::new("Name", &mut seen.name).show(ui);
            ui.add(Textarea::new(&mut seen.note).label("Note"));
            NumberField::new("Copies", &mut seen.count).show(ui);
            let plain = ui.text_edit_singleline(&mut seen.plain);
            plain.widget_info(|| egui::WidgetInfo::labeled(Role::TextInput, true, "Plain"));
            let fruits = [("a", "Apple"), ("p", "Pear")]
                .map(|(id, name)| PickerOption::new(id, name))
                .to_vec();
            let fruit = Combobox::single("fruit", &mut seen.fruit).default_items(fruits);
            ComboboxField::new("Fruit", fruit).show(ui);
            seen.pressed += usize::from(ui.add(Button::new("Browse")).clicked());
        });
    if response.action == Some(DialogActionKind::Primary) {
        seen.ran += 1;
        seen.named.clone_from(&seen.name);
    }
}

fn naming_dialog(seen: Naming) -> Harness<'static, Naming> {
    let mut harness = page_of(seen, naming);
    harness.run_steps(PASSES);
    harness
}

// RC-DIALOG-6.4, RC-DIALOG-3.1: the name can be typed at once, and Enter saves it; the field keeps
// focus, and the keys of one held Enter save once.
#[test]
fn enter_in_a_field_runs_the_primary_action() {
    let mut harness = naming_dialog(Naming::default());
    assert!(harness.has_focus(Role::TextInput, "Name"));
    harness.type_in(Role::TextInput, "Name", "Plan").run();
    harness.press(Key::Enter).run();
    assert_eq!(harness.state().ran, 1);
    assert_eq!(harness.state().named, "Plan");
    assert!(harness.has_focus(Role::TextInput, "Name"));
    for (role, label) in [(Role::SpinButton, "Copies"), (Role::TextInput, "Plain")] {
        let before = harness.state().ran;
        harness.focus(role, label).run();
        harness.press(Key::Enter).run();
        assert_eq!(harness.state().ran, before + 1, "{label}");
        assert!(harness.has_focus(role, label), "{label}");
    }
}

// RC-DIALOG-6.4: Enter does nothing by default, nor while the action cannot run.
#[test]
fn enter_in_a_field_needs_a_dialog_that_asks_and_an_action_that_can_run() {
    for (off, disabled) in [(true, false), (false, true)] {
        let mut harness = naming_dialog(Naming {
            disabled,
            off,
            ..Naming::default()
        });
        harness.focus(Role::TextInput, "Name").run();
        harness.press(Key::Enter).run();
        assert_eq!(harness.state().ran, 0, "off {off}, disabled {disabled}");
    }
}

// RC-DIALOG-6.4: Enter stays with a text of several lines, an open list, a button and an input
// method.
#[test]
fn enter_that_belongs_to_a_control_runs_no_action() {
    let mut harness = naming_dialog(Naming::default());
    harness.focus(Role::MultilineTextInput, "Note").run();
    harness.press(Key::Enter).run();
    assert_eq!(harness.state().note, "\n");
    harness.focus(Role::Button, "Browse").run();
    harness.press(Key::Enter).run();
    assert_eq!(harness.state().pressed, 1);
    harness.focus(Role::EditableComboBox, "Fruit").run();
    harness.type_in(Role::EditableComboBox, "Fruit", "pe").run();
    harness.press(Key::ArrowDown).run();
    harness.press(Key::Enter).run();
    assert_eq!(harness.state().fruit.as_deref(), Some("p"));
    assert_eq!(harness.state().ran, 0);

    for label in ["Name", "Plain"] {
        let before = harness.state().ran;
        harness.focus(Role::TextInput, label).run();
        harness.event(super::support::preedit("ka"));
        harness.run();
        harness.press(Key::Enter).run();
        assert_eq!(harness.state().ran, before, "{label} composes");
        harness.focus(Role::TextInput, label).run();
        harness.event(Event::Ime(egui::ImeEvent::Commit("ka".to_owned())));
        harness.run();
        harness.press(Key::Enter).run();
        assert_eq!(harness.state().ran, before + 1, "{label} is composed");
    }
}

// RC-POPOVER-2.6: a press beside a menu opened over the popover closes the menu and leaves the
// popover; the next press closes it.
#[test]
fn a_press_that_closes_a_menu_leaves_the_popover_under_it() {
    for non_modal in [false, true] {
        let mut harness = harness(None::<CloseReason>, move |ui, closed| {
            let trigger = ui.add(Button::new("Layers"));
            ui.add_space(400.0);
            let shown = Popover::new("layers")
                .label("Layers of the map")
                .non_modal(non_modal)
                .show(&trigger, |ui, _| {
                    let row = ui.add(Button::new("Rivers"));
                    rusty_components::context_menu(&row, |menu| {
                        menu.item("Show this only");
                    });
                });
            // A page that takes focus when it is pressed, as a map does.
            let map = ui.allocate_rect(
                Rect::from_center_size(egui::pos2(600.0, 600.0), egui::vec2(80.0, 80.0)),
                Sense::click(),
            );
            if map.clicked() {
                map.request_focus();
            }
            *closed = closed.or(shown.closed);
        });
        harness.click(Role::Button, "Layers").run();
        harness
            .get_by_role_and_label(Role::Button, "Rivers")
            .click_secondary();
        harness.run();
        assert!(harness.shows(Role::MenuItem, "Show this only"));
        let beside = egui::pos2(600.0, 600.0);
        click_at(&mut harness, beside);
        assert!(!harness.shows(Role::MenuItem, "Show this only"));
        assert!(harness.shows(Role::Dialog, "Layers of the map"));
        assert_eq!(*harness.state(), None);
        let focused = focused_label(&harness);
        assert!(
            matches!(focused.as_deref(), Some("Layers of the map" | "Rivers")),
            "{focused:?}"
        );
        click_at(&mut harness, beside);
        assert!(!harness.shows(Role::Dialog, "Layers of the map"));
        assert_eq!(*harness.state(), Some(CloseReason::Outside));
    }
}

/// Presses and releases the pointer at `at`.
fn click_at(harness: &mut Harness<'_, impl Sized>, at: Pos2) {
    harness.hover_at(at);
    harness.run();
    for pressed in [true, false] {
        harness.event(primary(at, pressed));
        harness.run();
    }
}

// --- Drafts -------------------------------------------------------------------------------------

#[derive(Default)]
struct Note {
    open: bool,
    text: String,
    closed: Option<CloseReason>,
    actions: Vec<DialogActionKind>,
    asked: Option<bool>,
}

const QUESTION: &str = "Discard what you typed?";

/// A dialog with a text, which holds a draft once something is typed.
fn note() -> Harness<'static, Note> {
    let mut harness = harness(Note::default(), |ui, note| {
        if ui.add(Button::new("Write")).clicked() {
            note.open = true;
        }
        if note.asked.is_some() {
            let holds = rusty_components::has_draft(ui.ctx());
            let asked = rusty_components::ask_about_draft(ui.ctx());
            assert_eq!(holds, asked, "both see the same draft");
            note.asked = Some(asked);
        }
        let shown = Dialog::new("note")
            .title("Write a note")
            .show_close_button(true)
            .draft(!note.text.is_empty())
            .primary_action(DialogAction::new("Add"))
            .show(ui.ctx(), &mut note.open, |ui, _| {
                rusty_components::TextField::new("Note", &mut note.text).show(ui);
            });
        note.closed = note.closed.or(shown.closed);
        note.actions.extend(shown.action);
    });
    harness.click(Role::Button, "Write").run();
    harness.focus(Role::TextInput, "Note").run();
    harness
}

// RC-DIALOG-9.1: without a draft the dialog closes at once.
#[test]
fn a_dialog_without_a_draft_closes_without_a_question() {
    let mut harness = note();
    harness.press(Key::Escape).run();
    assert!(!harness.shows(Role::Dialog, "Write a note"));
    assert!(!harness.shows(Role::AlertDialog, QUESTION));
    assert_eq!(harness.state().closed, Some(CloseReason::Escape));
}

// RC-DIALOG-9.1, RC-DIALOG-9.2: Escape, Cancel and the close button ask first, and the dialog then
// reports the way it was left; an answer that keeps the text goes back to it.
#[test]
fn a_draft_is_asked_about_before_it_is_lost() {
    for (way, reason) in [
        (None, CloseReason::Escape),
        (Some("Cancel"), CloseReason::CloseButton),
        (Some("Close"), CloseReason::CloseButton),
    ] {
        let leave = |harness: &mut Harness<'_, Note>| match way {
            None => harness.press(Key::Escape).run(),
            Some(button) => harness.click(Role::Button, button).run(),
        };
        let mut harness = note();
        harness
            .type_in(Role::TextInput, "Note", "Water the beds")
            .run();
        leave(&mut harness);
        assert!(harness.shows(Role::AlertDialog, QUESTION), "{way:?}");
        harness.press(Key::Escape).run();
        assert!(!harness.shows(Role::AlertDialog, QUESTION), "{way:?}");
        assert!(harness.shows(Role::Dialog, "Write a note"));
        assert_eq!(harness.state().text, "Water the beds");
        if way.is_none() {
            assert_eq!(focused_label(&harness).as_deref(), Some("Note"));
        }
        leave(&mut harness);
        harness.click(Role::Button, "Keep editing").run();
        assert!(harness.state().open);
        leave(&mut harness);
        harness.click(Role::Button, "Discard").run();
        assert!(!harness.shows(Role::Dialog, "Write a note"), "{way:?}");
        assert!(!harness.shows(Role::AlertDialog, QUESTION), "{way:?}");
        assert_eq!(harness.state().closed, Some(reason));
        assert_eq!(harness.state().actions, []);
    }
}

// RC-DIALOG-9.1: a press outside leaves a draft alone, and the primary action still works.
#[test]
fn a_press_outside_leaves_a_draft_alone() {
    let mut harness = note();
    harness
        .type_in(Role::TextInput, "Note", "Water the beds")
        .run();
    click_at(&mut harness, egui::pos2(5.0, 690.0));
    assert!(harness.shows(Role::Dialog, "Write a note"));
    assert!(!harness.shows(Role::AlertDialog, QUESTION));
    harness.click(Role::Button, "Add").run();
    assert_eq!(harness.state().actions, [DialogActionKind::Primary]);
}

// RC-DIALOG-9.3: a host that is about to close its window has the dialog ask.
#[test]
fn a_host_has_the_draft_asked_about() {
    let mut harness = note();
    let ask = |harness: &mut Harness<'_, Note>| {
        harness.state_mut().asked = Some(false);
        harness.step();
        harness.state_mut().asked.take()
    };
    assert_eq!(ask(&mut harness), Some(false));
    harness
        .type_in(Role::TextInput, "Note", "Water the beds")
        .run();
    assert_eq!(ask(&mut harness), Some(true));
    harness.run();
    assert!(harness.shows(Role::AlertDialog, QUESTION));
    harness.click(Role::Button, "Discard").run();
    assert!(!harness.state().open);
    assert_eq!(ask(&mut harness), Some(false));
}

// RC-OVERLAY-3.2, RC-MENU-1.3: a list opened in a dialog by a press and release in one frame lies over
// the dialog each time, so its options take the press.
#[test]
fn a_list_in_a_dialog_lies_over_it_each_time() {
    let mut harness = harness(
        (Some("a".to_owned()), 1),
        |ui, (value, kind): &mut (Option<String>, i32)| {
            Dialog::new("pick")
                .title("Pick")
                .show(ui.ctx(), &mut true, |ui, _| {
                    let options = [("a", "Apple"), ("b", "Pear")];
                    let options = options.map(|(id, name)| PickerOption::new(id, name));
                    SelectField::single("Fruit", value)
                        .options(options)
                        .show(ui);
                    let kinds = [(1, "Early"), (2, "Late")];
                    ui.add(rusty_components::Select::new(kind, kinds).label("Kind"));
                    ui.add_space(160.0);
                });
        },
    );
    harness.run();
    let click = |harness: &mut Harness<'_, _>, role: Role, name: &str| {
        let at = harness.rect_of(role, name).center();
        harness.event(Event::PointerMoved(at));
        harness.run();
        // Both in one frame: `event` would show a frame after each.
        let press = [primary(at, true), primary(at, false)];
        harness.input_mut().events.extend(press);
        harness.run();
    };
    for (fruit, id) in [("Pear", "b"), ("Apple", "a"), ("Pear", "b")] {
        // Closed by its field, whose press lifts the dialog, and opened again.
        for _ in 0..3 {
            click(&mut harness, Role::ComboBox, "Fruit");
        }
        click(&mut harness, Role::ListBoxOption, fruit);
        assert_eq!(harness.state().0.as_deref(), Some(id));
    }
    for (kind, id) in [("Late", 2), ("Early", 1), ("Late", 2)] {
        // Closed by its field, whose press lifts the dialog, and opened again.
        for _ in 0..3 {
            click(&mut harness, Role::ComboBox, "Kind");
        }
        click(&mut harness, Role::ListBoxOption, kind);
        assert_eq!(harness.state().1, id);
    }
}

// RC-DIALOG-9.3: after its question the host learns whether the draft was kept or discarded.
#[test]
fn the_host_learns_how_its_question_about_a_draft_ended() {
    for (answer, kept) in [("Keep editing", true), ("Discard", false)] {
        let mut harness = note();
        harness
            .type_in(Role::TextInput, "Note", "Water the beds")
            .run();
        harness.state_mut().asked = Some(false);
        harness.step();
        harness.state_mut().asked = None;
        harness.run();
        assert!(harness.shows(Role::AlertDialog, QUESTION));
        assert!(rusty_components::is_draft_asked_about(&harness.ctx));
        harness.click(Role::Button, answer).run();
        assert!(!rusty_components::is_draft_asked_about(&harness.ctx));
        assert_eq!(rusty_components::has_draft(&harness.ctx), kept, "{answer}");
    }
}

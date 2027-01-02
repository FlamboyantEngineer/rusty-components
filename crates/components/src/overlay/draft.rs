//! The question a dialog asks before what was typed in it is lost (RC-DIALOG-9).

use egui::{Context, Id};

use super::{
    CloseReason,
    dialog::{ConfirmDialog, ConfirmOutcome},
};
use crate::common::memory;
use crate::{Tone, strings};

/// The dialog that holds a draft, and the pass that showed it last.
#[derive(Clone, Copy, Debug)]
struct Open {
    dialog: Id,
    pass: u64,
}

/// The question of one dialog: why the dialog would have closed, and the pass that showed it last.
#[derive(Clone, Copy, Debug)]
struct Asking {
    reason: CloseReason,
    pass: u64,
}

/// The pass that last showed the question of a draft.
#[derive(Clone, Copy, Debug)]
struct Shown(u64);

fn shown_id() -> Id {
    Id::unique("rusty-components/draft-question")
}

fn open_id() -> Id {
    Id::unique("rusty-components/open-draft")
}

fn asking_id(dialog: Id) -> Id {
    dialog.with("discard-draft")
}

/// Has an open dialog that holds a draft ([`Dialog::draft`](crate::Dialog::draft)) ask whether to
/// discard it, for a host about to close the window under it (RC-DIALOG-9.3). Returns whether
/// there is one: the host then keeps the window until the question is answered
/// ([`is_draft_asked_about`]).
pub fn ask_about_draft(ctx: &Context) -> bool {
    let open = open_draft(ctx);
    if let Some(open) = open {
        ask(ctx, open.dialog, CloseReason::CloseButton);
        note_question(ctx);
    }
    open.is_some()
}

/// Whether the question of a dialog that holds a draft waits for its answer (RC-DIALOG-9.3). For a
/// host that asked with [`ask_about_draft`]: once this is false, [`has_draft`] tells whether the
/// reader kept the draft, or discarded it, so that the host can go on.
pub fn is_draft_asked_about(ctx: &Context) -> bool {
    let pass = ctx.cumulative_pass_nr();
    memory::load::<Shown>(ctx, shown_id()).is_some_and(|Shown(at)| at + 1 >= pass)
}

/// Notes that the question of a draft shows this pass.
pub(crate) fn note_question(ctx: &Context) {
    memory::store(ctx, shown_id(), Shown(ctx.cumulative_pass_nr()));
}

/// Notes that the draft of the open dialog was discarded: it holds none from now on.
pub(crate) fn note_discarded(ctx: &Context) {
    ctx.data_mut(|data| {
        data.remove::<Open>(open_id());
        data.remove::<Shown>(shown_id());
    });
}

/// Whether an open dialog holds a draft, for a host that closes its window while it is not drawn
/// and has to show it again first (RC-DIALOG-9.3).
pub fn has_draft(ctx: &Context) -> bool {
    open_draft(ctx).is_some()
}

fn open_draft(ctx: &Context) -> Option<Open> {
    let pass = ctx.cumulative_pass_nr();
    memory::load::<Open>(ctx, open_id()).filter(|open| open.pass + 1 >= pass)
}

/// Notes that `dialog` shows with a draft this pass.
pub(crate) fn hold(ctx: &Context, dialog: Id) {
    let pass = ctx.cumulative_pass_nr();
    memory::store(ctx, open_id(), Open { dialog, pass });
}

/// Starts the question of `dialog`, which would have closed for `reason`.
pub(super) fn ask(ctx: &Context, dialog: Id, reason: CloseReason) {
    let pass = ctx.cumulative_pass_nr();
    memory::store(ctx, asking_id(dialog), Asking { reason, pass });
    ctx.request_repaint();
}

/// Whether a host asked about the draft of `dialog` since the last pass ([`ask_about_draft`]), for a
/// dialog that asks in its own words: it takes the question over.
pub(crate) fn take_asked(ctx: &Context, dialog: Id) -> bool {
    let pass = ctx.cumulative_pass_nr();
    let asked = memory::load::<Asking>(ctx, asking_id(dialog));
    if asked.is_some() {
        ctx.data_mut(|data| data.remove::<Asking>(asking_id(dialog)));
    }
    asked.is_some_and(|asked| asked.pass + 1 >= pass)
}

/// Shows the question of `dialog` over it while it is asked; returns why the dialog closes once
/// the reader discards the draft.
pub(super) fn answer(ctx: &Context, dialog: Id) -> Option<CloseReason> {
    let id = asking_id(dialog);
    let pass = ctx.cumulative_pass_nr();
    // A question that the last pass did not show belongs to an earlier opening.
    let asking = memory::load::<Asking>(ctx, id).filter(|asking| asking.pass + 1 >= pass)?;
    let mut open = true;
    let outcome = ConfirmDialog::new(id, strings::DISCARD_DRAFT)
        .message(strings::DISCARD_DRAFT_MESSAGE)
        .tone(Tone::Danger)
        .confirm_label(strings::DISCARD)
        .cancel_label(Some(strings::KEEP_EDITING))
        .show(ctx, &mut open);
    match outcome {
        None => {
            memory::store(ctx, id, Asking { pass, ..asking });
            note_question(ctx);
            None
        }
        Some(ConfirmOutcome::Cancel | ConfirmOutcome::Secondary) => {
            ctx.data_mut(|data| data.remove::<Asking>(id));
            None
        }
        Some(ConfirmOutcome::Confirm) => {
            ctx.data_mut(|data| data.remove::<Asking>(id));
            note_discarded(ctx);
            Some(asking.reason)
        }
    }
}

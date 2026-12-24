//! Unsaved changes guard: one confirmation before leaving dirty editors
//! (`specs/UNSAVED-CHANGES-GUARD.md`).

use crate::strings;
use egui::{Context, Id, ViewportCommand};
use rusty_theme::Theme;

use super::dialog::{ConfirmDialog, ConfirmOutcome};
use crate::Tone;

/// One editor's registration with a guard (`useUnsavedChanges`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UnsavedEditor {
    /// Whether it holds unsaved changes.
    pub dirty: bool,
    /// Its name in the confirmation's list; left out when `None`.
    pub label: Option<String>,
    /// Whether it can save (`onSave`); Save is offered only when every dirty editor can.
    pub can_save: bool,
}

impl UnsavedEditor {
    /// An editor, dirty or clean, named `label`, that can save.
    pub fn new(dirty: bool, label: impl Into<String>) -> Self {
        Self {
            dirty,
            label: Some(label.into()),
            can_save: true,
        }
    }

    /// Whether it can save.
    #[must_use]
    pub fn can_save(mut self, can_save: bool) -> Self {
        self.can_save = can_save;
        self
    }
}

/// What the reader decided about leaving.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LeaveDecision {
    /// Stay: nothing changes (RC-UNSAVED-2.5).
    Stay,
    /// Discard these editors' changes, then leave (RC-UNSAVED-2.4).
    Discard(Vec<String>),
    /// Save these editors, then call [`UnsavedChangesGuard::finish_save`]; the question stays
    /// open, pending, until then or until the reader stays (RC-UNSAVED-2.3).
    Save(Vec<String>),
    /// The save finished: leave.
    Leave,
}

/// The answer of [`UnsavedChangesGuard::confirm_leave`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LeaveCheck {
    /// Nothing is dirty: leave at once (RC-UNSAVED-2.1).
    Clean,
    /// The guard asks the reader; [`UnsavedChangesGuard::show`] reports the decision.
    Asking,
}

#[derive(Clone, Debug, Default)]
struct State {
    editors: Vec<(String, UnsavedEditor, u64)>,
    question: Option<Question>,
    /// The last pass the guard let the window close in, or saw the request that followed.
    let_go: Option<u64>,
}

/// How many passes after the guard's own `Close` the request it causes may take to arrive.
const CLOSING: u64 = 3;

#[derive(Clone, Debug)]
struct Question {
    covered: Vec<(String, UnsavedEditor)>,
    saving: bool,
    error: Option<String>,
    /// The save finished: the next pass leaves.
    saved: bool,
    from_window: bool,
}

/// Protects unsaved edits: editors register each pass; code that leaves asks
/// [`Self::confirm_leave`], which goes on at once while nothing is dirty and otherwise asks the
/// reader to save, discard or stay. While anything is dirty, closing the window asks too
/// (RC-UNSAVED-1).
#[derive(Clone, Debug)]
pub struct UnsavedChangesGuard {
    id: Id,
    title: String,
    message: Option<String>,
    confirm_close: bool,
}

impl UnsavedChangesGuard {
    /// A guard keyed by `id_salt`.
    pub fn new(id_salt: impl std::hash::Hash + std::fmt::Debug) -> Self {
        Self {
            id: Id::unique(id_salt).with("unsaved-changes-guard"),
            title: strings::UNSAVED_CHANGES.to_owned(),
            message: None,
            confirm_close: true,
        }
    }

    /// The question's title ("Unsaved changes").
    #[must_use]
    pub fn title(mut self, title: impl Into<String>) -> Self {
        self.title = title.into();
        self
    }

    /// The question's message; by default it asks to save, or to discard when Save is not offered.
    #[must_use]
    pub fn message(mut self, message: impl Into<String>) -> Self {
        self.message = Some(message.into());
        self
    }

    /// Whether closing the window asks while anything is dirty (on by default,
    /// `shouldConfirmUnload`, RC-UNSAVED-1.3).
    #[must_use]
    pub fn confirm_close(mut self, confirm: bool) -> Self {
        self.confirm_close = confirm;
        self
    }

    fn state(&self, ctx: &Context) -> State {
        ctx.data(|data| data.get_temp::<State>(self.id))
            .unwrap_or_default()
    }

    /// Forgets the question dialog's opening once the guard closed it itself.
    fn forget_dialog(&self, ctx: &Context) {
        super::dialog::Dialog::new(self.id.with("dialog")).show(ctx, &mut false, |_, _| ());
    }

    fn store(&self, ctx: &Context, state: State) {
        ctx.data_mut(|data| data.insert_temp(self.id, state));
    }

    /// Registers the editor `key` for this pass, replacing its last registration
    /// (RC-UNSAVED-1.1). An editor that stops registering leaves the guard.
    pub fn register(&self, ctx: &Context, key: impl Into<String>, editor: UnsavedEditor) {
        let key = key.into();
        let pass = ctx.cumulative_pass_nr();
        ctx.data_mut(|data| {
            let editors = &mut data.get_temp_mut_or_default::<State>(self.id).editors;
            editors.retain(|(seen, _, at)| *seen != key && *at + 1 >= pass);
            editors.push((key, editor, pass));
        });
    }

    fn dirty(&self, ctx: &Context) -> Vec<(String, UnsavedEditor)> {
        let pass = ctx.cumulative_pass_nr();
        self.state(ctx)
            .editors
            .into_iter()
            .filter(|(_, editor, seen)| editor.dirty && *seen + 1 >= pass)
            .map(|(key, editor, _)| (key, editor))
            .collect()
    }

    /// Whether any registered editor is dirty (RC-UNSAVED-1.2).
    pub fn is_dirty(&self, ctx: &Context) -> bool {
        !self.dirty(ctx).is_empty()
    }

    /// Asks before leaving: [`LeaveCheck::Clean`] at once while nothing is dirty, otherwise opens
    /// the question, replacing one already open (RC-UNSAVED-2.6).
    pub fn confirm_leave(&self, ctx: &Context) -> LeaveCheck {
        self.ask(ctx, false)
    }

    fn ask(&self, ctx: &Context, from_window: bool) -> LeaveCheck {
        let covered = self.dirty(ctx);
        if covered.is_empty() {
            return LeaveCheck::Clean;
        }
        let mut state = self.state(ctx);
        // A running save is not asked about twice: the window closes once it is done
        // (RC-UNSAVED-2.6).
        if let Some(question) = &mut state.question
            && (question.saving || question.saved)
        {
            question.from_window |= from_window;
            self.store(ctx, state);
            return LeaveCheck::Asking;
        }
        state.question = Some(Question {
            covered,
            saving: false,
            error: None,
            saved: false,
            from_window,
        });
        self.store(ctx, state);
        LeaveCheck::Asking
    }

    /// Ends a save the guard reported with [`LeaveDecision::Save`]: `Ok` closes the question and
    /// the next [`Self::show`] reports [`LeaveDecision::Leave`]; `Err` keeps it open with the
    /// error in its footer. It does nothing once the reader chose to stay instead of waiting
    /// (RC-UNSAVED-2.5).
    pub fn finish_save(&self, ctx: &Context, result: Result<(), String>) {
        let mut state = self.state(ctx);
        if let Some(question) = state.question.as_mut().filter(|asked| asked.saving) {
            question.saving = false;
            match result {
                Ok(()) => question.saved = true,
                Err(error) => question.error = Some(error),
            }
        }
        self.store(ctx, state);
    }

    /// Whether the close request of this pass answers the guard's own `Close` (RC-UNSAVED-1.4).
    fn closing(&self, ctx: &Context) -> bool {
        let pass = ctx.cumulative_pass_nr();
        let mut state = self.state(ctx);
        let closing = state.let_go.is_some_and(|at| pass <= at + CLOSING);
        if closing {
            state.let_go = Some(pass);
            self.store(ctx, state);
        }
        closing
    }

    /// Draws the question while it is open, and asks when the window is about to close with
    /// dirty editors. Returns the reader's decision the pass they make it.
    pub fn show(&self, ctx: &Context) -> Option<LeaveDecision> {
        if self.confirm_close
            && ctx.input(|input| input.viewport().close_requested())
            && self.is_dirty(ctx)
            && !self.closing(ctx)
        {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.ask(ctx, true);
        }
        let mut state = self.state(ctx);
        let question = state.question.clone()?;
        // A save that finished: leave.
        if question.saved {
            state.question = None;
            if question.from_window {
                state.let_go = Some(ctx.cumulative_pass_nr());
            }
            self.store(ctx, state);
            self.forget_dialog(ctx);
            if question.from_window {
                ctx.send_viewport_cmd(ViewportCommand::Close);
            }
            return Some(LeaveDecision::Leave);
        }
        let can_save = question.covered.iter().all(|(_, editor)| editor.can_save);
        let labels: Vec<String> = question
            .covered
            .iter()
            .filter_map(|(_, editor)| editor.label.clone())
            .collect();
        let message = self.message.clone().unwrap_or_else(|| {
            if can_save {
                "Do you want to save your changes before leaving?".to_owned()
            } else {
                "Do you want to discard your changes and leave?".to_owned()
            }
        });
        let mut open = true;
        let mut dialog = ConfirmDialog::new(self.id.with("dialog"), self.title.clone())
            .message(message)
            .cancel_label(Some(strings::STAY))
            .error(question.error.clone())
            .pending(question.saving);
        dialog = if can_save {
            dialog
                .confirm_label(strings::SAVE)
                .secondary_action_label(strings::DISCARD)
        } else {
            dialog.confirm_label(strings::DISCARD).tone(Tone::Danger)
        };
        if !labels.is_empty() {
            dialog = dialog.content(move |ui| {
                let theme = Theme::of(ui);
                for label in &labels {
                    ui.label(
                        egui::RichText::new(format!("• {label}"))
                            .font(theme.font(theme.tokens.font_size, rusty_theme::Weight::Regular))
                            .color(theme.text()),
                    );
                }
            });
        }
        let outcome = dialog.show(ctx, &mut open);
        let keys: Vec<String> = question
            .covered
            .iter()
            .map(|(key, _)| key.clone())
            .collect();
        let decision = match outcome {
            Some(ConfirmOutcome::Confirm) if can_save => {
                if let Some(question) = &mut state.question {
                    question.saving = true;
                    question.error = None;
                }
                Some(LeaveDecision::Save(keys))
            }
            Some(ConfirmOutcome::Confirm | ConfirmOutcome::Secondary) => {
                state.question = None;
                self.forget_dialog(ctx);
                if question.from_window {
                    state.let_go = Some(ctx.cumulative_pass_nr());
                    ctx.send_viewport_cmd(ViewportCommand::Close);
                }
                Some(LeaveDecision::Discard(keys))
            }
            Some(ConfirmOutcome::Cancel) => {
                state.question = None;
                Some(LeaveDecision::Stay)
            }
            None => None,
        };
        self.store(ctx, state);
        decision
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // RC-UNSAVED-1.1: an editor that stops registering leaves the guard's memory too, so a page
    // that keys its editors by ever new rows keeps only those it draws.
    #[test]
    fn the_guard_forgets_editors_that_stopped_registering() {
        let ctx = Context::default();
        let guard = UnsavedChangesGuard::new("guard");
        for row in 0..50 {
            let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
                guard.register(ui.ctx(), "page", UnsavedEditor::new(false, "Page"));
                let key = format!("row {row}");
                guard.register(ui.ctx(), key, UnsavedEditor::new(true, "Row"));
            });
            output.textures_delta.clear();
        }
        let kept = guard.state(&ctx).editors.len();
        assert!(kept <= 3, "it keeps {kept} editors");
        assert!(guard.is_dirty(&ctx));
    }
}

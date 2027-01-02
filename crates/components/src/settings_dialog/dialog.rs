//! The settings view in a dialog, applying changes at once or on Save (RC-SETTINGS-DIALOG-4).

use egui::{Context, Id, Response, Ui};

use super::model::{SettingsItem, SettingsSection};
use super::view::{PageFn, SettingsPage, SettingsView, SettingsViewState};
use crate::{
    BodyLayout, ConfirmDialog, ConfirmOutcome, Dialog, DialogAction, DialogActionKind, DialogSize,
    Tone, strings,
};
use crate::{
    common::setters,
    overlay::{draft, take_escape},
};

/// `.ui-settings-dialog .ui-dialog__panel { height: min(40rem, 85vh) }`.
const PANEL_HEIGHT: f32 = 640.0;
/// The share of the viewport's height the panel takes at most.
const PANEL_VIEWPORT_SHARE: f32 = 0.85;

/// When a settings dialog passes changes on (`applyMode`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum SettingsApplyMode {
    /// Every change reaches the values at once; the dialog has a close button and no footer.
    #[default]
    Immediate,
    /// The controls edit a draft that Save writes to the values; Cancel and Escape ask before
    /// dropping a changed draft.
    Save,
}

/// What a settings dialog keeps between frames: whether it is open, its view and its draft.
#[derive(Clone, Debug)]
pub struct SettingsDialogState<V> {
    /// Whether the dialog shows: the host opens it, as from a menu item or a button.
    pub open: bool,
    /// The view's current section, query and tree.
    pub view: SettingsViewState,
    draft: Option<V>,
    asking: bool,
}

/// Why a Save was refused: the section whose page shows the message, and the message
/// (RC-SETTINGS-DIALOG-4.3).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SettingsError {
    /// The section the refused value belongs to.
    pub section: String,
    /// What the reader reads on its page.
    pub message: String,
}

impl SettingsError {
    /// A refusal shown on `section`'s page.
    pub fn new(section: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            section: section.into(),
            message: message.into(),
        }
    }
}

/// Checks a save mode dialog's draft when Save is pressed: `Err` keeps the dialog open.
type Validate<'a, V> = Box<dyn FnMut(&mut V) -> Result<(), SettingsError> + 'a>;

impl<V> Default for SettingsDialogState<V> {
    fn default() -> Self {
        Self {
            open: false,
            view: SettingsViewState::default(),
            draft: None,
            asking: false,
        }
    }
}

impl<V> SettingsDialogState<V> {
    /// The draft a save mode dialog edits while open.
    pub fn draft(&self) -> Option<&V> {
        self.draft.as_ref()
    }

    /// Whether the unsaved changes question shows.
    pub fn asking(&self) -> bool {
        self.asking
    }

    /// The refusal the last Save met, which its section's page shows.
    pub fn refusal(&self) -> Option<&SettingsError> {
        self.view.refusal.as_ref().map(|refusal| &refusal.error)
    }
}

/// What [`SettingsDialog::show`] reports.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SettingsDialogResponse {
    /// The setting whose control reported a change this frame.
    pub changed: Option<String>,
    /// Save wrote the draft to the values this frame.
    pub saved: bool,
    /// [`SettingsDialog::validate`] refused this frame's Save: the dialog stays open with its
    /// draft.
    pub refused: Option<SettingsError>,
    /// The dialog closed this frame.
    pub closed: bool,
}

/// A settings view in a dialog (`SettingsDialog`, RC-SETTINGS-DIALOG-4).
#[must_use = "show it with `.show(ctx, &mut state, &mut values, control)`"]
pub struct SettingsDialog<'a, V> {
    id: Id,
    sections: &'a [SettingsSection],
    title: Option<String>,
    size: DialogSize,
    apply_mode: SettingsApplyMode,
    validate: Option<Validate<'a, V>>,
}

impl<'a, V: Clone + PartialEq> SettingsDialog<'a, V> {
    /// A dialog keyed by `id_salt` of `sections`.
    pub fn new(
        id_salt: impl std::hash::Hash + std::fmt::Debug,
        sections: &'a [SettingsSection],
    ) -> Self {
        Self {
            id: Id::unique(id_salt),
            sections,
            title: None,
            size: DialogSize::Xl,
            apply_mode: SettingsApplyMode::Immediate,
            validate: None,
        }
    }

    setters! {
        /// Checks the draft when Save is pressed in save mode, and may tidy it. An `Err` keeps the
        /// dialog open with the draft, opens the error's section and shows its message there, and
        /// [`SettingsDialogResponse::saved`] stays false (RC-SETTINGS-DIALOG-4.3). Without it, Save
        /// always writes the draft.
        validate(validate: impl FnMut(&mut V) -> Result<(), SettingsError> + 'a) =
            Some(Box::new(validate));
        /// The title; "Settings" by default.
        title(title: impl Into<String>) = Some(title.into());
        /// The dialog's width; `Xl` by default.
        size(size: DialogSize) = size;
        /// When changes reach the values; at once by default.
        apply_mode(mode: SettingsApplyMode) = mode;
    }

    /// Shows the dialog while `state.open`, `control` drawing each setting's control.
    pub fn show(
        self,
        ctx: &Context,
        state: &mut SettingsDialogState<V>,
        values: &mut V,
        mut control: impl FnMut(&mut Ui, &SettingsItem, &mut V) -> Response,
    ) -> SettingsDialogResponse {
        self.show_dyn(ctx, state, values, &mut control, None)
    }

    /// [`SettingsDialog::show`], with `page` drawing the custom pages
    /// ([`SettingsView::show_with_pages`]).
    pub fn show_with_pages(
        self,
        ctx: &Context,
        state: &mut SettingsDialogState<V>,
        values: &mut V,
        mut control: impl FnMut(&mut Ui, &SettingsItem, &mut V) -> Response,
        mut page: impl FnMut(&mut SettingsPage<'_, '_, V>),
    ) -> SettingsDialogResponse {
        self.show_dyn(ctx, state, values, &mut control, Some(&mut page))
    }

    fn show_dyn(
        mut self,
        ctx: &Context,
        state: &mut SettingsDialogState<V>,
        values: &mut V,
        control: &mut dyn FnMut(&mut Ui, &SettingsItem, &mut V) -> Response,
        page: Option<PageFn<'_, V>>,
    ) -> SettingsDialogResponse {
        let mut result = SettingsDialogResponse::default();
        if !state.open {
            state.draft = None;
            state.asking = false;
            state.view.leave();
            return result;
        }
        let save = self.apply_mode == SettingsApplyMode::Save;
        if save && state.draft.is_none() {
            // A draft of the values each time the dialog opens (RC-SETTINGS-DIALOG-4.2).
            state.draft = Some(values.clone());
        }
        let dirty = save && state.draft.as_ref().is_some_and(|draft| draft != values);
        let title = self
            .title
            .clone()
            .unwrap_or_else(|| strings::SETTINGS.to_owned());
        let height = PANEL_HEIGHT.min(ctx.content_rect().height() * PANEL_VIEWPORT_SHARE);
        let mut dialog = Dialog::new(self.id)
            .title(title.clone())
            .size(self.size)
            .body_layout(BodyLayout::Column)
            .fill_body(height)
            .outside_dismiss_disabled(dirty)
            .escape_dismiss_disabled(dirty)
            .cancel_closes(!dirty);
        let dialog_id = dialog.id();
        dialog = if save {
            dialog.primary_action(DialogAction::new(strings::SAVE).enabled(dirty))
        } else {
            dialog.show_close_button(true).cancel_action(None)
        };
        if dirty {
            // A host about to close the window asks the dialog's own question (RC-DIALOG-9.3).
            draft::hold(ctx, dialog_id);
            state.asking |= draft::take_asked(ctx, dialog_id);
        }
        let sections = self.sections;
        let view_id = self.id.with("view");
        // The draft a refusal speaks of, only while one shows: a custom page reports no change.
        let refused = state.view.refusal.is_some().then(|| state.draft.clone());
        let shown = dialog.show(ctx, &mut state.open, |ui, _| {
            let target = match state.draft.as_mut() {
                Some(draft) if save => draft,
                _ => &mut *values,
            };
            let view = SettingsView::new(view_id, sections)
                .label(title)
                .height(ui.available_height());
            let response = match page {
                Some(page) => {
                    view.show_with_pages(ui, &mut state.view, target, &mut *control, page)
                }
                None => view.show(ui, &mut state.view, target, &mut *control),
            };
            response.changed
        });
        result.changed = shown.inner.flatten();
        if result.changed.is_some() || refused.is_some_and(|refused| refused != state.draft) {
            // The reader is changing what was refused.
            state.view.refusal = None;
        }
        if save && shown.action == Some(DialogActionKind::Primary) {
            let checked = match (state.draft.as_mut(), self.validate.as_mut()) {
                (Some(draft), Some(validate)) => validate(draft),
                (Some(_) | None, None) | (None, Some(_)) => Ok(()),
            };
            match checked {
                Ok(()) => {
                    if let Some(draft) = state.draft.take() {
                        *values = draft;
                        result.saved = true;
                    }
                    state.open = false;
                }
                // The dialog stays with its draft, on the page of what was refused.
                Err(refusal) => {
                    state.view.refuse(ctx, self.sections, refusal.clone());
                    result.refused = Some(refusal);
                }
            }
        }
        // Ask before dropping a changed draft; the dialog stays (RC-SETTINGS-DIALOG-4.2).
        if dirty
            && !result.saved
            && !state.asking
            && (shown.action == Some(DialogActionKind::Cancel) || take_escape(ctx, dialog_id))
        {
            state.asking = true;
        }
        if state.asking {
            let answer = ConfirmDialog::new(self.id.with("discard"), strings::UNSAVED_CHANGES)
                .message(strings::DISCARD_BEFORE_LEAVING)
                .tone(Tone::Danger)
                .confirm_label(strings::DISCARD)
                .cancel_label(Some(strings::STAY))
                .show(ctx, &mut state.asking);
            if answer == Some(ConfirmOutcome::Confirm) {
                state.open = false;
                draft::note_discarded(ctx);
            } else if state.asking {
                draft::note_question(ctx);
            }
        }
        if !state.open {
            state.draft = None;
            state.asking = false;
            state.view.leave();
            result.closed = true;
        }
        result
    }
}

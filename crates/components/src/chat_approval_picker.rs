//! Chat approval picker: a compact composer control showing how much an assistant may do without
//! asking, and a menu of the host's levels to choose from (`specs/CHAT-APPROVAL-PICKER.md`).

use egui::{Id, Response, Ui};
use rusty_theme::Size;

use crate::{Button, DropdownMenu, Glyph, MenuItem, Variant, common::setters, strings};

/// One of the host's approval levels, such as "Ask first" or "Automatic".
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChatApprovalLevel {
    /// Identifies the level.
    pub id: String,
    /// Its name, on the trigger and in the menu.
    pub label: String,
    /// What the assistant does on its own at this level, after its name in the menu.
    pub description: Option<String>,
    /// Drawn before its name.
    pub glyph: Option<Glyph>,
    /// Whether a [`crate::ChatController`] approves the assistant's tool calls at this level
    /// without asking the reader (RC-CHAT-CONTROLLER-5.3).
    pub auto_approves: bool,
    /// Listed but out of reach.
    pub disabled: bool,
    /// Why a disabled level is unavailable, in place of its description.
    pub disabled_reason: Option<String>,
}

impl ChatApprovalLevel {
    /// A level `id` named `label`, at which the reader is asked.
    pub fn new(id: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            description: None,
            glyph: None,
            auto_approves: false,
            disabled: false,
            disabled_reason: None,
        }
    }

    setters! {
        /// What the assistant does on its own at this level.
        #[must_use]
        description(description: impl Into<String>) = Some(description.into());
        /// Its glyph.
        #[must_use]
        glyph(glyph: Glyph) = Some(glyph);
        /// Whether a controller approves tool calls at this level without asking.
        #[must_use]
        auto_approves(auto: bool) = auto;
    }

    /// Keeps it listed but out of reach, with an optional reason shown in place of the description.
    #[must_use]
    pub fn disabled(mut self, disabled: bool, reason: Option<&str>) -> Self {
        self.disabled = disabled;
        self.disabled_reason = reason.filter(|_| disabled).map(str::to_owned);
        self
    }

    fn note(&self) -> Option<&String> {
        let reason = self.disabled_reason.as_ref().filter(|_| self.disabled);
        reason.or(self.description.as_ref())
    }
}

/// The level in force: `id` while listed, else the first available, else the first
/// (RC-CHAT-APPROVAL-PICKER-3.1).
pub(crate) fn current_level<'a>(
    levels: &'a [ChatApprovalLevel],
    id: Option<&str>,
) -> Option<&'a ChatApprovalLevel> {
    levels
        .iter()
        .find(|level| Some(level.id.as_str()) == id)
        .or_else(|| levels.iter().find(|level| !level.disabled))
        .or_else(|| levels.first())
}

/// What the picker did this frame.
#[derive(Debug, Default)]
pub struct ChatApprovalPickerResponse {
    /// The trigger; none without levels.
    pub response: Option<Response>,
    /// The level the reader chose, by id.
    pub changed: Option<String>,
}

/// A compact composer control that shows the approval level in force and opens a menu of the
/// host's levels (RC-CHAT-APPROVAL-PICKER-1). The level is controlled: a choice is reported, and
/// shows once the host passes it back. A [`crate::ChatController`] with
/// [`approval levels`](crate::ChatController::approval_levels) places and applies one by itself.
#[must_use = "show it with `.show(ui)` or `controls.approval_picker(ui, picker)`"]
pub struct ChatApprovalPicker<'a> {
    id_salt: Id,
    levels: &'a [ChatApprovalLevel],
    level: Option<&'a str>,
    label: &'a str,
    enabled: bool,
    pub(crate) composer_enabled: bool,
}

impl<'a> ChatApprovalPicker<'a> {
    /// A picker keyed by `id_salt` over `levels`, in menu order, with `level` in force.
    pub fn new(
        id_salt: impl std::hash::Hash + std::fmt::Debug,
        levels: &'a [ChatApprovalLevel],
        level: Option<&'a str>,
    ) -> Self {
        Self {
            id_salt: Id::unique(("chat-approval-picker", id_salt)),
            levels,
            level,
            label: strings::CHAT_APPROVAL,
            enabled: true,
            composer_enabled: true,
        }
    }

    setters! {
        /// What the choice is called: it heads the menu and starts the trigger's name.
        /// "Approval" by default.
        label(label: &'a str) = label;
        /// Whether it can be used; disabled, the trigger stays focusable and the menu closes.
        enabled(enabled: bool) = enabled;
    }

    /// The trigger, without its chevron while `compact`; none without levels.
    pub(crate) fn button(&self, compact: bool) -> Option<Button> {
        let current = current_level(self.levels, self.level)?;
        let name = strings::chat_approval_trigger(self.label, &current.label);
        let mut button = Button::new(current.label.clone())
            .variant(Variant::Ghost)
            .size(Size::Sm)
            .tooltip(current.note().unwrap_or(&name).clone())
            .name(name)
            .enabled(self.enabled && self.composer_enabled)
            // Disabled on its own it stays focusable, as the model picker does.
            .focusable_when_disabled(self.composer_enabled);
        if let Some(glyph) = current.glyph {
            button = button.start_glyph(glyph);
        }
        Some(if compact {
            button
        } else {
            button.end_glyph(Glyph::ChevronDown)
        })
    }

    /// Draws the trigger, and the menu while open.
    pub fn show(self, ui: &mut Ui) -> ChatApprovalPickerResponse {
        self.show_in_row(ui, false)
    }

    pub(crate) fn show_in_row(self, ui: &mut Ui, compact: bool) -> ChatApprovalPickerResponse {
        let Some(button) = self.button(compact) else {
            return ChatApprovalPickerResponse::default();
        };
        let current = current_level(self.levels, self.level).map(|level| level.id.as_str());
        let (response, picked) = ui
            .push_id(self.id_salt, |ui| {
                DropdownMenu::from_button(button)
                    .chevron(false)
                    .show(ui, |menu| {
                        menu.section(self.label);
                        let mut picked = None;
                        for level in self.levels {
                            let mut row = MenuItem::new(level.label.clone())
                                .checked(Some(level.id.as_str()) == current)
                                .check_at_end(true)
                                .enabled(!level.disabled)
                                .focusable_when_disabled(true);
                            if let Some(glyph) = level.glyph {
                                row = row.glyph(glyph);
                            }
                            if let Some(note) = level.note() {
                                row = row.description(note.clone());
                            }
                            if menu.add(row).clicked() && !level.disabled {
                                picked = Some(level.id.clone());
                            }
                        }
                        picked
                    })
            })
            .inner;
        ChatApprovalPickerResponse {
            response: Some(response),
            changed: picked.flatten().filter(|id| Some(id.as_str()) != current),
        }
    }
}

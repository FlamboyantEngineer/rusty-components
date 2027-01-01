//! The menu of what a voice session uses: provider, model, voice, devices, sharing, settings and
//! what it used so far (RC-CHAT-VOICE-3.7).

use egui::Ui;
use rusty_theme::Size;

use super::words::usage_details;
use super::{
    ChatVoiceChoices, ChatVoiceRequest, ChatVoiceState, ChatVoiceSupport, ChatVoiceView,
};
use crate::{Button, DropdownMenu, Glyph, Menu, MenuItem, common::setters, strings};

/// A choice of the menu: what it is called, what there is, whether it can be made and whether
/// making it starts the session over.
struct Choice<'a> {
    label: &'static str,
    choices: &'a ChatVoiceChoices,
    support: &'a ChatVoiceSupport,
    restarts: bool,
    request: fn(String) -> ChatVoiceRequest,
}

/// An icon button that opens the menu of what the host offers for voice. Without anything to
/// offer it draws nothing. A choice is reported; it shows once the view holds it.
#[must_use = "show it with `.show(ui)`"]
pub struct ChatVoiceMenu<'a> {
    voice: ChatVoiceView<'a>,
    enabled: bool,
    round: bool,
}

impl<'a> ChatVoiceMenu<'a> {
    /// The menu of `voice`.
    pub fn new(voice: ChatVoiceView<'a>) -> Self {
        Self {
            voice,
            enabled: true,
            round: false,
        }
    }

    setters! {
        /// Whether it can be used.
        enabled(enabled: bool) = enabled;
        /// Fully rounded, as a chat's composer has its buttons.
        round(round: bool) = round;
    }

    /// Whether a session runs that a choice changes: active and not ending, as the controller takes
    /// requests (RC-CHAT-CONTROLLER-7.5).
    fn session_open(&self) -> bool {
        let state = self.voice.status.state;
        state.is_active() && state != ChatVoiceState::Ending
    }

    fn choices(&self) -> impl Iterator<Item = Choice<'a>> {
        let setup = self.voice.setup;
        let offered = &setup.capabilities;
        let restarts = self.session_open();
        let always = &ChatVoiceSupport::Available;
        [
            Choice {
                label: strings::VOICE_PROVIDER,
                choices: &setup.providers,
                support: always,
                restarts,
                request: ChatVoiceRequest::SelectProvider,
            },
            Choice {
                label: strings::VOICE_MODEL,
                choices: &setup.models,
                support: always,
                restarts,
                request: ChatVoiceRequest::SelectModel,
            },
            Choice {
                label: strings::VOICE_VOICE,
                choices: &setup.voices,
                support: always,
                restarts,
                request: ChatVoiceRequest::SelectVoice,
            },
            Choice {
                label: strings::VOICE_MICROPHONE,
                choices: &setup.inputs,
                support: &offered.input_devices,
                restarts: false,
                request: ChatVoiceRequest::SelectInput,
            },
            Choice {
                label: strings::VOICE_SPEAKER,
                choices: &setup.outputs,
                support: &offered.output_devices,
                restarts: false,
                request: ChatVoiceRequest::SelectOutput,
            },
        ]
        .into_iter()
        .filter(|choice| {
            choice.support.reason().is_some()
                || (choice.support.is_available() && !choice.choices.options.is_empty())
        })
    }

    /// What can be turned on and off, with whether it is on.
    fn sharing(&self) -> [(&'static str, &'a ChatVoiceSupport, bool, ChatVoiceRequest); 2] {
        let (offered, status) = (&self.voice.setup.capabilities, self.voice.status);
        [
            (
                strings::VOICE_CAMERA,
                &offered.camera,
                status.camera,
                ChatVoiceRequest::Camera(!status.camera),
            ),
            (
                strings::VOICE_SCREEN,
                &offered.screen_share,
                status.screen_share,
                ChatVoiceRequest::ScreenShare(!status.screen_share),
            ),
        ]
    }

    /// Draws the button, and the menu while open. Returns what the reader asked for.
    pub fn show(self, ui: &mut Ui) -> Option<ChatVoiceRequest> {
        self.show_with_trigger(ui).1
    }

    /// The bar tracks focus only on controls that actually drew a button.
    pub(super) fn show_with_trigger(
        self,
        ui: &mut Ui,
    ) -> (Option<egui::Id>, Option<ChatVoiceRequest>) {
        let mut choices = self.choices().peekable();
        let setup = self.voice.setup;
        // Format usage only if it might be the menu's sole content or the menu is open.
        let details = || usage_details(&self.voice.status.metrics);
        let mut usage = None;
        let shares = self
            .sharing()
            .iter()
            .any(|(_, support, ..)| support.is_shown());
        if choices.peek().is_none()
            && !shares
            && !setup.capabilities.settings.is_shown()
            && setup.privacy_note.is_none()
            && usage.get_or_insert_with(details).is_empty()
        {
            // What follows keeps its id, and the focus with it, when the menu comes or goes.
            ui.skip_ahead_auto_ids(1);
            return (None, None);
        }
        let button = Button::icon(Glyph::AdjustmentsHorizontal, strings::VOICE_OPTIONS)
            .size(Size::Sm)
            .round(self.round)
            .enabled(self.enabled);
        let (trigger, asked) = DropdownMenu::from_button(button).show(ui, |menu| {
            let mut asked = None;
            for choice in choices {
                asked = submenu(menu, &choice).or(asked);
            }
            asked = self.extras(menu).or(asked);
            let usage = usage.unwrap_or_else(details);
            if !usage.is_empty() {
                menu.separator();
                menu.section(strings::VOICE_USAGE);
                for line in usage {
                    menu.description(line);
                }
            }
            if let Some(note) = &setup.privacy_note {
                menu.separator();
                menu.description(note.clone());
            }
            asked
        });
        (Some(trigger.id), asked.flatten())
    }

    /// Sharing and the settings.
    fn extras(&self, menu: &mut Menu<'_>) -> Option<ChatVoiceRequest> {
        let mut asked = None;
        let open = self.session_open();
        for (label, support, on, request) in self.sharing() {
            if !support.is_shown() {
                continue;
            }
            let why = support
                .reason()
                .or((!open).then_some(strings::VOICE_NOT_CONNECTED));
            let row = MenuItem::new(label)
                .checked(on)
                .enabled(why.is_none())
                .focusable_when_disabled(true)
                .details(None, why, None);
            if menu.add(row).clicked() && why.is_none() {
                asked = Some(request);
            }
        }
        let settings = &self.voice.setup.capabilities.settings;
        if settings.is_shown() {
            let why = settings.reason();
            let row = MenuItem::new(strings::VOICE_SETTINGS)
                .enabled(why.is_none())
                .focusable_when_disabled(true)
                .details(Some(Glyph::Cog6Tooth), why, None);
            if menu.add(row).clicked() && why.is_none() {
                asked = Some(ChatVoiceRequest::OpenSettings);
            }
        }
        asked
    }
}

/// A choice as a submenu, or as a disabled row that says why it cannot be made.
fn submenu(menu: &mut Menu<'_>, choice: &Choice<'_>) -> Option<ChatVoiceRequest> {
    let row = MenuItem::new(choice.label);
    if let Some(reason) = choice.support.reason() {
        menu.add(
            row.enabled(false)
                .focusable_when_disabled(true)
                .description(reason),
        );
        return None;
    }
    let current = choice.choices.current();
    let row = match current {
        Some(current) => row.description(current.label.clone()),
        None => row,
    };
    let (_, picked) = menu.submenu(row, |menu| {
        if choice.restarts {
            menu.description(strings::VOICE_RESTARTS);
        }
        let mut picked = None;
        for option in &choice.choices.options {
            let why = option.disabled_reason.as_deref();
            let row = MenuItem::new(option.label.clone())
                .checked(current.is_some_and(|current| current.id == option.id))
                .check_at_end(true)
                .enabled(why.is_none())
                .focusable_when_disabled(true)
                .details(None, why, None);
            if menu.add(row).clicked() && why.is_none() {
                picked = Some(option.id.clone());
            }
        }
        picked
    });
    picked
        .flatten()
        .filter(|id| current.is_none_or(|current| current.id != *id))
        .map(choice.request)
}

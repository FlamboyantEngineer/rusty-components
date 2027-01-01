//! The message composer's row of controls: the "+" menu, the attach and emoji buttons, selects,
//! toggles and the send button (RC-MESSAGE-COMPOSER-5 to 8).

use egui::{Popup, PopupCloseBehavior, Rect, RectAlign, Response, Ui};
use rusty_theme::Size;

use crate::chat_approval_picker::TriggerForm;
use crate::common::access::accesskit_node;
use crate::{
    Button, EmojiPicker, Glyph, Menu, MenuItem, Placement, PlacementAlign, Variant,
    common::setters,
    menu::{Trigger, entry_note, show_menu_closing},
    strings,
};

/// What pressing a "+" menu item does in the composer, besides reporting it
/// (`onAction`'s helpers, RC-MESSAGE-COMPOSER-5.3).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum ComposerAction {
    /// Only reports the item ([`MessageComposerResponse::menu`](crate::MessageComposerResponse)).
    #[default]
    Report,
    /// Inserts the text at the caret in place of the selection, then focuses the input.
    InsertText(String),
    /// Inserts a mention, command or record reference after the caret, followed by a space: a
    /// pill in the rich composer, its text in the plain one.
    InsertPill(crate::MessageToken),
    /// Asks the host to open its file chooser
    /// ([`MessageComposerResponse::attach`](crate::MessageComposerResponse)).
    AttachFiles,
    /// Moves focus to the input.
    FocusInput,
}

/// An item of a "+" menu (RC-MESSAGE-COMPOSER-5.2): an action, a toggle the host controls, or a
/// submenu.
#[derive(Clone, Debug, PartialEq, Eq)]
#[must_use]
pub struct ComposerMenuItem {
    /// Unique within the menu.
    pub id: String,
    /// The item's label.
    pub label: String,
    /// A note after the label.
    pub description: Option<String>,
    /// The item's icon.
    pub glyph: Option<Glyph>,
    /// A hint for a key the host handles itself.
    pub shortcut: Option<String>,
    /// Whether it can be chosen; a disabled item stays listed.
    pub enabled: bool,
    /// Shown in place of the description while disabled.
    pub disabled_reason: Option<String>,
    /// A toggle's state: choosing it flips it and keeps the menu open (RC-MESSAGE-COMPOSER-5.4).
    pub selected: Option<bool>,
    /// A submenu's items.
    pub items: Vec<ComposerMenuItem>,
    /// What choosing it does.
    pub action: ComposerAction,
}

impl ComposerMenuItem {
    /// An item with an id and a label that only reports being chosen.
    pub fn new(id: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            description: None,
            glyph: None,
            shortcut: None,
            enabled: true,
            disabled_reason: None,
            selected: None,
            items: Vec::new(),
            action: ComposerAction::Report,
        }
    }

    setters! {
        /// A note after the label.
        description(description: impl Into<String>) = Some(description.into());
        /// The item's icon.
        glyph(glyph: Glyph) = Some(glyph);
        /// A hint for a key the host handles itself.
        shortcut(shortcut: impl Into<String>) = Some(shortcut.into());
    }

    /// Disables the item, with an optional reason shown in place of the description.
    pub fn disabled(mut self, disabled: bool, reason: Option<&str>) -> Self {
        self.enabled = !disabled;
        self.disabled_reason = reason.filter(|_| disabled).map(str::to_owned);
        self
    }

    setters! {
        /// Makes the item a toggle in this state.
        selected(selected: bool) = Some(selected);
        /// Makes the item open a submenu of `items`.
        items(items: Vec<Self>) = items;
        /// What choosing it does in the composer.
        action(action: ComposerAction) = action;
    }
}

/// A group of "+" menu items under a heading (RC-MESSAGE-COMPOSER-5.1).
#[derive(Clone, Debug, PartialEq, Eq)]
#[must_use]
pub struct ComposerMenuSection {
    /// Unique within the menu.
    pub id: String,
    /// The section's heading.
    pub title: String,
    /// Its items, in order.
    pub items: Vec<ComposerMenuItem>,
}

impl ComposerMenuSection {
    /// A section titled `title` holding `items`.
    pub fn new(
        id: impl Into<String>,
        title: impl Into<String>,
        items: Vec<ComposerMenuItem>,
    ) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            items,
        }
    }
}

/// A "+" menu item the reader chose.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ComposerMenuEvent {
    /// An action item, by id.
    Chosen(String),
    /// A toggle item, by id, with its new state.
    Toggled(String, bool),
}

/// An option of a [`ComposerSelect`].
#[derive(Clone, Debug, PartialEq, Eq)]
#[must_use]
pub struct ComposerOption {
    /// The option's id, the select's value.
    pub id: String,
    /// Its label.
    pub label: String,
    /// Its icon, also the select's icon while it is chosen.
    pub glyph: Option<Glyph>,
    /// A note under the label.
    pub description: Option<String>,
    /// Whether it can be chosen.
    pub enabled: bool,
    /// Shown in place of the description while disabled.
    pub disabled_reason: Option<String>,
}

impl ComposerOption {
    /// An option with an id and a label.
    pub fn new(id: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            glyph: None,
            description: None,
            enabled: true,
            disabled_reason: None,
        }
    }

    setters! {
        /// Its icon.
        glyph(glyph: Glyph) = Some(glyph);
        /// A note under the label.
        description(description: impl Into<String>) = Some(description.into());
    }

    /// Disables the option, with an optional reason shown in place of the description.
    pub fn disabled(mut self, disabled: bool, reason: Option<&str>) -> Self {
        self.enabled = !disabled;
        self.disabled_reason = reason.filter(|_| disabled).map(str::to_owned);
        self
    }
}

/// A select among the composer's controls (RC-MESSAGE-COMPOSER-7), such as an approval mode: a
/// small ghost button showing the current option that opens a menu of the options.
#[must_use = "show it with `controls.select(ui, select)`"]
pub struct ComposerSelect<'a> {
    label: String,
    options: &'a [ComposerOption],
    value: &'a mut String,
    enabled: bool,
}

impl<'a> ComposerSelect<'a> {
    /// A select labelled `label` (its name: "Approval: Ask first") over `options`, its value the
    /// chosen option's id.
    pub fn new(
        label: impl Into<String>,
        options: &'a [ComposerOption],
        value: &'a mut String,
    ) -> Self {
        Self {
            label: label.into(),
            options,
            value,
            enabled: true,
        }
    }

    /// Whether it can be used, besides the composer being enabled.
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }
}

/// A toggle among the composer's controls (RC-MESSAGE-COMPOSER-8), such as a mode the next
/// message uses.
#[must_use = "show it with `controls.toggle(ui, toggle)`"]
pub struct ComposerToggle<'a> {
    label: String,
    glyph: Option<Glyph>,
    on: &'a mut bool,
    enabled: bool,
}

impl<'a> ComposerToggle<'a> {
    /// A toggle labelled `label` over `on`.
    pub fn new(label: impl Into<String>, on: &'a mut bool) -> Self {
        Self {
            label: label.into(),
            glyph: None,
            on,
            enabled: true,
        }
    }

    setters! {
        /// Its icon, all it shows while the row is compact.
        glyph(glyph: Glyph) = Some(glyph);
        /// Whether it can be used, besides the composer being enabled.
        enabled(enabled: bool) = enabled;
    }
}

/// How the composer's action button draws this frame.
#[derive(Clone, Debug, Default)]
pub(crate) struct ActionState {
    /// Save and Cancel, for an edit.
    pub editing: bool,
    /// Stop rather than Send.
    pub stop: bool,
    /// The spinner of a pending reply with no Stop.
    pub spinner: bool,
    /// Whether Send or Save can act.
    pub can_send: bool,
    /// A sent message waits for the host: the button is busy (after 400 ms).
    pub busy: bool,
    /// The chord the button advertises.
    pub chord: Option<String>,
}

/// What the controls reported this frame.
#[derive(Clone, Debug, Default)]
pub(crate) struct ControlEvents {
    pub send: bool,
    pub stop: bool,
    pub cancel: bool,
    pub attach: bool,
    pub emoji: Option<String>,
    pub menu: Option<ComposerMenuEvent>,
    pub action: Option<ComposerAction>,
    /// The web address of the draft that was opened.
    pub opened_link: Option<String>,
}

/// The composer's controls, handed to the closures that lay its row out
/// ([`MessageComposer::start_controls`](crate::MessageComposer::start_controls),
/// RC-MESSAGE-COMPOSER-6). The built-in controls act on the composer around them; a host's own
/// control reads [`ComposerControls::compact`] and [`ComposerControls::enabled`]
/// (`useMessageComposerControls`, RC-MESSAGE-COMPOSER-6.5).
pub struct ComposerControls<'c> {
    pub(crate) compact: bool,
    /// How much wider the controls drawn so far are at full size than compact, as they and the
    /// host's own ([`Self::left_out`]) tell (RC-MESSAGE-COMPOSER-6.4).
    pub(crate) saved: f32,
    /// Where the start group must end to stay clear of the end group; infinite for the end group.
    pub(crate) start_ends: f32,
    pub(crate) enabled: bool,
    pub(crate) accepts_files: bool,
    pub(crate) own_sections: &'c [ComposerMenuSection],
    pub(crate) root: Rect,
    pub(crate) action: ActionState,
    pub(crate) events: ControlEvents,
    pub(crate) placed_send: bool,
    pub(crate) placed_menu: bool,
    /// In a chat: round buttons, the "+" and attach buttons outlined (`.ui-chat__composer`).
    pub(crate) chat: bool,
    /// In an assistant chat: a model picker defaults to the submenus style.
    pub(crate) assistant: bool,
}

impl ComposerControls<'_> {
    /// Whether the row is too narrow for its controls: they show their icon alone.
    pub fn compact(&self) -> bool {
        self.compact
    }

    /// Reports that a host's own control draws `width` narrower than at full size because the row
    /// is compact, gaps included: call it wherever the control drops a part. The row then returns
    /// to full size as soon as everything fits; without the report it waits until the row is as
    /// wide as the control was before it shortened (RC-MESSAGE-COMPOSER-6.4).
    pub fn left_out(&mut self, width: f32) {
        self.saved += crate::layout::bound(width).unwrap_or_default();
    }

    /// Adds a button that shows its icon alone while the row is compact, `button` its form for a
    /// compact row or a full one, and counts the difference.
    fn add_shortening(
        &mut self,
        ui: &mut Ui,
        button: impl Fn(bool) -> Button,
        add: impl FnOnce(&mut Ui, Button) -> Response,
    ) -> Response {
        let other = button(!self.compact).natural_width(ui);
        let response = add(ui, button(self.compact));
        self.saved += (response.rect.width() - other).abs();
        response
    }

    /// Whether the composer is enabled.
    pub fn enabled(&self) -> bool {
        self.enabled
    }

    /// The "+" and attach buttons' variant: outlined in a chat
    /// (`.ui-chat__composer .ui-message-composer__menu-button { border-color: var(--ref-border) }`),
    /// else ghost.
    fn outlined(&self) -> Variant {
        if self.chat {
            Variant::Outline
        } else {
            Variant::Ghost
        }
    }

    /// The "+" menu button (RC-MESSAGE-COMPOSER-5): `sections`, then the composer's own
    /// ([`MessageComposer::menu_sections`](crate::MessageComposer::menu_sections)), each under
    /// its heading, opening above the composer aligned with its start.
    pub fn menu(&mut self, ui: &mut Ui, sections: &[ComposerMenuSection]) -> Response {
        self.placed_menu = true;
        let button = Button::icon(Glyph::Plus, strings::COMPOSER_MENU)
            .variant(self.outlined())
            .round(self.chat)
            .size(Size::Sm)
            .enabled(self.enabled);
        let popup_id = ui.next_auto_id().with("composer-menu");
        let open = Popup::is_id_open(ui.ctx(), popup_id);
        let response = ui.add(button.selected(open));
        if !self.enabled {
            Popup::close_id(ui.ctx(), popup_id);
            return response;
        }
        let popup = Popup::menu(&response)
            .id(popup_id)
            .anchor(crate::common::layer::on_screen(
                ui.ctx(),
                ui.layer_id(),
                self.root,
            ))
            .align(RectAlign::TOP_START)
            .align_alternatives(&[RectAlign::BOTTOM_START]);
        let own = self.own_sections;
        let chosen = show_menu_closing(
            ui,
            Trigger::new(&response),
            popup,
            (Size::Md, 280.0),
            PopupCloseBehavior::CloseOnClickOutside,
            |menu| {
                let mut chosen = None;
                egui::ScrollArea::vertical()
                    // `.ui-message-composer__menu { max-height: 320px }`.
                    .max_height(320.0)
                    .show(menu.ui(), |ui| {
                        Menu::rows(ui, Size::Md, |menu| {
                            for (index, section) in sections.iter().chain(own).enumerate() {
                                if index > 0 {
                                    menu.separator();
                                }
                                menu.section(section.title.clone());
                                for item in &section.items {
                                    if let Some(hit) = menu_item(menu, item) {
                                        chosen = Some(hit);
                                    }
                                }
                            }
                        });
                    });
                chosen
            },
        )
        .flatten();
        if let Some((event, action)) = chosen {
            if !matches!(event, ComposerMenuEvent::Toggled(..)) {
                Popup::close_id(ui.ctx(), popup_id);
            }
            self.events.menu = Some(event);
            self.events.action = Some(action);
        }
        response
    }

    /// The attach button (RC-MESSAGE-COMPOSER-3.2): pressing it reports
    /// [`MessageComposerResponse::attach`](crate::MessageComposerResponse) for the host to open
    /// its file chooser. Without [`MessageComposer::accepts_files`](crate::MessageComposer) it
    /// draws nothing.
    pub fn attach(&mut self, ui: &mut Ui) -> Option<Response> {
        if !self.accepts_files {
            return None;
        }
        let response = ui.add(
            Button::icon(Glyph::PaperClip, strings::ATTACH_FILES)
                .variant(self.outlined())
                .round(self.chat)
                .size(Size::Sm)
                .enabled(self.enabled),
        );
        if response.clicked() {
            self.events.attach = true;
        }
        Some(response)
    }

    /// The emoji button (RC-MESSAGE-COMPOSER-3.7): an emoji picker in a popover; the chosen
    /// emoji replaces the input's selection and focus returns to the input after it.
    pub fn emoji(&mut self, ui: &mut Ui) -> Response {
        let response = ui.add(
            Button::icon(Glyph::FaceSmile, strings::INSERT_EMOJI)
                .variant(Variant::Ghost)
                .size(Size::Sm)
                .enabled(self.enabled),
        );
        if !self.enabled {
            return response;
        }
        let chosen = EmojiPicker::new(response.id.with("emoji"))
            .popover(&response, Placement::TOP.align(PlacementAlign::Start))
            .chosen;
        if let Some(selection) = chosen {
            self.events.emoji = Some(selection.text());
        }
        response
    }

    /// A select (RC-MESSAGE-COMPOSER-7). Without options it draws nothing.
    pub fn select(&mut self, ui: &mut Ui, select: ComposerSelect<'_>) -> Option<Response> {
        let ComposerSelect {
            label,
            options,
            value,
            enabled,
        } = select;
        // The current option: the one the value names, else the first available, else the first.
        let current = options
            .iter()
            .find(|o| o.id == *value)
            .or_else(|| options.iter().find(|o| o.enabled))
            .or_else(|| options.first())?;
        let enabled = enabled && self.enabled;
        let name = strings::composer_select_trigger(&label, &current.label);
        let popup_id = ui.next_auto_id().with("composer-select");
        let open = Popup::is_id_open(ui.ctx(), popup_id);
        let button = |compact: bool| {
            match current.glyph {
                Some(glyph) if compact => Button::icon(glyph, current.label.clone()),
                Some(glyph) => Button::new(current.label.clone())
                    .start_glyph(glyph)
                    .end_glyph(Glyph::ChevronDown),
                None => Button::new(current.label.clone()).end_glyph(Glyph::ChevronDown),
            }
            .variant(Variant::Ghost)
            .size(Size::Sm)
            .name(name.clone())
            .tooltip(name.clone())
            .enabled(enabled)
            .selected(open)
        };
        let response = self.add_shortening(ui, button, Ui::add);
        if !enabled {
            Popup::close_id(ui.ctx(), popup_id);
            return Some(response);
        }
        let popup = Popup::menu(&response)
            .id(popup_id)
            .align(RectAlign::TOP_START)
            .align_alternatives(&[RectAlign::BOTTOM_START]);
        let current_id = current.id.clone();
        let picked = show_menu_closing(
            ui,
            Trigger::new(&response),
            popup,
            (Size::Md, 240.0),
            PopupCloseBehavior::CloseOnClick,
            |menu| {
                let mut picked = None;
                for option in options {
                    let note = entry_note(
                        option.enabled,
                        option.description.as_deref(),
                        option.disabled_reason.as_deref(),
                    );
                    let item = MenuItem::new(option.label.clone())
                        .checked(option.id == current_id)
                        .enabled(option.enabled)
                        .details(option.glyph, note, None);
                    if menu.add(item).clicked() && option.enabled {
                        picked = Some(option.id.clone());
                    }
                }
                picked
            },
        )
        .flatten();
        if let Some(id) = picked
            && id != current.id
        {
            *value = id;
        }
        Some(response)
    }

    /// A [`crate::ChatModelPicker`] among the controls (RC-CHAT-MODEL-PICKER-1.4): disabled
    /// while the composer is, and its glyph alone while the row is compact.
    pub fn model_picker(
        &mut self,
        ui: &mut Ui,
        mut picker: crate::ChatModelPicker<'_>,
    ) -> crate::ChatModelPickerResponse {
        picker.compact = self.compact;
        picker.composer_enabled = self.enabled;
        if self.assistant && picker.menu_style.is_none() {
            picker.menu_style = Some(crate::ChatModelMenuStyle::Submenus);
        }
        picker.show_in_row(ui, &mut self.saved)
    }

    /// A [`crate::ChatApprovalPicker`] among the controls (RC-CHAT-APPROVAL-PICKER-1.4): disabled
    /// while the composer is, and without its chevron while the row is compact. The level keeps
    /// its name there, so that the reader sees it, as long as it fits before the end controls.
    pub fn approval_picker(
        &mut self,
        ui: &mut Ui,
        mut picker: crate::ChatApprovalPicker<'_>,
    ) -> crate::ChatApprovalPickerResponse {
        picker.composer_enabled = self.enabled;
        let width = |form| picker.button(form).map(|button| button.natural_width(ui));
        let room = self.start_ends - ui.cursor().left();
        let (form, other) = if !self.compact {
            (TriggerForm::Full, TriggerForm::Compact)
        } else if width(TriggerForm::Compact).is_some_and(|width| width > room) {
            (TriggerForm::Glyph, TriggerForm::Full)
        } else {
            (TriggerForm::Compact, TriggerForm::Full)
        };
        let other = width(other);
        let out = picker.show_in_row(ui, form);
        if let (Some(other), Some(response)) = (other, &out.response) {
            self.saved += (response.rect.width() - other).abs();
        }
        out
    }

    /// Starts voice, with the voice menu before it while no session runs (RC-CHAT-VOICE-3.2).
    pub fn voice(
        &mut self,
        ui: &mut Ui,
        voice: crate::ChatVoiceView<'_>,
    ) -> Option<crate::ChatVoiceRequest> {
        crate::ChatVoiceStart::new(voice)
            .enabled(self.enabled)
            .round(self.chat)
            .show(ui)
    }

    /// A toggle (RC-MESSAGE-COMPOSER-8): pressed while on; its icon alone while the row is
    /// compact, when it has one.
    pub fn toggle(&mut self, ui: &mut Ui, toggle: ComposerToggle<'_>) -> Response {
        let ComposerToggle {
            label,
            glyph,
            on,
            enabled,
        } = toggle;
        let enabled = enabled && self.enabled;
        let button = |compact: bool| {
            match glyph {
                Some(glyph) if compact => Button::icon(glyph, label.clone()).tooltip(label.clone()),
                Some(glyph) => Button::new(label.clone()).start_glyph(glyph),
                None => Button::new(label.clone()),
            }
            .variant(Variant::Ghost)
            .size(Size::Sm)
            .enabled(enabled)
        };
        self.add_shortening(ui, button, |ui, button| {
            ui.add(crate::ToggleButton::from_button(on, button))
        })
    }

    /// Places the send button here (RC-MESSAGE-COMPOSER-6.3), Cancel before it while editing;
    /// the composer then adds none at the row's end.
    pub fn send(&mut self, ui: &mut Ui) {
        self.placed_send = true;
        let state = self.action.clone();
        if state.editing {
            let cancel = ui.add(
                Button::new(strings::CANCEL)
                    .variant(Variant::Ghost)
                    .round(self.chat)
                    .size(Size::Sm)
                    .enabled(self.enabled),
            );
            if cancel.clicked() {
                self.events.cancel = true;
            }
        }
        let (glyph, name) = if state.editing {
            (
                Glyph::Check,
                if state.busy {
                    strings::SAVING
                } else {
                    strings::SAVE
                },
            )
        } else if state.stop {
            (Glyph::Stop, strings::STOP)
        } else {
            (
                Glyph::PaperAirplane,
                if state.busy {
                    strings::SENDING
                } else {
                    strings::SEND
                },
            )
        };
        let mut button = Button::icon(glyph, name)
            .variant(Variant::Primary)
            .round(self.chat)
            .size(Size::Md)
            .pending(state.busy || state.spinner)
            .enabled(self.enabled && (state.stop || state.can_send))
            .focusable_when_disabled(true);
        if let Some(chord) = state.chord.as_ref().filter(|_| !state.stop) {
            button = button.tooltip(format!("{name} ({chord})"));
        }
        let response = ui.add(button);
        if let Some(chord) = state.chord.filter(|_| !state.stop) {
            accesskit_node(ui.ctx(), response.id, &mut |node| {
                node.set_keyboard_shortcut(chord.as_str());
            });
        }
        if response.clicked() {
            if state.stop {
                self.events.stop = true;
            } else if state.can_send && !state.busy {
                self.events.send = true;
            }
        }
    }
}

/// Draws one "+" menu item (or its submenu), returning what choosing it reported.
fn menu_item(
    menu: &mut Menu<'_>,
    item: &ComposerMenuItem,
) -> Option<(ComposerMenuEvent, ComposerAction)> {
    let note = entry_note(
        item.enabled,
        item.description.as_deref(),
        item.disabled_reason.as_deref(),
    );
    let mut row = MenuItem::new(item.label.clone())
        .enabled(item.enabled)
        .details(item.glyph, note, item.shortcut.as_deref());
    if let Some(selected) = item.selected {
        row = row.checked(selected);
    }
    if !item.items.is_empty() {
        let (_, inner) = menu.submenu(row, |menu| {
            let mut chosen = None;
            for child in &item.items {
                if let Some(hit) = menu_item(menu, child) {
                    chosen = Some(hit);
                }
            }
            chosen
        });
        return inner.flatten();
    }
    if !menu.add(row).clicked() || !item.enabled {
        return None;
    }
    let event = match item.selected {
        Some(selected) => ComposerMenuEvent::Toggled(item.id.clone(), !selected),
        None => ComposerMenuEvent::Chosen(item.id.clone()),
    };
    Some((event, item.action.clone()))
}

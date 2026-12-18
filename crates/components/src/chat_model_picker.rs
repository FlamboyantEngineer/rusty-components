//! Chat model picker: a compact composer control showing the model the reader's messages go to,
//! and its reasoning effort, with a menu to choose them (`specs/CHAT-MODEL-PICKER.md`).

use egui::{
    Color32, FontId, Id, Popup, PopupCloseBehavior, RectAlign, Response, Ui,
    text::{LayoutJob, TextFormat},
};
use rusty_theme::{Size, Theme, Weight};

use crate::{
    Badge, Button, Glyph, Menu, MenuItem, Tone, Variant, chat_effort_slider::EffortSlider,
    menu::show_menu_closing, strings,
};

/// A short mark beside a model's or an effort's name in the menu, such as "New" or
/// "Recommended" (`ChatModelChip`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChatModelChip {
    /// Its text, which joins the row's name.
    pub label: String,
    /// Its tone; neutral by default.
    pub tone: Tone,
    /// A glyph before the text.
    pub glyph: Option<Glyph>,
}

impl ChatModelChip {
    /// A neutral chip reading `label`.
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            tone: Tone::Neutral,
            glyph: None,
        }
    }

    /// Its tone.
    #[must_use]
    pub fn tone(mut self, tone: Tone) -> Self {
        self.tone = tone;
        self
    }

    /// A glyph before its text.
    #[must_use]
    pub fn glyph(mut self, glyph: Glyph) -> Self {
        self.glyph = Some(glyph);
        self
    }

    fn badge(&self) -> Badge {
        let badge = Badge::new(self.label.clone()).tone(self.tone);
        match self.glyph {
            Some(glyph) => badge.glyph(glyph),
            None => badge,
        }
    }
}

/// Where a model is listed: in the menu itself, or in the More models submenu (`group`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ChatModelGroup {
    /// In the menu itself.
    #[default]
    Common,
    /// In the More models submenu.
    More,
}

/// How the menu lays out its parts (`menuStyle`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ChatModelMenuStyle {
    /// A headed section each, the More models a submenu.
    #[default]
    Sections,
    /// The common models alone, then Effort and More models rows that open submenus, the parts
    /// apart by separators and every check at the row's end.
    Submenus,
}

/// How the effort is chosen (`effortDisplay`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ChatEffortDisplay {
    /// Menu rows.
    #[default]
    Menu,
    /// A slider with a step per effort, in the menu's popup.
    Slider,
}

/// A distinct look for the effort slider's fill while an effort is chosen (`sliderFill`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChatEffortSliderFill {
    /// A blue-to-purple gradient from the start of the track.
    Gradient,
    /// That gradient with sparkles floating in it.
    Sparkles,
}

/// A part of the menu, for [`ChatModelPicker::order`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChatModelPickerPart {
    /// The common models.
    Models,
    /// The efforts, their Effort row or the slider.
    Effort,
    /// The More models row.
    More,
}

const DEFAULT_ORDER: [ChatModelPickerPart; 3] = [
    ChatModelPickerPart::Models,
    ChatModelPickerPart::Effort,
    ChatModelPickerPart::More,
];

/// The caller's order of the parts, each once, then those it left out in the default order.
fn part_order(order: &[ChatModelPickerPart]) -> Vec<ChatModelPickerPart> {
    let mut parts = Vec::with_capacity(3);
    for part in order.iter().chain(DEFAULT_ORDER.iter()) {
        if !parts.contains(part) {
            parts.push(*part);
        }
    }
    parts
}

/// A model the reader can send their messages to (`ChatModelOption`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChatModelOption {
    /// Identifies the model.
    pub id: String,
    /// Its name, on the trigger and in the menu.
    pub label: String,
    /// What it is good at, after its name in the menu.
    pub description: Option<String>,
    /// Drawn before the name; alone on the trigger while the composer is compact.
    pub glyph: Option<Glyph>,
    /// Short marks after the name in the menu, such as "New".
    pub chips: Vec<ChatModelChip>,
    /// A key the host binds to the model, shown at the end of its row.
    pub shortcut: Option<String>,
    /// Listed in the menu itself or in the More models submenu.
    pub group: ChatModelGroup,
    /// Listed but out of reach.
    pub disabled: bool,
    /// Why a disabled model is unavailable, in place of its description.
    pub disabled_reason: Option<String>,
    /// The ids of the efforts it takes; `None` takes every listed effort, empty takes none.
    pub efforts: Option<Vec<String>>,
    /// The effort a switch to it moves to when the current one does not apply.
    pub default_effort: Option<String>,
}

impl ChatModelOption {
    /// A model `id` named `label`.
    pub fn new(id: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            description: None,
            glyph: None,
            chips: Vec::new(),
            shortcut: None,
            group: ChatModelGroup::Common,
            disabled: false,
            disabled_reason: None,
            efforts: None,
            default_effort: None,
        }
    }

    /// What it is good at.
    #[must_use]
    pub fn description(mut self, description: impl Into<String>) -> Self {
        self.description = Some(description.into());
        self
    }

    /// Its glyph.
    #[must_use]
    pub fn glyph(mut self, glyph: Glyph) -> Self {
        self.glyph = Some(glyph);
        self
    }

    /// A chip after its name in the menu.
    #[must_use]
    pub fn chip(mut self, chip: ChatModelChip) -> Self {
        self.chips.push(chip);
        self
    }

    /// The key the host binds to it, such as `"Ctrl+1"`.
    #[must_use]
    pub fn shortcut(mut self, shortcut: impl Into<String>) -> Self {
        self.shortcut = Some(shortcut.into());
        self
    }

    /// Lists it in the menu itself or in the More models submenu.
    #[must_use]
    pub fn group(mut self, group: ChatModelGroup) -> Self {
        self.group = group;
        self
    }

    /// Keeps it listed but out of reach, saying why.
    #[must_use]
    pub fn disabled(mut self, reason: Option<&str>) -> Self {
        self.disabled = true;
        self.disabled_reason = reason.map(str::to_owned);
        self
    }

    /// The ids of the efforts it takes.
    #[must_use]
    pub fn efforts<S: Into<String>>(mut self, efforts: impl IntoIterator<Item = S>) -> Self {
        self.efforts = Some(efforts.into_iter().map(Into::into).collect());
        self
    }

    /// The effort a switch to it moves to.
    #[must_use]
    pub fn default_effort(mut self, effort: impl Into<String>) -> Self {
        self.default_effort = Some(effort.into());
        self
    }
}

/// A reasoning effort a model may take (`ChatEffortOption`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChatEffortOption {
    /// Identifies the effort.
    pub id: String,
    /// Its name, on the trigger and in the menu.
    pub label: String,
    /// What it trades, after its name in the menu.
    pub description: Option<String>,
    /// Short marks after its name, such as "Recommended" or a usage warning.
    pub chips: Vec<ChatModelChip>,
    /// How the effort slider's fill looks while this effort is chosen; the accent without it.
    pub slider_fill: Option<ChatEffortSliderFill>,
}

impl ChatEffortOption {
    /// An effort `id` named `label`.
    pub fn new(id: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            description: None,
            chips: Vec::new(),
            slider_fill: None,
        }
    }

    /// How the effort slider's fill looks while this effort is chosen (RC-CHAT-MODEL-PICKER-5.5).
    #[must_use]
    pub fn slider_fill(mut self, fill: ChatEffortSliderFill) -> Self {
        self.slider_fill = Some(fill);
        self
    }

    /// What it trades.
    #[must_use]
    pub fn description(mut self, description: impl Into<String>) -> Self {
        self.description = Some(description.into());
        self
    }

    /// A chip after its name in the menu.
    #[must_use]
    pub fn chip(mut self, chip: ChatModelChip) -> Self {
        self.chips.push(chip);
        self
    }
}

/// What the picker did this frame.
#[derive(Debug, Default)]
pub struct ChatModelPickerResponse {
    /// The trigger; none without models.
    pub response: Option<Response>,
    /// The model the reader chose (`onModelChange`).
    pub model_changed: Option<String>,
    /// The effort the reader chose, or the one a model switch moved to (`onEffortChange`).
    pub effort_changed: Option<String>,
    /// The current model's id.
    pub model: Option<String>,
    /// The current effort's id; none while the model takes none.
    pub effort: Option<String>,
}

/// The choices the picker holds: each one the caller does not control.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "persistence", derive(serde::Serialize, serde::Deserialize))]
struct Stored {
    model: Option<String>,
    effort: Option<String>,
}

/// A controlled model change asked for and not yet committed by the host.
#[derive(Clone, Debug)]
struct Requested {
    from: String,
    to: String,
    previous: Option<String>,
    controlled_effort: Option<String>,
    owner: Option<String>,
}

/// A compact composer control that shows the current model, and its effort when the model takes
/// one, and opens a menu to choose them (`ChatModelPicker`, RC-CHAT-MODEL-PICKER-1). Each choice is
/// controlled ([`Self::model`], [`Self::effort`]) or held, optionally across restarts
/// ([`Self::persist_key`]); changes come out in [`ChatModelPickerResponse`].
#[must_use = "show it with `.show(ui)` or `controls.model_picker(ui, picker)`"]
pub struct ChatModelPicker<'a> {
    id_salt: Id,
    models: &'a [ChatModelOption],
    efforts: &'a [ChatEffortOption],
    model: Option<&'a str>,
    default_model: Option<&'a str>,
    effort: Option<&'a str>,
    default_effort: Option<&'a str>,
    persist_key: Option<String>,
    enabled: bool,
    pub(crate) composer_enabled: bool,
    pub(crate) compact: bool,
    pub(crate) menu_style: Option<ChatModelMenuStyle>,
    effort_display: ChatEffortDisplay,
    order: Vec<ChatModelPickerPart>,
    models_info: Option<&'a str>,
    effort_info: Option<&'a str>,
    more_models_info: Option<&'a str>,
    animated: bool,
}

impl<'a> ChatModelPicker<'a> {
    /// A picker keyed by `id_salt` over `models`, in menu order.
    pub fn new(
        id_salt: impl std::hash::Hash + std::fmt::Debug,
        models: &'a [ChatModelOption],
    ) -> Self {
        Self {
            id_salt: Id::unique(("chat-model-picker", id_salt)),
            models,
            efforts: &[],
            model: None,
            default_model: None,
            effort: None,
            default_effort: None,
            persist_key: None,
            enabled: true,
            composer_enabled: true,
            compact: false,
            menu_style: None,
            effort_display: ChatEffortDisplay::Menu,
            order: Vec::new(),
            models_info: None,
            effort_info: None,
            more_models_info: None,
            animated: true,
        }
    }

    /// How the menu lays out its parts (`menuStyle`, RC-CHAT-MODEL-PICKER-5.1); sections unless a
    /// chat with the assistant preset places it, which defaults to submenus.
    pub fn menu_style(mut self, style: ChatModelMenuStyle) -> Self {
        self.menu_style = Some(style);
        self
    }

    /// How the effort is chosen (`effortDisplay`, RC-CHAT-MODEL-PICKER-5.3).
    pub fn effort_display(mut self, display: ChatEffortDisplay) -> Self {
        self.effort_display = display;
        self
    }

    /// The order of the menu's parts; those it leaves out follow in the default order
    /// (RC-CHAT-MODEL-PICKER-5.2).
    pub fn order(mut self, order: &[ChatModelPickerPart]) -> Self {
        self.order = order.to_vec();
        self
    }

    /// Info text at the head of the common models (RC-CHAT-MODEL-PICKER-5.4).
    pub fn models_info(mut self, info: &'a str) -> Self {
        self.models_info = Some(info);
        self
    }

    /// Info text at the head of the efforts, or below the effort slider.
    pub fn effort_info(mut self, info: &'a str) -> Self {
        self.effort_info = Some(info);
        self
    }

    /// Info text at the head of the More models submenu.
    pub fn more_models_info(mut self, info: &'a str) -> Self {
        self.more_models_info = Some(info);
        self
    }

    /// Whether the effort slider may animate, such as its floating sparkles; on by default, and
    /// still while the host asks for reduced motion (RC-CHAT-MODEL-PICKER-5.5, 5.6).
    pub fn animated(mut self, animated: bool) -> Self {
        self.animated = animated;
        self
    }

    /// The reasoning efforts, in menu order; without them no model takes an effort.
    pub fn efforts(mut self, efforts: &'a [ChatEffortOption]) -> Self {
        self.efforts = efforts;
        self
    }

    /// The current model's id, controlled (`model`): a choice is reported, and shows once the
    /// host passes it back.
    pub fn model(mut self, model: Option<&'a str>) -> Self {
        self.model = model;
        self
    }

    /// The model at first while uncontrolled (`defaultModel`).
    pub fn default_model(mut self, model: &'a str) -> Self {
        self.default_model = Some(model);
        self
    }

    /// The current effort's id, controlled (`effort`).
    pub fn effort(mut self, effort: Option<&'a str>) -> Self {
        self.effort = effort;
        self
    }

    /// The effort at first while uncontrolled (`defaultEffort`).
    pub fn default_effort(mut self, effort: &'a str) -> Self {
        self.default_effort = Some(effort);
        self
    }

    /// Keeps the uncontrolled model and effort under `key`, in egui's memory, persisted with
    /// the `persistence` feature (RC-CHAT-MODEL-PICKER-4.3).
    pub fn persist_key(mut self, key: impl Into<String>) -> Self {
        self.persist_key = Some(key.into());
        self
    }

    /// Whether it can be used; disabled, the trigger stays focusable and the menu closes.
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// Shows the glyph alone, as in a compact composer row.
    pub fn compact(mut self, compact: bool) -> Self {
        self.compact = compact;
        self
    }

    /// Draws the trigger, and the menu while open.
    #[allow(clippy::too_many_lines)]
    pub fn show(self, ui: &mut Ui) -> ChatModelPickerResponse {
        let mut out = ChatModelPickerResponse::default();
        let id = ui.make_persistent_id(self.id_salt);
        let stored_id = Id::unique(("chat-model-picker-choice", &self.persist_key)).with(id);
        let mut stored = load(ui, stored_id, self.persist_key.is_some());
        let request_id = id.with("requested");
        let mut requested: Option<Requested> = ui.data(|d| d.get_temp(request_id)).flatten();

        let Some(model) = self.resolve_model(&stored) else {
            return out;
        };
        let model_efforts = self.model_efforts(model);
        let held = self
            .effort
            .map(str::to_owned)
            .or_else(|| stored.effort.clone())
            .or_else(|| self.default_effort.map(str::to_owned));
        let effort = find_first(
            &model_efforts,
            &[
                self.effort,
                stored.effort.as_deref(),
                self.default_effort,
                model.default_effort.as_deref(),
            ],
        )
        .or_else(|| model_efforts.first().copied());
        let current = effort.map(|e| e.id.clone()).or(held);

        // A controlled model change waits for the host to commit it; another model, an effort
        // change or a new storage owner supersedes it (RC-CHAT-MODEL-PICKER-4.2).
        if let Some(request) = requested.take() {
            let superseded = request.owner != self.persist_key
                || request.controlled_effort.as_deref() != self.effort;
            if !superseded && self.model == Some(request.from.as_str()) {
                requested = Some(request);
            } else if !superseded
                && self.model == Some(request.to.as_str())
                && model.id == request.to
            {
                self.move_effort(model, request.previous.as_deref(), &mut stored, &mut out);
            }
        }

        let enabled = self.enabled && self.composer_enabled;
        let effort_label = effort.map(|e| e.label.as_str());
        let name = strings::chat_model_trigger(&model.label, effort_label);
        let theme = Theme::of(ui);
        let button = if self.compact {
            Button::icon(model.glyph.unwrap_or(Glyph::Sparkles), name.clone())
        } else {
            let mut button = Button::new(trigger_text(&theme, &model.label, effort_label));
            if let Some(glyph) = model.glyph {
                button = button.start_glyph(glyph);
            }
            button.end_glyph(Glyph::ChevronDown)
        };
        let popup_id = id.with("menu");
        let open = Popup::is_id_open(ui.ctx(), popup_id);
        let response = ui.add(
            button
                .variant(Variant::Ghost)
                .size(Size::Sm)
                .name(name.clone())
                .tooltip(name)
                .enabled(enabled)
                // Disabled on its own it stays focusable, as the composer's send button does.
                .focusable_when_disabled(self.composer_enabled)
                .selected(open),
        );
        ui.ctx().accesskit_node_builder(response.id, |node| {
            node.set_has_popup(egui::accesskit::HasPopup::Menu);
            node.set_expanded(open);
        });
        if enabled {
            let popup = Popup::menu(&response)
                .id(popup_id)
                .align(RectAlign::TOP_START)
                .align_alternatives(&[RectAlign::BOTTOM_START]);
            let style = self.menu_style.unwrap_or_default();
            let width = match style {
                ChatModelMenuStyle::Sections => 280.0,
                // `.ui-chat-model-picker__menu[data-menu-style='submenus'] { min-width: 200px }`
                ChatModelMenuStyle::Submenus => 200.0,
            };
            let view = MenuView {
                picker: &self,
                style,
                model,
                effort,
                efforts: &model_efforts,
                slider_id: id.with("effort-slider"),
            };
            let picked = show_menu_closing(
                ui,
                popup,
                (Size::Md, width),
                PopupCloseBehavior::CloseOnClickOutside,
                |menu| view.show(menu),
            )
            .and_then(|inner| inner.inner);
            if let Some(pick) = picked {
                // The slider keeps the menu open; a row closes it.
                if !matches!(pick, Pick::Slider(_)) {
                    Popup::close_id(ui.ctx(), popup_id);
                    response.request_focus();
                }
                match pick {
                    Pick::Model(next) => {
                        self.choose_model(
                            &next,
                            model,
                            current.as_deref(),
                            &mut stored,
                            &mut requested,
                            &mut out,
                        );
                    }
                    Pick::Effort(next) | Pick::Slider(next) => {
                        requested = None;
                        self.set_effort(&next, current.as_deref(), &mut stored, &mut out);
                    }
                }
            }
        } else {
            Popup::close_id(ui.ctx(), popup_id);
        }

        // What shows after this frame's choices.
        let shown_model = self.resolve_model(&stored).map(|m| m.id.clone());
        out.model = shown_model;
        out.effort = out
            .effort_changed
            .clone()
            .or_else(|| effort.map(|e| e.id.clone()));
        if out.model.as_deref() != Some(model.id.as_str()) || out.effort_changed.is_some() {
            ui.ctx().request_repaint();
        }
        save(ui, stored_id, self.persist_key.is_some(), &stored);
        ui.data_mut(|d| d.insert_temp(request_id, requested));
        out.response = Some(response);
        out
    }

    /// The controlled model while listed; else the first available among the held choice and
    /// the default; else the first available; else the first (RC-CHAT-MODEL-PICKER-4.1).
    fn resolve_model(&self, stored: &Stored) -> Option<&'a ChatModelOption> {
        let available: Vec<&ChatModelOption> = self.models.iter().filter(|m| !m.disabled).collect();
        find_first(&self.models.iter().collect::<Vec<_>>(), &[self.model])
            .or_else(|| find_first(&available, &[stored.model.as_deref(), self.default_model]))
            .or_else(|| available.first().copied())
            .or_else(|| self.models.first())
    }

    /// The efforts `model` takes, in the listed order (RC-CHAT-MODEL-PICKER-3.3).
    fn model_efforts(&self, model: &ChatModelOption) -> Vec<&'a ChatEffortOption> {
        self.efforts
            .iter()
            .filter(|effort| {
                model
                    .efforts
                    .as_ref()
                    .is_none_or(|allowed| allowed.contains(&effort.id))
            })
            .collect()
    }

    fn set_effort(
        &self,
        id: &str,
        previous: Option<&str>,
        stored: &mut Stored,
        out: &mut ChatModelPickerResponse,
    ) {
        if self.effort.is_none() {
            stored.effort = Some(id.to_owned());
        }
        if Some(id) != previous {
            out.effort_changed = Some(id.to_owned());
        }
    }

    /// Moves the effort to one `next` takes: the previous, else its default, else its first.
    fn move_effort(
        &self,
        next: &ChatModelOption,
        previous: Option<&str>,
        stored: &mut Stored,
        out: &mut ChatModelPickerResponse,
    ) {
        let available = self.model_efforts(next);
        let kept = find_first(&available, &[previous, next.default_effort.as_deref()])
            .or_else(|| available.first().copied());
        if let Some(kept) = kept {
            self.set_effort(&kept.id, previous, stored, out);
        }
    }

    fn choose_model(
        &self,
        id: &str,
        current: &ChatModelOption,
        effort: Option<&str>,
        stored: &mut Stored,
        requested: &mut Option<Requested>,
        out: &mut ChatModelPickerResponse,
    ) {
        let Some(next) = self.models.iter().find(|m| m.id == id && !m.disabled) else {
            return;
        };
        *requested = None;
        if id == current.id {
            return;
        }
        if let Some(from) = self.model {
            *requested = Some(Requested {
                from: from.to_owned(),
                to: id.to_owned(),
                previous: effort.map(str::to_owned),
                controlled_effort: self.effort.map(str::to_owned),
                owner: self.persist_key.clone(),
            });
            out.model_changed = Some(id.to_owned());
            return;
        }
        stored.model = Some(id.to_owned());
        out.model_changed = Some(id.to_owned());
        self.move_effort(next, effort, stored, out);
    }
}

/// A menu choice: a model or effort row, or a step of the slider.
enum Pick {
    Model(String),
    Effort(String),
    Slider(String),
}

/// What the open menu draws from.
struct MenuView<'p, 'a> {
    picker: &'p ChatModelPicker<'a>,
    style: ChatModelMenuStyle,
    model: &'a ChatModelOption,
    effort: Option<&'a ChatEffortOption>,
    efforts: &'p [&'a ChatEffortOption],
    slider_id: Id,
}

impl MenuView<'_, '_> {
    /// The parts in order, apart by separators in the submenus style, with the slider above the
    /// menu when the effort comes first and below it otherwise (RC-CHAT-MODEL-PICKER-5).
    fn show(&self, menu: &mut Menu<'_>) -> Option<Pick> {
        let order = part_order(&self.picker.order);
        let slider =
            self.picker.effort_display == ChatEffortDisplay::Slider && self.effort.is_some();
        let slider_first = slider && order.first() == Some(&ChatModelPickerPart::Effort);
        let mut picked = None;
        if slider_first {
            picked = picked.or(self.slider(menu));
            menu.separator();
        }
        let mut drawn = 0;
        for part in order {
            if !self.has_part(part) {
                continue;
            }
            if drawn > 0 && self.style == ChatModelMenuStyle::Submenus {
                menu.separator();
            }
            drawn += 1;
            let pick = match part {
                ChatModelPickerPart::Models => self.models_part(menu),
                ChatModelPickerPart::Effort => self.effort_part(menu),
                ChatModelPickerPart::More => self.more_part(menu),
            };
            picked = picked.or(pick);
        }
        if slider && !slider_first {
            menu.separator();
            picked = picked.or(self.slider(menu));
        }
        picked
    }

    fn has_part(&self, part: ChatModelPickerPart) -> bool {
        match part {
            ChatModelPickerPart::Models => self.common().next().is_some(),
            ChatModelPickerPart::Effort => {
                self.effort.is_some() && self.picker.effort_display == ChatEffortDisplay::Menu
            }
            ChatModelPickerPart::More => self.more().next().is_some(),
        }
    }

    fn common(&self) -> impl Iterator<Item = &ChatModelOption> {
        self.picker
            .models
            .iter()
            .filter(|m| m.group == ChatModelGroup::Common)
    }

    fn more(&self) -> impl Iterator<Item = &ChatModelOption> {
        self.picker
            .models
            .iter()
            .filter(|m| m.group == ChatModelGroup::More)
    }

    fn check_at_end(&self) -> bool {
        self.style == ChatModelMenuStyle::Submenus
    }

    /// The common models: headed "Model" in the sections style.
    fn models_part(&self, menu: &mut Menu<'_>) -> Option<Pick> {
        if self.style == ChatModelMenuStyle::Sections {
            menu.section(strings::CHAT_MODEL);
        }
        if let Some(info) = self.picker.models_info {
            menu.description(info);
        }
        let mut picked = None;
        for option in self.common() {
            picked = picked.or(self.model_row(menu, option));
        }
        picked
    }

    /// The efforts: a headed section, or an Effort row opening them in the submenus style.
    fn effort_part(&self, menu: &mut Menu<'_>) -> Option<Pick> {
        let effort = self.effort?;
        if self.style == ChatModelMenuStyle::Sections {
            menu.section(strings::CHAT_EFFORT);
            if let Some(info) = self.picker.effort_info {
                menu.description(info);
            }
            return self.effort_rows(menu);
        }
        let item = MenuItem::new(strings::CHAT_EFFORT).trailing(effort.label.clone());
        menu.submenu(item, |sub| {
            if let Some(info) = self.picker.effort_info {
                sub.description(info);
            }
            self.effort_rows(sub)
        })
        .1
        .flatten()
    }

    fn effort_rows(&self, menu: &mut Menu<'_>) -> Option<Pick> {
        let mut picked = None;
        for option in self.efforts {
            let mut item = MenuItem::new(option.label.clone())
                .checked(Some(&option.id) == self.effort.map(|e| &e.id))
                .check_at_end(self.check_at_end());
            for chip in &option.chips {
                item = item.chip(chip.badge());
            }
            if let Some(note) = &option.description {
                item = item.description(note.clone());
            }
            if menu.add(item).clicked() {
                picked = Some(Pick::Effort(option.id.clone()));
            }
        }
        picked
    }

    /// The More models row, with the current model's name while it is one of them, and its
    /// submenu.
    fn more_part(&self, menu: &mut Menu<'_>) -> Option<Pick> {
        let mut item = MenuItem::new(strings::CHAT_MORE_MODELS);
        if self.model.group == ChatModelGroup::More {
            item = item.trailing(self.model.label.clone());
        }
        menu.submenu(item, |sub| {
            if let Some(info) = self.picker.more_models_info {
                sub.description(info);
            }
            let mut picked = None;
            for option in self.more() {
                picked = picked.or(self.model_row(sub, option));
            }
            picked
        })
        .1
        .flatten()
    }

    /// A model's row: its glyph, name and chips, description or unavailable reason, shortcut.
    fn model_row(&self, menu: &mut Menu<'_>, option: &ChatModelOption) -> Option<Pick> {
        let note = if option.disabled {
            option
                .disabled_reason
                .as_ref()
                .or(option.description.as_ref())
        } else {
            option.description.as_ref()
        };
        let mut item = MenuItem::new(option.label.clone())
            .checked(option.id == self.model.id)
            .check_at_end(self.check_at_end())
            .enabled(!option.disabled)
            .focusable_when_disabled(true);
        if let Some(glyph) = option.glyph {
            item = item.glyph(glyph);
        }
        for chip in &option.chips {
            item = item.chip(chip.badge());
        }
        if let Some(note) = note {
            item = item.description(note.clone());
        }
        if let Some(shortcut) = &option.shortcut {
            item = item.shortcut(shortcut.clone());
        }
        (menu.add(item).clicked() && !option.disabled).then(|| Pick::Model(option.id.clone()))
    }

    /// The effort slider, choosing without closing the menu.
    fn slider(&self, menu: &mut Menu<'_>) -> Option<Pick> {
        let effort = self.effort?;
        let index = self
            .efforts
            .iter()
            .position(|e| e.id == effort.id)
            .unwrap_or(0);
        let step = EffortSlider {
            id: self.slider_id,
            names: self.efforts.iter().map(|e| e.label.as_str()).collect(),
            index,
            enabled: self.picker.enabled && self.picker.composer_enabled,
            info: self.picker.effort_info,
            fills: self.efforts.iter().map(|e| e.slider_fill).collect(),
            animated: self.picker.animated,
        }
        .show(menu.ui())?;
        self.efforts.get(step).map(|e| Pick::Slider(e.id.clone()))
    }
}

/// The first candidate that names one of the options.
fn find_first<'o, T: HasId>(options: &[&'o T], candidates: &[Option<&str>]) -> Option<&'o T> {
    candidates
        .iter()
        .flatten()
        .find_map(|id| options.iter().find(|option| option.id() == *id).copied())
}

trait HasId {
    fn id(&self) -> &str;
}

impl HasId for ChatModelOption {
    fn id(&self) -> &str {
        &self.id
    }
}

impl HasId for ChatEffortOption {
    fn id(&self) -> &str {
        &self.id
    }
}

/// The trigger's label: the model (medium weight) and the effort (muted) as a meta line,
/// "Balanced · High" (RC-CHAT-MODEL-PICKER-1.2).
fn trigger_text(theme: &Theme, model: &str, effort: Option<&str>) -> LayoutJob {
    let size = Size::Sm;
    let font = |weight| -> FontId { theme.control_font(size, weight) };
    let mut job = LayoutJob::default();
    let format = |font: FontId, color: Color32| TextFormat {
        font_id: font,
        color,
        ..TextFormat::default()
    };
    // `.ui-chat-model-picker__model { font-weight: medium }`; the button's color.
    job.append(
        model,
        0.0,
        format(font(Weight::Medium), Color32::PLACEHOLDER),
    );
    if let Some(effort) = effort {
        // `.ui-meta-line` separates items with a muted middle dot.
        job.append(" · ", 0.0, format(font(Weight::Regular), theme.muted()));
        job.append(effort, 0.0, format(font(Weight::Regular), theme.muted()));
    }
    job
}

/// The held choice under `id`.
fn load(ui: &Ui, id: Id, persisted: bool) -> Stored {
    #[cfg(feature = "persistence")]
    if persisted {
        return ui
            .data_mut(|d| d.get_persisted::<Stored>(id))
            .unwrap_or_default();
    }
    let _ = persisted;
    ui.data(|d| d.get_temp::<Stored>(id)).unwrap_or_default()
}

/// Keeps the held choice under `id`.
fn save(ui: &Ui, id: Id, persisted: bool, stored: &Stored) {
    ui.data_mut(|d| {
        #[cfg(feature = "persistence")]
        if persisted {
            d.insert_persisted(id, stored.clone());
            return;
        }
        let _ = persisted;
        d.insert_temp(id, stored.clone());
    });
}

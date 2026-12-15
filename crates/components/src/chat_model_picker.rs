//! Chat model picker: a compact composer control showing the model the reader's messages go to,
//! and its reasoning effort, with a menu to choose them (`specs/CHAT-MODEL-PICKER.md`).

use egui::{
    Color32, FontId, Id, Popup, PopupCloseBehavior, RectAlign, Response, Ui,
    text::{LayoutJob, TextFormat},
};
use rusty_theme::{Size, Theme, Weight};

use crate::{Button, Glyph, MenuItem, Variant, menu::show_menu_closing, strings};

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
    /// A short mark after the name in the menu, such as "New".
    pub badge: Option<String>,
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
            badge: None,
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

    /// A short mark after its name in the menu.
    #[must_use]
    pub fn badge(mut self, badge: impl Into<String>) -> Self {
        self.badge = Some(badge.into());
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
}

impl ChatEffortOption {
    /// An effort `id` named `label`.
    pub fn new(id: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            description: None,
        }
    }

    /// What it trades.
    #[must_use]
    pub fn description(mut self, description: impl Into<String>) -> Self {
        self.description = Some(description.into());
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
        }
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
            let models = self.models;
            let model_id = model.id.clone();
            let effort_id = effort.map(|e| e.id.clone());
            let picked = show_menu_closing(
                ui,
                popup,
                (Size::Md, 280.0),
                PopupCloseBehavior::CloseOnClickOutside,
                |menu| {
                    let mut picked = None;
                    menu.section(strings::CHAT_MODEL);
                    for option in models {
                        let note = if option.disabled {
                            option
                                .disabled_reason
                                .as_ref()
                                .or(option.description.as_ref())
                        } else {
                            option.description.as_ref()
                        };
                        let mut item = MenuItem::new(option.label.clone())
                            .checked(option.id == model_id)
                            .enabled(!option.disabled)
                            .focusable_when_disabled(true);
                        if let Some(glyph) = option.glyph {
                            item = item.glyph(glyph);
                        }
                        if let Some(badge) = &option.badge {
                            item = item.badge(badge.clone());
                        }
                        if let Some(note) = note {
                            item = item.description(note.clone());
                        }
                        if menu.add(item).clicked() && !option.disabled {
                            picked = Some(Pick::Model(option.id.clone()));
                        }
                    }
                    if effort_id.is_some() {
                        menu.section(strings::CHAT_EFFORT);
                        for option in &model_efforts {
                            let mut item = MenuItem::new(option.label.clone())
                                .checked(Some(&option.id) == effort_id.as_ref());
                            if let Some(note) = &option.description {
                                item = item.description(note.clone());
                            }
                            if menu.add(item).clicked() {
                                picked = Some(Pick::Effort(option.id.clone()));
                            }
                        }
                    }
                    picked
                },
            )
            .and_then(|inner| inner.inner);
            if let Some(pick) = picked {
                Popup::close_id(ui.ctx(), popup_id);
                response.request_focus();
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
                    Pick::Effort(next) => {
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

/// A menu choice.
enum Pick {
    Model(String),
    Effort(String),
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

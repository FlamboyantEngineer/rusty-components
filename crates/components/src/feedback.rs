//! Inline errors, banners, save statuses and empty states: telling the reader how an operation
//! or a surface stands (`specs/FEEDBACK.md`).

use std::borrow::Cow;

use egui::{
    Align, Color32, Frame, IdSalt, Layout, Margin, Rect, Response, RichText, Stroke, Ui, UiBuilder,
    Vec2, accesskit::Live, accesskit::Role as AkRole, pos2, vec2,
};
use rusty_theme::{Size, Theme, Weight};

use crate::{
    Button, Glyph, Spinner, Tone, Variant,
    common::{live_region, row_scope, row_with_trail},
    heading::{self, Heading},
};

/// The built-in glyph of a tone: `info`, `success`, `warning` or `error`; none for neutral.
fn tone_glyph(tone: Tone) -> Option<Glyph> {
    match tone {
        Tone::Neutral => None,
        Tone::Info => Some(Glyph::InformationCircle),
        Tone::Success => Some(Glyph::CheckCircle),
        Tone::Warning => Some(Glyph::WarningTriangle),
        Tone::Danger => Some(Glyph::ExclamationCircle),
    }
}

/// A suggested action drawn as a link after a message.
#[must_use]
#[derive(Clone, Debug)]
pub struct FeedbackAction {
    id: String,
    label: String,
    glyph: Option<Glyph>,
    pending: bool,
    enabled: bool,
}

impl FeedbackAction {
    /// An action reported as `id` when activated, labelled `label`.
    pub fn new(id: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            glyph: None,
            pending: false,
            enabled: true,
        }
    }

    /// A glyph before the label.
    pub fn glyph(mut self, glyph: Glyph) -> Self {
        self.glyph = Some(glyph);
        self
    }

    /// Draws the spinner and refuses activation while the action runs.
    pub fn pending(mut self, pending: bool) -> Self {
        self.pending = pending;
        self
    }

    /// Whether activation does anything.
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    fn button(&self, size: Size) -> Button {
        let button = Button::new(self.label.as_str())
            .variant(Variant::Link)
            .size(size)
            .pending(self.pending)
            .enabled(self.enabled);
        match self.glyph {
            Some(glyph) => button.start_glyph(glyph),
            None => button,
        }
    }
}

/// What [`InlineError::show`] and [`Banner::show`] report.
#[derive(Clone, Debug)]
pub struct FeedbackResponse {
    /// The whole message.
    pub response: Response,
    /// The Retry link was activated.
    pub retry: bool,
    /// The id of the suggested action that was activated.
    pub action: Option<String>,
    /// The dismiss button was activated (banners).
    pub dismissed: bool,
}

/// Compact feedback for a failed operation or a validation problem: a glyph, a message that is
/// the only live region, and Retry and suggested actions as links after it (RC-INLINE-ERROR-1).
#[must_use = "show it with `inline_error.show(ui)`"]
#[derive(Clone, Debug)]
pub struct InlineError {
    message: String,
    tone: Tone,
    pending: bool,
    retry: Option<FeedbackAction>,
    actions: Vec<FeedbackAction>,
}

impl InlineError {
    /// A danger message reading `message`.
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            tone: Tone::Danger,
            pending: false,
            retry: None,
            actions: Vec::new(),
        }
    }

    /// `Danger` (the default, an assertive alert), `Warning` or `Success` (polite statuses)
    /// (RC-INLINE-ERROR-2.1).
    pub fn tone(mut self, tone: Tone) -> Self {
        self.tone = tone;
        self
    }

    /// A check still running: a spinner in place of the glyph, muted, a polite status
    /// (RC-INLINE-ERROR-2.2).
    pub fn pending(mut self, pending: bool) -> Self {
        self.pending = pending;
        self
    }

    /// Draws a Retry link; [`FeedbackResponse::retry`] reports it.
    pub fn retry(mut self) -> Self {
        self.retry = Some(FeedbackAction::new("retry", "Retry"));
        self
    }

    /// Draws the Retry link as `retry` says: its label, glyph, pending or disabled state.
    pub fn retry_with(mut self, retry: FeedbackAction) -> Self {
        self.retry = Some(retry);
        self
    }

    /// One more link after the Retry link (RC-INLINE-ERROR-1.6).
    pub fn action(mut self, action: FeedbackAction) -> Self {
        self.actions.push(action);
        self
    }

    /// Shows the message.
    pub fn show(self, ui: &mut Ui) -> FeedbackResponse {
        let theme = Theme::of(ui);
        let tokens = theme.tokens;
        let color = if self.pending {
            theme.muted()
        } else {
            self.tone.color(&theme)
        };
        let font = theme.font(tokens.font_size, Weight::Regular);
        // `line-height: inherit`: the document's 1.5 (RC-THEME-3.2).
        let line_height = theme.line_height(font.size);
        let glyph = tokens.icon_size_lg;
        // padding-inline-start: glyph + 6px.
        let indent = glyph + 6.0;
        let mut retry = false;
        let mut action = None;
        let inner = ui.scope_builder(UiBuilder::new(), |ui| {
            let origin = ui.cursor().min;
            Frame::new()
                .inner_margin(Margin {
                    left: indent as i8,
                    ..Margin::ZERO
                })
                .show(ui, |ui| {
                    // Lines are as tall as the text's line box, not egui's control height.
                    ui.spacing_mut().interact_size.y = line_height;
                    ui.horizontal_wrapped(|ui| {
                        // margin-inline-end: 0.25em after each part, plus the word space.
                        ui.spacing_mut().item_spacing = vec2(tokens.font_size * 0.5, 0.0);
                        let message = ui.label(
                            RichText::new(&self.message)
                                .font(font)
                                .color(color)
                                .line_height(Some(line_height)),
                        );
                        let (role, live) = if self.tone == Tone::Danger && !self.pending {
                            (AkRole::Alert, Live::Assertive)
                        } else {
                            (AkRole::Status, Live::Polite)
                        };
                        live_region(ui, message.id, role, live);
                        crate::common::access::accesskit_node(ui.ctx(), message.id, &mut |node| {
                            node.set_label(self.message.as_str());
                        });
                        if let Some(link) = &self.retry {
                            retry = ui.add(link.button(Size::Md)).clicked();
                        }
                        for link in &self.actions {
                            if ui.add(link.button(Size::Md)).clicked() {
                                action = Some(link.id.clone());
                            }
                        }
                    });
                });
            // The glyph, decorative, centred on the first line.
            let at = Rect::from_center_size(
                pos2(origin.x + glyph / 2.0, origin.y + line_height / 2.0),
                Vec2::splat(glyph),
            );
            if self.pending {
                Spinner::new().size(glyph).color(color).paint(ui, at);
            } else if let Some(shape) = tone_glyph(self.tone) {
                shape.paint(ui.painter(), at, color);
            }
        });
        FeedbackResponse {
            response: inner.response,
            retry,
            action,
            dismissed: false,
        }
    }
}

/// A message about the state of a surface, in place: a tone glyph, a title and description that
/// are the live region, actions and a dismiss button (RC-BANNER-1, RC-BANNER-2).
#[must_use = "show it with `banner.show(ui)`"]
#[derive(Clone, Debug)]
pub struct Banner {
    id_salt: egui::IdSalt,
    title: String,
    description: String,
    tone: Tone,
    glyph: Option<Glyph>,
    tone_glyph: bool,
    dismissible: bool,
    dismiss_label: String,
    pending: bool,
    inline: bool,
    actions: Vec<FeedbackAction>,
}

impl Banner {
    /// A neutral banner; `id_salt` tells banners apart.
    pub fn new(id_salt: impl std::hash::Hash + std::fmt::Debug) -> Self {
        Self {
            id_salt: egui::IdSalt::new(id_salt),
            title: String::new(),
            description: String::new(),
            tone: Tone::Neutral,
            glyph: None,
            tone_glyph: true,
            dismissible: false,
            dismiss_label: "Dismiss".to_owned(),
            pending: false,
            inline: false,
            actions: Vec::new(),
        }
    }

    /// The title, strong; empty draws none.
    pub fn title(mut self, title: impl Into<String>) -> Self {
        self.title = title.into();
        self
    }

    /// The description; empty draws none.
    pub fn description(mut self, description: impl Into<String>) -> Self {
        self.description = description.into();
        self
    }

    /// The tone: its glyph and how urgently the message is read (RC-BANNER-1.2, RC-BANNER-2.1).
    pub fn tone(mut self, tone: Tone) -> Self {
        self.tone = tone;
        self
    }

    /// A glyph in place of the tone's own.
    pub fn glyph(mut self, glyph: Glyph) -> Self {
        self.glyph = Some(glyph);
        self
    }

    /// Draws no glyph, not even the tone's.
    pub fn without_glyph(mut self) -> Self {
        self.glyph = None;
        self.tone_glyph = false;
        self
    }

    /// Draws a dismiss button named "Dismiss" (RC-BANNER-1.3).
    pub fn dismissible(mut self, dismissible: bool) -> Self {
        self.dismissible = dismissible;
        self
    }

    /// The dismiss button's name.
    pub fn dismiss_label(mut self, label: impl Into<String>) -> Self {
        self.dismiss_label = label.into();
        self
    }

    /// A spinner in place of the glyph, and the banner marked busy (RC-BANNER-3.1).
    pub fn pending(mut self, pending: bool) -> Self {
        self.pending = pending;
        self
    }

    /// No chrome: the glyph and the text flow inline (RC-BANNER-1.4).
    pub fn inline(mut self, inline: bool) -> Self {
        self.inline = inline;
        self
    }

    /// An action after the content, drawn as a small secondary button.
    pub fn action(mut self, action: FeedbackAction) -> Self {
        self.actions.push(action);
        self
    }

    /// Shows the banner.
    pub fn show(self, ui: &mut Ui) -> FeedbackResponse {
        let theme = Theme::of(ui);
        let tokens = theme.tokens;
        let glyph = self
            .glyph
            .or_else(|| self.tone_glyph.then(|| tone_glyph(self.tone)).flatten());
        let icon = tokens.icon_size_md;
        let (fill, border) = if self.inline {
            (Color32::TRANSPARENT, Color32::TRANSPARENT)
        } else if self.tone == Tone::Neutral {
            (theme.surface(), theme.border())
        } else {
            let tone = self.tone.fill(&theme);
            (
                Theme::mix(theme.canvas(), tone, tokens.tint_subtle),
                Theme::mix(theme.canvas(), tone, tokens.tint_border),
            )
        };
        let margin = if self.inline {
            Margin::ZERO
        } else {
            // padding: 8px 12px.
            Margin::symmetric(12, 8)
        };
        let id = ui.make_persistent_id(self.id_salt);
        let mut action = None;
        let mut dismissed = false;
        let has_icon = self.pending || glyph.is_some();
        // `.ui-banner[data-entering] { animation: ref-banner-enter var(--ref-duration) ease-out }`:
        // from transparent, 4 px up (RC-BANNER-1.5).
        let frame = crate::motion::entrance(ui, id, tokens.duration, vec2(0.0, -4.0), |ui| {
            Frame::new()
                .fill(fill)
                .stroke(Stroke::new(if self.inline { 0.0 } else { 1.0 }, border))
                .corner_radius(rusty_theme::radius(tokens.radius))
                .inner_margin(margin)
                .show(ui, |ui| {
                    if self.pending {
                        crate::common::access::accesskit_node(
                            ui.ctx(),
                            ui.unique_id(),
                            &mut egui::accesskit::Node::set_busy,
                        );
                    }
                    // gap: 8px, 4px inline.
                    let gap = if self.inline { 4.0 } else { 8.0 };
                    let row = row_with_trail(
                        ui,
                        id,
                        Align::Center,
                        if has_icon { icon } else { 0.0 },
                        gap,
                        |ui| self.content(ui),
                        |ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            for link in &self.actions {
                                let button = Button::new(link.label.as_str())
                                    .size(Size::Sm)
                                    .pending(link.pending)
                                    .enabled(link.enabled);
                                if ui.add(button).clicked() {
                                    action = Some(link.id.clone());
                                }
                            }
                            if self.dismissible {
                                // margin: -4px -6px -4px 0.
                                let button =
                                    Button::icon(Glyph::XMark, self.dismiss_label.as_str())
                                        .variant(Variant::Ghost)
                                        .size(Size::Sm);
                                dismissed = ui.add(button).clicked();
                            }
                        },
                    );
                    let at = Rect::from_center_size(
                        pos2(row.min.x + icon / 2.0, row.center().y),
                        Vec2::splat(icon),
                    );
                    let tone = self.tone.color(&theme);
                    if self.pending {
                        Spinner::new().size(icon).color(tone).paint(ui, at);
                    } else if let Some(glyph) = glyph {
                        glyph.paint(ui.painter(), at, tone);
                    }
                })
        });
        FeedbackResponse {
            response: frame.response,
            retry: false,
            action,
            dismissed,
        }
    }

    /// The title and description: the live region.
    fn content(&self, ui: &mut Ui) {
        let theme = Theme::of(ui);
        let tokens = theme.tokens;
        let (role, live) = if self.tone == Tone::Danger {
            (AkRole::Alert, Live::Assertive)
        } else {
            (AkRole::Status, Live::Polite)
        };
        let label = [self.title.as_str(), self.description.as_str()]
            .into_iter()
            .filter(|text| !text.is_empty())
            .collect::<Vec<_>>()
            .join(" ");
        let builder = UiBuilder::new().accessibility_label(label);
        ui.scope_builder(builder, |ui| {
            live_region(ui, ui.unique_id(), role, live);
            ui.spacing_mut().item_spacing.y = 2.0;
            let strong = theme.font(tokens.font_size_md, Weight::Strong);
            let regular = theme.font(tokens.font_size_md, Weight::Regular);
            // `.ui-banner { line-height: 1.4 }`; an inline banner inherits the document's 1.5.
            let ratio = if self.inline { 1.5 } else { 1.4 };
            let line_height = Some(tokens.font_size_md * ratio);
            if self.inline {
                // One run of text: the title, 4 pixels, then the description.
                let mut job = egui::text::LayoutJob::default();
                let format = |font| egui::TextFormat {
                    line_height,
                    ..egui::TextFormat::simple(font, theme.text())
                };
                if !self.title.is_empty() {
                    job.append(&self.title, 0.0, format(strong));
                }
                if !self.description.is_empty() {
                    let gap = if self.title.is_empty() { 0.0 } else { 4.0 };
                    job.append(&self.description, gap, format(regular));
                }
                ui.label(job);
                return;
            }
            if !self.title.is_empty() {
                ui.label(
                    RichText::new(&self.title)
                        .font(strong)
                        .color(theme.text())
                        .line_height(line_height),
                );
            }
            if !self.description.is_empty() {
                ui.label(
                    RichText::new(&self.description)
                        .font(regular)
                        .color(theme.text())
                        .line_height(line_height),
                );
            }
        });
    }
}

/// Where an editor's changes stand (`data-phase`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum SavePhase {
    /// Nothing to say.
    #[default]
    Idle,
    /// Unsaved changes.
    Dirty,
    /// Saving.
    Saving,
    /// Saved.
    Saved,
    /// The save failed.
    Error,
    /// Offline: changes wait.
    Offline,
}

impl SavePhase {
    /// Every phase.
    pub const ALL: [Self; 6] = [
        Self::Idle,
        Self::Dirty,
        Self::Saving,
        Self::Saved,
        Self::Error,
        Self::Offline,
    ];

    /// The phase's name, as labs print it.
    pub fn name(self) -> &'static str {
        match self {
            Self::Idle => "idle",
            Self::Dirty => "dirty",
            Self::Saving => "saving",
            Self::Saved => "saved",
            Self::Error => "error",
            Self::Offline => "offline",
        }
    }

    /// The English label of the phase; none while idle.
    pub fn label(self) -> &'static str {
        match self {
            Self::Idle => "",
            Self::Dirty => "Unsaved changes",
            Self::Saving => "Saving…",
            Self::Saved => "Saved",
            Self::Error => "Not saved",
            Self::Offline => "Offline",
        }
    }

    fn glyph(self) -> Option<Glyph> {
        match self {
            Self::Saved => Some(Glyph::Check),
            Self::Error => Some(Glyph::ExclamationCircle),
            Self::Offline => Some(Glyph::SignalSlash),
            Self::Idle | Self::Dirty | Self::Saving => None,
        }
    }
}

/// When the save status last changed phase, for `hide_saved_after`.
#[derive(Clone, Copy, Debug)]
struct SaveMemory {
    phase: SavePhase,
    since: f64,
}

/// Where an editor's changes stand: a glyph and a label read politely, a Retry link after a
/// failure, and a `saved` label that can fade away (RC-SAVE-STATUS-1).
#[must_use = "show it with `save_status.show(ui)`"]
#[derive(Clone, Debug)]
pub struct SaveStatus {
    id_salt: egui::IdSalt,
    phase: SavePhase,
    labels: Vec<(SavePhase, String)>,
    retry: bool,
    hide_saved_after: Option<f32>,
}

impl SaveStatus {
    /// A status in `phase`; `id_salt` tells statuses apart.
    pub fn new(id_salt: impl std::hash::Hash + std::fmt::Debug, phase: SavePhase) -> Self {
        Self {
            id_salt: egui::IdSalt::new(id_salt),
            phase,
            labels: Vec::new(),
            retry: false,
            hide_saved_after: None,
        }
    }

    /// Reads `label` in `phase`, such as the reason a save failed.
    pub fn label(mut self, phase: SavePhase, label: impl Into<String>) -> Self {
        self.labels.push((phase, label.into()));
        self
    }

    /// Draws a Retry link in the `error` phase (RC-SAVE-STATUS-1.3).
    pub fn retry(mut self, retry: bool) -> Self {
        self.retry = retry;
        self
    }

    /// Fades the `saved` label away `seconds` after the phase becomes `saved`
    /// (RC-SAVE-STATUS-1.4).
    pub fn hide_saved_after(mut self, seconds: f32) -> Self {
        self.hide_saved_after = Some(seconds);
        self
    }

    /// Shows the status; [`FeedbackResponse::retry`] reports the Retry link.
    pub fn show(self, ui: &mut Ui) -> FeedbackResponse {
        let theme = Theme::of(ui);
        let tokens = theme.tokens;
        let id = ui.make_persistent_id(self.id_salt);
        let now = ui.input(|input| input.time);
        let memory = ui
            .data(|data| data.get_temp::<SaveMemory>(id))
            .filter(|memory| memory.phase == self.phase)
            .unwrap_or(SaveMemory {
                phase: self.phase,
                since: now,
            });
        ui.data_mut(|data| data.insert_temp(id, memory));
        // The saved label leaves on schedule, fading over --ref-duration-slow.
        let opacity = match (self.phase, self.hide_saved_after) {
            (SavePhase::Saved, Some(after)) => {
                let elapsed = (now - memory.since) as f32;
                // Reduced motion: the label leaves at once (RC-MOTION-1.3).
                let fade = if crate::motion::reduced(ui.ctx()) {
                    0.0
                } else {
                    tokens.duration_slow
                };
                if elapsed < after {
                    ui.ctx().request_repaint_after_secs(after - elapsed);
                    1.0
                } else if elapsed < after + fade {
                    ui.ctx().request_repaint();
                    1.0 - (elapsed - after) / fade
                } else {
                    0.0
                }
            }
            _ => 1.0,
        };
        // `.ui-save-status[data-entering] { animation: ref-fade var(--ref-duration) ease-out }`:
        // each new phase fades in (RC-SAVE-STATUS-1.5).
        let opacity = opacity
            * crate::motion::enter(
                ui.ctx(),
                id.with(("phase", self.phase)),
                tokens.duration,
                crate::motion::Ease::Out,
            );
        let shown = self.phase != SavePhase::Idle && opacity > 0.0;
        let label = self
            .labels
            .iter()
            .find(|(phase, _)| *phase == self.phase)
            .map_or(self.phase.label(), |(_, label)| label.as_str())
            .to_owned();
        let base = if self.phase == SavePhase::Error {
            tokens.danger.color()
        } else {
            theme.muted()
        };
        let color = base.gamma_multiply(opacity);
        let mut retry = false;
        let inner = row_scope(ui, UiBuilder::new(), Align::Center, |ui| {
            // gap: 8px between the message and Retry; 4px inside the message.
            ui.spacing_mut().item_spacing.x = 8.0;
            row_scope(ui, UiBuilder::new(), Align::Center, |ui| {
                live_region(ui, ui.unique_id(), AkRole::Status, Live::Polite);
                ui.spacing_mut().item_spacing.x = 4.0;
                if !shown {
                    return;
                }
                if let Some(glyph) = self.phase.glyph() {
                    // 14px glyph; saved draws it in the success color.
                    let (rect, _) = ui.allocate_exact_size(Vec2::splat(14.0), egui::Sense::hover());
                    let glyph_color = if self.phase == SavePhase::Saved {
                        tokens.success.color().gamma_multiply(opacity)
                    } else {
                        color
                    };
                    glyph.paint(ui.painter(), rect, glyph_color);
                }
                ui.label(
                    RichText::new(&label)
                        .font(theme.font(tokens.font_size_sm, Weight::Regular))
                        .color(color),
                );
            });
            if self.phase == SavePhase::Error && self.retry {
                let button = Button::new("Retry").variant(Variant::Link).size(Size::Xs);
                retry = ui.add(button).clicked();
            }
        });
        FeedbackResponse {
            response: inner.response,
            retry,
            action: None,
            dismissed: false,
        }
    }
}

/// Whether an empty state's content is absent, loading or failed (`data-variant`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum EmptyVariant {
    /// Loaded, with nothing to show. The default.
    #[default]
    Empty,
    /// Being fetched: a spinner, and a polite status.
    Loading,
    /// Could not load.
    Error,
}

/// The notice a list, table or panel shows in place of its content: an illustration, a heading
/// over a description and calls to action (RC-EMPTY-STATE-1).
#[must_use = "show it with `empty_state.show(ui, ..)`"]
#[derive(Clone, Debug)]
pub struct EmptyState {
    title: String,
    description: String,
    variant: EmptyVariant,
    small: bool,
    glyph: Option<Glyph>,
    heading_level: Option<u8>,
}

impl EmptyState {
    /// A notice titled `title`; an empty title draws no heading.
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            description: String::new(),
            variant: EmptyVariant::Empty,
            small: false,
            glyph: None,
            heading_level: None,
        }
    }

    /// The one-line description under the title.
    pub fn description(mut self, description: impl Into<String>) -> Self {
        self.description = description.into();
        self
    }

    /// Absent, loading or failed.
    pub fn variant(mut self, variant: EmptyVariant) -> Self {
        self.variant = variant;
        self
    }

    /// `Sm`: start-aligned with 4 pixel vertical padding for dense panels; `Md` (the default):
    /// centred with generous padding (RC-EMPTY-STATE-1.3).
    pub fn size(mut self, size: Size) -> Self {
        self.small = matches!(size, Size::Xs | Size::Sm);
        self
    }

    /// A decorative illustration over the title.
    pub fn glyph(mut self, glyph: Glyph) -> Self {
        self.glyph = Some(glyph);
        self
    }

    /// The title's heading level, 1 to 6; one below the enclosing section's by default.
    pub fn heading_level(mut self, level: u8) -> Self {
        self.heading_level = Some(level.clamp(1, 6));
        self
    }

    /// Shows the notice, with `actions` (such as buttons) under the description.
    pub fn show(self, ui: &mut Ui, actions: impl FnOnce(&mut Ui)) -> Response {
        let mut actions = Some(actions);
        self.show_dyn(ui, &mut |ui| {
            if let Some(draw) = actions.take() {
                draw(ui);
            }
        })
    }

    /// [`EmptyState::show`]'s body, compiled once for every caller's `actions`.
    fn show_dyn(self, ui: &mut Ui, actions: &mut dyn FnMut(&mut Ui)) -> Response {
        crate::common::upright(ui, |ui| self.show_dyn_upright(ui, actions))
    }

    /// [`Self::show_dyn`] in a layout that runs down from the top left.
    fn show_dyn_upright(self, ui: &mut Ui, actions: &mut dyn FnMut(&mut Ui)) -> Response {
        let theme = Theme::of(ui);
        let tokens = theme.tokens;
        let level = self
            .heading_level
            .unwrap_or_else(|| heading::next_level(ui));
        // padding: 24px 16px; sm: 4px 0.
        let margin = if self.small {
            Margin::symmetric(0, 4)
        } else {
            Margin::symmetric(16, 24)
        };
        let cross = if self.small {
            Align::Min
        } else {
            Align::Center
        };
        let label = if self.description.is_empty() {
            self.title.clone()
        } else if self.title.is_empty() {
            self.description.clone()
        } else {
            format!("{} {}", self.title, self.description)
        };
        let mut builder = UiBuilder::new().layout(Layout::top_down(cross));
        if self.variant == EmptyVariant::Loading {
            builder = builder.accessibility_label(label);
        }
        let response = Frame::new().inner_margin(margin).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.scope_builder(builder, |ui| {
                if self.variant == EmptyVariant::Loading {
                    live_region(ui, ui.unique_id(), AkRole::Status, Live::Polite);
                }
                // gap: 4px.
                ui.spacing_mut().item_spacing.y = 4.0;
                let icon = if self.small { 20.0 } else { 32.0 };
                if self.variant == EmptyVariant::Loading {
                    let (rect, _) = ui.allocate_exact_size(Vec2::splat(icon), egui::Sense::hover());
                    Spinner::new()
                        .size(icon)
                        .color(theme.muted())
                        .paint(ui, rect);
                } else if let Some(glyph) = self.glyph {
                    let (rect, _) = ui.allocate_exact_size(Vec2::splat(icon), egui::Sense::hover());
                    glyph.paint(ui.painter(), rect, theme.muted());
                    // `.ui-empty-state__icon { margin-block-end: 4px }`, none when small.
                    if !self.small {
                        ui.add_space(4.0);
                    }
                }
                if !self.title.is_empty() {
                    // `.ui-empty-state { font-style: italic }` slants the title too.
                    ui.add(
                        Heading::new(self.title.as_str(), level)
                            .font(theme.font(tokens.font_size, Weight::Strong))
                            .color(theme.text())
                            .italics(true)
                            .line_height(theme.line_height(tokens.font_size)),
                    );
                }
                if !self.description.is_empty() {
                    let text = RichText::new(&self.description)
                        .font(theme.font(tokens.font_size, Weight::Regular))
                        .color(theme.muted())
                        .italics()
                        .line_height(Some(theme.line_height(tokens.font_size)));
                    let label = if self.small {
                        egui::Label::new(text)
                    } else {
                        egui::Label::new(text).halign(Align::Center)
                    };
                    ui.add(label);
                }
                // margin-top: 8px (sm 4px); gap: 8px.
                ui.add_space(if self.small { 0.0 } else { 4.0 });
                // Centred actions start where last frame's width centres them.
                let id = ui.unique_id().with("actions-width");
                let last: f32 = ui.data(|data| data.get_temp(id)).unwrap_or(0.0);
                let offset = if self.small {
                    0.0
                } else {
                    ((ui.available_width() - last) / 2.0).max(0.0)
                };
                let row = ui.horizontal(|ui| {
                    ui.add_space(offset);
                    let start = ui.cursor().min.x;
                    ui.spacing_mut().item_spacing.x = 8.0;
                    actions(ui);
                    (ui.min_rect().max.x - start).max(0.0)
                });
                let width = row.inner;
                crate::common::keep_size(ui, id, last, width, "an empty state's actions");
            });
        });
        response.response
    }
}

/// How long a copy's outcome shows, in seconds (`feedbackDuration`, 2000 ms).
const COPY_FEEDBACK: f64 = 2.0;

/// The outcome of the last copy and when it happened.
#[derive(Clone, Copy, Debug)]
struct CopyMemory {
    copied: bool,
    at: f64,
}

/// What [`CopyButton::show`] reports.
#[derive(Clone, Debug)]
pub struct CopyResponse {
    /// The button.
    pub response: Response,
    /// The value was copied this frame.
    pub copied: bool,
}

/// An icon button that copies a value to the clipboard, shows a check while the outcome lasts
/// and reads "Copied" in a status (RC-COPY-BUTTON-1).
#[must_use = "show it with `copy_button.show(ui)`"]
#[derive(Clone, Debug)]
pub struct CopyButton<'a> {
    value: Cow<'a, str>,
    label: String,
    id_salt: Option<IdSalt>,
    variant: Variant,
    size: Size,
    enabled: bool,
}

impl<'a> CopyButton<'a> {
    /// A button that copies `value`, whitespace included. The value is read only when pressed,
    /// so a borrowed one is never copied while the button idles.
    pub fn new(value: impl Into<Cow<'a, str>>) -> Self {
        Self {
            value: value.into(),
            label: "Copy".to_owned(),
            id_salt: None,
            variant: Variant::Ghost,
            size: Size::Md,
            enabled: true,
        }
    }

    /// The button's name; "Copy" by default.
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = label.into();
        self
    }

    /// The button's variant; ghost by default.
    pub fn variant(mut self, variant: Variant) -> Self {
        self.variant = variant;
        self
    }

    /// The button's size; `Md` by default.
    pub fn size(mut self, size: Size) -> Self {
        self.size = size;
        self
    }

    /// Keys the "Copied" state by `id_salt` instead of the button's place in its parent, for a
    /// button that moves between frames.
    pub fn id_salt(mut self, id_salt: impl std::hash::Hash + std::fmt::Debug) -> Self {
        self.id_salt = Some(IdSalt::new(id_salt));
        self
    }

    /// Whether it can be pressed.
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// Shows the button. egui's clipboard always takes the text, so the failed outcome
    /// (RC-COPY-BUTTON-1.2) never shows here.
    pub fn show(self, ui: &mut Ui) -> CopyResponse {
        let theme = Theme::of(ui);
        let id = match self.id_salt {
            Some(salt) => ui.make_persistent_id(("copy-button", salt)),
            None => ui.next_auto_id().with("copy-button"),
        };
        let now = ui.input(|input| input.time);
        let memory = ui
            .data(|data| data.get_temp::<CopyMemory>(id))
            .filter(|memory| now - memory.at < COPY_FEEDBACK);
        if let Some(memory) = memory {
            ui.ctx()
                .request_repaint_after_secs((COPY_FEEDBACK - (now - memory.at)) as f32);
        }
        let (glyph, color) = match memory {
            Some(CopyMemory { copied: true, .. }) => {
                (Glyph::Check, Some(theme.tokens.success.color()))
            }
            Some(CopyMemory { copied: false, .. }) => {
                (Glyph::ExclamationCircle, Some(theme.tokens.danger.color()))
            }
            None => (Glyph::DocumentDuplicate, None),
        };
        let status = match memory {
            Some(CopyMemory { copied: true, .. }) => "Copied",
            Some(CopyMemory { copied: false, .. }) => "Copy failed",
            None => "",
        };
        let inner = row_scope(ui, UiBuilder::new(), Align::Center, |ui| {
            let response = ui.add(
                Button::icon(glyph, self.label.as_str())
                    .variant(self.variant)
                    .size(self.size)
                    .enabled(self.enabled)
                    .glyph_color(color),
            );
            // The visually hidden status that reads the outcome.
            let status_id = id.with("status");
            let status_response = ui.interact(
                Rect::from_min_size(response.rect.min, Vec2::ZERO),
                status_id,
                egui::Sense::hover(),
            );
            crate::common::access::accesskit_node(ui.ctx(), status_response.id, &mut |node| {
                node.set_label(status);
            });
            live_region(ui, status_response.id, AkRole::Status, Live::Polite);
            response
        });
        let response = inner.inner;
        let copied = response.clicked();
        if copied {
            ui.ctx().copy_text(self.value.into_owned());
            ui.data_mut(|data| {
                data.insert_temp(
                    id,
                    CopyMemory {
                        copied: true,
                        at: now,
                    },
                )
            });
        }
        CopyResponse { response, copied }
    }
}

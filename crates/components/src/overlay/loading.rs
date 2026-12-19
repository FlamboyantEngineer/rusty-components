//! Loading card, loading overlay and loading region (`specs/LOADING-OVERLAY.md`).

use crate::common::access::{accesskit_node, info_labeled};
use egui::{
    Align2, Area, Id, Margin, Order, Rect, Response, Sense, Stroke, Ui, UiBuilder,
    accesskit::{Live, Role},
    vec2,
};
use rusty_theme::{Size, Theme, Weight};

use crate::ProgressBar;

/// How a loading overlay draws (`presentation`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum LoadingPresentation {
    /// The scrim with the status card centred on it: the default.
    #[default]
    Card,
    /// The scrim alone, hidden from assistive technology, for a secondary region that loads with
    /// a primary one.
    Scrim,
}

/// The status card: what is loading, how far it got and what it is doing now (RC-LOADING-1).
#[derive(Clone, Debug, PartialEq)]
#[must_use = "add it with `ui.add(card)`"]
pub struct LoadingCard {
    label: String,
    progress: Option<f32>,
    progress_label: Option<String>,
    description: Option<String>,
    hint: Option<String>,
    step: Option<(u32, u32)>,
}

impl Default for LoadingCard {
    fn default() -> Self {
        Self::new()
    }
}

impl LoadingCard {
    /// A card labelled "Loading", with an indeterminate bar.
    pub fn new() -> Self {
        Self {
            label: "Loading".to_owned(),
            progress: None,
            progress_label: None,
            description: None,
            hint: None,
            step: None,
        }
    }

    /// What is loading (the provider's `loading` string by default).
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = label.into();
        self
    }

    /// Measured progress from 0 to 1: the bar fills and the header shows the whole percentage
    /// (RC-LOADING-1.2). Without it the bar is indeterminate.
    pub fn progress(mut self, value: f32) -> Self {
        self.progress = Some(value.clamp(0.0, 1.0));
        self
    }

    /// Names the bar (`progress['aria-label']`); the card's label by default.
    pub fn progress_label(mut self, label: impl Into<String>) -> Self {
        self.progress_label = Some(label.into());
        self
    }

    /// A description under the bar.
    pub fn description(mut self, description: impl Into<String>) -> Self {
        self.description = Some(description.into());
        self
    }

    /// What it is doing now, in the footer, cut to one line with the full text in a tooltip.
    pub fn hint(mut self, hint: impl Into<String>) -> Self {
        self.hint = Some(hint.into());
        self
    }

    /// `current` of `total` phases, in the footer; shown only when `current` is between 1 and
    /// `total` (RC-LOADING-1.3).
    pub fn step(mut self, current: u32, total: u32) -> Self {
        self.step = Some((current, total));
        self
    }

    fn step_text(&self) -> Option<String> {
        self.step
            .filter(|(current, total)| *current >= 1 && current <= total)
            .map(|(current, total)| format!("{current} of {total}"))
    }
}

impl egui::Widget for LoadingCard {
    fn ui(self, ui: &mut Ui) -> Response {
        let theme = Theme::of(ui);
        let tokens = theme.tokens;
        // `.ui-loading-card`: min(100%, 400px) wide, padding 16px, 8 px gaps.
        let width = ui.available_width().min(400.0);
        let small = theme.font(tokens.font_size_sm, Weight::Regular);
        let inner = egui::Frame::new()
            .fill(theme.raised())
            .stroke(Stroke::new(1.0, theme.border()))
            .corner_radius(rusty_theme::radius(tokens.radius))
            .shadow(rusty_theme::shadow(&theme))
            .inner_margin(Margin::same(16))
            .show(ui, |ui| {
                ui.set_width(width - 32.0);
                ui.spacing_mut().item_spacing.y = 8.0;
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new(&self.label)
                            .font(theme.font(tokens.font_size, Weight::Strong))
                            .color(theme.text()),
                    );
                    if let Some(value) = self.progress {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(
                                egui::RichText::new(format!("{}%", (value * 100.0).round()))
                                    .font(small.clone())
                                    .color(theme.muted()),
                            );
                        });
                    }
                });
                let bar = match self.progress {
                    Some(value) => ProgressBar::new(value),
                    None => ProgressBar::indeterminate(),
                };
                let name = self
                    .progress_label
                    .clone()
                    .unwrap_or_else(|| self.label.clone());
                // `showValueLabel={false}`: the overlay's label already says what is loading.
                let bar = ui.add(bar.size(Size::Md).show_value(false));
                info_labeled(&bar, Role::ProgressIndicator, true, &name);
                if let Some(description) = &self.description {
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(description)
                                .font(theme.font(tokens.font_size, Weight::Regular))
                                .color(theme.muted()),
                        )
                        .wrap(),
                    );
                }
                let step = self.step_text();
                if self.hint.is_some() || step.is_some() {
                    ui.horizontal(|ui| {
                        if let Some(hint) = &self.hint {
                            let reserve = if step.is_some() { 64.0 } else { 0.0 };
                            ui.allocate_ui(vec2(ui.available_width() - reserve, 0.0), |ui| {
                                ui.add(
                                    egui::Label::new(
                                        egui::RichText::new(hint)
                                            .font(small.clone())
                                            .color(theme.muted()),
                                    )
                                    .truncate(),
                                );
                            });
                        }
                        if let Some(step) = &step {
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    ui.label(
                                        egui::RichText::new(step)
                                            .font(small.clone())
                                            .color(theme.muted()),
                                    );
                                },
                            );
                        }
                    });
                }
            });
        let response = inner.response;
        // A polite status whose label and description are the announcement (RC-LOADING-1.4).
        let announcement = match &self.description {
            Some(description) => format!("{} {description}", self.label),
            None => self.label.clone(),
        };
        info_labeled(&response, Role::Status, true, &announcement);
        accesskit_node(ui.ctx(), response.id, &mut |node| {
            node.set_live(Live::Polite);
        });
        response
    }
}

/// Covers `rect` with the loading scrim (`--ref-canvas` at `--ref-tint-solid`) and, as a card
/// presentation, centres `card` on it (RC-LOADING-2.1). Presses on the cover go nowhere. What
/// this layer painted inside `rect` before the overlay shows blurred beneath the scrim
/// (`--ref-scrim-blur`, RC-LOADING-2.4).
pub fn loading_overlay(
    ui: &mut Ui,
    id: Id,
    rect: Rect,
    card: &LoadingCard,
    presentation: LoadingPresentation,
    opacity: f32,
) {
    let theme = Theme::of(ui);
    let tokens = theme.tokens;
    ui.interact(rect, id.with("cover"), Sense::CLICK | Sense::DRAG);
    let upto = ui.painter().add(egui::Shape::Noop);
    super::backdrop::blur_painted(
        ui.ctx(),
        ui.layer_id(),
        upto,
        rect,
        tokens.scrim_blur * opacity,
    );
    let scrim = theme
        .canvas()
        .gamma_multiply(tokens.tint_solid)
        .gamma_multiply(opacity);
    ui.painter().rect_filled(rect, 0.0, scrim);
    if presentation == LoadingPresentation::Scrim {
        return;
    }
    // `.ui-loading-overlay`: padding 16px; the card centred.
    let size_id = id.with("card-size");
    let size = ui
        .data(|data| data.get_temp::<egui::Vec2>(size_id))
        .unwrap_or(vec2(400.0_f32.min(rect.width() - 32.0), 100.0));
    let at = Rect::from_center_size(rect.center(), size);
    let mut child = ui.new_child(
        UiBuilder::new()
            .id_salt(id.with("card"))
            .max_rect(Rect::from_min_size(
                at.min,
                vec2((rect.width() - 32.0).clamp(0.0, 400.0), rect.height()),
            ))
            .layout(egui::Layout::top_down(egui::Align::Min)),
    );
    child.set_opacity(opacity);
    let response = child.add(card.clone());
    ui.data_mut(|data| data.insert_temp(size_id, response.rect.size()));
}

/// A region that blocks its content while `loading`: the content is disabled and busy, and the
/// overlay covers it (RC-LOADING-3).
#[must_use = "show it with `.show(ui, |ui| …)`"]
pub struct LoadingRegion {
    id: Id,
    loading: bool,
    delay: u64,
    card: LoadingCard,
    presentation: LoadingPresentation,
    fullscreen: bool,
}

impl LoadingRegion {
    /// A region keyed by `id_salt`.
    pub fn new(id_salt: impl std::hash::Hash + std::fmt::Debug) -> Self {
        Self {
            id: Id::unique(id_salt),
            loading: false,
            delay: 0,
            card: LoadingCard::new(),
            presentation: LoadingPresentation::Card,
            fullscreen: false,
        }
    }

    /// Whether the work it depends on runs (`isLoading`).
    pub fn loading(mut self, loading: bool) -> Self {
        self.loading = loading;
        self
    }

    /// Milliseconds loading must last before the region blocks; shorter loading never shows
    /// the overlay (RC-LOADING-3.2).
    pub fn delay(mut self, delay: u64) -> Self {
        self.delay = delay;
        self
    }

    /// The status card the overlay shows.
    pub fn card(mut self, card: LoadingCard) -> Self {
        self.card = card;
        self
    }

    /// The overlay's presentation.
    pub fn presentation(mut self, presentation: LoadingPresentation) -> Self {
        self.presentation = presentation;
        self
    }

    /// Covers the whole window above every modal instead of the region (RC-LOADING-2.3).
    pub fn fullscreen(mut self, fullscreen: bool) -> Self {
        self.fullscreen = fullscreen;
        self
    }

    /// Draws `content`, blocked while loading. Returns the content's result and whether the region
    /// blocks it now.
    pub fn show<R>(self, ui: &mut Ui, content: impl FnOnce(&mut Ui) -> R) -> (R, bool) {
        let id = ui.make_persistent_id(self.id);
        let now = ui.input(|input| input.time);
        let since_id = id.with("since");
        let since = if self.loading {
            let since = ui
                .data(|data| data.get_temp::<f64>(since_id))
                .unwrap_or(now);
            ui.data_mut(|data| data.insert_temp(since_id, since));
            Some(since)
        } else {
            ui.data_mut(|data| data.remove_temp::<f64>(since_id));
            None
        };
        let delay = self.delay as f64 / 1000.0;
        let blocking = since.is_some_and(|since| now - since >= delay);
        if let Some(since) = since
            && !blocking
        {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_secs_f64(since + delay - now));
        }
        let theme = Theme::of(ui);
        // `.ui-loading-overlay { transition: opacity var(--ref-duration) }`.
        let opacity = crate::motion::toggle(
            ui.ctx(),
            id.with("cover"),
            blocking,
            theme.tokens.duration,
            crate::motion::Ease::Smooth,
        );
        let inner = ui.scope(|ui| {
            if blocking {
                ui.disable();
            }
            content(ui)
        });
        let rect = inner.response.rect;
        if blocking {
            accesskit_node(
                ui.ctx(),
                inner.response.id,
                &mut egui::accesskit::Node::set_busy,
            );
        }
        if opacity > 0.0 {
            if self.fullscreen {
                let screen = ui.ctx().content_rect();
                let area = Area::new(id.with("fullscreen"))
                    .order(Order::Foreground)
                    .fixed_pos(screen.min)
                    .pivot(Align2::LEFT_TOP)
                    .constrain(false)
                    .interactable(true);
                super::trap_focus(ui.ctx(), area.layer());
                // The whole window shows blurred under it, whatever is painted later this pass.
                super::backdrop::blur_below(
                    ui.ctx(),
                    area.layer(),
                    theme.tokens.scrim_blur * opacity,
                );
                area.show(ui.ctx(), |ui| {
                    loading_overlay(ui, id, screen, &self.card, self.presentation, opacity);
                });
            } else {
                loading_overlay(ui, id, rect, &self.card, self.presentation, opacity);
            }
        }
        (inner.inner, blocking)
    }
}

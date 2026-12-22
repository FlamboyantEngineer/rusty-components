//! Rating field and rating: rating with glyphs in whole or half steps, and showing a score as
//! glyphs filled up to it (`specs/RATING-FIELD.md`, after ui-components' `RatingField` and
//! `Rating`).

use egui::{
    CursorIcon, Id, Key, PointerButton, Rect, Response, Role, Sense, Ui, Widget, WidgetInfo,
    accesskit, pos2, vec2,
};
use rusty_theme::{Size, Theme};

use crate::{
    Glyph,
    choice::paint_focus_outline,
    common::focus_visible,
    field::Issue,
    field_value::{
        Check, Control, ControlState, FieldOptions, PickResponse, PickRules, Saved,
        field_option_setters, show_pick_field,
    },
    strings,
};

/// The most glyphs a rating draws (RC-RATING-FIELD-1.2).
pub const RATING_MAX: u32 = 10;

/// The steps a rating field picks in (`step`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum RatingStep {
    /// One radio per glyph: the default.
    #[default]
    Whole,
    /// Two radios per glyph, its half and the whole glyph.
    Half,
}

impl RatingStep {
    fn size(self) -> f64 {
        match self {
            Self::Whole => 1.0,
            Self::Half => 0.5,
        }
    }
}

/// `maxValue` rounded to a whole number from 1 to [`RATING_MAX`].
fn bounded_max(max: f64) -> u32 {
    if max.is_finite() {
        // SAFETY of the cast: the value is clamped into 1..=10 first.
        max.round().clamp(1.0, f64::from(RATING_MAX)) as u32
    } else {
        5
    }
}

/// The pick a given value reads as: rounded to the step, bounded to the maximum; zero, a value
/// below one step and a non-finite number pick none (RC-RATING-FIELD-1.3).
pub fn rating_pick(value: Option<f64>, step: RatingStep, max: u32) -> Option<f64> {
    let value = value.filter(|value| value.is_finite())?;
    let step = step.size();
    let picked = ((value / step).round() * step).min(f64::from(max));
    (picked >= step).then_some(picked)
}

/// What a glyph position shows of a value: its filled share from 0 to 1.
fn share(value: Option<f64>, index: u32) -> f32 {
    // SAFETY of the cast: the share is clamped into 0..=1.
    value.map_or(0.0, |value| {
        (value - f64::from(index)).clamp(0.0, 1.0) as f32
    })
}

/// Paints one glyph position: the outline where the fill is not, the filled glyph clipped to
/// `share` from the start (`clip-path: inset(0 calc(100% - share) 0 0)`).
fn paint_item(
    ui: &Ui,
    rect: Rect,
    share: f32,
    glyphs: (Glyph, Glyph),
    theme: &Theme,
    enabled: bool,
) {
    let (icon, empty_icon) = glyphs;
    let fade = |color| {
        if enabled {
            color
        } else {
            theme.disabled(color)
        }
    };
    let split = rect.min.x + rect.width() * share;
    if share < 1.0 {
        let clip = Rect::from_min_max(pos2(split, rect.min.y), rect.max);
        empty_icon.paint(
            &ui.painter().with_clip_rect(clip),
            rect,
            fade(theme.muted()),
        );
    }
    if share > 0.0 {
        let clip = Rect::from_min_max(rect.min, pos2(split, rect.max.y));
        icon.paint_filled(
            &ui.painter().with_clip_rect(clip),
            rect,
            fade(theme.tokens.warning_fill.color()),
        );
    }
}

/// A labelled field that rates with glyphs, as ui-components' `RatingField`
/// (RC-RATING-FIELD-1): a radio group whose arrow keys step through the ratings, with a hover
/// preview; every pick commits.
///
/// ```no_run
/// # egui::__run_test_ui(|ui| {
/// # let mut stars = Some(3.0);
/// use rusty_components::RatingField;
/// RatingField::new("Your rating", &mut stars).show(ui);
/// # });
/// ```
#[must_use = "show it with `.show(ui)`"]
pub struct RatingField<'a> {
    options: FieldOptions,
    value: &'a mut Option<f64>,
    committed: Option<Saved<Option<f64>>>,
    max: u32,
    step: RatingStep,
    icon: Glyph,
    empty_icon: Option<Glyph>,
    validate: Option<Check<'a, Option<f64>>>,
}

impl<'a> RatingField<'a> {
    /// A field named `label` editing the rating in `value`; `None` while there is none.
    pub fn new(label: impl Into<String>, value: &'a mut Option<f64>) -> Self {
        Self {
            options: FieldOptions::new(label.into()),
            value,
            committed: None,
            max: 5,
            step: RatingStep::Whole,
            icon: Glyph::Star,
            empty_icon: None,
            validate: None,
        }
    }

    field_option_setters!();

    /// The highest rating and the number of glyphs: 5 by default, rounded into 1 to 10.
    pub fn max_value(mut self, max: f64) -> Self {
        self.max = bounded_max(max);
        self
    }

    /// Whole or half steps.
    pub fn step(mut self, step: RatingStep) -> Self {
        self.step = step;
        self
    }

    /// The glyph every position draws; a star by default.
    pub fn icon(mut self, icon: Glyph) -> Self {
        self.icon = icon;
        self
    }

    /// A different glyph for the empty layer.
    pub fn empty_icon(mut self, icon: Glyph) -> Self {
        self.empty_icon = Some(icon);
        self
    }

    /// The saved rating, which the field shows dirty against and restores.
    pub fn committed(mut self, committed: Option<f64>) -> Self {
        self.committed = Some(Saved(committed));
        self
    }

    /// The caller's check of the rating.
    pub fn validate(mut self, validate: impl Fn(Option<f64>) -> Vec<Issue> + 'a) -> Self {
        self.validate = Some(Box::new(validate));
        self
    }

    /// Draws the field.
    pub fn show(self, ui: &mut Ui) -> PickResponse<Option<f64>> {
        let (step, max) = (self.step, self.max);
        // The field works on the pick; the caller's number stays until the reader picks
        // (RC-RATING-FIELD-1.3).
        let mut value = rating_pick(*self.value, step, max);
        let saved = self.committed.map(|saved| saved.0);
        let committed = saved.map(|saved| rating_pick(saved, step, max));
        let empty = |value: &Option<f64>| value.is_none();
        let validate = &self.validate;
        let issues = |value: &Option<f64>| {
            validate
                .as_ref()
                .map(|validate| validate(*value))
                .unwrap_or_default()
        };
        let rules = PickRules {
            empty: &empty,
            issues: &issues,
            pending: false,
        };
        let look = RatingLook {
            max,
            step,
            glyphs: (self.icon, self.empty_icon.unwrap_or(self.icon)),
            size: self.options.size,
        };
        let response = show_pick_field(
            ui,
            &self.options,
            &mut value,
            committed.as_ref(),
            &rules,
            |ui, context, value, state| look.radios(ui, context.control_id, *value, state),
        );
        if response.restored {
            *self.value = saved.flatten();
        } else if response.changed {
            *self.value = value;
        }
        response
    }
}

struct RatingLook {
    max: u32,
    step: RatingStep,
    glyphs: (Glyph, Glyph),
    size: Size,
}

impl RatingLook {
    /// `--ref-rating-field-size`: 16, 20, 24 and 28 pixels.
    fn side(&self) -> f32 {
        match self.size {
            Size::Xs => 16.0,
            Size::Sm => 20.0,
            Size::Md => 24.0,
            Size::Lg => 28.0,
        }
    }

    fn ratings(&self) -> Vec<f64> {
        let step = self.step.size();
        let count = (f64::from(self.max) / step).round() as u32;
        (1..=count).map(|index| f64::from(index) * step).collect()
    }

    fn radios(
        &self,
        ui: &mut Ui,
        id: Id,
        value: Option<f64>,
        state: ControlState,
    ) -> Control<Option<f64>> {
        let theme = Theme::of(ui);
        let side = self.side();
        // `.ui-rating-field__group { gap: 2px }`.
        let gap = 2.0;
        let max = self.max;
        let width = max as f32 * side + (max.saturating_sub(1)) as f32 * gap;
        let height = self.size.control_height(theme.tokens).max(side);
        let (group_rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
        let ratings = self.ratings();
        let picked_index =
            value.and_then(|value| ratings.iter().position(|r| (r - value).abs() < 1e-9));
        let radio_id = |index: usize| id.with(("rating", index));
        let focused = ui.memory(|memory| {
            let focused = memory.focused()?;
            (0..ratings.len()).find(|index| focused == radio_id(*index))
        });
        // Tab reaches the picked rating, or the lowest (RC-RATING-FIELD-2.2).
        let stop = focused.or(picked_index).unwrap_or(0);
        let item_rect = |index: u32| {
            Rect::from_min_size(
                pos2(
                    group_rect.min.x + index as f32 * (side + gap),
                    group_rect.center().y - side / 2.0,
                ),
                vec2(side, side),
            )
        };
        let mut pick = None;
        let mut preview = None;
        let mut focus_within = false;
        let mut focus_rect = None;
        let mut move_to = None;
        for (index, rating) in ratings.iter().enumerate() {
            // The glyph a rating ends on, and the half of it a half rating covers.
            let glyph = (rating.ceil() as u32).saturating_sub(1);
            let item = item_rect(glyph);
            let half = self.step == RatingStep::Half && rating.fract() != 0.0;
            let rect = match self.step {
                RatingStep::Whole => item,
                RatingStep::Half if half => {
                    Rect::from_min_max(item.min, pos2(item.center().x, item.max.y))
                }
                RatingStep::Half => Rect::from_min_max(pos2(item.center().x, item.min.y), item.max),
            };
            let sense = if !state.enabled {
                Sense::hover()
            } else if stop == index {
                Sense::click()
            } else {
                Sense::CLICK
            };
            let response = ui.interact(rect, radio_id(index), sense);
            let selected = picked_index == Some(index);
            let name = strings::rating_value(*rating, max);
            let enabled = state.enabled;
            response
                .widget_info(|| WidgetInfo::selected(Role::RadioButton, enabled, selected, &name));
            // A mouse or pen previews; a read-only or disabled field previews nothing.
            if response.hovered() && !state.locked {
                preview = Some(*rating);
            }
            if response.clicked_by(PointerButton::Primary) || response.clicked() {
                if !state.locked {
                    pick = Some(Some(*rating));
                }
                ui.memory_mut(|memory| memory.request_focus(radio_id(index)));
            }
            if response.has_focus() {
                focus_within = true;
                if focus_visible(&response) {
                    focus_rect = Some(item);
                }
                crate::fit::hold_arrows_of(ui, radio_id(index));
                let direction = ui.input(|input| {
                    if input.key_pressed(Key::ArrowRight) || input.key_pressed(Key::ArrowUp) {
                        Some(1)
                    } else if input.key_pressed(Key::ArrowLeft) || input.key_pressed(Key::ArrowDown)
                    {
                        Some(-1)
                    } else {
                        None
                    }
                });
                if let Some(direction) = direction {
                    let count = ratings.len();
                    move_to = Some(if direction > 0 {
                        (index + 1).min(count - 1)
                    } else {
                        index.saturating_sub(1)
                    });
                }
            }
            if state.enabled && !state.locked {
                let _ = response.on_hover_cursor(CursorIcon::PointingHand);
            }
        }
        if let Some(next) = move_to {
            ui.memory_mut(|memory| memory.request_focus(radio_id(next)));
            if !state.locked {
                pick = Some(ratings.get(next).copied());
            }
        }
        let shown = preview.or(pick.flatten()).or(value);
        for glyph in 0..max {
            paint_item(
                ui,
                item_rect(glyph),
                share(shown, glyph),
                self.glyphs,
                &theme,
                state.enabled,
            );
        }
        if let Some(rect) = focus_rect {
            paint_focus_outline(
                ui,
                rect,
                rusty_theme::radius(theme.tokens.radius_sm),
                &theme,
            );
        }
        let response = ui.interact(group_rect, id, Sense::hover());
        ui.ctx()
            .accesskit_node_builder(id, |node| node.set_role(accesskit::Role::RadioGroup));
        Control {
            response,
            pick,
            focus_within,
            stop: Some(radio_id(stop)),
            name: None,
        }
    }
}

/// A score shown as glyphs filled up to it, fractions included, read as one image named by the
/// score, as ui-components' `Rating` (RC-RATING-FIELD-4). It takes no Tab stop.
#[must_use = "add it with `ui.add(rating)`"]
pub struct Rating {
    value: Option<f64>,
    max: u32,
    size: Size,
    icon: Glyph,
    empty_icon: Option<Glyph>,
    value_label: Option<String>,
}

impl Rating {
    /// A rating of `value`; `None` shows no score.
    pub fn new(value: Option<f64>) -> Self {
        Self {
            value,
            max: 5,
            size: Size::Md,
            icon: Glyph::Star,
            empty_icon: None,
            value_label: None,
        }
    }

    /// The highest score and the number of glyphs: 5 by default, rounded into 1 to 10.
    pub fn max_value(mut self, max: f64) -> Self {
        self.max = bounded_max(max);
        self
    }

    /// `sm`, `md` (the default) or `lg`.
    pub fn size(mut self, size: Size) -> Self {
        self.size = size;
        self
    }

    /// The glyph every position draws; a star by default.
    pub fn icon(mut self, icon: Glyph) -> Self {
        self.icon = icon;
        self
    }

    /// A different glyph for the empty layer.
    pub fn empty_icon(mut self, icon: Glyph) -> Self {
        self.empty_icon = Some(icon);
        self
    }

    /// Replaces the spoken score (`4.3 out of 5, 120 reviews`).
    pub fn value_label(mut self, label: impl Into<String>) -> Self {
        self.value_label = Some(label.into());
        self
    }

    /// The spoken name: the value label, the score, or "No rating".
    pub fn name(&self) -> String {
        let value = self
            .value
            .filter(|value| value.is_finite())
            .map(|value| value.clamp(0.0, f64::from(self.max)));
        // A blank label names nothing (RC-RATING-FIELD-4.1).
        let label = self
            .value_label
            .as_ref()
            .filter(|label| !label.trim().is_empty());
        match (label, value) {
            (Some(label), _) => label.clone(),
            (None, Some(value)) => strings::rating_value(value, self.max),
            (None, None) => strings::RATING_NONE.to_owned(),
        }
    }
}

impl Widget for Rating {
    fn ui(self, ui: &mut Ui) -> Response {
        let theme = Theme::of(ui);
        // `.ui-rating { --ref-rating-field-size: 20px; gap: 2px }`, 16 small and 24 large.
        let side = match self.size {
            Size::Xs | Size::Sm => 16.0,
            Size::Md => 20.0,
            Size::Lg => 24.0,
        };
        let gap = 2.0;
        let max = self.max;
        let width = max as f32 * side + max.saturating_sub(1) as f32 * gap;
        let (rect, response) = ui.allocate_exact_size(vec2(width, side), Sense::hover());
        let value = self
            .value
            .filter(|value| value.is_finite())
            .map(|value| value.clamp(0.0, f64::from(max)));
        let glyphs = (self.icon, self.empty_icon.unwrap_or(self.icon));
        for glyph in 0..max {
            let item = Rect::from_min_size(
                pos2(rect.min.x + glyph as f32 * (side + gap), rect.min.y),
                vec2(side, side),
            );
            paint_item(
                ui,
                item,
                share(value, glyph),
                glyphs,
                &theme,
                ui.is_enabled(),
            );
        }
        let name = self.name();
        response.widget_info(|| WidgetInfo::labeled(Role::Image, true, &name));
        response
    }
}

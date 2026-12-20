//! The Set range dialog of a y axis (RC-CHART-15.10).

use egui::text::{CCursor, CCursorRange};
use egui::text_edit::TextEditState;
use egui::{Id, Ui};

use super::LinkedMemory;
use super::channel::LinkedChannel;
use crate::chart::viewport::AxisScale;
use crate::{Decimal, Density, Dialog, DialogAction, DialogActionKind, DialogSize, NumberField};

/// The bounds a reader is typing for one axis.
#[derive(Clone, Debug)]
pub(crate) struct RangeDraft {
    channel: String,
    title: String,
    log: bool,
    min: Option<Decimal>,
    max: Option<Decimal>,
    open: bool,
    /// Passes since the dialog opened, while the minimum still takes focus.
    opening: u8,
}

/// The passes the minimum asks for focus on: the dialog moves focus in during its first ones.
const OPENING_PASSES: u8 = 4;

/// A value as the fields first show it: four significant digits, as an axis writes it.
fn decimal(value: f64) -> Option<Decimal> {
    if !value.is_finite() {
        return None;
    }
    let magnitude = if value == 0.0 {
        0
    } else {
        value.abs().log10().ceil() as i32
    };
    let places = (4 - magnitude).clamp(0, 12) as usize;
    format!("{value:.places$}").parse().ok()
}

/// Focuses the field's text and selects it, so typing replaces the bound.
fn focus_all(ui: &Ui, control: Id, value: Option<Decimal>) {
    let length = value.map_or(0, |value| value.to_string().chars().count());
    ui.memory_mut(|memory| memory.request_focus(control));
    let mut state = TextEditState::load(ui.ctx(), control).unwrap_or_default();
    state.cursor.set_char_range(Some(CCursorRange::two(
        CCursor::new(0),
        CCursor::new(length),
    )));
    state.store(ui.ctx(), control);
}

fn number(value: Decimal) -> Option<f64> {
    value
        .to_string()
        .parse()
        .ok()
        .filter(|value: &f64| value.is_finite())
}

impl RangeDraft {
    /// A draft for `channel`, starting from the range it shows.
    pub fn new(channel: &LinkedChannel, shown: (f64, f64)) -> Self {
        Self {
            channel: channel.id.clone(),
            title: channel.title(),
            log: channel.y_scale == AxisScale::Log,
            min: decimal(shown.0),
            max: decimal(shown.1),
            open: true,
            opening: 0,
        }
    }

    /// What is wrong with the bounds, if anything.
    fn problem(&self) -> Option<&'static str> {
        let (Some(min), Some(max)) = (self.min.and_then(number), self.max.and_then(number)) else {
            return Some("Enter a minimum and a maximum.");
        };
        if min >= max {
            return Some("The minimum must be below the maximum.");
        }
        if self.log && min <= 0.0 {
            return Some("A logarithmic axis starts above zero.");
        }
        None
    }
}

/// Shows the open Set range dialog; Apply keeps the bounds as the axis's y range.
pub(crate) fn dialog(ui: &Ui, id: Id, linked: &mut LinkedMemory) {
    let Some(mut draft) = linked.range_dialog.take() else {
        return;
    };
    let problem = draft.problem();
    let mut open = draft.open;
    let response = Dialog::new(id.with("set-range"))
        .title("Set range")
        .description(format!("The visible range of the {} axis.", draft.title))
        .primary_action(DialogAction::new("Apply").enabled(problem.is_none()))
        .error(problem.filter(|_| draft.min.is_some() || draft.max.is_some()))
        .size(DialogSize::Sm)
        .show(ui.ctx(), &mut open, |ui, _| {
            // The two bounds side by side, the gap of `.ui-dialog__body` fields (12px).
            let width = (ui.available_width() - 12.0) / 2.0;
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 12.0;
                let min = NumberField::new("Minimum", &mut draft.min)
                    .density(Density::Compact)
                    .width(width)
                    .show(ui);
                NumberField::new("Maximum", &mut draft.max)
                    .density(Density::Compact)
                    .width(width)
                    .show(ui);
                if draft.opening < OPENING_PASSES {
                    focus_all(ui, min.response.id, draft.min);
                    draft.opening += 1;
                }
            });
        });
    if response.action == Some(DialogActionKind::Primary)
        && draft.problem().is_none()
        && let (Some(min), Some(max)) = (draft.min.and_then(number), draft.max.and_then(number))
    {
        linked.set_y_range(&draft.channel, Some((min, max)));
        open = false;
    }
    draft.open = open;
    if open {
        linked.range_dialog = Some(draft);
    }
}

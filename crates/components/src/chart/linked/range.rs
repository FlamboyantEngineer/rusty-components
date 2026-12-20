//! The Set range dialog of a y axis (RC-CHART-15.10).

use egui::{Id, Ui};

use super::LinkedMemory;
use super::channel::LinkedChannel;
use crate::chart::viewport::AxisScale;
use crate::{Decimal, Dialog, DialogAction, DialogActionKind, NumberField};

/// The bounds a reader is typing for one axis.
#[derive(Clone, Debug)]
pub(crate) struct RangeDraft {
    channel: String,
    title: String,
    log: bool,
    min: Option<Decimal>,
    max: Option<Decimal>,
    open: bool,
}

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
        .show(ui.ctx(), &mut open, |ui, _| {
            NumberField::new("Minimum", &mut draft.min).show(ui);
            ui.add_space(8.0);
            NumberField::new("Maximum", &mut draft.max).show(ui);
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

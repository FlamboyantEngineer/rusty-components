//! Accessibility information without a compiled copy per call site.
//!
//! egui's `Response::widget_info` and `Context::accesskit_node_builder` are generic over their
//! closure and inline it several times, so each call compiles about 1.2 KB of egui. These take the
//! closure as `&dyn`, so egui's body is compiled once; the closure still only runs when egui asks
//! (an interaction, or a screen reader attached), so build names inside it. Library code calls
//! these, not egui's own.

use egui::{Context, Id, Response, WidgetInfo, accesskit};

/// [`Response::widget_info`] compiled once: `make` runs only when egui needs the information. A
/// widget describes itself whether or not it is on screen, so this is also where the views around
/// it scroll to it when it takes focus (RC-FOCUS-1.3).
pub fn widget_info(response: &Response, make: &dyn Fn() -> WidgetInfo) {
    super::reveal_focus(response);
    response.widget_info(make);
}

/// egui's own description, compiled once: [`widget_info`] without the scrolling to what takes focus.
pub(crate) trait Describe {
    /// [`Response::widget_info`]: `make` runs only when egui needs the information.
    fn describe(&self, make: &dyn Fn() -> WidgetInfo);
}

impl Describe for Response {
    fn describe(&self, make: &dyn Fn() -> WidgetInfo) {
        self.widget_info(make);
    }
}

/// The widget's role, whether it is enabled and its accessible name:
/// `WidgetInfo::labeled(role, enabled, label)`.
pub fn info_labeled(response: &Response, role: accesskit::Role, enabled: bool, label: &str) {
    widget_info(response, &|| WidgetInfo::labeled(role, enabled, label));
}

/// The widget's role, whether it is enabled and selected (checked), and its accessible name:
/// `WidgetInfo::selected(role, enabled, selected, label)`.
pub fn info_selected(
    response: &Response,
    role: accesskit::Role,
    enabled: bool,
    selected: bool,
    label: &str,
) {
    widget_info(response, &|| {
        WidgetInfo::selected(role, enabled, selected, label)
    });
}

/// The widget's role, whether it is enabled and chosen, and its accessible name, for an option, a
/// tab or a row: `aria-selected`, where [`info_selected`] says that a toggle is pressed.
pub(crate) fn info_chosen(
    response: &Response,
    role: accesskit::Role,
    enabled: bool,
    chosen: bool,
    label: &str,
) {
    info_labeled(response, role, enabled, label);
    accesskit_node(&response.ctx, response.id, &mut |node| {
        node.set_selected(chosen);
    });
}

/// [`Context::accesskit_node_builder`] compiled once: `write` changes the node of `id` while
/// egui builds the accessibility tree, and does not run otherwise.
pub fn accesskit_node(ctx: &Context, id: Id, write: &mut dyn FnMut(&mut accesskit::Node)) {
    ctx.accesskit_node_builder(id, |node| write(node));
}

/// Writes the place of a row, tree item or option among its siblings, from 0: assistive technology
/// reads "3 of 20", also where the rows out of view are not drawn (RC-FOCUS-2.3). How many there
/// are stands on the node that holds them, as [`set_size`] writes it.
pub(crate) fn place_in_set(ctx: &Context, id: Id, place: usize) {
    accesskit_node(ctx, id, &mut |node| node.set_position_in_set(place));
}

/// Writes how many items [`place_in_set`] counts in the list, grid or tree `id`.
pub(crate) fn set_size(ctx: &Context, id: Id, count: usize) {
    accesskit_node(ctx, id, &mut |node| node.set_size_of_set(count));
}

/// Writes where the widget is on its node. A `Ui` that takes focus enters the tree before its
/// content is laid out, with a place made of infinities: call this once its size is known, with
/// its response (RC-FOCUS-2.2).
#[cfg(any(feature = "canvas", feature = "compare", feature = "conversation"))]
pub(crate) fn placed(response: &Response) {
    placed_at(&response.ctx, response.id, response.rect);
}

/// [`placed`] for the node `id` of a `Ui` whose response is out of reach.
pub(crate) fn placed_at(ctx: &Context, id: Id, rect: egui::Rect) {
    accesskit_node(ctx, id, &mut |node| {
        node.set_bounds(accesskit::Rect {
            x0: rect.min.x.into(),
            y0: rect.min.y.into(),
            x1: rect.max.x.into(),
            y1: rect.max.y.into(),
        });
    });
}

/// The bounds and the step of a slider or a splitter. Assistive technology reads them with the
/// value, and moves the control with Increment, Decrement and `SetValue` (RC-FOCUS-2.1).
#[derive(Clone, Copy)]
pub(crate) struct Adjustable {
    pub min: f64,
    /// Infinite for a control without an upper bound.
    pub max: f64,
    /// What one arrow key press moves.
    pub step: f64,
}

impl Adjustable {
    /// The value assistive technology asks for this pass of a control at `now`, within the bounds.
    /// Handle it as the arrow keys' value, whether or not the control has focus.
    pub(crate) fn asked(self, response: &Response, now: f64) -> Option<f64> {
        if !adjusts(response) {
            return None;
        }
        let steps = asked_steps(response);
        let set = response.ctx.input(|input| {
            input
                .accesskit_action_requests(response.id, accesskit::Action::SetValue)
                .filter_map(|request| match request.data {
                    Some(accesskit::ActionData::NumericValue(value)) if value.is_finite() => {
                        Some(value)
                    }
                    _ => None,
                })
                .last()
        });
        if steps == 0 && set.is_none() {
            return None;
        }
        let value = set.unwrap_or(now) + steps as f64 * self.step;
        Some(value.min(self.max).max(self.min))
    }

    /// Writes `now`, the bounds and the step on the control's node, and the actions while it is
    /// enabled. Call it with the value the control ends the pass with.
    pub(crate) fn describe(self, response: &Response, now: f64) {
        accesskit_node(&response.ctx, response.id, &mut |node| {
            node.set_numeric_value(now);
            node.set_min_numeric_value(self.min);
            if self.max.is_finite() {
                node.set_max_numeric_value(self.max);
            }
            node.set_numeric_value_step(self.step);
            if adjusts(response) {
                node.add_action(accesskit::Action::Increment);
                node.add_action(accesskit::Action::Decrement);
                node.add_action(accesskit::Action::SetValue);
            }
        });
    }
}

fn adjusts(response: &Response) -> bool {
    response.enabled() && (response.sense.senses_click() || response.sense.senses_drag())
}

/// How many steps up (or down, below zero) assistive technology asks of the control this pass.
pub(crate) fn asked_steps(response: &Response) -> i64 {
    response.ctx.input(|input| {
        let count = |action| {
            i64::try_from(input.num_accesskit_action_requests(response.id, action)).unwrap_or(0)
        };
        count(accesskit::Action::Increment) - count(accesskit::Action::Decrement)
    })
}

#[cfg(test)]
mod tests {
    use egui::accesskit::Role;
    use egui_kittest::{
        Harness,
        kittest::{NodeT as _, Queryable as _},
    };

    use super::*;

    // The helpers give the same role, name and state as egui's own calls.
    #[test]
    fn describes_widgets_as_egui_does() {
        let harness = Harness::new_ui(|ui| {
            let plain = ui.allocate_response(egui::vec2(20.0, 20.0), egui::Sense::click());
            info_labeled(&plain, Role::Button, true, "Plain");
            let chosen = ui.allocate_response(egui::vec2(20.0, 20.0), egui::Sense::click());
            info_selected(&chosen, Role::CheckBox, true, true, "Chosen");
            let custom = ui.allocate_response(egui::vec2(20.0, 20.0), egui::Sense::click());
            widget_info(&custom, &|| {
                WidgetInfo::labeled(Role::Link, false, "Custom")
            });
            accesskit_node(ui.ctx(), custom.id, &mut |node| {
                node.set_description("Described");
            });
        });
        let plain = harness.get_by_label("Plain");
        assert_eq!(plain.accesskit_node().role(), Role::Button);
        let chosen = harness.get_by_label("Chosen");
        assert_eq!(chosen.accesskit_node().role(), Role::CheckBox);
        assert_eq!(
            chosen.accesskit_node().toggled(),
            Some(egui::accesskit::Toggled::True)
        );
        let custom = harness.get_by_label("Custom");
        assert_eq!(custom.accesskit_node().role(), Role::Link);
        assert!(custom.accesskit_node().is_disabled());
        assert_eq!(
            custom.accesskit_node().description().as_deref(),
            Some("Described")
        );
    }
}

//! Accessibility information without a compiled copy per call site.
//!
//! egui's `Response::widget_info` and `Context::accesskit_node_builder` are generic over their
//! closure and inline it several times, so each call compiles about 1.2 KB of egui. These take the
//! closure as `&dyn`, so egui's body is compiled once; the closure still only runs when egui asks
//! (an interaction, or a screen reader attached), so build names inside it. Library code calls
//! these, not egui's own.

use egui::{Context, Id, Response, Ui, WidgetInfo, accesskit};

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

/// Gives the node `id` its role and its accessible name.
pub(crate) fn name_node(ctx: &Context, id: Id, role: accesskit::Role, label: &str) {
    accesskit_node(ctx, id, &mut |node| {
        node.set_role(role);
        node.set_label(label);
    });
}

/// Describes the node `id`.
pub(crate) fn describe_node(ctx: &Context, id: Id, description: &str) {
    accesskit_node(ctx, id, &mut |node| node.set_description(description));
}

/// `aria-level`, which counts from 1, on a node, where accesskit counts from 0.
pub(crate) fn set_level(node: &mut accesskit::Node, level: usize) {
    node.set_level(level.saturating_sub(1));
}

/// Writes the place of a row, tree item or option among its siblings, from 0: assistive technology
/// reads "3 of 20", also where the rows out of view are not drawn (RC-FOCUS-2.5). How many there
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
pub(crate) fn placed(response: &Response) {
    placed_at(&response.ctx, response.id, response.rect);
}

/// `ui.scope_builder` for a `builder` with a role: its node tells its place too, which egui writes
/// only for widgets (RC-FOCUS-2.2).
pub(crate) fn scope<R>(
    ui: &mut Ui,
    builder: egui::UiBuilder,
    content: impl FnOnce(&mut Ui) -> R,
) -> egui::InnerResponse<R> {
    let shown = ui.scope_builder(builder, content);
    placed(&shown.response);
    shown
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

/// Whether assistive technology asks the node `id` to open (`true`) or close, for one whose click
/// means something else: it chooses the row, follows the link or puts the caret. Takes the
/// request, so call it before [`press::once`](super::press::once), which answers the request of
/// any other control with a click (RC-FOCUS-2.4).
pub(crate) fn asked_open(ctx: &Context, id: Id) -> Option<bool> {
    let mut asked = None;
    ctx.input_mut(|input| {
        input.consume_accesskit_action_requests(id, |request| {
            let open = request.action == accesskit::Action::Expand;
            let asks = open || request.action == accesskit::Action::Collapse;
            if asks {
                asked = Some(open);
            }
            asks
        });
    });
    asked
}

/// Whether assistive technology asks for the focus on `id` this frame. Leaves the request.
pub(crate) fn asked_focus(ui: &Ui, id: Id) -> bool {
    ui.input(|input| input.has_accesskit_action_request(id, accesskit::Action::Focus))
}

/// The nodes a `Ui` adds from here on, to put into the node of the container they belong to
/// (RC-FOCUS-2.3). egui hangs a widget's node under the `Ui` that drew it, so a group, a table or
/// a list that is a widget of its own would stand empty beside its members.
///
/// Take it before the members are drawn and [`join`](Self::join) them to the container after,
/// whichever of the two was made first. Ids, focus and layout stay as they are.
#[derive(Clone, Copy)]
#[must_use = "the members join their container with `join`"]
pub(crate) struct Members {
    ui: Id,
    /// How many nodes the `Ui` held before the members.
    before: usize,
}

impl Members {
    pub(crate) fn of(ui: &Ui) -> Self {
        let mut before = 0;
        accesskit_node(ui.ctx(), ui.unique_id(), &mut |node| {
            before = node.children().len();
        });
        Self {
            ui: ui.unique_id(),
            before,
        }
    }

    /// Moves the nodes added since into the node of `container`, and writes its place.
    pub(crate) fn join(self, container: &Response) {
        self.join_id(&container.ctx, container.id);
        placed_at(&container.ctx, container.id, container.rect);
    }

    /// [`Self::join`] for the node `id`, whose place is written where it is drawn. Without such a
    /// node this pass, the members stay where they are.
    pub(crate) fn join_id(self, ctx: &Context, id: Id) {
        let mut drawn = false;
        accesskit_node(ctx, id, &mut |_| drawn = true);
        if !drawn {
            return;
        }
        let own = id.accesskit_id();
        let mut joining = Vec::new();
        accesskit_node(ctx, self.ui, &mut |node| {
            let mut kept = node.children().to_vec();
            joining = kept.split_off(self.before.min(kept.len()));
            kept.extend(joining.extract_if(.., |child| *child == own));
            if !joining.is_empty() {
                node.set_children(kept);
            }
        });
        accesskit_node(ctx, id, &mut |node| {
            for child in std::mem::take(&mut joining) {
                node.push_child(child);
            }
        });
    }
}

/// Moves nodes that `ui` drew into others it drew: each pair's first, a tree's item, into its
/// second, the item it hangs under. Assistive technology counts an item's siblings on the closest
/// node around it (RC-FOCUS-2.5).
pub(crate) fn nest(ui: &Ui, pairs: &[(Id, Id)]) {
    let moved: std::collections::BTreeSet<accesskit::NodeId> =
        super::sort::ordered(pairs.iter().map(|(item, _)| item.accesskit_id()));
    if moved.is_empty() {
        return;
    }
    accesskit_node(ui.ctx(), ui.unique_id(), &mut |node| {
        let mut kept = node.children().to_vec();
        kept.retain(|child| !moved.contains(child));
        node.set_children(kept);
    });
    for (item, parent) in pairs {
        accesskit_node(ui.ctx(), *parent, &mut |node| {
            node.push_child(item.accesskit_id());
        });
    }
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
        let set = asked_number(response);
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

/// The number assistive technology sets the control to this pass.
pub(crate) fn asked_number(response: &Response) -> Option<f64> {
    response.ctx.input(|input| {
        input
            .accesskit_action_requests(response.id, accesskit::Action::SetValue)
            .filter_map(|request| match request.data {
                Some(accesskit::ActionData::NumericValue(value)) if value.is_finite() => {
                    Some(value)
                }
                _ => None,
            })
            .last()
    })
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

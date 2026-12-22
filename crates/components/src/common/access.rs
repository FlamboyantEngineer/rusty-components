//! Accessibility information without a compiled copy per call site.
//!
//! egui's `Response::widget_info` and `Context::accesskit_node_builder` are generic over their
//! closure and inline it several times, so each call compiles about 1.2 KB of egui. These take the
//! closure as `&dyn`, so egui's body is compiled once; the closure still only runs when egui asks
//! (an interaction, or a screen reader attached), so build names inside it.

use egui::{Context, Id, Response, WidgetInfo, accesskit};

/// [`Response::widget_info`] compiled once: `make` runs only when egui needs the information. A
/// widget describes itself whether or not it is on screen, so this is also where the views around
/// it scroll to it when it takes focus (RC-FOCUS-1.3).
pub fn widget_info(response: &Response, make: &dyn Fn() -> WidgetInfo) {
    super::reveal_focus(response);
    response.widget_info(make);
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

/// [`Context::accesskit_node_builder`] compiled once: `write` changes the node of `id` while
/// egui builds the accessibility tree, and does not run otherwise.
pub fn accesskit_node(ctx: &Context, id: Id, write: &mut dyn FnMut(&mut accesskit::Node)) {
    ctx.accesskit_node_builder(id, |node| write(node));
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

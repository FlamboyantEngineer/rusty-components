//! The outline view: the diagram as a list of nodes with the nodes each leads to and comes from
//! (RC-DIAGRAM-CANVAS-6.4).

use crate::common::access;
use egui::{Margin, RichText, Role, Sense, Stroke, StrokeKind, Ui, UiBuilder};
use rusty_theme::Weight;

use super::canvas::Pass;
use super::model::{DiagramLink, links_by_label, node_labels};
use super::{DiagramEdge, DiagramNode, select};
use crate::{Glyph, common::focus_visible, strings};

/// `.ui-diagram-canvas__outline-item { padding: 8px 12px }`.
const ITEM_PADDING: Margin = Margin::symmetric(12, 8);

fn entry_id(state: &Pass<'_>, key: &str) -> egui::Id {
    state.id.with(("outline-entry", key))
}

#[expect(
    clippy::too_many_lines,
    reason = "one entry per node with its two link lists"
)]
pub(super) fn show(
    ui: &mut Ui,
    state: &mut Pass<'_>,
    nodes: &mut [DiagramNode],
    edges: &mut Vec<DiagramEdge>,
) {
    let theme = state.theme;
    if nodes.is_empty() {
        ui.label(RichText::new(strings::DIAGRAM_EMPTY).color(theme.muted()));
        return;
    }
    let shown = super::effective_selection(state.selection, state.mode, nodes, edges);
    let refocus = state.memory.refocus.take();
    let focus_link = state.memory.focus_link.take();
    let mut follow: Option<String> = None;
    let mut removed: Option<(String, Option<String>, String)> = None;
    let frame = egui::Frame::new()
        .stroke(Stroke::new(1.0, theme.border()))
        .corner_radius(rusty_theme::radius(theme.tokens.radius));
    frame.show(ui, |ui| {
        ui.set_width(ui.available_width());
        let list = UiBuilder::new()
            .id_salt("diagram-outline")
            .accessibility_role(Role::List)
            .accessibility_label(strings::DIAGRAM_OUTLINE_VIEW);
        ui.scope_builder(list, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            let labels = node_labels(nodes);
            for (index, node) in nodes.iter().enumerate() {
                let selected = shown.contains(&node.id);
                if index > 0 {
                    let y = ui.cursor().top();
                    ui.painter().hline(
                        ui.max_rect().x_range(),
                        y,
                        Stroke::new(1.0, theme.border()),
                    );
                }
                let id = entry_id(state, &node.id);
                let mut entry = ui.new_child(
                    UiBuilder::new()
                        .scope_id(id)
                        .max_rect(ui.available_rect_before_wrap())
                        .layout(egui::Layout::top_down(egui::Align::Min))
                        .sense(Sense::FOCUSABLE | Sense::CLICK)
                        .accessibility_role(Role::ListItem)
                        .accessibility_label(node.label.clone()),
                );
                let background = entry.painter().add(egui::Shape::Noop);
                let inner = egui::Frame::new()
                    .inner_margin(ITEM_PADDING)
                    .show(&mut entry, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = egui::vec2(16.0, 4.0);
                            ui.label(
                                RichText::new(&node.label)
                                    .font(theme.font(theme.tokens.font_size_md, Weight::Strong))
                                    .color(theme.text()),
                            );
                            if let Some(text) = &node.description {
                                ui.label(
                                    RichText::new(text)
                                        .font(
                                            theme.font(theme.tokens.font_size_sm, Weight::Regular),
                                        )
                                        .color(theme.muted()),
                                );
                            }
                            let (outgoing, incoming) = links_by_label(&node.id, &labels, edges);
                            let mut links =
                                |ui: &mut Ui, label: &str, list: &[DiagramLink], out: bool| {
                                    if list.is_empty() {
                                        return;
                                    }
                                    ui.horizontal_wrapped(|ui| {
                                        ui.spacing_mut().item_spacing.x = 6.0;
                                        ui.label(RichText::new(label).color(theme.muted()));
                                        for (at, link) in list.iter().enumerate() {
                                            let button = ui
                                                .push_id((&link.edge, out), |ui| {
                                                    ui.add(
                                                        crate::Button::new(link.text.clone())
                                                            .variant(crate::Variant::Link)
                                                            .size(crate::Size::Sm),
                                                    )
                                                })
                                                .inner;
                                            if out && focus_link.as_deref() == Some(&link.edge) {
                                                button.request_focus();
                                            }
                                            if button.clicked() {
                                                follow = Some(link.node.clone());
                                            }
                                            if out && state.editing {
                                                let target = nodes
                                                    .iter()
                                                    .find(|n| n.id == link.node)
                                                    .map_or(link.node.as_str(), |n| {
                                                        n.label.as_str()
                                                    });
                                                let name = strings::diagram_remove_connection(
                                                    &node.label,
                                                    target,
                                                );
                                                let remove = ui.add(
                                                    crate::Button::icon(Glyph::XMark, name)
                                                        .variant(crate::Variant::Ghost)
                                                        .size(crate::Size::Sm),
                                                );
                                                if remove.clicked() {
                                                    // Focus the next link of the list, else the previous,
                                                    // else the entry.
                                                    let next = list.get(at + 1).or_else(|| {
                                                        at.checked_sub(1).and_then(|i| list.get(i))
                                                    });
                                                    removed = Some((
                                                        link.edge.clone(),
                                                        next.map(|next| next.edge.clone()),
                                                        node.id.clone(),
                                                    ));
                                                }
                                            }
                                        }
                                    });
                                };
                            links(ui, strings::DIAGRAM_LEADS_TO, &outgoing, true);
                            links(ui, strings::DIAGRAM_COMES_FROM, &incoming, false);
                        });
                    });
                let rect = inner.response.rect;
                entry.expand_to_include_rect(rect);
                let response = entry.response();
                access::placed(&response);
                if let Some(text) = &node.description {
                    access::accesskit_node(ui.ctx(), id, &mut |builder| {
                        builder.set_description(text.clone());
                    });
                }
                if selected {
                    ui.painter().set(
                        background,
                        egui::Shape::Vec(vec![
                            egui::Shape::rect_filled(rect, 0.0, theme.selected()),
                            egui::Shape::rect_stroke(
                                rect,
                                0.0,
                                Stroke::new(
                                    1.0,
                                    theme.accent().gamma_multiply(theme.tokens.tint_border),
                                ),
                                StrokeKind::Inside,
                            ),
                        ]),
                    );
                }
                if focus_visible(&response) {
                    crate::common::paint_focus_inset(ui.painter(), rect, 0.0.into(), theme);
                }
                if refocus.as_deref() == Some(node.id.as_str()) {
                    response.request_focus();
                }
                if response.clicked() {
                    let toggles = ui.input(|i| i.modifiers.shift || i.modifiers.command);
                    select(state.selection, &shown, state.mode, &node.id, toggles);
                }
                if response.has_focus()
                    && ui.input_mut(|i| i.consume_key(i.modifiers, egui::Key::Space))
                {
                    let toggles = ui.input(|i| i.modifiers.shift || i.modifiers.command);
                    select(state.selection, &shown, state.mode, &node.id, toggles);
                }
                ui.allocate_rect(rect, Sense::hover());
            }
        });
    });
    if let Some((edge, next, entry)) = removed {
        edges.retain(|candidate| candidate.id != edge);
        state.edges_changed = true;
        // The next link of the list, else the previous one, else the node's entry, next pass.
        match next {
            Some(link) => state.memory.focus_link = Some(link),
            None => follow = Some(entry),
        }
    }
    if let Some(key) = follow {
        state.memory.refocus = Some(key);
        ui.ctx().request_repaint();
    }
}

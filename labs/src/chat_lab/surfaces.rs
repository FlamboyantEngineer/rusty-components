//! Surfaces (`chat-surface-cases.tsx`): the trip planner in a drawer, a popover launcher, a tab
//! and a dock panel, each conversation kept by its controller while the surface closes.

use egui::Ui;
use rusty_components::{
    Button, ChatMessageData, DockPane, DockPanel, Drawer, DrawerSize, Glyph, Placement,
    PlacementAlign, Popover, ScrollMode, Side, Size, Tabs, Variant,
};

use super::agent::{ScriptedAgent, answer_script};
use super::{ChatLab, LAB_NOW, PLANNER, READER, assistant_people, text_message};
use crate::section::{caption, section};

/// The surfaces' agents and what is open.
#[derive(Debug, Default)]
pub(crate) struct SurfacesState {
    agents: Option<[ScriptedAgent; 4]>,
    drawer_open: bool,
    tab: usize,
}

fn dock_messages() -> Vec<ChatMessageData> {
    vec![
        text_message("docked-question", READER, "2026-04-20T09:00:00", "Can you help me plan the weekend without a car?"),
        text_message(
            "docked-answer",
            PLANNER,
            "2026-04-20T09:01:00",
            &[
                "**Saturday in Alfama**",
                "Start at the castle before the crowds. Walk downhill through Alfama and stop at the Santa Luzia viewpoint before lunch.",
                "Leave the afternoon free for the narrow streets below the cathedral. The walk back to the river is mostly downhill.",
                "**Sunday in Belém**",
                "Take the tram from the city center in the morning. Get off near the monastery, then walk to the waterfront and stop for a pastry on the way back.",
                "Check the return timetable before dinner. If the tram is full, the train from Belém also runs back toward the center.",
            ]
            .join("\n\n"),
        ),
    ]
}

/// The planner's chat in a surface: an empty conversation shows a hint.
fn planner_chat(
    ui: &mut Ui,
    agent: &mut ScriptedAgent,
    id: &str,
    label: &str,
    height: Option<f32>,
    follow: bool,
) {
    let people = assistant_people();
    let now = agent.now();
    let mut chat = agent
        .controller
        .chat(id, &people)
        .label(label)
        .now(now)
        .placeholder("Ask the trip planner…")
        .empty_state(|ui| caption(ui, "Ask about trains, weather or where to eat."));
    if let Some(height) = height {
        chat = chat.height(height);
    }
    if follow {
        chat = chat.scroll_mode(ScrollMode::Follow);
    }
    let out = chat.show(ui);
    agent.controller.apply(&out);
}

/// The Surfaces section.
pub(crate) fn surfaces(ui: &mut Ui, lab: &mut ChatLab) {
    let state = &mut lab.surfaces;
    let agents = state.agents.get_or_insert_with(|| {
        let agent =
            |messages| ScriptedAgent::new(READER, PLANNER, LAB_NOW, messages, answer_script);
        [
            agent(Vec::new()),
            agent(Vec::new()),
            agent(Vec::new()),
            agent(dock_messages()),
        ]
    });
    for agent in agents.iter_mut() {
        agent.tick(ui);
    }
    let [drawer, launcher, tab, dock] = agents;
    let drawer_open = &mut state.drawer_open;
    let selected_tab = &mut state.tab;
    section(
        ui,
        "Surfaces",
        "The trip planner opens in a side drawer or from a floating popover button. Each conversation lives in the host's controller, so closing the surface keeps it. The small launcher follows the latest message. A tab holds the planner beside the host's notes, and the Dock Panel holds it beside the host's page. Drag the separator to resize the planner, or scroll up in the conversation to try Jump to latest.",
        |ui| {
            if ui
                .add(Button::new("Open the trip planner").size(Size::Sm))
                .clicked()
            {
                *drawer_open = true;
            }
            let ctx = ui.ctx().clone();
            let _ = Drawer::new("lab-surface-drawer")
                .title("Trip planner")
                .size(DrawerSize::Md)
                .show_close_button(true)
                .show(&ctx, drawer_open, |ui, _| {
                    let height = ui.available_height().max(320.0);
                    planner_chat(
                        ui,
                        drawer,
                        "lab-surface-drawer-chat",
                        "Conversation with the trip planner",
                        Some(height),
                        false,
                    );
                });
            ui.add_space(12.0);
            let theme = rusty_theme::Theme::of(ui);
            let (rect, _) = ui.allocate_exact_size(
                egui::vec2(ui.available_width(), 120.0),
                egui::Sense::hover(),
            );
            ui.painter().rect_stroke(
                rect,
                8.0,
                egui::Stroke::new(1.0, theme.border_strong()),
                egui::StrokeKind::Inside,
            );
            let button_rect = egui::Rect::from_min_size(
                rect.right_bottom() - egui::vec2(16.0 + 32.0, 16.0 + 32.0),
                egui::vec2(32.0, 32.0),
            );
            let trigger = ui.put(
                button_rect,
                Button::icon(Glyph::QuestionMarkCircle, "Chat with the trip planner")
                    .variant(Variant::Primary),
            );
            let _ = Popover::new("lab-surface-launcher")
                .label("Trip planner")
                .placement(Placement::new(Side::Top).align(PlacementAlign::End))
                .show(&trigger, |ui, _| {
                    ui.set_width(290.0);
                    planner_chat(
                        ui,
                        launcher,
                        "lab-surface-launcher-chat",
                        "Conversation with the trip planner",
                        Some(460.0),
                        true,
                    );
                });
            ui.add_space(12.0);
            ui.allocate_ui(egui::vec2(ui.available_width().min(560.0), 430.0), |ui| {
                egui::Frame::new()
                    .stroke(egui::Stroke::new(1.0, theme.border()))
                    .corner_radius(rusty_theme::radius(theme.tokens.radius_lg))
                    .inner_margin(egui::Margin {
                        left: 8,
                        right: 8,
                        top: 0,
                        bottom: 8,
                    })
                    .show(ui, |ui| {
                        let _ =
                            ui.add(Tabs::new(selected_tab, [(0, "Trip planner"), (1, "Notes")]));
                        if *selected_tab == 0 {
                            planner_chat(
                                ui,
                                tab,
                                "lab-surface-tab-chat",
                                "Conversation with the trip planner in a tab",
                                Some(380.0),
                                false,
                            );
                        } else {
                            caption(ui, "Notes for the trip.");
                        }
                    });
            });
            ui.add_space(12.0);
            ui.allocate_ui(egui::vec2(ui.available_width().min(880.0), 420.0), |ui| {
                crate::layout_labs::app_frame(ui, 420.0, |ui| {
                    let response = DockPanel::new("lab-surface-dock", "Trip tools")
                        .default_size(360.0)
                        .pane(
                            DockPane::new("planner", "Trip planner")
                                .glyph(Glyph::QuestionMarkCircle),
                        )
                        .show(ui, |pane| {
                            pane.content(|ui| {
                                planner_chat(
                                    ui,
                                    dock,
                                    "lab-surface-dock-chat",
                                    "Conversation with the docked trip planner",
                                    None,
                                    false,
                                );
                            });
                        });
                    response.main(ui, |ui| {
                        egui::Frame::NONE.inner_margin(16).show(ui, |ui| {
                            super::presets::caption_heading(ui, "Weekend itinerary");
                            caption(ui, "• Explore Alfama and visit the castle on Saturday.");
                            caption(ui, "• Take the tram to Belém on Sunday.");
                        });
                    });
                });
            });
        },
    );
}

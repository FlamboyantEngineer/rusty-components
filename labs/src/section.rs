//! The lab page's building blocks: a titled section with a short note over a framed stage.

use egui::{Frame, Margin, RichText, Stroke, Ui};
use rusty_components::{Theme, theme::Weight};

/// A titled section: its title, a one-line note, then `content` on a framed stage.
pub fn section(ui: &mut Ui, title: &str, note: &str, content: impl FnOnce(&mut Ui)) {
    // One compiled body for the 440 sections, not one per closure.
    section_dyn(ui, title, note, Box::new(content));
}

fn section_dyn(ui: &mut Ui, title: &str, note: &str, content: Box<dyn FnOnce(&mut Ui) + '_>) {
    let theme = Theme::of(ui);
    let tokens = theme.tokens;
    ui.add_space(12.0);
    ui.label(
        RichText::new(title)
            .font(theme.font(tokens.font_size_lg, Weight::Strong))
            .color(theme.text()),
    );
    if !note.is_empty() {
        ui.label(
            RichText::new(note)
                .font(theme.font(tokens.font_size_md, Weight::Regular))
                .color(theme.muted()),
        );
    }
    ui.add_space(4.0);
    Frame::new()
        .fill(theme.canvas())
        .stroke(Stroke::new(1.0, theme.border()))
        .corner_radius(rusty_components::theme::radius(tokens.radius_lg))
        .inner_margin(Margin::same(16))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            content(ui);
        });
}

/// A muted caption beside or above a sample.
pub fn caption(ui: &mut Ui, text: &str) {
    let theme = Theme::of(ui);
    ui.label(
        RichText::new(text)
            .font(theme.font(theme.tokens.font_size_sm, Weight::Regular))
            .color(theme.muted()),
    );
}

/// A row of samples, wrapping when the stage is narrow.
pub fn row(ui: &mut Ui, content: impl FnOnce(&mut Ui)) {
    // Rows center their samples on the tallest control (32 px), like horizontal_wrapped does on
    // the interact height.
    let layout = egui::Layout::left_to_right(egui::Align::Center).with_main_wrap(true);
    ui.allocate_ui_with_layout(egui::vec2(ui.available_width(), 32.0), layout, |ui| {
        ui.spacing_mut().item_spacing = egui::vec2(12.0, 10.0);
        content(ui);
    });
}

//! The lab page's building blocks: a titled section with a short note over a framed stage.

use egui::{Frame, Id, Margin, RichText, Stroke, Ui};
use rusty_components::{Theme, theme::Weight};

/// A section title the page drew this frame, for the outline beside the lab (RC-LABS-1.6).
#[derive(Clone, Debug, PartialEq)]
pub struct PageSection {
    /// Its place on the page and its title, so the id stays put while the lab redraws.
    pub id: String,
    /// The section's title.
    pub title: String,
    /// 1 for a top section, one more for each section it sits in.
    pub level: u8,
    /// The title's top on the screen this frame.
    pub top: f32,
}

/// The sections the page draws this frame, in order, and how deep the one being drawn sits.
#[derive(Clone, Debug, Default)]
struct PageSections {
    sections: Vec<PageSection>,
    depth: u8,
}

fn page_sections_id() -> Id {
    Id::unique("lab-page-sections")
}

/// Starts a frame's record of the page's sections.
pub fn begin_page_sections(ctx: &egui::Context) {
    ctx.data_mut(|data| data.insert_temp(page_sections_id(), PageSections::default()));
}

/// The sections the page drew since [`begin_page_sections`], in page order.
pub fn take_page_sections(ctx: &egui::Context) -> Vec<PageSection> {
    ctx.data_mut(|data| {
        data.remove_temp::<PageSections>(page_sections_id())
            .map(|page| page.sections)
            .unwrap_or_default()
    })
}

/// A titled section: its title, a one-line note, then `content` on a framed stage.
pub fn section(ui: &mut Ui, title: &str, note: &str, content: impl FnOnce(&mut Ui)) {
    // One compiled body for the 440 sections, not one per closure.
    section_dyn(ui, title, note, Box::new(content));
}

fn section_dyn(ui: &mut Ui, title: &str, note: &str, content: Box<dyn FnOnce(&mut Ui) + '_>) {
    let theme = Theme::of(ui);
    let tokens = theme.tokens;
    ui.add_space(12.0);
    let heading = ui.label(
        RichText::new(title)
            .font(theme.font(tokens.font_size_lg, Weight::Strong))
            .color(theme.text()),
    );
    ui.data_mut(|data| {
        let page = data.get_temp_mut_or_default::<PageSections>(page_sections_id());
        let index = page.sections.len();
        page.depth += 1;
        page.sections.push(PageSection {
            id: format!("{index}:{title}"),
            title: title.to_owned(),
            level: page.depth,
            top: heading.rect.top(),
        });
    });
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
    ui.data_mut(|data| {
        let page = data.get_temp_mut_or_default::<PageSections>(page_sections_id());
        page.depth = page.depth.saturating_sub(1);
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

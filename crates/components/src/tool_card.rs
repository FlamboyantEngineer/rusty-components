//! Tool card: a card that stays open over a view with the settings and results of a tool
//! (`specs/TOOL-CARD.md`).

use egui::{Align, Align2, Layout, Margin, Response, ScrollArea, Ui};
use rusty_theme::{Size, Theme, Weight};

use crate::common::{reveal::RevealingScroll as _, setters};
use crate::property_panel::{Columns, DynOnce, Level};
use crate::{Button, Glyph, ViewOverlay};

/// The width of a card, higher than wide so that the view stays free.
const WIDTH: f32 = 240.0;
/// The least height of the part that scrolls, in a view of any height.
const LEAST: f32 = 96.0;
/// The padding around the title and the content.
const PADDING: i8 = 8;

/// What [`ToolCard::show`] reports.
#[derive(Debug)]
pub struct ToolCardResponse<R> {
    /// What the content returned.
    pub inner: R,
    /// The card, with its rectangle on the screen.
    pub response: Response,
    /// The close button was pressed: stop showing the card.
    pub closed: bool,
}

/// A titled card over a [`ViewOverlay`] that stays open while its tool is in use: rows of a label
/// and a control on one label column, results and buttons, under a title with a close button. It is
/// as high as its content, up to the room left in the view, and scrolls past that (RC-TOOL-CARD-1).
///
/// ```
/// # egui::__run_test_ui(|ui| {
/// use rusty_components::{PropertyRow, Switch, ToolCard, ViewOverlay};
///
/// let over = ViewOverlay::new(ui, "map", ui.available_rect_before_wrap());
/// let mut snap = true;
/// let card = ToolCard::new("measure", "Measure").show(ui, &over, |ui| {
///     PropertyRow::new("Snap").show(ui, |ui| ui.add(Switch::new(&mut snap, "Snap")));
///     ui.label("Click two places.");
/// });
/// if card.closed { /* leave the tool */ }
/// # });
/// ```
#[must_use = "show it with `.show(ui, &view, …)`"]
#[derive(Clone, Debug)]
pub struct ToolCard {
    id_salt: egui::IdSalt,
    title: String,
    anchor: Align2,
    width: f32,
    closable: bool,
    divider: bool,
}

impl ToolCard {
    /// A card titled `title` at the top right of the view. `id_salt` is unique among the view's
    /// overlays.
    pub fn new(id_salt: impl std::hash::Hash + std::fmt::Debug, title: impl Into<String>) -> Self {
        Self {
            id_salt: egui::IdSalt::new(id_salt),
            title: title.into(),
            anchor: Align2::RIGHT_TOP,
            width: WIDTH,
            closable: true,
            divider: true,
        }
    }

    setters! {
        /// Where in the view it stands; the top right by default.
        anchor(anchor: Align2) = anchor;
        /// The card's width, 240 by default; a narrow view makes it narrower.
        width(width: f32) = if width.is_finite() && width > 0.0 { width } else { WIDTH };
        /// Draws the close button, on by default.
        closable(closable: bool) = closable;
        /// Draws a line under the title, on by default.
        divider(divider: bool) = divider;
    }

    /// Draws the card over `view`. A [`PropertyRow`](crate::PropertyRow) in `content` puts its label
    /// in the card's label column.
    pub fn show<R>(
        self,
        ui: &Ui,
        view: &ViewOverlay,
        content: impl FnOnce(&mut Ui) -> R,
    ) -> ToolCardResponse<R> {
        let mut content = DynOnce::new(content);
        let (response, closed) = self.show_dyn(ui, view, &mut |ui| content.call(ui));
        ToolCardResponse {
            inner: content.into_inner(),
            response,
            closed,
        }
    }

    /// The body of [`Self::show`], compiled once.
    fn show_dyn(
        self,
        ui: &Ui,
        view: &ViewOverlay,
        content: &mut dyn FnMut(&mut Ui),
    ) -> (Response, bool) {
        let free = view.free_rect(ui, self.anchor, self.width);
        let item = view
            .at(self.anchor, ("tool-card", self.id_salt))
            .label(self.title.as_str())
            .padding(Margin::ZERO)
            .max_width(self.width);
        let id = item.id();
        let mut closed = false;
        let shown = item.show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 0.0;
            self.header(ui, &mut closed);
            let above = ui.min_rect().height();
            // The frame's lines and the padding under the title and at the end.
            let around = above + 2.0 + 2.0 * f32::from(PADDING);
            let most = (free.height() - around).max(LEAST);
            // The padding at the end is part of what scrolls, so the bar stands in it and not on the
            // content (RC-TOOL-CARD-1.3).
            let margin = Margin {
                right: 0,
                ..Margin::same(PADDING)
            };
            egui::Frame::new().inner_margin(margin).show(ui, |ui| {
                ui.set_width(ui.available_width());
                let bar = &mut ui.spacing_mut().scroll.bar_width;
                *bar = bar.min(f32::from(PADDING) - 1.0);
                ScrollArea::vertical()
                    .id_salt("tool-card-body")
                    .auto_shrink([false, true])
                    .max_height(most)
                    // The area remembers the height the card had: it may grow past it.
                    .min_scrolled_height(most)
                    .show_revealing(ui, |ui| {
                        // Between the rows of a card.
                        ui.spacing_mut().item_spacing.y = 6.0;
                        ui.set_max_width(ui.available_width() - f32::from(PADDING));
                        let columns = Columns::Own(ui.available_width());
                        let level = Level::begin(ui, id, None, columns);
                        level.draw(ui, id.with("rows"), true, content);
                        level.finish(ui);
                    });
            });
        });
        (shown.response, closed)
    }

    /// The title, the close button at its end and the line under them.
    fn header(&self, ui: &mut Ui, closed: &mut bool) {
        let theme = Theme::of(ui);
        let tokens = theme.tokens;
        egui::Frame::new()
            .inner_margin(Margin::symmetric(PADDING, 4))
            .show(ui, |ui| {
                let size = egui::vec2(ui.available_width(), Size::Sm.control_height(tokens));
                let row = Layout::right_to_left(Align::Center);
                ui.allocate_ui_with_layout(size, row, |ui| {
                    if self.closable {
                        let label = crate::strings::close_named(&self.title);
                        *closed = ui.add(Button::tool(Glyph::XMark, label)).clicked();
                    }
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                        let title = egui::RichText::new(self.title.as_str())
                            .font(theme.font(tokens.font_size, Weight::Strong))
                            .color(theme.text());
                        ui.add(egui::Label::new(title).truncate().selectable(false));
                    });
                });
            });
        if self.divider {
            let width = egui::vec2(ui.available_width(), 1.0);
            let (line, _) = ui.allocate_exact_size(width, egui::Sense::hover());
            ui.painter().rect_filled(line, 0.0, theme.border());
        }
    }
}

//! Pagination: previous and next around one button per page, with gaps where pages are skipped
//! (RC-PAGINATION-1).

use egui::{Response, Role, Ui, UiBuilder};
use rusty_theme::{Size, Theme, Weight};

use crate::button::{Button, Variant};
use crate::common::{galley, row_scope};
use crate::glyph::Glyph;

/// One entry of a pagination's list.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PageItem {
    /// A page, numbered from 1.
    Page(usize),
    /// A gap standing for skipped pages.
    Gap,
}

/// `page` clamped to 1 to `page_count`, and `page_count` at least 1 (RC-PAGINATION-1.2).
pub fn clamp_page(page: usize, page_count: usize) -> (usize, usize) {
    let count = page_count.max(1);
    (page.clamp(1, count), count)
}

/// The pages a pagination lists: all of up to seven, else the first and last, the current page
/// with one on each side and gaps, always seven entries (RC-PAGINATION-1.4).
pub fn pagination_items(page: usize, page_count: usize) -> Vec<PageItem> {
    let (current, count) = clamp_page(page, page_count);
    if count <= 7 {
        return (1..=count).map(PageItem::Page).collect();
    }
    // One edge page and one sibling page, as getPaginationItems: a gap that would stand for one
    // page shows that page instead.
    let last_middle = count - 2;
    let start = current.saturating_sub(1).clamp(3, last_middle - 2);
    let end = current.saturating_add(1).clamp(5, last_middle);
    let mut items = vec![PageItem::Page(1)];
    items.push(if start > 3 {
        PageItem::Gap
    } else {
        PageItem::Page(2)
    });
    items.extend((start..=end).map(PageItem::Page));
    items.push(if end < last_middle {
        PageItem::Gap
    } else {
        PageItem::Page(count - 1)
    });
    items.push(PageItem::Page(count));
    items
}

/// Moves through a list shown a page at a time; `page` (from 1) changes when a page, previous or
/// next is pressed (RC-PAGINATION-1).
#[must_use = "show it with `pagination.show(ui)`"]
pub struct Pagination<'a> {
    page: &'a mut usize,
    page_count: usize,
    label: String,
    enabled: bool,
}

impl<'a> Pagination<'a> {
    /// Pages 1 to `page_count`, the current one in `page`.
    pub fn new(page: &'a mut usize, page_count: usize) -> Self {
        Self {
            page,
            page_count,
            label: "Pagination".to_owned(),
            enabled: true,
        }
    }

    /// Names the navigation; "Pagination" by default.
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = label.into();
        self
    }

    /// Disables every button (RC-PAGINATION-1.5).
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// Draws the pagination; the response is changed when the page changed.
    pub fn show(self, ui: &mut Ui) -> Response {
        let theme = Theme::of(ui);
        let (current, count) = clamp_page(*self.page, self.page_count);
        *self.page = current;
        let enabled = self.enabled && ui.is_enabled();
        let mut target = None;
        let builder = UiBuilder::new()
            .accessibility_role(Role::Navigation)
            .accessibility_label(self.label.clone());
        let mut draw = |ui: &mut Ui| {
            // .ui-pagination__list { gap: 2px }
            ui.spacing_mut().item_spacing = egui::vec2(2.0, 2.0);
            let previous = ui.add(
                Button::icon(Glyph::ChevronLeft, "Previous page")
                    .size(Size::Sm)
                    .enabled(enabled && current > 1)
                    .focusable_when_disabled(true),
            );
            if previous.clicked() {
                target = Some(current - 1);
            }
            for item in pagination_items(current, count) {
                match item {
                    PageItem::Page(page) => {
                        let button = ui.add(
                            Button::new(page.to_string())
                                .variant(Variant::Ghost)
                                .size(Size::Sm)
                                // .ui-pagination__page { min-width: 28px }
                                .min_width(28.0)
                                .current(page == current)
                                .name(format!("Page {page}"))
                                .enabled(enabled),
                        );
                        if page == current {
                            crate::common::access::accesskit_node(
                                ui.ctx(),
                                button.id,
                                &mut |node| {
                                    node.set_aria_current(egui::accesskit::AriaCurrent::Page);
                                },
                            );
                        }
                        if button.clicked() && page != current {
                            target = Some(page);
                        }
                    }
                    PageItem::Gap => {
                        let text = galley(
                            ui,
                            "…",
                            theme.font(theme.tokens.font_size_md, Weight::Regular),
                        );
                        // .ui-pagination__ellipsis { min-width: 24px }, hidden from assistive
                        // technology: painted, with no node.
                        let height = Size::Sm.control_height(theme.tokens);
                        let (rect, _) = ui.allocate_exact_size(
                            egui::vec2(24.0_f32.max(text.size().x), height),
                            egui::Sense::empty(),
                        );
                        let color = if enabled {
                            theme.muted()
                        } else {
                            theme.disabled(theme.muted())
                        };
                        ui.painter()
                            .galley(rect.center() - text.size() / 2.0, text, color);
                    }
                }
            }
            let next = ui.add(
                Button::icon(Glyph::ChevronRight, "Next page")
                    .size(Size::Sm)
                    .enabled(enabled && current < count)
                    .focusable_when_disabled(true),
            );
            if next.clicked() {
                target = Some(current + 1);
            }
        };
        let mut response = if ui.layout().is_vertical() {
            // .ui-pagination__list { flex-wrap: wrap } (RC-PAGINATION-1.6)
            ui.scope_builder(builder, |ui| ui.horizontal_wrapped(draw))
                .response
        } else {
            row_scope(ui, builder, egui::Align::Center, |ui| draw(ui)).response
        };
        if let Some(page) = target {
            *self.page = page;
            response.mark_changed();
        }
        response
    }
}

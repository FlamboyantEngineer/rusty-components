//! The rows after the body: the loader while more rows load, the request for more rows, and the
//! summary row (RC-TABLE-12).

use std::{collections::BTreeMap, sync::Arc};

use egui::{Align, Layout, Rect, Sense, Stroke, Ui, UiBuilder, WidgetInfo, accesskit, pos2, vec2};
use rusty_theme::{Size, Weight};

use super::{Lane, PADDING, Part, Run, Spot};
use crate::{ColumnAlign, EmptyState, EmptyVariant, strings};

impl<T> Run<'_, '_, T> {
    /// Whether a drawn column has a footer, so the summary row shows; a notice hides it.
    pub(super) fn has_footer(&self) -> bool {
        self.notice.is_none()
            && self.lanes.iter().any(|lane| {
                matches!(lane, Lane::Data(at)
                        if self.column(*at).is_some_and(|column| column.footer.is_some()))
            })
    }

    /// The summary row's place among the grid's rows: after the body rows.
    pub(super) fn footer_spot_row(&self) -> usize {
        self.body_count() + 1
    }

    /// The loader row's height while more rows load, else nothing.
    pub(super) fn loader_height(&self) -> f32 {
        if self.table.loading_more && self.notice.is_none() {
            self.memory.loader_height.max(self.row_height)
        } else {
            0.0
        }
    }

    pub(super) fn footer_height(&self) -> f32 {
        if self.has_footer() {
            self.row_height
        } else {
            0.0
        }
    }

    /// The loader row: the loading message as a polite status, muted, after the rows it keeps
    /// (`.ui-table__loader`, RC-TABLE-12.2).
    pub(super) fn loader_row(&mut self, ui: &mut Ui, rect: Rect) {
        // `.ui-table__loader > * { padding: 4px 8px }`.
        let inner = rect.shrink2(vec2(PADDING, 4.0));
        let mut child = ui.new_child(
            UiBuilder::new()
                .max_rect(inner)
                .layout(Layout::top_down(Align::Center)),
        );
        let message = self
            .table
            .loading_message
            .clone()
            .unwrap_or_else(|| strings::LOADING.to_owned());
        let _ = EmptyState::new("")
            .description(message)
            .variant(EmptyVariant::Loading)
            .size(Size::Sm)
            .show(&mut child, |_| {});
        let height = (child.min_rect().height() + 8.0).ceil();
        if (height - self.memory.loader_height).abs() > 0.5 {
            self.memory.loader_height = height;
            ui.ctx().request_repaint();
        }
    }

    /// Asks for more rows once when the end of the rows comes into view while nothing loads,
    /// and again once the rows changed (RC-TABLE-12.2).
    pub(super) fn ask_for_more(&mut self, end: f32) {
        if !self.table.load_more {
            return;
        }
        let in_view = end <= self.origin.y + self.view.max.y + 0.5;
        let loading = self.table.loading || self.table.loading_more || self.table.error.is_some();
        let count = self.presented.len();
        if !in_view {
            self.memory.load_asked = None;
        } else if !loading && self.memory.load_asked != Some(count) {
            self.memory.load_asked = Some(count);
            self.out.load_more = true;
        }
    }

    /// The summary row: a strong cell of each column's footer, on the surface under a border,
    /// named `Summary`; it takes focus but is never selected or activated (RC-TABLE-12.1).
    pub(super) fn footer_row(&mut self, ui: &Ui, rect: Rect) {
        let theme = self.theme;
        let spot = Spot {
            row: self.footer_spot_row(),
            lane: None,
            part: Part::Cell,
        };
        let is_current = self.current == Some(spot);
        let id = self.id.with("footer");
        let response = ui.interact(
            rect,
            id,
            if is_current {
                Sense::click()
            } else {
                Sense::CLICK
            },
        );
        response.widget_info(|| WidgetInfo::labeled(accesskit::Role::Row, true, strings::SUMMARY));
        let index = spot.row;
        ui.ctx().accesskit_node_builder(id, |node| {
            node.set_role(accesskit::Role::Row);
            node.set_row_index(index);
        });
        let painter = ui.painter();
        painter.rect_filled(rect, self.round(rect), theme.surface());
        painter.hline(
            rect.x_range(),
            rect.top() + 0.5,
            Stroke::new(1.0, theme.border()),
        );
        let font = theme.font(self.table.size.font_size(theme.tokens), Weight::Strong);
        let rows = std::mem::take(&mut self.footer_rows);
        // With the owner's revision the texts hold as long as the kept order does.
        let kept = self.memory.order.clone();
        let kept = kept.filter(|_| !self.table.live_footers);
        let mut texts = match (&kept, self.memory.footers.take()) {
            (Some(order), Some((of, texts))) if Arc::ptr_eq(order, &of) => texts,
            _ => BTreeMap::new(),
        };
        for lane in self.draw_order() {
            let Some(Lane::Data(at)) = self.lane(lane) else {
                continue;
            };
            let Some(column) = self.column(at) else {
                continue;
            };
            let Some(footer) = &column.footer else {
                continue;
            };
            let cell = Rect::from_min_size(
                pos2(rect.left() + self.lane_left(lane), rect.top()),
                vec2(self.lane_width(lane), rect.height()),
            );
            if self.lane_pin(lane).is_some() {
                // `.ui-table__footer-cell[data-pinned] { background-color: var(--ref-surface) }`.
                let painter = ui.painter();
                painter.rect_filled(cell, self.round(cell), theme.surface());
                painter.hline(
                    cell.x_range(),
                    cell.top() + 0.5,
                    Stroke::new(1.0, theme.border()),
                );
            }
            let text = if kept.is_some() {
                texts
                    .entry(column.id.clone())
                    .or_insert_with(|| footer(&rows))
                    .clone()
            } else {
                footer(&rows)
            };
            let node = ui.interact(cell, id.with(lane), Sense::hover());
            node.widget_info(|| WidgetInfo::labeled(accesskit::Role::Cell, true, &text));
            ui.ctx().accesskit_node_builder(node.id, |node| {
                node.set_role(accesskit::Role::Cell);
                node.set_row_index(index);
                node.set_column_index(lane);
            });
            let inner = cell.shrink2(vec2(PADDING, 0.0));
            let galley = ui
                .painter()
                .layout_no_wrap(text, font.clone(), theme.text());
            let x = match column.align {
                ColumnAlign::Start => inner.left(),
                ColumnAlign::Center => inner.center().x - galley.size().x / 2.0,
                ColumnAlign::End => inner.right() - galley.size().x,
            };
            let y = cell.center().y - galley.size().y / 2.0;
            ui.painter()
                .with_clip_rect(inner.intersect(ui.clip_rect()))
                .galley(pos2(x, y), galley, theme.text());
        }
        self.footer_rows = rows;
        self.memory.footers = kept.map(|order| (order, texts));
        if is_current {
            self.focus_spot(ui, &response, rect, spot);
            if response.has_focus() {
                self.keys(ui, spot);
            }
        }
        if response.clicked() && !is_current {
            self.next = Some(spot);
        }
    }
}

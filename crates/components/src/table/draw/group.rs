//! Group header rows (RC-TABLE-13.2 to 13.4).

use egui::{
    Rect, Sense, Stroke, Ui, WidgetInfo, accesskit, pos2,
    text::{LayoutJob, TextFormat},
    vec2,
};
use rusty_theme::Weight;

use super::{Lane, PADDING, Part, Run, Spot};
use crate::{
    ColumnAlign, strings,
    table::{
        CellValue,
        group::{Aggregate, aggregate_values},
        tree::NodeKind,
    },
};

/// `.ui-table__group-count { margin-inline-start: 8px; padding: 0 6px; min-width: 20px }`.
const COUNT_GAP: f32 = 8.0;
const COUNT_PADDING: f32 = 6.0;
const COUNT_MIN_WIDTH: f32 = 20.0;
/// `.ui-table__group-count { line-height: 1.125rem }`.
const COUNT_HEIGHT: f32 = 18.0;

impl<T> Run<'_, '_, T> {
    /// Whether the key is a group header row's on this page.
    pub(super) fn is_group(&self, key: &str) -> bool {
        self.page
            .iter()
            .any(|node| node.kind == NodeKind::Group && node.key == key)
    }

    /// Collapses or expands a group, keeping the keys of groups not drawn now (RC-TABLE-13.4).
    pub(super) fn set_group_open(&mut self, key: &str, open: bool) {
        let changed = if open {
            self.state.collapsed_groups.remove(key)
        } else {
            self.state.collapsed_groups.insert(key.to_owned())
        };
        self.out.groups_changed |= changed;
    }

    /// A group header row on the surface: the expand button, the heading and the row count under
    /// the first data column, and each later column's aggregate; it takes focus but is never
    /// selected, dragged or activated (RC-TABLE-13.2, RC-TABLE-13.3).
    pub(super) fn group_header_row(&mut self, ui: &Ui, at: usize, rect: Rect) {
        let theme = self.theme;
        let tokens = theme.tokens;
        let Some((head_at, key, level, expanded)) = self
            .node(at)
            .and_then(|node| Some((node.group?, node.key.clone(), node.level, node.expanded)))
        else {
            return;
        };
        let Some((heading, count)) = self
            .groups
            .get(head_at)
            .map(|head| (head.heading.clone(), head.rows.len()))
        else {
            return;
        };
        let spot = Spot {
            row: at + 1,
            lane: None,
            part: Part::Cell,
        };
        let is_current = self.current == Some(spot);
        let row_id = self.row_id(&key);
        let response = ui.interact(
            rect,
            row_id,
            if is_current {
                Sense::click()
            } else {
                Sense::CLICK
            },
        );
        let count_words = strings::item_count(u32::try_from(count).unwrap_or(u32::MAX));
        let name = format!("{heading} {count_words}");
        response.widget_info(|| WidgetInfo::labeled(accesskit::Role::Row, true, &name));
        ui.ctx().accesskit_node_builder(row_id, |node| {
            node.set_role(accesskit::Role::Row);
            node.set_row_index(spot.row);
            node.set_level(level);
            node.set_expanded(expanded);
        });

        // `.ui-table__group-row { background: var(--ref-surface) }`.
        let painter = ui.painter();
        painter.rect_filled(rect, self.round(rect), theme.surface());
        painter.hline(
            rect.x_range(),
            rect.bottom() - 0.5,
            Stroke::new(1.0, theme.border()),
        );
        let label_lane = self
            .lanes
            .iter()
            .position(|lane| matches!(lane, Lane::Data(_)));
        let font = theme.font(self.table.size.font_size(tokens), Weight::Strong);
        let rows = self
            .groups
            .get_mut(head_at)
            .map(|head| std::mem::take(&mut head.rows))
            .unwrap_or_default();
        for lane in self.draw_order() {
            let cell = Rect::from_min_size(
                pos2(rect.left() + self.lane_left(lane), rect.top()),
                vec2(self.lane_width(lane), rect.height() - 1.0),
            );
            if self.lane_pin(lane).is_some() {
                let painter = ui.painter();
                let full = Rect::from_min_max(cell.min, pos2(cell.max.x, rect.max.y));
                painter.rect_filled(full, self.round(full), theme.surface());
                painter.hline(
                    full.x_range(),
                    full.bottom() - 0.5,
                    Stroke::new(1.0, theme.border()),
                );
            }
            let Some(Lane::Data(column_at)) = self.lane(lane) else {
                continue;
            };
            if Some(lane) == label_lane {
                let room = self.expand_button(ui, at, cell, 0.0, &heading);
                let left = cell.left() + PADDING + room;
                let galley =
                    ui.painter()
                        .layout_no_wrap(heading.clone(), font.clone(), theme.text());
                let y = cell.center().y - galley.size().y / 2.0;
                let label_width = galley.size().x;
                // The heading may spill over the empty cells beside it.
                let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
                painter.galley(pos2(left, y), galley, theme.text());
                self.paint_count(
                    ui,
                    rect,
                    pos2(left + label_width + COUNT_GAP, cell.center().y),
                    count,
                );
                continue;
            }
            let Some(column) = self.column(column_at) else {
                continue;
            };
            let Some(aggregate) = &column.aggregate else {
                continue;
            };
            let text = match aggregate {
                Aggregate::Custom(custom) => custom(&rows),
                built_in
                @ (Aggregate::Count | Aggregate::Sum | Aggregate::Min | Aggregate::Max) => {
                    let values: Vec<CellValue> =
                        rows.iter().map(|row| (column.value)(row)).collect();
                    aggregate_values(&values, built_in)
                }
            };
            let node = ui.interact(cell, row_id.with(lane), Sense::hover());
            node.widget_info(|| WidgetInfo::labeled(accesskit::Role::Cell, true, &text));
            ui.ctx().accesskit_node_builder(node.id, |node| {
                node.set_role(accesskit::Role::Cell);
                node.set_row_index(spot.row);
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
        if let Some(head) = self.groups.get_mut(head_at) {
            head.rows = rows;
        }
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

    /// The row count pill: `.ui-table__group-count`, on hover, medium small text, fully round.
    fn paint_count(&self, ui: &Ui, clip: Rect, left_center: egui::Pos2, count: usize) {
        let theme = self.theme;
        let tokens = theme.tokens;
        let mut job = LayoutJob::default();
        job.append(
            &count.to_string(),
            0.0,
            TextFormat::simple(
                theme.font(tokens.font_size_sm, Weight::Medium),
                theme.text(),
            ),
        );
        let galley = ui.painter().layout_job(job);
        let width = (galley.size().x + 2.0 * COUNT_PADDING).max(COUNT_MIN_WIDTH);
        let pill = Rect::from_min_size(
            pos2(left_center.x, left_center.y - COUNT_HEIGHT / 2.0),
            vec2(width, COUNT_HEIGHT),
        );
        let painter = ui.painter().with_clip_rect(clip.intersect(ui.clip_rect()));
        painter.rect_filled(pill, rusty_theme::radius(tokens.radius_full), theme.hover());
        painter.galley(pill.center() - galley.size() / 2.0, galley, theme.text());
    }
}

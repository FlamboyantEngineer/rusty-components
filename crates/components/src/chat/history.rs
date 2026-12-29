//! The header's recent conversations (RC-CHAT-5.5). The host supplies the same rows as a
//! `ChatList` and owns the actual switch. Focus stays in the search field while picking.

use std::borrow::Cow;

use egui::{
    Frame, Key, Modifiers, Rect, Response, ScrollArea, Sense, Stroke, Ui, UiBuilder, Vec2,
    accesskit::Role, pos2, vec2,
};
use rusty_theme::{Size, Theme, Weight};

use super::Chat;
use crate::common::text_edit::BareText;
use crate::{
    ChatConversation, Glyph, InitialFocus, Placement, PlacementAlign, Popover,
    chat_transcript::chat_timestamp, common::access, fit::one_line, strings,
    text_match::text_filter,
};

#[derive(Clone, Copy)]
pub(super) enum Rows<'a> {
    Ready(&'a [ChatConversation]),
    Build(&'a dyn Fn() -> Vec<ChatConversation>),
}

#[derive(Clone, Debug, Default)]
pub(super) struct Menu {
    pub(super) open: bool,
    query: String,
    /// Keep the keyboard target by id. Its last index avoids searching unchanged rows.
    active: Option<(usize, egui::Id)>,
    offset: f32,
}

impl Menu {
    pub(super) fn show(
        &mut self,
        trigger: &Response,
        chat_rect: Rect,
        chats: Rows<'_>,
        chat: &Chat<'_>,
    ) -> Option<String> {
        let screen = trigger.ctx.content_rect().shrink(12.0); // RC-OVERLAY-1.1
        let on_screen =
            |rect| crate::common::layer::on_screen(&trigger.ctx, trigger.layer_id, rect);
        let chat_rect = on_screen(chat_rect);
        let mut anchor = on_screen(trigger.rect);
        // Align with the header's end. The compact history panel is at most 24rem wide.
        let width = chat_rect.width().min(384.0).min(screen.width());
        anchor.max.x = chat_rect.right();
        anchor.min.x = anchor.right() - width;
        // DEFAULT_DROPDOWN_OFFSET and room for the panel's border on both edges.
        let gap = 4.0;
        let room = (screen.bottom() - anchor.bottom()).max(anchor.top() - screen.top()) - gap - 2.0;
        let mut open = self.open;
        if trigger.clicked() {
            trigger.request_focus();
        }
        let panel = Popover::new("recent-chats")
            .label(strings::CHAT_HISTORY)
            .placement(Placement::BOTTOM.align(PlacementAlign::End))
            .offset(gap)
            .match_trigger_width(true)
            .flush(true)
            .initial_focus(InitialFocus::First)
            .show_open(
                &trigger.ctx,
                &mut open,
                Some(trigger),
                anchor,
                |ui, close| {
                    let rows = match chats {
                        Rows::Ready(rows) => Cow::Borrowed(rows),
                        Rows::Build(build) => Cow::Owned(build()),
                    };
                    let picked = self.contents(ui, room, &rows, chat);
                    if picked.is_some() {
                        close.close();
                    }
                    picked
                },
            );
        access::accesskit_node(&trigger.ctx, trigger.id, &mut |node| {
            node.set_expanded(open);
        });
        if self.open && !open {
            *self = Self::default();
        }
        self.open = open;
        panel.inner.flatten()
    }

    fn contents(
        &mut self,
        ui: &mut Ui,
        room: f32,
        chats: &[ChatConversation],
        chat: &Chat<'_>,
    ) -> Option<String> {
        let theme = Theme::of(ui);
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        let field = search_field(ui, &theme, &mut self.query);
        let filter = text_filter(&self.query);
        let rows: Vec<_> = chats
            .iter()
            .filter(|row| filter.as_ref().is_none_or(|holds| holds(&row.title)))
            .collect();
        let count = rows.len();
        let height = Size::Md.control_height(theme.tokens);
        // .ui-menu { padding: 4px }. Keep the search visible above up to nine rows.
        let padding = 4;
        let viewport =
            (room - field.rect.height() - 2.0 * f32::from(padding)).clamp(height, 9.0 * height);
        if count == 0 {
            self.active = None;
            self.offset = 0.0;
            let message = if filter.is_none() {
                strings::NO_CONVERSATIONS
            } else {
                strings::NO_MATCHING_CONVERSATIONS
            };
            ui.vertical_centered(|ui| {
                ui.add_space(f32::from(padding));
                ui.label(crate::common::rich_body(ui, message).color(theme.muted()));
                ui.add_space(f32::from(padding));
            });
            return None;
        }
        let into_view = |offset: f32, index: usize| {
            let top = index as f32 * height;
            offset.clamp((top + height - viewport).max(0.0), top)
        };
        let row_id = |row: &ChatConversation| field.id.with(&row.id);
        let mut active = if field.changed() {
            self.offset = 0.0;
            0
        } else if let Some((index, id)) = self.active
            && rows.get(index).is_some_and(|row| row_id(row) == id)
        {
            index
        } else {
            let target = match self.active {
                Some((_, id)) => rows.iter().position(|row| row_id(row) == id),
                // Open on the current conversation, so Enter stays on it.
                None if self.query.is_empty() => rows
                    .iter()
                    .position(|row| chat.conversation == Some(row.id.as_str())),
                None => None,
            };
            let index = target.unwrap_or(0);
            self.offset = into_view(self.offset, index);
            index
        };
        let mut picked = None;
        if field.has_focus()
            && !ui.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Ime(_))))
        {
            let key = |key| ui.input_mut(|i| i.consume_key(Modifiers::NONE, key));
            let previous = active;
            if key(Key::ArrowDown) {
                active = (previous + 1) % count;
            } else if key(Key::ArrowUp) {
                active = (previous + count - 1) % count;
            }
            if active != previous {
                self.offset = into_view(self.offset, active);
            }
            if key(Key::Enter) {
                picked = rows.get(active).map(|row| row.id.clone());
            }
        }
        let now = chat.now.unwrap_or_else(|| {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_mins(1));
            jiff::Timestamp::now().as_second() as f64
        });
        let list = UiBuilder::new()
            .accessibility_role(Role::ListBox)
            .accessibility_label(strings::CHAT_HISTORY);
        crate::common::access::scope(ui, list, |ui| {
            Frame::NONE.inner_margin(padding).show(ui, |ui| {
                let output = ScrollArea::vertical()
                    .auto_shrink([false, true])
                    .max_height(viewport)
                    .vertical_scroll_offset(self.offset)
                    .show_rows(ui, height, count, |ui, range| {
                        for (index, &row) in
                            rows.iter().enumerate().skip(range.start).take(range.len())
                        {
                            let (rect, _) = ui.allocate_exact_size(
                                vec2(ui.available_width(), height),
                                Sense::hover(),
                            );
                            let response = ui.interact(rect, row_id(row), Sense::CLICK);
                            if response.hovered() && ui.input(|i| i.pointer.is_moving()) {
                                active = index;
                            }
                            if response.clicked() {
                                picked = Some(row.id.clone());
                            }
                            draw_row(ui, &response, row, chat, now, index == active);
                        }
                    });
                // A pass that only measures the panel does not know how far the list scrolls.
                if !ui.is_sizing_pass() {
                    self.offset = output.state.clamped_offset().y;
                }
            });
        });
        if let Some(row) = rows.get(active) {
            let id = row_id(row);
            self.active = Some((active, id));
            access::accesskit_node(ui.ctx(), field.id, &mut |node| {
                node.set_active_descendant(id.accesskit_id());
            });
        }
        picked
    }
}

/// .ui-command-palette__search with the small icon and text of a chat search.
fn search_field(ui: &mut Ui, theme: &Theme, text: &mut String) -> Response {
    let tokens = theme.tokens;
    let side = Size::Sm.icon_size(tokens);
    let height = Size::Lg.control_height(tokens);
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
    // .ui-command-palette__search { padding: 0 12px; gap: 8px; border-bottom: 1px solid }
    let mut input = rect.shrink2(vec2(12.0, 0.0));
    let center = pos2(input.left() + side / 2.0, input.center().y);
    Glyph::MagnifyingGlass.paint(
        ui.painter(),
        Rect::from_center_size(center, Vec2::splat(side)),
        theme.muted(),
    );
    input.min.x += side + 8.0;
    let font = theme.font(tokens.font_size_sm, Weight::Regular);
    let field_id = ui.make_persistent_id("chat-history-search");
    let look = BareText {
        placeholder: Some(strings::CHAT_HISTORY_SEARCH),
        min_size: input.size(),
        align: Some(egui::Align2::LEFT_CENTER),
        enabled: ui.is_enabled(),
        frame: Some(rect),
        ..BareText::new(field_id, &font, input.width())
    };
    let field = ui.place(input, |ui: &mut Ui| look.show(ui, text).response.response);
    crate::fit::hold_arrows(ui, &field);
    access::name_node(
        ui.ctx(),
        field.id,
        Role::SearchInput,
        strings::CHAT_HISTORY_SEARCH,
    );
    ui.painter().hline(
        rect.x_range(),
        rect.bottom() - 0.5,
        Stroke::new(1.0, theme.border()),
    );
    field
}

fn draw_row(
    ui: &Ui,
    response: &Response,
    row: &ChatConversation,
    chat: &Chat<'_>,
    now: f64,
    active: bool,
) {
    let theme = Theme::of(ui);
    let tokens = theme.tokens;
    let rect = response.rect;
    let painter = ui.painter_at(rect);
    let time = row
        .time
        .as_deref()
        .and_then(|value| chat_timestamp(value, &chat.time_zone))
        .map(|stamp| age(now - stamp.as_second() as f64));
    let current = chat.conversation == Some(row.id.as_str());
    access::info_labeled(response, Role::ListBoxOption, true, &row.title);
    access::accesskit_node(ui.ctx(), response.id, &mut |node| {
        node.set_selected(current);
        if let Some(time) = &time {
            node.set_description(time.as_str());
        }
    });
    if current || active || response.hovered() {
        let fill = if current {
            Theme::mix(theme.hover(), theme.pressed(), 0.5)
        } else {
            theme.hover()
        };
        painter.rect_filled(rect, rusty_theme::radius(tokens.radius_lg), fill);
    }
    // .ui-chat-list__conversation { padding: 2px 10px }, __time { margin-inline-start: 8px }
    let mut inner = rect.shrink2(vec2(10.0, 2.0));
    if let Some(time) = time {
        let font = theme.font(tokens.font_size_sm, Weight::Regular);
        let drawn = painter.text(
            inner.right_center(),
            egui::Align2::RIGHT_CENTER,
            time,
            font,
            theme.muted(),
        );
        inner.max.x = drawn.left() - 8.0;
    }
    let font = theme.font(tokens.font_size, Weight::Regular);
    let (title, _) = one_line(ui, &row.title, font, theme.text(), inner.width());
    let at = pos2(inner.left(), inner.center().y - title.size().y / 2.0);
    painter
        .with_clip_rect(inner)
        .galley(at, title, theme.text());
}

/// Elapsed time, in whole units. Months and years are approximate.
fn age(seconds: f64) -> String {
    let minutes = (seconds / 60.0) as u64;
    let days = minutes / (24 * 60);
    match days {
        0 if minutes == 0 => "now".to_owned(),
        0 if minutes < 60 => format!("{minutes}m"),
        0 => format!("{}h", minutes / 60),
        1..=6 => format!("{days}d"),
        7..=29 => format!("{}w", days / 7),
        30..=364 => format!("{}mo", days / 30),
        _ => format!("{}y", days / 365),
    }
}

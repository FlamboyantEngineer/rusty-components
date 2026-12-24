//! The chips of a multiple combobox: one pill per chosen option, with a remove button while the
//! combobox is editable (RC-COMBOBOX-3.1, RC-COMBOBOX-3.5; `labs/reference/tag-group.css`).

use egui::{
    Id, Key, Modifiers, Rect, Sense, Stroke, StrokeKind, Ui, Vec2, WidgetInfo, accesskit::Role,
    pos2, vec2,
};
use rusty_theme::{Size, Theme, Weight};

use crate::{
    Glyph,
    common::{focus_visible, galley, paint_focus_halo},
    strings,
};

/// `.ui-tag-group__tag`: 22 px tall, 18 px at `sm` (an `xs` or `sm` field), 26 px at `lg`.
pub(crate) fn chip_height(size: Size) -> f32 {
    match size {
        Size::Xs | Size::Sm => 18.0,
        Size::Md => 22.0,
        Size::Lg => 26.0,
    }
}

/// A chip: the chosen id, its label, and its icon or a person's avatar.
pub(crate) type Chip = (String, String, Option<Glyph>, Option<super::PickerAvatar>);

/// Draws the chips of `chosen`; returns the id whose chip was removed.
pub(crate) fn chips(
    ui: &mut Ui,
    id: Id,
    chosen: &[Chip],
    size: Size,
    editable: bool,
    input_id: Id,
) -> Option<String> {
    let theme = Theme::of(ui);
    let tokens = theme.tokens;
    let height = chip_height(size);
    let (font_size, pad) = match size {
        Size::Xs | Size::Sm => (tokens.font_size_2xs, 6.0),
        Size::Md => (tokens.font_size_sm, 8.0),
        Size::Lg => (tokens.font_size, 10.0),
    };
    let font = theme.font(font_size, Weight::Regular);
    let mut removed = None;
    for (chosen_id, label, icon, avatar) in chosen {
        // A group's name is set in italics on its chip too
        // (`.ui-people-picker__person[data-kind='group']`, RC-PEOPLE-PICKER-2.2).
        let group = avatar.as_ref().is_some_and(|avatar| avatar.group);
        let text = egui::RichText::new(label.as_str());
        let text = galley(ui, if group { text.italics() } else { text }, font.clone());
        // A person's avatar fills the 16 px chip icon box (`.ui-people-picker__avatar`).
        let icon_room = if avatar.is_some() {
            16.0 + 4.0
        } else if icon.is_some() {
            14.0 + 4.0
        } else {
            0.0
        };
        // `[data-allows-removing] { padding-inline-end: 3px }`; the remove button is 16 px, 4 px
        // after the label.
        let end = if editable { 4.0 + 16.0 + 3.0 } else { pad };
        let max = ui.max_rect().width();
        let width = (pad + icon_room + text.size().x + end).min(max);
        let (rect, chip) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
        chip.widget_info(|| WidgetInfo::labeled(Role::Label, true, label));
        let painter = ui.painter();
        painter.rect(
            rect,
            rusty_theme::radius(tokens.radius_full),
            theme.surface(),
            Stroke::new(
                1.0,
                if chip.hovered() {
                    theme.border_strong()
                } else {
                    theme.border()
                },
            ),
            StrokeKind::Inside,
        );
        let mut x = rect.left() + pad;
        if let Some(avatar) = avatar {
            let avatar_rect =
                Rect::from_min_size(pos2(x - 2.0, rect.center().y - 8.0), Vec2::splat(16.0));
            // `.ui-people-picker__avatar { font-size: 0.4375rem }`.
            avatar
                .avatar(Size::Xs)
                .paint_sized(ui, avatar_rect, Some(7.0));
            x += icon_room - 2.0;
        } else if let Some(glyph) = icon {
            let glyph_rect = Rect::from_min_size(pos2(x, rect.center().y - 7.0), Vec2::splat(14.0));
            glyph.paint(painter, glyph_rect, theme.muted());
            x += icon_room;
        }
        let text_room = rect.right() - end - x;
        painter
            .with_clip_rect(Rect::from_min_max(
                pos2(x, rect.top()),
                pos2(x + text_room, rect.bottom()),
            ))
            .galley(
                pos2(x, rect.center().y - text.size().y / 2.0),
                text,
                theme.text(),
            );
        if editable {
            let button = Rect::from_center_size(
                pos2(rect.right() - 3.0 - 8.0, rect.center().y),
                Vec2::splat(16.0),
            );
            let response = ui.interact(
                button,
                id.with(("remove", chosen_id.as_str())),
                Sense::click(),
            );
            let name = strings::remove_item(label);
            response.widget_info(|| WidgetInfo::labeled(Role::Button, true, &name));
            if response.hovered() {
                ui.painter()
                    .circle_filled(button.center(), 8.0, theme.hover());
            }
            Glyph::XMark.paint(
                ui.painter(),
                Rect::from_center_size(button.center(), Vec2::splat(12.0)),
                theme.muted(),
            );
            if focus_visible(&response) {
                paint_focus_halo(ui.painter(), button, rusty_theme::radius(8.0), &theme);
            }
            let keyed = response.has_focus()
                && ui.input_mut(|input| {
                    input.consume_key(Modifiers::NONE, Key::Delete)
                        || input.consume_key(Modifiers::NONE, Key::Backspace)
                });
            if response.clicked() || keyed {
                if response.has_focus() {
                    ui.memory_mut(|memory| memory.request_focus(input_id));
                }
                removed = Some(chosen_id.clone());
            }
        }
    }
    removed
}

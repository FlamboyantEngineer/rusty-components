//! The chips of a multiple combobox: one pill per chosen option, with a remove button while the
//! combobox is editable (RC-COMBOBOX-3.1, RC-COMBOBOX-3.5; `labs/reference/tag-group.css`).

use egui::{
    Id, Key, Modifiers, Rect, Sense, Ui, Vec2, WidgetInfo,
    accesskit::Role,
    pos2,
    text::{LayoutJob, TextFormat},
    vec2,
};
use rusty_theme::{Size, Theme};

use crate::common::access::Describe as _;
use crate::{
    Glyph, TagGroupSize, Tone,
    common::{focus_visible, paint_focus_halo},
    fit::one_line_job,
    strings,
    tag_group::{GAP, REMOVE, REMOVE_END, TagLook, TagState, paint_remove, paint_tag},
};

/// The chips of a field of `size`: the tags of a tag group, small ones in an `xs` or `sm` field.
pub(crate) fn chip_look(theme: &Theme, size: Size) -> TagLook {
    let size = match size {
        Size::Xs | Size::Sm => TagGroupSize::Sm,
        Size::Md => TagGroupSize::Md,
        Size::Lg => TagGroupSize::Lg,
    };
    TagLook::of_size(theme, size)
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
    let TagLook { height, pad, font } = chip_look(&theme, size);
    let mut removed = None;
    for (chosen_id, label, icon, avatar) in chosen {
        // A group's name is set in italics on its chip too
        // (`.ui-people-picker__person[data-kind='group']`, RC-PEOPLE-PICKER-2.2).
        let group = avatar.as_ref().is_some_and(|avatar| avatar.group);
        let format = TextFormat {
            italics: group,
            ..TextFormat::simple(font.clone(), theme.text())
        };
        let job = LayoutJob::single_section(label.clone(), format);
        let mut text = ui.fonts_mut(|fonts| fonts.layout_job(job.clone()));
        // A person's avatar fills the 16 px chip icon box (`.ui-people-picker__avatar`).
        let icon_room = if avatar.is_some() {
            16.0 + 4.0
        } else if icon.is_some() {
            14.0 + 4.0
        } else {
            0.0
        };
        let end = if editable {
            GAP + REMOVE + REMOVE_END
        } else {
            pad
        };
        let max = ui.max_rect().width();
        let natural = pad + icon_room + text.size().x + end;
        let width = natural.min(max);
        let (rect, chip) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
        chip.describe(&|| WidgetInfo::labeled(Role::Label, true, label));
        let look = TagState {
            tone: Tone::Neutral,
            usable: true,
            selected: false,
            hovered: chip.hovered(),
            ring: false,
        };
        let painter = paint_tag(ui, &theme, rect, &look);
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
            glyph.paint(&painter, glyph_rect, theme.muted());
            x += icon_room;
        }
        if width < natural {
            let room = rect.right() - end - x;
            text = one_line_job(ui, job, room);
        }
        let at = pos2(x, rect.center().y - text.size().y / 2.0);
        painter.galley(at, text, theme.text());
        if editable {
            let button = Rect::from_center_size(
                pos2(rect.right() - REMOVE_END - REMOVE / 2.0, rect.center().y),
                Vec2::splat(REMOVE),
            );
            let response = ui.interact(
                button,
                id.with(("remove", chosen_id.as_str())),
                Sense::click(),
            );
            let name = strings::remove_item(label);
            response.describe(&|| WidgetInfo::labeled(Role::Button, true, &name));
            paint_remove(&painter, &response, &theme);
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

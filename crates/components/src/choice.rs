//! Checkbox, radio, switch, segmented choice and tabs: picking among values (`specs/CHOICE.md`).

use egui::{
    Align2, Color32, CornerRadius, CursorIcon, EventFilter, Key, Rect, Response, Role, Sense,
    Stroke, StrokeKind, Ui, Vec2, Widget, WidgetInfo, WidgetText, pos2, vec2,
};
use rusty_theme::{Size, Theme, Weight};

use crate::{
    Glyph,
    common::{focus_visible, galley, paint_focus_inset},
};

/// The outline ui-components draws 2 pixels off a focused mark (`outline-offset: 2px`).
pub(crate) fn paint_focus_outline(ui: &Ui, rect: Rect, corner: CornerRadius, theme: &Theme) {
    ui.painter().rect_stroke(
        rect.expand(4.0),
        CornerRadius::from(corner.nw.saturating_add(4)),
        Stroke::new(2.0, theme.focus()),
        StrokeKind::Inside,
    );
}

/// Allocates a mark-then-label row as tall as a control of `size` and paints the label.
fn mark_row(
    ui: &mut Ui,
    size: Size,
    mark: Vec2,
    gap: f32,
    label: &WidgetText,
    theme: &Theme,
) -> (Rect, Rect, Response) {
    let tokens = theme.tokens;
    let text = galley(ui, label.clone(), theme.control_font(size, Weight::Regular));
    let has_label = !label.is_empty();
    let width = mark.x + if has_label { gap + text.size().x } else { 0.0 };
    let height = size.control_height(tokens).max(text.size().y);
    let sense = if ui.is_enabled() {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(vec2(width, height), sense);
    let mark_rect = Rect::from_min_size(pos2(rect.min.x, rect.center().y - mark.y / 2.0), mark);
    if has_label && ui.is_rect_visible(rect) {
        let color = if ui.is_enabled() {
            theme.text()
        } else {
            theme.disabled(theme.text())
        };
        let pos = Align2::LEFT_CENTER
            .anchor_size(pos2(mark_rect.max.x + gap, rect.center().y), text.size())
            .min;
        ui.painter().galley(pos, text, color);
    }
    (rect, mark_rect, response)
}

/// A checkbox before its label, flipping `checked` on click or Space (RC-CHECKBOX-1).
#[must_use = "add it with `ui.add(checkbox)`"]
pub struct Checkbox<'a> {
    checked: &'a mut bool,
    label: WidgetText,
    size: Size,
    indeterminate: bool,
    invalid: bool,
}

impl<'a> Checkbox<'a> {
    /// A checkbox bound to `checked`.
    pub fn new(checked: &'a mut bool, label: impl Into<WidgetText>) -> Self {
        Self {
            checked,
            label: label.into(),
            size: Size::Md,
            indeterminate: false,
            invalid: false,
        }
    }

    /// The control size.
    pub fn size(mut self, size: Size) -> Self {
        self.size = size;
        self
    }

    /// Shows a dash for a mixed state, such as a parent of checked and unchecked children. A
    /// click still flips `checked`.
    pub fn indeterminate(mut self, indeterminate: bool) -> Self {
        self.indeterminate = indeterminate;
        self
    }

    /// Draws the box in the danger color.
    pub fn invalid(mut self, invalid: bool) -> Self {
        self.invalid = invalid;
        self
    }
}

impl Widget for Checkbox<'_> {
    fn ui(self, ui: &mut Ui) -> Response {
        let theme = Theme::of(ui);
        let tokens = theme.tokens;
        let side = self.size.mark_size(tokens);
        let (_, mark, mut response) =
            mark_row(ui, self.size, Vec2::splat(side), 6.0, &self.label, &theme);
        if response.clicked() {
            *self.checked = !*self.checked;
            response.mark_changed();
        }
        let checked = *self.checked;
        let enabled = ui.is_enabled();
        response.widget_info(|| {
            WidgetInfo::selected(Role::CheckBox, enabled, checked, self.label.text())
        });
        if ui.is_rect_visible(mark) {
            let corner = paint_checkbox_mark(
                ui,
                mark,
                CheckMark {
                    checked,
                    indeterminate: self.indeterminate,
                    invalid: self.invalid,
                    hovered: response.hovered(),
                    enabled,
                },
                &theme,
            );
            if focus_visible(&response) {
                paint_focus_outline(ui, mark, corner, &theme);
            }
        }
        response.on_hover_cursor(CursorIcon::PointingHand)
    }
}

/// What a checkbox mark shows.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct CheckMark {
    pub checked: bool,
    pub indeterminate: bool,
    pub invalid: bool,
    pub hovered: bool,
    pub enabled: bool,
}

/// Paints a checkbox's box and mark into `mark`, as [`Checkbox`] draws it, and returns its corner.
pub(crate) fn paint_checkbox_mark(
    ui: &Ui,
    mark: Rect,
    state: CheckMark,
    theme: &Theme,
) -> CornerRadius {
    let tokens = theme.tokens;
    let on = state.checked || state.indeterminate;
    let border = if state.invalid {
        tokens.danger.color()
    } else if on {
        theme.accent()
    } else if state.hovered {
        theme.accent_ink()
    } else {
        theme.border_strong()
    };
    let fill = if on { theme.accent() } else { theme.canvas() };
    let (fill, border, glyph) = if state.enabled {
        (fill, border, theme.on_fill())
    } else {
        (
            theme.disabled(fill),
            theme.disabled(border),
            theme.disabled(theme.on_fill()),
        )
    };
    let corner = rusty_theme::radius(tokens.radius_sm);
    let painter = ui.painter();
    painter.rect(
        mark,
        corner,
        fill,
        Stroke::new(1.0, border),
        StrokeKind::Inside,
    );
    let inner = mark.shrink(2.0);
    if state.indeterminate {
        Glyph::Minus.paint_with_width(painter, inner, glyph, 2.5);
    } else if state.checked {
        Glyph::Check.paint_with_width(painter, inner, glyph, 2.5);
    }
    corner
}

/// A radio button: picks `value` into `current` (RC-CHOICE-1). Lay several out in a row or a
/// column for a choice group.
#[must_use = "add it with `ui.add(radio)`"]
pub struct Radio<'a, T: PartialEq + Clone> {
    current: &'a mut T,
    value: T,
    label: WidgetText,
    size: Size,
}

impl<'a, T: PartialEq + Clone> Radio<'a, T> {
    /// A radio that sets `current` to `value` when picked.
    pub fn new(current: &'a mut T, value: T, label: impl Into<WidgetText>) -> Self {
        Self {
            current,
            value,
            label: label.into(),
            size: Size::Md,
        }
    }

    /// The control size.
    pub fn size(mut self, size: Size) -> Self {
        self.size = size;
        self
    }
}

impl<T: PartialEq + Clone> Widget for Radio<'_, T> {
    fn ui(self, ui: &mut Ui) -> Response {
        let theme = Theme::of(ui);
        let tokens = theme.tokens;
        let side = self.size.mark_size(tokens);
        let (_, mark, mut response) =
            mark_row(ui, self.size, Vec2::splat(side), 6.0, &self.label, &theme);
        if response.clicked() && *self.current != self.value {
            *self.current = self.value.clone();
            response.mark_changed();
        }
        let selected = *self.current == self.value;
        let enabled = ui.is_enabled();
        response.widget_info(|| {
            WidgetInfo::selected(Role::RadioButton, enabled, selected, self.label.text())
        });
        if ui.is_rect_visible(mark) {
            let painter = ui.painter();
            let border = if selected {
                theme.accent()
            } else if response.hovered() {
                theme.accent_ink()
            } else {
                theme.border_strong()
            };
            let fade = |color: Color32| {
                if enabled {
                    color
                } else {
                    theme.disabled(color)
                }
            };
            painter.circle(
                mark.center(),
                side / 2.0 - 0.5,
                fade(if selected {
                    theme.accent()
                } else {
                    theme.canvas()
                }),
                Stroke::new(1.0, fade(border)),
            );
            if selected {
                painter.circle_filled(mark.center(), side / 5.0, fade(theme.on_fill()));
            }
            if focus_visible(&response) {
                paint_focus_outline(ui, mark, CornerRadius::from((side / 2.0) as u8), &theme);
            }
        }
        response.on_hover_cursor(CursorIcon::PointingHand)
    }
}

/// A switch: a track with a sliding thumb before its label, flipping `on` (RC-SWITCH-1).
#[must_use = "add it with `ui.add(switch)`"]
pub struct Switch<'a> {
    on: &'a mut bool,
    label: WidgetText,
    size: Size,
}

impl<'a> Switch<'a> {
    /// A switch bound to `on`.
    pub fn new(on: &'a mut bool, label: impl Into<WidgetText>) -> Self {
        Self {
            on,
            label: label.into(),
            size: Size::Md,
        }
    }

    /// The control size, which scales the track and thumb too.
    pub fn size(mut self, size: Size) -> Self {
        self.size = size;
        self
    }
}

impl Widget for Switch<'_> {
    fn ui(self, ui: &mut Ui) -> Response {
        let theme = Theme::of(ui);
        let (track_width, track_height, thumb) = match self.size {
            Size::Xs => (22.0, 12.0, 6.0),
            Size::Sm => (26.0, 14.0, 8.0),
            Size::Md => (30.0, 18.0, 10.0),
            Size::Lg => (34.0, 20.0, 12.0),
        };
        let (_, track, mut response) = mark_row(
            ui,
            self.size,
            vec2(track_width, track_height),
            8.0,
            &self.label,
            &theme,
        );
        if response.clicked() {
            *self.on = !*self.on;
            response.mark_changed();
        }
        let on = *self.on;
        let enabled = ui.is_enabled();
        response.widget_info(|| WidgetInfo::selected(Role::Switch, enabled, on, self.label.text()));
        if ui.is_rect_visible(track) {
            let fade = |color: Color32| {
                if enabled {
                    color
                } else {
                    theme.disabled(color)
                }
            };
            let border = if response.hovered() {
                theme.accent_ink()
            } else if on {
                theme.accent()
            } else {
                theme.border_strong()
            };
            let fill = if on { theme.accent() } else { theme.surface() };
            let painter = ui.painter();
            let corner = rusty_theme::radius(track_height / 2.0);
            painter.rect(
                track,
                corner,
                fade(fill),
                Stroke::new(1.0, fade(border)),
                StrokeKind::Inside,
            );
            if response.is_pointer_button_down_on() {
                paint_focus_inset(painter, track, corner, &theme);
            }
            let inset = (track_height - 2.0 - thumb) / 2.0;
            // `.ui-switch__thumb { transition: inset-inline-start var(--ref-duration-fast) }`.
            let travel = crate::motion::toggle(
                ui.ctx(),
                response.id.with("thumb"),
                on,
                theme.tokens.duration_fast,
                crate::motion::Ease::Ease,
            );
            let left =
                track.min.x + 1.0 + inset + travel * (track_width - 2.0 - thumb - 2.0 * inset);
            let center = pos2(left + thumb / 2.0, track.center().y);
            painter.circle_filled(
                center,
                thumb / 2.0,
                fade(if on {
                    theme.on_fill()
                } else {
                    theme.border_strong()
                }),
            );
            if focus_visible(&response) {
                paint_focus_outline(ui, track, corner, &theme);
            }
        }
        response.on_hover_cursor(CursorIcon::PointingHand)
    }
}

/// Segments inside one frame, one of them selected; arrow keys move the selection
/// (RC-SEGMENTED-1).
#[must_use = "add it with `ui.add(segmented)`"]
pub struct SegmentedChoice<'a, T: PartialEq + Clone> {
    current: &'a mut T,
    options: Vec<(T, WidgetText)>,
    size: Size,
    equal: bool,
    icons: Option<Vec<Glyph>>,
}

impl<'a, T: PartialEq + Clone> SegmentedChoice<'a, T> {
    /// Segments for `options`, selecting into `current`.
    pub fn new<L: Into<WidgetText>>(
        current: &'a mut T,
        options: impl IntoIterator<Item = (T, L)>,
    ) -> Self {
        Self {
            current,
            options: options
                .into_iter()
                .map(|(value, label)| (value, label.into()))
                .collect(),
            size: Size::Md,
            equal: false,
            icons: None,
        }
    }

    /// Draws each segment as a square holding `icons[i]`, named by its label, which shows as a
    /// tooltip on hover and keyboard focus (`iconOnly`, RC-SEGMENTED-1.5).
    pub fn icon_only(mut self, icons: Vec<Glyph>) -> Self {
        self.icons = Some(icons);
        self
    }

    /// The control size.
    pub fn size(mut self, size: Size) -> Self {
        self.size = size;
        self
    }

    /// Gives every segment the widest one's width.
    pub fn equal(mut self, equal: bool) -> Self {
        self.equal = equal;
        self
    }
}

impl<T: PartialEq + Clone> Widget for SegmentedChoice<'_, T> {
    fn ui(self, ui: &mut Ui) -> Response {
        let theme = Theme::of(ui);
        let tokens = theme.tokens;
        let height = self.size.control_height(tokens);
        let padding = match self.size {
            Size::Xs => 6.0,
            Size::Sm => 8.0,
            Size::Md => 10.0,
            Size::Lg => 12.0,
        };
        let font = theme.control_font(self.size, Weight::Regular);
        let labels: Vec<_> = self
            .options
            .iter()
            .map(|(_, label)| galley(ui, label.clone(), font.clone()))
            .collect();
        let widest = labels
            .iter()
            .map(|label| label.size().x)
            .fold(0.0, f32::max);
        let widths: Vec<f32> = labels
            .iter()
            .map(|label| {
                if self.icons.is_some() {
                    height - 2.0
                } else {
                    (if self.equal { widest } else { label.size().x }) + padding * 2.0
                }
            })
            .collect();
        let total: f32 = widths.iter().sum::<f32>() + 2.0;
        let (frame, mut group) = ui.allocate_exact_size(vec2(total, height), Sense::hover());
        group.widget_info(|| WidgetInfo::new(Role::RadioGroup));
        let corner = rusty_theme::radius(tokens.radius);
        let enabled = ui.is_enabled();
        let fade = |color: Color32| {
            if enabled {
                color
            } else {
                theme.disabled(color)
            }
        };
        ui.painter().rect(
            frame,
            corner,
            fade(theme.canvas()),
            Stroke::new(1.0, fade(theme.border())),
            StrokeKind::Inside,
        );
        let selected_index = self
            .options
            .iter()
            .position(|(value, _)| value == self.current);
        let count = self.options.len();
        // One thumb slides between the segments over `--ref-duration`
        // (`.ui-segmented-choice__indicator { transition: translate, width, height }`,
        // RC-SEGMENTED-1.6).
        if let Some(index) = selected_index {
            let left = frame.min.x + 1.0 + widths[..index].iter().sum::<f32>();
            let target = Rect::from_min_size(
                pos2(left, frame.min.y + 1.0),
                vec2(widths[index], height - 2.0),
            );
            let thumb = crate::motion::tween_within(
                ui.ctx(),
                group.id.with("thumb"),
                target,
                frame.min,
                tokens.duration,
                crate::motion::Ease::Ease,
            );
            let inner = corner.at_least(1) - 1;
            let thumb_corner = CornerRadius {
                nw: if index == 0 { inner.nw } else { 0 },
                sw: if index == 0 { inner.sw } else { 0 },
                ne: if index + 1 == count { inner.ne } else { 0 },
                se: if index + 1 == count { inner.se } else { 0 },
            };
            ui.painter()
                .rect_filled(thumb, thumb_corner, fade(theme.selected()));
        }
        let mut x = frame.min.x + 1.0;
        let mut pick = None;
        for (index, ((value, label_text), (label, width))) in self
            .options
            .iter()
            .zip(labels.into_iter().zip(widths.iter().copied()))
            .enumerate()
        {
            let rect = Rect::from_min_size(pos2(x, frame.min.y + 1.0), vec2(width, height - 2.0));
            let id = group.id.with(index);
            let sense = if enabled {
                Sense::click()
            } else {
                Sense::hover()
            };
            let response = ui.interact(rect, id, sense);
            let selected = selected_index == Some(index);
            response.widget_info(|| {
                WidgetInfo::selected(Role::RadioButton, enabled, selected, label_text.text())
            });
            if response.clicked() {
                pick = Some(index);
            }
            if response.has_focus() && pick.is_none() {
                // The segments take the arrow keys, which egui would otherwise use to move focus.
                ui.memory_mut(|memory| {
                    memory.set_focus_lock_filter(
                        id,
                        EventFilter {
                            horizontal_arrows: true,
                            vertical_arrows: true,
                            ..EventFilter::default()
                        },
                    );
                });
                let step = ui.input(|input| {
                    if input.key_pressed(Key::ArrowRight) || input.key_pressed(Key::ArrowDown) {
                        Some(1)
                    } else if input.key_pressed(Key::ArrowLeft) || input.key_pressed(Key::ArrowUp) {
                        Some(count - 1)
                    } else {
                        None
                    }
                });
                if let Some(step) = step {
                    let next = (index + step) % count;
                    pick = Some(next);
                    ui.memory_mut(|memory| memory.request_focus(group.id.with(next)));
                }
            }
            let segment_corner = CornerRadius {
                nw: if index == 0 {
                    corner.nw.saturating_sub(1)
                } else {
                    0
                },
                sw: if index == 0 {
                    corner.sw.saturating_sub(1)
                } else {
                    0
                },
                ne: if index + 1 == count {
                    corner.ne.saturating_sub(1)
                } else {
                    0
                },
                se: if index + 1 == count {
                    corner.se.saturating_sub(1)
                } else {
                    0
                },
            };
            let painter = ui.painter();
            if !selected && response.hovered() && enabled {
                painter.rect_filled(rect, segment_corner, theme.hover());
            }
            if index > 0 {
                painter.vline(
                    rect.min.x - 0.5,
                    rect.y_range(),
                    Stroke::new(1.0, fade(theme.border())),
                );
            }
            if let Some(glyph) = self.icons.as_ref().and_then(|icons| icons.get(index)) {
                let side = self.size.icon_size(tokens);
                glyph.paint(
                    painter,
                    Rect::from_center_size(rect.center(), vec2(side, side)),
                    fade(theme.text()),
                );
                let _ = crate::tooltip::tooltip(response.clone(), label_text.text().to_owned());
            } else {
                let pos = Align2::CENTER_CENTER
                    .anchor_size(rect.center(), label.size())
                    .min;
                painter.galley(pos, label, fade(theme.text()));
            }
            let painter = ui.painter();
            if focus_visible(&response) {
                paint_focus_inset(painter, rect, segment_corner, &theme);
            }
            let _ = value;
            x += width;
        }
        if let Some(index) = pick
            && let Some((value, _)) = self.options.get(index)
            && *self.current != *value
        {
            *self.current = value.clone();
            group.mark_changed();
        }
        group
    }
}

/// A row of tabs with an underline under the selected one; the caller shows the selected tab's
/// panel below it (RC-TABS-1).
#[must_use = "add it with `ui.add(tabs)`"]
pub struct Tabs<'a, T: PartialEq + Clone> {
    current: &'a mut T,
    items: Vec<(T, WidgetText)>,
    size: Size,
    icons: Vec<Option<Glyph>>,
    descriptions: Vec<Option<String>>,
}

impl<'a, T: PartialEq + Clone> Tabs<'a, T> {
    /// Tabs for `tabs`, selecting into `current`.
    pub fn new<L: Into<WidgetText>>(
        current: &'a mut T,
        tabs: impl IntoIterator<Item = (T, L)>,
    ) -> Self {
        Self {
            current,
            items: tabs
                .into_iter()
                .map(|(value, label)| (value, label.into()))
                .collect(),
            size: Size::Md,
            icons: Vec::new(),
            descriptions: Vec::new(),
        }
    }

    /// Small (30 px), medium (36 px) or large (42 px) tabs.
    pub fn size(mut self, size: Size) -> Self {
        self.size = size;
        self
    }

    /// A glyph before each tab's label, by position (`.ui-tabs__icon`, RC-TABS-1.3).
    pub fn icons(mut self, icons: Vec<Option<Glyph>>) -> Self {
        self.icons = icons;
        self
    }

    /// Describes each tab to assistive technology, by position (RC-TABS-1.3).
    pub fn descriptions(mut self, descriptions: Vec<Option<String>>) -> Self {
        self.descriptions = descriptions;
        self
    }
}

impl<T: PartialEq + Clone> Widget for Tabs<'_, T> {
    fn ui(self, ui: &mut Ui) -> Response {
        let theme = Theme::of(ui);
        let tokens = theme.tokens;
        let (height, padding, font_size) = match self.size {
            Size::Xs | Size::Sm => (30.0, 10.0, tokens.font_size_sm),
            Size::Md => (36.0, 12.0, tokens.font_size_md),
            Size::Lg => (42.0, 16.0, tokens.font_size),
        };
        let selected_index = self
            .items
            .iter()
            .position(|(value, _)| value == self.current);
        // Each tab reserves its strong width, so selecting one never moves the others.
        let strong: Vec<_> = self
            .items
            .iter()
            .map(|(_, label)| galley(ui, label.clone(), theme.font(font_size, Weight::Strong)))
            .collect();
        let width = ui.available_width();
        let (list, mut group) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
        group.widget_info(|| WidgetInfo::new(Role::TabList));
        ui.painter().hline(
            list.x_range(),
            list.max.y - 0.5,
            Stroke::new(1.0, theme.border()),
        );
        let count = self.items.len();
        let enabled = ui.is_enabled();
        let mut x = list.min.x;
        let mut pick = None;
        let mut selected_rect = None;
        for (index, ((_, label_text), reserved)) in self.items.iter().zip(strong).enumerate() {
            let icon = self.icons.get(index).copied().flatten();
            // .ui-tabs__icon { width: icon-size-sm; margin-inline-end: 6px }
            let icon_room = if icon.is_some() {
                tokens.icon_size_sm + 6.0
            } else {
                0.0
            };
            let tab_width = reserved.size().x + icon_room + padding * 2.0;
            let rect = Rect::from_min_size(pos2(x, list.min.y), vec2(tab_width, height));
            let id = group.id.with(index);
            let response = ui.interact(
                rect,
                id,
                if enabled {
                    Sense::click()
                } else {
                    Sense::hover()
                },
            );
            let selected = selected_index == Some(index);
            response.widget_info(|| {
                WidgetInfo::selected(Role::Tab, enabled, selected, label_text.text())
            });
            if let Some(Some(description)) = self.descriptions.get(index) {
                let description = description.clone();
                ui.ctx()
                    .accesskit_node_builder(id, |node| node.set_description(description));
            }
            if response.clicked() {
                pick = Some(index);
            }
            if response.has_focus() && pick.is_none() {
                ui.memory_mut(|memory| {
                    memory.set_focus_lock_filter(
                        id,
                        EventFilter {
                            horizontal_arrows: true,
                            ..EventFilter::default()
                        },
                    );
                });
                let step = ui.input(|input| {
                    if input.key_pressed(Key::ArrowRight) {
                        Some((index + 1) % count)
                    } else if input.key_pressed(Key::ArrowLeft) {
                        Some((index + count - 1) % count)
                    } else if input.key_pressed(Key::Home) {
                        Some(0)
                    } else if input.key_pressed(Key::End) {
                        Some(count - 1)
                    } else {
                        None
                    }
                });
                if let Some(next) = step {
                    pick = Some(next);
                    ui.memory_mut(|memory| memory.request_focus(group.id.with(next)));
                }
            }
            let hovered = response.hovered() && enabled;
            let painter = ui.painter();
            if hovered {
                painter.rect_filled(
                    rect.shrink2(vec2(0.0, 0.0)),
                    CornerRadius::ZERO,
                    theme.hover(),
                );
            }
            let color = if selected || hovered {
                theme.text()
            } else {
                theme.muted()
            };
            let color = if enabled {
                color
            } else {
                theme.disabled(color)
            };
            let label = if selected {
                reserved
            } else {
                galley(
                    ui,
                    label_text.clone(),
                    theme.font(font_size, Weight::Regular),
                )
            };
            let content = vec2(label.size().x + icon_room, label.size().y);
            let start = Align2::CENTER_CENTER
                .anchor_size(rect.center(), content)
                .min;
            if let Some(icon) = icon {
                icon.paint(
                    painter,
                    Rect::from_center_size(
                        pos2(start.x + tokens.icon_size_sm / 2.0, rect.center().y),
                        Vec2::splat(tokens.icon_size_sm),
                    ),
                    color,
                );
            }
            painter.galley(pos2(start.x + icon_room, start.y), label, color);
            if selected {
                selected_rect = Some(rect);
            }
            if focus_visible(&response) {
                paint_focus_inset(painter, rect, CornerRadius::ZERO, &theme);
            }
            x += tab_width;
        }
        paint_tab_indicator(ui, group.id, group.rect.min, selected_rect, &theme);
        if let Some(index) = pick
            && let Some((value, _)) = self.items.get(index)
            && *self.current != *value
        {
            *self.current = value.clone();
            group.mark_changed();
        }
        group
    }
}

/// The selected tab's 2 px accent bar, sliding from the tab selected before over
/// `--ref-duration` (`.ui-tabs__indicator { transition: translate, width }`, RC-TABS-1.6).
/// `selected` is the selected tab's rect, or `None` when no tab is selected; the bar eases
/// relative to `origin`, the list's top-left, so it scrolls with the list.
pub(crate) fn paint_tab_indicator(
    ui: &Ui,
    id: egui::Id,
    origin: egui::Pos2,
    selected: Option<Rect>,
    theme: &Theme,
) {
    let Some(rect) = selected else {
        return;
    };
    // `.ui-tabs__indicator { bottom: -1px; height: 2px }` over the list's 1 px bottom border.
    let target = Rect::from_min_max(pos2(rect.min.x, rect.max.y - 2.0), rect.max);
    let bar = crate::motion::tween_within(
        ui.ctx(),
        id.with("indicator"),
        target,
        origin,
        theme.tokens.duration,
        crate::motion::Ease::Ease,
    );
    ui.painter()
        .rect_filled(bar, CornerRadius::ZERO, theme.accent());
}

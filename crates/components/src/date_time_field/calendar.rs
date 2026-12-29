//! The calendar popover of a date time field: presets, a month grid with its navigation, and the
//! quick actions (RC-DATE-TIME-FIELD-2, RC-DATE-TIME-FIELD-3; `labs/reference/date-time-field.css`).

use egui::{
    Context, Id, Key, Modifiers, Order, Rect, Sense, Shape, Stroke, Ui, Vec2, WidgetInfo,
    accesskit::Role, layers::ShapeIdx, pos2, vec2,
};
use rusty_theme::{Size, Theme, Weight};

use crate::common::access::Describe as _;
use crate::common::keys::take_exact;
use crate::common::part::str_part;
use crate::{
    Button, Date, Glyph, Placement, Variant,
    common::{focus_visible, galley, paint_focus_halo, press::pressed_within},
    picker::field_popup,
    strings,
};

/// `March 2026`.
pub(crate) fn month_heading(month: Date) -> String {
    let (year, month, _) = month.ymd();
    format!("{} {year}", crate::date::month_name(month))
}

/// The id of `date`'s button in the calendar `calendar`.
pub(crate) fn day_id(calendar: Id, date: Date) -> Id {
    calendar.with(("day", date.days()))
}

/// `Thursday, March 5, 2026`: a day cell's name.
pub(crate) fn day_name(date: Date) -> String {
    let (year, month, day) = date.ymd();
    format!(
        "{}, {} {day}, {year}",
        date.long_weekday_name(),
        crate::date::month_name(month)
    )
}

/// The first and last days a `YYYY-MM-DD` value can hold: the years 1 to 9999.
pub(crate) fn writable_days() -> (Date, Date) {
    let day = |year, month, day| Date::new(year, month, day).unwrap_or(Date::from_days(0));
    (day(1, 1, 1), day(9999, 12, 31))
}

/// The day a calendar opens on without a value, a clock or a bound: 1 January 2000.
pub(crate) fn start_day() -> Date {
    Date::new(2000, 1, 1).unwrap_or(Date::from_days(0))
}

/// The header of a page of days or periods, `width` wide: previous, the heading, next. A page
/// that is not `offered` cannot be stepped to. Gives the step taken, -1, 0 or 1, and whether a
/// button has focus.
pub(crate) fn page_header(
    ui: &mut Ui,
    theme: &Theme,
    width: f32,
    heading: &str,
    offered: [bool; 2],
    disabled: bool,
) -> (i64, bool) {
    let button = |ui: &mut Ui, glyph, name: &str, offered: bool| {
        ui.add(
            Button::icon(glyph, name)
                .variant(Variant::Ghost)
                .size(Size::Sm)
                .focusable_when_disabled(!disabled)
                .enabled(offered && !disabled),
        )
    };
    let [has_previous, has_next] = offered;
    ui.allocate_ui_with_layout(
        vec2(width, 28.0),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            ui.set_width(width);
            let previous = button(ui, Glyph::ChevronLeft, strings::PREVIOUS, has_previous);
            let font = theme.font(theme.tokens.font_size_md, Weight::Strong);
            let text = galley(ui, heading, font);
            let room = ui.available_width() - previous.rect.width();
            let (rect, response) =
                ui.allocate_exact_size(vec2(room.max(0.0), 28.0), Sense::hover());
            response.describe(&|| WidgetInfo::labeled(Role::Heading, true, heading));
            ui.painter()
                .galley(rect.center() - text.size() / 2.0, text, theme.text());
            let next = button(ui, Glyph::ChevronRight, strings::NEXT, has_next);
            let step = i64::from(next.clicked() && has_next)
                - i64::from(previous.clicked() && has_previous);
            (step, previous.has_focus() || next.has_focus())
        },
    )
    .inner
}

/// `repeating-linear-gradient(135deg, transparent 0 4px, <color> 4px 5px)` over a square day: a
/// 1 px line every 5 px along the diagonal. The last one, in the rounded corner, is left out.
fn hatch(day: Rect, stroke: Stroke) -> impl Iterator<Item = Shape> {
    let side = day.width();
    (0_u8..)
        .map(|line| (f32::from(line) * 5.0 + 4.5) * std::f32::consts::SQRT_2)
        .take_while(move |along| *along < 2.0 * side - 3.0)
        .map(move |along| {
            let (far, near) = (along.min(side), (along - side).max(0.0));
            let ends = [vec2(near, far), vec2(far, near)];
            Shape::line_segment(ends.map(|end| day.min + end), stroke)
        })
}

/// What the calendar is given.
pub(crate) struct Calendar<'a> {
    pub id: Id,
    pub anchor: Rect,
    /// The side of the anchor the popover opens on.
    pub placement: Placement,
    pub label: &'a str,
    /// The first day of the month shown.
    pub view: Date,
    /// The day that holds the grid's tab stop.
    pub focus: Date,
    /// Moves keyboard focus to `focus` this pass.
    pub focus_now: bool,
    /// The chosen days: one day twice, or a range's ends.
    pub selected: Option<(Date, Date)>,
    /// Whether the chosen days are a range.
    pub range: bool,
    pub today: Option<Date>,
    /// The first and last days focus can reach; the days beyond them and their months are shut.
    pub bounds: (Option<Date>, Option<Date>),
    /// Whether the whole calendar is off: none of its days takes focus.
    pub disabled: bool,
    /// Whether a day can be picked. A day within the bounds that cannot still takes focus.
    pub allowed: &'a dyn Fn(Date) -> bool,
    /// The days the application refuses, such as weekends, which are faded and hatched.
    pub unavailable: Option<&'a dyn Fn(Date) -> bool>,
    /// While a range is being chosen: its first day and the span the other end can reach.
    pub picking: Option<(Date, Date, Date)>,
    /// Days chosen one by one (a multi date field's set).
    pub set: &'a [Date],
    pub presets: &'a [(String, bool)],
    pub actions: &'a [(String, bool)],
}

/// What the calendar reports.
#[derive(Debug)]
pub(crate) struct Shown {
    pub rect: Rect,
    pub picked: Option<Date>,
    pub preset: Option<usize>,
    pub action: Option<usize>,
    pub view: Date,
    pub focus: Date,
    pub focus_next: bool,
    pub pressed_inside: bool,
    pub has_focus: bool,
}

impl Calendar<'_> {
    pub(crate) fn show(self, ctx: &Context) -> Shown {
        let theme = Theme::of_ctx(ctx);
        let float = field_popup(&theme, self.anchor, self.placement);
        let mut shown = self.shown();
        let ((), rect, _, _) = float.show(ctx, self.id.with("popover"), Order::Foreground, |ui| {
            crate::overlay::describe(ui, Role::Dialog, self.label);
            // `.ui-date-time-field__dialog { gap: 8px; padding: 8px }`.
            egui::Frame::new()
                .inner_margin(egui::Margin::same(8))
                .show(ui, |ui| self.body(ui, &theme, &mut shown));
        });
        shown.rect = rect;
        shown.pressed_inside = pressed_within(ctx, rect);
        shown
    }

    /// The calendar drawn in place (a multi date field's inline calendar): the header and the
    /// grid, with no popover.
    pub(crate) fn show_inline(self, ui: &mut Ui) -> Shown {
        let theme = Theme::of(ui);
        let mut shown = self.shown();
        let rect = ui
            .scope(|ui| {
                ui.spacing_mut().item_spacing = vec2(8.0, 4.0);
                self.header(ui, &theme, &mut shown);
                self.grid(ui, &theme, &mut shown);
            })
            .response
            .rect;
        shown.rect = rect;
        shown
    }

    /// The first and last days focus can reach: the bounds within the days a value can hold, and
    /// while a range is being chosen the span its other end can reach.
    fn limits(&self) -> (Date, Date) {
        let (first, last) = writable_days();
        let min = self.bounds.0.map_or(first, |min| min.max(first));
        let max = self.bounds.1.map_or(last, |max| max.min(last));
        self.picking
            .map_or((min, max), |(_, low, high)| (min.max(low), max.min(high)))
    }

    /// `date`, or the nearest day focus can reach.
    fn reachable(&self, date: Date) -> Date {
        let (min, max) = self.limits();
        date.min(max).max(min)
    }

    fn shown(&self) -> Shown {
        let focus = self.reachable(self.focus);
        Shown {
            rect: Rect::NOTHING,
            picked: None,
            preset: None,
            action: None,
            view: if focus == self.focus {
                self.view
            } else {
                focus.month_start(0)
            },
            focus,
            focus_next: false,
            pressed_inside: false,
            has_focus: false,
        }
    }

    /// The presets, the header, the grid and the actions.
    fn body(&self, ui: &mut Ui, theme: &Theme, shown: &mut Shown) {
        let row = ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
            let presets = (!self.presets.is_empty()).then(|| self.presets_column(ui, theme, shown));
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing = vec2(8.0, 4.0);
                self.header(ui, theme, shown);
                self.grid(ui, theme, shown);
                if !self.actions.is_empty() {
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        for (at, (label, enabled)) in self.actions.iter().enumerate() {
                            let response = ui.add(
                                Button::new(label.as_str())
                                    .variant(Variant::Ghost)
                                    .size(Size::Sm)
                                    .enabled(*enabled),
                            );
                            shown.has_focus |= response.has_focus();
                            if response.clicked() {
                                shown.action = Some(at);
                            }
                        }
                    });
                }
            });
            presets
        });
        if let Some((rule, presets)) = row.inner {
            // `padding-inline-end: 8px; border-inline-end: 1px`, both rows of the grid high.
            let shape = Shape::vline(
                presets.right() + 4.0,
                presets.top()..=row.response.rect.bottom(),
                Stroke::new(1.0, theme.border()),
            );
            ui.painter().set(rule, shape);
        }
    }

    /// `.ui-date-time-field__presets`: a column of ghost buttons. Answers the slot for the rule
    /// after it, which is as high as the calendar beside it, and the column's place.
    fn presets_column(&self, ui: &mut Ui, theme: &Theme, shown: &mut Shown) -> (ShapeIdx, Rect) {
        // As wide as the longest label with a small button's padding.
        let font = theme.control_font(Size::Sm, Weight::Regular);
        let width = self
            .presets
            .iter()
            .map(|(label, _)| galley(ui, label.as_str(), font.clone()).size().x)
            .fold(0.0, f32::max)
            + 2.0 * 12.0;
        let column = ui.allocate_ui_with_layout(
            vec2(width, 0.0),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                ui.set_width(width);
                ui.spacing_mut().item_spacing.y = 2.0;
                for (at, (label, enabled)) in self.presets.iter().enumerate() {
                    let response = ui.add(
                        Button::new(label.as_str())
                            .variant(Variant::Ghost)
                            .size(Size::Sm)
                            .full_width(true)
                            .enabled(*enabled),
                    );
                    shown.has_focus |= response.has_focus();
                    if response.clicked() {
                        shown.preset = Some(at);
                    }
                }
            },
        );
        let rule = ui.painter().add(Shape::Noop);
        ui.add_space(1.0);
        (rule, column.response.rect)
    }

    /// `.ui-date-time-field__calendar-header`: previous, the month heading, next. A page
    /// that lies beyond the bounds is not offered.
    fn header(&self, ui: &mut Ui, theme: &Theme, shown: &mut Shown) {
        let width = 7.0 * 30.0;
        let (min, max) = self.limits();
        let has_previous = shown.view.month_start(0) > min;
        let has_next = shown.view.month_start(1) <= max;
        let (step, has_focus) = page_header(
            ui,
            theme,
            width,
            &month_heading(shown.view),
            [has_previous, has_next],
            self.disabled,
        );
        shown.has_focus |= has_focus;
        if step != 0 {
            shown.view = shown.view.month_start(step);
            shown.focus = self.reachable(shown.focus.same_day_in(shown.view));
        }
    }

    /// `.ui-date-time-field__calendar-grid`: weekday headers and 28 px day cells 1 px apart.
    fn grid(&self, ui: &mut Ui, theme: &Theme, shown: &mut Shown) {
        let tokens = theme.tokens;
        let view = shown.view;
        let first = view.month_start(0);
        let offset = i64::from(first.weekday());
        let days = first.month_start(1).days() - first.days();
        let weeks = (offset + days + 6) / 7;
        let head_font = theme.font(tokens.font_size_xs, Weight::Medium);
        let (head, _) = ui.allocate_exact_size(vec2(7.0 * 30.0, 24.0), Sense::hover());
        for (at, name) in crate::date::WEEKDAY_NAMES.iter().enumerate() {
            let short = str_part(name, ..2);
            let text = galley(ui, short, head_font.clone());
            let center = pos2(head.left() + 15.0 + at as f32 * 30.0, head.center().y);
            ui.painter()
                .galley(center - text.size() / 2.0, text, theme.muted());
        }
        let (body, _) =
            ui.allocate_exact_size(vec2(7.0 * 30.0, weeks as f32 * 30.0), Sense::hover());
        let start = first.add_days(-offset);
        let font = theme.control_font(Size::Md, Weight::Regular);
        let strong = theme.control_font(Size::Md, Weight::Strong);
        let (mut moved, mut pointed) = (None, None);
        let (first_day, last_day) = self.limits();
        // The marked days: the chosen ones, or while a range is being chosen those from its first
        // to the focused one (RC-DATE-TIME-FIELD-4.3).
        let marked = self.picking.map_or(self.selected, |(anchor, _, _)| {
            Some((anchor.min(shown.focus), anchor.max(shown.focus)))
        });
        let pointing = ui.input(|input| input.pointer.delta() != Vec2::ZERO);
        for index in 0..weeks * 7 {
            let date = start.add_days(index);
            let row = (index / 7) as f32;
            let column = (index % 7) as f32;
            let rect = Rect::from_min_size(
                pos2(
                    body.left() + column * 30.0 + 1.0,
                    body.top() + row * 30.0 + 1.0,
                ),
                Vec2::splat(28.0),
            );
            let outside = date.month_start(0) != first;
            let reachable = first_day <= date && date <= last_day;
            let enabled = (self.allowed)(date) && reachable;
            let refused = reachable
                && !self.disabled
                && self.unavailable.is_some_and(|refuses| refuses(date));
            let id = day_id(self.id, date);
            let sense = match (enabled, date == shown.focus && !self.disabled) {
                (true, true) => Sense::click(),
                (true, false) => Sense::CLICK,
                // An unavailable day holds the focus the keys bring, so they can walk past it.
                (false, true) => Sense::focusable_noninteractive() | Sense::hover(),
                (false, false) => Sense::hover(),
            };
            let response = ui.interact(rect, id, sense);
            let within = marked.is_some_and(|(low, high)| low <= date && date <= high);
            let end = marked.is_some_and(|(low, high)| date == low || date == high);
            let selected = within || self.set.contains(&date);
            let name = day_name(date);
            crate::common::reveal_focus(&response);
            response.describe(&|| WidgetInfo::selected(Role::Button, enabled, selected, &name));
            // Pointing at a day while a range is being chosen focuses it, as it does in
            // ui-components.
            if self.picking.is_some() && pointing && response.hovered() && enabled {
                pointed = Some(date);
            }
            if response.has_focus() {
                shown.has_focus = true;
            }
            if self.focus_now && date == shown.focus {
                response.request_focus();
            }
            if response.clicked() && enabled {
                shown.picked = Some(date);
                shown.focus = date;
                // The keys go on from a range's first day.
                shown.focus_next = self.range && self.picking.is_none();
            }
            if response.has_focus() {
                let step = ui.input_mut(|input| {
                    let mut step = None;
                    for (key, days) in [
                        (Key::ArrowLeft, -1),
                        (Key::ArrowRight, 1),
                        (Key::ArrowUp, -7),
                        (Key::ArrowDown, 7),
                    ] {
                        if take_exact(input, Modifiers::NONE, key) {
                            step = Some(date.add_days(days));
                        }
                    }
                    if take_exact(input, Modifiers::NONE, Key::PageUp) {
                        step = Some(date.add_months(-1));
                    }
                    if take_exact(input, Modifiers::NONE, Key::PageDown) {
                        step = Some(date.add_months(1));
                    }
                    step
                });
                if step.is_some() {
                    moved = step;
                }
            }
            if !ui.is_rect_visible(rect) {
                continue;
            }
            let painter = ui.painter();
            let corner = rusty_theme::radius(tokens.radius_sm);
            let ends_filled = selected && (!self.range || end);
            // `[data-outside-month], [data-unavailable] { opacity: var(--ref-disabled-opacity) }`;
            // a day a range cannot reach is muted alone.
            let fade = |color| theme.faded(color, !outside && !refused);
            if ends_filled {
                painter.rect_filled(rect, corner, fade(theme.accent()));
            } else if selected {
                painter.rect_filled(rect, corner, fade(theme.selected()));
            } else if response.hovered() && enabled {
                painter.rect_filled(rect, corner, fade(theme.hover()));
            }
            if refused && !outside {
                painter.extend(hatch(rect, Stroke::new(1.0, fade(theme.border()))));
            }
            let today = self.today == Some(date);
            let color = if ends_filled {
                theme.on_fill()
            } else if outside || !enabled {
                theme.muted()
            } else {
                theme.text()
            };
            let color = fade(color);
            let text = galley(
                ui,
                date.ymd().2.to_string(),
                if today { strong.clone() } else { font.clone() },
            );
            let at = rect.center() - text.size() / 2.0;
            let width = text.size().x;
            let height = text.size().y;
            painter.galley(at, text, color);
            if today {
                // `[data-today] { text-decoration: underline }`.
                painter.hline(
                    at.x..=at.x + width,
                    at.y + height - 1.0,
                    Stroke::new(1.0, color),
                );
            }
            if focus_visible(&response) && response.has_focus() {
                paint_focus_halo(painter, rect, corner, theme);
            }
        }
        if let Some(next) = pointed.filter(|next| moved.is_none() && *next != shown.focus) {
            shown.focus = next;
            shown.focus_next = shown.has_focus;
            ui.ctx().request_repaint();
        }
        if let Some(next) = moved.map(|next| self.reachable(next)) {
            ui.memory_mut(|memory| memory.move_focus(egui::FocusDirection::None));
            shown.focus = next;
            if next.month_start(0) != view {
                shown.view = next.month_start(0);
            }
            shown.focus_next = true;
        }
    }
}

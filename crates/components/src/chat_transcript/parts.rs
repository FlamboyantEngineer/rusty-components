//! The parts around chat messages: quotes, date separators, the unread divider, typing indicators
//! and read receipts (RC-CHAT-TRANSCRIPT-5).

use egui::{
    Align, Color32, Painter, Pos2, Rect, Response, Role, Sense, Stroke, Ui, Widget, pos2, vec2,
};
use rusty_theme::{Size, Theme, Weight};

use crate::{
    Avatar, AvatarGroup, Date, Popover, UserIdentity,
    common::{focus_visible, galley, live_region, paint_focus_halo},
    date::{MONTH_NAMES, WEEKDAY_NAMES},
    relative_time::Clock,
    strings,
};

/// A quoted message: its author and an excerpt, or a button that jumps to it
/// (`ChatQuote`, RC-CHAT-TRANSCRIPT-5.1).
#[must_use = "show it with `.show(ui)`"]
pub struct ChatQuote {
    author: String,
    excerpt: String,
    pressable: bool,
}

impl ChatQuote {
    /// A quote of `excerpt` by `author` ("Unnamed" when blank).
    pub fn new(author: impl Into<String>, excerpt: impl Into<String>) -> Self {
        Self {
            author: author.into(),
            excerpt: excerpt.into(),
            pressable: false,
        }
    }

    /// Makes it a button (`onPress`): check [`Response::clicked`].
    pub fn pressable(mut self, pressable: bool) -> Self {
        self.pressable = pressable;
        self
    }

    /// Shows the quote.
    pub fn show(self, ui: &mut Ui) -> Response {
        let theme = Theme::of(ui);
        let tokens = theme.tokens;
        let author = if self.author.trim().is_empty() {
            strings::UNNAMED.to_owned()
        } else {
            self.author
        };
        // `padding: 4px 8px; border-inline-start: 3px; gap: 1px; font-size: sm`.
        let width = ui.available_width();
        let inner_width = (width - 8.0 - 8.0 - 3.0).max(0.0);
        let mut name = egui::text::LayoutJob::single_section(
            author.clone(),
            egui::TextFormat::simple(
                theme.font(tokens.font_size_sm, Weight::Strong),
                theme.text(),
            ),
        );
        name.wrap = egui::text::TextWrapping::truncate_at_width(inner_width);
        let mut excerpt = egui::text::LayoutJob::single_section(
            self.excerpt.clone(),
            egui::TextFormat::simple(
                theme.font(tokens.font_size_sm, Weight::Regular),
                theme.muted(),
            ),
        );
        excerpt.wrap = egui::text::TextWrapping::truncate_at_width(inner_width);
        let name = ui.fonts_mut(|f| f.layout_job(name));
        let excerpt = ui.fonts_mut(|f| f.layout_job(excerpt));
        let size = vec2(
            name.size().x.max(excerpt.size().x) + 19.0,
            name.size().y + 1.0 + excerpt.size().y + 8.0,
        );
        let sense = if self.pressable {
            Sense::click()
        } else {
            Sense::hover()
        };
        let (rect, response) = ui.allocate_exact_size(size, sense);
        if self.pressable {
            let label = strings::chat_quote_label(&author, &self.excerpt);
            crate::common::access::info_labeled(&response, Role::Button, true, &label);
        } else {
            let label = format!("{author}: {}", self.excerpt);
            crate::common::access::info_labeled(&response, Role::Label, true, &label);
        }
        let fill = if self.pressable && response.is_pointer_button_down_on() {
            theme.pressed()
        } else if self.pressable && response.hovered() {
            theme.hover()
        } else {
            Theme::mix(theme.canvas(), theme.text(), tokens.tint_subtle)
        };
        let corner = rusty_theme::radius(tokens.radius_sm);
        let painter = ui.painter();
        painter.rect_filled(rect, corner, fill);
        let bar = if self.pressable && response.has_focus() {
            theme.accent()
        } else {
            theme.border_strong()
        };
        painter.rect_filled(
            Rect::from_min_size(rect.min, vec2(3.0, rect.height())),
            egui::CornerRadius {
                nw: corner.nw,
                sw: corner.sw,
                ne: 0,
                se: 0,
            },
            bar,
        );
        let x = rect.min.x + 11.0;
        let name_height = name.size().y;
        painter.galley(pos2(x, rect.min.y + 4.0), name, theme.text());
        painter.galley(
            pos2(x, rect.min.y + 5.0 + name_height),
            excerpt,
            theme.muted(),
        );
        if self.pressable && focus_visible(&response) {
            paint_focus_halo(painter, rect, corner, &theme);
        }
        if self.pressable {
            response.on_hover_cursor(egui::CursorIcon::PointingHand)
        } else {
            response
        }
    }
}

/// `Saturday, April 18, 2026`.
fn full_date(date: Date) -> String {
    let (year, month, day) = date.ymd();
    format!(
        "{}, {} {day}, {year}",
        WEEKDAY_NAMES[date.weekday() as usize],
        MONTH_NAMES[month as usize - 1]
    )
}

/// The words of a date separator: Today, Yesterday or the full date, or none when `date` is
/// unreadable (RC-CHAT-TRANSCRIPT-5.2).
pub fn chat_day_label(date: &str, now: f64, utc_offset_seconds: i64) -> Option<String> {
    day_label(date, now, &Clock::Fixed(utc_offset_seconds))
}

/// [`chat_day_label`] on any clock.
fn day_label(date: &str, now: f64, reader: &Clock) -> Option<String> {
    let day = Date::parse(date.get(..10)?)?;
    let day = if date.len() > 10 {
        let stamp = date.parse::<jiff::Timestamp>().ok();
        match stamp {
            Some(stamp) => {
                let at = stamp.as_second();
                Date::from_days((at + reader.offset_at(at)).div_euclid(86_400))
            }
            None => day,
        }
    } else {
        day
    };
    let now = now.floor() as i64;
    let today = (now + reader.offset_at(now)).div_euclid(86_400);
    Some(match day.days() - today {
        0 => "Today".to_owned(),
        -1 => "Yesterday".to_owned(),
        _ => full_date(day),
    })
}

/// A line, the words, a line, as a separator marker draws them.
fn marker_line(ui: &mut Ui, words: &str, color: egui::Color32, weight: Weight) -> Response {
    let theme = Theme::of(ui);
    let tokens = theme.tokens;
    let text = galley(ui, words, theme.font(tokens.font_size_xs, weight));
    let width = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(vec2(width, text.size().y), Sense::hover());
    crate::common::access::info_labeled(&response, Role::Label, true, words);
    // `gap: 8px`; the lines take the rest.
    let x = rect.center().x - text.size().x / 2.0;
    let y = rect.center().y.round() + 0.5;
    let line = if color == theme.muted() {
        theme.border()
    } else {
        color
    };
    let painter = ui.painter();
    painter.hline(rect.min.x..=x - 8.0, y, Stroke::new(1.0, line));
    painter.hline(
        x + text.size().x + 8.0..=rect.max.x,
        y,
        Stroke::new(1.0, line),
    );
    painter.galley(pos2(x, rect.min.y), text, color);
    response
}

/// A day marker between messages: Today, Yesterday or the full date
/// (`ChatDateSeparator`, RC-CHAT-TRANSCRIPT-5.2).
#[must_use = "add it with `ui.add(separator)`"]
pub struct ChatDateSeparator {
    date: String,
    now: f64,
    clock: Clock,
}

impl ChatDateSeparator {
    /// The separator of `date` (`YYYY-MM-DD`, or a date and time read as a day), read against
    /// `now` in seconds since 1970 (UTC).
    pub fn new(date: impl Into<String>, now: f64) -> Self {
        Self {
            date: date.into(),
            now,
            clock: Clock::Fixed(0),
        }
    }

    /// The reader's clock offset east of UTC, in minutes; UTC by default.
    pub fn utc_offset_minutes(mut self, minutes: i32) -> Self {
        self.clock = Clock::Fixed(i64::from(minutes) * 60);
        self
    }

    /// The reader's time zone, in place of a fixed offset: a date and time from the other half
    /// of the year then stands under its own day.
    pub fn time_zone(mut self, time_zone: jiff::tz::TimeZone) -> Self {
        self.clock = Clock::Zone(time_zone);
        self
    }
}

impl Widget for ChatDateSeparator {
    fn ui(self, ui: &mut Ui) -> Response {
        let Some(words) = day_label(&self.date, self.now, &self.clock) else {
            return ui.allocate_response(egui::Vec2::ZERO, Sense::hover());
        };
        // Today and Yesterday move on at the reader's next midnight.
        if matches!(words.as_str(), "Today" | "Yesterday") {
            #[expect(clippy::cast_possible_truncation, reason = "seconds since 1970")]
            let now = self.now.floor() as i64;
            let today = (now + self.clock.offset_at(now)).div_euclid(86_400);
            let midnight = self.clock.instant_of((today + 1) * 86_400);
            #[expect(clippy::cast_precision_loss, reason = "at most about a day")]
            let wait = (midnight - now) as f64 - (self.now - self.now.floor());
            crate::common::repaint_after_seconds(ui.ctx(), wait.max(1.0));
        }
        let muted = Theme::of(ui).muted();
        marker_line(ui, &words, muted, Weight::Medium)
    }
}

/// The marker before the first unread message: "New messages" in the danger color
/// (`ChatUnreadDivider`, RC-CHAT-TRANSCRIPT-5.3).
#[must_use = "add it with `ui.add(divider)`"]
#[derive(Clone, Copy, Debug, Default)]
pub struct ChatUnreadDivider;

impl Widget for ChatUnreadDivider {
    fn ui(self, ui: &mut Ui) -> Response {
        let danger = Theme::of(ui).tokens.danger.color();
        marker_line(ui, strings::CHAT_NEW_MESSAGES, danger, Weight::Strong)
    }
}

/// Who is typing, with three pulsing dots, as a polite status (`ChatTypingIndicator`,
/// RC-CHAT-TRANSCRIPT-5.4).
#[must_use = "add it with `ui.add(indicator)`"]
pub struct ChatTypingIndicator {
    names: Vec<String>,
}

impl ChatTypingIndicator {
    /// The people typing, by display name, in order.
    pub fn new<S: Into<String>>(names: impl IntoIterator<Item = S>) -> Self {
        Self {
            names: names.into_iter().map(Into::into).collect(),
        }
    }
}

impl Widget for ChatTypingIndicator {
    fn ui(self, ui: &mut Ui) -> Response {
        let theme = Theme::of(ui);
        let tokens = theme.tokens;
        let names: Vec<&str> = self.names.iter().map(String::as_str).collect();
        let words = strings::chat_typing(&names);
        let width = ui.available_width();
        // `min-height: 20px; gap: 6px`; dots 5px, 3px apart.
        let (rect, response) = ui.allocate_exact_size(vec2(width, 20.0), Sense::hover());
        crate::common::access::info_labeled(&response, Role::Label, true, &words);
        live_region(ui, response.id, Role::Status, egui::accesskit::Live::Polite);
        // A role change after the label drops it: name the status again.
        ui.ctx()
            .accesskit_node_builder(response.id, |node| node.set_label(words.clone()));
        if words.is_empty() {
            return response;
        }
        let color = theme.muted();
        pulse_dots(
            ui,
            ui.painter(),
            pos2(rect.min.x, rect.center().y),
            5.0,
            3.0,
            color,
        );
        let x = rect.min.x + 3.0 * 5.0 + 2.0 * 3.0 + 6.0;
        let mut job = egui::text::LayoutJob::single_section(
            words.clone(),
            egui::TextFormat::simple(theme.font(tokens.font_size_sm, Weight::Regular), color),
        );
        job.wrap = egui::text::TextWrapping::truncate_at_width(rect.max.x - x);
        let text = ui.fonts_mut(|f| f.layout_job(job));
        ui.painter()
            .galley(pos2(x, rect.center().y - text.size().y / 2.0), text, color);
        response
    }
}

/// Who has read up to a message: their avatars, extra-small, at most `max_visible` with a `+N`
/// count, as one button that opens a list of everyone (`ChatReadReceipts`,
/// RC-CHAT-TRANSCRIPT-5.5).
#[must_use = "add it with `ui.add(receipts)`"]
pub struct ChatReadReceipts {
    readers: Vec<Avatar>,
    max_visible: usize,
}

impl ChatReadReceipts {
    /// The readers, each a name with optional avatar fields.
    pub fn new(readers: impl IntoIterator<Item = Avatar>) -> Self {
        Self {
            readers: readers.into_iter().collect(),
            max_visible: 3,
        }
    }

    /// Shows at most `count` avatars (3 by default).
    pub fn max_visible(mut self, count: usize) -> Self {
        self.max_visible = count;
        self
    }
}

impl Widget for ChatReadReceipts {
    fn ui(self, ui: &mut Ui) -> Response {
        let names: Vec<String> = self.readers.iter().map(Avatar::accessible_name).collect();
        let refs: Vec<&str> = names.iter().map(String::as_str).collect();
        let label = strings::chat_seen_by(&refs);
        let group = ui.add(
            AvatarGroup::new(self.readers.clone())
                .size(Size::Xs)
                .max_visible(self.max_visible)
                .label(label.clone()),
        );
        let id = ui.make_persistent_id(("chat-read-receipts", &names));
        let button = ui.interact(group.rect, id, Sense::click());
        crate::common::access::info_labeled(&button, Role::Button, true, &label);
        if focus_visible(&button) {
            let theme = Theme::of(ui);
            paint_focus_halo(
                ui.painter(),
                group.rect,
                rusty_theme::radius(theme.tokens.radius_full.min(127.0)),
                &theme,
            );
        }
        let readers = self.readers;
        Popover::new("readers")
            .label(label.clone())
            .show(&button, |ui, _| {
                ui.with_layout(egui::Layout::top_down(Align::Min), |ui| {
                    ui.spacing_mut().item_spacing.y = 6.0;
                    for reader in readers {
                        ui.add(UserIdentity::new(reader.size(Size::Sm)));
                    }
                });
            });
        button.on_hover_cursor(egui::CursorIcon::PointingHand)
    }
}

/// Three dots pulsing in turn from `start`, the middle of their left edge (`ref-chat-typing`,
/// `ref-chat-list-activity`): each rests at 35% and peaks at 30% of the loop, a sixth of the
/// loop after the one before, and rests under reduced motion (RC-MOTION-1.3). Off screen they
/// neither paint nor ask for frames.
pub(crate) fn pulse_dots(
    ui: &Ui,
    painter: &Painter,
    start: Pos2,
    dot: f32,
    gap: f32,
    color: Color32,
) {
    let rect = Rect::from_min_size(
        pos2(start.x, start.y - dot / 2.0),
        vec2(3.0 * dot + 2.0 * gap, dot),
    );
    if !painter.is_visible() || !painter.clip_rect().intersects(rect) {
        return;
    }
    let time = ui.input(|input| input.time);
    let duration = f64::from(Theme::of(ui).tokens.duration_loop.max(0.001));
    let still = crate::motion::reduced(ui.ctx());
    for index in 0..3u8 {
        let phase = ((time / duration) - f64::from(index) / 6.0).rem_euclid(1.0);
        let peak = if still || phase > 0.6 {
            0.0
        } else {
            1.0 - (phase - 0.3).abs() / 0.3
        };
        let center = pos2(
            start.x + f32::from(index) * (dot + gap) + dot / 2.0,
            start.y,
        );
        painter.circle_filled(
            center,
            dot / 2.0,
            color.gamma_multiply(0.35 + 0.65 * peak as f32),
        );
    }
    if !still {
        ui.ctx().request_repaint();
    }
}

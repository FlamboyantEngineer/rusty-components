//! Link, badge, shortcut and separator: small text pieces (`specs/TEXT.md`).

use egui::{
    Align2, CursorIcon, Rect, Response, Role, Sense, Stroke, StrokeKind, Ui, Vec2, Widget,
    WidgetInfo, pos2, vec2,
};
use rusty_theme::{Flavor, Size, Theme, Weight};

use crate::{
    Glyph, Tone,
    common::{focus_visible, galley, paint_focus_halo, setters},
};

/// When a link is underlined.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Underline {
    /// Only while hovered or focused; the link is medium weight so it keeps a cue besides color.
    /// The default of a standalone link.
    Hover,
    /// Always: the default of a link in running text.
    #[default]
    Always,
    /// Never; medium weight like `Hover`.
    None,
}

/// A link: accent text that opens `url` or reports a click (RC-LINK-1).
#[must_use = "add it with `ui.add(link)`"]
pub struct Link {
    text: String,
    url: Option<String>,
    underline: Option<Underline>,
    standalone: bool,
    secondary: bool,
    external: bool,
    wrap: bool,
    size: Option<f32>,
}

impl Link {
    /// A link that only reports clicks.
    pub fn new(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            url: None,
            underline: None,
            standalone: false,
            secondary: false,
            external: false,
            wrap: false,
            size: None,
        }
    }

    setters! {
        /// Opens `url` when clicked, through egui's `open_url`.
        url(url: impl Into<String>) = Some(url.into());
        /// When the link is underlined: always by default, on hover for a standalone link.
        underline(underline: Underline) = Some(underline);
        /// A link on its own rather than in running text (`isStandalone`): medium weight and
        /// underlined on hover unless [`Link::underline`] says otherwise.
        standalone(standalone: bool) = standalone;
        /// Takes the surrounding text color instead of the accent.
        secondary(secondary: bool) = secondary;
        /// Marks a link that leaves the app with a trailing arrow and opens it in a new tab, which its
        /// name says (RC-LINK-1.4).
        external(external: bool) = external;
        /// Goes on over more lines where the room ends (RC-LINK-1.5); one line by default.
        wrap(wrap: bool) = wrap;
        /// The type size; the body size by default.
        font_size(size: f32) => size = Some(size).filter(|size| size.is_finite() && *size > 0.0);
    }
}

impl Widget for Link {
    fn ui(self, ui: &mut Ui) -> Response {
        let theme = Theme::of(ui);
        let tokens = theme.tokens;
        let enabled = ui.is_enabled();
        let size = self.size.unwrap_or(tokens.font_size);
        let underline_when = self.underline.unwrap_or(if self.standalone {
            Underline::Hover
        } else {
            Underline::Always
        });
        // `.ui-link[data-standalone]` and links in text that are not always underlined.
        let weight = if self.standalone || underline_when != Underline::Always {
            Weight::Medium
        } else {
            Weight::Regular
        };
        let arrow = if self.external { size * 0.9 } else { 0.0 };
        let gap = if self.external { 2.0 } else { 0.0 };
        let mut label = galley(ui, self.text.as_str(), theme.font(size, weight));
        let room = (ui.available_width() - gap - arrow).max(1.0);
        if self.wrap && label.size().x > room {
            label = egui::WidgetText::from(self.text.as_str()).into_galley(
                ui,
                Some(egui::TextWrapMode::Wrap),
                room,
                egui::FontSelection::FontId(theme.font(size, weight)),
            );
        }
        let (rect, response) = ui.allocate_exact_size(
            vec2(label.size().x + gap + arrow, label.size().y),
            crate::common::click_sense(enabled),
        );
        let response = crate::common::press::once(response);
        let opens_tab = self.external && enabled && self.url.is_some();
        crate::common::access::widget_info(&response, &|| {
            if opens_tab {
                let name = crate::strings::opens_in_new_tab(&self.text);
                WidgetInfo::labeled(Role::Link, enabled, name)
            } else {
                WidgetInfo::labeled(Role::Link, enabled, &self.text)
            }
        });
        if ui.is_rect_visible(rect) {
            let painter = ui.painter();
            let color = if !enabled {
                theme.muted()
            } else if self.secondary {
                theme.text()
            } else {
                theme.accent_ink()
            };
            let pressed = response.is_pointer_button_down_on();
            let color = if pressed {
                color.gamma_multiply(0.8)
            } else {
                color
            };
            painter.galley(rect.min, label.clone(), color);
            let underline = enabled
                && match underline_when {
                    Underline::Always => true,
                    Underline::Hover => response.hovered() || focus_visible(&response),
                    Underline::None => false,
                };
            if underline {
                // text-underline-offset: 2px under the baseline, on every line.
                for row in &label.rows {
                    let line = row.rect().translate(rect.min.to_vec2());
                    painter.hline(line.x_range(), line.bottom() - 1.5, Stroke::new(1.0, color));
                }
            }
            if self.external {
                let last_line = label
                    .rows
                    .last()
                    .map_or(rect, |row| row.rect().translate(rect.min.to_vec2()));
                let glyph_rect = Rect::from_center_size(
                    last_line.right_center() + vec2(gap + arrow / 2.0, 0.0),
                    Vec2::splat(arrow),
                );
                Glyph::ArrowTopRightOnSquare.paint(painter, glyph_rect, color);
            }
            if focus_visible(&response) {
                paint_focus_halo(painter, rect, rusty_theme::radius(tokens.radius_xs), &theme);
            }
        }
        if response.clicked()
            && let Some(url) = &self.url
        {
            if self.external {
                crate::common::press::open_link(ui.ctx(), url, true);
            } else {
                crate::common::press::follow(ui, url);
            }
        }
        if enabled {
            response.on_hover_cursor(CursorIcon::PointingHand)
        } else {
            response
        }
    }
}

/// How a badge draws.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum BadgeVariant {
    /// A tinted wash of its tone with a tinted border. The default.
    #[default]
    Subtle,
    /// Filled with its tone.
    Solid,
    /// Its tone's border and text on no fill.
    Outline,
    /// Its tone's text alone.
    Ghost,
}

impl BadgeVariant {
    /// Every variant.
    pub const ALL: [Self; 4] = [Self::Subtle, Self::Solid, Self::Outline, Self::Ghost];

    /// The variant's name, as labs print it.
    pub fn name(self) -> &'static str {
        match self {
            Self::Subtle => "subtle",
            Self::Solid => "solid",
            Self::Outline => "outline",
            Self::Ghost => "ghost",
        }
    }
}

/// A count a badge shows in place of a label (`count`, RC-BADGE-2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct BadgeCount {
    count: usize,
    max: Option<usize>,
    more: bool,
    show_zero: bool,
}

impl BadgeCount {
    /// What the badge shows: `max+` past the cap, `count+` with more beyond it, else the count,
    /// thousands grouped.
    fn visible(self) -> String {
        match self.max {
            Some(max) if self.count > max => format!("{}+", crate::strings::grouped(max)),
            _ if self.more => format!("{}+", crate::strings::grouped(self.count)),
            _ => crate::strings::grouped(self.count),
        }
    }

    /// What assistive technology reads: the uncapped count, `count or more` with more beyond it.
    fn spoken(self) -> String {
        if self.more {
            crate::strings::count_or_more(self.count)
        } else {
            crate::strings::grouped(self.count)
        }
    }

    /// A zero count without more beyond it shows nothing unless `show_zero` (on by default).
    fn hidden(self) -> bool {
        self.count == 0 && !self.more && !self.show_zero
    }
}

/// A badge: a short status or count in a pill (RC-BADGE-1, RC-BADGE-2).
#[must_use = "add it with `ui.add(badge)`"]
pub struct Badge {
    text: String,
    tone: Tone,
    variant: BadgeVariant,
    size: Size,
    glyph: Option<Glyph>,
    count: Option<BadgeCount>,
}

impl Badge {
    /// A neutral, subtle badge.
    pub fn new(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            tone: Tone::Neutral,
            variant: BadgeVariant::Subtle,
            size: Size::Md,
            glyph: None,
            count: None,
        }
    }

    /// A count badge: a whole number in a compact pill, quieter than a label badge in its subtle
    /// variant (ui-components' `count`, RC-BADGE-2). A count of zero shows unless
    /// [`Self::show_zero`] turns it off.
    pub fn count(count: usize) -> Self {
        let mut badge = Self::new(crate::strings::grouped(count));
        badge.count = Some(BadgeCount {
            count,
            max: None,
            more: false,
            show_zero: true,
        });
        badge
    }

    /// Counts above `max` read as `max+`; assistive technology still reads the count.
    pub fn max(mut self, max: usize) -> Self {
        if let Some(count) = &mut self.count {
            count.max = Some(max);
            self.text = count.visible();
        }
        self
    }

    /// More entries exist beyond the counted ones: the count reads `count+`, and `count or more`
    /// to assistive technology.
    pub fn more(mut self, more: bool) -> Self {
        if let Some(count) = &mut self.count {
            count.more = more;
            self.text = count.visible();
        }
        self
    }

    /// Whether a count of zero shows; on by default (`showZero`). Off, a zero count draws
    /// nothing and takes no room.
    pub fn show_zero(mut self, show: bool) -> Self {
        if let Some(count) = &mut self.count {
            count.show_zero = show;
        }
        self
    }

    setters! {
        /// Its tone.
        tone(tone: Tone) = tone;
        /// How it draws.
        variant(variant: BadgeVariant) = variant;
        /// Small (18 px), medium (22 px) or large (26 px).
        size(size: Size) = size;
        /// A glyph before the text.
        glyph(glyph: Glyph) = Some(glyph);
    }
}

impl Badge {
    /// The badge's metrics: height, padding, font size and icon size.
    fn metrics(&self, theme: &Theme) -> (f32, f32, f32, f32) {
        let tokens = theme.tokens;
        let (height, padding, font_size) = match self.size {
            Size::Xs | Size::Sm => (18.0, 6.0, tokens.font_size_2xs),
            Size::Md => (22.0, 8.0, tokens.font_size_sm),
            Size::Lg => (26.0, 10.0, tokens.font_size),
        };
        // `.ui-badge[data-count] { padding: 0 6px }`, 4px when small.
        let padding = match (self.count.is_some(), self.size) {
            (false, _) => padding,
            (true, Size::Xs | Size::Sm) => 4.0,
            (true, _) => 6.0,
        };
        match (theme.flavor, self.size) {
            // labs/shadcn/badge.css, `[data-size='md']`: `min-height: 1.25rem; padding: 0 8px` in
            // the xs type, a count's too, with 12 px icons.
            (Flavor::Shadcn, Size::Md) => (20.0, 8.0, tokens.font_size_xs, tokens.icon_size_sm),
            (Flavor::Shadcn, Size::Xs | Size::Sm | Size::Lg) | (Flavor::Reference, _) => {
                (height, padding, font_size, font_size + 2.0)
            }
        }
    }

    /// The padding before a glyph: 6 px at `Md` in the shadcn look, else that of the text.
    fn start_padding(&self, theme: &Theme, padding: f32) -> f32 {
        if theme.flavor == Flavor::Shadcn && self.size == Size::Md && self.glyph.is_some() {
            6.0 // `:has(> .ui-badge__start-icon) { padding-inline-start: 6px }`
        } else {
            padding
        }
    }

    /// The fill, border and ink in the shadcn look (labs/shadcn/badge.css, RC-BADGE-1.2): no edge
    /// but an outline badge's, and a toned one's text in its tone.
    fn shadcn_colors(&self, theme: &Theme) -> (egui::Color32, egui::Color32, egui::Color32) {
        let clear = egui::Color32::TRANSPARENT;
        let neutral = self.tone == Tone::Neutral;
        let tone = self.tone.color(theme);
        let tone_fill = self.tone.fill(theme);
        match self.variant {
            BadgeVariant::Subtle if neutral => (theme.surface(), clear, theme.text()),
            BadgeVariant::Subtle => {
                let share = if theme.dark && self.tone == Tone::Danger {
                    0.2
                } else {
                    0.1
                };
                (tone_fill.gamma_multiply(share), clear, tone)
            }
            BadgeVariant::Solid if neutral => (theme.accent(), clear, theme.on_fill()),
            BadgeVariant::Solid => (tone_fill, clear, self.tone.on_fill(theme)),
            BadgeVariant::Outline => (clear, theme.border(), theme.text()),
            BadgeVariant::Ghost if neutral => (clear, clear, theme.text()),
            BadgeVariant::Ghost => (clear, clear, tone),
        }
    }

    /// Whether the badge is a glyph alone, in the middle of a round badge.
    fn is_glyph_alone(&self) -> bool {
        self.text.is_empty() && self.glyph.is_some()
    }

    /// The size the badge takes.
    pub(crate) fn desired_size(&self, ui: &Ui) -> Vec2 {
        let theme = Theme::of(ui);
        let (height, padding, font_size, icon) = self.metrics(&theme);
        if self.is_glyph_alone() {
            // `.ui-comment-thread__status[data-icon-only] { min-width: 18px; padding: 0 }`.
            return Vec2::splat(height);
        }
        let label = galley(
            ui,
            self.text.as_str(),
            theme.font(font_size, Weight::Medium),
        );
        let glyph_width = if self.glyph.is_some() {
            icon + 4.0
        } else {
            0.0
        };
        // A count is about as wide as it is tall (`min-width: 22px`, 18 and 26 px).
        let min_width = match (self.count.is_some(), self.size) {
            (false, _) => 0.0,
            (true, Size::Md) => 22.0,
            (true, Size::Xs | Size::Sm | Size::Lg) => height,
        };
        let sides = self.start_padding(&theme, padding) + padding;
        // `box-sizing: border-box` with `border: 1px` on both sides.
        vec2(
            (label.size().x + glyph_width + sides + 2.0).max(min_width),
            height,
        )
    }

    /// Paints the badge in `rect`.
    pub(crate) fn paint(&self, ui: &Ui, rect: Rect) {
        let theme = Theme::of(ui);
        let tokens = theme.tokens;
        let (height, padding, font_size, icon) = self.metrics(&theme);
        let label = galley(
            ui,
            self.text.as_str(),
            theme.font(font_size, Weight::Medium),
        );
        let neutral = self.tone == Tone::Neutral;
        let tone = self.tone.color(&theme);
        let tone_fill = self.tone.fill(&theme);
        let transparent = egui::Color32::TRANSPARENT;
        let counted = self.count.is_some();
        let (fill, border, text) = match self.variant {
            BadgeVariant::Subtle
            | BadgeVariant::Solid
            | BadgeVariant::Outline
            | BadgeVariant::Ghost
                if theme.flavor == Flavor::Shadcn =>
            {
                self.shadcn_colors(&theme)
            }
            // `.ui-badge[data-count][data-variant='subtle']`: no border, a muted wash and muted
            // text, or the tone's wash.
            BadgeVariant::Subtle if counted && neutral => (
                Theme::mix(theme.canvas(), theme.muted(), 0.12),
                transparent,
                theme.muted(),
            ),
            BadgeVariant::Subtle if counted => (
                theme.tint(tone_fill, tokens.tint_subtle),
                transparent,
                theme.muted(),
            ),
            BadgeVariant::Subtle if neutral => (theme.surface(), theme.border(), theme.text()),
            BadgeVariant::Subtle => (
                theme.tint(tone_fill, tokens.tint_subtle),
                theme.tint(tone_fill, tokens.tint_border),
                theme.text(),
            ),
            BadgeVariant::Solid if neutral => (theme.muted(), transparent, theme.canvas()),
            BadgeVariant::Solid => (tone_fill, transparent, self.tone.on_fill(&theme)),
            BadgeVariant::Outline if neutral => (transparent, theme.border(), theme.text()),
            BadgeVariant::Outline => (transparent, tone_fill, tone),
            BadgeVariant::Ghost if neutral => (transparent, transparent, theme.text()),
            BadgeVariant::Ghost => (transparent, transparent, tone),
        };
        let painter = ui.painter();
        painter.rect(
            rect,
            rusty_theme::radius(height / 2.0),
            fill,
            Stroke::new(1.0, border),
            StrokeKind::Inside,
        );
        // Inside the 1 px border.
        let mut x = if self.is_glyph_alone() {
            rect.center().x - icon / 2.0
        } else {
            rect.min.x + 1.0 + self.start_padding(&theme, padding)
        };
        if let Some(glyph) = self.glyph {
            glyph.paint(
                painter,
                Rect::from_min_size(pos2(x, rect.center().y - icon / 2.0), Vec2::splat(icon)),
                text,
            );
            x += icon + 4.0;
        }
        let pos = if counted {
            Align2::CENTER_CENTER
                .anchor_size(rect.center(), label.size())
                .min
        } else {
            Align2::LEFT_CENTER
                .anchor_size(pos2(x, rect.center().y), label.size())
                .min
        };
        painter.galley(pos, label, text);
    }
}

impl Widget for Badge {
    fn ui(self, ui: &mut Ui) -> Response {
        if self.count.is_some_and(BadgeCount::hidden) {
            return ui.allocate_response(Vec2::ZERO, Sense::hover());
        }
        let (rect, response) = ui.allocate_exact_size(self.desired_size(ui), Sense::hover());
        let spoken = self
            .count
            .map_or_else(|| self.text.clone(), BadgeCount::spoken);
        crate::common::access::widget_info(&response, &|| {
            WidgetInfo::labeled(Role::Label, true, &spoken)
        });
        if ui.is_rect_visible(rect) {
            self.paint(ui, rect);
        }
        response
    }
}

/// A keyboard shortcut: its keys as quiet text (the default) or as keycaps (RC-SHORTCUT-1).
#[must_use = "add it with `ui.add(shortcut)`"]
pub struct Shortcut {
    keys: Vec<String>,
    text: bool,
}

impl Shortcut {
    /// The keys pressed together, such as `["Ctrl", "K"]`. `Ctrl` is the platform's primary
    /// modifier, Command on a Mac; `Control` is the Control key everywhere. Other names of keys read as
    /// ui-components reads them (`Esc` is `Escape`, `Up` is `ArrowUp`), single letters upper case.
    pub fn new<S: Into<String>>(keys: impl IntoIterator<Item = S>) -> Self {
        Self {
            keys: keys.into_iter().map(|key| key_name(&key.into())).collect(),
            text: true,
        }
    }

    /// Draws each key in a keycap instead of as quiet text (`appearance="keycaps"`).
    pub fn keycaps(mut self, keycaps: bool) -> Self {
        self.text = !keycaps;
        self
    }

    /// Draws the keys as muted inline text, without keycaps: the default, as menus do.
    pub fn text(mut self, text: bool) -> Self {
        self.text = text;
        self
    }

    /// The keys joined with `+` as they were given. It draws them, and assistive technology reads
    /// them, as the platform writes them (RC-SHORTCUT-1.2).
    pub fn label(&self) -> String {
        self.keys.join("+")
    }
}

/// A key's name as ui-components draws it (`readKeyName` in `shortcut-format.ts`): a single
/// character upper case, a common other name as its keyboard event name, and a space as `Space`.
pub(crate) fn key_name(text: &str) -> String {
    let mut chars = text.chars();
    if let (Some(only), None) = (chars.next(), chars.next()) {
        return if only == ' ' {
            "Space".to_owned()
        } else {
            only.to_uppercase().collect()
        };
    }
    let alias = match text.to_ascii_lowercase().as_str() {
        "esc" => "Escape",
        "up" => "ArrowUp",
        "down" => "ArrowDown",
        "left" => "ArrowLeft",
        "right" => "ArrowRight",
        "del" => "Delete",
        "ins" => "Insert",
        "return" => "Enter",
        "space" | "spacebar" => "Space",
        "pgup" => "PageUp",
        "pgdn" => "PageDown",
        "plus" => "+",
        _ => return text.to_owned(),
    };
    alias.to_owned()
}

impl Widget for Shortcut {
    fn ui(self, ui: &mut Ui) -> Response {
        let theme = Theme::of(ui);
        let tokens = theme.tokens;
        let (keys, label) = crate::common::chord::keycaps(ui.ctx(), &self.keys);
        if self.text {
            // `.ui-shortcut[data-appearance='text'] .ui-shortcut__key { font: inherit }`.
            let text = galley(
                ui,
                label.as_str(),
                theme.font(tokens.font_size, Weight::Regular),
            );
            let (rect, response) = ui.allocate_exact_size(text.size(), Sense::hover());
            crate::common::access::widget_info(&response, &|| {
                WidgetInfo::labeled(Role::Label, true, &label)
            });
            ui.painter().galley(rect.min, text, theme.muted());
            return response;
        }
        let font = theme.mono(tokens.font_size_sm);
        let caps: Vec<_> = keys
            .iter()
            .map(|key| galley(ui, key.as_str(), font.clone()))
            .collect();
        let height = 18.0;
        let widths: Vec<f32> = caps
            .iter()
            .map(|cap| (cap.size().x + 8.0).max(font.size * 1.5))
            .collect();
        let total = widths.iter().sum::<f32>() + 2.0 * widths.len().saturating_sub(1) as f32;
        let (rect, response) = ui.allocate_exact_size(vec2(total, height), Sense::hover());
        crate::common::access::widget_info(&response, &|| {
            WidgetInfo::labeled(Role::Label, true, &label)
        });
        if ui.is_rect_visible(rect) {
            let painter = ui.painter();
            let corner = rusty_theme::radius(tokens.radius_sm);
            let mut x = rect.min.x;
            for (cap, width) in caps.into_iter().zip(widths) {
                let key = Rect::from_min_size(pos2(x, rect.min.y), vec2(width, height));
                // A keycap: the border is a pixel thicker at the bottom.
                painter.rect_filled(key, corner, theme.border());
                painter.rect(
                    Rect::from_min_max(key.min + vec2(1.0, 1.0), key.max - vec2(1.0, 2.0)),
                    corner,
                    theme.surface(),
                    Stroke::NONE,
                    StrokeKind::Inside,
                );
                let pos = Align2::CENTER_CENTER
                    .anchor_size(key.center() - vec2(0.0, 0.5), cap.size())
                    .min;
                painter.galley(pos, cap, theme.text());
                x += width + 2.0;
            }
        }
        response
    }
}

/// A separator: a one-pixel border-colored rule across the available width or height, with an
/// optional centered label (RC-SEPARATOR-1).
#[must_use = "add it with `ui.add(separator)`"]
pub struct Separator {
    vertical: bool,
    label: Option<String>,
    spacing: Option<f32>,
}

impl Separator {
    /// A horizontal rule.
    pub fn horizontal() -> Self {
        Self {
            vertical: false,
            label: None,
            spacing: None,
        }
    }

    /// A vertical rule, as tall as the row.
    pub fn vertical() -> Self {
        Self {
            vertical: true,
            ..Self::horizontal()
        }
    }

    setters! {
        /// A muted label in the middle of a horizontal rule.
        label(label: impl Into<String>) = Some(label.into());
    }

    /// The space on each side of the rule: 12 px above and below a horizontal one and 8 px
    /// beside a vertical one by default.
    pub fn spacing(mut self, spacing: f32) -> Self {
        if (0.0..f32::INFINITY).contains(&spacing) {
            self.spacing = Some(spacing);
        }
        self
    }
}

impl Widget for Separator {
    fn ui(self, ui: &mut Ui) -> Response {
        let theme = Theme::of(ui);
        let stroke = Stroke::new(1.0, theme.border());
        // `margin-block: 12px`, `margin-inline: 8px`.
        let spacing = self
            .spacing
            .unwrap_or(if self.vertical { 8.0 } else { 12.0 });
        if self.vertical {
            let height = ui.available_height().min(ui.spacing().interact_size.y);
            let (rect, response) =
                ui.allocate_exact_size(vec2(spacing * 2.0 + 1.0, height), Sense::hover());
            ui.painter().vline(rect.center().x, rect.y_range(), stroke);
            return response;
        }
        let label = self.label.as_ref().map(|text| {
            galley(
                ui,
                text.as_str(),
                theme.font(theme.tokens.font_size_sm, Weight::Regular),
            )
        });
        let height = label.as_ref().map_or(1.0, |galley| galley.size().y) + spacing * 2.0;
        let (rect, response) =
            ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
        // Decoration: AccessKit has no static separator, only the movable bar between panes
        // (RC-SEPARATOR-1.2). A label is text.
        if let Some(text) = &self.label {
            crate::common::access::widget_info(&response, &|| {
                WidgetInfo::labeled(Role::Label, true, text)
            });
        }
        let y = rect.center().y;
        match label {
            None => {
                ui.painter().hline(rect.x_range(), y, stroke);
            }
            Some(galley) => {
                let half = galley.size().x / 2.0 + 8.0;
                let center = rect.center().x;
                ui.painter().hline(rect.min.x..=center - half, y, stroke);
                ui.painter().hline(center + half..=rect.max.x, y, stroke);
                let pos = Align2::CENTER_CENTER
                    .anchor_size(rect.center(), galley.size())
                    .min;
                ui.painter().galley(pos, galley, theme.muted());
            }
        }
        response
    }
}

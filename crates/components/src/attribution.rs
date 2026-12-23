//! Attribution: who did something and when, as one sentence (`specs/ATTRIBUTION.md`).

use egui::{
    CornerRadius, Label, Rect, Response, RichText, Sense, Stroke, Ui, Vec2, WidgetInfo,
    accesskit::Role,
};
use rusty_theme::{Size, Theme, Weight};

use crate::relative_time::Clock;
use crate::{
    HoverCard, Person, Popover, RelativeTime,
    common::{focus_visible, galley, paint_focus_halo},
    people::avatar_side,
    strings,
};

/// One piece of an attribution template: literal text, the time or the person.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AttributionSegment<'t> {
    /// Literal text, kept as written.
    Text(&'t str),
    /// The `{time}` token.
    Time,
    /// The `{person}` token.
    Person,
}

/// Splits a template (`Edited {time} by {person}`) into its literal text and its `{time}` and
/// `{person}` tokens, in order; other braces stay literal (RC-ATTRIBUTION-1.1).
pub fn parse_attribution_template(template: &str) -> Vec<AttributionSegment<'_>> {
    let mut segments = Vec::new();
    let mut rest = template;
    loop {
        let next = [
            ("{time}", AttributionSegment::Time),
            ("{person}", AttributionSegment::Person),
        ]
        .into_iter()
        .filter_map(|(token, segment)| rest.find(token).map(|at| (at, token, segment)))
        .min_by_key(|(at, _, _)| *at);
        let Some((at, token, segment)) = next else {
            break;
        };
        if at > 0 {
            segments.push(AttributionSegment::Text(rest.get(..at).unwrap_or_default()));
        }
        segments.push(segment);
        rest = rest.get(at + token.len()..).unwrap_or_default();
    }
    if !rest.is_empty() {
        segments.push(AttributionSegment::Text(rest));
    }
    segments
}

/// Whether the time starts the sentence: no visible text comes before it (RC-ATTRIBUTION-1.2).
fn time_first(segments: &[AttributionSegment<'_>]) -> bool {
    segments
        .iter()
        .take_while(|segment| **segment != AttributionSegment::Time)
        .all(|segment| matches!(segment, AttributionSegment::Text(text) if text.trim().is_empty()))
}

/// How the person's card opens (`cardTrigger`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CardTrigger {
    /// A press on the name opens it in a popover (the default).
    #[default]
    Press,
    /// Resting the pointer on the name, or focusing it, opens it in a hover card.
    Hover,
}

/// What an attribution reports.
#[derive(Debug)]
pub struct AttributionResponse {
    /// The whole sentence.
    pub response: Response,
    /// The person's part: their name (and avatar), the card trigger when there is a card.
    pub person: Option<Response>,
    /// Whether the person's card is open after this pass.
    pub card_open: bool,
}

type CardContent<'a> = Box<dyn FnOnce(&mut Ui) + 'a>;

/// Who did something and when, as one sentence (`Edited 5 minutes ago by Maria Santos`): literal
/// text from a template, a live [`RelativeTime`] and the person's name, which can open a card
/// about them (RC-ATTRIBUTION-1).
#[must_use = "show it with `.show(ui)`"]
pub struct Attribution<'a> {
    time: String,
    now: f64,
    person: Option<Person>,
    template: Option<String>,
    show_avatar: bool,
    card: Option<CardContent<'a>>,
    card_trigger: CardTrigger,
    clock: Clock,
    fallback_after_days: u32,
    show_tooltip: bool,
}

impl<'a> Attribution<'a> {
    /// When it happened, `time` (an ISO 8601 date or date and time; empty or unreadable reads
    /// as "unknown time"), against `now` in seconds since 1970 (UTC).
    pub fn new(time: impl Into<String>, now: f64) -> Self {
        Self {
            time: time.into(),
            now,
            person: None,
            template: None,
            show_avatar: false,
            card: None,
            card_trigger: CardTrigger::Press,
            clock: Clock::Fixed(0),
            fallback_after_days: 7,
            show_tooltip: true,
        }
    }

    /// Who did it: their name and avatar fields.
    pub fn person(mut self, person: Person) -> Self {
        self.person = Some(person);
        self
    }

    /// The sentence, with `{time}` and `{person}` tokens (`Edited {time} by {person}`); by default
    /// `{time} by {person}` with a person and `{time}` without one.
    pub fn template(mut self, template: impl Into<String>) -> Self {
        self.template = Some(template.into());
        self
    }

    /// Draws the person's extra-small avatar before their name (RC-ATTRIBUTION-1.3).
    pub fn show_avatar(mut self, show: bool) -> Self {
        self.show_avatar = show;
        self
    }

    /// A card about the person, such as their details, that their name opens
    /// (RC-ATTRIBUTION-1.4).
    pub fn card(mut self, card: impl FnOnce(&mut Ui) + 'a) -> Self {
        self.card = Some(Box::new(card));
        self
    }

    /// How the card opens: on press (the default), or on hover and keyboard focus.
    pub fn card_trigger(mut self, trigger: CardTrigger) -> Self {
        self.card_trigger = trigger;
        self
    }

    /// The local clock's offset east of UTC, in minutes; UTC by default. It is one offset for
    /// every time: [`Attribution::time_zone`] reads each in its own half of the year.
    pub fn utc_offset_minutes(mut self, minutes: i32) -> Self {
        self.clock = Clock::Fixed(i64::from(minutes) * 60);
        self
    }

    /// The reader's time zone, in place of a fixed offset, such as
    /// `jiff::tz::TimeZone::system()` (RC-ATTRIBUTION-1.2).
    #[cfg(any(feature = "conversation", feature = "data-views"))]
    pub fn time_zone(mut self, time_zone: jiff::tz::TimeZone) -> Self {
        self.clock = Clock::Zone(time_zone);
        self
    }

    /// Calendar days within which the time reads in days; 7 by default.
    pub fn fallback_after_days(mut self, days: u32) -> Self {
        self.fallback_after_days = days;
        self
    }

    /// `false` drops the time's absolute-date tooltip, where a surrounding control already
    /// shows the time.
    pub fn show_tooltip(mut self, show: bool) -> Self {
        self.show_tooltip = show;
        self
    }

    /// Lays the sentence out, wrapping with the available width.
    pub fn show(self, ui: &mut Ui) -> AttributionResponse {
        let Self {
            time,
            now,
            person,
            template,
            show_avatar,
            mut card,
            card_trigger,
            clock,
            fallback_after_days,
            show_tooltip,
        } = self;
        let theme = Theme::of(ui);
        // `.ui-attribution`: font-size md, line-height 1.5.
        let font_size = theme.tokens.font_size_md;
        let template = template.unwrap_or_else(|| {
            if person.is_some() {
                strings::ATTRIBUTION.to_owned()
            } else {
                "{time}".to_owned()
            }
        });
        let segments = parse_attribution_template(&template);
        let capitalize = time_first(&segments);
        let mut person_response = None;
        let mut card_open = false;
        let inner = ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            ui.set_row_height(font_size * 1.5);
            for segment in &segments {
                match segment {
                    AttributionSegment::Text(text) => literal(ui, text, font_size),
                    AttributionSegment::Time => {
                        ui.add(
                            RelativeTime::new(time.as_str(), now)
                                .on_clock(clock.clone())
                                .fallback_after_days(fallback_after_days)
                                .placeholder(strings::UNKNOWN_TIME)
                                .capitalize(capitalize)
                                .show_tooltip(show_tooltip)
                                .font_size(font_size),
                        );
                    }
                    AttributionSegment::Person => {
                        let part = PersonPart {
                            person: person.as_ref(),
                            show_avatar,
                            font_size,
                        };
                        let (response, open) = part.show(ui, card.take(), card_trigger);
                        card_open |= open;
                        person_response = Some(response);
                    }
                }
            }
        });
        AttributionResponse {
            response: inner.response,
            person: person_response,
            card_open,
        }
    }
}

/// Literal text, word by word, so a word that does not fit moves to the next line whole and
/// no line starts with a space.
fn literal(ui: &mut Ui, text: &str, font_size: f32) {
    let theme = Theme::of(ui);
    let font = theme.font(font_size, Weight::Regular);
    for piece in text.split_inclusive(' ') {
        if piece.trim().is_empty() {
            let at_line_start = ui.cursor().left() <= ui.max_rect().left() + 0.5;
            if !at_line_start {
                let width = galley(ui, piece, font.clone()).size().x;
                ui.add_space(width);
            }
            continue;
        }
        ui.add(
            Label::new(RichText::new(piece).color(theme.muted()).font(font.clone()))
                .extend()
                .selectable(false),
        );
    }
}

/// The person's avatar and name, as a card trigger when there is a card.
struct PersonPart<'p> {
    person: Option<&'p Person>,
    show_avatar: bool,
    font_size: f32,
}

impl PersonPart<'_> {
    fn show(
        &self,
        ui: &mut Ui,
        card: Option<CardContent<'_>>,
        trigger: CardTrigger,
    ) -> (Response, bool) {
        let theme = Theme::of(ui);
        let name = self
            .person
            .map(|person| person.name().trim())
            .filter(|name| !name.is_empty())
            .unwrap_or(strings::UNNAMED)
            .to_owned();
        let text = galley(
            ui,
            name.as_str(),
            theme.font(self.font_size, Weight::Strong),
        );
        let avatar = self.person.filter(|_| self.show_avatar);
        let side = avatar_side(Size::Xs);
        // `.ui-attribution__person`: gap 4px between the avatar and the name.
        let lead = if avatar.is_some() { side + 4.0 } else { 0.0 };
        let height = if avatar.is_some() {
            text.size().y.max(side)
        } else {
            text.size().y
        };
        let sense = if card.is_some() {
            Sense::click()
        } else {
            Sense::hover()
        };
        let (rect, response) =
            ui.allocate_exact_size(Vec2::new(lead + text.size().x, height), sense);
        let role = if card.is_some() {
            Role::Button
        } else {
            Role::Label
        };
        crate::common::access::widget_info(&response, &|| WidgetInfo::labeled(role, true, &name));
        if ui.is_rect_visible(rect) {
            let painter = ui.painter();
            if let Some(person) = avatar {
                // The avatar is centred on the name.
                let square = Rect::from_center_size(
                    egui::pos2(rect.left() + side / 2.0, rect.center().y),
                    Vec2::splat(side),
                );
                person.paint(ui, square);
            }
            let origin = egui::pos2(rect.left() + lead, rect.center().y - text.size().y / 2.0);
            let name_rect = Rect::from_min_size(origin, text.size());
            painter.galley(origin, text, theme.text());
            if card.is_some() && response.hovered() {
                // `[data-hovered] .ui-attribution__name`: underlined.
                let y = name_rect.bottom() - 1.0;
                painter.hline(name_rect.x_range(), y, Stroke::new(1.0, theme.text()));
            }
            if card.is_some() && focus_visible(&response) {
                // outline: focus ring, offset 1px, radius xs.
                paint_focus_halo(
                    painter,
                    rect,
                    CornerRadius::from(theme.tokens.radius_xs),
                    &theme,
                );
            }
        }
        let Some(card) = card else {
            return (response, false);
        };
        let open = match trigger {
            CardTrigger::Press => {
                Popover::new("attribution-card")
                    .label(name)
                    .show(&response, |ui, _| card(ui))
                    .open
            }
            CardTrigger::Hover => {
                HoverCard::new("attribution-card")
                    .label(name)
                    .show(&response, card)
                    .open
            }
        };
        crate::common::access::accesskit_node(ui.ctx(), response.id, &mut |node| {
            node.set_expanded(open);
        });
        (response, open)
    }
}

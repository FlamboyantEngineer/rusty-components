//! Reaction bar: reaction chips under an entry, each an emoji with how many reacted, and an
//! add-reaction button (`specs/REACTION-BAR.md`).

use egui::{CursorIcon, Response, Role, Sense, Stroke, StrokeKind, Ui, WidgetInfo, pos2, vec2};
use rusty_theme::{Size, Theme, Weight};

use crate::common::part::slice_part;
use crate::common::{memory, setters};
use crate::{
    Button, EmojiPicker, Glyph, Placement, PlacementAlign, Variant,
    common::{focus_visible, galley, paint_focus_halo},
    fit::Seat,
    install_color_emoji,
    strings::grouped,
    tooltip::tooltip,
};

/// The emoji a chat message's React command offers in its row.
pub const QUICK_EMOJI: [&str; 6] = ["👍", "❤️", "😂", "🎉", "😮", "😢"];

/// One reaction of a bar: an emoji, who reacted with it and whether the reader did.
#[derive(Clone, Debug, PartialEq)]
pub struct Reaction {
    emoji: String,
    count: Option<u64>,
    people: Vec<String>,
    reacted: bool,
}

impl Reaction {
    /// A reaction with `emoji`: a standard glyph, or `:shortcode:` drawn as its text.
    pub fn new(emoji: impl Into<String>) -> Self {
        Self {
            emoji: emoji.into(),
            count: None,
            people: Vec::new(),
            reacted: false,
        }
    }

    /// How many reacted; the number of people when unset.
    #[must_use]
    pub fn count(mut self, count: u64) -> Self {
        self.count = Some(count);
        self
    }

    /// Who reacted, first ones first.
    #[must_use]
    pub fn people<S: Into<String>>(mut self, people: impl IntoIterator<Item = S>) -> Self {
        self.people = people.into_iter().map(Into::into).collect();
        self
    }

    /// Whether the reader reacted with it.
    #[must_use]
    pub fn reacted(mut self, reacted: bool) -> Self {
        self.reacted = reacted;
        self
    }

    /// Its emoji.
    pub fn emoji(&self) -> &str {
        &self.emoji
    }

    /// Who reacted.
    pub fn names(&self) -> &[String] {
        &self.people
    }

    /// Whether the reader reacted with it.
    pub fn is_reacted(&self) -> bool {
        self.reacted
    }

    /// Its count: `count`, else the number of its people.
    pub fn total(&self) -> u64 {
        self.count.unwrap_or(self.people.len() as u64)
    }
}

/// How a bar draws its reactions (`data-presentation`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ReactionPresentation {
    /// A chip per reaction and an add button. The default.
    #[default]
    Chips,
    /// One small chip with the first three emoji and the total (RC-REACTION-BAR-1.7).
    Summary,
}

/// What a reaction bar did this frame.
#[derive(Debug)]
pub struct ReactionResponse {
    /// The group.
    pub response: Response,
    /// The emoji the reader toggled this frame, and whether they now react with it
    /// (`onToggle`).
    pub toggled: Option<(String, bool)>,
}

/// A chip's name: the emoji, the count and the first names (RC-REACTION-BAR-1.2), such as
/// `👍 5, reacted by Ana Lima, Ben Ode and 3 others`.
pub fn reaction_label(reaction: &Reaction, max_names: usize) -> String {
    let count = reaction.total();
    let names: Vec<&str> = reaction
        .people
        .iter()
        .take(max_names)
        .map(String::as_str)
        .collect();
    let head = format!("{} {}", reaction.emoji, grouped(count));
    if names.is_empty() {
        return head;
    }
    let others = count.saturating_sub(names.len() as u64);
    let by = match others {
        0 => crate::strings::item_list_and(&names),
        1 => format!("{} and 1 other", names.join(", ")),
        _ => format!("{} and {} others", names.join(", "), grouped(others)),
    };
    format!("{head}, reacted by {by}")
}

/// The summary chip's name: the total, every chip's name and the reader's own emoji.
pub fn reaction_summary(reactions: &[Reaction], max_names: usize) -> String {
    let total: u64 = reactions.iter().map(Reaction::total).sum();
    let noun = if total == 1 { "reaction" } else { "reactions" };
    let labels: Vec<String> = reactions
        .iter()
        .map(|reaction| reaction_label(reaction, max_names))
        .collect();
    let own: Vec<&str> = reactions
        .iter()
        .filter(|reaction| reaction.reacted)
        .map(|reaction| reaction.emoji.as_str())
        .collect();
    let mut text = format!("{} {noun}: {}", grouped(total), labels.join(", "));
    if !own.is_empty() {
        text.push_str(". You reacted with ");
        text.push_str(&crate::strings::item_list_and(&own));
    }
    text
}

/// A row of reaction chips under a comment, a message or any other entry (RC-REACTION-BAR-1).
/// The reactions come in as data and the reader's toggles leave through
/// [`ReactionResponse::toggled`]; the host keeps the counts.
#[must_use = "show it with `.show(ui)`"]
pub struct ReactionBar<'a> {
    reactions: &'a [Reaction],
    max_names: usize,
    presentation: ReactionPresentation,
    toggles: bool,
    label: String,
    recent: Option<&'a mut Vec<String>>,
}

impl<'a> ReactionBar<'a> {
    /// A bar of `reactions`, in order.
    pub fn new(reactions: &'a [Reaction]) -> Self {
        Self {
            reactions,
            max_names: 3,
            presentation: ReactionPresentation::Chips,
            toggles: true,
            label: "Reactions".to_owned(),
            recent: None,
        }
    }

    setters! {
        /// How many names a chip's name lists before it counts the others; 3 by default.
        max_names(max_names: usize) = max_names;
        /// How the bar draws its reactions.
        presentation(presentation: ReactionPresentation) = presentation;
        /// Whether the reader can toggle reactions; without, the bar is read-only: no add button,
        /// and the chips stay focusable but refuse presses (RC-REACTION-BAR-1.5).
        toggles(toggles: bool) = toggles;
        /// The picker's recently used emoji, held by the owner (`recentEmoji`); the picker keeps its
        /// own by default.
        recent_emoji(recent: &'a mut Vec<String>) => recent = Some(recent);
        /// Names the group; "Reactions" by default.
        label(label: impl Into<String>) = label.into();
    }

    /// Draws the bar. A read-only bar or a summary without reactions draws nothing.
    pub fn show(self, ui: &mut Ui) -> ReactionResponse {
        crate::common::upright(ui, |ui| {
            // Two bars in one place are two bars: the chips' ids go by the bar's own place.
            let own = egui::UiBuilder::new().id_salt(("reaction-bar", ui.next_auto_id()));
            ui.scope_builder(own, |ui| self.show_upright(ui)).inner
        })
    }

    /// [`Self::show`] in a layout that runs down from the top left.
    fn show_upright(mut self, ui: &mut Ui) -> ReactionResponse {
        install_color_emoji(ui.ctx());
        let shown: Vec<&Reaction> = self.reactions.iter().filter(|r| r.total() > 0).collect();
        let mut toggled = None;
        let empty = shown.is_empty()
            && (!self.toggles || self.presentation == ReactionPresentation::Summary);
        let inner = ui.horizontal_wrapped(|ui| {
            // .ui-reaction-bar { gap: 4px }
            ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
            if empty {
                return;
            }
            match self.presentation {
                ReactionPresentation::Chips => {
                    let seat_id = ui.scope_id().with("focused-chip");
                    let mut seat: Seat = memory::load(ui.ctx(), seat_id).unwrap_or_default();
                    // Each chip's emoji, with a number where it repeats, and its widget.
                    let (keys, chips): (Vec<String>, Vec<egui::Id>) = shown
                        .iter()
                        .enumerate()
                        .map(|(at, reaction)| {
                            let before = slice_part(&shown, ..at);
                            let emoji = &reaction.emoji;
                            let repeat = before.iter().filter(|r| r.emoji == *emoji).count();
                            let id = ui.scope_id().with(("chip", emoji, repeat));
                            (format!("{emoji} {repeat}"), id)
                        })
                        .unzip();
                    // A chip that had focus and left hands it to the next one, else the previous
                    // one, else the add button (RC-REACTION-BAR-1.9).
                    let lost = seat.lost(ui, &keys, String::as_str);
                    let heir = seat.next(&keys, String::as_str).filter(|_| lost);
                    if let Some(id) = heir.and_then(|at| chips.get(at)) {
                        ui.memory_mut(|memory| memory.request_focus(*id));
                    }
                    for (reaction, id) in shown.iter().zip(&chips) {
                        let response = self.chip(ui, *id, reaction);
                        if self.toggles && response.clicked() {
                            toggled = Some((reaction.emoji.clone(), !reaction.reacted));
                        }
                    }
                    let focused = ui.memory(egui::Memory::focused);
                    let mut held = keys.iter().zip(&chips);
                    let held = held.find(|(_, id)| focused == Some(**id));
                    let held = held.map(|(key, id)| (key.as_str(), *id));
                    seat.note(&keys, String::as_str, held);
                    if held.is_some() {
                        memory::store(ui.ctx(), seat_id, seat);
                    } else {
                        ui.data_mut(|data| data.remove::<Seat>(seat_id));
                    }
                    if self.toggles
                        && let Some(emoji) = self.picker(ui, lost && heir.is_none())
                        && !self.reactions.iter().any(|r| r.emoji == emoji && r.reacted)
                    {
                        toggled = Some((emoji, true));
                    }
                }
                ReactionPresentation::Summary => {
                    let summary = self.summary(ui, &shown);
                    if let Some(emoji) = summary {
                        let reacted = self.reactions.iter().any(|r| r.emoji == emoji && r.reacted);
                        toggled = Some((emoji, !reacted));
                    }
                }
            }
        });
        let response = inner.response;
        crate::common::access::info_labeled(&response, Role::Group, true, &self.label);
        ReactionResponse { response, toggled }
    }

    fn chip(&self, ui: &mut Ui, id: egui::Id, reaction: &Reaction) -> Response {
        let theme = Theme::of(ui);
        let tokens = theme.tokens;
        let emoji = galley(
            ui,
            reaction.emoji.as_str(),
            theme.font(tokens.font_size, Weight::Regular),
        );
        let count = galley(
            ui,
            grouped(reaction.total()),
            theme.font(tokens.font_size_sm, Weight::Regular),
        );
        // .ui-reaction-bar__reaction { gap: 4px; min-height: 24px; padding: 1px 8px }
        let size = vec2(
            8.0 + emoji.size().x + 4.0 + count.size().x + 8.0,
            (emoji.size().y + 2.0).max(24.0),
        );
        let sense = if self.toggles {
            Sense::click()
        } else {
            Sense::focusable_noninteractive()
        };
        // Known by its emoji, not its place, which another chip may take.
        let (_, rect) = ui.allocate_space(size);
        let response = crate::common::press::once(ui.interact(rect, id, sense));
        let name = reaction_label(reaction, self.max_names);
        let toggles = self.toggles;
        let reacted = reaction.reacted;
        crate::common::access::widget_info(&response, &|| {
            let mut info = WidgetInfo::labeled(Role::Button, toggles, &name);
            info.selected = Some(reacted);
            info
        });
        let corner = rusty_theme::radius(tokens.radius_full.min(127.0));
        let hovered = toggles && response.hovered();
        let fill = if reacted {
            theme.selected()
        } else if hovered {
            theme.hover()
        } else {
            // `.ui-button[data-variant='chip'] { background: var(--ref-surface) }`.
            theme.surface()
        };
        let painter = ui.painter();
        painter.rect(
            rect,
            corner,
            fill,
            Stroke::new(1.0, theme.border()),
            StrokeKind::Inside,
        );
        let emoji_width = emoji.size().x;
        painter.galley(
            pos2(rect.min.x + 8.0, rect.center().y - emoji.size().y / 2.0),
            emoji,
            theme.text(),
        );
        painter.galley(
            pos2(
                rect.min.x + 8.0 + emoji_width + 4.0,
                rect.center().y - count.size().y / 2.0,
            ),
            count,
            theme.text(),
        );
        if focus_visible(&response) {
            paint_focus_halo(painter, rect, corner, &theme);
        }
        let response = tooltip(response, name);
        if toggles {
            response.on_hover_cursor(CursorIcon::PointingHand)
        } else {
            response
        }
    }

    /// The add button and the emoji picker it opens (RC-REACTION-BAR-1.4); returns the emoji
    /// chosen this frame.
    fn picker(&mut self, ui: &mut Ui, takes_focus: bool) -> Option<String> {
        // `.ui-reaction-bar__add { color: var(--ref-muted) }`.
        let button = Button::icon(Glyph::FaceSmile, "Add reaction")
            .variant(Variant::Ghost)
            .content_color(Theme::of(ui).muted())
            .size(Size::Sm);
        let trigger = ui.add(button);
        if takes_focus {
            trigger.request_focus();
        }
        self.emoji_popover(&trigger)
    }

    /// The emoji picker in a popover from `trigger`; returns the emoji chosen this frame.
    fn emoji_popover(&mut self, trigger: &Response) -> Option<String> {
        let mut picker = EmojiPicker::new(trigger.id.with("emoji"));
        if let Some(recent) = self.recent.as_deref_mut() {
            picker = picker.recent(recent);
        }
        picker
            .popover(trigger, Placement::BOTTOM.align(PlacementAlign::Start))
            .chosen
            .map(|selection| selection.text())
    }

    fn summary(&mut self, ui: &mut Ui, shown: &[&Reaction]) -> Option<String> {
        let theme = Theme::of(ui);
        let tokens = theme.tokens;
        let total: u64 = shown.iter().map(|r| r.total()).sum();
        let font = theme.font(tokens.font_size_sm, Weight::Regular);
        let count = galley(ui, grouped(total), font.clone());
        let stack: Vec<_> = shown
            .iter()
            .take(3)
            .map(|reaction| galley(ui, reaction.emoji.as_str(), font.clone()))
            .collect();
        // Each emoji sits on a 16 px disc overlapping the one before by 5 px; padding 1px 6px 1px 3px.
        let stack_width = if stack.is_empty() {
            0.0
        } else {
            16.0 + 11.0 * (stack.len() - 1) as f32
        };
        let size = vec2(3.0 + stack_width + 4.0 + count.size().x + 6.0, 20.0);
        let name = reaction_summary(
            &shown.iter().map(|r| (*r).clone()).collect::<Vec<_>>(),
            self.max_names,
        );
        let reacted = shown.iter().any(|r| r.reacted);
        let sense = if self.toggles {
            Sense::click()
        } else {
            Sense::focusable_noninteractive()
        };
        let (rect, response) = ui.allocate_exact_size(size, sense);
        let response = crate::common::press::once(response);
        let toggles = self.toggles;
        crate::common::access::info_labeled(&response, Role::Button, toggles, &name);
        let corner = rusty_theme::radius(tokens.radius_full.min(127.0));
        let painter = ui.painter();
        painter.add(rusty_theme::shadow(&theme).as_shape(rect, corner));
        let border = if reacted {
            theme.accent()
        } else {
            theme.border()
        };
        painter.rect(
            rect,
            corner,
            theme.raised(),
            Stroke::new(1.0, border),
            StrokeKind::Inside,
        );
        for (position, emoji) in stack.into_iter().enumerate() {
            let center = pos2(
                rect.min.x + 3.0 + 8.0 + 11.0 * position as f32,
                rect.center().y,
            );
            painter.circle(
                center,
                8.0,
                theme.raised(),
                Stroke::new(1.0, theme.raised()),
            );
            painter.galley(center - emoji.size() / 2.0, emoji, theme.text());
        }
        painter.galley(
            pos2(
                rect.min.x + 3.0 + stack_width + 4.0,
                rect.center().y - count.size().y / 2.0,
            ),
            count,
            theme.text(),
        );
        if focus_visible(&response) {
            paint_focus_halo(painter, rect, corner, &theme);
        }
        let response = tooltip(response, name);
        if !toggles {
            return None;
        }
        let response = response.on_hover_cursor(CursorIcon::PointingHand);
        // Pressing it opens the picker, where an emoji toggles the reader's reaction with it.
        self.emoji_popover(&response)
    }
}

#[cfg(feature = "conversation")]
/// A row of emoji buttons, 32 px each, named by their emoji; returns the one pressed. With
/// `focus_first`, the first takes focus.
pub(crate) fn emoji_row(ui: &mut Ui, emoji: &[String], focus_first: bool) -> Option<String> {
    let theme = Theme::of(ui);
    let font = theme.font(theme.tokens.font_size_lg, Weight::Regular);
    let mut chosen = None;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        for (index, emoji) in emoji.iter().enumerate() {
            let text = galley(ui, emoji.as_str(), font.clone());
            let (rect, response) = ui.allocate_exact_size(vec2(32.0, 32.0), Sense::click());
            let response = crate::common::press::once(response);
            crate::common::access::info_labeled(&response, Role::Button, true, emoji);
            if focus_first && index == 0 && !response.has_focus() {
                response.request_focus();
            }
            if response.hovered() || response.has_focus() {
                ui.painter().rect_filled(
                    rect,
                    rusty_theme::radius(theme.tokens.radius_sm),
                    theme.hover(),
                );
            }
            if focus_visible(&response) {
                paint_focus_halo(
                    ui.painter(),
                    rect,
                    rusty_theme::radius(theme.tokens.radius_sm),
                    &theme,
                );
            }
            ui.painter()
                .galley(rect.center() - text.size() / 2.0, text, theme.text());
            if response.clicked() {
                chosen = Some(emoji.clone());
            }
        }
    });
    chosen
}

#[cfg(test)]
mod tests {
    use super::*;

    // RC-REACTION-BAR-1.2: a chip names its emoji, count and first names.
    #[test]
    fn names_who_reacted() {
        let five = Reaction::new("👍").count(5).people(["Ana Lima", "Ben Ode"]);
        assert_eq!(
            reaction_label(&five, 3),
            "👍 5, reacted by Ana Lima, Ben Ode and 3 others"
        );
        let two = Reaction::new("🎉").people(["Ana Lima", "Ben Ode"]);
        assert_eq!(
            reaction_label(&two, 3),
            "🎉 2, reacted by Ana Lima and Ben Ode"
        );
        assert_eq!(
            reaction_label(&Reaction::new("👀").count(1234), 3),
            "👀 1,234"
        );
    }

    // RC-REACTION-BAR-1.7: the summary names the total, every chip and the reader's own.
    #[test]
    fn summarises_reactions() {
        let reactions = [
            Reaction::new("👍").people(["Ana Lima", "Ben Ode"]),
            Reaction::new("🎉").count(1).reacted(true),
        ];
        assert_eq!(
            reaction_summary(&reactions, 3),
            "3 reactions: 👍 2, reacted by Ana Lima and Ben Ode, 🎉 1. You reacted with 🎉"
        );
    }
}

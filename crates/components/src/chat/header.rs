//! The chat's header: who takes part, the title, a status line and actions (RC-CHAT-5).

use egui::{Rect, Sense, Stroke, Ui, accesskit::Role, pos2, vec2};
use rusty_theme::{Size, Theme, Weight};

use crate::common::{access::accesskit_node, setters};
use crate::{Avatar, AvatarGroup, fit::one_line, heading::next_level};

type Actions<'a> = Box<dyn FnOnce(&mut Ui) + 'a>;

/// The header of a conversation (`ChatHeader`, RC-CHAT-5.2): the participants' avatar, a title
/// heading with a status line under it, and actions at the end.
#[must_use = "show it with `.show(ui)`"]
pub struct ChatHeader<'a> {
    id_salt: egui::IdSalt,
    title: Option<String>,
    status: Option<String>,
    people: Vec<Avatar>,
    show_identity: bool,
    actions: Option<Actions<'a>>,
}

impl<'a> ChatHeader<'a> {
    /// A header; `id_salt` tells headers apart.
    pub fn new(id_salt: impl std::hash::Hash + std::fmt::Debug) -> Self {
        Self {
            id_salt: egui::IdSalt::new(id_salt),
            title: None,
            status: None,
            people: Vec::new(),
            show_identity: true,
            actions: None,
        }
    }

    setters! {
        /// The title; a blank one draws no heading.
        title(title: impl Into<String>) =
            Some(title.into()).filter(|title| !title.trim().is_empty());
        /// The line under the title, such as who is typing.
        status(status: Option<impl Into<String>>) =
            status.map(Into::into).filter(|status| !status.is_empty());
        /// The participants shown: one as a small avatar, several as a group of three and a count.
        people(people: impl IntoIterator<Item = Avatar>) = people.into_iter().collect();
        /// Whether the participants show (`showIdentity`, true by default).
        show_identity(show: bool) = show;
        /// The actions at the end, such as a search button.
        actions(actions: impl FnOnce(&mut Ui) + 'a) = Some(Box::new(actions));
    }

    /// Draws the header.
    pub fn show(self, ui: &mut Ui) -> egui::Response {
        let theme = Theme::of(ui);
        let tokens = theme.tokens;
        let id = ui.make_persistent_id(("chat-header", &self.id_salt));
        let trail = crate::common::Trail::remembered(ui.ctx(), id.with("actions-width"));
        let remembered = trail.width;
        // .ui-chat-header { padding: 4px 4px 8px; gap: 8px }
        let (pad_x, pad_top, pad_bottom, gap) = (4.0, 4.0, 8.0, 8.0);
        let width = ui.available_width();
        let title_font = theme.font(tokens.font_size_md, Weight::Strong);
        let status_font = theme.font(tokens.font_size_xs, Weight::Regular);
        let title_height = ui.fonts_mut(|f| f.row_height(&title_font));
        let status_height = ui.fonts_mut(|f| f.row_height(&status_font));
        let shown = |line: bool, height: f32| if line { height } else { 0.0 };
        let text_height =
            shown(self.title.is_some(), title_height) + shown(self.status.is_some(), status_height);
        let control = Size::Sm.control_height(tokens);
        // An avatar of size sm is 24 px.
        let avatar = 24.0;
        let height = pad_top + text_height.max(control).max(avatar) + pad_bottom;
        let (rect, response) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
        let inner = Rect::from_min_max(
            pos2(rect.min.x + pad_x, rect.min.y + pad_top),
            pos2(rect.max.x - pad_x, rect.max.y - pad_bottom),
        );
        ui.painter().hline(
            rect.x_range(),
            rect.max.y - 0.5,
            Stroke::new(1.0, theme.border()),
        );
        let mut x = inner.min.x;
        if self.show_identity && !self.people.is_empty() {
            let mut child = ui.new_child(crate::common::row_in(Rect::from_min_max(
                pos2(x, inner.min.y),
                inner.max,
            )));
            let mut people = self.people;
            let drawn = if people.len() == 1 {
                let person = people.remove(0);
                let decorative = person.accessible_name().is_empty();
                child.add(person.size(Size::Sm).decorative(decorative))
            } else {
                child.add(AvatarGroup::new(people).max_visible(3).size(Size::Sm))
            };
            x = drawn.rect.max.x + gap;
        }
        let actions_left = if self.actions.is_some() {
            inner.max.x - remembered
        } else {
            inner.max.x
        };
        let text_width = (actions_left - gap - x).max(0.0);
        let text_top = inner.center().y - text_height / 2.0;
        if let Some(title) = &self.title {
            let (galley, _) = one_line(ui, title, title_font, theme.text(), text_width);
            let title_rect = Rect::from_min_size(pos2(x, text_top), galley.size());
            ui.painter().galley(title_rect.min, galley, theme.text());
            let heading = ui.interact(title_rect, id.with("title"), Sense::hover());
            crate::common::access::info_labeled(&heading, Role::Heading, true, title);
            let level = usize::from(next_level(ui));
            accesskit_node(ui.ctx(), heading.id, &mut |node| {
                crate::common::access::set_level(node, level);
            });
        }
        if let Some(status) = &self.status {
            // The status line is shown but kept from assistive technology (RC-CHAT-5.2).
            let (galley, _) = one_line(ui, status, status_font, theme.muted(), text_width);
            let top = text_top
                + if self.title.is_some() {
                    title_height
                } else {
                    0.0
                };
            ui.painter().galley(pos2(x, top), galley, theme.muted());
        }
        if let Some(actions) = self.actions {
            let rect = Rect::from_min_max(
                pos2(actions_left, inner.min.y),
                pos2(inner.max.x + remembered, inner.max.y),
            );
            // `.ui-chat-header__actions { gap: 4px }`.
            trail.show(ui, rect, 4.0, actions);
        }
        response
    }
}

/// The chat's own icon buttons after the search, each opt-in (RC-CHAT-5.4): AI settings, the
/// conversation history and New chat, so New chat ends the header.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct HeaderButtons<'a> {
    pub(super) settings: bool,
    pub(super) history: bool,
    pub(super) new_chat: bool,
    /// Why the reader has to stay in this conversation, which disables history and New chat
    /// (RC-CHAT-5.6).
    pub(super) locked: Option<&'a str>,
}

/// Which of the header's own buttons was pressed this frame.
#[derive(Debug, Default)]
pub(super) struct HeaderPresses {
    pub(super) settings: bool,
    pub(super) history: Option<egui::Response>,
    pub(super) new_chat: bool,
}

impl HeaderButtons<'_> {
    /// Whether any button shows.
    pub(super) fn any(self) -> bool {
        self.settings || self.history || self.new_chat
    }

    /// Draws the shown buttons in their order and reports the pressed one.
    pub(super) fn show(self, ui: &mut Ui, id: egui::Id, history_open: bool) -> HeaderPresses {
        let mut button = |glyph: crate::Glyph, label: &str, selected, locked: Option<&str>| {
            ui.push_id(id.with(label), |ui| {
                let mut button = crate::Button::icon(glyph, label)
                    .variant(crate::Variant::Ghost)
                    .size(Size::Sm)
                    .selected(selected);
                if let Some(reason) = locked {
                    button = button
                        .enabled(false)
                        .focusable_when_disabled(true)
                        .about(reason);
                }
                let response = ui.add(button);
                if let Some(reason) = locked {
                    crate::common::access::describe_node(ui.ctx(), response.id, reason);
                }
                response
            })
            .inner
        };
        HeaderPresses {
            settings: self.settings
                && button(
                    crate::Glyph::Cog6Tooth,
                    crate::strings::CHAT_SETTINGS,
                    false,
                    None,
                )
                .clicked(),
            history: self.history.then(|| {
                button(
                    crate::Glyph::History,
                    crate::strings::CHAT_HISTORY,
                    history_open,
                    self.locked,
                )
            }),
            new_chat: self.new_chat
                && button(
                    crate::Glyph::ChatBubbleLeftPlus,
                    crate::strings::CHAT_NEW,
                    false,
                    self.locked,
                )
                .clicked(),
        }
    }
}

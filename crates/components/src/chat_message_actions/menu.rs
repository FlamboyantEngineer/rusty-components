//! A message's commands in a context menu (`ChatMessageActionsMenu`, RC-CHAT-MESSAGE-ACTIONS-4).

use egui::{Key, Modifiers, Response};

use super::{
    ChatFeedbackRating, ChatMessageActions, ChatMessageActionsResponse, ChatMessageMenuAction,
    Command,
};
use crate::{Glyph, Menu, MenuItem, Tone, strings};

impl ChatMessageActions<'_> {
    /// Offers the commands in a context menu on `target`, the message: a secondary click,
    /// Shift+F10 or the Context Menu key with focus inside it opens it. Also draws the open
    /// overlay; overlays opened from the menu are placed against the message.
    pub fn menu(&self, target: &Response) -> ChatMessageActionsResponse {
        let ctx = target.ctx.clone();
        let mut out = ChatMessageActionsResponse::default();
        if self.has_commands() {
            let rect = target.rect;
            let focus_inside = ctx.memory(egui::Memory::focused).is_some_and(|focused| {
                ctx.read_response(focused)
                    .is_some_and(|response| rect.contains(response.rect.center()))
            });
            let open_keys = focus_inside
                && ctx.input_mut(|input| {
                    input.consume_key(Modifiers::SHIFT, Key::F10)
                        || input.consume_key(Modifiers::NONE, Key::Menu)
                });
            let mut state = self.state(&ctx);
            let rating = self.shown_rating(&state);
            let chosen =
                crate::menu::pointer_context_menu(target, |menu| self.menu_rows(menu, rating))
                    .flatten()
                    .or_else(|| {
                        crate::menu::keyed_context_menu(target, open_keys, |menu| {
                            self.menu_rows(menu, rating)
                        })
                        .flatten()
                    });
            if let Some(command) = chosen {
                let rect = crate::common::layer::on_screen(&ctx, target.layer_id, rect);
                self.run(&ctx, &mut state, command, rect, &mut out);
                self.store(&ctx, state);
            }
        }
        out.merge(self.overlays(&ctx));
        out
    }

    /// The menu item of `action`, with the host's icon for it or its own `glyph`.
    fn item(&self, action: ChatMessageMenuAction, glyph: Glyph, label: &str) -> MenuItem {
        let icon = menu_icon(self.menu_icons, action, glyph);
        let item = MenuItem::new(label);
        match icon {
            Some(glyph) => item.glyph(glyph),
            None => item,
        }
    }

    /// The menu's rows, in the bar's order; the ratings are checkable.
    fn menu_rows(
        &self,
        menu: &mut Menu<'_>,
        rating: Option<ChatFeedbackRating>,
    ) -> Option<Command> {
        let mut chosen = None;
        if self.copy_text.is_some()
            && menu
                .add(self.item(
                    ChatMessageMenuAction::Copy,
                    Glyph::DocumentDuplicate,
                    strings::COPY,
                ))
                .clicked()
        {
            chosen = Some(Command::Copy);
        }
        if self.ratings {
            for (value, action, glyph, label) in [
                (
                    ChatFeedbackRating::Up,
                    ChatMessageMenuAction::Up,
                    Glyph::HandThumbUp,
                    strings::GOOD_RESPONSE,
                ),
                (
                    ChatFeedbackRating::Down,
                    ChatMessageMenuAction::Down,
                    Glyph::HandThumbDown,
                    strings::BAD_RESPONSE,
                ),
            ] {
                let item = self
                    .item(action, glyph, label)
                    .checked(rating == Some(value));
                if menu.add(item).clicked() {
                    chosen = Some(Command::Rate(value));
                }
            }
        }
        let rows = [
            (
                self.reply,
                Command::Reply,
                ChatMessageMenuAction::Reply,
                Glyph::ArrowUturnLeft,
                strings::REPLY,
            ),
            (
                self.react,
                Command::React,
                ChatMessageMenuAction::React,
                Glyph::FaceSmile,
                strings::ADD_REACTION,
            ),
            (
                self.edit,
                Command::Edit,
                ChatMessageMenuAction::Edit,
                Glyph::PencilSquare,
                strings::EDIT,
            ),
        ];
        for (shown, command, action, glyph, label) in rows {
            if shown && menu.add(self.item(action, glyph, label)).clicked() {
                chosen = Some(command);
            }
        }
        if self.delete
            && menu
                .add(
                    self.item(ChatMessageMenuAction::Delete, Glyph::Trash, strings::DELETE)
                        .tone(Tone::Danger),
                )
                .clicked()
        {
            chosen = Some(Command::Delete);
        }
        chosen
    }
}

/// The host's icon for `action`, `None` when it removes it, else the command's own `glyph`
/// (RC-CHAT-MESSAGE-ACTIONS-4.3).
fn menu_icon(
    icons: &[(ChatMessageMenuAction, Option<Glyph>)],
    action: ChatMessageMenuAction,
    glyph: Glyph,
) -> Option<Glyph> {
    icons
        .iter()
        .find(|(given, _)| *given == action)
        .map_or(Some(glyph), |(_, icon)| *icon)
}

#[cfg(test)]
mod tests {
    use super::*;

    // RC-CHAT-MESSAGE-ACTIONS-4.3: a host icon replaces the command's, `None` removes it.
    #[test]
    fn menu_icons_replace_or_remove() {
        let icons = [
            (ChatMessageMenuAction::Copy, None),
            (ChatMessageMenuAction::Up, Some(Glyph::Star)),
        ];
        assert_eq!(
            menu_icon(
                &icons,
                ChatMessageMenuAction::Copy,
                Glyph::DocumentDuplicate
            ),
            None
        );
        assert_eq!(
            menu_icon(&icons, ChatMessageMenuAction::Up, Glyph::HandThumbUp),
            Some(Glyph::Star)
        );
        assert_eq!(
            menu_icon(&icons, ChatMessageMenuAction::Down, Glyph::HandThumbDown),
            Some(Glyph::HandThumbDown)
        );
    }
}

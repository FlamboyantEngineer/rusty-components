//! Web addresses in the composer (RC-MESSAGE-COMPOSER-4.15, 4.16): a pasted one is a reference
//! pill, and those of the draft open from a button, since a press in the text box edits.

use egui::Ui;

use super::{ComposerControls, ComposerMessage, ComposerPaste, PasteAnswer};
use crate::common::memory::memo;
use crate::common::part::str_part;
use crate::web_links::token_address;
use crate::{Button, DropdownMenu, Glyph, MenuItem, Size, Variant, strings};

/// The paste with a pill over each web address in it, or as plain text without one, or when
/// `message` with it would pass `limit` characters: the text box cuts that.
pub(super) fn paste(
    paste: &ComposerPaste,
    message: &ComposerMessage,
    limit: Option<usize>,
) -> PasteAnswer {
    let linked = ComposerMessage::plain(paste.text.as_str()).with_web_links();
    let replaced = str_part(&message.text, paste.range.clone());
    let count = |text: &str| text.chars().count();
    let fits = limit
        .is_none_or(|limit| count(&message.text) - count(replaced) + count(&linked.text) <= limit);
    if linked.tokens.is_empty() || !fits {
        PasteAnswer::Plain
    } else {
        PasteAnswer::Replace(linked)
    }
}

/// The addresses the web links of `message` open, each once, in order.
pub(super) fn addresses(ui: &Ui, id: egui::Id, message: &ComposerMessage) -> Vec<String> {
    memo(ui.ctx(), id.with("draft-links"), message, || {
        let mut found: Vec<String> = Vec::new();
        for token in &message.clone().with_web_links().tokens {
            if let Some(address) = token_address(token)
                && !found.iter().any(|known| *known == address)
            {
                found.push(address.into_owned());
            }
        }
        found
    })
}

impl ComposerControls<'_> {
    /// The button that opens the draft's only link, or lists its links to open one.
    pub(super) fn draft_links(&mut self, ui: &mut Ui, addresses: &[String]) {
        let name = match addresses {
            [] => return,
            [_] => strings::OPEN_DRAFT_LINK,
            [_, _, ..] => strings::OPEN_DRAFT_LINKS,
        };
        let button = Button::icon(Glyph::ArrowTopRightOnSquare, name)
            .variant(Variant::Ghost)
            .size(Size::Sm);
        let mut opened = None;
        if let [address] = addresses {
            if ui.add(button).clicked() {
                opened = Some(address);
            }
        } else {
            DropdownMenu::from_button(button).show(ui, |menu| {
                for address in addresses {
                    if menu.add(MenuItem::new(address.as_str())).clicked() {
                        opened = Some(address);
                    }
                }
            });
        }
        if let Some(address) = opened {
            crate::common::press::open_link(ui.ctx(), address, true);
            self.events.opened_link = Some(address.clone());
        }
    }
}

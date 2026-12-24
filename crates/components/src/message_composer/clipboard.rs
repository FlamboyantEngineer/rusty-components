//! Clipboard attachments for the focused draft (RC-MESSAGE-COMPOSER-3.11).

use std::sync::Arc;

use egui::{Event, Key, Modifiers, Ui};

use crate::ChatFile;

/// egui-winit consumes the shortcut press. With a file list alone it delivers
/// neither text nor pixels, leaving only the key release. Remember ordinary
/// key presses and completed pastes so their releases never attach anything.
#[derive(Clone, Copy, Debug, Default)]
pub(super) enum Shortcut {
    #[default]
    Idle,
    Armed(Key),
    Typed,
    Delivered,
}

fn shortcut(modifiers: Modifiers) -> Option<Key> {
    if modifiers.command_only() {
        Some(Key::V)
    } else if cfg!(windows) && modifiers.shift {
        Some(Key::Insert)
    } else {
        None
    }
}

impl Shortcut {
    fn requested(&mut self, event: &Event) -> bool {
        if matches!(event, Event::Paste(_) | Event::PasteImage(_)) {
            *self = Self::Delivered;
            return true;
        }
        // Browsers deliver paste separately from the full key sequence.
        if cfg!(target_arch = "wasm32") {
            return false;
        }
        if let Event::ModifiersChanged(modifiers) = event
            && !matches!(self, Self::Typed)
            && let Some(key) = shortcut(*modifiers)
        {
            // Ctrl/Cmd can go up before V, including in an earlier frame.
            *self = Self::Armed(key);
        }
        if let Event::Key {
            key: key @ (Key::V | Key::Paste | Key::Insert),
            pressed,
            modifiers,
            ..
        } = event
        {
            if *pressed {
                *self = Self::Typed;
                return false;
            }
            let command = *key == Key::Paste || shortcut(*modifiers) == Some(*key);
            return match std::mem::take(self) {
                Self::Typed | Self::Delivered => false,
                Self::Armed(expected) => command || *key == expected,
                Self::Idle => command,
            };
        }
        if matches!(event, Event::WindowFocused(false)) {
            *self = Self::Idle;
        }
        false
    }

    pub(super) fn take(
        &mut self,
        ui: &Ui,
        mut reader: Option<&mut super::ClipboardFiles<'_>>,
    ) -> Vec<ChatFile> {
        // Read the system clipboard outside egui's input lock. Keep the pixels
        // egui already decoded, even if the clipboard has changed since.
        let mut requests = Vec::new();
        ui.input(|input| {
            for (index, event) in input.events.iter().enumerate() {
                if self.requested(event) {
                    let image = if let Event::PasteImage(pixels) = event {
                        Some(Arc::clone(pixels))
                    } else {
                        None
                    };
                    requests.push((Some(index), image));
                }
            }
        });
        // The browser hands egui only a paste's text: its pictures come decoded from the page.
        requests.extend(
            super::web_paste::take(ui.ctx())
                .into_iter()
                .map(|pixels| (None, Some(pixels))),
        );
        let mut files = Vec::new();
        let mut consumed = Vec::new();
        for (index, image) in requests {
            let before = files.len();
            if let Some(pixels) = image {
                files.push(pasted_file(ui.ctx(), pixels));
            } else if let Some(read) = reader.as_mut() {
                files.extend(read());
            }
            if let Some(index) = index
                && files.len() != before
            {
                consumed.push(index);
            }
        }
        // A file manager may offer the names as text as well. Only remove
        // the events that yielded attachments, before the text paste hook.
        if !consumed.is_empty() {
            let mut taken = consumed.into_iter().peekable();
            let mut index = 0;
            ui.input_mut(|input| {
                input.events.retain(|_| {
                    let keep = taken.next_if_eq(&index).is_none();
                    index += 1;
                    keep
                });
            });
        }
        files
    }
}

/// A pasted picture: `pasted.png` with its pixels, shown at once from a copy of them
/// (RC-MESSAGE-COMPOSER-3.12).
fn pasted_file(ctx: &egui::Context, pixels: Arc<egui::ColorImage>) -> ChatFile {
    let (thumbnail, dimensions) = super::pasted_images::register(ctx, &pixels);
    ChatFile::new("pasted.png")
        .media_type("image/png")
        .thumbnail_url(thumbnail)
        .dimensions(dimensions)
        .data(pixels)
}

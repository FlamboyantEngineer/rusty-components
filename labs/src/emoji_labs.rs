//! The emoji picker lab.

use egui::Ui;
use rusty_components::{
    Button, CustomEmoji, EmojiCategory, EmojiPicker, EmojiSelection, Placement, PlacementAlign,
    SkinTone,
};

use crate::collection_labs::install_lab_images;
use crate::section::{caption, row, section};

/// What the emoji samples keep between frames.
#[derive(Debug, Default)]
pub struct EmojiState {
    chosen: String,
    recent: Vec<String>,
    tone: SkinTone,
    reaction: Option<String>,
    snack: String,
}

fn custom_emoji() -> Vec<CustomEmoji> {
    vec![
        CustomEmoji::new("orbit", "lab://badge/0")
            .label("Orbit")
            .keywords(["ring", "team"]),
        CustomEmoji::new("plus_one", "lab://badge/1")
            .label("Plus one")
            .keywords(["agree", "yes"]),
        CustomEmoji::new("dot", "lab://badge/2").keywords(["point"]),
        CustomEmoji::new("broken", "lab://missing-badge").label("Broken image"),
    ]
}

fn describe(selection: &EmojiSelection) -> String {
    match selection {
        EmojiSelection::Native {
            emoji,
            hexcode,
            skin_tone,
            ..
        } => format!("{} ({hexcode}, tone {})", emoji.label, skin_tone.id()),
        EmojiSelection::Custom(emoji) => format!(":{}:", emoji.shortcode),
    }
}

/// Emoji pickers: inline with recent and custom emoji, from a button, and narrowed.
pub fn emoji_picker(ui: &mut Ui, state: &mut EmojiState) {
    install_lab_images(ui.ctx());
    section(
        ui,
        "Choose an emoji",
        "Color emoji from the bundled Twemoji images (CC-BY 4.0, Twitter and contributors). Search by name, shortcode, keyword or the emoji itself; Down moves into the grid, Enter chooses. Arrow keys, Home, End and typed letters move in the grid. The choice leads the Recently used tab; custom emoji have their own tab, and one whose image fails shows its shortcode.",
        |ui| {
            let picker = EmojiPicker::new("inline")
                .custom_emoji(custom_emoji())
                .recent(&mut state.recent)
                .skin_tone(&mut state.tone)
                .show(ui);
            if let Some(selection) = &picker.chosen {
                state.chosen.push_str(&selection.text());
                caption(ui, &format!("Last chosen: {}", describe(selection)));
            }
            caption(ui, &format!("Chosen: {}", state.chosen));
        },
    );
    section(
        ui,
        "From a button",
        "The picker opens in a popover with focus in its search. Choosing, Escape or a press outside closes it and focus returns to the button.",
        |ui| {
            row(ui, |ui| {
                let label = state
                    .reaction
                    .clone()
                    .unwrap_or_else(|| "Add reaction".to_owned());
                let trigger = ui.add(Button::new(label));
                let popover = EmojiPicker::new("reaction")
                    .label("Choose a reaction")
                    .popover(&trigger, Placement::BOTTOM.align(PlacementAlign::Start));
                if let Some(selection) = popover.chosen {
                    state.reaction = Some(selection.text());
                }
            });
        },
    );
    section(
        ui,
        "Monochrome, categories and versions",
        "Drawn in the font's monochrome glyphs, which offers only what the font draws as one glyph; only food and nature, food first, up to Emoji 1.0, without the skin tone choice.",
        |ui| {
            let picker = EmojiPicker::new("snacks")
                .label("Snack picker")
                .categories([EmojiCategory::Food, EmojiCategory::Nature])
                .emoji_version(1.0)
                .monochrome(true)
                .hide_skin_tones(true)
                .show(ui);
            if let Some(selection) = picker.chosen {
                state.snack.push_str(&selection.text());
            }
            caption(ui, &format!("Chosen: {}", state.snack));
        },
    );
}

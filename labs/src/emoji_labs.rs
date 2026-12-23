//! The emoji picker lab.

use egui::Ui;
use rusty_components::{
    Button, CustomEmoji, EmojiArt, EmojiCategory, EmojiPicker, EmojiSelection, Placement,
    PlacementAlign, SegmentedChoice, SkinTone, system_emoji_font,
};
use rusty_theme::Size;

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
    art: EmojiArt,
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

/// The note of the first section: the web labs bundle no Twemoji images (RC-LABS-2.2).
#[cfg(not(target_arch = "wasm32"))]
const NOTE: &str = "Color emoji from the system's emoji font, as ui-components draws them, falling back to the bundled Twemoji images (CC-BY 4.0, Twitter and contributors) for an emoji the font lacks; switch to compare. Search by name, shortcode, keyword or the emoji itself; Down moves into the grid, Enter chooses. Arrow keys, Home, End and typed letters move in the grid. The choice leads the Recently used tab; custom emoji have their own tab, and one whose image fails shows its shortcode.";
#[cfg(target_arch = "wasm32")]
const NOTE: &str = "Color emoji from the browser's emoji font, as ui-components draws them; switch to compare with the font's monochrome glyphs. The web labs bundle no Twemoji images: the native labs show them. Search by name, shortcode, keyword or the emoji itself; Down moves into the grid, Enter chooses. Arrow keys, Home, End and typed letters move in the grid. The choice leads the Recently used tab; custom emoji have their own tab, and one whose image fails shows its shortcode.";

/// The art switch: the native labs also offer the bundled Twemoji images.
#[cfg(not(target_arch = "wasm32"))]
const ARTS: [(EmojiArt, &str); 3] = [
    (EmojiArt::System, "System font"),
    (EmojiArt::Twemoji, "Twemoji"),
    (EmojiArt::Font, "Monochrome"),
];
#[cfg(target_arch = "wasm32")]
const ARTS: [(EmojiArt, &str); 2] = [
    (EmojiArt::System, "System font"),
    (EmojiArt::Font, "Monochrome"),
];

/// Emoji pickers: inline with recent and custom emoji, from a button, and narrowed.
pub fn emoji_picker(ui: &mut Ui, state: &mut EmojiState) {
    install_lab_images(ui.ctx());
    section(ui, "Choose an emoji", NOTE, |ui| {
        ui.add(SegmentedChoice::new(&mut state.art, ARTS).size(Size::Sm));
        let font = system_emoji_font();
        caption(
            ui,
            &match (state.art, font) {
                (EmojiArt::System, Some(font)) if cfg!(target_arch = "wasm32") => {
                    format!("Drawn in {font}")
                }
                (EmojiArt::System, Some(font)) => {
                    format!("Color glyphs from {font} with Twemoji fallback")
                }
                (EmojiArt::System, None) => {
                    if cfg!(target_arch = "wasm32") {
                        "No color emoji font: drawn in the font's monochrome glyphs".to_owned()
                    } else {
                        "No system color emoji font: drawn from Twemoji".to_owned()
                    }
                }
                (EmojiArt::Twemoji, _) => "Drawn from the bundled Twemoji images".to_owned(),
                (EmojiArt::Font, _) => "Drawn in the font's monochrome glyphs".to_owned(),
            },
        );
        ui.add_space(8.0);
        let picker = EmojiPicker::new("inline")
            .art(state.art)
            .custom_emoji(custom_emoji())
            .recent(&mut state.recent)
            .skin_tone(&mut state.tone)
            .show(ui);
        if let Some(selection) = &picker.chosen {
            state.chosen.push_str(&selection.text());
            caption(ui, &format!("Last chosen: {}", describe(selection)));
        }
        caption(ui, &format!("Chosen: {}", state.chosen));
    });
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
                .art(EmojiArt::Font)
                .hide_skin_tones(true)
                .show(ui);
            if let Some(selection) = picker.chosen {
                state.snack.push_str(&selection.text());
            }
            caption(ui, &format!("Chosen: {}", state.snack));
        },
    );
}

#[cfg(test)]
mod tests {
    // RC-LABS-2.2: only the native labs take the bundled Twemoji images: the shared feature list
    // leaves `color-emoji` out and the native target adds it, and natively the emoji lab offers the
    // Twemoji drawing.
    #[test]
    fn only_native_labs_offer_twemoji() {
        let manifest = include_str!("../Cargo.toml");
        let shared = manifest
            .split("[dependencies]")
            .nth(1)
            .and_then(|rest| rest.split("\n[").next())
            .unwrap_or_default();
        let components = shared
            .split("rusty-components =")
            .nth(1)
            .and_then(|rest| rest.split("] }").next())
            .unwrap_or_default();
        assert!(components.contains("\"system-emoji\""), "{components}");
        assert!(!components.contains("\"color-emoji\""), "{components}");
        let native = manifest
            .split("[target.'cfg(not(target_arch = \"wasm32\"))'.dependencies]")
            .nth(1)
            .unwrap_or_default();
        assert!(native.contains("features = [\"color-emoji\"]"), "{native}");
        let labels: Vec<&str> = super::ARTS.iter().map(|(_, label)| *label).collect();
        assert_eq!(labels, ["System font", "Twemoji", "Monochrome"]);
    }
}

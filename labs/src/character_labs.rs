//! The character grid lab.

use egui::{FontFamily, Ui};
use rusty_components::{CharacterCategory, CharacterGrid, GridCharacter, Theme};

use crate::section::{caption, section};

/// What the character samples keep between frames.
#[derive(Debug, Default)]
pub struct CharacterState {
    chosen: String,
    recent: Vec<String>,
}

fn set(id: &str, label: &str, chars: &[(&str, &str)]) -> CharacterCategory {
    CharacterCategory::new(
        id,
        label,
        chars.iter().map(|(c, n)| GridCharacter::new(*c, *n)),
    )
}

fn symbols() -> Vec<CharacterCategory> {
    vec![
        set(
            "arrows",
            "Arrows",
            &[
                ("←", "Leftwards arrow"),
                ("↑", "Upwards arrow"),
                ("→", "Rightwards arrow"),
                ("↓", "Downwards arrow"),
                ("↔", "Left right arrow"),
                ("⇒", "Rightwards double arrow"),
            ],
        ),
        set(
            "currency",
            "Currency",
            &[
                ("€", "Euro sign"),
                ("£", "Pound sign"),
                ("¥", "Yen sign"),
                ("¢", "Cent sign"),
                ("₹", "Indian rupee sign"),
            ],
        ),
        set(
            "math",
            "Mathematics",
            &[
                ("±", "Plus-minus sign"),
                ("×", "Multiplication sign"),
                ("÷", "Division sign"),
                ("≈", "Almost equal to"),
                ("≠", "Not equal to"),
                ("≤", "Less-than or equal to"),
                ("≥", "Greater-than or equal to"),
                ("∞", "Infinity"),
                ("√", "Square root"),
                ("°", "Degree sign"),
            ],
        ),
        set(
            "marks",
            "Marks",
            &[
                ("©", "Copyright sign"),
                ("®", "Registered sign"),
                ("™", "Trade mark sign"),
                ("§", "Section sign"),
                ("¶", "Pilcrow sign"),
                ("…", "Horizontal ellipsis"),
                ("–", "En dash"),
                ("—", "Em dash"),
            ],
        ),
    ]
}

/// Character grids: recent characters, search, keys and preview; then columns, font and color.
pub fn character_grid(ui: &mut Ui, state: &mut CharacterState) {
    let categories = symbols();
    section(
        ui,
        "Choose a symbol",
        "Click a cell or press Enter on it; the choice leads the Recently used section. Search by name, by the character or by its code point (U+00B0); Enter in the search chooses the first match, Down moves into the grid.",
        |ui| {
            let grid = CharacterGrid::new("symbols", &categories)
                .recent(&mut state.recent)
                .show(ui);
            if let Some(character) = grid.chosen {
                state.chosen.push_str(&character.char);
            }
            caption(ui, &format!("Chosen: {}", state.chosen));
        },
    );
    section(
        ui,
        "Columns, font and color",
        "Six to a row, in the monospace family and the accent color, with the grid's own recent list.",
        |ui| {
            let accent = Theme::of(ui).accent();
            let _ = CharacterGrid::new("styled", categories.get(2..).unwrap_or_default())
                .label("Mathematical symbols")
                .columns(6)
                .font_family(FontFamily::Monospace)
                .color(accent)
                .show(ui);
        },
    );
}

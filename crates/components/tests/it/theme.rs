//! What the theme keeps when the application changes the fonts or the look after installing it
//! (specs/THEME.md).

use egui::FontDefinitions;
use egui_kittest::Harness;
use rusty_components::{Button, Heading};
use rusty_theme::{Flavor, install, install_fonts, set_flavor, weights_installed};

// RC-THEME-3.1: `set_fonts` after the theme takes the weight families away; medium and strong text
// draws with the proportional family until the theme's fonts are installed again. The harness
// panics on a character without a glyph.
#[test]
fn fonts_set_after_the_theme_leave_no_missing_weights() {
    let mut harness = Harness::new_ui(|ui| {
        ui.add(Button::new("Save"));
        ui.add(Heading::new("Files", 2));
        // egui's own widgets take the weights from the styles.
        let _ = ui.button("Plain");
        ui.heading("Notes");
    });
    install(&harness.ctx, Flavor::Reference);
    harness.run();
    assert!(weights_installed(&harness.ctx));
    harness.ctx.set_fonts(FontDefinitions::default());
    harness.run_steps(3);
    assert!(!weights_installed(&harness.ctx));
    set_flavor(&harness.ctx, Flavor::Shadcn);
    harness.run_steps(3);
    assert!(!weights_installed(&harness.ctx));
    install_fonts(&harness.ctx);
    harness.run_steps(3);
    assert!(weights_installed(&harness.ctx));
}

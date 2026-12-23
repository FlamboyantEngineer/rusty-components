//! What the theme keeps when the application changes the fonts or the look after installing it
//! (specs/THEME.md).

use egui::FontDefinitions;
use egui_kittest::Harness;
use rusty_components::{Button, Heading};
use rusty_theme::{Flavor, install, install_fonts, set_flavor, weights_installed};

// RC-THEME-3.1: `set_fonts` after the theme takes the weight families away; medium and strong text
// draws with the proportional family until the theme's fonts are installed again. The harness
// panics on a character without a glyph. Without the `geist` feature there are no weight families.
#[test]
fn fonts_set_after_the_theme_leave_no_missing_weights() {
    let mut harness = Harness::new_ui(|ui| {
        ui.add(Button::new("Save"));
        ui.add(Heading::new("Files", 2));
        // egui's own widgets take the weights from the styles.
        let _plain = ui.button("Plain");
        ui.heading("Notes");
    });
    install(&harness.ctx, Flavor::Reference);
    harness.run();
    assert_eq!(weights_installed(&harness.ctx), cfg!(feature = "geist"));
    harness.ctx.set_fonts(FontDefinitions::default());
    harness.run_steps(3);
    assert!(!weights_installed(&harness.ctx));
    set_flavor(&harness.ctx, Flavor::Shadcn);
    harness.run_steps(3);
    assert!(!weights_installed(&harness.ctx));
    install_fonts(&harness.ctx);
    harness.run_steps(3);
    assert_eq!(weights_installed(&harness.ctx), cfg!(feature = "geist"));
}

// RC-MOTION-1.3: reduced motion, a style whose `animation_time` is 0, outlives a change of look.
#[test]
fn a_change_of_look_keeps_reduced_motion() {
    let ctx = egui::Context::default();
    install(&ctx, Flavor::Reference);
    assert!(ctx.global_style().animation_time > 0.0);
    ctx.all_styles_mut(|style| style.animation_time = 0.0);
    for flavor in [Flavor::Shadcn, Flavor::Reference] {
        set_flavor(&ctx, flavor);
        assert!(ctx.global_style().animation_time <= 0.0);
    }
    install(&ctx, Flavor::Reference);
    assert!(ctx.global_style().animation_time <= 0.0);
}

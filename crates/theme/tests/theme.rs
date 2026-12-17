//! The theme: tokens to egui styles.

use rusty_theme::{Flavor, Size, Theme, Weight, flavor, install, set_flavor};

// RC-THEME-1.3: each flavor and theme picks its own resolved tokens.
#[test]
fn flavors_and_themes_resolve_their_own_tokens() {
    let reference = Theme::new(Flavor::Reference, false);
    let reference_dark = Theme::new(Flavor::Reference, true);
    let shadcn = Theme::new(Flavor::Shadcn, false);
    // The reference light canvas is #ffffff and its dark one #0d1117 (labs/reference/base.css).
    assert_eq!(reference.tokens.canvas.0, [255, 255, 255, 255]);
    assert_eq!(reference_dark.tokens.canvas.0, [13, 17, 23, 255]);
    // The reference accent is #0969da; shadcn's is its near-black primary.
    assert_eq!(reference.tokens.accent.0, [9, 105, 218, 255]);
    assert_ne!(shadcn.tokens.accent, reference.tokens.accent);
}

// RC-THEME-2.3: control heights follow the size scale, 20 to 32 pixels in the reference sheet.
#[test]
fn control_heights_follow_the_size_scale() {
    let tokens = Theme::new(Flavor::Reference, false).tokens;
    let heights: Vec<f32> = Size::ALL
        .iter()
        .map(|size| size.control_height(tokens))
        .collect();
    assert_eq!(heights, [20.0, 24.0, 28.0, 32.0]);
    let shadcn = Theme::new(Flavor::Shadcn, false).tokens;
    assert!((Size::Md.control_height(shadcn) - 32.0).abs() < f32::EPSILON);
}

// RC-THEME-2.1, 2.2: install sets both styles from the tokens and remembers the flavor.
#[test]
fn install_sets_light_and_dark_styles() {
    let ctx = egui::Context::default();
    install(&ctx, Flavor::Reference);
    assert_eq!(flavor(&ctx), Flavor::Reference);
    ctx.set_theme(egui::Theme::Dark);
    let dark = Theme::new(Flavor::Reference, true);
    assert_eq!(
        ctx.style_of(egui::Theme::Dark).visuals.panel_fill,
        dark.canvas()
    );
    assert_eq!(
        ctx.style_of(egui::Theme::Light).visuals.panel_fill,
        Theme::new(Flavor::Reference, false).canvas()
    );
    set_flavor(&ctx, Flavor::Shadcn);
    assert_eq!(flavor(&ctx), Flavor::Shadcn);
    assert_eq!(
        ctx.style_of(egui::Theme::Light)
            .visuals
            .widgets
            .inactive
            .bg_fill,
        Theme::new(Flavor::Shadcn, false).surface()
    );
}

// RC-THEME-3.1: the weights draw from their own Geist families.
#[test]
fn weights_name_their_families() {
    assert_ne!(Weight::Medium.family(), Weight::Regular.family());
    assert_ne!(Weight::Strong.family(), Weight::Medium.family());
}

// RC-THEME-2.4: color-mix in sRGB, as the stylesheets mix tints.
#[test]
fn mix_matches_css_color_mix() {
    let white = egui::Color32::WHITE;
    let black = egui::Color32::BLACK;
    assert_eq!(
        Theme::mix(white, black, 0.5),
        egui::Color32::from_rgb(128, 128, 128)
    );
    assert_eq!(Theme::mix(white, black, 0.0), white);
    let clear = Theme::mix(egui::Color32::TRANSPARENT, black, 0.3);
    assert_eq!(clear.to_srgba_unmultiplied(), [0, 0, 0, 77]);
}

// RC-THEME-3.2: a line of body text is `line-height: 1.5` tall, 21 px at 14 px.
#[test]
fn body_lines_are_one_and_a_half_tall() {
    let ctx = egui::Context::default();
    install(&ctx, Flavor::Reference);
    let theme = Theme::new(Flavor::Reference, false);
    let size = theme.tokens.font_size;
    let mut height = 0.0;
    let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
        let galley = egui::WidgetText::from("Body text").into_galley(
            ui,
            None,
            f32::INFINITY,
            egui::TextStyle::Body,
        );
        height = galley.size().y;
    });
    output.textures_delta.clear();
    assert!((height - theme.line_height(size)).abs() < 0.01, "{height}");
    assert!((theme.line_height(14.0) - 21.0).abs() < f32::EPSILON);
}

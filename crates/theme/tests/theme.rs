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

/// Runs an empty pass, after which the context's fonts are in use.
fn pass(ctx: &egui::Context) {
    let mut output = ctx.run_ui(egui::RawInput::default(), |_| {});
    output.textures_delta.clear();
}

/// Adds a font of the host's own as the last proportional fallback and as its own family.
fn add_host_font(ctx: &egui::Context) {
    use egui::epaint::text::{FontInsert, FontPriority, InsertFontFamily};
    let family = |family| InsertFontFamily {
        family,
        priority: FontPriority::Lowest,
    };
    ctx.add_font(FontInsert::new(
        "Host",
        egui::FontData::from_static(include_bytes!("../fonts/GeistMono-Regular.ttf")),
        vec![
            family(egui::FontFamily::Proportional),
            family(egui::FontFamily::Name("host".into())),
        ],
    ));
}

fn definitions(ctx: &egui::Context) -> egui::FontDefinitions {
    ctx.fonts(|fonts| fonts.definitions().clone())
}

// RC-THEME-3.1: the host's fonts stay behind Geist, and installing again changes nothing.
#[cfg(feature = "geist")]
#[test]
fn install_keeps_the_fonts_of_the_host() {
    let ctx = egui::Context::default();
    add_host_font(&ctx);
    pass(&ctx);
    install(&ctx, Flavor::Reference);
    pass(&ctx);
    let fonts = definitions(&ctx);
    assert!(fonts.font_data.contains_key("Host"));
    let host = egui::FontFamily::Name("host".into());
    assert_eq!(fonts.families[&host], ["Host"]);
    for (weight, face) in [
        (Weight::Regular, "Geist"),
        (Weight::Medium, "Geist Medium"),
        (Weight::Strong, "Geist SemiBold"),
    ] {
        let family = &fonts.families[&weight.family()];
        assert_eq!(family.first().map(String::as_str), Some(face));
        assert_eq!(family.last().map(String::as_str), Some("Host"));
    }
    install(&ctx, Flavor::Shadcn);
    pass(&ctx);
    assert!(definitions(&ctx) == fonts, "a second install changes fonts");
}

// RC-THEME-3.1: without Geist, installing the theme leaves every font as the host set it.
#[cfg(not(feature = "geist"))]
#[test]
fn install_without_geist_changes_no_font() {
    let ctx = egui::Context::default();
    add_host_font(&ctx);
    pass(&ctx);
    let fonts = definitions(&ctx);
    install(&ctx, Flavor::Reference);
    pass(&ctx);
    assert!(definitions(&ctx) == fonts, "the fonts changed");
    assert_eq!(Weight::Strong.family(), egui::FontFamily::Proportional);
}

// RC-THEME-3.4: the math letters stand in a family of their own, so ordinary text never draws from
// them, and go when the host replaces the fonts.
#[cfg(feature = "math")]
#[test]
fn math_letters_stand_apart_from_the_text_fonts() {
    let ctx = egui::Context::default();
    add_host_font(&ctx);
    pass(&ctx);
    assert_eq!(rusty_theme::math_family(&ctx), None);
    install(&ctx, Flavor::Reference);
    pass(&ctx);
    let family = rusty_theme::math_family(&ctx).expect("installed with the theme");
    let fonts = definitions(&ctx);
    assert_eq!(fonts.families[&family], ["Rusty Math"]);
    for (other, faces) in &fonts.families {
        let has = faces.iter().any(|face| face == "Rusty Math");
        assert_eq!(has, *other == family, "{other:?}: {faces:?}");
    }
    let font = egui::FontId::new(14.0, family);
    let (letters, ascii) = ctx.fonts_mut(|fonts| {
        let letters = "\u{212d}\u{1d49c}\u{1d538}\u{1d6c2}\u{3d5}";
        let ascii = (' '..='~').any(|c| fonts.has_glyph(&font, c));
        (fonts.has_glyphs(&font, letters), ascii)
    });
    assert!(letters, "script, Fraktur, double-struck and Greek letters");
    assert!(!ascii, "no letter of ordinary text");
    ctx.set_fonts(egui::FontDefinitions::default());
    pass(&ctx);
    assert_eq!(rusty_theme::math_family(&ctx), None);
}

// RC-THEME-3.1: the weights draw from their own Geist families.
#[cfg(feature = "geist")]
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

// RC-THEME-3.2: a line of body text is `line-height: 1.5` tall, 21 px at 14 px, in Geist.
#[cfg(feature = "geist")]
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

/// The text of one flavor and theme's resolved values in `tokens.json`.
fn resolved<'a>(json: &'a str, flavor: &str, theme: &str) -> &'a str {
    let values = json.find("\"values\"").unwrap_or(0);
    let flavor_at = values
        + json[values..]
            .find(&format!("\"{flavor}\": {{"))
            .unwrap_or(0);
    let theme_at = flavor_at
        + json[flavor_at..]
            .find(&format!("\"{theme}\": {{"))
            .unwrap_or(0);
    let end = theme_at
        + json[theme_at..]
            .find("\n      }")
            .unwrap_or(json.len() - theme_at);
    &json[theme_at..end]
}

/// The number, or the list of numbers, recorded for the custom property `name`.
fn recorded(section: &str, name: &str) -> Vec<f32> {
    let key = format!("\"{name}\": ");
    let at = section
        .find(&key)
        .map_or(section.len(), |at| at + key.len());
    let rest = &section[at..];
    let value = if rest.starts_with('[') {
        &rest[1..rest.find(']').unwrap_or(rest.len())]
    } else {
        &rest[..rest.find([',', '\n']).unwrap_or(rest.len())]
    };
    value
        .split(',')
        .map(|number| number.trim().parse::<f32>().expect("a number"))
        .collect()
}

// RC-THEME-1.1, RC-THEME-1.2: tokens.json records the resolved values and their source commit,
// and the generated constants hold the same ones: colors as straight 8-bit sRGB (a translucent
// hover keeps its own channels), lengths in pixels.
#[test]
fn generated_tokens_match_the_recorded_values() {
    let json = include_str!("../tokens.json");
    assert!(
        json.contains(&format!("\"commit\": \"{}\"", rusty_theme::SOURCE_COMMIT)),
        "the commit is recorded"
    );
    for (flavor, flavor_name) in [(Flavor::Reference, "reference"), (Flavor::Shadcn, "shadcn")] {
        for (dark, theme_name) in [(false, "light"), (true, "dark")] {
            let tokens = Theme::new(flavor, dark).tokens;
            let section = resolved(json, flavor_name, theme_name);
            let colors = [
                ("--ref-text", tokens.text),
                ("--ref-muted", tokens.muted),
                ("--ref-canvas", tokens.canvas),
                ("--ref-surface", tokens.surface),
                ("--ref-raised", tokens.raised),
                ("--ref-border", tokens.border),
                ("--ref-hover", tokens.hover),
                ("--ref-selected", tokens.selected),
                ("--ref-accent", tokens.accent),
                ("--ref-accent-ink", tokens.accent_ink),
                ("--ref-danger", tokens.danger),
                ("--ref-focus", tokens.focus),
            ];
            for (name, color) in colors {
                let channels: Vec<f32> =
                    color.0.iter().map(|channel| f32::from(*channel)).collect();
                assert_eq!(
                    recorded(section, name),
                    channels,
                    "{flavor_name} {theme_name} {name}"
                );
            }
            let lengths = [
                ("--ref-font-size", tokens.font_size),
                ("--ref-font-size-sm", tokens.font_size_sm),
                ("--ref-radius", tokens.radius),
                ("--ref-control-height-md", tokens.control_height_md),
                ("--ref-icon-size-md", tokens.icon_size_md),
                ("--ref-duration", tokens.duration),
            ];
            for (name, length) in lengths {
                assert_eq!(
                    recorded(section, name),
                    [length],
                    "{flavor_name} {theme_name} {name}"
                );
            }
        }
    }
}

// RC-THEME-3.3: the default `fallback-fonts` feature compiles in egui's own fonts, which then draw
// what Geist lacks, after it. Without it they are there only when something else in the build
// turns egui's `default_fonts` on, as a host can (and a workspace build of every crate does).
#[test]
fn fallback_fonts_follow_their_feature() {
    let defaults = egui::FontDefinitions::default();
    let fallback = defaults.font_data.contains_key("Ubuntu-Light");
    if cfg!(feature = "fallback-fonts") {
        assert!(fallback, "the feature compiles in egui's fonts");
    }
    assert_eq!(defaults.font_data.contains_key("Hack"), fallback);
    let ctx = egui::Context::default();
    rusty_theme::install_fonts(&ctx);
    let mut pass = ctx.run_ui(egui::RawInput::default(), |_| {});
    pass.textures_delta.clear();
    let families = ctx.fonts(|fonts| fonts.definitions().families.clone());
    let proportional = families
        .get(&egui::FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    let ubuntu = proportional.iter().position(|name| name == "Ubuntu-Light");
    assert_eq!(ubuntu.is_some(), fallback, "{proportional:?}");
    if cfg!(feature = "geist") {
        let geist = proportional
            .iter()
            .position(|name| name.starts_with("Geist"));
        assert!(
            geist.is_some_and(|geist| ubuntu.is_none_or(|ubuntu| geist < ubuntu)),
            "Geist draws first: {proportional:?}"
        );
    }
}

// RC-THEME-2.2: no style washes out the edges of a scrolling part, whatever the flavor and theme.
#[test]
fn scrolling_parts_keep_their_edges() {
    for flavor in [Flavor::Reference, Flavor::Shadcn] {
        let ctx = egui::Context::default();
        install(&ctx, flavor);
        for theme in [egui::Theme::Light, egui::Theme::Dark] {
            let fade = ctx.style_of(theme).spacing.scroll.fade.strength;
            assert!(fade <= 0.0, "{flavor:?} {theme:?}: {fade}");
        }
    }
}

//! Geist and Geist Mono, the faces ui-components names (`--ref-font`, `--ref-mono`).

use egui::FontFamily;

/// A text weight the tokens name: regular, `--ref-font-weight-medium` and `--ref-font-weight-strong`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Weight {
    /// 400.
    #[default]
    Regular,
    /// 500, buttons and badges.
    Medium,
    /// 600, selected tabs, section headers and headings.
    Strong,
}

const MEDIUM: &str = "rusty-medium";
const STRONG: &str = "rusty-strong";

impl Weight {
    /// The font family that draws this weight. Without the `geist` feature every weight is the
    /// proportional family.
    pub fn family(self) -> FontFamily {
        match self {
            Self::Medium if cfg!(feature = "geist") => FontFamily::Name(MEDIUM.into()),
            Self::Strong if cfg!(feature = "geist") => FontFamily::Name(STRONG.into()),
            Self::Regular | Self::Medium | Self::Strong => FontFamily::Proportional,
        }
    }
}

/// Installs Geist as the proportional family, Geist Medium and `SemiBold` as the families
/// [`Weight::family`] names, and Geist Mono as the monospace family, ahead of the fonts `ctx`
/// has: egui's own and the host's, which stay as fallbacks for the glyphs Geist lacks. A font to
/// draw before Geist is added after this, with `Context::add_font`; `Context::set_fonts` replaces
/// every font, these too, so call it before. Without the `geist` feature it changes no font, and the
/// host's fonts stand in, as they do for the stylesheets (RC-THEME-3.1).
pub fn install_fonts(ctx: &egui::Context) {
    #[cfg(feature = "geist")]
    ctx.set_fonts(with_geist(ctx.fonts(|fonts| fonts.definitions().clone())));
    #[cfg(feature = "geist")]
    {
        if !weights_installed(ctx) {
            crate::style::use_weights(ctx, true);
        }
        ctx.add_plugin(FollowFonts);
    }
    ctx.data_mut(|data| data.insert_temp(installed_id(), cfg!(feature = "geist")));
}

/// Looks at the start of each pass whether the fonts in use still have the weight families: an
/// application that calls `Context::set_fonts` after the theme replaces them, and every weight then
/// draws with the proportional family again (RC-THEME-3.1).
#[cfg(feature = "geist")]
struct FollowFonts;

#[cfg(feature = "geist")]
impl egui::Plugin for FollowFonts {
    fn debug_name(&self) -> &'static str {
        "rusty-theme fonts"
    }

    fn on_begin_pass(&mut self, ui: &mut egui::Ui) {
        let ctx = &ui.ctx().clone();
        let there = ctx.fonts(|fonts| {
            let families = &fonts.definitions().families;
            [Weight::Medium, Weight::Strong]
                .iter()
                .all(|weight| families.contains_key(&weight.family()))
        });
        if there != weights_installed(ctx) {
            ctx.data_mut(|data| data.insert_temp(installed_id(), there));
            crate::style::use_weights(ctx, there);
            // The pass's own `Ui` took its style before this.
            let style = ctx.global_style();
            ui.set_style(style);
        }
    }
}

pub(crate) fn installed_id() -> egui::Id {
    egui::Id::unique("rusty-theme-fonts")
}

/// Whether `ctx` has the weight families [`install_fonts`] installs. Until it has, and once
/// `Context::set_fonts` has replaced them, every weight draws with the proportional family, so a
/// widget never asks for a family egui lacks.
pub fn weights_installed(ctx: &egui::Context) -> bool {
    ctx.data(|data| data.get_temp(installed_id()))
        .unwrap_or(false)
}

/// `fonts` with the Geist faces first in their families. Installing again changes nothing.
#[cfg(feature = "geist")]
fn with_geist(mut fonts: egui::FontDefinitions) -> egui::FontDefinitions {
    use egui::FontData;
    use std::sync::Arc;

    let faces: [(&str, &'static [u8]); 4] = [
        ("Geist", include_bytes!("../fonts/Geist-Regular.ttf")),
        ("Geist Medium", include_bytes!("../fonts/Geist-Medium.ttf")),
        (
            "Geist SemiBold",
            include_bytes!("../fonts/Geist-SemiBold.ttf"),
        ),
        (
            "Geist Mono",
            include_bytes!("../fonts/GeistMono-Regular.ttf"),
        ),
    ];
    for (name, bytes) in faces {
        fonts
            .font_data
            .insert(name.to_owned(), Arc::new(FontData::from_static(bytes)));
    }
    let mut fallbacks = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    fallbacks.retain(|name| name != "Geist");
    let none: &[String] = &[];
    for (family, face, fallbacks) in [
        (FontFamily::Proportional, "Geist", none),
        (Weight::Medium.family(), "Geist Medium", &fallbacks),
        (Weight::Strong.family(), "Geist SemiBold", &fallbacks),
        (FontFamily::Monospace, "Geist Mono", none),
    ] {
        let list = fonts.families.entry(family).or_default();
        list.retain(|name| name != face);
        list.insert(0, face.to_owned());
        for name in fallbacks {
            if !list.contains(name) {
                list.push(name.clone());
            }
        }
    }
    fonts
}

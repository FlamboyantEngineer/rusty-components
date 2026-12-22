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
/// draw before Geist is added after this. Without the `geist` feature it changes no font, and the
/// host's fonts stand in, as they do for the stylesheets (RC-THEME-3.1).
pub fn install_fonts(ctx: &egui::Context) {
    #[cfg(feature = "geist")]
    ctx.set_fonts(with_geist(ctx.fonts(|fonts| fonts.definitions().clone())));
    ctx.data_mut(|data| data.insert_temp(installed_id(), cfg!(feature = "geist")));
}

pub(crate) fn installed_id() -> egui::Id {
    egui::Id::unique("rusty-theme-fonts")
}

/// Whether [`install_fonts`] installed the weight families in `ctx`. Until it has, every weight
/// draws with the proportional family, so a widget never asks for a family egui lacks.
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

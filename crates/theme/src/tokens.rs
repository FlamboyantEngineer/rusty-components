//! The value types of the generated token tables.

use egui::Color32;

/// An sRGB color with straight (unmultiplied) alpha, as the browser resolved it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rgba8(pub [u8; 4]);

impl Rgba8 {
    /// The color as egui stores it (premultiplied).
    pub fn color(self) -> Color32 {
        let [r, g, b, a] = self.0;
        Color32::from_rgba_unmultiplied(r, g, b, a)
    }
}

impl From<Rgba8> for Color32 {
    fn from(value: Rgba8) -> Self {
        value.color()
    }
}

/// One layer of a CSS `box-shadow`, in pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shadow {
    /// The shadow color.
    pub color: Rgba8,
    /// Horizontal offset.
    pub x: f32,
    /// Vertical offset.
    pub y: f32,
    /// Blur radius.
    pub blur: f32,
    /// Spread; negative values shrink the shadow.
    pub spread: f32,
}

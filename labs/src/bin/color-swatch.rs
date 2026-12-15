//! The color swatch lab on its own: `cargo run -p rusty-labs --bin color-swatch`.

fn main() -> eframe::Result {
    rusty_labs::run_native(Some(rusty_labs::Lab::ColorSwatch))
}

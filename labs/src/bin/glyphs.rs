//! The glyphs lab on its own: `cargo run -p rusty-labs --bin glyphs`.

fn main() -> eframe::Result {
    rusty_labs::run_native(Some(rusty_labs::Lab::Glyphs))
}

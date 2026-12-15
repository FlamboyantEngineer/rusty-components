//! The math preview lab on its own: `cargo run -p rusty-labs --bin math-preview`.

fn main() -> eframe::Result {
    rusty_labs::run_native(Some(rusty_labs::Lab::MathPreview))
}

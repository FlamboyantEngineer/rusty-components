//! The save status lab on its own: `cargo run -p rusty-labs --bin save-status`.

fn main() -> eframe::Result {
    rusty_labs::run_native(Some(rusty_labs::Lab::SaveStatus))
}

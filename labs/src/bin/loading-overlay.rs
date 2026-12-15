//! The loading overlay lab on its own: `cargo run -p rusty-labs --bin loading-overlay`.

fn main() -> eframe::Result {
    rusty_labs::run_native(Some(rusty_labs::Lab::LoadingOverlay))
}

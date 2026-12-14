//! The expand toggle lab on its own: `cargo run -p rusty-labs --bin expand-toggle`.

fn main() -> eframe::Result {
    rusty_labs::run_native(Some(rusty_labs::Lab::ExpandToggle))
}

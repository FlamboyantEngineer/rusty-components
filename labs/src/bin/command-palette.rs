//! The command palette lab on its own: `cargo run -p rusty-labs --bin command-palette`.

fn main() -> eframe::Result {
    rusty_labs::run_native(Some(rusty_labs::Lab::CommandPalette))
}

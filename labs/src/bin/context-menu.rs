//! The context-menu lab on its own: `cargo run -p rusty-labs --bin context-menu`.

fn main() -> eframe::Result {
    rusty_labs::run_native(Some(rusty_labs::Lab::ContextMenu))
}

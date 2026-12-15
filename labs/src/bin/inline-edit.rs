//! The inline edit lab on its own: `cargo run -p rusty-labs --bin inline-edit`.

fn main() -> eframe::Result {
    rusty_labs::run_native(Some(rusty_labs::Lab::InlineEdit))
}

//! The card lab on its own: `cargo run -p rusty-labs --bin card`.

fn main() -> eframe::Result {
    rusty_labs::run_native(Some(rusty_labs::Lab::Card))
}

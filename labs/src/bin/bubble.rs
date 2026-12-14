//! The bubble lab on its own: `cargo run -p rusty-labs --bin bubble`.

fn main() -> eframe::Result {
    rusty_labs::run_native(Some(rusty_labs::Lab::Bubble))
}

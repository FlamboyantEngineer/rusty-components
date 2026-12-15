//! The chat stream lab on its own: `cargo run -p rusty-labs --bin chat-stream`.

fn main() -> eframe::Result {
    rusty_labs::run_native(Some(rusty_labs::Lab::ChatStream))
}

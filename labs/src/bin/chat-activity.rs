//! The chat activity lab on its own: `cargo run -p rusty-labs --bin chat-activity`.

fn main() -> eframe::Result {
    rusty_labs::run_native(Some(rusty_labs::Lab::ChatActivity))
}

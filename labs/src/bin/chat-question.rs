//! The chat question lab on its own: `cargo run -p rusty-labs --bin chat-question`.

fn main() -> eframe::Result {
    rusty_labs::run_native(Some(rusty_labs::Lab::ChatQuestion))
}

//! The chat tool call lab on its own: `cargo run -p rusty-labs --bin chat-tool-call`.

fn main() -> eframe::Result {
    rusty_labs::run_native(Some(rusty_labs::Lab::ChatToolCall))
}

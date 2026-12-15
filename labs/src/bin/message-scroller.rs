//! The message scroller lab on its own: `cargo run -p rusty-labs --bin message-scroller`.

fn main() -> eframe::Result {
    rusty_labs::run_native(Some(rusty_labs::Lab::MessageScroller))
}

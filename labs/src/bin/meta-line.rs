//! The meta line lab on its own: `cargo run -p rusty-labs --bin meta-line`.

fn main() -> eframe::Result {
    rusty_labs::run_native(Some(rusty_labs::Lab::MetaLine))
}

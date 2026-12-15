//! The media viewer lab on its own: `cargo run -p rusty-labs --bin media-viewer`.

fn main() -> eframe::Result {
    rusty_labs::run_native(Some(rusty_labs::Lab::MediaViewer))
}

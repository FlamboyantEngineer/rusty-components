//! The PDF viewer lab on its own: `cargo run -p rusty-labs --bin pdf-viewer`.

fn main() -> eframe::Result {
    rusty_labs::run_native(Some(rusty_labs::Lab::PdfViewer))
}

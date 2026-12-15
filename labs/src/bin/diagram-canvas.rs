//! The diagram canvas lab on its own: `cargo run -p rusty-labs --bin diagram-canvas`.

fn main() -> eframe::Result {
    rusty_labs::run_native(Some(rusty_labs::Lab::DiagramCanvas))
}

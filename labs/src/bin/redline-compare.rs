//! The redline compare lab on its own: `cargo run -p rusty-labs --bin redline-compare`.

fn main() -> eframe::Result {
    rusty_labs::run_native(Some(rusty_labs::Lab::RedlineCompare))
}

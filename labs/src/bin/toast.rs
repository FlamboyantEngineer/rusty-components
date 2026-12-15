//! The toast lab on its own: `cargo run -p rusty-labs --bin toast`.

fn main() -> eframe::Result {
    rusty_labs::run_native(Some(rusty_labs::Lab::Toast))
}

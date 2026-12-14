//! The sparkline lab on its own: `cargo run -p rusty-labs --bin sparkline`.

fn main() -> eframe::Result {
    rusty_labs::run_native(Some(rusty_labs::Lab::Sparkline))
}

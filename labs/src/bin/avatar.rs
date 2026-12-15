//! The avatar lab on its own: `cargo run -p rusty-labs --bin avatar`.

fn main() -> eframe::Result {
    rusty_labs::run_native(Some(rusty_labs::Lab::Avatar))
}

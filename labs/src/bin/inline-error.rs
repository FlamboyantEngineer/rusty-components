//! The inline error lab on its own: `cargo run -p rusty-labs --bin inline-error`.

fn main() -> eframe::Result {
    rusty_labs::run_native(Some(rusty_labs::Lab::InlineError))
}

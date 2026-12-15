//! The problem list lab on its own: `cargo run -p rusty-labs --bin problem-list`.

fn main() -> eframe::Result {
    rusty_labs::run_native(Some(rusty_labs::Lab::ProblemList))
}

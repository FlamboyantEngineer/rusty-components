//! The load more lab on its own: `cargo run -p rusty-labs --bin load-more`.

fn main() -> eframe::Result {
    rusty_labs::run_native(Some(rusty_labs::Lab::LoadMore))
}

//! The user identity lab on its own: `cargo run -p rusty-labs --bin user-identity`.

fn main() -> eframe::Result {
    rusty_labs::run_native(Some(rusty_labs::Lab::UserIdentity))
}

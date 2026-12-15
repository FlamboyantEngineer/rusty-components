//! The QR code lab on its own: `cargo run -p rusty-labs --bin qr-code`.

fn main() -> eframe::Result {
    rusty_labs::run_native(Some(rusty_labs::Lab::QrCode))
}

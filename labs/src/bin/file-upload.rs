//! The file upload lab on its own: `cargo run -p rusty-labs --bin file-upload`.

fn main() -> eframe::Result {
    rusty_labs::run_native(Some(rusty_labs::Lab::FileUpload))
}

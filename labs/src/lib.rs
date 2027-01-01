//! Standalone labs for every rusty-components widget (`specs/LABS.md`).
//!
//! Each lab shows one widget in every variant, size and state, under either ui-components
//! stylesheet in light and dark. Run them natively behind a picker with
//! `python3 tools/clean-build.py run -p rusty-labs -- [lab]`. On the web, `tools/build-web.sh`
//! builds the same labs; `?lab=<lab>&theme=dark&flavor=shadcn` picks one, and the address follows
//! what is shown.

mod app;
mod arrange_labs;
mod asset_lab;
mod attribution_lab;
mod canvas_labs;
mod card_labs;
mod character_labs;
mod chart_labs;
mod chat_approval_lab;
mod chat_controller_lab;
mod chat_lab;
mod chat_reply_scroll_lab;
mod chat_seen_lab;
mod chat_voice_lab;
mod code_editor_labs;
mod code_labs;
mod collection_labs;
mod comment_image_labs;
mod conversation_labs;
mod data_view_labs;
mod display_labs;
mod editing_labs;
mod emoji_labs;
mod expression_labs;
mod field_labs;
mod file_labs;
mod form_labs;
mod git_graph_lab;
mod git_graph_samples;
mod glyph_labs;
mod lab_groups;
mod labs;
mod layout_labs;
mod list_labs;
mod measured_list_lab;
mod motion_lab;
mod navigation_labs;
mod number_field_lab;
mod option_labs;
mod overlay_labs;
mod parity;
mod pdf_attachment_host;
mod pdf_labs;
mod people_labs;
mod picker_labs;
mod reference_lab;
mod registry;
mod rich_text_labs;
mod scroll_labs;
mod section;
mod seek_bar_lab;
mod settings_labs;
mod signal_labs;
mod simple_field_labs;
mod text_labs;
mod view_overlay_lab;
mod voice_orb_lab;
#[cfg(target_arch = "wasm32")]
mod web_address;

pub use app::{LabApp, Options};
pub use lab_groups::LabGroup;
pub use registry::Lab;

/// Runs the labs in a native window, opened on the lab named on the command line, with
/// `--theme light|dark` and `--flavor reference|shadcn` read from the command line.
///
/// # Errors
/// When the window or its graphics cannot be created.
#[cfg(not(target_arch = "wasm32"))]
pub fn run_native() -> eframe::Result {
    let options = Options::from_args(std::env::args().skip(1));
    let title = options.title();
    let native = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1100.0, 800.0])
            .with_title(&title),
        ..Default::default()
    };
    eframe::run_native(
        &title,
        native,
        Box::new(move |cc| Ok(Box::new(LabApp::new(&cc.egui_ctx, options)))),
    )
}

/// The web entry point: starts the labs on the page's `#lab-canvas`, reading the lab, theme and
/// flavor from the query string. A page without that canvas, or a browser that cannot start the app
/// on it, reports an error in the console.
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen::prelude::wasm_bindgen(start)]
pub fn start_web() {
    wasm_bindgen_futures::spawn_local(async {
        if let Err(error) = run_web().await {
            wasm_bindgen::throw_val(error);
        }
    });
}

#[cfg(target_arch = "wasm32")]
async fn run_web() -> Result<(), wasm_bindgen::JsValue> {
    use wasm_bindgen::JsCast as _;
    let window = web_sys::window().ok_or("no window")?;
    let search = window.location().search().unwrap_or_default();
    let params = web_sys::UrlSearchParams::new_with_str(&search)?;
    let mut args = Vec::new();
    if let Some(lab) = params.get("lab") {
        args.push(lab);
    }
    for key in ["theme", "flavor", "parity", "outline"] {
        if let Some(value) = params.get(key) {
            args.push(format!("--{key}"));
            args.push(value);
        }
    }
    let options = Options::from_args(args.into_iter());
    let canvas = window
        .document()
        .and_then(|document| document.get_element_by_id("lab-canvas"))
        .and_then(|element| element.dyn_into::<web_sys::HtmlCanvasElement>().ok())
        .ok_or("no canvas with id lab-canvas")?;
    eframe::WebRunner::new()
        .start(
            canvas,
            eframe::WebOptions::default(),
            Box::new(move |cc| Ok(Box::new(LabApp::new(&cc.egui_ctx, options)))),
        )
        .await
}

//! The address and title of the web labs' page, which follow what is shown (RC-LABS-1.2).

use wasm_bindgen::JsValue;

use crate::app::Options;

/// Titles the browser's tab after the lab and puts the lab, theme and flavor into the address in
/// place of the last ones, keeping its other parameters. A page that may not change its address,
/// such as one in a sandbox, keeps it.
pub fn follow(options: &Options) {
    let Some(window) = web_sys::window() else {
        return;
    };
    if let Some(document) = window.document() {
        document.set_title(&options.title());
    }
    let search = window.location().search().unwrap_or_default();
    let (Ok(params), Ok(history)) = (
        web_sys::UrlSearchParams::new_with_str(&search),
        window.history(),
    ) else {
        return;
    };
    for (key, value) in options.address() {
        params.set(key, value);
    }
    let hash = window.location().hash().unwrap_or_default();
    let address = format!("?{}{hash}", String::from(params.to_string()));
    if let Err(error) = history.replace_state_with_url(&JsValue::NULL, "", Some(&address)) {
        web_sys::console::warn_1(&error);
    }
}

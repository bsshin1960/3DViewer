//! 웹 시작점.
use eframe::wasm_bindgen::{self, prelude::*};
#[wasm_bindgen] pub async fn v3d_start(canvas: web_sys::HtmlCanvasElement) -> Result<(), JsValue> { console_error_panic_hook::set_once(); eframe::WebRunner::new().start(canvas, eframe::WebOptions { depth_buffer: 0, ..Default::default() }, Box::new(|cc| Ok(Box::new(crate::app::App::new(cc))))).await }
#[wasm_bindgen] pub fn v3d_test(s: String) { *crate::selftest::NEXT.lock().unwrap() = s; crate::platform::wake() }

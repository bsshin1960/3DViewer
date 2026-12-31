#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
#[cfg(any(target_arch = "wasm32", target_os = "android"))] fn main() {}
#[cfg(not(any(target_arch = "wasm32", target_os = "android")))] fn main() { v3d_app::desktop() }

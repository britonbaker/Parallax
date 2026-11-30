//! WebAssembly entrypoint for the Parallax web GUI.
//!
//! Compiled to `wasm32-unknown-unknown` and bundled into the `parallax` server
//! binary by `./dev/build-gui-assets.sh`.

#[cfg(target_arch = "wasm32")]
use wasm_bindgen::prelude::wasm_bindgen;

/// Boot the Dioxus web runtime on `#main`.
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen(start)]
pub fn start() {
    parallax_gui::launch_web();
}

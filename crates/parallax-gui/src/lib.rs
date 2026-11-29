//! Parallax built-in Dioxus 0.7 fullstack web GUI (ADR 0019).
//!
//! Shares the same Dioxus `rsx!` UI tree between server-side rendering
//! (`server` feature, hosted inside `parallax daemon` via Axum) and the
//! compiled WebAssembly browser client (`web` feature, embedded into the
//! single `parallax` binary).

#![warn(missing_debug_implementations, rust_2018_idioms)]

#[cfg(feature = "web")]
mod client;
#[cfg(feature = "server")]
pub mod server;
pub mod types;
pub mod ui;

#[cfg(feature = "server")]
pub use server::{serve, GuiBackend, GuiState, SnapshotView};

/// Boot the Dioxus browser runtime on `#main`.
#[cfg(feature = "web")]
pub fn launch_web() {
    dioxus_web::launch::launch_cfg(ui::App, dioxus_web::Config::new());
}

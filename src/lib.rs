//! zunder as a library: the binary in main.rs is a thin command line over it, and the
//! benchmarks in benches/ drive the engine directly.

pub mod actions;
pub mod auth;
pub mod changelog_window;
// Linux keeps its history in cliphist; the tests run everywhere
#[cfg(any(not(target_os = "linux"), test))]
#[cfg_attr(target_os = "linux", allow(dead_code))]
pub mod clips;
pub mod config;
pub mod engine;
pub mod history;
pub mod home;
pub mod import;
pub mod ipc;
pub mod item;
pub mod platform;
pub mod providers;
pub mod rank;
pub mod registry;
pub mod settings_window;
pub mod setup;
pub mod store;
pub mod sync;
pub mod theme;
pub mod ui;

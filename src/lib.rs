//! ProxySwitch core library.
//!
//! Keeping the configuration model and the platform integration in a library
//! makes the non-UI parts testable and leaves `main.rs` as a thin launcher.

pub mod app;
pub mod config;
pub mod i18n;
pub mod proxy;
pub mod store;
pub mod ui;
pub mod wifi;

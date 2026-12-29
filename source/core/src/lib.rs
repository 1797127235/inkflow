//! Portable single-threaded input core. No window handles, platform keycodes or UI dependencies.
mod bridge;
pub mod config;
mod pack;
pub use pack::valid_app;
mod rime;
#[path = "../../rime/schemes.rs"]
pub mod schemes;
mod script;
pub mod session;

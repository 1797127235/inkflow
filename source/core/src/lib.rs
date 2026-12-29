//! Portable single-threaded input core. No window handles, platform keycodes or UI dependencies.
mod bridge;
mod events;
pub mod config;
mod pack;
pub use pack::valid_app;
mod rime;
#[cfg(windows)]
pub use rime::with_engine_deadline;
#[path = "../../rime/schemes.rs"]
pub mod schemes;
pub mod session;

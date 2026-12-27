#![cfg_attr(windows, windows_subsystem = "windows")]
#[path = "../settings/mod.rs"]
mod settings;
fn main() -> anyhow::Result<()> {
    settings::run()
}

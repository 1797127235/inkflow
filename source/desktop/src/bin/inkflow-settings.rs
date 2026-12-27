#[path = "../settings/mod.rs"]
mod settings;
fn main() -> anyhow::Result<()> {
    settings::run()
}

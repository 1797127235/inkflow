use serde_json::Value;
use std::sync::LazyLock;

pub const PERSONAL: &str = "inkflow_personal";
pub const BUILTIN_CAPABILITIES: [&str; 2] = ["mixed", "learning"];

pub static SCHEMES: LazyLock<Vec<Value>> =
    LazyLock::new(|| serde_json::from_str(include_str!("schemes.json")).unwrap());

pub fn find(id: &str) -> Option<&'static Value> {
    SCHEMES.iter().find(|s| s["id"] == id)
}

// The builder, deployment catalog and input session use identical Rime IDs.
pub struct Variant {
    pub mixed: bool,
    pub learning: bool,
    pub suffix: &'static str,
}

pub const VARIANTS: [Variant; 4] = [
    Variant { mixed: true, learning: true, suffix: "" },
    Variant { mixed: false, learning: true, suffix: "_zh" },
    Variant { mixed: true, learning: false, suffix: "_ro" },
    Variant { mixed: false, learning: false, suffix: "_zh_ro" },
];

pub fn schema_id(base: &str, mixed: bool, learning: bool) -> Option<String> {
    let variant = VARIANTS.iter().find(|v| v.mixed == mixed && v.learning == learning)?;
    Some(format!("{base}{}", variant.suffix))
}

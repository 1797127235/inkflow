//! Settings file contract shared by Studio and local dictation.
use serde_json::{Value as V, json};
use std::path::PathBuf;

pub fn data_dir() -> Option<PathBuf> {
    #[cfg(windows)]
    return std::env::var_os("LOCALAPPDATA").map(PathBuf::from).filter(|p| p.is_absolute()).map(|p| p.join("InkFlow"));
    #[cfg(not(windows))]
    std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).filter(|p| p.is_absolute())
        .or_else(|| std::env::home_dir().map(|p| p.join(".local/share")))
}
pub const STUDIO: &str = if cfg!(windows) { "studio" } else { "inkflow-studio" };

pub fn valid(spec: &V, name: &str, value: &V) -> bool {
    if name == "voice_device" {
        return value.as_str().is_some_and(|s| {
            s == "auto" || (s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()))
        });
    }
    match spec["type"].as_str() {
        Some("boolean") => value.is_boolean(),
        Some("integer") if spec.get("minimum").is_some() => {
            matches!((value.as_i64(), spec["minimum"].as_i64(), spec["maximum"].as_i64()),
                (Some(n), Some(min), Some(max)) if (min..=max).contains(&n))
        }
        Some("integer" | "string") => spec["enum"].as_array().is_some_and(|a| a.contains(value)),
        _ => false,
    }
}

// Missing keys inherit defaults. A present value must match its wire type
// and the registry, including when only dictation preferences are requested.
pub fn decode(specs: &V, raw: &V, prefix: &str) -> Option<V> {
    if !raw.is_null() && raw.as_object()?.keys().any(|k|
        k.starts_with(prefix) && specs.get(k).is_none()) {
        return None;
    }
    let mut out = json!({});
    for (name, spec) in specs.as_object()? {
        if !name.starts_with(prefix) { continue; }
        let default = &spec["default"];
        let Some(saved) = raw.get(name) else {
            out[name] = default.clone();
            continue;
        };
        let text = saved.as_str()?;
        let value = match default {
            V::Bool(_) if matches!(text, "0" | "1") => json!(text == "1"),
            V::Number(_) => {
                let number = text.parse::<i64>().ok()?;
                if number.to_string() != text { return None; }
                json!(number)
            }
            V::String(_) => saved.clone(),
            _ => return None,
        };
        if !valid(spec, name, &value) { return None; }
        out[name] = value;
    }
    Some(out)
}

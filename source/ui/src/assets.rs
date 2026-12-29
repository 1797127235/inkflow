//! The renderer and Studio share the exact same asset allowlist and transport.
use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::Value;
#[path = "window_spec.rs"]
pub mod windows;
use std::{
    collections::BTreeMap,
    fs,
    io::Read,
    path::{Path, PathBuf},
    rc::Rc,
    time::SystemTime,
};

pub const MAX_BYTES: usize = 8 * 1024 * 1024;
pub const PREFIX: &str = "assets/";
pub const PACKAGE_LIMIT: u64 = 16 * 1024 * 1024;

pub fn safe_name(s: &str) -> bool {
    (1..=48).contains(&s.len())
        && s.bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"_-".contains(&c))
}
pub fn module(s: &str) -> bool {
    s.rsplit_once('.')
        .is_some_and(|(stem, ext)| safe_name(stem) && matches!(ext, "js" | "jsx" | "ts" | "tsx"))
}
pub fn source(name: &str) -> bool {
    module(name) || name.strip_suffix(".wgsl").is_some_and(safe_name)
}
pub const TOTAL_BYTES: usize = 2 * 1024 * 1024;
pub const MANIFEST_BYTES: usize = 64 * 1024;

pub fn read(p: &Path, limit: u64) -> Result<String, String> {
    let m = p.symlink_metadata().map_err(|_| "E_MISSING")?;
    if !m.is_file() || m.len() > limit {
        return Err("E_FILE".into());
    }
    let mut text = String::new();
    fs::File::open(p)
        .map_err(|_| "E_OPEN")?
        .take(limit + 1)
        .read_to_string(&mut text)
        .map_err(|_| "E_UTF8")?;
    if text.len() as u64 > limit {
        return Err("E_SIZE".into());
    }
    Ok(text)
}
fn validate_sources(files: &Value) -> Result<Value, &'static str> {
    let map = files.as_object().ok_or("E_PACKAGE")?;
    let raw = files["manifest.json"]
        .as_str()
        .filter(|s| s.len() <= MANIFEST_BYTES)
        .ok_or("E_MANIFEST")?;
    let manifest: Value = serde_json::from_str(raw).map_err(|_| "E_JSON")?;
    if !manifest["name"]
        .as_str()
        .is_some_and(|s| !s.trim().is_empty() && s.len() <= 96)
    {
        return Err("E_NAME");
    }
    let entry = manifest["entry"]
        .as_str()
        .filter(|v| module(v))
        .ok_or("E_ENTRY")?;
    if !files[entry].as_str().is_some_and(|s| !s.trim().is_empty()) {
        return Err("E_ENTRY");
    }
    if let Some(windows) = manifest.get("windows") {
        windows::parse(windows)?;
    }
    let mut total = 0;
    for (name, value) in map {
        if name.starts_with(PREFIX) || name == "manifest.json" {
            continue;
        }
        if !source(name) {
            return Err("E_MODULE_NAME");
        }
        let text = value.as_str().ok_or("E_FILE")?;
        total += name.len() + text.len();
        if total > TOTAL_BYTES {
            return Err("E_PACKAGE_SIZE");
        }
    }
    Ok(manifest)
}

pub fn sources(files: &Value) -> Result<(Value, Images), &'static str> {
    let manifest = validate_sources(files)?;
    let images = from_files(files, &manifest)?;
    Ok((manifest, images))
}

pub fn directory(dir: &Path, previous: Option<&Images>) -> Result<(Value, Value, Images), String> {
    if !dir.symlink_metadata().is_ok_and(|m| m.is_dir()) {
        return Err("E_THEME_DIR".into());
    }
    let mut files = serde_json::Map::new();
    let mut remaining = TOTAL_BYTES;
    for item in fs::read_dir(dir).map_err(|_| "E_DIR")? {
        let item = item.map_err(|_| "E_DIR")?;
        let name = item.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') || name.ends_with(".d.ts") || !source(&name) {
            continue;
        }
        // Bound disk IO before constructing the snapshot.
        remaining = remaining.checked_sub(name.len()).ok_or("E_PACKAGE_SIZE")?;
        let text = read(&item.path(), remaining as u64)?;
        remaining -= text.len();
        files.insert(name, Value::String(text));
    }
    let raw = read(&dir.join("manifest.json"), MANIFEST_BYTES as u64)?;
    files.insert("manifest.json".into(), Value::String(raw));
    let files = Value::Object(files);
    let manifest = validate_sources(&files)?;
    let images = load(dir, &manifest, previous)?;
    Ok((files, manifest, images))
}

fn names(manifest: &Value) -> Result<Vec<&str>, &'static str> {
    let Some(list) = manifest.get("assets") else {
        return Ok(Vec::new());
    };
    let list = list.as_array().ok_or("E_ASSETS")?;
    let mut seen = std::collections::HashSet::new();
    let mut out: Vec<&str> = Vec::new();
    for item in list {
        let name = item.as_str().ok_or("E_ASSET_NAME")?;
        let stem = name.strip_suffix(".png").ok_or("E_ASSET_NAME")?;
        let lower = stem.to_ascii_lowercase();
        if !(1..=48).contains(&stem.len())
            || !stem
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b))
            || matches!(lower.as_str(), "con" | "prn" | "aux" | "nul")
            || (lower.len() == 4
                && (lower.starts_with("com") || lower.starts_with("lpt"))
                && lower.as_bytes()[3].is_ascii_digit())
            || !seen.insert(lower)
        {
            return Err("E_ASSET_NAME");
        }
        out.push(name);
    }
    Ok(out)
}

#[derive(Clone, PartialEq, Eq)]
pub struct File {
    pub bytes: Rc<[u8]>,
    source: Option<(PathBuf, SystemTime)>,
}

pub type Images = BTreeMap<String, File>;

fn check(bytes: &[u8], remaining: &mut usize) -> Result<(), &'static str> {
    *remaining = remaining.checked_sub(bytes.len()).ok_or("E_ASSET_SIZE")?;
    if !bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Err("E_PNG");
    }
    Ok(())
}

// Watchers can re-read a bundle frequently. Only fetch changed images here.
// Decoding is deferred to the renderer when it actually compiles a new bundle.
pub fn load(
    dir: &Path,
    manifest: &Value,
    previous: Option<&Images>,
) -> Result<Images, &'static str> {
    let names = names(manifest)?;
    let folder = dir.join("assets");
    if !names.is_empty() && !folder.symlink_metadata().is_ok_and(|m| m.is_dir()) {
        return Err("E_ASSET_DIR");
    }
    let mut images = Images::new();
    let mut remaining = MAX_BYTES;
    for name in names {
        let path = folder.join(name);
        let meta = path.symlink_metadata().map_err(|_| "E_ASSET_FILE")?;
        if !meta.is_file() || meta.len() > remaining as u64 {
            return Err("E_ASSET_FILE");
        }
        let source = meta.modified().ok().map(|time| (path.clone(), time));
        let bytes = if let Some(old) = previous.and_then(|m| m.get(name))
            && source.is_some()
            && old.source == source
            && old.bytes.len() as u64 == meta.len()
        {
            old.bytes.clone()
        } else {
            let mut bytes = Vec::new();
            fs::File::open(path)
                .and_then(|f| f.take(remaining as u64 + 1).read_to_end(&mut bytes))
                .map_err(|_| "E_ASSET_FILE")?;
            bytes.into()
        };
        check(&bytes, &mut remaining)?;
        images.insert(name.into(), File { bytes, source });
    }
    Ok(images)
}

// Internal snapshots contain flat "assets/name.png" keys, never raw binary or paths
// resolved by the UI project. Import and export group them under the top-level assets key.
pub fn from_files(files: &Value, manifest: &Value) -> Result<Images, &'static str> {
    let names = names(manifest)?;
    let map = files.as_object().ok_or("E_ASSETS")?;
    if map.keys().filter(|k| k.starts_with(PREFIX)).count() != names.len() {
        return Err("E_ASSETS");
    }
    let mut remaining = MAX_BYTES;
    let mut images = Images::new();
    for name in names {
        let encoded = files[format!("{PREFIX}{name}")]
            .as_str()
            .ok_or("E_ASSET_FILE")?;
        if encoded.len() > remaining.div_ceil(3) * 4 {
            return Err("E_ASSET_SIZE");
        }
        let bytes = STANDARD.decode(encoded).map_err(|_| "E_ASSET_ENCODING")?;
        check(&bytes, &mut remaining)?;
        images.insert(
            name.into(),
            File {
                bytes: bytes.into(),
                source: None,
            },
        );
    }
    Ok(images)
}

pub fn attach(files: &mut Value, assets: &Value) -> Result<(), &'static str> {
    let files = files.as_object_mut().ok_or("E_MODULE_NAME")?;
    if files.keys().any(|k| k.starts_with(PREFIX)) {
        return Err("E_MODULE_NAME");
    }
    if !assets.is_null() {
        for (name, value) in assets.as_object().ok_or("E_ASSETS")? {
            files.insert(format!("{PREFIX}{name}"), value.clone());
        }
    }
    Ok(())
}

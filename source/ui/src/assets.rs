//! The renderer and Studio share the exact same asset allowlist and transport.
use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::Value;
use std::{
    collections::BTreeMap,
    fs,
    io::Read,
    path::{Path, PathBuf},
    rc::Rc,
    time::SystemTime,
};

pub const MAX_FILES: usize = 32;
const MAX_BYTES: usize = 512 * 1024;
pub const PREFIX: &str = "assets/";
pub const PACKAGE_LIMIT: u64 = 2_000_000;

fn names(manifest: &Value) -> Result<Vec<&str>, &'static str> {
    let Some(list) = manifest.get("assets") else {
        return Ok(Vec::new());
    };
    let list = list
        .as_array()
        .filter(|a| a.len() <= MAX_FILES)
        .ok_or("E_ASSETS")?;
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
            || out.iter().any(|prev| prev.eq_ignore_ascii_case(name))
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
// resolved from TSX. Import and export group them under the top-level assets key.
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

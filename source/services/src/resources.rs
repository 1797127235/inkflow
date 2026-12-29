//! Immutable objects shared across projects. Archive entries are never extracted as paths.
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    fs, io,
    path::{Path, PathBuf},
};
pub fn digest_id(s: &str) -> bool {
    s.len() == 64
        && s.bytes()
            .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
}
pub fn digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
pub fn locate(home: &Path, entry: &Value) -> Result<PathBuf, &'static str> {
    let id = entry["sha256"]
        .as_str()
        .filter(|v| digest_id(v))
        .ok_or("invalid_resource")?;
    let path = home.join("objects").join(id);
    let m = path.symlink_metadata().map_err(|_| "resource_missing")?;
    if !m.is_file() || entry["size"].as_u64() != Some(m.len()) {
        return Err("resource_size");
    }
    Ok(path)
}
pub fn verify(home: &Path, entry: &Value) -> Result<PathBuf, &'static str> {
    let path = locate(home, entry)?;
    verify_file(&path, entry)?;
    Ok(path)
}
pub(crate) fn verify_file(path: &Path, entry: &Value) -> Result<(), &'static str> {
    let mut file = fs::File::open(path).map_err(|_| "resource_missing")?;
    let mut hash = Sha256::new();
    io::copy(&mut file, &mut hash).map_err(|_| "resource_read")?;
    if entry["sha256"] != format!("{:x}", hash.finalize()) {
        return Err("resource_integrity");
    }
    Ok(())
}
pub fn read(home: &Path, entry: &Value, limit: u64) -> Result<Vec<u8>, &'static str> {
    let path = locate(home, entry)?;
    if entry["size"].as_u64().unwrap() > limit {
        return Err("resource_limit");
    }
    let bytes = fs::read(path).map_err(|_| "resource_read")?;
    if entry["sha256"] != digest(&bytes) {
        return Err("resource_integrity");
    }
    Ok(bytes)
}
pub fn home(work: &Path) -> PathBuf {
    work.with_file_name(if cfg!(windows) {
        "studio"
    } else {
        "inkflow-studio"
    })
}

/// Keep the Rune bundle format unchanged. Only plugin projects understand
/// content-addressed sources, and Studio and the panel resolve them identically.
pub fn view(home: &Path, source: &Value, slot: &str) -> Result<Value, &'static str> {
    use base64::{Engine, engine::general_purpose::STANDARD};
    let mut view = source["views"][slot].clone();
    for (_, item) in view["assets"].as_object_mut().into_iter().flatten() {
        if let Some(name) = item.as_str().and_then(|v| v.strip_prefix("resource:")) {
            let data = read(home, &source["resources"][name], 8 << 20)?;
            *item = Value::String(STANDARD.encode(data));
        }
    }
    Ok(view)
}

/// Reuse the service client's TLS/redirect policy. The caller verifies the
/// expected digest before publishing the temporary file into the object store.
pub fn fetch(url: &str, size: u64, out: &mut fs::File) -> Result<(), &'static str> {
    use std::{io::Write, time::Duration};
    let url = reqwest::Url::parse(url).map_err(|_| "invalid_url")?;
    if url.scheme() != "https" || !url.username().is_empty() || url.password().is_some() {
        return Err("invalid_url");
    }
    let client = super::CLIENT.as_ref().ok_or("http_unavailable")?;
    super::POOL
        .as_ref()
        .ok_or("runtime_unavailable")?
        .block_on(async {
            let mut res = client
                .get(url)
                .timeout(Duration::from_secs(300))
                .send()
                .await
                .map_err(|_| "resource_download")?;
            if !res.status().is_success() {
                return Err("resource_status");
            }
            let mut left = size;
            while let Some(data) = res.chunk().await.map_err(|_| "resource_download")? {
                left = left.checked_sub(data.len() as u64).ok_or("resource_size")?;
                out.write_all(&data).map_err(|_| "resource_write")?;
            }
            if left != 0 {
                return Err("resource_size");
            }
            Ok(())
        })
}

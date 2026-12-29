// The catalog is immutable during an event. User options and application
// bindings never become part of the exported source.
use serde_json::{Value as V, json};
use std::path::Path;
#[path = "definition.rs"]
mod definition;
pub use definition::*;
pub const CATALOG: &str = "runtime.conf";
pub const EVENTS: &[&str] = &[
    "key.handled",
    "mode.changed",
    "input.committed",
    "focus.changed",
    "composition.changed",
    "candidates.changed",
];
pub const EXAMPLES: &[(&str, &str)] = include!(concat!(env!("OUT_DIR"), "/examples.rs"));
pub fn defaults() -> V {
    let mut b: V =
        serde_json::from_str(include_str!(concat!(env!("OUT_DIR"), "/stock.json"))).unwrap();
    b["items"] = json!({});
    b
}

// The persisted directory only names immutable objects. Keep the same directory
// for publication, undo and export. Workers carry only the dispatch metadata.
fn object(home: &Path, reference: &V) -> Result<V, String> {
    let bytes = crate::resources::read(home, reference, PROJECT_LIMIT)?;
    serde_json::from_slice(&bytes).map_err(|_| "invalid_project".into())
}

pub fn source(home: &Path, row: &V) -> Result<V, String> {
    let p = object(home, &row["$object"]["source"])?;
    if p["id"] != row["id"] {
        return Err("invalid_project".into());
    }
    Ok(p)
}

pub fn view_assets(home: &Path, row: &V, slot: &str) -> Result<V, String> {
    match row["$object"]["assets"].get(slot) {
        Some(r) => object(home, r),
        None => Ok(V::Null),
    }
}

pub fn complete(home: &Path, row: &V) -> Result<V, String> {
    let mut p = source(home, row)?;
    for (slot, r) in row["$object"]["assets"]
        .as_object()
        .ok_or("invalid_assets")?
    {
        p["views"][slot]
            .as_object_mut()
            .ok_or("invalid_view")?
            .insert("assets".into(), object(home, r)?);
    }
    Ok(p)
}

pub fn summarize(mut row: V, entry: V) -> Result<V, String> {
    let mut views = row
        .as_object_mut()
        .ok_or("invalid_project")?
        .remove("views");
    let logic = digest_json(&row);
    row.as_object_mut().unwrap().remove("files");
    row["$logic"] = logic.into();
    if let Some(ref mut views) = views {
        for (slot, v) in views.as_object_mut().ok_or("invalid_view")? {
            let scripts = v
                .as_object_mut()
                .ok_or("invalid_view")?
                .remove("files")
                .ok_or("invalid_files")?;
            let shaders: std::collections::BTreeMap<_, _> = scripts
                .as_object()
                .ok_or("invalid_files")?
                .iter()
                .filter(|(name, _)| name.ends_with(".wgsl"))
                .collect();
            *v = json!({"scripts":digest_json(&scripts), "manifest":digest_json(v),
                "shaders":digest_json(&json!(shaders)), "assets":entry["assets"][slot]});
        }
        row["views"] = views.take();
    }
    row["$object"] = entry;
    Ok(row)
}

// A cache miss costs one source read, never an asset read. One replaceable
// record per ID bounds hot edits. This cache is not the source of executable code.
pub fn metadata(home: &Path, id: &str, entry: V) -> Result<V, String> {
    use std::{fs, io::Write};
    if !valid_id(id) || !entry["assets"].is_object() {
        return Err("invalid_catalog".into());
    }
    let dir = home.join("cache");
    let path = dir.join(format!("plugin-{id}.json"));
    let cached = || -> Option<V> {
        let stat = path.symlink_metadata().ok()?;
        if !stat.is_file() || stat.len() > PROJECT_LIMIT {
            return None;
        }
        let bytes = fs::read(&path).ok()?;
        let (sum, data) = bytes.split_at_checked(64)?;
        if crate::resources::digest(data).as_bytes() != sum {
            return None;
        }
        let row: V = serde_json::from_slice(data).ok()?;
        (row["id"] == id && row["$object"] == entry).then_some(row)
    };
    if let Some(row) = cached() {
        return Ok(row);
    }
    let row = object(home, &entry["source"])?;
    if row["id"] != id {
        return Err("invalid_project".into());
    }
    let row = summarize(row, entry)?;
    if let Ok(bytes) = serde_json::to_vec(&row)
        && fs::create_dir_all(&dir).is_ok()
        && let Ok(mut tmp) = tempfile::NamedTempFile::new_in(&dir)
        && tmp
            .write_all(crate::resources::digest(&bytes).as_bytes())
            .is_ok()
        && tmp.write_all(&bytes).is_ok()
    {
        let _ = tmp.persist(path);
    }
    Ok(row)
}

pub fn directory(home: &Path, mut index: V) -> Result<V, String> {
    for k in ["items", "enabled", "options", "keys", "bindings"] {
        if !index[k].is_object() {
            return Err(format!("invalid_catalog {k}"));
        }
    }
    for group in ["options", "keys", "bindings"] {
        if !index[group].as_object().unwrap().values().all(V::is_object) {
            return Err(format!("invalid_catalog {group}"));
        }
    }
    for (id, entry) in index["items"].as_object_mut().unwrap() {
        *entry = metadata(home, id, entry.take())?;
    }
    Ok(index)
}

pub fn references(book: &V) -> V {
    let mut index = json!({});
    for (name, value) in book.as_object().unwrap() {
        if name != "items" {
            index[name] = value.clone();
        }
    }
    index["items"] = book["items"]
        .as_object()
        .unwrap()
        .iter()
        .map(|(id, p)| (id.clone(), p["$object"].clone()))
        .collect();
    index
}

pub fn index(home: &Path, revision: Option<&str>) -> Result<Option<V>, String> {
    let path = home.join(CATALOG);
    let metadata = match path.symlink_metadata() {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return if revision.is_some() {
                Err("stale_target".into())
            } else {
                Ok(None)
            };
        }
        Err(_) => return Err("catalog_read".into()),
        Ok(m) => m,
    };
    if !metadata.is_file() || metadata.len() > PROJECT_LIMIT {
        return Err("invalid_catalog".into());
    }
    let snapshot = std::fs::read_to_string(path).map_err(|_| "catalog_read")?;
    let (header, body) = snapshot.split_once('\n').ok_or("invalid_catalog")?;
    let actual = header.strip_prefix("revision=").ok_or("invalid_catalog")?;
    if revision.is_some_and(|expected| expected != actual) {
        return Err("stale_target".into());
    }
    if actual != crate::resources::digest(body.as_bytes()) {
        return Err("invalid_catalog".into());
    }
    let entry: V = body
        .strip_suffix("\ncomplete=1\n")
        .and_then(|s| s.lines().next()?.strip_prefix("catalog="))
        .and_then(|s| serde_json::from_str(s).ok())
        .ok_or("invalid_catalog")?;
    let bytes = crate::resources::read(home, &entry, PROJECT_LIMIT).map_err(str::to_owned)?;
    serde_json::from_slice(&bytes)
        .map(Some)
        .map_err(|_| "invalid_catalog".into())
}
pub fn load_revision(home: &Path, revision: Option<&str>) -> Result<V, String> {
    directory(home, index(home, revision)?.ok_or("catalog_missing")?)
}
pub fn read(home: &Path) -> Option<V> {
    load_revision(home, None).ok()
}

pub fn settings(book: &V, id: &str) -> V {
    let source = &book["items"][id];
    let mut values = source.get("settings").cloned().unwrap_or(json!({}));
    for (k, spec) in source["options"].as_object().into_iter().flatten() {
        values[k] = book["options"][id]
            .get(k)
            .or_else(|| source["settings"].get(k))
            .unwrap_or(&spec["default"])
            .clone();
    }
    values
}
pub fn view_id(source: &V, name: &str) -> String {
    view_key(&source["$object"], name)
}
pub fn view_key(entry: &V, name: &str) -> String {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut h = DefaultHasher::new();
    entry.hash(&mut h);
    name.hash(&mut h);
    format!("plugin-{:016x}", h.finish())
}
pub fn jobs(p: &V) -> Option<V> {
    let mut scripts = json!({});
    for (k, file) in p["jobs"].as_object().into_iter().flatten() {
        let code = p["files"][file.as_str()?].as_str()?;
        scripts[k] = if p["workers"].is_object() {
            json!(format!("{}\n{code}", include_str!("native.js")))
        } else {
            json!(code)
        };
    }
    Some(
        json!({"owner":p["id"],"workers":p["workers"],"resources":p["resources"],"services":p.get("services").cloned().unwrap_or(json!({})),"scripts":scripts}),
    )
}

// A resident handler can be driven exclusively by other plugins.
pub fn observes(p: &V) -> bool {
    p["events"].as_array().is_some_and(|a| !a.is_empty())
        || ["listen", "commands"]
            .iter()
            .any(|&k| p["channels"][k].as_array().is_some_and(|a| !a.is_empty()))
}

pub fn has_subscribers(book: &V) -> bool {
    book["items"].as_object().is_some_and(|items| {
        items.iter().any(|(id, p)| {
            (observes(p) || p["channels"].is_object())
                && (book["enabled"][id] == true
                    || book["bindings"]
                        .as_object()
                        .is_some_and(|apps| apps.values().any(|a| a[id] == true)))
        })
    })
}

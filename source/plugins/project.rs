#![allow(dead_code)]
// The catalog is immutable during an event. User options and application
// bindings never become part of the exported source.
use serde_json::{Value as V, json};
use std::path::Path;
pub const CATALOG: &str = "extensions.json";
pub const EVENTS: &[&str] = &[
    "key.handled",
    "mode.changed",
    "input.committed",
    "focus.changed",
    "composition.changed",
    "candidates.changed",
];
pub fn stock() -> V {
    let mut dict: V =
        serde_json::from_str(include_str!("../../plugins/dictation/project.json")).unwrap();
    dict["options"] =
        serde_json::from_str(include_str!("../../plugins/dictation/options.json")).unwrap();
    dict["settings"] =
        serde_json::from_str(include_str!("../../plugins/dictation/settings.json")).unwrap();
    dict["files"] = json!({"main.ts":include_str!("../../plugins/dictation/main.ts"),"local.ts":include_str!("../../plugins/dictation/local.ts"),"recognize.ts":include_str!("../../plugins/dictation/recognize.ts")});
    dict["views"]["task"]["files"] =
        json!({"view.tsx":include_str!("../../plugins/dictation/view.tsx")});
    let mut sounds: V =
        serde_json::from_str(include_str!("../../plugins/sounds/project.json")).unwrap();
    sounds["files"] = json!({"main.ts":include_str!("../../plugins/sounds/main.ts")});
    let mut pet: V = serde_json::from_str(include_str!("../../plugins/pet/project.json")).unwrap();
    pet["files"] = json!({"main.ts":include_str!("../../plugins/pet/main.ts")});
    pet["views"]["window"]["files"] = json!({"cat.tsx":include_str!("../../plugins/pet/cat.tsx")});
    json!({"items":{"dictation":dict,"sounds":sounds,"pet":pet},"enabled":{"dictation":true,"sounds":false,"pet":false},"options":{},"keys":{},"bindings":{}})
}
pub fn read(home: &Path) -> Option<V> {
    let path = home.join(CATALOG);
    if !path.try_exists().ok()? {
        return Some(stock());
    }
    let meta = path.symlink_metadata().ok()?;
    if !meta.is_file() || meta.len() > 4_800_000 {
        return None;
    }
    let book: V = serde_json::from_slice(&std::fs::read(path).ok()?).ok()?;
    for k in ["items", "enabled", "options", "keys", "bindings"] {
        book[k].as_object()?;
    }
    for (id, p) in book["items"].as_object()? {
        if !valid_id(id) || p["id"] != id.as_str() {
            return None;
        }
    }
    Some(book)
}
pub fn enabled(book: &V, id: &str, app: &str) -> bool {
    book["bindings"][app][id]
        .as_bool()
        .unwrap_or(book["enabled"][id] == true)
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
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut h = DefaultHasher::new();
    source.hash(&mut h);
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

pub fn valid_id(id: &str) -> bool {
    (1..=48).contains(&id.len())
        && id
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_')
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

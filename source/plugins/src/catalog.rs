//! Pure publication rules shared by the Store and worker processes.
use crate::project::{enabled, valid_id};
use serde_json::Value as V;
use sha2::{Digest, Sha256};
use std::collections::HashSet;

pub fn version(source: &V) -> String {
    format!("{:x}", Sha256::digest(serde_json::to_vec(source).unwrap()))
}
// A view revision cannot invalidate a service contract or interrupt a recording.
pub fn logic(source: &V) -> V {
    let mut v = source.clone();
    if let Some(fields) = v.as_object_mut() {
        fields.remove("views");
    }
    v
}

pub fn provider<'a>(book: &'a V, link: &V, app: &str) -> Result<(&'a V, String), &'static str> {
    let id = link["plugin"].as_str().ok_or("invalid_import")?;
    let item = book["items"].get(id).ok_or("dependency_missing")?;
    if !enabled(book, id, app) {
        return Err("dependency_disabled");
    }
    if link["version"] != version(&logic(item)) {
        return Err("dependency_version");
    }
    let export = link["export"].as_str().ok_or("invalid_import")?;
    let job = item["exports"][export].as_str().ok_or("export_missing")?;
    Ok((item, job.into()))
}
pub fn changed(before: &V, after: &V, id: &str, app: &str) -> bool {
    let old = &before["items"][id];
    if !enabled(after, id, app)
        || logic(old) != logic(&after["items"][id])
        || before["options"][id] != after["options"][id]
        || before["keys"][id] != after["keys"][id]
    {
        return true;
    }
    old["imports"]
        .as_object()
        .into_iter()
        .flatten()
        .any(|(_, link)| provider(before, link, app).is_ok() != provider(after, link, app).is_ok())
}
pub fn validate(book: &V) -> Result<(), String> {
    let items = book["items"].as_object().ok_or("invalid_catalog")?;
    let mut edges = std::collections::HashMap::new();
    for (caller, p) in items {
        validate_channels(p).map_err(|reason| format!("{reason} {caller}"))?;
        let mut targets = Vec::new();
        for (name, job) in p["exports"].as_object().into_iter().flatten() {
            if !valid_id(name) || !job.as_str().is_some_and(|k| p["jobs"][k].is_string()) {
                return Err(format!("invalid_export {caller}.{name}"));
            }
        }
        for (alias, link) in p["imports"].as_object().into_iter().flatten() {
            let target = link["plugin"].as_str().unwrap_or_default();
            if !valid_id(alias)
                || !valid_id(target)
                || !link["export"].as_str().is_some_and(valid_id)
                || !link["version"]
                    .as_str()
                    .is_some_and(crate::resources::digest_id)
                || link.get("optional").is_some_and(|v| !v.is_boolean())
                || p["jobs"].get(alias).is_some()
            {
                return Err(format!("invalid_import {caller}.{alias}"));
            }
            if items.contains_key(target) {
                targets.push(target);
            }
            if link["optional"] == true {
                continue;
            }
            let dep = &book["items"][target];
            if dep.is_null() {
                return Err(format!("dependency_missing {caller}.{alias} -> {target}"));
            }
            if !dep["exports"][link["export"].as_str().unwrap()].is_string() {
                return Err(format!("export_missing {caller}.{alias} -> {target}"));
            }
            for app in std::iter::once("").chain(
                book["bindings"]
                    .as_object()
                    .unwrap()
                    .keys()
                    .map(String::as_str),
            ) {
                if enabled(book, caller, app) {
                    provider(book, link, app)
                        .map_err(|e| format!("{e} {caller}.{alias} -> {target} ({app})"))?;
                }
            }
        }
        edges.insert(caller.as_str(), targets);
    }
    // Non-recursive cycle detection keeps deep graphs off the stack.
    let mut resolved = HashSet::new();
    while !edges.is_empty() {
        let n = edges.len();
        edges.retain(|id, targets| {
            if targets.iter().all(|k| resolved.contains(k)) {
                resolved.insert(*id);
                false
            } else {
                true
            }
        });
        if n == edges.len() {
            return Err(format!(
                "dependency_cycle {:?}",
                edges.keys().collect::<Vec<_>>()
            ));
        }
    }
    Ok(())
}

// Channels are optional live links. Unlike imported jobs they do not pin the
// other plugin's code or prevent either side from being installed on its own.
pub fn validate_channels(p: &V) -> Result<(), &'static str> {
    for (_, a) in p["actions"].as_object().into_iter().flatten() {
        if a.get("callable").is_some_and(|v| !v.is_boolean()) {
            return Err("invalid_callable");
        }
    }
    let Some(channels) = p.get("channels") else {
        return Ok(());
    };
    for (key, values) in channels.as_object().ok_or("invalid_channels")? {
        let list = values
            .as_array()
            .filter(|l| l.len() <= 128)
            .ok_or("invalid_channels")?;
        if !matches!(key.as_str(), "events" | "states" | "commands" | "listen") {
            return Err("invalid_channels");
        }
        let mut unique = HashSet::new();
        for v in list {
            if !unique.insert(v) {
                return Err("duplicate_channel");
            }
            if key == "listen" {
                if !v.as_object().is_some_and(|o| o.len() == 2)
                    || !v["plugin"].as_str().is_some_and(valid_id)
                    || !["event", "state"]
                        .iter()
                        .any(|k| v[*k].as_str().is_some_and(valid_id))
                {
                    return Err("invalid_subscription");
                }
            } else if !v.as_str().is_some_and(valid_id)
                || (key == "commands" && p["actions"].get(v.as_str().unwrap()).is_some())
            {
                return Err("invalid_channel_name");
            }
        }
    }
    Ok(())
}

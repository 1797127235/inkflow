//! Only explicit scene, phrase and pack definitions are shared. Learned words
//! and remembered languages stay in the engine and Fcitx respectively.
use super::*;
use std::collections::HashSet;

pub const GROUPS: [&str; 3] = ["scenes", "packs", "phrases"];
pub const FLAGS: [&str; 6] = [
    "chinese", "correct", "paired", "mixed", "inline", "learning",
];

// Input has already been normalized by lexicon::vocabulary.
pub fn phrase_map(text: &str) -> V {
    let mut entries = json!({});
    for (key, value) in text.lines().filter_map(|line| line.split_once(' ')) {
        entries[key] = json!(value);
    }
    entries
}

pub fn words(v: &V) -> String {
    v.as_object()
        .unwrap()
        .iter()
        .map(|(key, value)| format!("{key} {}\n", value.as_str().unwrap_or_default()))
        .collect()
}
pub fn pairs(rows: &[V]) -> V {
    let mut seen = HashSet::new();
    let mut items = Vec::new();
    for r in rows {
        let key = r["key"]
            .as_str()
            .unwrap_or("")
            .to_lowercase()
            .replace([' ', '\''], "");
        let val = r["value"].as_str().unwrap_or("").trim();
        if valid_entry(&key, val) && seen.insert((key.clone(), val)) {
            items.push(json!([key, val]));
        }
    }
    V::Array(items)
}
fn valid_entry(key: &str, val: &str) -> bool {
    (1..=64).contains(&key.len())
        && key.bytes().all(|b| b.is_ascii_lowercase())
        && !val.is_empty()
        && val.len() <= 160
        && !val.chars().any(char::is_control)
        && val.trim() == val
}
fn valid_name(name: &str) -> bool {
    (1..=48).contains(&name.len())
        && name
            .chars()
            .all(|c| c.is_alphanumeric() || "_-".contains(c))
}
fn fields(v: &V, allowed: &[&str]) -> Result<()> {
    ensure!(
        v.as_object()
            .is_some_and(|obj| obj.keys().all(|k| allowed.contains(&k.as_str()))),
        "存在无效字段"
    );
    Ok(())
}
fn list<'a>(v: &'a V, k: &str) -> Result<&'a [V]> {
    if v.get(k).is_none() {
        return Ok(&[]);
    }
    Ok(v[k].as_array().context("需要列表")?)
}
pub fn validate(p: &V) -> Result<()> {
    let packs = p["packs"].as_object().context("词库格式无效")?;
    ensure!(
        packs.len() <= 32 && dump(&p["packs"]).len() <= 900_000,
        "最多 32 个词库，总大小超限"
    );
    let mut count = 0;
    for (name, pack) in packs {
        ensure!(
            valid_name(name),
            "词库名仅支持汉字、字母、数字、短横线和下划线，最多 48 字节"
        );
        fields(pack, &["entries", "enabled"])?;
        ensure!(pack["enabled"].is_boolean(), "请指定词库开关");
        let entries = list(pack, "entries")?;
        ensure!(!entries.is_empty(), "词库不能为空");
        count += entries.len();
        ensure!(count <= 10000, "所有独立词库合计最多 10000 条");
        let mut unique = HashSet::new();
        for e in entries {
            let k = e[0].as_str().unwrap_or("");
            let v = e[1].as_str().unwrap_or("");
            ensure!(
                e.as_array().is_some_and(|a| a.len() == 2)
                    && valid_entry(k, v)
                    && unique.insert((k, v)),
                "无效或重复词条，使用小写全拼或英文编码"
            );
        }
    }
    let mut manual = false;
    let mut apps = HashSet::new();
    let scenes = p["scenes"].as_object().context("场景格式无效")?;
    ensure!(scenes.len() <= 24, "最多 24 个场景");
    for (name, s) in scenes {
        ensure!(
            valid_name(name),
            "场景名仅支持汉字、字母、数字、短横线和下划线，最多 48 字节"
        );
        fields(
            s,
            &["apps", "manual", "language", "theme", "settings", "packs"],
        )?;
        if let Some(v) = s.get("language") {
            ensure!(
                matches!(v.as_str(), Some("default" | "zh" | "en" | "remember")),
                "无效的语言"
            );
        }
        if let Some(v) = s.get("theme") {
            ensure!(v.as_str().is_some_and(themes::id), "无效主题");
        }
        if let Some(v) = s.get("manual") {
            ensure!(v.is_boolean(), "无效手动开关");
        }
        if s["manual"] == true {
            ensure!(!manual, "只能手动启用一个场景");
            manual = true;
        }
        if let Some(v) = s.get("settings") {
            fields(v, &FLAGS)?;
            for (k, val) in v.as_object().unwrap() {
                ensure!(
                    valid(k, val) && (k != "learning" || val == false),
                    "学习仅可跟随全局或暂停"
                );
            }
        }
        for app in list(s, "apps")? {
            let id = app.as_str().context("无效应用标识")?;
            ensure!(
                valid_app(id) && apps.insert(id) && apps.len() <= 512,
                "应用标识无效、重复或已绑定其他场景"
            );
        }
        let mut refs = HashSet::new();
        for value in list(s, "packs")? {
            let key = value.as_str().context("无效词库名")?;
            ensure!(
                refs.insert(key) && packs.contains_key(key),
                "词库不存在、重复或仍有场景引用"
            );
        }
    }
    for (k, v) in p["phrases"].as_object().context("短语格式无效")? {
        ensure!(
            valid_entry(k, v.as_str().unwrap_or("")) && k.len() <= 32,
            "无效的短语编码或内容"
        );
    }
    lexicon::vocabulary(&words(&p["phrases"]))?;
    Ok(())
}

impl Store {
    pub(super) fn collections(&self, p: &mut V) {
        for g in ["scenes", "packs"] {
            let val = self.load(&format!("{g}.json"));
            if val.is_object() {
                p[g] = val;
            }
        }
        p["phrases"] = phrase_map(&self.vocabulary());
    }
    pub(super) fn normalize_pack(&self, v: &V) -> Result<V> {
        if let Some(src) = v.get("source") {
            fields(v, &["source", "enabled"])?;
            let (_, file) = lexicon::PACKS
                .iter()
                .find(|(_, id)| src == *id)
                .context("未知内置词库")?;
            let path = self
                .active_root()
                .join(format!("app/dictionaries/{file}.tsv"));
            let (rows, _) = lexicon::import(&path, &[])?;
            Ok(json!({"enabled":v["enabled"],"entries":pairs(&rows)}))
        } else {
            Ok(v.clone())
        }
    }
}

pub fn describe(out: &mut V, data: &V, perm: &V, export: bool) {
    for k in GROUPS {
        if perm[k] != true {
            continue;
        }
        if !export || !empty(&data[k]) {
            out[k] = data[k].clone();
        }
        if !export {
            out["schema"][k] = REG["collections"][k].clone();
        }
    }
}
// Publish only the compact program-to-scene map to the Fcitx event loop.
// The Rust engine owns the phrase tables. Never place word contents here.
pub fn bindings(p: &V) -> String {
    let mut out = String::new();
    for (name, s) in p["scenes"].as_object().unwrap() {
        if s["manual"] == true {
            out += &format!("manual={name}\n");
        }
        for app in s["apps"].as_array().into_iter().flatten() {
            out += &format!("scene.{}={name}\n", app.as_str().unwrap());
        }
        for k in ["language", "theme"] {
            if let Some(v) = s[k].as_str() {
                out += &format!("{k}.{name}={v}\n");
            }
        }
        if let Some(v) = s["settings"]["paired"].as_bool() {
            out += &format!("paired.{name}={}\n", u8::from(v));
        }
    }
    out
}

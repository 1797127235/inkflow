//! Shared, non-UI configuration engine. Only explicit user preferences enter MCP.
use anyhow::{Context, Result, bail, ensure};
use serde_json::{Value as V, json};
use std::{
    env,
    fs::{self, File},
    io::Write,
    path::{Path, PathBuf},
    sync::LazyLock,
    time::{SystemTime, UNIX_EPOCH},
};
use tempfile::NamedTempFile;
pub mod collections;
#[cfg_attr(windows, path = "../../windows/desktop/health.rs")]
pub mod health;
pub mod lexicon;
pub mod locale;
#[path = "../../ui/src/assets.rs"]
pub mod assets;
pub mod themes;
#[cfg(windows)]
#[path = "../../windows/desktop/mod.rs"]
mod windows;

pub const IDENT: &str = "InkFlow 0.18";
pub const POLICIES: [&str; 8] = [
    "default",
    "zh",
    "en",
    "remember",
    "native",
    "zh-native",
    "en-native",
    "remember-native",
];
pub const SCOPES: [&str; 9] = [
    "themes",
    "settings",
    "shortcuts",
    "applications",
    "privacy",
    "diagnostics",
    "scenes",
    "packs",
    "phrases",
];
pub const GROUPS: [&str; 6] = [
    "settings",
    "shortcuts",
    "applications",
    "scenes",
    "packs",
    "phrases",
];
pub static REG: LazyLock<V> = LazyLock::new(|| {
    let reg: V = serde_json::from_str(include_str!("registry.json")).unwrap();
    #[cfg(windows)]
    let reg = {
        let mut r = reg;
        r["settings"]["personal"]["default"] = json!(false);
        windows::omit_unsupported(&mut r);
        r
    };
    reg
});
pub static DEFAULT: LazyLock<V> = LazyLock::new(|| {
    let mut d =
        json!({"settings":{},"shortcuts":{},"applications":{},"scenes":{},"packs":{},"phrases":{}});
    for (k, s) in REG["settings"].as_object().unwrap() {
        d["settings"][k] = s["default"].clone();
    }
    for line in include_str!("../../../app/shortcuts.conf").lines() {
        if let Some((k, v)) = line.split_once('=') {
            #[cfg(windows)]
            if REG["shortcuts"].get(k).is_none() && k != "pending" {
                continue;
            }
            d["shortcuts"][k] = json!(v);
        }
    }
    #[cfg(windows)]
    {
        d["shortcuts"]["switch"] = json!("Control+space");
    }
    d
});
pub fn timestamp() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos()
}
pub fn read(path: &Path, limit: u64) -> Result<String> {
    let meta = path.symlink_metadata()?;
    ensure!(meta.is_file() && meta.len() <= limit, "文件无效或过大");
    Ok(fs::read_to_string(path)?)
}
pub fn put(path: &Path, data: impl AsRef<[u8]>) -> Result<()> {
    let parent = path.parent().context("无效路径")?;
    fs::create_dir_all(parent)?;
    let mut file = NamedTempFile::new_in(parent)?;
    file.write_all(data.as_ref())?;
    file.persist(path)?;
    Ok(())
}
pub fn dump(v: &V) -> String {
    serde_json::to_string_pretty(v).unwrap() + "\n"
}
fn encode(v: &V) -> String {
    match v {
        V::Bool(b) => u8::from(*b).to_string(),
        V::String(s) => s.clone(),
        _ => v.to_string(),
    }
}
pub fn sound_defaults() -> V {
    DEFAULT["settings"]
        .as_object()
        .unwrap()
        .iter()
        .filter(|(k, _)| k.starts_with("sound_"))
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect()
}
pub fn sound_config(settings: &V) -> inkflow_sound::Config {
    let mut config = inkflow_sound::Config::default();
    for (name, value) in settings.as_object().unwrap() {
        if name.starts_with("sound_") {
            config.set(name, &encode(value));
        }
    }
    config
}
fn valid(name: &str, value: &V) -> bool {
    let spec = &REG["settings"][name];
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
pub fn valid_app(name: &str) -> bool {
    (1..=128).contains(&name.len())
        && name
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || b"._-".contains(&c))
}
fn normalize(s: &mut V) {
    if s["personal"] == false {
        s["learning"] = json!(false);
    }
    if s["learning"] == false {
        s["context"] = json!(false);
    }
}
fn wire(values: &V) -> V {
    values
        .as_object()
        .unwrap()
        .iter()
        .map(|(k, v)| (k.clone(), json!(encode(v))))
        .collect()
}
pub fn decode(raw: &V) -> V {
    let mut out = DEFAULT["settings"].clone();
    for (k, slot) in out.as_object_mut().unwrap() {
        let Some(v) = raw[k].as_str() else { continue };
        let val = match &*slot {
            V::Bool(_) if matches!(v, "0" | "1") => json!(v == "1"),
            V::Number(_) => json!(v.parse::<i64>().ok()),
            _ => json!(v),
        };
        if valid(k, &val) {
            *slot = val;
        }
    }
    normalize(&mut out);
    out
}

#[cfg(not(windows))]
#[link(name = "xkbcommon")]
unsafe extern "C" {
    fn xkb_keysym_from_name(name: *const std::ffi::c_char, flags: u32) -> u32;
}
fn key_shape(s: &str) -> bool {
    s.len() <= 96
        && s.bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"_+,".contains(&c))
}
pub fn validate_keys(keys: &V) -> Result<()> {
    let mut seen = std::collections::HashMap::new();
    ensure!(
        keys.as_object().map(|m| m.len()) == DEFAULT["shortcuts"].as_object().map(|m| m.len()),
        "快捷键不完整"
    );
    for action in DEFAULT["shortcuts"].as_object().unwrap().keys() {
        let value = keys[action].as_str().context("快捷键不完整")?;
        ensure!(key_shape(value), "快捷键格式错误");
        if action == "pending" {
            ensure!(
                matches!(value, "raw" | "finish" | "cancel"),
                "切换时处理方式无效"
            );
            continue;
        }
        if value.is_empty() {
            continue;
        }
        for chord in value.split(',') {
            let mut mods = chord.split('+').collect::<Vec<_>>();
            let key = mods.pop().unwrap();
            let order = ["Control", "Alt", "Super", "Shift"];
            ensure!(
                order
                    .into_iter()
                    .filter(|m| mods.contains(m))
                    .eq(mods.iter().copied()),
                "修饰键顺序为 Control、Alt、Super、Shift"
            );
            #[cfg(windows)]
            let sym = match windows::vk(key) {
                n @ 0x70..=0x87 => n - 0x70 + 0xffbe,
                n => n,
            };
            #[cfg(not(windows))]
            let sym = {
                let c = std::ffi::CString::new(key)?;
                // SAFETY: c is NUL-terminated and lives through the synchronous XKB call.
                unsafe { xkb_keysym_from_name(c.as_ptr(), 0) }
            };
            ensure!(
                sym != 0 && sym != 0xffffff,
                locale::message("无效按键 {}", &[&key])
            );
            if ["Shift_", "Control_", "Alt_", "Super_", "Meta_", "ISO_"]
                .iter()
                .any(|s| key.starts_with(s))
            {
                ensure!(
                    mods.is_empty()
                        && action == "switch"
                        && matches!(key, "Shift_L" | "Shift_R" | "Control_L" | "Control_R"),
                    "单击修饰键仅用于切换中英文"
                );
            } else if mods.is_empty() {
                ensure!(
                    (0xffbe..=0xffe0).contains(&sym)
                        || (action == "expand" && key == "Tab")
                        || matches!(action.as_str(), "prev" | "next" | "first" | "last")
                            && matches!(
                                key,
                                "minus"
                                    | "equal"
                                    | "bracketleft"
                                    | "bracketright"
                                    | "Page_Up"
                                    | "Page_Down"
                                    | "comma"
                                    | "period"
                            ),
                    "请使用组合键或功能键"
                );
            }
            if let Some(other) = seen.insert(chord.to_ascii_lowercase(), action) {
                bail!(locale::message(
                    "{} 与「{}」冲突",
                    &[
                        &chord,
                        &locale::tr(REG["shortcuts"][other].as_str().unwrap_or(other))
                    ]
                ))
            }
        }
    }
    Ok(())
}

#[derive(Debug, Clone)]
pub struct Store {
    pub root: PathBuf,
    pub base: PathBuf,
    pub home: PathBuf,
}
#[cfg(not(windows))]
impl Store {
    pub fn mcp_path(&self) -> PathBuf {
        self.base.join("mcp.sh")
    }
    pub fn open() -> Result<Self> {
        let root = env::current_exe()?
            .parent()
            .and_then(Path::parent)
            .context("程序目录无效")?
            .to_path_buf();
        let data = env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .filter(|x| x.is_absolute())
            .unwrap_or_else(|| {
                std::env::home_dir()
                    .unwrap_or_default()
                    .join(".local/share")
            });
        Ok(Self {
            root,
            base: data.join("inkflow"),
            home: data.join("inkflow-studio"),
        })
    }
    pub fn installed(&self) -> bool {
        read(&self.base.join(".managed"), 64).is_ok_and(|s| s.trim() == IDENT)
    }
    pub fn active_root(&self) -> &Path {
        if self.installed() {
            &self.base
        } else {
            &self.root
        }
    }
    pub fn lock(&self) -> Result<File> {
        fs::create_dir_all(&self.home)?;
        // Linux flock on the same directory as the v0.13 preference writer.
        let f = File::open(&self.home)?;
        f.lock()?;
        Ok(f)
    }
}
impl Store {
    pub fn load(&self, name: &str) -> V {
        read(&self.home.join(name), 1_200_000)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or(V::Null)
    }
    pub fn save(&self, name: &str, v: &V) -> Result<()> {
        put(&self.home.join(name), dump(v))
    }
    pub fn notify(&self) {
        let _ = put(&self.home.join("settings.changed"), timestamp().to_string());
    }
    pub fn permissions(&self) -> V {
        let data = self.load("ai.json");
        SCOPES
            .into_iter()
            .chain(["enabled"])
            .map(|n| (n.to_string(), json!(data[n] == true)))
            .collect()
    }
    pub fn grant(&self, scope: &str, on: bool) -> Result<()> {
        ensure!(SCOPES.contains(&scope) || scope == "enabled", "无效授权");
        let _guard = self.lock()?;
        let mut rights = self.permissions();
        rights[scope] = json!(on);
        self.save("ai.json", &rights)?;
        self.notify();
        Ok(())
    }
    pub fn require(&self, scope: &str) -> Result<()> {
        let p = self.permissions();
        ensure!(
            self.installed() && p["enabled"] == true,
            "请在「AI 连接」中开启 MCP 服务"
        );
        ensure!(
            scope == "enabled" || (SCOPES.contains(&scope) && p[scope] == true),
            locale::message(
                "未授权{}",
                &[&locale::tr(
                    REG["permissions"][scope].as_str().unwrap_or("此操作")
                )]
            )
        );
        Ok(())
    }
    pub fn prefs(&self) -> V {
        let mut p = DEFAULT.clone();
        p["settings"] = decode(&self.load("settings.json"));
        let saved = self.load("keymap.json");
        let keys = p["shortcuts"].as_object_mut().unwrap();
        let mut used = std::collections::HashSet::new();
        for (k, value) in keys.iter_mut() {
            if let Some(v) = saved[k].as_str().filter(|s| key_shape(s)) {
                *value = json!(v);
                used.extend(v.split(',').map(str::to_ascii_lowercase));
            }
        }
        for (k, value) in keys.iter_mut() {
            if saved.get(k).is_none() {
                *value = json!(
                    value
                        .as_str()
                        .unwrap()
                        .split(',')
                        .filter(|s| !used.contains(&s.to_ascii_lowercase()))
                        .collect::<Vec<_>>()
                        .join(",")
                );
            }
        }
        if let Some(rules) = self.load("applications.json").as_object() {
            for (k, v) in rules {
                if valid_app(k) && v.as_str().is_some_and(|v| POLICIES.contains(&v)) {
                    p["applications"][k] = v.clone();
                }
            }
        }
        self.collections(&mut p);
        p
    }
    pub fn describe(&self, export: bool) -> Result<V> {
        let _guard = self.lock()?;
        self.require("enabled")?;
        let perm = self.permissions();
        let data = self.prefs();
        let mut out = json!({});
        if !export {
            out["scopes"] = json!(
                SCOPES
                    .into_iter()
                    .filter(|k| perm[*k] == true)
                    .collect::<Vec<_>>()
            );
            out["settings"] = json!({});
        }
        for (name, desc) in REG["settings"].as_object().unwrap() {
            let scope = desc["scope"].as_str().unwrap_or("local");
            if !SCOPES.contains(&scope) || perm[scope] != true {
                continue;
            }
            let v = &data["settings"][name];
            if export {
                out["settings"][name] = v.clone()
            } else {
                let mut item = desc.clone();
                item.as_object_mut().unwrap().remove("application");
                item["value"] = v.clone();
                out["settings"][name] = item;
            }
        }
        if perm["shortcuts"] == true {
            for (k, v) in data["shortcuts"].as_object().unwrap() {
                out["shortcuts"][k] = if export {
                    v.clone()
                } else {
                    json!({"title":REG["shortcuts"][k],"default":DEFAULT["shortcuts"][k],"value":v})
                };
            }
        }
        if perm["applications"] == true {
            if !export || !empty(&data["applications"]) {
                out["applications"] = data["applications"].clone();
            }
            if !export {
                out["policies"] = json!(POLICIES);
            }
        }
        collections::describe(&mut out, &data, &perm, export);
        Ok(out)
    }
    fn input_path(&self) -> PathBuf {
        self.base.join(if cfg!(windows) {
            "work/input.conf"
        } else {
            "input.conf"
        })
    }
    pub fn publish(&self, p: &V, fields: &V) -> Result<()> {
        let s = &p["settings"];
        collections::validate(p)?;
        let installed = self.installed();
        let extended = collections::GROUPS.iter().any(|g| fields.get(*g).is_some());
        for g in ["scenes", "packs"] {
            if fields.get(g).is_some() {
                self.save(&format!("{g}.json"), &p[g])?;
            }
        }
        if fields.get("phrases").is_some() {
            put(
                &self.home.join("vocabulary.txt"),
                collections::words(&p["phrases"]),
            )?;
        }
        if fields.get("settings").is_some() {
            self.save("settings.json", &wire(s))?;
        }
        if fields.get("settings").is_some() || extended {
            if installed {
                let mut lines = lines(s);
                lines += &format!(
                    "vocabulary={}\ngeneration={}\n",
                    collections::words(&p["phrases"])
                        .lines()
                        .collect::<Vec<_>>()
                        .join("|"),
                    timestamp()
                );
                for g in ["packs", "scenes"] {
                    lines += &format!("{g}={}\n", p[g]);
                }
                put(&self.input_path(), lines)?;
            }
        }
        if fields.get("shortcuts").is_some() {
            self.save("keymap.json", &p["shortcuts"])?;
            if installed {
                #[cfg(windows)]
                put(
                    &self.home.join("keys.conf"),
                    windows::keymap(&p["shortcuts"])?,
                )?;
                #[cfg(not(windows))]
                put(&self.base.join("keymap.conf"), lines(&p["shortcuts"]))?;
            }
        }
        if fields.get("applications").is_some() {
            self.save("applications.json", &p["applications"])?;
        }
        if fields.get("applications").is_some() || fields.get("settings").is_some() || extended {
            let mut conf = collections::bindings(p);
            conf += &format!("ui_language={}\n", encode(&s["ui_language"]));
            for (k, v) in s.as_object().unwrap() {
                if REG["settings"][k]["application"] == true {
                    conf += &format!("{k}={}\n", encode(v));
                }
            }
            conf += &format!(
                "surrounding={}\n",
                u8::from(s["neural"] == true && s["surrounding"] == true)
            );
            for (app, rule) in p["applications"].as_object().unwrap() {
                conf += &format!("rule.{app}={}\n", encode(rule));
            }
            let path = self.home.join("applications.conf");
            if fields.get("applications").is_some()
                || fs::read_to_string(&path).ok().as_ref() != Some(&conf)
            {
                put(&path, conf)?;
            }
        }
        Ok(())
    }
    pub fn history(&self) -> Vec<V> {
        read(&self.home.join("ai-history.json"), 8_000_000)
            .ok()
            .and_then(|s| serde_json::from_str::<V>(&s).ok())
            .unwrap_or_default()
            .as_array()
            .cloned()
            .unwrap_or_default()
    }
    pub fn record(&self, item: V) -> Result<()> {
        let mut history = self.history();
        history.push(item);
        history.drain(..history.len().saturating_sub(20));
        while history.len() > 1 && dump(&json!(history)).len() > 8_000_000 {
            history.remove(0);
        }
        ensure!(
            dump(&json!(history)).len() <= 8_000_000,
            "修改过大，请分批操作"
        );
        self.save("ai-history.json", &json!(history))
    }
    pub fn change(&self, patch: V, remote: bool, preview: bool) -> Result<V> {
        let result = {
            let _guard = self.lock()?;
            self.patch(&patch, remote, preview, false)?
        };
        if result["applied"] == true && !result["changes"]["settings"]["renderer"].is_null() {
            let mut r = result;
            r["reloaded"] = json!(health::command("ReloadDisplay").is_ok());
            return Ok(r);
        }
        Ok(result)
    }
    fn access(&self, patch: &V) -> Result<()> {
        self.require("enabled")?;
        for (group, row) in patch.as_object().context("无效修改")? {
            if group == "settings" {
                for key in row.as_object().context("设置格式错误")?.keys() {
                    self.require(REG["settings"][key]["scope"].as_str().unwrap_or("local"))?;
                }
            } else {
                self.require(group)?;
            }
        }
        Ok(())
    }
    fn patch(&self, patch: &V, remote: bool, preview: bool, undo: bool) -> Result<V> {
        let old = self.prefs();
        let mut new = old.clone();
        ensure!(!empty(patch), "未指定修改项");
        if remote {
            self.access(patch)?;
        }
        for (group, row) in patch.as_object().context("无效修改")? {
            ensure!(GROUPS.contains(&group.as_str()), "未知配置组");
            let row = row.as_object().context("设置必须是对象")?;
            ensure!(!row.is_empty() && row.len() <= 10000, "无效配置数量");
            for (k, v) in row {
                match group.as_str() {
                    "settings" => {
                        ensure!(valid(k, v), locale::message("配置项或类型无效 {}", &[&k]))
                    }
                    "shortcuts" => ensure!(DEFAULT["shortcuts"].get(k).is_some(), "未知快捷键"),
                    "scenes" | "packs" | "phrases" => {
                        if v.is_null() {
                            new[group].as_object_mut().unwrap().remove(k);
                        } else if group == "packs" {
                            new[group][k] = self.normalize_pack(v)?;
                        } else {
                            new[group][k] = v.clone();
                        }
                        continue;
                    }
                    _ => {
                        ensure!(valid_app(k), "无效的应用标识");
                        if v.is_null() {
                            new[group].as_object_mut().unwrap().remove(k);
                            continue;
                        }
                        ensure!(
                            v.as_str().is_some_and(|s| POLICIES.contains(&s)),
                            "应用规则无效"
                        );
                    }
                }
                new[group][k] = v.clone();
            }
        }
        if patch.get("shortcuts").is_some() {
            validate_keys(&new["shortcuts"])?;
        }
        normalize(&mut new["settings"]);
        if let Some(row) = patch["settings"].as_object() {
            for (k, v) in row {
                ensure!(new["settings"][k] == *v, "请先启用个人词库和学习");
            }
        }
        collections::validate(&new)?;
        for (name, scene) in new["scenes"].as_object().unwrap() {
            if let Some(id) = scene["theme"].as_str()
                && old["scenes"][name]["theme"] != id
            {
                self.files(id).context("场景主题不存在，请先安装主题")?;
            }
        }
        let delta = diff(&old, &new);
        if remote {
            self.access(&delta)?;
        }
        let apply = !preview && !empty(&delta);
        if apply {
            let res = self.publish(&new, &delta).and_then(|_| {
                if remote && !undo {
                    self.record(json!({"before":diff(&new,&old),"after":delta}))?;
                }
                Ok(())
            });
            if let Err(e) = res {
                self.publish(&old, &delta)?;
                return Err(e);
            }
            self.notify();
        }
        Ok(json!({"changes":delta,"applied":apply}))
    }
    pub fn undo(&self, remote: bool) -> Result<V> {
        let guard = self.lock()?;
        if remote {
            self.require("enabled")?
        }
        let mut history = self.history();
        let action = history.pop().context("没有可撤销的 AI 修改")?;
        let (before, after) = (&action["before"], &action["after"]);
        let result = if action["theme"] == true {
            if remote {
                self.require("themes")?;
            }
            self.undo_theme(before, after)?
        } else {
            if remote {
                self.access(before)?;
            }
            let now = self.prefs();
            for (group, row) in after.as_object().context("记录已损坏")? {
                for (k, v) in row.as_object().context("记录已损坏")? {
                    ensure!(now[group][k] == *v, "已手动修改，未覆盖当前设置");
                }
            }
            self.patch(before, remote, false, true)?
        };
        self.save("ai-history.json", &json!(history))?;
        self.notify();
        drop(guard);
        if before["settings"].get("renderer").is_some() {
            let _ = health::command("ReloadDisplay");
        }
        Ok(result)
    }
    pub fn profile(&self) -> V {
        profile(self.prefs())
    }
    pub fn import_profile(&self, raw: &V) -> Result<()> {
        ensure!(
            raw["format"] == "inkflow-settings-1",
            "请选择 InkFlow 设置文件"
        );
        // Preserve existing bindings when importing settings from older versions.
        let mut migrated = raw.clone();
        #[cfg(windows)]
        windows::omit_unsupported(&mut migrated);
        if let Some(settings) = migrated["settings"].as_object_mut() {
            settings.entry("ui_language").or_insert(json!("auto"));
            settings
                .entry("output_script")
                .or_insert(json!("simplified"));
            for (name, value) in sound_defaults().as_object().unwrap() {
                settings
                    .entry(name.clone())
                    .or_insert_with(|| json!(encode(value)));
            }
            settings.entry("frequency_mode").or_insert(json!("promote"));
            #[cfg(not(windows))]
            settings.entry("reselect").or_insert(json!("0"));
            settings.entry("learn_english").or_insert(json!("0"));
        }
        if let Some(keys) = migrated["shortcuts"].as_object_mut() {
            for name in ["erase_syllable", "reselect"] {
                if DEFAULT["shortcuts"].get(name).is_none() {
                    continue;
                }
                let default = &DEFAULT["shortcuts"][name];
                let taken = keys
                    .values()
                    .filter_map(V::as_str)
                    .flat_map(|s| s.split(','))
                    .any(|s| Some(s) == default.as_str());
                keys.entry(name)
                    .or_insert_with(|| if taken { json!("") } else { default.clone() });
            }
        }
        let raw = &migrated;
        let values = decode(&raw["settings"]);
        ensure!(
            wire(&values) == raw["settings"] && raw["applications"].is_object(),
            "设置不完整或冲突"
        );
        validate_keys(&raw["shortcuts"])?;
        let guard = self.lock()?;
        let prev = self.prefs();
        let mut patch = json!({"settings":values,"shortcuts":raw["shortcuts"]});
        let mut apps = raw["applications"].clone();
        for k in prev["applications"].as_object().unwrap().keys() {
            if apps.get(k).is_none() {
                apps[k] = V::Null;
            }
        }
        if !empty(&apps) {
            patch["applications"] = apps;
        }
        for group in collections::GROUPS {
            if let Some(imported) = raw.get(group) {
                let mut entries = imported.as_object().context("无效配置组")?.clone();
                for key in prev[group].as_object().unwrap().keys() {
                    entries.entry(key.clone()).or_insert(V::Null);
                }
                if !entries.is_empty() {
                    patch[group] = V::Object(entries);
                }
            }
        }
        self.patch(&patch, false, true, false)?;
        self.save(
            &format!("backups/settings-{}.json", timestamp()),
            &profile(prev),
        )?;
        self.patch(&patch, false, false, false)?;
        drop(guard);
        let _ = health::command("ReloadDisplay");
        Ok(())
    }
}
fn profile(mut p: V) -> V {
    p["format"] = json!("inkflow-settings-1");
    p["settings"] = wire(&p["settings"]);
    p
}
fn empty(v: &V) -> bool {
    v.as_object().is_none_or(|o| o.is_empty())
}
fn lines(v: &V) -> String {
    v.as_object()
        .unwrap()
        .iter()
        .map(|(k, v)| format!("{k}={}\n", encode(v)))
        .collect()
}
// Omitted entries in a full draft are deletions in a sparse patch.
fn group_diff(a: &V, b: &V) -> V {
    let mut out = json!({});
    for k in a.as_object().unwrap().keys() {
        if b.get(k).is_none() {
            out[k] = V::Null;
        }
    }
    for (k, v) in b.as_object().unwrap() {
        if a[k] != *v {
            out[k] = v.clone();
        }
    }
    out
}

fn diff(a: &V, b: &V) -> V {
    let mut out = json!({});
    for g in GROUPS {
        let delta = group_diff(&a[g], &b[g]);
        if !empty(&delta) {
            out[g] = delta;
        }
    }
    out
}

#[cfg(test)]
mod tests;

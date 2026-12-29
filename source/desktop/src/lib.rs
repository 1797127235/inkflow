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
#[path = "../../ui/src/assets.rs"]
pub mod assets;
pub mod collections;
mod preferences;
#[cfg_attr(windows, path = "../../windows/desktop/health.rs")]
pub mod health;
use inkflow_schema::schemes;
pub mod lexicon;
pub mod locale;
mod programs;
mod plugins;
mod packages;
pub mod operations;

use inkflow_plugins::project as plugin_source;
mod publication;
use publication::Publication;
mod scopes;
pub mod themes;
#[cfg(windows)]
#[path = "../../windows/desktop/mod.rs"]
mod windows;

const PROFILE_FORMAT: &str = "inkflow-settings-9";
pub const IDENT: &str = concat!("InkFlow ", env!("CARGO_PKG_VERSION_MAJOR"), ".", env!("CARGO_PKG_VERSION_MINOR"));
const BASE_POLICIES: [&str; 8] = [
    "default",
    "zh",
    "en",
    "remember",
    "native",
    "zh-native",
    "en-native",
    "remember-native",
];
static POLICIES: LazyLock<Vec<String>> = LazyLock::new(|| {
    let mut rules = Vec::new();
    for base in BASE_POLICIES {
        rules.push(base.to_owned());
        if let Some(modes) = REG["settings"]["preedit"]["enum"].as_array() {
            for mode in modes {
                rules.push(format!("{base}:{}", mode.as_str().unwrap()));
            }
        }
    }
    rules
});
fn valid_policy(value: &str) -> bool {
    POLICIES.iter().any(|p| p == value)
}
pub fn split_rule(value: &str) -> (&str, bool, &str) {
    let (rule, preedit) = value.split_once(':').unwrap_or((value, "inherit"));
    (language_policy(rule), rule.ends_with("native"), preedit)
}
fn language_policy(rule: &str) -> &str {
    if rule == "native" { "default" } else { rule.strip_suffix("-native").unwrap_or(rule) }
}

pub fn application_policy(language: &str, native: bool, preedit: &str) -> String {
    let base = if !native { language.to_owned() }
        else if language == "default" { "native".into() }
        else { format!("{language}-native") };
    if preedit == "inherit" { base } else { format!("{base}:{preedit}") }
}

pub const SCOPES: [&str; 8] = [
    "themes",
    "settings",
    "shortcuts",
    "applications",
    "privacy",
    "diagnostics",
    "packs",
    "phrases",
];
pub const GROUPS: [&str; 6] = [
    "settings",
    "shortcuts",
    "applications",
    "pack_scopes",
    "packs",
    "phrases",
];
pub static REG: LazyLock<V> = LazyLock::new(|| {
    let mut reg: V = serde_json::from_str(include_str!("registry.json")).unwrap();
    #[cfg(not(windows))]
    reg["settings"].as_object_mut().unwrap().remove("preedit");
    reg["settings"]["count"]["maximum"] = json!(themes::panel::MAX_CANDIDATES);
    let spec = &mut reg["settings"]["scheme"];
    spec["default"] = schemes::SCHEMES[0]["id"].clone();
    spec["enum"] = schemes::SCHEMES.iter().map(|s| s["id"].clone()).collect();
    for s in schemes::SCHEMES.iter() {
        spec["labels"][s["id"].as_str().unwrap()] = s["name"].clone();
    }
    #[cfg(windows)]
    let reg = {
        let mut r = reg;
        windows::omit_unsupported(&mut r);
        r
    };
    reg
});
pub static DEFAULT: LazyLock<V> = LazyLock::new(|| {
    let mut d = json!({"settings":{},"shortcuts":{},"applications":{},"pack_scopes":{},"packs":{},"phrases":{}});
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
fn valid(name: &str, value: &V) -> bool {
    preferences::valid(&REG["settings"][name], name, value)
}
pub use collections::valid_app;
fn wire(values: &V) -> V {
    values
        .as_object()
        .unwrap()
        .iter()
        .map(|(k, v)| (k.clone(), json!(encode(v))))
        .collect()
}
fn decode(raw: &V) -> Result<V> {
    preferences::decode(&REG["settings"], raw, "").context("preferences.json 配置项或类型无效")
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
    ensure!(
        keys.as_object().map(|m| m.len()) == DEFAULT["shortcuts"].as_object().map(|m| m.len()),
        "快捷键不完整"
    );
    validate_bindings(keys)
}
fn validate_bindings(keys:&V)->Result<()>{
    let mut seen = std::collections::HashMap::new();
    for action in keys.as_object().context("缺少快捷键")?.keys() {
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
                let allowed = match action.as_str() {
                    "switch" => matches!(key, "Shift_L" | "Shift_R" | "Control_L" | "Control_R"),
                    route if route.starts_with("hold.") || route.starts_with("toggle.") => matches!(
                        key,
                        "Control_L" | "Control_R" | "Alt_L" | "Alt_R" | "Shift_L" | "Shift_R"
                    ),
                    _ => false,
                };
                ensure!(mods.is_empty() && allowed, "该快捷键不支持单独使用此修饰键");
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
                if action.contains('.')||other.contains('.') {bail!("binding_conflict {action} / {other} ({chord})");}
                bail!(locale::message(
                    "「{}」和「{}」不能同时使用 {}",
                    &[
                        &locale::tr(REG["shortcuts"][other].as_str().unwrap_or(other)),
                        &locale::tr(REG["shortcuts"][action].as_str().unwrap_or(action)),
                        &chord,
                    ]
                ))
            }
        }
    }
    Ok(())
}

pub struct SettingsSnapshot {
    pub preferences: V,
    pub permissions: V,
    pub programs: V,
    pub plugins: V,
    pub has_undo: bool,
    pub theme: Option<(String, Vec<(String, String)>)>,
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
    pub fn locate() -> Result<Self> {
        let root = env::current_exe()?
            .parent()
            .and_then(Path::parent)
            .context("程序目录无效")?
            .to_path_buf();
        let data = preferences::data_dir().context("用户目录无效")?;
        Ok(Self {
            root,
            base: data.join("inkflow"),
            home: data.join(preferences::STUDIO),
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
        let f = File::open(&self.home)?;
        f.lock()?;
        self.recover_publication()?;
        Ok(f)
    }
}
impl Store {
    pub fn save(&self, name: &str, v: &V) -> Result<()> {
        put(&self.home.join(name), dump(v))
    }
    pub fn notify(&self) {
        let _ = put(&self.home.join("settings.changed"), timestamp().to_string());
    }
    pub fn permissions(&self) -> Result<V> {
        let data = self.read_saved("ai.json")?;
        Ok(SCOPES
            .into_iter()
            .chain(["enabled"])
            .map(|n| (n.to_string(), json!(data[n] == true)))
            .collect())
    }
    pub fn grant(&self, scope: &str, on: bool) -> Result<()> {
        ensure!(SCOPES.contains(&scope) || scope == "enabled", "无效授权");
        let _guard = self.lock()?;
        let mut rights = self.permissions()?;
        rights[scope] = json!(on);
        self.save("ai.json", &rights)?;
        self.notify();
        Ok(())
    }
    pub fn require(&self, scope: &str) -> Result<()> {
        let p = self.permissions()?;
        ensure!(
            self.installed() && p["enabled"] == true,
            "请在「AI 连接」中开启 AI 管理（MCP 和 CLI）"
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
    pub fn prefs(&self) -> Result<V> {
        let mut p = DEFAULT.clone();
        p["settings"] = decode(&self.read_saved("preferences.json")?)?;
        let saved = self.read_saved("bindings.json")?;
        if let Some(map) = saved.as_object() {
            ensure!(map.iter().all(|(k, v)| p["shortcuts"].get(k).is_some()
                && v.as_str().is_some_and(key_shape)), "bindings.json 格式无效");
        }
        let keys = p["shortcuts"].as_object_mut().unwrap();
        let mut used = std::collections::HashSet::new();
        for (k, value) in keys.iter_mut() {
            if let Some(v) = saved[k].as_str() {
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
        validate_keys(&p["shortcuts"])?;
        let rules = self.read_saved("applications.json")?;
        if let Some(map) = rules.as_object() {
            ensure!(map.iter().all(|(k,v)| valid_app(k)
                && v.as_str().is_some_and(valid_policy)), "applications.json 格式无效");
            p["applications"] = rules;
        }
        self.collections(&mut p)?;
        Ok(p)
    }
    pub fn ibus(&self) -> bool {
        cfg!(target_os = "linux") && self.base.join("ibus/inkflow.xml").is_file()
    }
    pub fn supported(ibus: bool, group: &str, name: &str) -> bool {
        !ibus || !matches!((group, name), ("settings", "paired" | "reselect" | "renderer") | ("shortcuts", "remove" | "width" | "reselect"))
    }
    pub fn describe(&self, export: bool) -> Result<V> {
        let _guard = self.lock()?;
        self.require("enabled")?;
        let ibus = self.ibus();
        let perm = self.permissions()?;
        let data = self.prefs()?;
        let book = self.book()?;
        let capabilities = Self::capabilities(&book);
        let mut out = json!({});
        if !export {
            if perm["settings"] == true {
                out["plugin"] = self.plugins()?;
            }
            out["runtime"] = json!({
                "platform":std::env::consts::OS,"version":env!("CARGO_PKG_VERSION"),
                "frontend":if cfg!(windows) {"tsf"} else if ibus {"ibus"} else {"fcitx5"},
                "rune_supported":!ibus,"theme_api":themes::panel::THEME_API,
                "page_limit":if ibus {themes::panel::IBUS_PAGE_LIMIT} else {themes::panel::MAX_CANDIDATES},
                "rune":{"native_views":!ibus,"pointer":!ibus,"scheme_actions":!ibus,
                    "service_promises":!ibus,"text_commit":!ibus,"sdk":"project_sdk","kind":"ui",
                    "entry_extensions":["js","jsx","ts","tsx"],"native_windows":true,
                    "element_shader":{"language":"WGSL","node":"imeShader","requires_gpu":true,
                        "candidate_panel":!ibus,"native_windows":true},
                    "shared_windows":true,"window_keys":true,"launch":"project_launch"},
                "rime":{"personal_schemes":true,"lua":true,"sdk":"project_sdk","kind":"rime"},
                "renderer_report":if perm["diagnostics"]==true {health::summary().ok()} else {None},
                "key_ownership":{"scheme":"editing, printable keys, selection, highlighting, paging and declared F1-F8 actions",
                    "host":"configured shortcuts, focus, input context, final text insertion and language switching"}
            });
            #[cfg(windows)]
            {
                out["runtime"]["tsf"] = json!({
                    "candidate_ui":"ITfCandidateListUIElement",
                    "scope":"current_rime_page",
                    "owner":"Application chooses via BeginUIElement. If it draws, InkFlow hides its panel and uses inline preedit."
                });
            }
            if perm["themes"] == true {
                let key = self.current()?;
                out["runtime"]["theme"] = self
                    .files(&key)
                    .map(|files| themes::revision(&key, &files))
                    .unwrap_or_else(|_| json!({"id":key,"available":false}));
            }
            let id = book["active"].as_str().unwrap();
            out["runtime"]["scheme"] = if id.is_empty() {
                json!({"id":data["settings"]["scheme"],"builtin":true})
            } else {
                json!({"id":id,"engine_revision":book["items"][id]["version"],"builtin":false})
            };
            out["runtime"]["services"] = json!({"http":true,"streaming":true,"psychoscript":true,"max_pending_per_rime_session":1,"concurrent_ui_calls":true});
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
            if !Self::supported(ibus, "settings", name) || !SCOPES.contains(&scope) || perm[scope] != true {
                continue;
            }
            let v = &data["settings"][name];
            if export {
                out["settings"][name] = v.clone()
            } else {
                let mut item = desc.clone();
                item.as_object_mut().unwrap().remove("application");
                item["value"] = v.clone();
                if name == "scheme" {
                    item["personal_scheme_active"] = json!(book["active"] != "");
                } else if name == "output_script" {
                    item["supported_by_scheme"] = capabilities[name].clone();
                    item["effective"] = if capabilities[name] == true { v.clone() } else { json!("rime") };
                } else if matches!(name.as_str(), "mixed" | "learning") {
                    item["supported_by_scheme"] = capabilities[name].clone();
                    item["effective"] = json!(capabilities[name] == true && *v == true);
                }
                out["settings"][name] = item;
            }
        }
        if perm["shortcuts"] == true {
            for (k, v) in data["shortcuts"].as_object().unwrap() {
                if !Self::supported(ibus, "shortcuts", k) {
                    continue;
                }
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
                if ibus {
                    for rule in out["applications"].as_object_mut().unwrap().values_mut() {
                        *rule = json!(language_policy(rule.as_str().unwrap()));
                    }
                }
            }
            if !export {
                #[cfg(windows)]
                {
                    out["application_preedit"] = json!({
                        "syntax":"<language-and-renderer>[:inline|:panel]",
                        "example":{"editor":"remember:panel"},
                        "inherit":"Omit the suffix to use settings.preedit. Preserve the language and renderer prefix when editing a rule.",
                        "inline":"Show composition in the document.",
                        "panel":"Show composition beside InkFlow candidates. When the application takes over the candidate UI, composition is inline."
                    });
                }
                out["policies"] = POLICIES.iter()
                    .filter(|p| !ibus || !p.ends_with("native")).map(|p| json!(p)).collect();
            }
        }
        collections::validate_scopes(&data)?;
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
    pub fn settings_snapshot(&self, themes: bool) -> Result<SettingsSnapshot> {
        let _guard = self.lock()?;
        let preferences = self.prefs()?;
        Ok(SettingsSnapshot {
            plugins: self.plugins()?,
            programs: self.program_summary(&preferences["settings"])?,
            permissions: self.permissions()?,
            has_undo: !self.history()?.is_empty(),
            theme: if themes { Some((self.current()?, self.theme_list())) } else { None },
            preferences,
        })
    }
    pub fn initialize(&self) -> Result<()> {
        ensure!(self.installed(), "请使用完整的 InkFlow 程序目录");
        let _guard = self.lock()?;
        let p = self.prefs()?;
        self.commit(false, |tx| self.publish_runtime(tx, &p, &json!({"settings":{},"shortcuts":{}})))
    }
    pub fn clear_modes(&self) -> Result<()> {
        let _guard = self.lock()?;
        put(&self.home.join("modes.conf"), "")?;
        self.notify();
        Ok(())
    }
    fn publish(&self, tx: &mut Publication, p: &V, fields: &V) -> Result<()> {
        collections::validate(p)?;
        for (group, file) in [
            ("pack_scopes", "pack-scopes.json"), ("packs", "packs.json"),
            ("shortcuts", "bindings.json"), ("applications", "applications.json"),
        ] {
            if fields.get(group).is_some() {
                tx.json(file, &p[group]);
            }
        }
        if fields.get("phrases").is_some() {
            tx.text("vocabulary.txt", lexicon::words(&p["phrases"]));
        }
        if fields.get("settings").is_some() {
            tx.json("preferences.json", &wire(&p["settings"]));
        }
        self.publish_runtime(tx, p, fields)
    }
    fn publish_keys(&self, tx: &mut Publication, p: &V, catalog: &V) -> Result<()> {
        let mut keys = p["shortcuts"].clone();
        let ibus = self.ibus();
        keys.as_object_mut().unwrap().retain(|k, _| Self::supported(ibus, "shortcuts", k));
        tx.text("keys", plugins::bindings(&keys, catalog)?);
        Ok(())
    }
    fn publish_runtime(&self, tx: &mut Publication, p: &V, fields: &V) -> Result<()> {
        let installed = self.installed();
        let s = &p["settings"];
        let extended = collections::GROUPS.iter().any(|g| fields.get(*g).is_some());
        if installed && fields.get("shortcuts").is_some()
        {
            self.publish_keys(tx, p, &self.plugin_book()?)?;
        }
        if fields.get("applications").is_some() || fields.get("settings").is_some() {
            let ibus = self.ibus();
            let language = locale::resolve(s["ui_language"].as_str().context("无效界面语言")?);
            let mut conf = format!("ui_language={language}\n");
            for (k, v) in s.as_object().unwrap() {
                if REG["settings"][k]["application"] == true && Self::supported(ibus, "settings", k) {
                    conf += &format!("{k}={}\n", encode(v));
                }
            }
            for (app, rule) in p["applications"].as_object().unwrap() {
                let value = rule.as_str().context("应用规则无效")?;
                #[cfg(windows)]
                let value = if let Some((base, mode)) = value.split_once(':') {
                    conf += &format!("preedit.{app}={mode}\n");
                    base
                } else { value };
                let value = if ibus { language_policy(value) } else { value };
                conf += &format!("rule.{app}={value}\n");
            }
            tx.text("applications.conf", conf);
        }
        if installed && (fields.get("settings").is_some() || extended) {
            Self::publish_input(tx, p, &self.book()?);
        }
        Ok(())
    }
    fn publish_input(tx: &mut Publication, p: &V, book: &V) {
        tx.text("input", Self::input_text(p, book));
    }
    fn input_text(p: &V, book: &V) -> String {
        let mut lines = input_settings(&p["settings"]);
        lines += &format!("vocabulary={}\n", p["phrases"]);
        lines += &format!("pack_scopes={}\npacks={}\n", p["pack_scopes"], p["packs"]);
        if book.get("items").is_some() {
            lines += &Self::program_lines(book);
        }
        lines
    }
    pub fn history(&self) -> Result<Vec<V>> {
        match self.read_saved("ai-history.json")? {
            V::Null => Ok(Vec::new()),
            V::Array(rows) => Ok(rows),
            _ => bail!("撤销记录格式无效"),
        }
    }
    fn record(&self, tx: &mut Publication, item: V) -> Result<()> {
        let mut history = self.history()?;
        history.push(item);
        history.drain(..history.len().saturating_sub(20));
        while history.len() > 1 && dump(&json!(history)).len() > 8_000_000 {
            history.remove(0);
        }
        ensure!(
            dump(&json!(history)).len() <= 8_000_000,
            "修改过大，请分批操作"
        );
        tx.json("ai-history.json", &json!(history));
        Ok(())
    }
    pub fn change(
        &self,
        patch: V,
        remote: bool,
        preview: bool,
        revision: Option<&str>,
    ) -> Result<V> {
        let guard = self.lock()?;
        if remote {
            self.access(&patch)?;
        }
        let current = self.prefs()?;
        let version = Self::scope_revision(&patch, &current);
        if !preview && ((remote && version.is_some()) || revision.is_some()) {
            ensure!(
                revision == version.as_deref(),
                "设置已变化或未预览，请重新预览"
            );
        }
        let previous = current["pack_scopes"].clone();
        // IBus only exposes language. Preserve the renderer preference in
        // storage, including in the before/after values of an undo record.
        let mut patch = patch;
        let language_only = remote && self.ibus();
        if language_only && let Some(rules) = patch.get_mut("applications").and_then(V::as_object_mut) {
            for (app, value) in rules {
                if let Some(lang) = value.as_str() {
                    ensure!(language_policy(lang) == lang, "当前输入框架不支持此项");
                    let native = current["applications"][app.as_str()].as_str().is_some_and(|p| p.ends_with("native"));
                    *value = json!(application_policy(lang, native, "inherit"));
                }
            }
        }
        let mut result = self.patch_from(current, &patch, remote, preview, false)?;
        if language_only && let Some(rules) = result["changes"].get_mut("applications").and_then(V::as_object_mut) {
            for value in rules.values_mut() {
                if let Some(policy) = value.as_str() { *value = json!(language_policy(policy)); }
            }
        }
        if preview && version.is_some() {
            result["revision"] = json!(version);
        }
        if preview && result["changes"].get("pack_scopes").is_some() {
            let mut old = json!({});
            if let Some(changes) = result["changes"]["pack_scopes"].as_object() {
                for name in changes.keys() {
                    old[name] = previous[name].clone();
                }
            }
            result["previous_scopes"] = old;
        }
        drop(guard);
        if result["applied"] == true && !result["changes"]["settings"]["renderer"].is_null() {
            result["reloaded"] = json!(health::command("ReloadDisplay").is_ok());
        }
        Ok(result)
    }

    fn access(&self, patch: &V) -> Result<()> {
        self.require("enabled")?;
        let ibus = self.ibus();
        for (group, row) in patch.as_object().context("无效修改")? {
            if matches!(group.as_str(), "settings" | "shortcuts") {
                for k in row.as_object().context("设置格式错误")?.keys() {
                    ensure!(Self::supported(ibus, group, k), "当前输入框架不支持此项");
                }
            }
            if group == "settings" {
                for key in row.as_object().context("设置格式错误")?.keys() {
                    self.require(REG["settings"][key]["scope"].as_str().unwrap_or("local"))?;
                }
            } else if group == "pack_scopes" {
                self.require("packs")?;
                self.require("applications")?;
            } else {
                self.require(group)?;
            }
        }
        Ok(())
    }
    fn prepare_patch(&self, old: &V, patch: &V, remote: bool) -> Result<(V, V)> {
        collections::validate_scopes(old)?;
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
                    "pack_scopes" if v.is_null() => {
                        ensure!(
                            old["packs"].get(k).is_some() || patch["packs"].get(k).is_some(),
                            "词库不存在"
                        );
                        new[group].as_object_mut().unwrap().remove(k);
                        continue;
                    }
                    "pack_scopes" => {
                        new[group][k] = collections::scope(v)?;
                        continue;
                    }
                    "packs" | "phrases" => {
                        if v.is_null() {
                            if group == "packs" {
                                ensure!(patch["pack_scopes"][k].is_null(), "无效的词库使用范围");
                                new["pack_scopes"].as_object_mut().unwrap().remove(k);
                            }
                            new[group].as_object_mut().unwrap().remove(k);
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
                        ensure!(v.as_str().is_some_and(valid_policy), "应用规则无效");
                    }
                }
                new[group][k] = v.clone();
            }
        }
        if patch.get("shortcuts").is_some() {
            validate_keys(&new["shortcuts"])?;
        }
        collections::validate(&new)?;
        let delta = diff(old, &new);
        if remote {
            self.access(&delta)?;
        }
        #[cfg(not(windows))]
        if delta.get("shortcuts").is_some()
            && self.base.parent().is_some_and(|data| data.join("fcitx5/addon/inkflow.conf").is_file())
        {
            health::check_shortcuts(&delta["shortcuts"])?;
        }
        Ok((new, delta))
    }

    fn patch_from(&self, old: V, patch: &V, remote: bool, preview: bool, undo: bool) -> Result<V> {
        let (new, delta) = self.prepare_patch(&old, patch, remote)?;
        let apply = !preview && !empty(&delta);
        let mut result = json!({"changes":delta,"applied":apply});
        if ["scheme", "mixed", "learning", "output_script"].iter()
            .any(|&k| patch["settings"].get(k).is_some())
        {
            let book = self.book()?;
            let caps = Self::capabilities(&book);
            result["personal_scheme_active"] = json!(book["active"] != "");
            for key in ["mixed", "learning", "output_script"] {
                if patch["settings"].get(key).is_some() {
                    result["supported_by_scheme"][key] = caps[key].clone();
                }
            }
        }
        if apply {
            self.commit(undo, |tx| {
                self.publish(tx, &new, &delta)?;
                if remote && !undo {
                    let mut entry = json!({"before":diff(&new,&old),"after":delta});
                    if let Some(revision) = Self::scope_revision(&entry["before"], &new) {
                        entry["scope_revision"] = json!(revision);
                    }
                    self.record(tx, entry)?;
                }
                Ok(())
            })?;
        }
        Ok(result)
    }
    pub fn undo(&self, remote: bool) -> Result<V> {
        let guard = self.lock()?;
        if remote {
            self.require("enabled")?
        }
        let mut history = self.history()?;
        let action = history.pop().context("没有可撤销的 AI 修改")?;
        let (before, after) = (&action["before"], &action["after"]);
        if action["plugin"] == true { return self.undo_plugin(before, after, &action["linked"], remote); }
        if action["program"] == true {
            return self.undo_program(before, after, remote, &action["linked"]);
        }
        let result = if action["theme_edit"] == true {
            if remote {
                self.require("themes")?;
            }
            self.commit(true, |tx| self.restore_theme(tx, before, after))?
        } else if action["theme"] == true {
            if remote {
                self.require("themes")?;
            }
            self.commit(true, |tx| self.undo_theme(tx, before, after))?
        } else {
            if remote {
                self.access(before)?;
            }
            let now = self.prefs()?;
            if let Some(revision) = action["scope_revision"].as_str() {
                ensure!(
                    Self::scope_revision(before, &now).as_deref() == Some(revision),
                    "已手动修改，未覆盖当前设置"
                );
            }
            for (group, row) in after.as_object().context("记录已损坏")? {
                for (k, v) in row.as_object().context("记录已损坏")? {
                    ensure!(now[group][k] == *v, "已手动修改，未覆盖当前设置");
                }
            }
            self.patch_from(now, before, remote, false, true)?
        };
        drop(guard);
        if before["settings"].get("renderer").is_some() {
            let _ = health::command("ReloadDisplay");
        }
        Ok(result)
    }
    pub fn profile(&self) -> Result<V> {
        let _guard = self.lock()?;
        Ok(profile(self.prefs()?))
    }
    pub fn import_profile(&self, raw: &V) -> Result<()> {
        ensure!(
            raw["format"] == PROFILE_FORMAT,
            "不支持此设置文件版本，请使用 inkflow-settings-9 格式"
        );
        ensure!(
            raw.as_object().is_some_and(|obj| obj.len() == GROUPS.len() + 1)
                && GROUPS.iter().all(|&key| raw[key].is_object()),
            "设置不完整或冲突"
        );
        let values = decode(&raw["settings"])?;
        ensure!(
            wire(&values) == raw["settings"],
            "设置不完整或冲突"
        );
        validate_keys(&raw["shortcuts"])?;
        let guard = self.lock()?;
        let prev = self.prefs()?;
        let mut patch = json!({"settings":values,"shortcuts":raw["shortcuts"]});
        // A complete backup replaces each group. Only construct removals after
        // checking that every group is present, including empty dictionaries.
        for group in ["applications", "packs", "pack_scopes", "phrases"] {
            let mut entries = raw[group].as_object().unwrap().clone();
            ensure!(!entries.values().any(V::is_null), "设置不完整或冲突");
            for key in prev[group].as_object().unwrap().keys() {
                entries.entry(key.clone()).or_insert(V::Null);
            }
            if !entries.is_empty() {
                patch[group] = V::Object(entries);
            }
        }
        let (new, delta) = self.prepare_patch(&prev, &patch, false)?;
        if empty(&delta) {
            return Ok(());
        }
        self.save(
            &format!("backups/settings-{}.json", timestamp()),
            &profile(prev),
        )?;
        self.commit(false, |tx| self.publish(tx, &new, &delta))?;
        drop(guard);
        let _ = health::command("ReloadDisplay");
        Ok(())
    }
}
fn profile(mut p: V) -> V {
    p["format"] = json!(PROFILE_FORMAT);
    p["settings"] = wire(&p["settings"]);
    p
}
fn empty(v: &V) -> bool {
    v.as_object().is_none_or(|o| o.is_empty())
}
fn input_settings(settings: &V) -> String {
    settings.as_object().unwrap().iter()
        .filter(|(k, _)| matches!(
            k.as_str(),
            "count" | "scheme" | "chinese" | "mixed" | "output_script" | "split" | "learning" | "inline"
        ))
        .map(|(k, v)| format!("{k}={}\n", encode(v)))
        .collect()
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

// The same catalog drives Studio, MCP, native key dispatch and worker discovery.
use super::*;
use inkflow_plugins::{catalog, diagnostics};
use plugin_source as project;
use programs::{hash, key, validate_jobs};

fn option_valid(spec: &V, name: &str, v: &V) -> bool {
    if spec["type"] == "device" {
        return v.as_str().is_some_and(|s| {
            s == "auto" || s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())
        });
    }
    preferences::valid(spec, name, v)
}

pub(super) fn bindings(base: &V, book: &V) -> Result<String> {
    let mut out = String::new();
    for app in std::iter::once("").chain(
        book["bindings"]
            .as_object()
            .context("作用域无效")?
            .keys()
            .map(String::as_str),
    ) {
        let mut keys = base.clone();
        for (id, p) in book["items"].as_object().unwrap() {
            if !project::enabled(book, id, app) {
                continue;
            }
            for (name, a) in p["actions"].as_object().into_iter().flatten() {
                let route = format!(
                    "{}.{}.{}",
                    a["trigger"].as_str().context("触发方式无效")?,
                    id,
                    name
                );
                keys[route] = book["keys"][id].get(name).unwrap_or(&a["key"]).clone();
            }
        }
        validate_bindings(&keys)?;
        #[cfg(windows)]
        let map = windows::keymap(&keys)?;
        #[cfg(not(windows))]
        let map = lines(&keys);
        if app.is_empty() {
            out.push_str(&map)
        } else {
            for line in map.lines() {
                out.push_str(&format!("@{app}/{line}\n"));
            }
        }
    }
    Ok(out)
}

impl Store {
    pub(super) fn plugin_book(&self) -> Result<V> {
        project::read(&self.home).context("插件目录损坏")
    }
    fn plugin_features(&self) -> Vec<&'static str> {
        let mut features = vec![
            "native",
            "plugin_events",
            "plugin_state",
            "plugin_actions",
            "events",
            "actions",
            "imports",
            "resources",
            "http",
            "websocket",
            "window",
            "preedit",
            "capture",
            "playback",
            "review",
        ];
        if !self.ibus() {
            features.push("task_view");
        }
        features
    }
    fn plugin_capabilities(&self) -> V {
        json!({"features":self.plugin_features(),"events":project::EVENTS,"triggers":["hold","toggle","press"],"state":true,"playback":true,"imports":true,"resourcePackages":true,"viewReload":true,"diagnostics":true,"websocket":{"schemes":["ws","wss"],"frameBytes":1048576,"queue":8},
        "channels":{"publish":["emit","share"],"invoke":["invoke","reply","finishCall","cancelCall"],"events":["plugin.event","plugin.state","action.call","action.done","action.failed","action.cancelled","channel.failed"]},
        "native":{"target":inkflow_plugins::native::target(),"modes":["exec","session"],"protocol":1,"upload":["upload","fetch","stage"],"surface":{"node":"imeSurface","input":if cfg!(windows){["bgra","d3d12"]}else{["bgra","dma_buf"]},"requiresRendererSupport":true}},"audio":{"formats":["wav","pcm16","float32"],"sampleRate":{"min":8000,"max":192000},
        "whole":true,"chunks":true,"bytes":"Uint8Array","encoding":["toBase64","toHex","TextEncoder"]},
        "http":{"body":["string","Uint8Array","ArrayBuffer","DataView","TypedArray"],"contentType":true,"audioRequestBytes":64<<20},
        "nativeWindows":themes::window_capabilities(),"views":{"task":if self.ibus(){"preedit"}else{"rune"},"window":"rune"}})
    }
    pub fn plugins(&self) -> Result<V> {
        let b = self.plugin_book()?;
        let connections =
            inkflow_plugins::connections(&self.input_path().with_file_name("services.json"));
        let items=b["items"].as_object().unwrap().iter().map(|(id,p)|json!({
            "id":id,"name":p["name"],"enabled":b["enabled"][id]==true,"version":hash(p),"logicVersion":hash(&catalog::logic(p)),"runtime":diagnostics::inspect(&self.home,p,&connections,false),"imports":p["imports"],"exports":p["exports"],
            "actions":p["actions"],"channels":p["channels"],"keys":b["keys"][id],"events":p["events"],"options":p["options"],
            "settings":project::settings(&b,id)
        })).collect::<Vec<_>>();
        Ok(
            json!({"revision":hash(&b),"items":items,"bindings":b["bindings"],"capabilities":self.plugin_capabilities()}),
        )
    }
    pub fn plugin_diagnostics(&self) -> Result<V> {
        let b = self.plugin_book()?;
        let config =
            inkflow_plugins::connections(&self.input_path().with_file_name("services.json"));
        let mut owners = json!({});
        let mut items = Vec::new();
        let scope = diagnostics::coverage(&self.home);
        for (id, p) in b["items"].as_object().unwrap() {
            let runtime = diagnostics::inspect(&self.home, p, &config, true);
            for (_, r) in p["resources"].as_object().into_iter().flatten() {
                if let Some(key) = r["sha256"].as_str() {
                    if !owners[key].is_array() {
                        owners[key] = json!([]);
                    }
                    if !owners[key].as_array().unwrap().contains(&json!(id)) {
                        owners[key].as_array_mut().unwrap().push(json!(id));
                    }
                }
            }
            let features = self.plugin_features();
            let missing = |key: &str| {
                p[key]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter(|k| !features.contains(&k.as_str().unwrap_or_default()))
                    .cloned()
                    .collect::<Vec<_>>()
            };
            let mut imports = json!({});
            for (alias, link) in p["imports"].as_object().into_iter().flatten() {
                let target = link["plugin"].as_str().unwrap_or_default();
                imports[alias] = json!({"project":target,"optional":link["optional"]==true,
                    "globalError":catalog::provider(&b,link,"").err(),"matched":scope[target]});
            }
            items.push(json!({"id":id,"installed":true,"version":hash(p),"enabled":b["enabled"][id],
                "matched":scope[id],"imports":imports,"missingRequired":missing("requires"),"missingOptional":missing("optional"),"runtime":runtime}));
        }
        Ok(
            json!({"items":items,"objects":owners,"capabilities":self.plugin_capabilities(),
            "guidance":diagnostics::guidance()}),
        )
    }
    pub fn plugin_read(&self, id: Option<&str>) -> Result<V> {
        let _g = self.lock()?;
        let b = self.plugin_book()?;
        let id = id.context("请指定插件 ID")?;
        let p = b["items"].get(id).context("插件未安装")?;
        Ok(
            json!({"revision":hash(&b),"plugin":p,"native":inkflow_plugins::native::describe(p),"logicVersion":hash(&catalog::logic(p)),"enabled":b["enabled"][id],"options":b["options"][id],"keys":b["keys"][id]}),
        )
    }
    pub fn plugin_sdk(&self) -> V {
        json!({"authoring":include_str!("../../../plugins/README.md"),"capabilities":self.plugin_capabilities(),
        "windowTypes":include_str!("../../../sdk/types.d.ts"),"native_example":themes::native_example(),
        "exchange":self.home.join("exchange"),"connection_file":self.input_path().with_file_name("services.json"),"examples":project::stock()["items"]})
    }
    fn validate_plugin(&self, p: &V) -> Result<()> {
        ensure!(
            p.as_object().is_some_and(|o| o.keys().all(|k| matches!(
                k.as_str(),
                "id" | "name"
                    | "entry"
                    | "files"
                    | "actions"
                    | "events"
                    | "channels"
                    | "settings"
                    | "options"
                    | "views"
                    | "services"
                    | "jobs"
                    | "resources"
                    | "workers"
                    | "sockets"
                    | "imports"
                    | "exports"
                    | "requires"
                    | "optional"
            ))),
            "未知插件字段"
        );
        ensure!(
            p["id"].as_str().is_some_and(key)
                && p["name"].as_str().is_some_and(|s| !s.trim().is_empty()),
            "插件名称或 ID 无效"
        );
        for field in [
            "settings",
            "options",
            "views",
            "actions",
            "jobs",
            "resources",
            "workers",
            "sockets",
            "imports",
            "exports",
        ] {
            ensure!(p.get(field).is_none_or(V::is_object), "无效字段 {field}");
        }
        ensure!(
            p["files"]
                .as_object()
                .is_some_and(|files| files.iter().all(|(k, v)| !k.is_empty() && v.is_string())),
            "缺少脚本文件"
        );
        ensure!(
            p.get("events")
                .is_none_or(|ev| ev.as_array().is_some_and(|l| l
                    .iter()
                    .all(|v| v.as_str().is_some_and(|s| project::EVENTS.contains(&s))))),
            "未知订阅事件"
        );
        catalog::validate_channels(p).map_err(anyhow::Error::msg)?;
        for (name, a) in p["actions"].as_object().into_iter().flatten() {
            ensure!(
                key(name)
                    && matches!(a["trigger"].as_str(), Some("hold" | "toggle" | "press"))
                    && a["key"].is_string(),
                "无效动作 {name}"
            );
            validate_bindings(
                &json!({(format!("{}.{}",a["trigger"].as_str().unwrap(),name)):a["key"]}),
            )?;
        }
        for (name, spec) in p["options"].as_object().into_iter().flatten() {
            ensure!(
                key(name)
                    && spec["title"].is_string()
                    && option_valid(spec, name, &spec["default"])
                    && p["settings"]
                        .get(name)
                        .is_none_or(|v| option_valid(spec, name, v)),
                "无效选项 {name}"
            );
        }
        for kind in ["requires", "optional"] {
            if let Some(items) = p.get(kind) {
                for name in items.as_array().context("invalid_capabilities")? {
                    let feature = name.as_str().context("invalid_capability")?;
                    ensure!(key(feature), "invalid_capability");
                    ensure!(
                        kind != "requires" || self.plugin_features().contains(&feature),
                        "missing_capability {feature}"
                    );
                }
            }
        }
        packages::validate(&self.home, p)?;
        inkflow_plugins::native::validate(p).map_err(anyhow::Error::msg)?;
        for (name, socket) in p["sockets"].as_object().into_iter().flatten() {
            ensure!(
                key(name)
                    && socket["url"]
                        .as_str()
                        .is_some_and(inkflow_plugins::socket::valid_url)
                    && p["services"].get(name).is_none()
                    && socket.get("requiresConnection").is_none_or(V::is_boolean)
                    && socket
                        .get("timeout_ms")
                        .is_none_or(|v| v.as_u64().is_some_and(|n| (100..=30000).contains(&n))),
                "invalid_socket {name}"
            );
        }
        let rt = psychoscript::Runtime::make();
        inkflow_plugins::prepare(p)
            .map_err(|e| anyhow::anyhow!("invalid_entry {} {e}", p["entry"]))?;
        let jobs = project::jobs(p).context("缺少任务脚本")?;
        validate_jobs(&jobs)?;
        for script in jobs["scripts"].as_object().unwrap().values() {
            rt.compile(script.as_str().unwrap())
                .map_err(|e| anyhow::anyhow!("任务编译失败 {e:?}"))?;
        }
        for (name, view) in p["views"].as_object().into_iter().flatten() {
            ensure!(
                matches!(name.as_str(), "task" | "window")
                    && ((name == "window")
                        == view["manifest"]["windows"]
                            .as_array()
                            .is_some_and(|a| !a.is_empty())),
                "视图类型错误 {name}"
            );
            let expanded = inkflow_plugins::resources::view(&self.home, p, name)
                .map_err(anyhow::Error::msg)?;
            self.check_theme(&themes::unpack(&expanded)?)?;
        }
        Ok(())
    }

    pub fn configure_plugin(
        &self,
        revision: &str,
        edit: &V,
        preview: bool,
        remote: bool,
    ) -> Result<V> {
        let _g = self.lock()?;
        if remote {
            self.require("enabled")?;
            self.require("settings")?
        }
        let before = self.plugin_book()?;
        ensure!(
            hash(&before) == revision,
            "revision_conflict 请重新读取插件目录"
        );
        let id = edit["id"].as_str().context("缺少插件 ID")?;
        let p = before["items"].get(id).context("插件未安装")?;
        let mut b = before.clone();
        ensure!(
            edit.as_object()
                .unwrap()
                .keys()
                .all(|k| matches!(k.as_str(), "id" | "options" | "keys")),
            "未知插件选项字段"
        );
        for group in ["options", "keys"] {
            let Some(patch) = edit.get(group) else {
                continue;
            };
            if remote && group == "keys" {
                self.require("shortcuts")?;
            }
            for (name, v) in patch.as_object().context("请提供选项映射")? {
                if group == "options" {
                    ensure!(
                        p["options"].get(name).is_some()
                            && (v.is_null() || option_valid(&p["options"][name], name, v)),
                        "无效选项 {name}"
                    );
                } else {
                    let a = p["actions"].get(name).context("动作不存在")?;
                    if !v.is_null() {
                        validate_bindings(
                            &json!({(format!("{}.{}",a["trigger"].as_str().unwrap(),name)):v}),
                        )?;
                    }
                }
                if v.is_null() {
                    if let Some(o) = b[group][id].as_object_mut() {
                        o.remove(name);
                    }
                } else {
                    b[group][id][name] = v.clone();
                }
            }
        }
        if preview {
            bindings(&self.prefs()?["shortcuts"], &b)?;
            return Ok(
                json!({"revision":revision,"settings":project::settings(&b,id),"keys":b["keys"][id]}),
            );
        }
        self.publish_plugin(&before, &b, &V::Null, false, remote)
    }
    pub fn set_plugin(
        &self,
        id: &str,
        enabled: Option<bool>,
        app: Option<&str>,
        rev: &str,
        remote: bool,
    ) -> Result<V> {
        let _g = self.lock()?;
        if remote {
            self.require("enabled")?;
        }
        let before = self.plugin_book()?;
        ensure!(hash(&before) == rev, "revision_conflict 请重新读取插件目录");
        ensure!(before["items"].get(id).is_some(), "插件未安装");
        let mut b = before.clone();
        if let Some(app) = app {
            if remote {
                self.require("applications")?;
            }
            ensure!(valid_app(app), "无效应用");
            if let Some(v) = enabled {
                b["bindings"][app][id] = json!(v);
            } else if let Some(o) = b["bindings"][app].as_object_mut() {
                o.remove(id);
            }
        } else {
            b["enabled"][id] = json!(enabled.context("请指定 enabled")?);
        }
        self.publish_plugin(&before, &b, &V::Null, false, remote)
    }
    pub fn change_plugin(
        &self,
        source: Option<V>,
        select: Option<&str>,
        remove: bool,
        revision: &str,
        shortcuts: Option<V>,
    ) -> Result<V> {
        self.require("enabled")?;
        if let Some(p) = &source {
            self.validate_plugin(p)?;
        }
        let _g = self.lock()?;
        self.require("enabled")?;
        let before = self.plugin_book()?;
        ensure!(
            hash(&before) == revision,
            "revision_conflict 请重新读取插件目录"
        );
        let mut b = before.clone();
        if let Some(p) = source {
            let id = p["id"].as_str().unwrap().to_owned();
            if let Some(opts) = b["options"][&id].as_object() {
                for (k, v) in opts {
                    ensure!(
                        option_valid(&p["options"][k], k, v),
                        "请先重置已变更的用户选项 {k}"
                    );
                }
            }
            if let Some(keys) = b["keys"][&id].as_object() {
                ensure!(
                    keys.keys().all(|k| p["actions"].get(k).is_some()),
                    "请先重置已删除动作的绑定"
                );
            }
            if b["enabled"].get(&id).is_none() {
                b["enabled"][&id] = json!(false);
            }
            b["items"][id] = p;
        }
        if let Some(id) = select {
            ensure!(b["items"].get(id).is_some(), "插件未安装");
            if remove {
                for k in ["items", "enabled", "options", "keys"] {
                    b[k].as_object_mut().unwrap().remove(id);
                }
                for a in b["bindings"].as_object_mut().unwrap().values_mut() {
                    a.as_object_mut().unwrap().remove(id);
                }
            } else {
                b["enabled"][id] = json!(true);
            }
        }
        let link = shortcuts
            .map(|s| json!({"patch":{"shortcuts":s}}))
            .unwrap_or_default();
        self.publish_plugin(&before, &b, &link, false, true)
    }
    pub(super) fn undo_plugin(&self, before: &V, after: &V, linked: &V, remote: bool) -> Result<V> {
        ensure!(self.plugin_book()? == *after, "插件已修改，无法撤销");
        self.publish_plugin(after, before, linked, true, remote)
    }
    fn publish_plugin(
        &self,
        before: &V,
        after: &V,
        link: &V,
        undo: bool,
        remote: bool,
    ) -> Result<V> {
        catalog::validate(after).map_err(anyhow::Error::msg)?;
        for (id, source) in after["items"].as_object().unwrap() {
            if before["items"][id] == *source
                && (before["enabled"][id] == true || after["enabled"][id] != true)
                && before["bindings"] == after["bindings"]
            {
                continue;
            }
            for cap in source["requires"].as_array().into_iter().flatten() {
                ensure!(
                    self.plugin_features()
                        .contains(&cap.as_str().unwrap_or_default()),
                    "missing_capability {id} {cap}"
                );
            }
        }
        let (prefs, inverse) = self.linked_shortcuts(link, undo, remote)?;
        ensure!(dump(after).len() <= 4_800_000, "插件目录过大");
        bindings(&prefs["shortcuts"], after)?;
        self.commit(undo,|tx|{
            tx.json(project::CATALOG,after);
            if !empty(&inverse){tx.json("bindings.json",&prefs["shortcuts"]);}
            if self.installed(){self.publish_keys(tx,&prefs,after)?;}
            if remote&&!undo&&(before!=after||!empty(&inverse)){
                self.record(tx,json!({"plugin":true,"before":before,"after":after,"linked":inverse}))?;
            }
            Ok(json!({"enabled":after["enabled"],"revision":hash(after),"bindings":after["bindings"]}))
        })
    }
}

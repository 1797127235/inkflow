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

// A null leaf means remove the override. Options, action keys and application
// bindings are sparse maps, so adjacent edits must remain independent.
fn plugin_delta(from: &V, to: &V) -> V {
    let mut out = json!({});
    for group in ["items", "enabled", "keys", "bindings", "options"] {
        let changed = group_diff(&from[group], &to[group]);
        if matches!(group, "items" | "enabled") {
            if !empty(&changed) {
                out[group] = changed;
            }
            continue;
        }
        let absent = json!({});
        for id in changed.as_object().unwrap().keys() {
            let patch = group_diff(
                from[group].get(id).unwrap_or(&absent),
                to[group].get(id).unwrap_or(&absent),
            );
            if !empty(&patch) {
                out[group][id] = patch;
            }
        }
    }
    out
}

fn restore(target: &mut V, expected: &V, patch: &V) -> Result<()> {
    let changes = patch.as_object().context("插件撤销记录无效")?;
    ensure!(
        expected
            .as_object()
            .is_some_and(|m| m.len() == changes.len()),
        "插件撤销记录不完整"
    );
    for (key, new) in changes {
        let old = expected.get(key).context("插件撤销记录不完整")?;
        ensure!(
            target.get(key).unwrap_or(&V::Null) == old,
            "revision_conflict 插件字段已修改 {key}"
        );
        if new.is_null() {
            target.as_object_mut().context("插件字段缺失")?.remove(key);
        } else {
            target[key] = new.clone();
        }
    }
    Ok(())
}

impl Store {
    pub(super) fn plugin_object(&self, value: &V) -> Result<V> {
        let bytes = serde_json::to_vec(value)?;
        ensure!(
            bytes.len() <= project::PROJECT_LIMIT as usize,
            "插件项目或索引过大"
        );
        let meta = json!({"size":bytes.len(),"sha256":inkflow_plugins::resources::digest(&bytes)});
        if inkflow_plugins::resources::locate(&self.home, &meta).is_ok() {
            inkflow_plugins::resources::verify(&self.home, &meta).map_err(anyhow::Error::msg)?;
            return Ok(meta);
        }
        packages::stage(&self.home, bytes.as_slice())
    }
    // Inline Rune assets are opaque to the catalog. Keep them independently
    // addressable so a script edit reuses the same frame data.
    fn store_project(&self, mut source: V, current: &V) -> Result<V> {
        Self::split_project(&mut source, current, |data| self.plugin_object(data))
    }
    pub(super) fn split_project(
        source: &mut V,
        current: &V,
        put: impl Fn(&V) -> Result<V>,
    ) -> Result<V> {
        let mut assets = json!({});
        if let Some(views) = source.get_mut("views").and_then(V::as_object_mut) {
            for (slot, view) in views {
                if let Some(data) = view
                    .as_object_mut()
                    .context("invalid_view")?
                    .remove("assets")
                {
                    if let Some(digest) = data["reuse"].as_str() {
                        let object = &current["assets"][slot];
                        ensure!(
                            object["sha256"] == digest,
                            "revision_conflict 视图素材已更新"
                        );
                        assets[slot] = object.clone();
                    } else {
                        assets[slot] = put(&data)?;
                    }
                }
            }
        }
        Ok(json!({"source":put(source)?,"assets":assets}))
    }
    fn plugin_index(&self) -> Result<V> {
        let index = match project::index(&self.home, None).map_err(anyhow::Error::msg)? {
            Some(index) => index,
            None => {
                let mut b = project::defaults();
                for &(id, example) in project::EXAMPLES {
                    b["items"][id] =
                        self.store_project(serde_json::from_str(example)?, &V::Null)?;
                }
                b
            }
        };
        Ok(index)
    }
    pub(super) fn plugin_book(&self) -> Result<V> {
        project::directory(&self.home, self.plugin_index()?).map_err(anyhow::Error::msg)
    }
    fn plugin_capabilities(&self) -> V {
        let frontend = self.frontend();
        json!({"frontend":frontend.name(),"features":frontend.plugin_features(),
        "target":{"scope":"action","current":"unknown","view":["rune","auxiliary"],"preedit":"boolean","position":["verified","unknown"],"call":null},"events":project::EVENTS,"triggers":["hold","toggle","press"],"state":true,"playback":true,"imports":true,"batchPublish":true,"resourcePackages":true,"viewReload":true,"diagnostics":true,"websocket":{"schemes":["ws","wss"],"frameBytes":1048576,"queue":8},
        "channels":{"publish":["emit","share"],"invoke":["invoke","reply","finishCall","cancelCall"],"events":["plugin.event","plugin.state","action.call","action.done","action.failed","action.cancelled","channel.failed"]},
        "native":{"target":inkflow_plugins::native::target(),"modes":["exec","session"],"protocol":1,"upload":["upload","fetch","stage"],"surface":{"node":"imeSurface","input":if cfg!(windows){["bgra","d3d12"]}else{["bgra","dma_buf"]},"requiresRendererSupport":true}},"audio":{"formats":["wav","pcm16","float32"],"sampleRate":{"min":8000,"max":192000},
        "whole":true,"chunks":true,"bytes":"Uint8Array","encoding":["toBase64","toHex","TextEncoder"]},
        "http":{"body":["string","Uint8Array","ArrayBuffer","DataView","TypedArray"],"contentType":true,"audioRequestBytes":64<<20},
        "nativeWindows":themes::window_capabilities(),"views":{"task":frontend.task_view(),"window":"rune"}})
    }
    pub fn plugins(&self) -> Result<V> {
        let b = self.plugin_book()?;
        let connections =
            inkflow_plugins::connections(self.input_path().parent().context("missing_work")?);
        let scope = diagnostics::coverage(&self.home);
        let items=b["items"].as_object().unwrap().iter().map(|(id,p)|json!({
            "id":id,"name":p["name"],"enabled":b["enabled"][id]==true,"version":hash(p),"logicVersion":p["$logic"],"runtime":diagnostics::inspect(&self.home,p,&connections,false),"observerFailure":scope["$failures"][id],"matched":scope[id],"imports":p["imports"],"exports":p["exports"],
            "actions":p["actions"],"channels":p["channels"],"keys":b["keys"][id],"events":p["events"],"options":p["options"],
            "settings":project::settings(&b,id)
        })).collect::<Vec<_>>();
        Ok(
            json!({"revision":hash(&b),"upstreamDropped":scope["$upstream"],"items":items,"bindings":b["bindings"],"capabilities":self.plugin_capabilities()}),
        )
    }
    pub fn plugin_diagnostics(&self) -> Result<V> {
        let b = self.plugin_book()?;
        let config =
            inkflow_plugins::connections(self.input_path().parent().context("missing_work")?);
        let mut owners = json!({});
        let mut items = Vec::new();
        let scope = diagnostics::coverage(&self.home);
        let features = self.frontend().plugin_features();
        for (id, p) in b["items"].as_object().unwrap() {
            let mut runtime = diagnostics::inspect(&self.home, p, &config, true);
            if p["views"]["window"].is_object() {
                runtime["windowMemorySample"] =
                    inkflow_services::memory_sample(&self.home, &format!("window-{id}"));
            }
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
            json!({"items":items,"upstreamDropped":scope["$upstream"],"observerFailures":scope["$failures"],"objects":owners,"capabilities":self.plugin_capabilities(),
            "guidance":diagnostics::guidance()}),
        )
    }
    pub fn plugin_read(&self, id: Option<&str>, assets: bool) -> Result<V> {
        let _g = self.lock()?;
        let b = self.plugin_book()?;
        let id = id.context("请指定插件 ID")?;
        let p = b["items"].get(id).context("插件未安装")?;
        let mut source = if assets {
            project::complete(&self.home, p)
        } else {
            project::source(&self.home, p)
        }
        .map_err(anyhow::Error::msg)?;
        if !assets {
            for (slot, object) in p["$object"]["assets"].as_object().unwrap() {
                source["views"][slot]["assets"] = json!({"reuse":object["sha256"]});
            }
        }
        let mut result = json!({"revision":hash(&b),"native":inkflow_plugins::native::describe(p),"logicVersion":p["$logic"],"enabled":b["enabled"][id],"options":b["options"][id],"keys":b["keys"][id]});
        result["plugin"] = source;
        Ok(result)
    }
    pub fn plugin_sdk(&self, part: &str) -> Result<V> {
        Ok(match part {
            "overview" => json!({"capabilities":self.plugin_capabilities(),
                "exchange":self.home.join("exchange"),"connection_file":self.input_path().with_file_name("services.json"),
                "parts":["guide","types","native"],"examples":project::EXAMPLES.iter().map(|(id,_)|format!("example/{id}")).collect::<Vec<_>>(),
                "read":"Use project_sdk with part for details. project_read returns reusable view assets. Keep reuse unchanged on apply or pass include_assets=true to read all images."}),
            "guide" => json!({"authoring":include_str!("../../../plugins/README.md")}),
            "types" => json!({"windowTypes":include_str!("../../../sdk/types.d.ts")}),
            "native" => themes::native_example(),
            _ => {
                let id = part.strip_prefix("example/").context("unknown_part")?;
                let (_, data) = project::EXAMPLES
                    .iter()
                    .find(|(k, _)| *k == id)
                    .context("unknown_example")?;
                serde_json::from_str(data)?
            }
        })
    }
    fn validate_plugin(&self, p: &V, current: &V) -> Result<()> {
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
                        kind != "requires" || self.frontend().plugin_features().contains(&feature),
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
            if let Some(digest) = view["assets"]["reuse"].as_str() {
                ensure!(
                    view["assets"].as_object().is_some_and(|m| m.len() == 1),
                    "invalid_assets"
                );
                let object = &current["assets"][name];
                ensure!(
                    object["sha256"] == digest,
                    "revision_conflict 视图素材已更新"
                );
                // Retain no decoded input after validating this particular view.
                let data =
                    inkflow_plugins::resources::read(&self.home, object, project::PROJECT_LIMIT)
                        .map_err(anyhow::Error::msg)?;
                let assets = serde_json::from_slice(&data)?;
                drop(data);
                self.check_view(p, view, &assets)?;
            } else {
                self.check_view(p, view, &view["assets"])?;
            }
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
    pub fn change_plugins(
        &self,
        sources: Vec<V>,
        activate: bool,
        remove: Option<&str>,
        revision: &str,
        shortcuts: Option<V>,
    ) -> Result<V> {
        self.require("enabled")?;
        ensure!(remove.is_some() || !sources.is_empty(), "empty_batch");
        let mut versions = std::collections::HashMap::new();
        let mut sources = sources;
        let mut existing = None;
        for p in &mut sources {
            // Resolve only an explicit reference to an earlier project in this
            // submission. Persist an exact digest, never a floating reference.
            if let Some(imports) = p.get_mut("imports").and_then(V::as_object_mut) {
                for link in imports.values_mut() {
                    if link["version"] == "batch" {
                        let id = link["plugin"].as_str().context("invalid_import")?;
                        let exact: &String = versions
                            .get(id)
                            .context("batch_provider 请将提供方放在调用方之前")?;
                        link["version"] = json!(exact);
                    }
                }
            }
            if existing.is_none()
                && p["views"]
                    .as_object()
                    .is_some_and(|views| views.values().any(|v| v["assets"]["reuse"].is_string()))
            {
                existing = Some(self.plugin_index()?);
            }
            let current = &existing.as_ref().unwrap_or(&V::Null)["items"]
                [p["id"].as_str().unwrap_or_default()];
            self.validate_plugin(p, current)?;
            let id = p["id"].as_str().unwrap().to_owned();
            ensure!(
                versions.insert(id, project::logic_digest(p)).is_none(),
                "duplicate_plugin {}",
                p["id"]
            );
        }
        drop(existing);
        let _g = self.lock()?;
        self.require("enabled")?;
        let before = self.plugin_book()?;
        ensure!(
            hash(&before) == revision,
            "revision_conflict 请重新读取插件目录"
        );
        let mut b = before.clone();
        for p in sources {
            let id = p["id"].as_str().unwrap().to_owned();
            if activate || b["enabled"].get(&id).is_none() {
                b["enabled"][&id] = json!(activate);
            }
            let entry = self.store_project(p, &before["items"][&id]["$object"])?;
            b["items"][&id] =
                project::metadata(&self.home, &id, entry).map_err(anyhow::Error::msg)?;
        }
        if let Some(id) = remove {
            ensure!(b["items"].get(id).is_some(), "插件未安装");
            for k in ["items", "enabled", "options", "keys"] {
                b[k].as_object_mut().unwrap().remove(id);
            }
            for a in b["bindings"].as_object_mut().unwrap().values_mut() {
                a.as_object_mut().unwrap().remove(id);
            }
        }
        let link = shortcuts
            .map(|s| json!({"patch":{"shortcuts":s}}))
            .unwrap_or_default();
        self.publish_plugin(&before, &b, &link, false, true)
    }
    pub(super) fn undo_plugin(&self, before: &V, after: &V, linked: &V, remote: bool) -> Result<V> {
        let current = self.plugin_book()?;
        let mut index = project::references(&current);
        for (group, patch) in before.as_object().context("撤销记录无效")? {
            match group.as_str() {
                "items" | "enabled" => restore(&mut index[group], &after[group], patch)?,
                "options" | "keys" | "bindings" => {
                    for (id, fields) in patch.as_object().context("撤销字段无效")? {
                        restore(&mut index[group][id], &after[group][id], fields)?;
                        if empty(&index[group][id]) {
                            index[group].as_object_mut().unwrap().remove(id);
                        }
                    }
                }
                _ => bail!("撤销字段无效"),
            }
        }
        let restored = project::directory(&self.home, index).map_err(anyhow::Error::msg)?;
        for (id, source) in restored["items"].as_object().unwrap() {
            if current["items"][id] != *source {
                self.validate_plugin(
                    &project::complete(&self.home, source).map_err(anyhow::Error::msg)?,
                    &V::Null,
                )?;
            }
        }
        self.publish_plugin(&current, &restored, linked, true, remote)
    }
    fn publish_plugin(
        &self,
        before: &V,
        after: &V,
        link: &V,
        undo: bool,
        remote: bool,
    ) -> Result<V> {
        let mut affected = vec![];
        for (id, p) in after["items"].as_object().unwrap() {
            for (name, link) in p["imports"].as_object().into_iter().flatten() {
                for app in std::iter::once("").chain(
                    after["bindings"]
                        .as_object()
                        .unwrap()
                        .keys()
                        .map(String::as_str),
                ) {
                    if let Err(reason) = catalog::provider(after, link, app)
                        && (project::enabled(after, id, app) || reason == "dependency_missing")
                        && (before["items"][id]["imports"][name] != *link
                            || catalog::provider(before, link, app).is_ok()
                            || !project::enabled(before, id, app)
                            || reason == "dependency_missing")
                    {
                        affected.push(json!({"caller":id,"import":name,"provider":link["plugin"],"application":app,"reason":reason}));
                    }
                }
            }
        }
        if let Err(e) = catalog::validate(after) {
            bail!("{e} affected={}", json!(affected));
        }
        for group in ["options", "keys"] {
            for (id, values) in after[group].as_object().unwrap() {
                let source = &after["items"][id];
                for (name, v) in values.as_object().context("无效插件设置")? {
                    ensure!(
                        if group == "keys" {
                            source["actions"].get(name).is_some()
                        } else {
                            option_valid(&source["options"][name], name, v)
                        },
                        "revision_conflict {group}.{id}.{name}"
                    );
                }
            }
        }
        for scope in after["bindings"].as_object().unwrap().values() {
            ensure!(
                scope
                    .as_object()
                    .unwrap()
                    .keys()
                    .all(|id| after["items"].get(id).is_some()),
                "revision_conflict 应用绑定已修改"
            );
        }
        for (id, source) in after["items"].as_object().unwrap() {
            if before["items"][id] == *source
                && (before["enabled"][id] == true || after["enabled"][id] != true)
                && before["bindings"] == after["bindings"]
            {
                continue;
            }
            for cap in source["requires"].as_array().into_iter().flatten() {
                ensure!(
                    self.frontend()
                        .plugin_features()
                        .contains(&cap.as_str().unwrap_or_default()),
                    "missing_capability {id} {cap}"
                );
            }
        }
        let (prefs, inverse) = self.linked_shortcuts(link, undo, remote)?;
        let old = project::references(before);
        let index = project::references(after);
        self.commit(undo, |tx| {
            self.publish_bindings(tx,&prefs,after,&index)?;
            if !empty(&inverse) { tx.json("bindings.json",&prefs["shortcuts"]); }
            if remote && !undo && (before != after || !empty(&inverse)) {
                self.record(tx,json!({"plugin":true,"before":plugin_delta(&index,&old),
                    "after":plugin_delta(&old,&index),"linked":inverse}))?;
            }
            Ok(json!({"enabled":after["enabled"],"revision":hash(after),"bindings":after["bindings"],"affected":affected}))
        })
    }
}

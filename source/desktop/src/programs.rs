//! Personal Rime sources are immutable revisions. Only the small catalog and
//! input.conf change at activation. No paths or native code come from MCP.
use super::*;
use sha2::{Digest, Sha256};
use std::process::{Command, Stdio};
use crate::schemes::PERSONAL;
use inkflow_schema::{parse, write_variants};

const SCOPE: &str = "rime_programs";

fn effective(book: &V, settings: &V) -> V {
    if book["active"] == "" { settings["scheme"].clone() } else { book["active"].clone() }
}

fn revision_of(book: &V, settings: &V) -> String {
    hash(&json!([book, settings["scheme"]]))
}

fn hash(data: &V) -> String {
    format!("{:x}", Sha256::digest(serde_json::to_vec(data).unwrap()))
}
fn key(id: &str) -> bool {
    (1..=48).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}
fn version(id: &str) -> bool {
    id.len() == 64 && id.bytes().all(|b| b.is_ascii_hexdigit())
}

fn merge(dest: &mut V, patch: V) -> Result<()> {
    if let V::Object(map) = patch {
        if !dest.is_object() {
            *dest = json!({});
        }
        for (k, v) in map {
            if let Some(name) = k.strip_suffix("/+") {
                dest[name]
                    .as_array_mut()
                    .context("追加目标必须是列表")?
                    .extend(v.as_array().context("追加内容必须是列表")?.iter().cloned());
            } else {
                merge(&mut dest[k], v)?;
            }
        }
    } else {
        *dest = patch;
    }
    Ok(())
}

fn validate_paths(v: &V) -> Result<()> {
    if let Some(map) = v.as_object() {
        for (k, val) in map {
            ensure!(
                !k.starts_with("__"),
                "请直接提交展开的 YAML，不允许外部引用或部署指令"
            );
            let name = val.as_str().unwrap_or_default();
            match k.as_str() {
                "dictionary" | "prism" | "user_dict" | "db_class" | "opencc_config"
                | "import_preset" => {
                    let path = name.strip_prefix("en_dicts/").unwrap_or(name);
                    ensure!(
                        val.is_string()
                            && !path.contains("..")
                            && path
                                .bytes()
                                .all(|b| b.is_ascii_alphanumeric() || b"_.-".contains(&b)),
                        "无效的 Rime 资源名 {k}"
                    );
                }
                _ => {}
            }
            validate_paths(val)?;
        }
    } else if let Some(list) = v.as_array() {
        for item in list {
            validate_paths(item)?;
        }
    }
    Ok(())
}

fn validate_engine(doc: &V, lua: &V, data: &Path, embedded: bool) -> Result<()> {
    validate_paths(doc)?;
    for field in inkflow_schema::STAGES {
        let list = doc["engine"][field]
            .as_array()
            .with_context(|| format!("缺少 engine/{field} 列表"))?;
        ensure!(
            field == "filters" || !list.is_empty(),
            "engine/{field} 不能为空"
        );
        for entry in list {
            let tag = entry.as_str().context("无效的 Rime 组件名")?;
            ensure!(
                !tag.is_empty() && tag.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"@_*".contains(&b)),
                "无效的组件路径"
            );
            if tag.starts_with("lua_") {
                let module = tag
                    .split('@')
                    .nth(1)
                    .and_then(|s| s.strip_prefix('*'))
                    .context("Lua 组件使用 @*模块名")?;
                ensure!(
                    key(module)
                        && (lua.get(module).is_some()
                            || data.join(format!("lua/{module}.lua")).is_file()),
                    "找不到 Lua 模块 {module}"
                );
            }
        }
    }
    ensure!(
        doc["schema"]["dependencies"].is_null()
            || doc["schema"]["dependencies"]
                .as_array()
                .is_some_and(|a| a.iter().all(|e| e.as_str().is_some_and(key))),
        "无效的方案依赖"
    );
    ensure!(
        doc["translator"]["dictionary"]
            .as_str()
            .is_some_and(|s| (embedded && s == PERSONAL)
                || (key(s) && data.join(format!("build/{s}.table.bin")).is_file())),
        "请使用随包词典或方案内词典"
    );
    Ok(())
}

fn loader(lua: &V) -> Result<String> {
    let modules = lua.as_object().context("Lua 模块格式无效")?;
    ensure!(modules.len() <= 24, "Lua 模块过多");
    let mut text = String::from(include_str!("program_loader.lua"));
    for (id, src) in modules {
        ensure!(
            key(id) && id.starts_with("user_"),
            "个人 Lua 模块名需为 user_ 开头的小写字母、数字或下划线"
        );
        let source = src.as_str().context("Lua 源码必须是文本")?;
        ensure!(
            !source.contains('\0') && !source.trim().is_empty(),
            "Lua 源码无效"
        );
        let mut eq = String::from("=");
        while source.contains(&format!("]{eq}]")) {
            eq.push('=');
        }
        text += &format!("\nadd('{id}',[{eq}[\n{source}\n]{eq}])\n");
    }
    text += "\nfinish()\n";
    Ok(text)
}

// Compile a self-contained Rime code table inside the same revision. Never
// let a submitted dictionary choose filenames or pull files from the host.
fn write_dictionary(dir: &Path, text: &str) -> Result<()> {
    let text = text.replace("\r\n", "\n");
    let (head, rows) = text
        .split_once("\n...\n")
        .context("词典需要以 ... 结束 YAML 头，随后按行提供词条")?;
    let mut header = parse(head)?;
    ensure!(
        !rows.trim().is_empty() && !rows.contains('\0'),
        "缺少方案词条"
    );
    for field in header.as_object().unwrap().keys() {
        ensure!(
            matches!(
                field.as_str(),
                "name"
                    | "version"
                    | "sort"
                    | "columns"
                    | "encoder"
                    | "max_phrase_length"
                    | "min_phrase_weight"
                    | "use_preset_vocabulary"
            ),
            "不支持的内嵌词典字段 {field}"
        );
    }
    validate_paths(&header)?;
    header["name"] = json!(PERSONAL);
    header["use_preset_vocabulary"] = json!(false);
    if header["version"].is_null() {
        header["version"] = json!("1");
    }
    let yaml = format!("---\n{}...\n{rows}\n", dump(&header));
    put(&dir.join(format!("{PERSONAL}.dict.yaml")), yaml)
}

fn deploy_schema(root: &Path, schema: &Path) -> Result<()> {
    let mut command = Command::new(
        root.join("bin/inkflow-rime")
            .with_extension(env::consts::EXE_EXTENSION),
    );
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000);
    }
    let mut child = command
        .current_dir(root.join("data"))
        .arg("--deploy")
        .arg(schema)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    let start = std::time::Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break status;
        }
        if start.elapsed().as_secs() >= 30 {
            let _ = child.kill();
            let _ = child.wait();
            bail!("Rime 部署超时");
        }
        std::thread::sleep(std::time::Duration::from_millis(15));
    };
    ensure!(status.success(), "Rime 编译失败，请检查拼写规则和词典");
    Ok(())
}

fn file_hash(path: &Path) -> Result<String> {
    ensure!(path.symlink_metadata()?.is_file(), "方案文件无效");
    let mut digest = Sha256::new();
    std::io::copy(&mut File::open(path)?, &mut digest)?;
    Ok(format!("{:x}", digest.finalize()))
}

fn source_hashes(dir: &Path) -> Result<V> {
    ensure!(dir.symlink_metadata()?.is_dir() && dir.join("out").symlink_metadata()?.is_dir(),
        "方案目录无效");
    let mut files = json!({});
    for name in ["source.json", "rime.lua"] {
        files[name] = json!(file_hash(&dir.join(name))?);
    }
    for mode in schemes::VARIANTS {
        let name = format!("out/{PERSONAL}{}.schema.yaml", mode.suffix);
        files[name.as_str()] = json!(file_hash(&dir.join(&name))?);
    }
    Ok(files)
}

fn index_hashes(dir: &Path, dictionary: bool) -> Result<V> {
    let mut indexes = json!({});
    for kind in std::iter::once("prism").chain(dictionary.then_some("table")) {
        indexes[kind] = json!(file_hash(&dir.join(format!("out/{PERSONAL}.{kind}.bin")))?);
    }
    Ok(indexes)
}

fn runtime_version(stamp: &str, source: &V) -> String {
    hash(&json!([stamp, include_str!("program_loader.lua"), source]))
}

fn deployed_files(dir: &Path, item: &V, stamp: &str) -> Result<V> {
    let files = source_hashes(dir)?;
    let source = serde_json::from_str(&read(&dir.join("source.json"), 1_200_000)?)?;
    ensure!(item["version"] == runtime_version(stamp, &source), "方案源码或随包资源已变化，请重新部署");
    let dictionary = item["dictionary"] == true;
    let manifest: V = serde_json::from_str(&read(&dir.join("artifacts.json"), 4096)?)?;
    ensure!(manifest["sources"] == files && manifest["indexes"] == index_hashes(dir, dictionary)?,
        "已部署方案的源码、脚本、配置或索引发生变化");
    Ok(files)
}

fn prepare(root: &Path, dir: &Path, source: &V, deployed: &Path) -> Result<(String, bool, V)> {
    let data = root.join("data");
    let base = source["base"].as_str().context("缺少基础方案")?;
    let mut doc = if base == "standalone" {
        json!({})
    } else {
        parse(&template(&data, base)?)?
    };
    merge(
        &mut doc,
        parse(source["yaml"].as_str().context("缺少 YAML")?)?,
    )?;
    doc.as_object_mut().unwrap().remove("__build_info");
    ensure!(
        doc["schema"].is_object()
            && doc["translator"].is_object()
            && (doc["inkflow"].is_null() || doc["inkflow"].is_object()),
        "方案缺少 schema 或 translator"
    );
    doc["schema"]["schema_id"] = json!(PERSONAL);
    doc["schema"]["name"] = source["id"].clone();
    doc["translator"]["prism"] = json!(PERSONAL);
    let full = match &doc["inkflow"]["full"] {
        V::Null => false,
        V::String(value) => value.parse::<bool>().context("inkflow/full 只接受 true 或 false")?,
        _ => bail!("inkflow/full 只接受 true 或 false"),
    };
    doc["inkflow"]["full"] = json!(full);
    let out = dir.join("out");
    fs::create_dir_all(&out)?;
    let dict = source["dict_yaml"].as_str();
    if let Some(text) = dict {
        write_dictionary(dir, text)?;
        doc["translator"]["dictionary"] = json!(PERSONAL);
    }
    if doc["engine"].is_object() && doc["engine"]["filters"].is_null() {
        doc["engine"]["filters"] = json!([]);
    }
    validate_engine(&doc, &source["lua"], &data, dict.is_some())?;
    // Dictionaries and spelling define the learned codes. Display, weights,
    // filters and the worker's Lua module cache belong to the revision only.
    let mut dictionaries = json!({});
    for (name, section) in doc.as_object().unwrap() {
        if section.get("dictionary").is_some() || section.get("user_dict").is_some() {
            dictionaries[name] = json!([section["dictionary"], section["user_dict"], section["db_class"]]);
        }
    }
    let learning = hash(&json!([source["id"], base, dictionaries, source["dict_yaml"],
        doc["speller"]["alphabet"], doc["speller"]["algebra"]]));
    let script = &doc["inkflow"]["output_script"];
    ensure!(script.is_null() || script == "rime", "inkflow/output_script 只接受 rime");
    let rime_script = script == "rime" || doc["engine"]["filters"].as_array().unwrap()
        .iter().any(|f| matches!(f.as_str(), Some("simplifier" | "simplifier@traditionalize")));
    put(&dir.join("source.json"), serde_json::to_vec(source)?)?;
    put(&dir.join("rime.lua"), loader(&source["lua"])?)?;
    // Immutable revisions can be in use by a running Rime worker. Recreate
    // their text for comparison, but never rebuild or replace a mapped index.
    let compile = !deployed.try_exists()?;
    if compile {
        let schema = dir.join(format!("{PERSONAL}.schema.yaml"));
        put(&schema, dump(&doc))?;
        deploy_schema(root, &schema)?;
    }
    let capabilities = write_variants(&out, &doc)?;
    if compile {
        let manifest = json!({
            "sources": source_hashes(dir)?,
            "indexes": index_hashes(dir, dict.is_some())?,
        });
        put(&dir.join("artifacts.json"), dump(&manifest))?;
    }
    Ok((learning, rime_script, capabilities))
}

fn template(data: &Path, id: &str) -> Result<String> {
    let schema = schemes::find(id).and_then(|s| s["schema"].as_str()).context("无效基础方案")?;
    read(&data.join(format!("build/{schema}.schema.yaml")), 512000)
}

fn check_book(book: &V) -> Result<()> {
    let items = book["items"].as_object().context("个人方案目录无效")?;
    let active = book["active"].as_str().context("个人方案选择无效")?;
    ensure!(
        items.len() <= 64 && (active.is_empty() || items.contains_key(active)),
        "个人方案最多保存 64 套，当前方案必须已部署"
    );
    for (id, item) in items {
        ensure!(
            key(id)
                && schemes::find(id).is_none() && id != "standalone"
                && item["version"].as_str().is_some_and(version)
                && item["learning_id"].as_str().is_some_and(version)
                && item["dictionary"].is_boolean()
                && item["lua"].is_boolean()
                && item["base"].as_str().is_some_and(|base| base == "standalone" || schemes::find(base).is_some())
                && item["rime_script"].is_boolean()
                && item["host_entries"].is_boolean()
                && item["capabilities"]["mixed"].is_boolean()
                && item["capabilities"]["learning"].is_boolean()
                && item["name"].as_str().is_some_and(|s| !s.trim().is_empty()
                    && s.len() <= 96
                    && !s.chars().any(char::is_control)),
            "个人方案标识或名称无效"
        );
    }
    Ok(())
}

impl Store {
    pub(super) fn book(&self) -> Result<V> {
        let path = self.home.join("rime.json");
        if !path.try_exists()? {
            return Ok(json!({"active":"","items":{}}));
        }
        let book = serde_json::from_str(&read(&path, 128000).context("无法读取 rime.json")?)
            .context("rime.json 格式无效")?;
        check_book(&book).context("rime.json 个人方案目录无效")?;
        Ok(book)
    }
    fn program_settings(&self) -> Result<V> {
        decode(&self.read_saved("settings.json")?)
    }

    pub fn programs(&self) -> Result<V> {
        let _guard = self.lock()?;
        self.require(SCOPE)?;
        self.program_summary(&self.program_settings()?)
    }

    pub(super) fn program_summary(&self, settings: &V) -> Result<V> {
        let mut book = self.book()?;
        book["revision"] = json!(revision_of(&book, settings));
        book["templates"] = REG["settings"]["scheme"]["enum"].clone();
        book["builtin"] = settings["scheme"].clone();
        book["effective"] = effective(&book, settings);
        book["capabilities"] = Self::capabilities(&book);
        for item in book["items"].as_object_mut().unwrap().values_mut() {
            item["capabilities"]["output_script"] = json!(item["rime_script"] != true);
        }
        Ok(book)
    }
    pub fn program_read(&self, id: &str) -> Result<V> {
        let _guard = self.lock()?;
        self.require(SCOPE)?;
        let book = self.book()?;
        let revision = revision_of(&book, &self.program_settings()?);
        if schemes::find(id).is_some() {
            let yaml = template(&self.active_root().join("resources/rime/data"), id)?;
            return Ok(json!({"revision":revision,"template":id,"yaml":yaml}));
        }
        let v = book["items"][id]["version"]
            .as_str()
            .context("个人方案不存在")?;
        let dir = self.home.join("rime").join(v);
        let mut source: V = serde_json::from_str(&read(&dir.join("source.json"), 1_200_000)?)?;
        ensure!(source["id"] == id, "个人方案标识无效");
        source["name"] = book["items"][id]["name"].clone();
        source["host_entries"] = book["items"][id]["host_entries"].clone();
        Ok(json!({"revision":revision,"source":source}))
    }
    pub(super) fn capabilities(book: &V) -> V {
        let id = book["active"].as_str().unwrap();
        let item = &book["items"][id];
        let mut capabilities: V = if id.is_empty() {
            schemes::BUILTIN_CAPABILITIES.into_iter().map(|key| (key.to_owned(), V::Bool(true))).collect()
        } else {
            item["capabilities"].clone()
        };
        capabilities["output_script"] = json!(item["rime_script"] != true);
        capabilities
    }

    pub(super) fn program_lines(book: &V) -> String {
        let id = book["active"].as_str().unwrap();
        if id.is_empty() {
            return String::new();
        }
        let item = &book["items"][id];
        let rev = item["version"].as_str().unwrap();
        let host = item["host_entries"] == true;
        let mixed = item["capabilities"]["mixed"] == true;
        let learn = item["capabilities"]["learning"] == true;
        let learning = item["learning_id"].as_str().unwrap();
        let script = item["rime_script"] == true;
        format!("rime_program={rev}\nrime_learning_id={learning}\nrime_script={}\nrime_host_entries={}\nrime_supports_mixed={}\nrime_supports_learning={}\n",
            script as u8, host as u8, mixed as u8, learn as u8)
    }

    fn publish_program(
        &self,
        before: &V,
        after: &V,
        remote: bool,
        undo: bool,
        staged: Option<(&str, &Path)>,
    ) -> Result<V> {
        check_book(after)?;
        let settings = self.program_settings()?;
        let id = after["active"].as_str().unwrap();
        let mut result = json!({
            "capabilities": Self::capabilities(after),
            "applied": before != after, "active": id, "effective": effective(after, &settings),
            "revision": revision_of(after, &settings)
        });
        let changed = Self::program_lines(before) != Self::program_lines(after);
        // A new revision may be saved without selecting it. A selection or
        // undo, on the other hand, can only reference files already on disk.
        if let Some((target, folder)) = staged {
            let item = &after["items"][target];
            let digest = item["version"].as_str().context("方案版本无效")?;
            let stamp = read(&self.active_root().join("resources/rime/version"), 128)?;
            let dest = self.home.join("rime").join(digest);
            if dest.try_exists()? {
                ensure!(
                    deployed_files(&dest, item, &stamp)? == source_hashes(folder)?,
                    "已部署方案文件发生变化"
                );
            } else {
                deployed_files(folder, item, &stamp)?;
                fs::create_dir_all(dest.parent().unwrap())?;
                fs::rename(folder, &dest)?;
            }
        } else {
            for (key, item) in after["items"].as_object().unwrap() {
                if !(changed && key == id) && before["items"][key.as_str()] == *item {
                    continue;
                }
                let dir = self.home.join("rime").join(item["version"].as_str().unwrap());
                let stamp = read(&self.active_root().join("resources/rime/version"), 128)?;
                deployed_files(&dir, item, &stamp)?;
            }
        }
        if before == after {
            return Ok(result);
        }
        if changed {
            result["takes_effect"] = json!("next_composition");
        }
        self.commit(undo, |tx| {
            tx.json("rime.json", after);
            if remote && !undo {
                self.record(tx, json!({"program":true,"before":before,"after":after}))?;
            }
            if changed {
                Self::publish_input(tx, &self.prefs()?, after);
            }
            Ok(())
        })?;
        Ok(result)
    }
    pub(super) fn undo_program(&self, before: &V, after: &V, remote: bool) -> Result<V> {
        if remote {
            self.require(SCOPE)?;
        }
        check_book(before)?;
        check_book(after)?;
        let current = self.book()?;
        let mut next = current.clone();
        if before["active"] != after["active"] {
            ensure!(current["active"] == after["active"], "当前选择已变化");
            for book in [before, after] {
                let id = book["active"].as_str().unwrap();
                ensure!(current["items"][id] == after["items"][id], "选择关联的方案已经变化");
            }
            next["active"] = before["active"].clone();
        }
        let items = next["items"].as_object_mut().unwrap();
        for id in before["items"].as_object().context("记录已损坏")?.keys()
            .chain(after["items"].as_object().context("记录已损坏")?.keys()) {
            if before["items"][id] == after["items"][id] { continue; }
            ensure!(current["items"][id] == after["items"][id], "个人方案已变化，未覆盖后续修改");
            if before["items"][id].is_null() {
                items.remove(id);
            } else {
                items.insert(id.clone(), before["items"][id].clone());
            }
        }
        self.publish_program(&current, &next, remote, true, None)
    }
    pub fn select_program(
        &self,
        id: &str,
        revision: &str,
        remove: bool,
        remote: bool,
    ) -> Result<V> {
        let _guard = self.lock()?;
        if remote {
            self.require(SCOPE)?;
        }
        let book = self.book()?;
        ensure!(revision == revision_of(&book, &self.program_settings()?), "方案已变化，请重新读取");
        ensure!(
            (id.is_empty() && !remove) || book["items"].get(id).is_some(),
            "个人方案不存在"
        );
        let mut next = book.clone();
        if remove {
            next["items"].as_object_mut().unwrap().remove(id);
            if next["active"] == id {
                next["active"] = json!("");
            }
        } else {
            next["active"] = json!(id);
        }
        self.publish_program(&book, &next, remote, false, None)
    }

    // Build without holding the preferences lock. Only publish if the
    // authorization, catalog and bundled resources still match the request.
    pub fn apply_program(&self, source: V, activate: bool, revision: &str) -> Result<V> {
        let before = {
            let _guard = self.lock()?;
            self.require(SCOPE)?;
            let book = self.book()?;
            ensure!(revision_of(&book, &self.program_settings()?) == revision, "方案已变化，请重新读取");
            book
        };
        let id = source["id"].as_str().context("缺少个人方案标识")?;
        ensure!(
            serde_json::to_vec(&source)?.len() <= 512000,
            "个人方案超过 512 KB"
        );
        let root = self.active_root().join("resources/rime");
        let stamp = read(&root.join("version"), 128)?;
        // The display name belongs to the catalog, not the immutable runtime
        // or the directory used by Rime learning.
        let mut runtime = source.clone();
        let fields = runtime.as_object_mut().context("方案格式无效")?;
        fields.remove("name");
        fields.remove("host_entries");
        let digest = runtime_version(&stamp, &runtime);
        let mut next = before.clone();
        next["items"][id] = json!({
            "version":digest, "name":source["name"], "base":source["base"],
            "host_entries":source["host_entries"], "lua":!empty(&source["lua"]),
            "dictionary":source["dict_yaml"].is_string()
        });
        if activate {
            next["active"] = json!(id);
        }
        ensure!(key(id) && schemes::find(id).is_none() && id != "standalone", "无效个人方案标识");
        let temp = tempfile::tempdir_in(&self.home)?;
        let folder = temp.path().join("scheme");
        let dest = self.home.join("rime").join(&digest);
        let (learning, script, capabilities) = prepare(&root, &folder, &runtime, &dest)?;
        next["items"][id]["capabilities"] = capabilities;
        next["items"][id]["learning_id"] = json!(learning);
        next["items"][id]["rime_script"] = json!(script);

        let _guard = self.lock()?;
        self.require(SCOPE)?;
        ensure!(
            revision_of(&self.book()?, &self.program_settings()?) == revision
                && read(&root.join("version"), 128)? == stamp,
            "方案或资源已变化，请重新读取后提交"
        );
        self.publish_program(&before, &next, true, false, Some((id, &folder)))
    }
}

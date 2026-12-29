//! Personal Rime sources are immutable revisions. Only the small catalog and
//! input.conf change at activation. No paths or native code come from MCP.
use super::*;
use sha2::{Digest, Sha256};
use std::process::{Command, Stdio};
use crate::schemes::PERSONAL;
use inkflow_schema::{parse, write_variants};

fn effective(book: &V, settings: &V) -> V {
    if book["active"] == "" { settings["scheme"].clone() } else { book["active"].clone() }
}

fn revision_of(book: &V, settings: &V) -> String {
    hash(&json!([book, settings["scheme"]]))
}

pub(super) use inkflow_plugins::catalog::version as hash;
pub(super) use inkflow_plugins::project::valid_id as key;
pub(super) fn validate_jobs(jobs: &V) -> Result<()> {
    ensure!(
        jobs.to_string().len() <= 65536,
        "服务配置和脚本合计超过 64 KiB"
    );
    let services = jobs["services"]
        .as_object()
        .context("services 需要按 ID 命名")?;
    let scripts = jobs["scripts"]
        .as_object()
        .context("scripts 需要按 ID 命名")?;
    for (id, service) in services {
        let url = service["url"].as_str().context("服务缺少 url")?;
        ensure!(
            key(id)
                && (url.starts_with("https://") || url.starts_with("http://"))
                && service
                    .as_object()
                    .is_some_and(|o| o.keys().all(|k| matches!(
                        k.as_str(),
                        "url" | "method" | "timeout_ms" | "content_type" | "requiresConnection"
                    )))
                && matches!(
                    service.get("method").map(V::as_str),
                    None | Some(Some("GET" | "POST" | "PUT" | "PATCH"))
                )
                && service
                    .get("timeout_ms")
                    .is_none_or(|v| v.as_u64().is_some_and(|n| (100..=15000).contains(&n)))
                && service.get("content_type").is_none_or(V::is_string)
                && service.get("requiresConnection").is_none_or(V::is_boolean),
            "服务 {id} 参数无效"
        );
    }
    for (id, code) in scripts {
        ensure!(
            key(id)
                && !services.contains_key(id)
                && code.as_str().is_some_and(|v| !v.trim().is_empty()),
            "脚本 {id} 无效或与服务同名"
        );
    }
    Ok(())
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
    validate_references(v, &serde_json::Map::new())
}
fn validate_references(v: &V, fragments: &serde_json::Map<String, V>) -> Result<()> {
    if let Some(map) = v.as_object() {
        for (k, val) in map {
            if k == "__include" {
                let (name, path) = val
                    .as_str()
                    .and_then(|s| s.split_once(":/"))
                    .context("引用格式应为 part_name:/section")?;
                ensure!(
                    fragments.contains_key(name)
                        && path
                            .bytes()
                            .all(|b| b.is_ascii_alphanumeric() || b"_/-".contains(&b)),
                    "未声明或无效的方案片段 {name}"
                );
                continue;
            }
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
            validate_references(val, fragments)?;
        }
    } else if let Some(list) = v.as_array() {
        for item in list {
            validate_references(item, fragments)?;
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
    for dependency in doc["schema"]["dependencies"]
        .as_array()
        .into_iter()
        .flatten()
    {
        let id = dependency.as_str().unwrap();
        ensure!(
            data.join(format!("build/{id}.schema.yaml")).is_file(),
            "缺少方案依赖 {id}"
        );
    }
    if doc["translator"]["dictionary"].is_null() {
        ensure!(
            !doc["engine"]["translators"]
                .as_array()
                .unwrap()
                .iter()
                .any(|v| matches!(v.as_str(), Some("script_translator" | "table_translator"))),
            "主译码器需要词典"
        );
        return Ok(());
    }
    ensure!(
        doc["translator"]["dictionary"]
            .as_str()
            .is_some_and(|s| (embedded && s == PERSONAL)
                || (key(s) && data.join(format!("build/{s}.table.bin")).is_file())),
        "请使用随包词典或方案内词典"
    );
    Ok(())
}

fn loader(lua: &V, data: &Path, resources: &V) -> Result<String> {
    let modules = lua.as_object().context("Lua 模块格式无效")?;
    ensure!(modules.len() <= 24, "Lua 模块过多");
    let mut text = String::from(include_str!("program_loader.lua"));
    let resources = resources.as_object().context("data 需要按 ID 提供文本")?;
    for (id, value) in resources {
        let data = value.as_str().context("data 资源必须是文本")?;
        ensure!(key(id) && !data.contains('\0'), "无效的 data 资源");
        let mut eq = String::from("=");
        while data.contains(&format!("]{eq}]")) {
            eq.push('=');
        }
        text += &format!("\nresources['{id}']=string.sub([{eq}[\n{data}\n]{eq}],1,-2)\n");
    }
    for (id, src) in modules {
        ensure!(
            key(id)
                && !matches!(
                    id.as_str(),
                    "os" | "io"
                        | "math"
                        | "package"
                        | "utf8"
                        | "string"
                        | "table"
                        | "debug"
                        | "coroutine"
                        | "rime"
                )
                && !data.join(format!("lua/{id}.lua")).exists(),
            "无效或冲突的 Lua 模块名 {id}"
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
fn write_dictionary(
    dir: &Path,
    name: &str,
    text: &str,
    tables: &serde_json::Map<String, V>,
) -> Result<()> {
    let text = text.replace("\r\n", "\n");
    let (head, rows) = text
        .split_once("\n...\n")
        .context("词典需要以 ... 结束 YAML 头，随后按行提供词条")?;
    let mut header = parse(head)?;
    ensure!(
        (!rows.trim().is_empty() || !tables.is_empty()) && !rows.contains('\0'),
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
                    | "import_tables"
                    | "encoder"
                    | "max_phrase_length"
                    | "min_phrase_weight"
                    | "use_preset_vocabulary"
            ),
            "不支持的内嵌词典字段 {field}"
        );
    }
    validate_paths(&header)?;
    if let Some(imports) = header.get("import_tables") {
        for entry in imports.as_array().context("import_tables 需要列表")? {
            let id = entry.as_str().context("无效的词表 ID")?;
            ensure!(tables.contains_key(id), "缺少导入词表 {id}");
        }
    } else {
        ensure!(tables.is_empty(), "主词典需在 import_tables 中声明导入表");
    }
    header["name"] = json!(name);
    header["use_preset_vocabulary"] = json!(false);
    if header["version"].is_null() {
        header["version"] = json!("1");
    }
    let yaml = format!("---\n{}...\n{rows}\n", dump(&header));
    put(&dir.join(format!("{name}.dict.yaml")), yaml)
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
    ensure!(
        status.success(),
        "Rime 部署器退出 {status}，请检查 YAML 引用、拼写规则和词典"
    );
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
    for name in ["source.json", "rime.lua", "expanded.json"] {
        files[name] = json!(file_hash(&dir.join(name))?);
    }
    for mode in schemes::VARIANTS {
        let name = format!("out/{PERSONAL}{}.schema.yaml", mode.suffix);
        files[name.as_str()] = json!(file_hash(&dir.join(&name))?);
    }
    Ok(files)
}

fn index_hashes(dir: &Path, dictionary: bool, prism: bool) -> Result<V> {
    let mut indexes = json!({});
    for kind in prism
        .then_some("prism")
        .into_iter()
        .chain(dictionary.then_some("table"))
    {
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
    ensure!(
        manifest["sources"] == files
            && manifest["indexes"]
                == index_hashes(dir, dictionary, manifest["indexes"].get("prism").is_some())?,
        "已部署方案的源码、脚本、配置或索引发生变化"
    );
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
    if base == "standalone" && doc["translator"].is_null() {
        doc["translator"] = json!({});
    }
    ensure!(
        doc["schema"].is_object()
            && doc["translator"].is_object()
            && (doc["inkflow"].is_null() || doc["inkflow"].is_object()),
        "方案缺少 schema 或 translator"
    );
    doc["schema"]["schema_id"] = json!(PERSONAL);
    doc["schema"]["name"] = source["id"].clone();
    if source["dict_yaml"].is_string() || doc["translator"]["dictionary"].is_string() {
        doc["translator"]["prism"] = json!(PERSONAL);
    }
    let full = match &doc["inkflow"]["full"] {
        V::Null => false,
        V::String(value) => value.parse::<bool>().context("inkflow/full 只接受 true 或 false")?,
        _ => bail!("inkflow/full 只接受 true 或 false"),
    };
    doc["inkflow"]["full"] = json!(full);
    let out = dir.join("out");
    fs::create_dir_all(&out)?;
    let dict = source["dict_yaml"].as_str();
    let tables = source["dict_tables"]
        .as_object()
        .context("dict_tables 缺少名称")?;
    ensure!(
        tables.len() <= 24 && (dict.is_some() || tables.is_empty()),
        "附表过多或缺少主词典"
    );
    for (id, text) in tables {
        ensure!(
            key(id) && id != PERSONAL && !data.join(format!("{id}.dict.yaml")).exists(),
            "导入词表名冲突"
        );
        write_dictionary(
            dir,
            id,
            text.as_str().context("缺少词表内容")?,
            &serde_json::Map::new(),
        )?;
    }
    if let Some(text) = dict {
        write_dictionary(dir, PERSONAL, text, tables)?;
        doc["translator"]["dictionary"] = json!(PERSONAL);
    }
    if doc["engine"].is_object() && doc["engine"]["filters"].is_null() {
        doc["engine"]["filters"] = json!([]);
    }
    let fragments = source["fragments"]
        .as_object()
        .context("fragments 必须是命名 YAML 集合")?;
    ensure!(fragments.len() <= 24, "YAML 文件过多");
    for (name, text) in fragments {
        ensure!(
            key(name) && name.starts_with("part_"),
            "YAML 片段名称使用 part_ 前缀"
        );
        let part = parse(text.as_str().context("缺少片段源码")?)?;
        validate_paths(&part)?;
        put(&dir.join(format!("{name}.yaml")), dump(&part))?;
    }
    // Let librime resolve the local files, then build all variants from its output.
    // Keep that expanded document so script-only edits never recompile the dictionary.
    let compile = !deployed.try_exists()?;
    let expanded = "expanded.json";
    validate_references(&doc, fragments)?;
    if compile {
        let schema = dir.join(format!("{PERSONAL}.schema.yaml"));
        put(&schema, dump(&doc))?;
        deploy_schema(root, &schema)?;
    }
    if !fragments.is_empty() {
        doc = if compile {
            let mut result = parse(&read(
                &out.join(format!("{PERSONAL}.schema.yaml")),
                2_000_000,
            )?)?;
            result.as_object_mut().unwrap().remove("__build_info");
            result
        } else {
            serde_json::from_str(&read(&deployed.join(expanded), 2_000_000)?)?
        };
    }
    put(&dir.join(expanded), dump(&doc))?;
    validate_engine(&doc, &source["lua"], &data, dict.is_some())?;
    // Dictionaries and spelling define the learned codes. Display, weights,
    // filters and the worker's Lua module cache belong to the revision only.
    let mut dictionaries = json!({});
    for (name, section) in doc.as_object().unwrap() {
        if section.get("dictionary").is_some() || section.get("user_dict").is_some() {
            dictionaries[name] = json!([section["dictionary"], section["user_dict"], section["db_class"]]);
        }
    }
    let learning = hash(&json!([
        source["id"],
        base,
        dictionaries,
        source["dict_yaml"],
        source["dict_tables"],
        doc["speller"]["alphabet"],
        doc["speller"]["algebra"]
    ]));
    let script = &doc["inkflow"]["output_script"];
    ensure!(script.is_null() || script == "rime", "inkflow/output_script 只接受 rime");
    let custom_output = script == "rime";
    put(&dir.join("source.json"), serde_json::to_vec(source)?)?;
    put(
        &dir.join("rime.lua"),
        loader(&source["lua"], &data, &source["data"])?,
    )?;
    let capabilities = write_variants(&out, &doc)?;
    if compile {
        let manifest = json!({
            "sources": source_hashes(dir)?,
            "indexes": index_hashes(dir, dict.is_some(),doc["translator"]["dictionary"].is_string())?,
        });
        put(&dir.join("artifacts.json"), dump(&manifest))?;
    }
    Ok((learning, custom_output, capabilities))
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
    for (app, binding) in book["bindings"].as_object().context("缺少应用绑定目录")? {
        ensure!(
            valid_app(app)
                && (binding["theme"].is_null()
                    || binding["theme"].as_str().is_some_and(themes::id))
                && (binding["scheme"].is_null()
                    || binding["scheme"]
                        .as_str()
                        .is_some_and(|id| items.contains_key(id) || schemes::find(id).is_some())),
            "应用 {app} 的方案或主题无效，请先解除绑定"
        );
    }
    for (id, item) in items {
        validate_jobs(&item["jobs"])?;
        ensure!(
            key(id)
                && schemes::find(id).is_none() && id != "standalone"
                && item["version"].as_str().is_some_and(version)
                && item["learning_id"].as_str().is_some_and(version)
                && item["dictionary"].is_boolean()
                && item["lua"].is_boolean()
                && item["base"].as_str().is_some_and(|base| base == "standalone" || schemes::find(base).is_some())
                && item["custom_output"].is_boolean()
                && item["use_entries"].is_boolean()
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
            return Ok(json!({"active":"","items":{},"bindings":{}}));
        }
        let book = serde_json::from_str(&read(&path, 2_000_000).context("无法读取 rime.json")?)
            .context("rime.json 格式无效")?;
        check_book(&book).context("rime.json 个人方案目录无效")?;
        Ok(book)
    }
    fn program_settings(&self) -> Result<V> {
        decode(&self.read_saved("preferences.json")?)
    }

    pub fn rime_inventory(&self) -> Result<V> {
        let _guard = self.lock()?;
        self.require("enabled")?;
        let root = self.active_root().join("resources/rime");
        let data = root.join("data");
        let names = |folder: &str, suffix: &str| -> Result<Vec<String>> {
            let mut files = Vec::new();
            for file in fs::read_dir(data.join(folder))? {
                let file = file?;
                if file.file_type()?.is_file()
                    && let Some(name) = file
                        .file_name()
                        .to_str()
                        .and_then(|n| n.strip_suffix(suffix))
                {
                    files.push(name.to_owned());
                }
            }
            files.sort();
            Ok(files)
        };
        let book = self.book()?;
        let mut references = json!({});
        for (id, item) in book["items"].as_object().unwrap() {
            for field in ["services", "scripts"] {
                references[id][field] = json!(
                    item["jobs"][field]
                        .as_object()
                        .unwrap()
                        .keys()
                        .collect::<Vec<_>>()
                );
            }
        }
        let info = parse(&template(&data, "quanpin")?)?;
        Ok(
            json!({"resource_revision":read(&root.join("version"),128)?,"rime_version":info["__build_info"]["rime_version"],
            "schemas":names("build",".schema.yaml")?,"tables":names("build",".table.bin")?,
            "opencc":names("opencc",".json")?,"lua_components":names("lua",".lua")?,
            "template_engine":info["engine"],"variant_suffixes":schemes::VARIANTS.map(|m|m.suffix),
            "service_references":references,
            "connection_file":self.input_path().with_file_name("services.json")}),
        )
    }

    pub fn programs(&self) -> Result<V> {
        let _guard = self.lock()?;
        self.require("enabled")?;
        let mut summary = self.program_summary(&self.program_settings()?)?;
        if self.require("applications").is_err() {
            summary.as_object_mut().unwrap().remove("bindings");
        } else if self.require("themes").is_err() {
            for route in summary["bindings"].as_object_mut().unwrap().values_mut() {
                route.as_object_mut().unwrap().remove("theme");
            }
        }
        Ok(summary)
    }

    pub(super) fn program_summary(&self, settings: &V) -> Result<V> {
        let mut book = self.book()?;
        book["revision"] = json!(revision_of(&book, settings));
        book["templates"] = REG["settings"]["scheme"]["enum"].clone();
        book["builtin"] = settings["scheme"].clone();
        book["effective"] = effective(&book, settings);
        book["capabilities"] = Self::capabilities(&book);
        for item in book["items"].as_object_mut().unwrap().values_mut() {
            item["work_version"] = json!(hash(item));
            item.as_object_mut().unwrap().remove("jobs");
            item["capabilities"]["output_script"] = json!(item["custom_output"] != true);
        }
        Ok(book)
    }
    pub fn program_read(&self, id: &str, requested: Option<&str>) -> Result<V> {
        let _guard = self.lock()?;
        self.require("enabled")?;
        let book = self.book()?;
        let revision = revision_of(&book, &self.program_settings()?);
        if schemes::find(id).is_some() {
            ensure!(requested.is_none(), "内置模板没有个人版本");
            let yaml = template(&self.active_root().join("resources/rime/data"), id)?;
            return Ok(json!({"revision":revision,"template":id,"yaml":yaml}));
        }
        let mut versions = Vec::new();
        let mut selected = None;
        let history = self.history()?;
        for item in std::iter::once(&book["items"][id]).chain(
            history
                .iter()
                .rev()
                .filter(|entry| entry["program"] == true)
                .map(|entry| &entry["before"]["items"][id]),
        ) {
            if !item["version"].as_str().is_some_and(version) {
                continue;
            }
            let stamp = hash(item);
            if selected.is_none() && requested.is_none_or(|r| r == stamp) {
                selected = Some(item);
            }
            if !versions.contains(&stamp) {
                versions.push(stamp);
            }
        }
        let item = selected.context("当前目录和撤销历史中找不到该方案版本")?;
        let v = item["version"].as_str().unwrap();
        let dir = self.home.join("rime").join(v);
        let mut source: V = serde_json::from_str(&read(&dir.join("source.json"), 1_200_000)?)?;
        ensure!(source["id"] == id, "个人方案标识无效");
        source["name"] = item["name"].clone();
        source["use_entries"] = item["use_entries"].clone();
        let jobs = &item["jobs"];
        source["services"] = jobs["services"].clone();
        source["scripts"] = jobs["scripts"].clone();
        let effective = read(&dir.join(format!("out/{PERSONAL}.schema.yaml")), 2_000_000)?;
        Ok(
            json!({"revision":revision,"source":source,"effective_yaml":effective,
            "versions":versions,"version":hash(item),"engine_revision":v,"jobs_revision":hash(jobs)}),
        )
    }
    pub(super) fn capabilities(book: &V) -> V {
        let id = book["active"].as_str().unwrap();
        let item = &book["items"][id];
        let mut capabilities: V = if id.is_empty() {
            schemes::BUILTIN_CAPABILITIES.into_iter().map(|key| (key.to_owned(), V::Bool(true))).collect()
        } else {
            item["capabilities"].clone()
        };
        capabilities["output_script"] = json!(item["custom_output"] != true);
        capabilities
    }

    pub(super) fn program_lines(book: &V) -> String {
        let mut items = json!({});
        let active = book["active"].as_str().unwrap();
        if active.is_empty() && empty(&book["bindings"]) {
            return String::new();
        }
        for id in std::iter::once(active).chain(
            book["bindings"]
                .as_object()
                .into_iter()
                .flat_map(|m| m.values())
                .filter_map(|binding| binding["scheme"].as_str()),
        ) {
            if let Some(item) = book["items"].get(id) {
                items[id] = item.clone()
            }
        }
        let routes = json!({"active":active,"bindings":book["bindings"],"items":items});
        format!("rime_routes={routes}\n")
    }

    pub fn bind_program(
        &self,
        app: &str,
        scheme: Option<&str>,
        theme: Option<&str>,
        revision: &str,
    ) -> Result<V> {
        let _guard = self.lock()?;
        self.require("applications")?;
        ensure!(valid_app(app), "无效应用标识");
        let before = self.book()?;
        ensure!(
            revision_of(&before, &self.program_settings()?) == revision,
            "方案已变化，请重新读取"
        );
        let mut after = before.clone();
        if theme.is_some() || before["bindings"][app]["theme"].is_string() {
            self.require("themes")?;
        }
        if let Some(id) = theme {
            self.files(id)?;
            ensure!(
                !self.installed() || self.theme_dir(id).is_dir(),
                "主题尚未发布"
            );
        }
        if theme.is_none() && scheme.is_none() {
            after["bindings"].as_object_mut().unwrap().remove(app);
        } else {
            after["bindings"][app] = json!({"theme":theme,"scheme":scheme});
        }
        self.publish_program(&before, &after, true, false, None, &V::Null)
    }

    // Stage related works under the same lock, history entry and publication journal.
    pub(super) fn linked_shortcuts(&self, link:&V, undo:bool, remote:bool)->Result<(V,V)> {
        let old = self.prefs()?;
        let Some(patch)=link.get("patch") else {return Ok((old,json!({})));};
        if undo {
            for (key,value) in link["expected"]["shortcuts"].as_object().context("快捷键记录无效")? {
                ensure!(old["shortcuts"][key]==*value,"快捷键已被修改");
            }
        }
        let (new,delta)=self.prepare_patch(&old,patch,remote)?;
        let inverse=if empty(&delta){json!({})}else{json!({"patch":diff(&new,&old),"expected":delta})};
        Ok((new,inverse))
    }
    fn linked_works(&self, tx: &mut Publication, link: &V, undo: bool, remote: bool) -> Result<V> {
        let mut inverse = json!({});
        if link.get("patch").is_some() {
            let (new,changes) = self.linked_shortcuts(link,undo,remote)?;
            if let Some(delta) = changes.get("expected") {
                self.publish(tx, &new, delta)?;
                inverse = changes;
            }
        }
        if let Some(theme) = link.get("theme") {
            if remote {
                self.require("themes")?;
            }
            let active = self.current()?;
            let old = self.files(&active)?;
            if undo {
                ensure!(
                    themes::revision(&active, &old) == theme["after"],
                    "当前主题已变化"
                );
                if theme["previous"].is_object() {
                    let files = self.expand_ui(theme["previous"].clone())?;
                    self.replace_theme(tx, &active, &old, &files)?;
                }
                let id = theme["before"]["id"].as_str().context("主题记录无效")?;
                if id != active {
                    let files = self.files(id)?;
                    ensure!(
                        themes::revision(id, &files) == theme["before"],
                        "原主题已变化"
                    );
                    self.select(tx, id, &files)?;
                }
            } else {
                let files = &theme["files"];
                let key = theme["id"]
                    .as_str()
                    .map(str::to_owned)
                    .unwrap_or_else(|| format!("studio-{:016x}", timestamp() as u64));
                let previous = if theme["id"].is_string() {
                    let previous = self.files(&key)?;
                    ensure!(
                        themes::revision(&key, &previous)["revision"] == theme["revision"],
                        "主题版本已变化"
                    );
                    self.replace_theme(tx, &key, &previous, files)?;
                    self.ui_snapshot(previous)?
                } else {
                    ensure!(
                        !self.theme_dir(&key).try_exists()?
                            && !self.home.join("themes").join(&key).try_exists()?,
                        "主题已存在"
                    );
                    self.stage_theme(tx, true, &key, files)?;
                    V::Null
                };
                self.select(tx, &key, files)?;
                inverse["theme"] = json!({"before":themes::revision(&active,&old),"after":themes::revision(&key,files),"previous":previous});
            }
        }
        Ok(inverse)
    }

    fn publish_program(
        &self,
        before: &V,
        after: &V,
        remote: bool,
        undo: bool,
        staged: Option<(&str, &Path)>,
        linked: &V,
    ) -> Result<V> {
        check_book(after)?;
        ensure!(after.to_string().len() <= 1_000_000, "方案目录过大");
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
        if before == after && empty(linked) {
            return Ok(result);
        }
        if changed {
            result["takes_effect"] = json!("next_composition");
        }
        self.commit(undo, |tx| {
            let inverse = self.linked_works(tx, linked, undo, remote)?;
            if let Some(theme) = inverse.get("theme") {
                result["theme"] = theme["after"].clone();
            }
            result["applied"] = json!(before != after || !empty(&inverse));
            tx.json("rime.json", after);
            if remote && !undo && result["applied"] == true {
                self.record(
                    tx,
                    json!({"program":true,"linked":inverse,"before":before,"after":after}),
                )?;
            }
            if changed {
                Self::publish_input(tx, &self.prefs()?, after);
            }
            Ok(())
        })?;
        Ok(result)
    }
    pub(super) fn undo_program(
        &self,
        before: &V,
        after: &V,
        remote: bool,
        linked: &V,
    ) -> Result<V> {
        if remote {
            self.require("enabled")?;
        }
        check_book(before)?;
        check_book(after)?;
        ensure!(after.to_string().len() <= 1_000_000, "方案目录过大");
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
        if before["bindings"] != after["bindings"] {
            if remote {
                self.require("applications")?;
                if [before, after].iter().any(|book| {
                    book["bindings"]
                        .as_object()
                        .unwrap()
                        .iter()
                        .any(|(app, entry)| {
                            entry["theme"].is_string()
                                && before["bindings"][app] != after["bindings"][app]
                        })
                }) {
                    self.require("themes")?;
                }
            }
            ensure!(current["bindings"] == after["bindings"], "应用绑定已变化");
            next["bindings"] = before["bindings"].clone();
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
        self.publish_program(&current, &next, remote, true, None, linked)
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
            self.require("enabled")?;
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
        self.publish_program(&book, &next, remote, false, None, &V::Null)
    }

    // Build without holding the preferences lock. Only publish if the
    // authorization, catalog and bundled resources still match the request.
    pub fn apply_program(
        &self,
        source: V,
        activate: bool,
        revision: &str,
        linked: &V,
    ) -> Result<V> {
        let before = {
            let _guard = self.lock()?;
            self.require("enabled")?;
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
        let jobs = json!({"services":fields.remove("services").unwrap_or(json!({})),
            "scripts":fields.remove("scripts").unwrap_or(json!({}))});
        validate_jobs(&jobs)?;
        for (name, code) in jobs["scripts"].as_object().unwrap() {
            psychoscript::Runtime::make()
                .compile(code.as_str().unwrap())
                .map_err(|error| anyhow::anyhow!("PsychoScript 模块 {name} 编译失败 {error:?}"))?;
        }
        fields.remove("name");
        fields.remove("use_entries");
        let digest = runtime_version(&stamp, &runtime);
        let mut next = before.clone();
        next["items"][id] = json!({
            "jobs":jobs, "version":digest, "name":source["name"], "base":source["base"],
            "use_entries":source["use_entries"], "lua":!empty(&source["lua"]),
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
        next["items"][id]["custom_output"] = json!(script);

        let _guard = self.lock()?;
        self.require("enabled")?;
        ensure!(
            revision_of(&self.book()?, &self.program_settings()?) == revision
                && read(&root.join("version"), 128)? == stamp,
            "方案或资源已变化，请重新读取后提交"
        );
        self.publish_program(&before, &next, true, false, Some((id, &folder)), linked)
    }
}

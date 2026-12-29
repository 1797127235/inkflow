//! One schema representation for shipped and personal schemes.
use anyhow::{Context, Result, bail, ensure};
use serde_json::{Value as V, json};
use yaml_rust2::parser::{Event, Parser};

// Rime treats scalar spellings as strings. In particular, "on", "001" and
// numeric punctuation keys must survive. Reject aliases before expansion.
pub fn parse(source: &str) -> Result<V> {
    fn node(parser: &mut Parser<std::str::Chars<'_>>, event: Event, depth: usize) -> Result<V> {
        ensure!(depth <= 32, "YAML 嵌套过深");
        match event {
            Event::Scalar(s, _, 0, None) if !s.contains('\0') => Ok(V::String(s)),
            Event::MappingStart(0, None) => {
                let mut obj = serde_json::Map::new();
                loop {
                    let (e, m) = parser.next_token()?;
                    if e == Event::MappingEnd {
                        break;
                    }
                    let Event::Scalar(k, _, 0, None) = e else {
                        bail!("YAML 键无效，第 {} 行", m.line())
                    };
                    ensure!(
                        !k.contains('\0') && !obj.contains_key(&k),
                        "YAML 键重复或无效，第 {} 行",
                        m.line()
                    );
                    let (e, _) = parser.next_token()?;
                    obj.insert(k, node(parser, e, depth + 1)?);
                }
                Ok(V::Object(obj))
            }
            Event::SequenceStart(0, None) => {
                let mut list = Vec::new();
                loop {
                    let (e, _) = parser.next_token()?;
                    if e == Event::SequenceEnd {
                        break;
                    }
                    list.push(node(parser, e, depth + 1)?);
                }
                Ok(V::Array(list))
            }
            _ => bail!("方案只接受普通 YAML 对象、数组和标量，不支持锚点或标签"),
        }
    }
    let mut parser = Parser::new_from_str(source);
    ensure!(
        parser.next_token()?.0 == Event::StreamStart
            && parser.next_token()?.0 == Event::DocumentStart,
        "缺少 YAML 文档"
    );
    let (e, _) = parser.next_token()?;
    let doc = node(&mut parser, e, 0)?;
    ensure!(
        doc.is_object()
            && parser.next_token()?.0 == Event::DocumentEnd
            && parser.next_token()?.0 == Event::StreamEnd,
        "需要一份 YAML 对象"
    );
    Ok(doc)
}

pub mod schemes;

pub const STAGES: [&str; 4] = ["processors", "segmentors", "translators", "filters"];

// The template owns the component names. Lua components that stay in the
// pipeline can read inkflow/mixed and inkflow/learning from their own schema.
fn declared<'a>(doc: &'a V, key: &str) -> Result<std::collections::BTreeSet<&'a str>> {
    let mut values = std::collections::BTreeSet::new();
    if let Some(value) = doc["inkflow"].get(key) {
        for item in value
            .as_array()
            .with_context(|| format!("inkflow/{key} 需要列表"))?
        {
            let name = item.as_str().context("方案声明需要字符串")?;
            ensure!(
                !name.is_empty() && values.insert(name),
                "方案声明为空或重复"
            );
        }
    }
    Ok(values)
}

fn read_only(doc: &mut V) -> Result<()> {
    // Cover named translators, including those invoked by a Lua component.
    let mut sections = std::collections::BTreeSet::from(["translator".to_owned()]);
    for tag in doc["engine"]["translators"].as_array().unwrap() {
        let tag = tag.as_str().context("译码器标识无效")?;
        if let Some((kind, name)) = tag.split_once('@')
            && matches!(kind, "script_translator" | "table_translator")
        {
            ensure!(!name.is_empty(), "译码器缺少配置名称");
            sections.insert(name.to_owned());
        }
    }
    for (name, section) in doc.as_object().unwrap() {
        if ["dictionary", "user_dict", "enable_user_dict"]
            .iter()
            .any(|&key| section.get(key).is_some())
        {
            sections.insert(name.clone());
        }
    }
    for name in sections {
        ensure!(
            doc[&name].is_object() || doc[&name].is_null(),
            "译码器配置无效"
        );
        doc[&name]["enable_user_dict"] = json!(false);
    }
    Ok(())
}

pub fn write_variants(out: &std::path::Path, doc: &V) -> Result<V> {
    let id = doc["schema"]["schema_id"]
        .as_str()
        .context("缺少 schema_id")?;
    ensure!(
        !id.is_empty() && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_'),
        "无效的方案标识"
    );
    ensure!(
        doc["translator"].is_object() && doc["engine"]["translators"].is_array(),
        "方案缺少译码器"
    );
    let capabilities = declared(doc, "capabilities")?;
    ensure!(
        capabilities
            .iter()
            .all(|&name| matches!(name, "mixed" | "learning")),
        "inkflow/capabilities 只支持 mixed 和 learning"
    );
    let mixed = capabilities.contains("mixed");
    let learning = capabilities.contains("learning");
    let components = declared(doc, "mixed_components")?;
    for tag in components.iter().copied() {
        ensure!(
            STAGES.iter().any(|&stage| doc["engine"][stage]
                .as_array()
                .is_some_and(|list| list.iter().any(|entry| entry == tag))),
            "inkflow/mixed_components 引用了未注册的组件 {tag}"
        );
    }
    for mode in schemes::VARIANTS {
        let suffix = mode.suffix;
        let mut variant = doc.clone();
        variant["schema"]["schema_id"] = json!(format!("{id}{suffix}"));
        if variant["translator"]["dictionary"].is_string()
            && variant["translator"]["prism"].is_null()
        {
            variant["translator"]["prism"] = json!(id);
        }
        variant["inkflow"]["mixed"] = json!(mixed && mode.mixed);
        variant["inkflow"]["learning"] = json!(learning && mode.learning);
        if mixed && !mode.mixed {
            for stage in STAGES {
                if let Some(list) = variant["engine"][stage].as_array_mut() {
                    list.retain(|v| !v.as_str().is_some_and(|tag| components.contains(tag)));
                    ensure!(
                        stage == "filters" || !list.is_empty(),
                        "关闭混输后 engine/{stage} 为空"
                    );
                }
            }
        }
        let entries = json!("lua_translator@*inkflow_entries");
        let translators = variant["engine"]["translators"].as_array_mut().unwrap();
        if !translators.contains(&entries) {
            translators.insert(0, entries);
        }
        if doc["inkflow"]["output_script"] != "rime" {
            let filters = variant["engine"]["filters"]
                .as_array_mut()
                .context("缺少 filters")?;
            let converter = json!("simplifier@traditionalize");
            if !filters.contains(&converter) {
                let at = filters
                    .iter()
                    .position(|v| v == "uniquifier")
                    .unwrap_or(filters.len());
                filters.insert(at, converter);
            }
            variant["traditionalize"] = json!({"option_name":"traditionalization","tags":["abc","number","gregorian_to_lunar"],"opencc_config":"s2t.json","tips":"none"});
        }
        if !learning || !mode.learning {
            read_only(&mut variant)?;
        }
        std::fs::write(
            out.join(format!("{id}{suffix}.schema.yaml")),
            serde_json::to_vec_pretty(&variant)?,
        )?;
    }
    Ok(json!({"mixed":mixed, "learning":learning}))
}

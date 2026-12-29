//! Build-time adapter for the YAML already compiled by librime.
use anyhow::{Context, Result, ensure};
use inkflow_schema::{parse, schemes, write_variants};

#[allow(dead_code)]
mod actions {
    include!("../bindings/generated/actions.rs");
}

fn main() -> Result<()> {
    for path in std::env::args_os().skip(1) {
        let path = std::path::PathBuf::from(path);
        let mut doc = parse(&std::fs::read_to_string(&path)?)?;
        let name = doc["schema"]["schema_id"].as_str().unwrap_or_default();
        ensure!(path.file_name().unwrap() == std::ffi::OsStr::new(&format!("{name}.schema.yaml")), "方案文件名与标识不符");
        let scheme = schemes::SCHEMES.iter().find(|s| s["schema"] == name)
            .context("内置方案未登记")?;
        doc["inkflow"]["full"] = serde_json::json!(scheme["full"] == true);
        doc["inkflow"]["capabilities"] = serde_json::json!(schemes::BUILTIN_CAPABILITIES);
        let mixed = doc["engine"]["translators"].as_array().context("缺少译码器")?
            .iter().filter(|tag| matches!(tag.as_str(),
                Some("table_translator@melt_eng" | "table_translator@cn_en")))
            .cloned().collect::<Vec<_>>();
        doc["inkflow"]["mixed_components"] = serde_json::Value::Array(mixed);
        // Ice's bundled calculator recognizer has a literal prefix followed
        // by .+. Publish that literal in the field read by its Lua translator.
        let prefix = doc["recognizer"]["patterns"]["calculator"]
            .as_str()
            .and_then(|pattern| pattern.strip_prefix('^')?.strip_suffix(".+"))
            .filter(|s| !s.is_empty() && s.bytes().all(|c| c.is_ascii_alphanumeric()))
            .context("随包计算器识别规则缺少固定前缀")?;
        let prefix = serde_json::json!(prefix);
        doc["calculator"]["prefix"] = prefix;
        // Host hotkeys point at schema data. A personal schema may replace or remove any entry.
        doc["inkflow"]["tools"] = serde_json::json!({
            (actions::UNICODE.to_string()):{"component":"lua_translator@*unicode","path":"recognizer/patterns/unicode","extract":"initial"},
            (actions::EXPRESSION.to_string()):{"component":"lua_translator@*calc_translator","path":"calculator/prefix"},
            (actions::DATE.to_string()):{"component":"lua_translator@*date_translator","path":"date_translator/date"},
            (actions::CHAIZI.to_string()):{"component":"table_translator@radical_lookup","path":"radical_lookup/prefix"}
        });
        write_variants(path.parent().unwrap(), &doc)?;
    }
    Ok(())
}

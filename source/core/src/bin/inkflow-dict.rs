//! User-initiated dictionary operations. JSON travels over stdin, never argv.
use inkflow_core::config::Runtime;
use msime_engine::{
    PersonalDictionaryEntry as Entry, PersonalDictionaryKind as Kind, edit_personal_dictionary,
    personal_dictionary_entries, validate_personal_dictionary_entry,
};
use serde_json::{Value, json};
use std::{
    io::{self, Read},
    path::PathBuf,
};

fn entry(v: &Value) -> Result<Option<Entry>, String> {
    if v.is_null() {
        return Ok(None);
    }
    let kind = match v["kind"].as_str() {
        Some("pinyin") => Kind::Pinyin,
        Some("english") => Kind::English,
        Some("quick") => Kind::QuickPhrase,
        _ => return Err("不支持的词条类型".into()),
    };
    Ok(Some(Entry {
        kind,
        key: v["key"].as_str().unwrap_or_default().to_owned(),
        value: v["value"].as_str().unwrap_or_default().to_owned(),
        weight: v["weight"].as_i64().unwrap_or(Entry::DEFAULT_WEIGHT),
    }))
}

// Only look up existing non-personal rows, in either the shipped DB or the working copy.
fn table_entry(paths: &msime_engine::RuntimePaths, word: &Entry) -> Result<Entry, String> {
    if word.kind != Kind::Pinyin || word.value.chars().count() < 2 || word.key.is_empty() {
        return Err("仅支持基础拼音多字词".into());
    }
    let mut offset = 0;
    loop {
        let page =
            msime_engine::dictionary_table_entries(paths, Kind::Pinyin, &word.key, offset, 100)
                .map_err(|e| e.to_string())?;
        if let Some(hit) = page
            .entries
            .into_iter()
            .find(|r| !r.user_inserted && r.entry.key == word.key && r.entry.value == word.value)
        {
            return Ok(hit.entry);
        }
        if !page.has_more {
            return Err("基础词库中未找到此词".into());
        }
        offset += 100;
    }
}

fn run() -> Result<Value, String> {
    let mut args = std::env::args_os().skip(1).map(PathBuf::from);
    let resources = args.next().ok_or("缺少词库资源")?;
    let profile = args
        .next()
        .filter(|p| p.is_absolute())
        .ok_or("个人词库路径无效")?;
    let req: Value = serde_json::from_reader(io::stdin().lock().take(8 * 1024 * 1024))
        .map_err(|_| "词库请求格式错误")?;
    let rt = Runtime::personal_only(resources, profile);
    let paths = rt
        .paths(true)
        .map_err(|_| "无法打开个人词库，请检查数据目录")?;
    let err = |e: msime_engine::EngineError| e.to_string();
    match req["action"].as_str() {
        Some("learned") => {
            use msime_engine::{DictionaryStateRecord, stream_dictionary_state};
            let mut rows = Vec::new();
            stream_dictionary_state(paths, &mut |record| {
                if let DictionaryStateRecord::Entry {
                    kind: Kind::Pinyin,
                    key,
                    value,
                    weight,
                    deleted: false,
                    user_inserted: false,
                    ..
                } = record
                    && value.chars().count() > 1
                {
                    rows.push(json!({"kind":"pinyin","key":key,"value":value,"weight":weight}));
                }
                true
            })
            .map_err(err)?;
            Ok(Value::Array(rows))
        }
        Some("reset-weight") => {
            let old = entry(&req["old"])?.ok_or("缺少词条")?;
            let shipped = msime_engine::RuntimePaths {
                dictionaries: paths.resources.clone(),
                user_data: paths.resources.clone(),
                ..paths.clone()
            };
            let original = table_entry(&shipped, &old)?;
            msime_engine::edit_bundled_dictionary_entry(paths, &old, Some(original.weight), "")
                .map_err(err)?;
            Ok(json!(original.weight))
        }
        Some("restore-weights") => {
            let rows = req["rows"]
                .as_array()
                .filter(|a| a.len() <= 100)
                .ok_or("无效的词频批次")?;
            let mut changed = 0;
            for item in rows {
                let Some(w) = entry(item)? else { continue };
                if !(1..=100_000_000).contains(&w.weight) {
                    continue;
                }
                // Only edit a matching bundled word. Never synthesize a new entry,
                // unhide a deletion, or replace a personal word.
                let Ok(current) = table_entry(paths, &w) else {
                    continue;
                };
                if current.weight == w.weight
                    || msime_engine::edit_bundled_dictionary_entry(
                        paths,
                        &current,
                        Some(w.weight),
                        "",
                    )
                    .is_ok()
                {
                    changed += 1;
                }
            }
            Ok(json!(changed))
        }
        Some("adjust") => {
            let old = entry(&req["old"])?.ok_or("请选择一个已调频的词")?;
            if old.kind != Kind::Pinyin || old.value.chars().count() < 2 {
                return Err("不支持此项".into());
            }
            let weight = if req["remove"] == true {
                None
            } else {
                Some(
                    req["weight"]
                        .as_i64()
                        .filter(|w| (1..=100_000_000).contains(w))
                        .ok_or("词频超出范围")?,
                )
            };
            msime_engine::edit_bundled_dictionary_entry(paths, &old, weight, "").map_err(err)?;
            Ok(json!(true))
        }
        Some("list") => {
            let mut rows = Vec::new();
            loop {
                let page =
                    personal_dictionary_entries(paths, rows.len(), 100, false).map_err(err)?;
                if page.entries.is_empty() {
                    break;
                }
                for v in page.entries {
                    rows.push(json!({"kind":v.kind.journal_name(),"key":v.key,"value":v.value,"weight":v.weight}));
                }
                if !page.has_more {
                    break;
                }
            }
            Ok(Value::Array(rows))
        }
        Some("import" | "prune") => {
            let prune = req["action"] == "prune";
            // Only clean up explicitly added rows. Recheck the snapshot after the dialog.
            let mut current = std::collections::HashMap::new();
            let mut offset = 0;
            loop {
                let page = personal_dictionary_entries(paths, offset, 1000, false).map_err(err)?;
                if page.entries.is_empty() {
                    break;
                }
                offset += page.entries.len();
                for v in page.entries {
                    current.insert(
                        (v.kind.journal_name(), v.key.replace(' ', "'"), v.value),
                        v.weight,
                    );
                }
                if !page.has_more {
                    break;
                }
            }
            // One process and one prepared runtime. MSIME still validates and
            // journals every change, and an invalid row cannot overwrite a word.
            let rows = req["rows"]
                .as_array()
                .filter(|rows| rows.len() <= 1000)
                .ok_or("词条过多")?;
            let mut count = 0;
            for row in rows {
                let Ok(Some(mut new)) = entry(row) else {
                    continue;
                };
                new.weight = new.weight.min(100_000_000);
                let Ok(new) = validate_personal_dictionary_entry(&new) else {
                    continue;
                };
                let id = (
                    new.kind.journal_name(),
                    new.key.replace(' ', "'"),
                    new.value.clone(),
                );
                if prune {
                    if current.get(&id) == Some(&new.weight)
                        && edit_personal_dictionary(paths, Some(&new), None, "").is_ok()
                    {
                        current.remove(&id);
                        count += 1;
                    }
                } else if !current.contains_key(&id)
                    && edit_personal_dictionary(paths, None, Some(&new), "").is_ok()
                {
                    current.insert(id, new.weight);
                    count += 1;
                }
            }
            Ok(json!(count))
        }
        Some("edit") => {
            let old = entry(&req["old"])?;
            let new = entry(&req["new"])?;
            if let Some(ref row) = new {
                validate_personal_dictionary_entry(row).map_err(err)?;
            }
            edit_personal_dictionary(paths, old.as_ref(), new.as_ref(), "").map_err(err)?;
            Ok(json!(true))
        }
        _ => Err("未知词库操作".into()),
    }
}
fn main() {
    match run() {
        Ok(v) => println!("{v}"),
        Err(message) => {
            eprintln!("{message}");
            std::process::exit(1)
        }
    }
}

//! The dictionary remains owned by the native water-sequoia engine.
use super::*;
use std::{
    collections::HashSet,
    process::{Command, Stdio},
};

pub const PACKS: [(&str, &str); 4] = [
    ("计算机与开发", "technology"),
    ("办公与协作", "office"),
    ("医学与健康", "health"),
    ("游戏与电竞", "gaming"),
];
pub fn vocabulary(text: &str) -> Result<String> {
    let mut out = String::new();
    let mut seen = HashSet::new();
    for (i, line) in text.lines().enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        let err = locale::message("请检查词表第 {} 行", &[&(i + 1)]);
        let (k, v) = line
            .trim()
            .split_once(char::is_whitespace)
            .context(err.clone())?;
        let v = v.trim();
        ensure!(
            (1..=32).contains(&k.len())
                && k.bytes().all(|c| c.is_ascii_lowercase())
                && seen.insert(k)
                && seen.len() <= 500
                && !v.is_empty()
                && v.len() <= 160
                && !v.contains('|')
                && !v.chars().any(char::is_control),
            "{err}"
        );
        out += &format!("{k} {v}\n");
    }
    Ok(out)
}
fn kind(v: &V) -> &str {
    v["kind"].as_str().unwrap_or("")
}
fn identity(row: &V) -> (String, String, String) {
    (
        kind(row).to_owned(),
        row["key"]
            .as_str()
            .unwrap_or("")
            .to_lowercase()
            .replace('\'', " ")
            .split_whitespace()
            .collect::<Vec<_>>()
            .join("'"),
        row["value"].as_str().unwrap_or("").to_owned(),
    )
}
fn parse_row(line: &str) -> V {
    let cells: Vec<_> = line.split('\t').map(str::trim).collect();
    if !(2..=3).contains(&cells.len()) {
        return V::Null;
    }
    if cells.len() == 3 && matches!(cells[0], "quick" | "pinyin" | "english") {
        return json!({"kind":cells[0],"key":cells[1],"value":cells[2]});
    }
    let (mut word, mut code) = (cells[0], cells[1]);
    if code.chars().all(|c| ('㐀'..='鿿').contains(&c)) {
        std::mem::swap(&mut code, &mut word);
    }
    if !code
        .chars()
        .all(|c| c.is_ascii_alphabetic() || "üÜ' ".contains(c))
    {
        return V::Null;
    }
    let key = code
        .to_lowercase()
        .replace('ü', "v")
        .replace('\'', " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let mut row = json!({"kind":"pinyin","key":key,"value":word});
    if let Some(w) = cells.get(2).and_then(|s| s.parse::<u32>().ok()) {
        row["weight"] = json!(w.clamp(1, 100_000_000));
    }
    row
}
pub fn import(path: &Path, existing: &[V]) -> Result<(Vec<V>, usize)> {
    let raw = read(path, 8 * 1024 * 1024)?;
    let mut text = raw.trim_start_matches('\u{feff}').trim_start();
    let rows: Vec<V> = if text.starts_with('[') {
        serde_json::from_str(text)?
    } else {
        if text.starts_with("---") || path.to_string_lossy().ends_with(".dict.yaml") {
            let (_, body) = text.split_once("\n...").context("缺少词表头结束行")?;
            text = body.trim_start();
        }
        text.lines()
            .filter(|l| !l.trim().is_empty() && !l.trim_start().starts_with('#'))
            .map(parse_row)
            .collect()
    };
    let n = rows.len();
    ensure!(n <= 10000, "每次最多导入 10000 条");
    let mut seen: HashSet<_> = existing.iter().map(identity).collect();
    let result: Vec<_> = rows
        .into_iter()
        .filter(|r| {
            let key = identity(r);
            matches!(kind(r), "pinyin" | "english" | "quick")
                && !key.1.is_empty()
                && !key.2.trim().is_empty()
                && seen.insert(key)
        })
        .map(|mut r| {
            r.as_object_mut()
                .unwrap()
                .retain(|k, _| matches!(k.as_str(), "kind" | "key" | "value" | "weight"));
            r
        })
        .collect();
    let skipped = n - result.len();
    Ok((result, skipped))
}
impl Store {
    pub fn vocabulary(&self) -> String {
        read(&self.home.join("vocabulary.txt"), 256000)
            .ok()
            .and_then(|s| vocabulary(&s).ok())
            .unwrap_or_else(|| include_str!("../../../app/vocabulary.txt").to_owned())
    }
    pub fn save_vocab(&self, before: &V, text: &str) -> Result<()> {
        self.save_phrases(before, &collections::phrase_map(&vocabulary(text)?))
    }

    // Both maps cover the same edit scope (the whole table or one row).
    // Compare the draft to the opening snapshot, never to a refreshed UI.
    pub fn save_phrases(&self, before: &V, edited: &V) -> Result<()> {
        ensure!(before.is_object() && edited.is_object(), "短语格式无效");
        let delta = group_diff(before, edited);
        if empty(&delta) {
            return Ok(());
        }
        let _guard = self.lock()?;
        let current = self.prefs();
        for (key, desired) in delta.as_object().unwrap() {
            let actual = &current["phrases"][key];
            ensure!(
                *actual == before[key] || actual == desired,
                locale::message("短语 {} 已在别处修改，请保留草稿并重新打开", &[&key])
            );
        }
        self.patch(&json!({"phrases":delta}), false, false, false)?;
        Ok(())
    }
    pub fn dictionary(&self, request: V) -> Result<V> {
        let root = self.active_root();
        #[cfg(windows)]
        let mut command = {
            use std::os::windows::process::CommandExt;
            let mut cmd = Command::new(root.join("InkFlow-Dict.exe"));
            cmd.creation_flags(0x08000000)
                .arg(root.join("resources"))
                .arg(self.base.join("user"));
            cmd
        };
        #[cfg(not(windows))]
        let mut command = {
            let mut cmd = Command::new("/usr/bin/timeout");
            cmd.arg("30")
                .arg(root.join("lib/inkflow-dict"))
                .arg(root.join("resources"))
                .arg(self.base.with_file_name("inkflow-user"));
            cmd
        };
        let mut proc = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;
        serde_json::to_writer(proc.stdin.take().unwrap(), &request)?;
        let out = proc.wait_with_output()?;
        ensure!(
            out.status.success(),
            locale::message(
                "词库操作失败 {}",
                &[&String::from_utf8_lossy(&out.stderr).trim()]
            )
        );
        Ok(serde_json::from_slice(&out.stdout)?)
    }
    pub fn edit_dict(&self, req: V) -> Result<()> {
        self.dictionary(req)?;
        self.refresh_dict()
    }
    pub fn batch(&self, rows: &[V], remove: bool) -> Result<u64> {
        if remove {
            self.save(&format!("backups/words-{}.json", timestamp()), &json!(rows))?;
        }
        let mut n = 0;
        for part in rows.chunks(500) {
            n += self
                .dictionary(json!({"action":if remove{"prune"}else{"import"},"rows":part}))?
                .as_u64()
                .unwrap_or(0);
        }
        self.refresh_dict()?;
        Ok(n)
    }
    pub fn restore_weights(&self, rows: &[V]) -> Result<u64> {
        let current = self.dictionary(json!({"action":"learned"}))?;
        self.save(
            &format!("backups/weights-{}.json", timestamp()),
            &weights_file(&current),
        )?;
        let mut done = 0;
        for part in rows.chunks(100) {
            let result = self.dictionary(json!({"action":"restore-weights","rows":part}));
            // Also reload a partially applied batch on subprocess failure.
            if result.is_err() {
                self.refresh_dict()?;
            }
            done += result?.as_u64().context("词频响应无效")?;
        }
        self.refresh_dict()?;
        Ok(done)
    }
    fn refresh_dict(&self) -> Result<()> {
        let _guard = self.lock()?;
        self.publish(&self.prefs(), &json!({"settings":{}}))
    }
}

pub fn weights_file(rows: &V) -> V {
    json!({"format":"inkflow-weights-1","rows":rows})
}

pub fn parse_weights(raw: &str) -> Result<V> {
    let mut file: V = serde_json::from_str(raw)?;
    ensure!(
        file["format"] == "inkflow-weights-1",
        "请选择 InkFlow 词频备份"
    );
    let rows = file["rows"].as_array().context("无效词频备份")?;
    ensure!(
        !rows.is_empty() && rows.len() <= 10000,
        "每次可恢复 1 到 10000 条词频"
    );
    let mut seen = HashSet::new();
    for r in rows {
        let (_, k, v) = identity(r);
        ensure!(
            r["kind"] == "pinyin"
                && !k.is_empty()
                && k.len() <= 160
                && v.chars().count() > 1
                && v.len() <= 256
                && seen.insert((k, v))
                && r["weight"]
                    .as_u64()
                    .is_some_and(|n| (1..=100_000_000).contains(&n)),
            "词频备份含无效或重复词条"
        );
    }
    Ok(file["rows"].take())
}

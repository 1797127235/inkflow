//! Theme snapshots hash both source and declared PNG assets.
use super::*;
use base64::{Engine, engine::general_purpose::STANDARD};
use sha2::{Digest, Sha256};
#[cfg(not(windows))]
use std::process::{Command, Stdio};
#[allow(dead_code)]
#[path = "../../bindings/generated/panel.rs"]
pub(crate) mod panel;

pub static STOCK: LazyLock<Vec<&str>> =
    LazyLock::new(|| include_str!("../../themes.txt").lines().collect());
pub use assets::safe_name as id;

fn validate(files: &V) -> Result<assets::Images> {
    assets::sources(files).map(|(_, images)| images).map_err(anyhow::Error::msg)
}
pub fn manifest(files: &V) -> V {
    serde_json::from_str(files["manifest.json"].as_str().unwrap_or("")).unwrap_or(V::Null)
}
pub fn read_package(path: &Path) -> Result<V> {
    let raw = read(path, assets::PACKAGE_LIMIT)?;
    let text = raw.trim_start_matches('\u{feff}').trim();
    let text = if let Some(fence) = text.strip_prefix("```").and_then(|s| s.strip_suffix("```")) {
        fence.trim().strip_prefix("json").unwrap_or(fence).trim()
    } else { text };
    unpack(&serde_json::from_str(text)?)
}
pub fn unpack(v: &V) -> Result<V> {
    let mut files = if v["modules"].is_null() {
        json!({})
    } else {
        v["modules"].clone()
    };
    ensure!(
        files.is_object()
            && files.get("index.tsx").is_none()
            && files.get("manifest.json").is_none(),
        "无效模块"
    );
    assets::attach(&mut files, &v["assets"]).map_err(anyhow::Error::msg)?;
    files["index.tsx"] = v["tsx"].clone();
    files["manifest.json"] = json!(dump(&v["manifest"]));
    validate(&files)?;
    Ok(files)
}
pub fn bundle(mut files: V) -> V {
    let m = manifest(&files);
    let map = files.as_object_mut().unwrap();
    map.remove("manifest.json");
    let tsx = map.remove("index.tsx").unwrap_or_default();
    let mut images = json!({});
    map.retain(|path, data| {
        if let Some(name) = path.strip_prefix(assets::PREFIX) {
            images[name] = data.take();
            return false;
        }
        true
    });
    let mut result = json!({"manifest":m,"tsx":tsx,"modules":files});
    if images != json!({}) {
        result["assets"] = images;
    }
    result
}
fn write_dir(dir: &Path, files: &V) -> Result<()> {
    let images = validate(files)?;
    for (name, image) in images {
        put(&dir.join("assets").join(name), &*image.bytes)?;
    }
    for (name, text) in files.as_object().unwrap() {
        if !name.starts_with(assets::PREFIX) {
            put(&dir.join(name), text.as_str().unwrap())?;
        }
    }
    Ok(())
}
fn revision(key: &str, files: &V) -> V {
    let digest = Sha256::digest(serde_json::to_vec(files).unwrap());
    json!({"id":key,"revision":format!("{digest:x}")})
}
impl Store {
    pub fn selection(&self) -> Result<Option<String>> {
        Ok(self.read_saved("selection.json")?.as_str().map(str::to_owned))
    }
    pub fn current(&self) -> Result<String> {
        let path = self.base.join("active");
        if self.installed() && path.try_exists()? {
            let key = read(&path, 64)?;
            ensure!(id(key.trim()), "当前主题编号无效");
            return Ok(key.trim().into());
        }
        Ok(self.selection()?.unwrap_or_else(|| "nocturne".into()))
    }
    fn theme_dir(&self, key: &str) -> PathBuf {
        #[cfg(windows)]
        {
            let user = self.base.join("themes").join(key);
            if user.is_dir() {
                return user;
            }
        }
        self.active_root().join("themes").join(key)
    }
    fn source_dir(&self, key: &str) -> Result<PathBuf> {
        let live = self.theme_dir(key);
        if key.starts_with("studio-") && !live.try_exists()? {
            return Ok(self.home.join("themes").join(key));
        }
        Ok(live)
    }
    pub fn files(&self, key: &str) -> Result<V> {
        ensure!(id(key), "无效主题编号");
        let dir = self.source_dir(key)?;
        let (mut files, _, images) = assets::directory(&dir, None).map_err(anyhow::Error::msg)?;
        for (name, image) in images {
            files[format!("{}{name}", assets::PREFIX)] = json!(STANDARD.encode(&*image.bytes));
        }
        Ok(files)
    }
    pub fn theme_list(&self) -> Vec<(String, String)> {
        let mut keys = STOCK.iter().map(|&k| k.to_owned()).collect::<Vec<_>>();
        for root in [
            self.active_root().join("themes"),
            #[cfg(windows)]
            self.base.join("themes"),
            self.home.join("themes"),
        ] {
            if let Ok(entries) = fs::read_dir(root) {
                for item in entries.flatten() {
                    let key = item.file_name().to_string_lossy().into_owned();
                    if id(&key) && !keys.contains(&key) {
                        keys.push(key);
                    }
                }
            }
        }
        keys[STOCK.len()..].sort();
        keys.into_iter()
            .filter_map(|k| {
                let dir = self.source_dir(&k).ok()?;
                if !dir.symlink_metadata().ok()?.is_dir() { return None; }
                let raw = read(&dir.join("manifest.json"), assets::MANIFEST_BYTES as u64).ok()?;
                let info: V = serde_json::from_str(&raw).ok()?;
                let name = info["name"]
                    .as_str()?
                    .chars()
                    .take(28)
                    .collect();
                Some((k, name))
            })
            .collect()
    }
    pub fn check_theme(&self, files: &V) -> Result<()> {
        self.draft_output(files, "--check").map(|_| ())
    }
    pub fn thumbnail(&self, files: &V) -> Result<(u32, u32, Vec<u8>)> {
        let mut data = self.draft_output(files, "--thumbnail")?;
        ensure!(data.len() >= 8, "E_THUMBNAIL");
        let w = u32::from_le_bytes(data[..4].try_into()?);
        let h = u32::from_le_bytes(data[4..8].try_into()?);
        ensure!(
            (1..=panel::W as u32).contains(&w)
                && (1..=panel::H as u32).contains(&h)
                && data.len() == 8 + (w * h * 4) as usize,
            "E_THUMBNAIL"
        );
        data.drain(..8);
        Ok((w, h, data))
    }
    #[cfg(windows)]
    fn draft_output(&self, files: &V, action: &str) -> Result<Vec<u8>> {
        let temp = tempfile::tempdir()?;
        write_dir(&temp.path().join("InkFlow/themes/draft"), files)?;
        self.validate_draft(temp.path(), action)
    }
    #[cfg(not(windows))]
    fn draft_output(&self, files: &V, action: &str) -> Result<Vec<u8>> {
        let temp = tempfile::tempdir()?;
        write_dir(temp.path(), files)?;
        let result = Command::new("/usr/bin/timeout")
            .args([
                "10",
                "/usr/bin/bwrap",
                "--unshare-all",
                "--die-with-parent",
                "--new-session",
                "--clearenv",
                "--setenv",
                "LANG",
                "C.UTF-8",
                "--ro-bind",
                "/usr",
                "/usr",
                "--symlink",
                "usr/lib",
                "/lib",
                "--symlink",
                "usr/lib64",
                "/lib64",
                "--dev",
                "/dev",
                "--proc",
                "/proc",
                "--tmpfs",
                "/tmp",
                "--ro-bind",
                "/etc/fonts",
                "/etc/fonts",
                "--ro-bind-try",
                "/var/cache/fontconfig",
                "/var/cache/fontconfig",
                "--ro-bind",
            ])
            .arg(self.active_root().join("lib/inkflow-panel"))
            .args(["/app/lib/inkflow-panel", "--ro-bind"])
            .arg(temp.path())
            .args([
                "/app/themes/draft",
                "--chdir",
                "/app",
                "/usr/bin/prlimit",
                "--cpu=6",
                "--as=1610612736",
                "--core=0",
                "--",
                "/app/lib/inkflow-panel",
                action,
                "draft",
            ])
            .stdin(Stdio::null())
            .output()?;
        ensure!(
            result.status.success(),
            locale::message(
                "Rune 校验失败 {}",
                &[&String::from_utf8_lossy(&result.stderr)
                    .chars()
                    .take(380)
                    .collect::<String>()]
            )
        );
        Ok(result.stdout)
    }
    fn stage_theme(&self, tx: &mut Publication, studio: bool, key: &str, files: &V) -> Result<()> {
        ensure!(id(key), "无效主题编号");
        let root = if studio { &self.home } else { &self.base };
        let dir = root.join("themes");
        fs::create_dir_all(&dir)?;
        ensure!(dir.symlink_metadata()?.is_dir(), "主题目录无效");
        let staging = tempfile::Builder::new()
            .prefix(".publish-")
            .tempdir_in(&dir)?;
        write_dir(staging.path(), files)?;
        let dest = dir.join(key);
        ensure!(!dest.exists() && !dest.is_symlink(), "主题已存在");
        tx.theme(studio, key, staging)
    }
    fn select(&self, tx: &mut Publication, key: &str, files: &V) -> Result<()> {
        ensure!(id(key), "无效主题编号");
        if self.installed() {
            if !self.theme_dir(key).is_dir() {
                self.stage_theme(tx, false, key, files)?;
            }
            tx.text("active", key.to_owned());
        }
        tx.json("selection.json", &json!(key));
        Ok(())
    }
    pub fn switch_theme(
        &self,
        target: Option<&str>,
        new_files: Option<V>,
        remote: bool,
        preview: bool,
    ) -> Result<V> {
        if remote {
            self.require("themes")?;
        }
        let snapshot = self.lock()?;
        let current = self.current()?;
        let saved = self.selection()?;
        let old = self.files(&current).ok().map(|f| revision(&current, &f));
        let importing = new_files.is_some();
        let files = match (target, new_files) {
            (Some(k), Some(f)) if !remote && id(k) && self.installed() => f,
            (Some(k), None) => self.files(k)?,
            (None, Some(f)) => f,
            _ => bail!("请选择一个主题"),
        };
        drop(snapshot);
        self.check_theme(&files)?;
        if preview {
            return Ok(json!({"valid":true,"applied":false}));
        }
        let _guard = self.lock()?;
        if remote {
            self.require("themes")?;
        }
        ensure!(
            self.current()? == current && self.selection()? == saved
                && self.files(&current).ok().map(|f| revision(&current, &f)) == old,
            "主题已切换或修改，请重试"
        );
        let key = target.map(str::to_owned)
            .unwrap_or_else(|| format!("studio-{:016x}", timestamp() as u64));
        if importing {
            ensure!(!self.theme_dir(&key).try_exists()? && !self.home.join("themes").join(&key).try_exists()?, "主题已存在");
        } else {
            ensure!(self.files(&key)? == files, "主题已被编辑");
        }
        let mut after = revision(&key, &files);
        let changed = Some(&after) != old.as_ref();
        let needs_selection = saved.as_deref() != Some(key.as_str())
            || (self.installed() && (!self.base.join("active").try_exists()? || !self.theme_dir(&key).is_dir()));
        if changed || needs_selection || importing {
            self.commit(false, |tx| {
                if importing && target.is_none() {
                    self.stage_theme(tx, true, &key, &files)?;
                }
                self.select(tx, &key, &files)?;
                if changed && remote && let Some(before) = old {
                    self.record(tx, json!({"theme":true,"before":before,"after":after}))?;
                }
                Ok(())
            })?;
        }
        after["applied"] = json!(changed || needs_selection || importing);
        Ok(after)
    }
    pub(super) fn undo_theme(&self, tx: &mut Publication, before: &V, after: &V) -> Result<V> {
        let key = before["id"].as_str().context("主题记录无效")?;
        let active = self.current()?;
        ensure!(self.selection()?.as_deref() == Some(active.as_str()), "主题选择记录已变化");
        let files = self.files(key)?;
        ensure!(
            revision(&active, &self.files(&active)?) == *after
                && revision(key, &files) == *before,
            "主题已被修改，未覆盖手动更改"
        );
        if self.installed() && !self.theme_dir(key).is_dir() {
            self.check_theme(&files)?;
        }
        self.select(tx, key, &files)?;
        Ok(json!({"theme":key}))
    }
    pub fn create_theme(&self, key: &str) -> Result<()> {
        let _guard = self.lock()?;
        ensure!(id(key), "无效主题编号");
        let mut files = self.files("minimal")?;
        let mut m = manifest(&files);
        m["name"] = json!(key);
        files["manifest.json"] = json!(dump(&m));
        ensure!(!self.theme_dir(key).try_exists()? && !self.home.join("themes").join(key).try_exists()?, "主题已存在");
        self.commit(false, |tx| self.stage_theme(tx, false, key, &files))
    }
}

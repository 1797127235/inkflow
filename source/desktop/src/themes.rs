//! Theme snapshots hash both source and declared PNG assets.
use super::*;
use base64::{Engine, engine::general_purpose::STANDARD};
use sha2::{Digest, Sha256};
#[cfg(not(windows))]
use std::process::{Command, Stdio};
pub const STOCK: [&str; 17] = [
    "nocturne", "jade", "paper", "lilac", "blossom", "brass", "tide", "apricot", "bamboo",
    "terminal", "dusk", "minimal", "glass", "cyber", "orbit", "fan", "whale",
];
pub const STYLES: [(&str, &str); 3] = [("ink", "墨黑"), ("line", "细线"), ("white", "白瓷")];
pub fn id(s: &str) -> bool {
    (1..=48).contains(&s.len())
        && s.bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"_-".contains(&c))
}
fn module(s: &str) -> bool {
    s.rsplit_once('.')
        .is_some_and(|(stem, ext)| id(stem) && matches!(ext, "ts" | "tsx"))
}
fn validate(files: &V) -> Result<assets::Images> {
    let map = files.as_object().context("主题格式错误")?;
    let images = assets::from_files(files, &manifest(files)).map_err(anyhow::Error::msg)?;
    ensure!(
        map.len() - images.len() <= 25
            && files["index.tsx"]
                .as_str()
                .is_some_and(|v| !v.trim().is_empty()),
        "缺少入口或模块过多"
    );
    let mut bytes = 0;
    for (name, text) in map {
        if name.starts_with(assets::PREFIX) {
            continue;
        }
        let n = text.as_str().context("源码格式错误")?.len();
        if name == "manifest.json" {
            ensure!(n <= 4096, "主题配置过大");
        } else {
            ensure!(module(name) && n <= 65536, "模块名称或长度无效");
            bytes += n;
        }
    }
    ensure!(bytes <= 196608, "主题过大");
    ensure!(
        manifest(files)["name"]
            .as_str()
            .is_some_and(|n| !n.trim().is_empty()),
        "缺少主题名称"
    );
    Ok(images)
}
pub fn manifest(files: &V) -> V {
    serde_json::from_str(files["manifest.json"].as_str().unwrap_or("")).unwrap_or(V::Null)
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
// v0.13 recorded SHA-256 over Python's sorted, ASCII-escaped JSON representation.
fn quoted(value: &str) -> String {
    use std::fmt::Write as _;
    let mut out = String::new();
    for c in serde_json::to_string(value).unwrap().chars() {
        if c < '\u{7f}' {
            out.push(c);
        } else {
            for u in c.encode_utf16(&mut [0; 2]) {
                let _ = write!(out, "\\u{u:04x}");
            }
        }
    }
    out
}
fn revision(key: &str, files: &V) -> V {
    let mut fields = files
        .as_object()
        .unwrap()
        .iter()
        .map(|(k, v)| format!("{}: {}", quoted(k), quoted(v.as_str().unwrap())))
        .collect::<Vec<_>>();
    fields.sort();
    let digest = Sha256::digest(format!("{{{}}}", fields.join(", ")));
    json!({"id":key,"revision":format!("{digest:x}")})
}
impl Store {
    pub fn current(&self) -> String {
        if self.installed()
            && let Ok(s) = read(&self.base.join("active"), 64)
            && id(s.trim())
        {
            return s.trim().into();
        }
        self.load("selection.json")
            .as_str()
            .filter(|s| id(s))
            .unwrap_or("nocturne")
            .to_string()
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
    pub fn files(&self, key: &str) -> Result<V> {
        ensure!(id(key), "无效主题编号");
        let dir = self.theme_dir(key);
        let mut files = json!({});
        if !dir.exists() && key.starts_with("studio-") {
            files = serde_json::from_str(&read(
                &self.home.join(format!("themes/{key}.json")),
                assets::PACKAGE_LIMIT,
            )?)?;
        } else {
            ensure!(!dir.is_symlink() && dir.is_dir(), "主题不存在");
            for entry in fs::read_dir(&dir)? {
                let entry = entry?;
                let name = entry.file_name().to_string_lossy().into_owned();
                if name == "manifest.json" || module(&name) {
                    ensure!(files.as_object().unwrap().len() < 25, "主题模块过多");
                    files[&name] = json!(read(&entry.path(), 65536)?);
                }
            }
            for (name, image) in
                assets::load(&dir, &manifest(&files), None).map_err(anyhow::Error::msg)?
            {
                files[format!("{}{name}", assets::PREFIX)] = json!(STANDARD.encode(&*image.bytes));
            }
        }
        validate(&files)?;
        Ok(files)
    }
    pub fn theme_list(&self) -> Vec<(String, String)> {
        let mut keys = STOCK.map(String::from).to_vec();
        for (root, suffix) in [
            (self.active_root().join("themes"), ""),
            #[cfg(windows)]
            (self.base.join("themes"), ""),
            (self.home.join("themes"), ".json"),
        ] {
            if let Ok(entries) = fs::read_dir(root) {
                for item in entries.flatten() {
                    let raw = item.file_name();
                    let raw = raw.to_string_lossy();
                    if let Some(k) = raw.strip_suffix(suffix)
                        && id(k)
                        && !keys.iter().any(|x| x == k)
                    {
                        keys.push(k.into());
                    }
                }
            }
        }
        keys[STOCK.len()..].sort();
        keys.into_iter()
            .filter_map(|k| {
                let name = manifest(&self.files(&k).ok()?)["name"]
                    .as_str()?
                    .chars()
                    .take(28)
                    .collect();
                Some((k, name))
            })
            .collect()
    }
    pub fn style(&self, mode: &str, size: i64, numbers: bool) -> Result<V> {
        let (_, name) = STYLES
            .iter()
            .find(|x| x.0 == mode)
            .context("未知候选样式")?;
        ensure!((14..=22).contains(&size), "字号范围为 14 到 22");
        let mut files = self.files("nocturne")?;
        let mut m = manifest(&files);
        m["name"] = json!(name);
        m["fontSize"] = json!(size);
        m["height"] = json!((size + 32).max(50));
        m["nightStyle"] = json!(mode);
        m["showNumbers"] = json!(numbers);
        files["manifest.json"] = json!(dump(&m));
        files["index.tsx"] = json!(
            files["index.tsx"]
                .as_str()
                .unwrap()
                .replace("mode:string=\"ink\"", &format!("mode:string=\"{mode}\""))
                .replace("numbers=true", &format!("numbers={numbers}"))
        );
        Ok(files)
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
            (1..=1152).contains(&w)
                && (1..=384).contains(&h)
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
    fn publish_files(&self, key: &str, files: &V) -> Result<()> {
        ensure!(id(key), "无效主题编号");
        let dir = self.base.join("themes");
        fs::create_dir_all(&dir)?;
        let staging = tempfile::Builder::new()
            .prefix(".publish-")
            .tempdir_in(&dir)?;
        write_dir(staging.path(), files)?;
        let dest = dir.join(key);
        ensure!(!dest.exists() && !dest.is_symlink(), "主题已存在");
        fs::rename(staging.path(), dest)?;
        Ok(())
    }
    pub fn select(&self, key: &str) -> Result<()> {
        ensure!(id(key), "无效主题编号");
        if self.installed() {
            if !self.theme_dir(key).is_dir() {
                let files = self.files(key)?;
                self.check_theme(&files)?;
                self.publish_files(key, &files)?;
            }
            put(&self.base.join("active"), key)?;
        }
        self.save("selection.json", &json!(key))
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
        let current = self.current();
        let old = self.files(&current).ok().map(|f| revision(&current, &f));
        let files = match (target, new_files) {
            (Some(k), None) => self.files(k)?,
            (None, Some(f)) => f,
            _ => bail!("请选择一个主题"),
        };
        self.check_theme(&files)?;
        if preview {
            return Ok(json!({"valid":true,"applied":false}));
        }
        let _guard = self.lock()?;
        if remote {
            self.require("themes")?;
        }
        ensure!(
            self.current() == current
                && self.files(&current).ok().map(|f| revision(&current, &f)) == old,
            "主题已切换或修改，请重试"
        );
        let key = if let Some(k) = target {
            ensure!(self.files(k)? == files, "主题已被编辑");
            k.to_owned()
        } else {
            let key = format!("studio-{:016x}", timestamp() as u64);
            if self.installed() {
                self.publish_files(&key, &files)?;
                self.save(&format!("applied/{key}.json"), &files)?;
            }
            self.save(&format!("themes/{key}.json"), &files)?;
            key
        };
        let mut after = revision(&key, &files);
        let changed = Some(&after) != old.as_ref();
        let commit = self.select(&key).and_then(|_| {
            if remote
                && changed
                && let Some(before) = old
            {
                self.record(json!({"theme":true,"before":before,"after":after}))?;
            }
            Ok(())
        });
        if let Err(e) = commit {
            let _ = self.select(&current);
            return Err(e);
        }
        if changed {
            self.notify();
        }
        after["applied"] = json!(changed);
        Ok(after)
    }
    pub fn undo_theme(&self, before: &V, after: &V) -> Result<V> {
        let key = before["id"].as_str().context("主题记录无效")?;
        let active = self.current();
        ensure!(
            revision(&active, &self.files(&active)?) == *after
                && revision(key, &self.files(key)?) == *before,
            "主题已被修改，未覆盖手动更改"
        );
        self.select(key)?;
        Ok(json!({"theme":key}))
    }
    pub fn create_theme(&self, key: &str) -> Result<()> {
        let _guard = self.lock()?;
        ensure!(id(key), "无效主题编号");
        let mut files = self.files("minimal")?;
        let mut m = manifest(&files);
        m["name"] = json!(key);
        files["manifest.json"] = json!(dump(&m));
        self.publish_files(key, &files)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sticker_package_roundtrip_and_rejections() -> Result<()> {
        let bytes = include_bytes!("../../../themes/whale/assets/watch-0.png");
        let data = STANDARD.encode(bytes);
        let package = json!({
            "manifest":{"name":"Demo","assets":["blink.png"]},
            "tsx":"export default 1","modules":{},"assets":{"blink.png":data}
        });
        let files = unpack(&package)?;
        assert_eq!(bundle(files.clone()), package);
        let dir = tempfile::tempdir()?;
        write_dir(dir.path(), &files)?;
        let images = assets::load(dir.path(), &manifest(&files), None).unwrap();
        assert_eq!(&*images["blink.png"].bytes, bytes);
        for list in [
            json!([]),
            json!(["../blink.png"]),
            json!(["CON.png"]),
            json!(["blink.png", "Blink.png"]),
            json!(["other.png"]),
        ] {
            let mut bad = package.clone();
            bad["manifest"]["assets"] = list;
            assert!(unpack(&bad).is_err());
        }
        let mut bad = package.clone();
        bad["assets"]["blink.png"] = json!("!invalid");
        assert!(unpack(&bad).is_err());
        bad["assets"]["blink.png"] = json!(STANDARD.encode(vec![0; 512 * 1024 + 1]));
        assert!(unpack(&bad).is_err());
        #[cfg(unix)]
        {
            let file = dir.path().join("assets/blink.png");
            fs::rename(&file, dir.path().join("outside.png"))?;
            std::os::unix::fs::symlink("../outside.png", file)?;
            assert!(assets::load(dir.path(), &manifest(&files), Some(&images)).is_err());
        }
        Ok(())
    }
}

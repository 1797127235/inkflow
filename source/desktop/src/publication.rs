//! Call under the Store lock. The journal contains only allowlisted files.
use super::*;

// Stage the exact bytes first. The journal, writes and rollback all use
// these same target names, never paths supplied by a caller or a journal.
#[derive(Default)]
pub(super) struct Publication {
    files: std::collections::BTreeMap<&'static str, String>,
    themes: Vec<(tempfile::TempDir, ThemeTarget)>,
}

// A journal never supplies a path. A random marker identifies the exact
// directory created by this transaction, even across an interrupted rename.
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct ThemeTarget {
    studio: bool,
    key: String,
    marker: String,
    replace: bool,
}

#[derive(serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Journal {
    before: V,
    themes: Vec<ThemeTarget>,
}

impl ThemeTarget {
    fn dir(&self, store: &Store) -> Result<PathBuf> {
        ensure!(themes::id(&self.key) && self.marker.strip_prefix(".publish-").is_some_and(themes::id), "主题发布记录无效");
        let root = if self.studio { &store.home } else { &store.base };
        let parent = root.join("themes");
        ensure!(parent.symlink_metadata()?.is_dir(), "主题目录无效");
        Ok(parent.join(&self.key))
    }

    fn rollback(&self, store: &Store) -> Result<()> {
        let dir = self.dir(store)?;
        let previous = dir.with_file_name(format!("{}.previous", self.marker));
        if self.replace && previous.try_exists()? {
            if dir.try_exists()? {
                ensure!(
                    dir.symlink_metadata()?.is_dir()
                        && read(&dir.join(".publication"), 64)? == self.marker,
                    "主题恢复冲突"
                );
                fs::rename(&dir, dir.with_file_name(&self.marker))?;
            }
            fs::rename(previous, dir)?;
            return Ok(());
        }
        if !dir.try_exists()? || !dir.symlink_metadata()?.is_dir() { return Ok(()); }
        let marker = dir.join(".publication");
        if !marker.try_exists()? || read(&marker, 64)? != self.marker { return Ok(()); }
        // Return only our new directory to its hidden staging location.
        // A live transaction owns that TempDir. After a crash preserve the
        // displaced contents outside the list rather than deleting user edits.
        let stage = dir.with_file_name(&self.marker);
        ensure!(!stage.try_exists()? && !stage.is_symlink(), "主题暂存目录冲突");
        fs::rename(dir, stage)?;
        Ok(())
    }
}

impl Publication {
    pub(super) fn text(&mut self, name: &'static str, text: String) {
        self.files.insert(name, text);
    }
    pub(super) fn theme(
        &mut self,
        studio: bool,
        key: &str,
        staging: tempfile::TempDir,
        replace: bool,
    ) -> Result<()> {
        let marker = staging
            .path()
            .file_name()
            .and_then(|s| s.to_str())
            .context("无效主题暂存目录")?
            .to_owned();
        put(&staging.path().join(".publication"), &marker)?;
        self.themes.push((
            staging,
            ThemeTarget {
                studio,
                key: key.to_owned(),
                marker,
                replace,
            },
        ));
        Ok(())
    }
    pub(super) fn json(&mut self, name: &'static str, value: &V) {
        self.text(name, dump(value));
    }
}

impl Store {
    pub fn open() -> Result<Self> {
        let store = Self::locate()?;
        if store.home.join("publication.json").try_exists()? {
            drop(store.lock()?);
        }
        Ok(store)
    }

    // Only absence allows defaults. A failed read must abort the edit.
    pub(super) fn read_saved(&self, name: &str) -> Result<V> {
        let path = self.home.join(name);
        if !path.try_exists()? { return Ok(V::Null); }
        let limit = match name {
            "ai-history.json" => 8_000_000,
            _ => 1_200_000,
        };
        let text = read(&path, limit).with_context(|| format!("无法读取 {name}"))?;
        let v: V = serde_json::from_str(&text).with_context(|| format!("{name} 格式无效"))?;
        let valid = match name {
            "ai-history.json" => v.as_array().is_some_and(|rows| rows.iter().all(|row|
                row["before"].is_object() && row["after"].is_object())),
            // Store::permissions selects only registered scopes from this boolean map.
            "ai.json" => v.as_object().is_some_and(|map| map.values().all(V::is_boolean)),
            "selection.json" => v.as_str().is_some_and(themes::id),
            _ => v.is_object(),
        };
        ensure!(valid, "{name} 格式无效");
        Ok(v)
    }

    fn target(&self, name: &str) -> Result<PathBuf> {
        Ok(match name {
            "extensions.json" | "rime.json" | "packs.json" | "pack-scopes.json" | "selection.json" |
            "preferences.json" | "bindings.json" | "vocabulary.txt" | "applications.json" |
            "applications.conf" | "ai-history.json" => self.home.join(name),
            #[cfg(windows)]
            "keys" => self.home.join("keys.conf"),
            #[cfg(not(windows))]
            "keys" => self.base.join("keymap.conf"),
            "active" => self.base.join("active"),
            "input" => self.input_path(),
            _ => bail!("发布目标无效"),
        })
    }

    fn write_publication(&self, files: &V) -> Result<()> {
        let files = files.as_object().context("发布记录无效")?;
        // Validate the whole record before touching any file. Publish the
        // runtime configuration last, including during crash recovery.
        let mut writes = Vec::new();
        for (name, value) in files {
            ensure!(value.is_string() || value.is_null(), "发布内容无效");
            writes.push((name == "input", self.target(name)?, value));
        }
        writes.sort_by_key(|entry| entry.0);
        for (_, path, value) in writes {
            if let Some(text) = value.as_str() {
                put(&path, text)?;
            } else if path.try_exists()? {
                fs::remove_file(path)?;
            }
        }
        Ok(())
    }

    pub(super) fn recover_publication(&self) -> Result<()> {
        let journal = self.home.join("publication.json");
        if journal.try_exists()? {
            let record: Journal = serde_json::from_str(&read(&journal, 48_000_000)?)
                .context("publication.json 格式无效")?;
            self.write_publication(&record.before)?;
            for theme in record.themes.iter().rev() {
                theme.rollback(self)?;
            }
            fs::remove_file(journal)?;
            self.notify();
        }
        Ok(())
    }

    pub(super) fn commit<T>(&self, undo: bool, stage: impl FnOnce(&mut Publication) -> Result<T>) -> Result<T> {
        let mut tx = Publication::default();
        let result = stage(&mut tx)?;
        if undo {
            let mut history = self.history()?;
            history.pop().context("没有可撤销的 AI 修改")?;
            tx.json("ai-history.json", &json!(history));
        }
        let mut before = json!({});
        let mut after = json!({});
        for (name, text) in tx.files {
            let path = self.target(name)?;
            let previous = if path.try_exists()? {
                V::String(read(&path, 8_000_000)?)
            } else {
                V::Null
            };
            if previous == text { continue; }
            before[name] = previous;
            after[name] = V::String(text);
        }
        if empty(&after) && tx.themes.is_empty() { return Ok(result); }
        let journal = self.home.join("publication.json");
        let (staged, themes): (Vec<_>, Vec<_>) = tx.themes.into_iter().unzip();
        let record = Journal { before, themes };
        let snapshot = serde_json::to_string(&record)?;
        ensure!(snapshot.len() <= 48_000_000, "发布恢复记录过大");
        put(&journal, snapshot)?;
        let publish = || -> Result<()> {
            for (stage, target) in staged.iter().zip(&record.themes) {
                let dest = target.dir(self)?;
                if target.replace {
                    ensure!(
                        target.key.starts_with("studio-") && dest.symlink_metadata()?.is_dir(),
                        "个人主题目录已变化"
                    );
                    let previous = dest.with_file_name(format!("{}.previous", target.marker));
                    ensure!(
                        !previous.try_exists()? && !previous.is_symlink(),
                        "主题暂存路径冲突"
                    );
                    fs::rename(&dest, previous)?;
                }
                ensure!(!dest.try_exists()? && !dest.is_symlink(), "主题已存在");
                fs::rename(stage.path(), dest)?;
            }
            self.write_publication(&after)?;
            fs::remove_file(&journal)?;
            Ok(())
        };
        if let Err(err) = publish() {
            self.recover_publication()?;
            return Err(err);
        }
        for theme in &record.themes {
            if let Ok(dest) = theme.dir(self) {
                let _ = fs::remove_file(dest.join(".publication"));
                if theme.replace {
                    let previous = dest.with_file_name(format!("{}.previous", theme.marker));
                    let _ = fs::remove_dir_all(previous);
                }
            }
        }
        self.notify();
        Ok(result)
    }
}

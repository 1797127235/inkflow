//! Byte streams from local files, automation uploads and project archives. Only immutable referenced content enters the object store.
use super::*;
use inkflow_plugins::{resources, zip};
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
const LIMIT: u64 = 1 << 30;

fn file(root: &Path, name: &str) -> Result<PathBuf> {
    ensure!(
        !name.is_empty()
            && name.len() <= 192
            && !name.starts_with('.')
            && name
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c)),
        "invalid_filename"
    );
    let path = root.join(name);
    if path.try_exists()? {
        ensure!(path.symlink_metadata()?.is_file(), "invalid_file")
    }
    Ok(path)
}
pub(super) fn stage(home: &Path, input: impl Read) -> Result<V> {
    stage_checked(home, input, None)
}
fn stage_checked(home: &Path, mut input: impl Read, expected: Option<&str>) -> Result<V> {
    let root = home.join("objects");
    std::fs::create_dir_all(&root)?;
    let mut tmp = tempfile::NamedTempFile::new_in(&root)?;
    let mut sha = Sha256::new();
    let mut buf = [0; 65536];
    let mut size = 0u64;
    loop {
        let n = input.read(&mut buf)?;
        if n == 0 {
            break;
        }
        tmp.write_all(&buf[..n])?;
        sha.update(&buf[..n]);
        size += n as u64;
    }
    let digest = format!("{:x}", sha.finalize());
    ensure!(expected.is_none_or(|d| d == digest), "resource_integrity");
    let meta = json!({"size":size,"sha256":digest});
    let target = root.join(&digest);
    if !target.try_exists()? {
        tmp.persist_noclobber(&target)?;
    } else if resources::verify(home, &meta).is_err() {
        tmp.persist(&target)?;
    }
    Ok(meta)
}
fn entry(name: String, data: Vec<u8>) -> zip::Entry {
    zip::Entry {
        name,
        data,
        mode: 0o100644,
    }
}
pub(super) fn validate(home: &Path, p: &V) -> Result<()> {
    for (name, r) in p["resources"].as_object().into_iter().flatten() {
        ensure!(
            programs::key(name)
                && r["redistribute"].is_boolean()
                && ["type", "version", "source", "license"]
                    .iter()
                    .all(|k| r[*k].as_str().is_some_and(|v| !v.trim().is_empty())),
            "invalid_resource {name}"
        );
        resources::verify(home, r).map_err(|e| anyhow::anyhow!("{e} {name}"))?;
    }
    Ok(())
}
impl Store {
    pub(crate) fn fetch(&self, url: &str, digest: &str, size: u64) -> Result<V> {
        ensure!(resources::digest_id(digest), "invalid_digest");
        let meta = json!({"sha256":digest,"size":size});
        if resources::verify(&self.home, &meta).is_ok() {
            return Ok(meta);
        }
        fs::create_dir_all(&self.home)?;
        let mut tmp = tempfile::NamedTempFile::new_in(&self.home)?;
        resources::fetch(url, size, tmp.as_file_mut()).map_err(anyhow::Error::msg)?;
        self.require("enabled")?;
        stage_checked(&self.home, tmp.reopen()?, Some(digest))
    }
    pub(crate) fn upload(
        &self,
        token: Option<&str>,
        offset: Option<u64>,
        size: Option<u64>,
        digest: Option<&str>,
        chunk: Option<&str>,
    ) -> Result<V> {
        use base64::{Engine, engine::general_purpose::STANDARD};
        let digest = digest
            .filter(|s| resources::digest_id(s))
            .context("invalid_digest")?;
        let size = size.context("missing_size")?;
        let offset = offset.context("missing_offset")?;
        let bytes = STANDARD.decode(
            chunk
                .filter(|s| s.len() <= 2 << 20)
                .context("invalid_chunk")?,
        )?;
        let end = offset
            .checked_add(bytes.len() as u64)
            .context("offset_overflow")?;
        ensure!(
            end <= size && (end == size || !bytes.is_empty()),
            "invalid_chunk"
        );
        let root = self.home.join("uploads");
        fs::create_dir_all(&root)?;
        let (mut out, path) = if let Some(id) = token {
            ensure!(
                id.starts_with(&format!("{digest}-{size}-")),
                "invalid_upload"
            );
            let path = file(&root, id)?;
            (fs::OpenOptions::new().append(true).open(&path)?, path)
        } else {
            ensure!(offset == 0, "missing_upload_id");
            for item in fs::read_dir(&root)?.flatten() {
                if item
                    .metadata()
                    .and_then(|m| m.modified())
                    .ok()
                    .and_then(|t| t.elapsed().ok())
                    .is_some_and(|d| d.as_secs() > 86400)
                {
                    let _ = fs::remove_file(item.path());
                }
            }
            tempfile::Builder::new()
                .prefix(&format!("{digest}-{size}-"))
                .rand_bytes(24)
                .tempfile_in(&root)?
                .keep()?
        };
        out.try_lock().context("upload_busy")?;
        ensure!(out.metadata()?.len() == offset, "offset_conflict");
        out.write_all(&bytes)?;
        if end == size {
            let result = stage_checked(&self.home, File::open(&path)?, Some(digest));
            drop(out);
            let _ = fs::remove_file(path);
            return result;
        }
        Ok(json!({"upload_id":path.file_name().and_then(|s|s.to_str()),"offset":end}))
    }
    pub(crate) fn package(
        &self,
        op: &str,
        name: &str,
        id: Option<&str>,
        revision: Option<&str>,
        activate: bool,
        local: Option<&Path>,
    ) -> Result<V> {
        self.require("enabled")?;
        let root = self.home.join("exchange");
        std::fs::create_dir_all(&root)?;
        let path = match local {
            Some(p) if p == Path::new("-") && op == "stage" => {
                return stage(&self.home, std::io::stdin().lock());
            }
            Some(p) => p.to_owned(),
            None => file(&root, name)?,
        };
        if op == "stage" {
            return stage(&self.home, std::fs::File::open(path)?);
        }
        ensure!(name.ends_with(".zip"), "expected_zip");
        if op == "export" {
            let info = self.plugin_read(id, true)?;
            let p = &info["plugin"];
            validate(&self.home, p)?;
            let mut entries = vec![entry("project.json".into(), serde_json::to_vec(p)?)];
            let restricted = p["resources"]
                .as_object()
                .into_iter()
                .flatten()
                .filter(|(_, r)| r["redistribute"] != true)
                .filter_map(|(_, r)| r["sha256"].as_str())
                .collect::<std::collections::HashSet<_>>();
            let mut seen = std::collections::HashSet::new();
            let mut remaining = LIMIT - entries[0].data.len() as u64;
            for (_, r) in p["resources"].as_object().into_iter().flatten() {
                let digest = r["sha256"].as_str().unwrap();
                if !restricted.contains(digest) && seen.insert(digest) {
                    let bytes =
                        resources::read(&self.home, r, remaining).map_err(anyhow::Error::msg)?;
                    remaining -= bytes.len() as u64;
                    entries.push(entry(format!("objects/{digest}"), bytes));
                }
            }
            let data = zip::create(&entries)?;
            ensure!(data.len() as u64 <= LIMIT, "package_limit");
            let mut output = tempfile::NamedTempFile::new_in(
                path.parent()
                    .filter(|p| !p.as_os_str().is_empty())
                    .unwrap_or(Path::new(".")),
            )?;
            output.write_all(&data)?;
            output.persist_noclobber(&path)?;
            return Ok(json!({"file":name,"sha256":resources::digest(&data),"objects":seen.len()}));
        }
        ensure!(matches!(op, "import" | "inspect"), "invalid_operation");
        ensure!(path.metadata()?.len() <= LIMIT, "package_limit");
        let mut files = std::collections::BTreeMap::new();
        for f in zip::read(&std::fs::read(path)?)? {
            ensure!(
                f.name == "project.json"
                    || f.name
                        .strip_prefix("objects/")
                        .is_some_and(resources::digest_id),
                "invalid_package_entry"
            );
            ensure!(files.insert(f.name, f.data).is_none(), "duplicate_entry");
        }
        let manifest = files.remove("project.json").context("missing_manifest")?;
        ensure!(manifest.len() <= 4_800_000, "manifest_limit");
        let mut p: V = serde_json::from_slice(&manifest)?;
        drop(manifest);
        for (name, data) in &files {
            let digest = resources::digest(data);
            ensure!(
                *name == format!("objects/{digest}")
                    && p["resources"]
                        .as_object()
                        .into_iter()
                        .flatten()
                        .any(|(_, r)| r["sha256"] == digest
                            && r["redistribute"] == true
                            && r["size"] == data.len()),
                "invalid_package_object"
            );
        }
        if op == "inspect" {
            let mut external = json!({});
            for (key, r) in p["resources"].as_object().into_iter().flatten() {
                let id = r["sha256"].as_str().context("invalid_resource")?;
                if !files.contains_key(&format!("objects/{id}")) {
                    external[key] =
                        json!({"reference":r,"missing":resources::verify(&self.home,r).is_err()});
                }
            }
            let entry = Self::split_project(&mut p, &V::Null, |object| {
                let data = serde_json::to_vec(object)?;
                Ok(json!({"size":data.len(),"sha256":resources::digest(&data)}))
            })?;
            let p = plugin_source::summarize(p, entry).map_err(anyhow::Error::msg)?;
            return Ok(
                json!({"id":p["id"],"name":p["name"],"version":programs::hash(&p),
                "external":external,"imports":p["imports"],"objects":files.len()}),
            );
        }
        let rev = revision.context("missing_revision")?;
        {
            let _lock = self.lock()?;
            let b = self.plugin_book()?;
            ensure!(programs::hash(&b) == rev, "revision_conflict");
            ensure!(
                b["items"]
                    .get(p["id"].as_str().context("invalid_id")?)
                    .is_none(),
                "id_conflict"
            );
        }
        for data in files.into_values() {
            stage(&self.home, &data[..])?;
        }
        self.change_plugins(vec![p], activate, None, rev, None)
    }
}

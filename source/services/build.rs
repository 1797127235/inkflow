//! Assemble only declared inputs. All consumers embed the same validated catalog.
use serde_json::{Value as V, json};
use std::{fs, path::Path};

#[allow(dead_code)]
#[path = "../plugins/src/catalog.rs"]
mod catalog;
#[path = "../plugins/definition.rs"]
mod project;

fn read(base: &Path, name: &str) -> String {
    assert!(project::valid_path(name), "invalid file {name}");
    let path = base.join(name);
    println!("cargo:rerun-if-changed={}", path.display());
    for part in path.ancestors() {
        assert!(!part.is_symlink(), "symlink {}", part.display());
    }
    fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}
fn json_file(base: &Path, name: &str) -> V {
    serde_json::from_str(&read(base, name))
        .unwrap_or_else(|e| panic!("{}: {e}", base.join(name).display()))
}
fn scripts(root: &Path, files: &V, entry: &V) -> V {
    let mut result = json!({});
    for f in files.as_array().expect("files") {
        let path = f.as_str().expect("filename");
        assert!(result.get(path).is_none(), "duplicate {path}");
        result[path] = read(root, path).into();
    }
    assert!(
        result.get(entry.as_str().expect("entry")).is_some(),
        "{} missing entry {entry}",
        root.display()
    );
    result
}
fn main() {
    let repo = Path::new("../..");
    let plugins = repo.join("plugins");
    let out = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
    let mut examples = String::from("&[");
    let mut book = json!({"items":{},"enabled":{},"options":{},"keys":{},"bindings":{}});
    for row in json_file(&plugins, "stock.json")
        .as_array()
        .expect("stock list")
    {
        let id = row["id"]
            .as_str()
            .filter(|s| project::valid_id(s))
            .expect("project id");
        assert!(book["items"].get(id).is_none(), "duplicate {id}");
        let root = plugins.join(id);
        let mut p = json_file(&root, "project.json");
        assert_eq!(p["id"], id);
        let spec = json_file(&root, "bundle.json");
        p["files"] = scripts(&root, &spec["files"], &p["entry"]);
        for (slot, files) in spec["views"].as_object().into_iter().flatten() {
            let view = &mut p["views"][slot];
            view["files"] = scripts(&root, files, &view["manifest"]["entry"]);
        }
        for (dst, src) in spec["json"].as_object().into_iter().flatten() {
            let src = src.as_str().expect("json input");
            let (file, field) = src.split_once('#').unwrap_or((src, ""));
            let base = if file.starts_with("themes/") {
                repo
            } else {
                &root
            };
            let value = json_file(base, file)
                .pointer(field)
                .unwrap_or_else(|| panic!("{id}: {src}"))
                .clone();
            let (parent, key) = dst.rsplit_once('/').expect("destination");
            let target = p
                .pointer_mut(parent)
                .unwrap_or_else(|| panic!("{id}: {parent}"));
            assert!(target.get(key).is_none(), "{id}: duplicate {dst}");
            target[key] = value;
        }
        for (slot, view) in p["views"].as_object().into_iter().flatten() {
            assert!(view["files"].is_object(), "{id}: undeclared view {slot}");
            for name in view["manifest"]["assets"].as_array().into_iter().flatten() {
                assert!(
                    view["assets"][name.as_str().unwrap()].is_string(),
                    "{id}: missing asset {name}"
                );
            }
        }
        for file in p["jobs"].as_object().into_iter().flatten().map(|(_, v)| v) {
            assert!(
                p["files"][file.as_str().unwrap()].is_string(),
                "{id}: missing job {file}"
            );
        }
        assert!(
            serde_json::to_vec(&p).unwrap().len() <= project::PROJECT_LIMIT as usize,
            "{id}: oversized"
        );
        let path = out.join(format!("example-{id}.json"));
        fs::write(&path, p.to_string()).unwrap();
        examples.push_str(&format!("({id:?},include_str!({path:?})),"));
        p["$logic"] = project::logic_digest(&mut p).into();
        book["items"][id] = p;
        book["enabled"][id] = row["enabled"].as_bool().expect("enabled").into();
    }
    catalog::validate(&book).expect("invalid stock catalog");
    examples.push(']');
    fs::write(out.join("examples.rs"), examples).unwrap();
    book.as_object_mut().unwrap().remove("items");
    fs::write(out.join("stock.json"), book.to_string()).unwrap();
}

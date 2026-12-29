use serde_json::Value as V;
pub fn digest_json(value: &V) -> String {
    use sha2::{Digest, Sha256};
    let mut hash = Sha256::new();
    serde_json::to_writer(&mut hash, value).expect("serialize JSON");
    format!("{:x}", hash.finalize())
}
pub fn logic_digest(source: &mut V) -> String {
    let views = source.as_object_mut().unwrap().remove("views");
    let digest = digest_json(source);
    if let Some(v) = views {
        source["views"] = v;
    }
    digest
}

pub const PROJECT_LIMIT: u64 = 4_800_000;
pub fn enabled(book: &V, id: &str, app: &str) -> bool {
    book["bindings"][app][id]
        .as_bool()
        .unwrap_or(book["enabled"][id] == true)
}
pub fn valid_id(id: &str) -> bool {
    (1..=48).contains(&id.len())
        && id
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_')
}
pub fn digest_id(s: &str) -> bool {
    s.len() == 64
        && s.bytes()
            .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
}

pub fn valid_path(path: &str) -> bool {
    !path
        .split('/')
        .any(|s| s.is_empty() || s == "." || s == "..")
        && path
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"._-/".contains(&c))
}

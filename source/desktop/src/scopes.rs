//! Dictionary visibility is independent of the dictionary contents. All writes
//! here use the Store lock.
use super::*;
use sha2::{Digest, Sha256};

impl Store {
    pub fn scope_revision(patch: &V, current: &V) -> Option<String> {
        let mut affected = json!({});
        if let Some(scopes) = patch["pack_scopes"].as_object() {
            for name in scopes.keys() {
                affected[name] = json!([current["packs"][name], current["pack_scopes"][name]]);
            }
        }
        if let Some(packs) = patch["packs"].as_object() {
            for (name, value) in packs {
                if value.is_null() && !current["pack_scopes"][name].is_null() {
                    affected[name] = json!([current["packs"][name], current["pack_scopes"][name]]);
                }
            }
        }
        (!empty(&affected)).then(|| {
            format!(
                "{:x}",
                Sha256::digest(serde_json::to_vec(&(patch, affected)).unwrap())
            )
        })
    }

    // Only the visibility rule crosses into the disposable replay. Neither the
    // dictionary helper nor the MCP response receives the original entries.
    pub fn test_pack_scope(
        &self,
        name: &str,
        proposed: V,
        apps: &[String],
        scheme: Option<&str>,
    ) -> Result<V> {
        ensure!(
            (1..=16).contains(&apps.len()) && apps.iter().all(|s| valid_app(s)),
            "请填写有效的应用标识"
        );
        let patch = json!({"pack_scopes":{(name):proposed}});
        let (enabled, before, revision, builtin, personal) = {
            let _guard = self.lock()?;
            self.access(&patch)?;
            let p = self.prefs()?;
            collections::validate_scopes(&p)?;
            let enabled = p["packs"][name]["enabled"]
                .as_bool()
                .context("词库不存在")?;
            (
                enabled,
                p["pack_scopes"][name].clone(),
                Self::scope_revision(&patch, &p),
                p["settings"]["scheme"].as_str().unwrap().to_owned(),
                self.book()?["active"] != "",
            )
        };
        let mut scopes = json!({});
        for (id, scope) in [("before", before), ("after", proposed)] {
            if !scope.is_null() {
                scopes[id] = collections::scope(&scope)?;
            }
        }
        let packs = json!({
            "before":{"enabled":enabled,"entries":[["beijing","范围测试甲"]]},
            "after":{"enabled":enabled,"entries":[["beijing","范围测试乙"]]},
            "control":{"enabled":true,"entries":[["beijing","范围测试丙"]]}
        });
        let work = tempfile::tempdir()?;
        // A pack grant never authorizes running a personal program.
        let scheme = scheme.unwrap_or(&builtin);
        ensure!(schemes::find(scheme).is_some(), "无效拼音方案");
        let mut synthetic = DEFAULT.clone();
        synthetic["settings"]["scheme"] = json!(scheme);
        synthetic["settings"]["count"] = json!(themes::panel::MAX_CANDIDATES);
        synthetic["pack_scopes"] = scopes;
        synthetic["packs"] = packs;
        put(&work.path().join("input.conf"), Self::input_text(&synthetic, &json!({"active":""})))?;
        let result = self.run_dictionary(
            json!({"action":"scope_test","applications":apps}),
            work.path(),
        )?;
        let _guard = self.lock()?;
        self.access(&patch)?;
        let now = self.prefs()?;
        ensure!(
            builtin == now["settings"]["scheme"]
                && personal == (self.book()?["active"] != "")
                && revision == Self::scope_revision(&patch, &now),
            "词库或使用范围已更改，请重新预览"
        );
        Ok(json!({"enabled":enabled,"scheme":scheme,"scope_only":true,"personal_scheme_active":personal,"results":result}))
    }
}

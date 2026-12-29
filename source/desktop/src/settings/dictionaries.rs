use super::*;
use Dialog::*;
use inkflow_desktop::collections;
impl State {
    pub(super) fn packs(&self, mut body: El) -> El {
        body = body.child(line(
            "独立词库",
            primary("导入词库", |s, tx| {
                s.file(FileAction::PackIn(PackMode::New), tx)
            }),
        ));
        if collections::validate_scopes(&self.p).is_err() {
            return body.child(hint(tr("无效的词库使用范围")));
        }
        for (key, pack) in self.p["packs"].as_object().unwrap() {
            let name = key.clone();
            let save = key.clone();
            let append = key.clone();
            let replace = key.clone();
            let target = key.clone();
            let on = pack["enabled"] == true;
            let n = pack["entries"].as_array().map_or(0, Vec::len);
            body = body.child(line(
                &format!("{key}    ·    {n}"),
                bar()
                    .child(btn("追加导入", move |s, tx| {
                        s.file(FileAction::PackIn(PackMode::Append(append.clone())), tx)
                    }))
                    .child(btn("替换", move |s, tx| {
                        s.file(FileAction::PackIn(PackMode::Replace(replace.clone())), tx)
                    }))
                    .child(btn("导出", move |s, tx| {
                        s.file(FileAction::PackOut(save.clone()), tx)
                    }))
                    .child(remove("packs", key))
                    .child(toggle(&format!("pack-{key}"), true, on, move |s| {
                        let mut pack = s.p["packs"][&name].clone();
                        if pack.is_object() {
                            pack["enabled"] = json!(!on);
                            s.patch(json!({"packs":{(&name):pack}}));
                        }
                    })),
            ));
            let scope = &self.p["pack_scopes"][key];
            let names = scope_names(scope);
            let summary = if scope.is_null() {
                tr("所有应用").to_owned()
            } else {
                message("仅指定应用 · {}", &[&names])
            };
            body = body.child(data_row(
                &summary,
                btn("使用范围", move |s, _| {
                    let scope = &s.p["pack_scopes"][&target];
                    s.pending = json!({"name":target,"scope":scope,"limited":!scope.is_null(),
                                   "pack":s.p["packs"][&target]});
                    s.a = TextEdit::new(&scope_names(scope));
                    s.dialog = Some(PackScope);
                }),
            ));
        }
        body
    }
    fn phrase(&mut self, key: &str) {
        let before = if key.is_empty() {
            json!({})
        } else {
            json!({(key):self.p["phrases"][key]})
        };
        self.pending = json!({"key":key,"before":before});
        self.a = TextEdit::new(key);
        self.b = TextEdit::new(
            &self.p["phrases"][key]
                .as_str()
                .unwrap_or("")
                .replace("{{nl}}", "\n"),
        );
        self.dialog = Some(Phrase);
    }
    pub(super) fn save_phrase(&mut self) -> Result<()> {
        let key = self.a.text.trim();
        let old = self.pending["key"].as_str().unwrap();
        ensure!(
            old == key || self.p["phrases"].get(key).is_none(),
            "编码已存在"
        );
        let value = self
            .b
            .text
            .trim()
            .replace("\r\n", "\n")
            .replace('\n', "{{nl}}");
        self.db
            .save_phrases(&self.pending["before"], &json!({(key):value}))?;
        self.close();
        self.refresh();
        Ok(())
    }
    pub(super) fn phrases(&self, mut body: El) -> El {
        body = body
            .child(compact(
                "参与拼音候选",
                toggle("inline", true, self.p["settings"]["inline"] == true, |s| {
                    s.set("inline", json!(s.p["settings"]["inline"] != true))
                }),
            ))
            .child(
                bar()
                    .w_full()
                    .h(66.)
                    .child(
                        field(
                            "short-search",
                            &self.query,
                            "搜索编码或内容",
                            false,
                            |s| &mut s.query,
                        )
                        .grow(1.),
                    )
                    .child(btn("批量编辑", |s, _| {
                        let phrases = s.p["phrases"].clone();
                        s.a = TextEdit::new(&inkflow_desktop::lexicon::words(&phrases));
                        s.pending = phrases;
                        s.dialog = Some(Vocab)
                    }))
                    .child(primary("添加短语", |s, _| s.phrase(""))),
            );
        let query = self.query.text.trim().to_lowercase();
        for (key, v) in self.p["phrases"].as_object().unwrap() {
            let text = v.as_str().unwrap_or_default();
            if !(key.contains(&query) || text.to_lowercase().contains(&query)) {
                continue;
            }
            let name = key.clone();
            body = body.child(data_row(
                &format!("{key}    ·    {text}"),
                bar()
                    .child(btn("编辑", move |s, _| s.phrase(&name)))
                    .child(remove("phrases", key)),
            ));
        }
        body
    }
}
pub(super) fn scope_names(value: &V) -> String {
    value["applications"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(V::as_str)
        .collect::<Vec<_>>()
        .join(", ")
}

pub(super) fn scope_draft(s: &State) -> Result<V> {
    if s.pending["limited"] != true {
        return Ok(V::Null);
    }
    let names: Vec<_> =
        s.a.text
            .split(|ch: char| ch.is_whitespace() || matches!(ch, ',' | '，'))
            .filter(|s| !s.is_empty())
            .map(str::to_ascii_lowercase)
            .collect();
    collections::scope(&json!({"applications":names}))
}

fn remove(group: &'static str, key: &str) -> El {
    let name = key.to_owned();
    btn("删除", move |s, _| {
        s.pending = json!({"key":name});
        if group == "phrases" {
            s.pending["before"] = json!({(&name):s.p["phrases"][&name]});
        }
        s.dialog = Some(DeleteEntry(group))
    })
}

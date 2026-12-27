use super::*;
use Dialog::*;
use inkflow_desktop::collections;
impl State {
    fn edit_scene(&mut self, key: &str) {
        let mut draft = self.p["scenes"][key].clone();
        if draft.is_null() {
            draft = json!({});
        }
        let apps = draft["apps"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(V::as_str)
            .collect::<Vec<_>>()
            .join(", ");
        self.page(14);
        self.a = TextEdit::new(key);
        self.b = TextEdit::new(&apps);
        self.pending = json!({"key":key,"draft":draft,"before":self.p["scenes"][key]});
        self.styles = self.theme_choices();
    }
    fn save_scene(&mut self) -> Result<()> {
        let name = self.a.text.trim();
        let old = self.pending["key"].as_str().unwrap();
        ensure!(!name.is_empty(), "请填写场景名称");
        ensure!(
            name == old || self.p["scenes"].get(name).is_none(),
            "已有同名场景"
        );
        ensure!(
            self.p["scenes"][old] == self.pending["before"],
            "场景已变更，请重新打开"
        );
        let mut scene = self.pending["draft"].clone();
        scene["apps"] = json!(
            self.b
                .text
                .split(|c: char| c.is_whitespace() || ",，、".contains(c))
                .filter(|s| !s.is_empty())
                .map(str::to_ascii_lowercase)
                .collect::<Vec<_>>()
        );
        let mut change = json!({(name):scene});
        if !old.is_empty() && old != name {
            change[old] = V::Null;
        }
        if self.patch(json!({"scenes":change})) {
            self.page(11);
        }
        Ok(())
    }
    pub(super) fn choose_scene(&mut self, k: &str, value: &str) {
        if k == "manual" {
            let mut patch = json!({});
            for (name, item) in self.p["scenes"].as_object().unwrap() {
                if (item["manual"] == true) != (name == value) {
                    patch[name] = item.clone();
                    patch[name]["manual"] = json!(name == value);
                }
            }
            if patch != json!({}) {
                self.patch(json!({"scenes":patch}));
            }
            return;
        }
        let draft = &mut self.pending["draft"];
        if matches!(k, "theme" | "language") {
            if value.is_empty() {
                draft.as_object_mut().unwrap().remove(k);
            } else {
                draft[k] = json!(value);
            }
        } else {
            if !draft["settings"].is_object() {
                draft["settings"] = json!({});
            }
            if value.is_empty() {
                draft["settings"].as_object_mut().unwrap().remove(k);
            } else {
                draft["settings"][k] = json!(value == "1");
            }
        }
    }
    pub(super) fn scenes(&self, mut body: El) -> El {
        let mut items = pairs(&[("", "按应用自动切换")]);
        let mut manual = "";
        for (key, v) in self.p["scenes"].as_object().unwrap() {
            items.push((key.clone(), key.clone()));
            if v["manual"] == true {
                manual = key;
            }
        }
        body = body
            .child(line("当前场景", dropdown("scene:manual", manual, items)))
            .child(line("应用偏好", btn("管理应用", |s, _| s.page(6))))
            .child(line(
                "我的场景",
                primary("新建场景", |s, _| s.edit_scene("")),
            ));
        for (name, v) in self.p["scenes"].as_object().unwrap() {
            let key = name.clone();
            let apps = v["apps"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(V::as_str)
                .collect::<Vec<_>>();
            let caption = if apps.is_empty() {
                name.clone()
            } else {
                format!("{name}    ·    {}", apps.join("、"))
            };
            body = body.child(data_row(
                &caption,
                bar()
                    .child(btn("编辑", move |s, _| s.edit_scene(&key)))
                    .child(remove("scenes", name)),
            ));
        }
        body
    }
    pub(super) fn scene_editor(&self, mut body: El) -> El {
        let d = &self.pending["draft"];
        let mut styles = pairs(&[("", "跟随全局")]);
        styles.extend(self.styles.clone());
        body = body
            .child(
                bar()
                    .w_full()
                    .h(56.)
                    .child(field("scene-name", &self.a, "场景名称", false, |s| &mut s.a).grow(1.))
                    .child(primary("保存", |s, _| {
                        if let Err(e) = s.save_scene() {
                            s.note(e)
                        }
                    })),
            )
            .child(
                bar().w_full().h(54.).child(
                    field(
                        "scene-apps",
                        &self.b,
                        "应用标识，用逗号分隔，如 code, gedit",
                        false,
                        |s| &mut s.b,
                    )
                    .grow(1.),
                ),
            )
            .child(compact(
                "输入语言",
                dropdown(
                    "scene:language",
                    d["language"].as_str().unwrap_or("default"),
                    pairs(&LANG),
                ),
            ))
            .child(compact(
                "候选主题",
                dropdown("scene:theme", d["theme"].as_str().unwrap_or(""), styles),
            ));
        for k in collections::FLAGS {
            let mut options = pairs(&[("", "跟随全局"), ("0", "停用")]);
            if k != "learning" {
                options.push(("1".into(), tr("开启").into()));
            }
            let selected = match d["settings"][k].as_bool() {
                None => "",
                Some(true) => "1",
                Some(false) => "0",
            };
            body = body.child(compact(
                REG["settings"][k]["title"].as_str().unwrap(),
                dropdown(&format!("scene:{k}"), selected, options),
            ));
        }
        let custom = d["packs"].is_array();
        body = body.child(compact(
            "单独指定词库",
            toggle("scene-packs", true, custom, move |s| {
                let draft = &mut s.pending["draft"];
                if custom {
                    draft.as_object_mut().unwrap().remove("packs");
                } else {
                    draft["packs"] = json!(
                        s.p["packs"]
                            .as_object()
                            .unwrap()
                            .iter()
                            .filter(|(_, v)| v["enabled"] == true)
                            .map(|(k, _)| k)
                            .collect::<Vec<_>>()
                    );
                }
            }),
        ));
        if custom {
            for name in self.p["packs"].as_object().unwrap().keys() {
                let key = name.clone();
                let enabled = d["packs"].as_array().unwrap().iter().any(|x| x == name);
                body = body.child(data_row(
                    name,
                    toggle(&format!("use-{name}"), true, enabled, move |s| {
                        let list = s.pending["draft"]["packs"].as_array_mut().unwrap();
                        if enabled {
                            list.retain(|x| x != &key)
                        } else {
                            list.push(json!(key))
                        }
                    }),
                ));
            }
        }
        body
    }
    pub(super) fn packs(&self, mut body: El) -> El {
        body = body
            .child(line("个人词库", btn("管理词条", |s, _| s.page(2))))
            .child(line(
                "独立词库",
                bar()
                    .child(btn("内置词库", |s, _| s.dialog = Some(Packs)))
                    .child(primary("导入词库", |s, tx| {
                        s.file(FileAction::PackIn, tx)
                    })),
            ));
        for (key, pack) in self.p["packs"].as_object().unwrap() {
            let name = key.clone();
            let save = key.clone();
            let update = key.clone();
            let on = pack["enabled"] == true;
            let n = pack["entries"].as_array().map_or(0, Vec::len);
            body = body.child(line(
                &format!("{key}    ·    {n}"),
                bar()
                    .child(btn("更新", move |s, tx| {
                        s.pack_name = update.clone();
                        s.file(FileAction::PackUpdate, tx)
                    }))
                    .child(btn("导出", move |s, tx| {
                        s.pack_name = save.clone();
                        s.file(FileAction::PackOut, tx)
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
                "参与全拼候选",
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
                        let text = s.db.vocabulary();
                        s.pending = collections::phrase_map(&text);
                        s.a = TextEdit::new(&text);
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

use super::*;
use Dialog::*;
use FileAction::*;
use pages::{PANEL, key_name};
fn chord(ev: &KeyEvent) -> Option<String> {
    let mut out = String::new();
    for (held, name) in [
        (ev.mods.ctrl || ev.mods.cmd, "Control+"),
        (ev.mods.alt, "Alt+"),
        (ev.mods.logo, "Super+"),
        (ev.mods.shift, "Shift+"),
    ] {
        if held {
            out.push_str(name);
        }
    }
    let raw = match &ev.key {
        Key::Command(ch) => ch.to_string(),
        Key::Text(t) => t.clone(),
        Key::Function(n) => format!("F{n}"),
        Key::PageUp => "Page_Up".into(),
        Key::PageDown => "Page_Down".into(),
        Key::Backspace => "BackSpace".into(),
        Key::Enter => "Return".into(),
        k @ (Key::Up
        | Key::Down
        | Key::Left
        | Key::Right
        | Key::Delete
        | Key::Tab
        | Key::Home
        | Key::End
        | Key::Insert) => format!("{k:?}"),
        _ => return None,
    };
    let key = match raw.as_str() {
        " " => "space",
        "." | ">" => "period",
        "," | "<" => "comma",
        "-" | "_" => "minus",
        "=" | "+" => "equal",
        "[" | "{" => "bracketleft",
        "]" | "}" => "bracketright",
        ";" | ":" => "semicolon",
        "/" | "?" => "slash",
        "'" | "\"" => "apostrophe",
        "\\" | "|" => "backslash",
        "`" | "~" => "grave",
        _ => &raw,
    };
    if key.len() == 1 && out == "Shift+" {
        out += &key.to_ascii_uppercase()
    } else if key.len() == 1 {
        out += &key.to_ascii_lowercase()
    } else {
        out += key
    }
    Some(out)
}
pub(super) fn on_key(s: &mut State, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if s.busy {
        return true;
    }
    if s.menu.as_ref().is_some_and(|m| m.wheel.is_some()) {
        return s.wheel_key(&ev.key, tx);
    }
    if let Some(m) = &mut s.menu {
        match ev.key {
            Key::Escape => s.menu = None,
            Key::Up => m.cursor = m.cursor.saturating_sub(1),
            Key::Down => m.cursor = (m.cursor + 1).min(m.items.len() - 1),
            Key::Enter => {
                let v = m.items[m.cursor].0.clone();
                s.choose(v, tx);
            }
            _ => return false,
        }
        return true;
    }
    if s.dialog.is_some() && ev.key == Key::Escape {
        s.close();
        return true;
    }
    if matches!(s.dialog, Some(Record(_))) {
        if let Some(key) = chord(ev) {
            s.pending = json!(key);
        }
        return true;
    }
    false
}
impl State {
    pub(super) fn record(&mut self, k: &str, _: &mut Tx) {
        self.pending = self.p["shortcuts"][k].clone();
        self.dialog = Some(Record(k.into()));
    }
    pub(super) fn batch_dialog(&mut self, rows: V, remove: bool, skipped: usize) {
        if rows.as_array().is_none_or(Vec::is_empty) {
            self.note(if remove {
                "没有可清理的词条"
            } else {
                "没有可导入的新词条"
            });
            return;
        }
        self.pending = json!({"rows":rows,"skipped":skipped});
        self.dialog = Some(Batch { remove });
    }
    pub(super) fn file(&mut self, action: FileAction, tx: &mut Tx) {
        let name = match action {
            PackOut => Some("InkFlow-pack.json"),
            ProfileOut => Some("InkFlow.json"),
            ThemeOut => Some("InkFlow-theme.json"),
            WeightsOut => Some("InkFlow-weights.json"),
            WordsOut => Some("InkFlow-words.json"),
            _ => None,
        };
        let options = rune::FileDialogOptions {
            title: tr(if name.is_some() { "导出" } else { "导入" }).into(),
            file_name: name.map(String::from),
            ..Default::default()
        };
        let callback = move |s: &mut State, r: rune::FileDialogResult, _: &mut Tx| match r {
            Ok(Some(path)) => {
                if let Err(e) = s.handle_file(action, path) {
                    s.note(e)
                }
            }
            Err(e) => s.note(message("文件选择失败 {}", &[&format!("{e:?}")])),
            _ => {}
        };
        if name.is_some() {
            tx.save_file(options, callback)
        } else {
            tx.open_file(options, callback)
        }
    }
    fn handle_file(&mut self, action: FileAction, path: PathBuf) -> Result<()> {
        match action {
            PackIn | PackUpdate => {
                let update = action == PackUpdate;
                let (rows, skipped) = lexicon::import(&path, &[])?;
                let entries = inkflow_desktop::collections::pairs(&rows);
                let n = entries.as_array().unwrap().len();
                ensure!(n > 0, "没有可导入的编码和词条");
                self.a = TextEdit::new(if update {
                    &self.pack_name
                } else {
                    path.file_stem()
                        .and_then(|v| v.to_str())
                        .unwrap_or("")
                        .trim_end_matches(".dict")
                });
                self.pending = json!({"entries":entries,"skipped":skipped+rows.len()-n});
                self.dialog = Some(PackImport(update));
            }
            PackOut => {
                let entries = self.p["packs"][&self.pack_name]["entries"]
                    .as_array()
                    .context("词库不存在")?;
                let data: Vec<_> = entries
                    .iter()
                    .map(|e| json!({"kind":"quick","key":e[0],"value":e[1]}))
                    .collect();
                put(&path, dump(&json!(data)))?;
            }
            ProfileOut => put(&path, dump(&self.db.profile()))?,
            ThemeOut => put(&path, dump(&themes::bundle(self.db.files(&self.active)?)))?,
            WordsOut => put(&path, dump(&json!(self.rows)))?,
            WeightsOut => {
                let data = dump(&lexicon::weights_file(&json!(self.rows)));
                lexicon::parse_weights(&data)?;
                ensure!(data.len() <= 8 * 1024 * 1024, "词频文件过大");
                put(&path, data)?;
            }
            WeightsIn => {
                self.pending = lexicon::parse_weights(&read(&path, 8 * 1024 * 1024)?)?;
                self.dialog = Some(RestoreWeights);
            }
            ProfileIn => {
                self.pending = serde_json::from_str(&read(&path, 4_000_000)?)?;
                self.dialog = Some(ImportProfile);
            }
            ThemeIn => {
                let raw = read(&path, inkflow_desktop::assets::PACKAGE_LIMIT)?;
                let text = raw.trim();
                let text = if let Some(fence) =
                    text.strip_prefix("```").and_then(|v| v.strip_suffix("```"))
                {
                    fence.trim().strip_prefix("json").unwrap_or(fence).trim()
                } else {
                    text
                };
                let f = themes::unpack(&serde_json::from_str(text)?)?;
                self.job(
                    move |db| db.switch_theme(None, Some(f), false, false),
                    |s, _| {
                        s.close();
                        s.refresh()
                    },
                );
            }
            WordsIn => {
                let (items, skipped) = lexicon::import(&path, &self.rows)?;
                self.batch_dialog(json!(items), false, skipped);
            }
        }
        Ok(())
    }
    fn reset(&mut self) {
        let patch = match self.page {
            0 => {
                let mut patch = json!({"shortcuts":{"switch":DEFAULT["shortcuts"]["switch"]}});
                for k in ["scheme", "remember", "correct", "mixed", "output_script"] {
                    patch["settings"][k] = DEFAULT["settings"][k].clone();
                }
                patch
            }
            1 => json!({"shortcuts":DEFAULT["shortcuts"]}),
            16 => json!({"settings":inkflow_desktop::sound_defaults()}),
            3 => {
                self.style("ink".into(), 17, true);
                json!({"settings":{"count":5,"renderer":DEFAULT["settings"]["renderer"]}})
            }
            _ => json!({"settings":DEFAULT["settings"],"shortcuts":DEFAULT["shortcuts"]}),
        };
        if self.patch(patch) {
            self.close();
        }
    }
    fn save(&mut self) -> Result<()> {
        let Some(d) = self.dialog.clone() else {
            return Ok(());
        };
        let old = self.pending.clone();
        match d {
            Phrase => self.save_phrase()?,
            PackImport(update) => {
                let name = self.a.text.trim();
                let prev = &self.p["packs"][name];
                ensure!(update == prev.is_object(), "词库重名或已删除");
                let enabled = prev["enabled"].as_bool().unwrap_or(true);
                if self
                    .patch(json!({"packs":{(name):{"enabled":enabled,"entries":old["entries"]}}}))
                {
                    self.close();
                }
            }
            DeleteEntry(group) => {
                let id = old["key"].as_str().context("未选择项目")?;
                if group == "phrases" {
                    self.db.save_phrases(&old["before"], &json!({}))?;
                    self.close();
                    self.refresh();
                    return Ok(());
                }
                let mut delta = json!({(group):{(id):null}});
                if group == "packs" {
                    for (key, scene) in self.p["scenes"].as_object().unwrap() {
                        if scene["packs"]
                            .as_array()
                            .is_some_and(|v| v.iter().any(|x| x == id))
                        {
                            let mut row = scene.clone();
                            row["packs"].as_array_mut().unwrap().retain(|x| x != id);
                            delta["scenes"][key] = row;
                        }
                    }
                }
                if self.patch(delta) {
                    self.close();
                }
            }
            Reset => self.reset(),
            ResetWeight => self.edit(json!({"action":"reset-weight","old":old})),
            RestoreWeights => {
                let rows = old.as_array().context("缺少词频")?.clone();
                let total = rows.len();
                self.job(
                    move |db| db.restore_weights(&rows),
                    move |s, n| {
                        s.close();
                        s.load_words();
                        s.note(message("已匹配 {} / {} 条词频", &[&n, &total]));
                    },
                );
            }
            Record(key) => self.key(&key, old.as_str().context("请按下快捷键")?),
            Rule => {
                let app = self.a.text.trim().to_ascii_lowercase();
                ensure!(inkflow_desktop::valid_app(&app), "请输入有效的应用标识");
                ensure!(self.p["applications"].get(&app).is_none(), "应用已在列表中");
                if self.patch(json!({"applications":{(app):rule(&self.policy,self.native)}})) {
                    self.close();
                }
            }
            ClearModes => {
                let _g = self.db.lock()?;
                put(&self.db.home.join("modes.conf"), "")?;
                self.db
                    .publish(&self.db.prefs(), &json!({"applications":{}}))?;
                self.close();
                self.refresh();
            }
            ImportProfile => {
                self.db.import_profile(&old)?;
                self.close();
                self.refresh();
            }
            Vocab => {
                self.db.save_vocab(&old, &self.a.text)?;
                self.close();
                self.refresh();
            }
            Word { delete } => {
                let mut v = V::Null;
                if !delete {
                    let k = self.a.text.trim();
                    let vtext = self.b.text.trim();
                    ensure!(!k.is_empty() && !vtext.is_empty(), "请填写输入码和内容");
                    ensure!(
                        self.kind != "quick" || k.bytes().all(|c| c.is_ascii_alphabetic()),
                        "快捷短语输入码仅支持英文字母"
                    );
                    v = json!({"kind":self.kind,"key":k,"value":vtext});
                    if let Some(n) = old["weight"].as_u64() {
                        v["weight"] = json!(n.min(100_000_000));
                    }
                }
                self.edit(json!({"action":"edit","old":old,"new":v}));
            }
            Adjust { remove } => {
                let n = if remove {
                    1
                } else {
                    self.a.text.parse::<u64>().unwrap_or_default()
                };
                ensure!(
                    (1..=100_000_000).contains(&n),
                    "请输入 1 到 100000000 之间的整数"
                );
                self.edit(json!({"action":"adjust","old":old,"weight":n,"remove":remove}));
            }
            Batch { remove } => {
                self.job(
                    move |db| db.batch(old["rows"].as_array().context("无词条")?, remove),
                    |s, n| {
                        s.close();
                        s.load_words();
                        s.note(message("已处理 {} 条", &[&n]));
                    },
                );
            }
            #[cfg(not(windows))]
            Install { ibus } => self.job(
                move |db| {
                    let mut cmd = Command::new("bash");
                    cmd.arg(db.root.join("install.sh"));
                    if ibus {
                        cmd.arg("--ibus");
                    }
                    let r = cmd.output()?;
                    ensure!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
                    Ok(())
                },
                move |s, _| {
                    s.close();
                    s.refresh();
                    s.note(if ibus {
                        "请重新登录，在系统键盘设置中添加中文输入源 InkFlow"
                    } else {
                        "请重新登录后切换到 InkFlow"
                    });
                },
            ),
            _ => self.close(),
        }
        Ok(())
    }
    fn edit(&mut self, request: V) {
        self.job(
            move |db| db.edit_dict(request),
            |s, _| {
                s.close();
                s.load_words();
            },
        );
    }
    pub(super) fn sheet(&self, d: &Dialog, h: f32) -> El {
        let mut content = col().w_full().gap(12.);
        let mut buttons = bar().w_full();
        let (title, action) = match d {
            DeleteEntry(group) => {
                content =
                    content.child(label(self.pending["key"].as_str().unwrap_or(""), 0xeeeeee));
                match *group {
                    "packs" => ("删除词库并解除场景绑定？", "删除"),
                    "scenes" => ("删除场景？", "删除"),
                    _ => ("删除短语？", "删除"),
                }
            }
            PackImport(update) => {
                if *update {
                    content = content.child(label(&self.a.text, 0xeeeeee));
                } else {
                    content =
                        content.child(field("pack-name", &self.a, "词库名称", false, |s| {
                            &mut s.a
                        }));
                }
                content = content.child(hint(&message(
                    "{} 条词条    跳过 {} 条",
                    &[
                        &self.pending["entries"].as_array().unwrap().len(),
                        &self.pending["skipped"],
                    ],
                )));
                if *update {
                    ("替换词库内容？", "更新")
                } else {
                    ("导入独立词库", "导入")
                }
            }
            Phrase => {
                content = content
                    .child(field(
                        "phrase-key",
                        &self.a,
                        "编码，如 weekly",
                        false,
                        |s| &mut s.a,
                    ))
                    .child(field("phrase-body", &self.b, "短语内容", true, |s| {
                        &mut s.b
                    }));
                let mut actions = bar();
                for (label, value) in [
                    ("日期", "{{date}}"),
                    ("时间", "{{time}}"),
                    ("星期", "{{weekday}}"),
                    ("换行", "\n"),
                ] {
                    actions = actions.child(btn(label, move |s, _| s.b.insert_user(value)));
                }
                content = content.child(actions);
                ("快捷短语", "保存")
            }
            Reset => (
                match self.page {
                    0 => "恢复输入习惯和切换键？",
                    1 => "恢复所有快捷键？",
                    3 => "恢复候选样式和渲染方式？",
                    16 => "关闭打字音效，恢复默认音效包和各项音量？",
                    _ => "恢复输入、学习选项和所有快捷键？",
                },
                "恢复默认",
            ),
            Record(k) => {
                content = content.child(hint(tr("按下组合键或功能键"))).child(
                    text(key_name(self.pending.as_str().unwrap_or("")))
                        .font(TextStyle::new(21., 600.))
                        .color(Color::WHITE),
                );
                let name = k.clone();
                buttons = buttons
                    .child(btn("禁用", |s, _| s.pending = json!("")))
                    .child(btn("默认", move |s, _| {
                        s.pending = DEFAULT["shortcuts"][&name].clone()
                    }));
                (REG["shortcuts"][k].as_str().unwrap(), "保存")
            }
            Rule => {
                content = content
                    .child(field(
                        "application",
                        &self.a,
                        "应用标识，例如 firefox",
                        false,
                        |s| &mut s.a,
                    ))
                    .child(compact(
                        "输入语言",
                        dropdown("new-rule", &self.policy, pairs(&LANG)),
                    ))
                    .child(compact(
                        "候选窗",
                        dropdown(
                            "new-native",
                            if self.native { "native" } else { "auto" },
                            pairs(&PANEL),
                        ),
                    ));
                ("添加应用", "添加")
            }
            ClearModes => ("清除应用语言记忆？", "清除"),
            ImportProfile => ("导入设置并备份当前配置？", "导入"),
            ResetWeight => ("恢复这个词的出厂权重？", "恢复"),
            RestoreWeights => {
                let n = self.pending.as_array().map_or(0, Vec::len);
                content = content.child(hint(&message("合并 {} 条，覆盖相同词的权重。", &[&n])));
                ("备份当前词频并恢复？", "恢复")
            }
            #[cfg(not(windows))]
            Install { ibus } => {
                if !self.db.base.join(".managed").is_file()
                    && self.db.root.join("lib/inkflow-ibus").is_file()
                {
                    let alternate = !ibus;
                    buttons = buttons.child(btn(
                        if *ibus {
                            "改用 Fcitx5"
                        } else {
                            "改用 IBus"
                        },
                        move |s, _| s.dialog = Some(Install { ibus: alternate }),
                    ));
                }
                if *ibus {
                    content =
                        content.child(hint(tr("IBus 使用系统候选窗，仅支持键盘选词。")).wrap());
                    ("安装 InkFlow 到 IBus？", "继续")
                } else {
                    ("安装 InkFlow 并重启 Fcitx5？", "继续")
                }
            }
            Vocab => {
                content = content.child(field("vocab", &self.a, "", true, |s| &mut s.a));
                buttons = buttons.child(btn("清除", |s, _| s.a = TextEdit::default()));
                ("简拼与英文写法", "保存")
            }
            Word { delete: true } | Adjust { remove: true } => {
                content = content.child(hint(self.pending["value"].as_str().unwrap_or("")).wrap());
                if matches!(d, Word { .. }) {
                    ("删除个人词条？", "删除")
                } else {
                    ("隐藏这个候选词？", "隐藏")
                }
            }
            Word { delete: false } => {
                content = content
                    .child(compact(
                        "类型",
                        dropdown("entry-kind", &self.kind, pairs(&KIND)),
                    ))
                    .child(field("code", &self.a, "输入码", false, |s| &mut s.a))
                    .child(field("value", &self.b, "内容", false, |s| &mut s.b));
                (
                    if self.pending.is_null() {
                        "添加词条"
                    } else {
                        "编辑词条"
                    },
                    "保存",
                )
            }
            Adjust { remove: false } => {
                buttons = buttons.child(btn("恢复默认", |s, _| s.dialog = Some(ResetWeight)));
                content = content
                    .child(hint(self.pending["value"].as_str().unwrap_or("")))
                    .child(field("freq", &self.a, "词频", false, |s| &mut s.a));
                ("调整词频", "保存")
            }
            Batch { remove } => {
                let rows = self.pending["rows"].as_array().unwrap();
                let msg = if *remove {
                    message("删除筛选出的 {} 条，清理前自动备份。", &[&rows.len()])
                } else {
                    message(
                        "合并 {} 条，跳过 {} 条。",
                        &[&rows.len(), &self.pending["skipped"]],
                    )
                };
                content = content.child(hint(&msg)).child(
                    hint(
                        &rows
                            .iter()
                            .take(6)
                            .map(|v| v["value"].as_str().unwrap_or(""))
                            .collect::<Vec<_>>()
                            .join("、"),
                    )
                    .truncate(),
                );
                if *remove {
                    ("清理个人词条", "删除")
                } else {
                    ("导入个人词条", "导入")
                }
            }
            Manage => {
                let mut list = col()
                    .key("theme-list")
                    .w_full()
                    .h((h - 245.).min(290.))
                    .scroll(ScrollSpec::default());
                for (k, name) in &self.styles {
                    let id = k.clone();
                    list = list.child(data_row(
                        name,
                        if *k == self.active {
                            hint(tr("当前"))
                        } else {
                            btn("使用", move |s, _| s.activate(id.clone()))
                        },
                    ));
                }
                content = content.child(list);
                buttons = buttons
                    .child(btn("导入主题", |s, tx| s.file(ThemeIn, tx)))
                    .child(btn("导出当前", |s, tx| s.file(ThemeOut, tx)));
                ("管理主题", "")
            }
        };
        buttons = buttons.child(spacer()).child(btn(
            if action.is_empty() {
                "关闭"
            } else {
                "取消"
            },
            |s, _| s.close(),
        ));
        if !action.is_empty() {
            buttons = buttons.child(primary(action, |s, _| {
                if let Err(e) = s.save() {
                    s.note(e)
                }
            }));
        }
        let sheet = col()
            .key("dialog")
            .modal(true, |s: &mut State| s.close())
            .w(470.)
            .max_h(h - 40.)
            .gap(18.)
            .padding(24.)
            .fill(c(0x191919))
            .radius(15.)
            .border(1., c(0x383838))
            .child(
                text(tr(title).to_string())
                    .wrap()
                    .font(TextStyle::new(18., 600.))
                    .color(Color::WHITE),
            )
            .child(content)
            .child(buttons);
        el().absolute(0., 0.)
            .w_full()
            .h_full()
            .center()
            .fill(Color::BLACK.alpha(0.62))
            .child(sheet)
    }
}

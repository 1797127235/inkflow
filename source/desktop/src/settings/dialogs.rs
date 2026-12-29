use super::*;
use Dialog::*;
use FileAction::*;
use pages::{PANEL, key_name};
pub(super) fn chord(ev: &KeyEvent) -> Option<String> {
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
    if s.load_error.is_some() { return false; }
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
        self.extensions.clear();
        self.pending = self.p["shortcuts"][k].clone();
        self.dialog = Some(Record(k.into()));
    }
    pub(super) fn file(&mut self, action: FileAction, tx: &mut Tx) {
        let name = match action {
            PackOut(_) => Some("InkFlow-pack.json"),
            ProfileOut => Some("InkFlow.json"),
            ThemeOut => Some("InkFlow-theme.json"),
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
            PackIn(mode) => {
                let preview = self.db.preview_pack(mode, &path)?;
                if preview.mode.target().is_none() {
                    self.a = TextEdit::new(
                        path.file_stem()
                            .and_then(|v| v.to_str())
                            .unwrap_or("")
                            .trim_end_matches(".dict"),
                    );
                }
                self.note.clear();
                self.dialog = Some(PackImport(preview.into()));
            }
            PackOut(name) => {
                let entries = self.p["packs"][&name]["entries"]
                    .as_array()
                    .context("词库不存在")?;
                let data: Vec<_> = entries
                    .iter()
                    .map(|e| json!({"kind":"pack","key":e[0],"value":e[1]}))
                    .collect();
                put(&path, dump(&json!(data)))?;
            }
            ProfileOut => put(&path, dump(&self.db.profile()?))?,
            ThemeOut => put(&path, dump(&themes::bundle(self.db.files(&self.active)?)))?,
            ProfileIn => {
                self.pending = serde_json::from_str(&read(&path, 4_000_000)?)?;
                self.dialog = Some(ImportProfile);
            }
            ThemeIn => {
                let f = themes::read_package(&path)?;
                self.job(
                    move |db| db.switch_theme(None, Some(f), false, false),
                    |s, _| {
                        s.close();
                        s.refresh()
                    },
                );
            }
        }
        Ok(())
    }
    fn reset(&mut self) {
        let patch = match self.page {
            0 => {
                let mut patch = json!({"shortcuts":{"switch":DEFAULT["shortcuts"]["switch"]}});
                for k in ["scheme", "remember", "mixed", "output_script"] {
                    patch["settings"][k] = DEFAULT["settings"][k].clone();
                }
                patch
            }
            1 => json!({"shortcuts":DEFAULT["shortcuts"]}),
            3 => {
                let mut patch = json!({"settings":{"count":DEFAULT["settings"]["count"]}});
                if self.frontend.supports("settings", "renderer") {
                    self.activate(themes::STOCK[0].into());
                    patch["settings"]["renderer"] = DEFAULT["settings"]["renderer"].clone();
                }
                patch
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
            PackScope => {
                let name = old["name"].as_str().context("未选择项目")?;
                let scope = dictionaries::scope_draft(self)?;
                let patch = json!({"pack_scopes":{(name):scope}});
                let before =
                    json!({"packs":{(name):old["pack"]},"pack_scopes":{(name):old["scope"]}});
                let revision = Store::scope_revision(&patch, &before).context("未选择项目")?;
                self.db.change(patch, false, false, Some(&revision))?;
                self.close();
                self.refresh();
            }
            Phrase => self.save_phrase()?,
            PackImport(preview) => {
                self.db.save_pack(&preview, &self.a.text)?;
                self.close();
                self.refresh();
                self.note(message("已导入 {} 条", &[&preview.count()]));
            }
            DeleteEntry(group) => {
                let id = old["key"].as_str().context("未选择项目")?;
                if group == "phrases" {
                    self.db.save_phrases(&old["before"], &json!({}))?;
                    self.close();
                    self.refresh();
                    return Ok(());
                }
                if self.patch(json!({(group):{(id):null}})) {
                    self.close();
                }
            }
            Reset => self.reset(),
            Record(key) => self.key(&key, old.as_str().context("请按下快捷键")?),
            Rule => {
                let raw = self.a.text.trim();
                let base = raw.split('|').next().unwrap_or_default();
                let mut app = base.to_ascii_lowercase();
                if cfg!(windows) && app.ends_with(".exe") { app.truncate(app.len()-4); }
                app.push_str(&raw[base.len()..]);
                ensure!(inkflow_desktop::valid_rule_key(&app), "请输入有效的应用标识或窗口条件");
                ensure!(self.p["applications"].get(&app).is_none(), "应用已在列表中");
                if self.patch(json!({"applications":{(app):rule(&self.policy,self.native,&self.preedit)}})) {
                    self.close();
                }
            }
            ClearModes => {
                self.db.clear_modes()?;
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
    pub(super) fn sheet(&self, d: &Dialog, h: f32) -> El {
        let mut content = col().w_full().gap(12.);
        let mut buttons = bar().w_full();
        let (title, action) = match d {
            DeleteEntry(group) => {
                content =
                    content.child(label(self.pending["key"].as_str().unwrap_or(""), 0xeeeeee));
                match *group {
                    "packs" => ("删除词库？", "删除"),
                    _ => ("删除短语？", "删除"),
                }
            }
            PackScope => {
                let limited = self.pending["limited"] == true;
                let name = self.pending["name"].as_str().unwrap_or("");
                let old = &self.pending["scope"];
                let current = if old.is_null() {
                    tr("所有应用").to_owned()
                } else {
                    dictionaries::scope_names(old)
                };
                content = content
                    .child(
                        label(&message("{} · 当前范围 {}", &[&name, &current]), 0xeeeeee)
                            .truncate(),
                    )
                    .child(compact(
                        "仅指定应用",
                        toggle("scope-limited", true, limited, |s| {
                            s.pending["limited"] = json!(s.pending["limited"] != true);
                        }),
                    ));
                if limited {
                    content = content
                        .child(
                            field(
                                "pack-apps",
                                &self.a,
                                "应用标识，如 code, firefox",
                                false,
                                |s| &mut s.a,
                            )
                            .key("scope-field"),
                        )
                        .child(
                            hint(tr("多个标识用逗号分隔，可在「管理应用」查看标识。"))
                                .key("scope-help")
                                .wrap(),
                        );
                }
                let preview = match dictionaries::scope_draft(self) {
                    Ok(scope) if scope.is_null() => {
                        tr("启用后将在所有普通应用中参与候选。").to_owned()
                    }
                    Ok(scope) => message(
                        "启用后仅用于 {}。其他应用和未知应用将停用此词库。",
                        &[&dictionaries::scope_names(&scope)],
                    ),
                    Err(_) => tr("请填写有效的应用标识").to_owned(),
                };
                content = content.child(hint(&preview).key("scope-preview").wrap().max_h(84.));
                ("使用范围", "保存")
            }
            PackImport(preview) => {
                let (title, action) = match preview.mode {
                    PackMode::New => ("导入独立词库", "导入"),
                    PackMode::Append(_) => ("追加导入", "确认追加"),
                    PackMode::Replace(_) => ("替换词库内容？", "确认替换"),
                };
                if let Some(name) = preview.mode.target() {
                    content = content.child(label(name, 0xeeeeee).wrap());
                } else {
                    content =
                        content.child(field("pack-name", &self.a, "词库名称", false, |s| {
                            &mut s.a
                        }));
                }
                let counts = if matches!(preview.mode, PackMode::Replace(_)) {
                    "导入 {} 条    文件内重复 {} 条    无效 {} 条"
                } else {
                    "新增 {} 条    重复 {} 条    无效 {} 条"
                };
                content = content.child(
                    label(
                        &message(
                            counts,
                            &[&preview.count(), &preview.duplicates, &preview.invalid],
                        ),
                        0xeeeeee,
                    )
                    .wrap(),
                );
                let action = if preview.count() == 0 {
                    content = content.child(hint(tr("没有可导入的新词条")));
                    ""
                } else if let Err(error) = preview.check_limits(&self.a.text) {
                    content = content.child(hint(tr(&error.to_string())).wrap());
                    ""
                } else {
                    if preview.mode.target().is_some() {
                        let summary = if matches!(preview.mode, PackMode::Append(_)) {
                            "保留原有 {} 条，追加后共 {} 条。"
                        } else {
                            "原有 {} 条将被替换，替换后共 {} 条。"
                        };
                        content = content.child(
                            hint(&message(summary, &[&preview.previous(), &preview.total()]))
                                .wrap(),
                        );
                    }
                    action
                };
                (title, action)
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
                        dropdown("new-rule", &self.policy, languages(&self.a.text)),
                    ))
                    .child(if self.frontend.supports("settings", "renderer") {
                        compact("候选窗", dropdown("new-native",
                            if self.native { "native" } else { "auto" }, pairs(&PANEL)))
                    } else { el() });
                #[cfg(windows)]
                {
                    content = content.child(hint("窗口规则可填 应用|窗口类 或 应用|窗口类|完整标题"))
                        .child(compact("预编辑位置",
                        dropdown("new-preedit", &self.preedit, pairs(&pages::PREEDIT))));
                }
                ("添加应用", "添加")
            }
            ClearModes => ("清除应用语言记忆？", "清除"),
            ImportProfile => ("导入设置并备份当前配置？", "导入"),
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

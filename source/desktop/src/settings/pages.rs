use super::*;
use rune::{Curve, Easing};
pub(super) const PREEDIT: [(&str, &str); 3] = [
    ("inherit", "跟随全局"), ("inline", "输入框内"), ("panel", "候选窗内"),
];
pub(super) const PANEL: [(&str, &str); 2] = [("auto", "跟随全局"), ("native", "系统候选")];
pub(super) fn key_name(raw: &str) -> String {
    tr(match raw {
        "Shift_L,Shift_R" => "左右 Shift",
        "Shift_L" => "左 Shift",
        "Shift_R" => "右 Shift",
        "Control_L" => "左 Ctrl",
        "Control_R" => "右 Ctrl",
        "Alt_L" => "左 Alt",
        "Alt_R" => "右 Alt",
        "" => "禁用",
        _ => {
            return raw
                .replace("Control", "Ctrl")
                .replace("space", tr("空格"))
                .replace("minus", "−")
                .replace("equal", "=")
                .replace("bracketleft", "[")
                .replace("bracketright", "]")
                .replace("period", ".")
                .replace("Page_", "Page")
                .replace(',', " / ")
                .split('+')
                .map(|part| {
                    if part.len() == 1 {
                        part.to_ascii_uppercase()
                    } else {
                        part.to_string()
                    }
                })
                .collect::<Vec<_>>()
                .join(" + ");
        }
    })
    .to_owned()
}
fn step(n: i64, min: i64, max: i64, f: fn(&mut State, i64)) -> El {
    bar()
        .gap(14.)
        .child(
            btn("−", move |s, _| {
                if n > min {
                    f(s, n - 1)
                }
            })
            .opacity(if n > min { 1. } else { 0.35 }),
        )
        .child(label(&n.to_string(), 0xffffff))
        .child(
            btn("+", move |s, _| {
                if n < max {
                    f(s, n + 1)
                }
            })
            .opacity(if n < max { 1. } else { 0.35 }),
        )
}
fn personalization_entry(page: usize, icon: &'static str) -> El {
    let enter = Curve::tween_proportional(0.16, Easing::ENTER);
    let exit = Curve::tween_proportional(0.20, Easing::EASE_OUT);
    row()
        .key(icon)
        .w_full()
        .h(68.)
        .px(18.)
        .gap(14.)
        .center_y()
        .radius(12.)
        .fill(c(0x171717))
        .border(1., c(0x282828))
        .hover_group()
        .hover_fill(c(0x202020))
        .hover_border(c(0x393939))
        .hover_motion(enter, exit)
        .press_group()
        .press_fill(c(0x1b1b1b))
        .press_motion(Curve::tween(0.07, Easing::EASE_OUT), enter)
        .cursor(Cursor::Pointer)
        .focusable(true)
        .focus_ring(1.5, 2., c(0xbababa))
        .role("button")
        .label(tr(PAGES[page]))
        .child(
            glyph(icon, 36., Color::WHITE)
                .group_scale(1.06)
                .group_press_scale(0.94),
        )
        .child(
            text(tr(PAGES[page]))
                .font(TextStyle::new(16., 500.).lh(24.))
                .color(c(0xe4e4e2))
                .group_color(Color::WHITE)
                .grow(1.),
        )
        .child(
            el().size(28., 28.)
                .radius(14.)
                .center()
                .group_fill(c(0x343434))
                .group_press_scale(0.9)
                .child(glyph("next", 18., c(0xaaaaaa)).group_color(Color::WHITE)),
        )
        .on_press(move |s: &mut State| s.page(page))
}
impl State {
    pub(super) fn hot(&self, k: &'static str) -> El {
        btn(
            &key_name(self.p["shortcuts"][k].as_str().unwrap()),
            move |s, tx| s.record(k, tx),
        )
    }
    pub(super) fn switch(&self, k: &'static str) -> El {
        let a = &self.p["settings"];
        let on = a[k] == true;
        toggle(k, true, on, move |s| s.set(k, json!(!on)))
    }
    fn option(&self, k: &'static str) -> El {
        if self.programs["capabilities"][k] == false {
            return line(REG["settings"][k]["title"].as_str().unwrap(),
                hint(tr("当前方案不支持此开关")));
        }
        line(
            REG["settings"][k]["title"].as_str().unwrap(),
            self.switch(k),
        )
    }
    pub(super) fn render_page(&self, mut body: El) -> El {
        let a = &self.p["settings"];
        let keys = &self.p["shortcuts"];
        match self.page {
            11 => self.packs(body),
            12 => self.phrases(body),
            0 => {
                let current = keys["switch"].as_str().unwrap();
                let mut choices = Vec::new();
                for v in [
                    "Shift_L,Shift_R",
                    "Shift_L",
                    "Shift_R",
                    "Control_L",
                    "Control_R",
                    "",
                    current,
                ] {
                    if !choices.iter().any(|(k, _)| k == v) {
                        choices.push((v.to_owned(), key_name(v)));
                    }
                }
                choices.push(("record".into(), tr("录制组合键…").into()));
                let mut programs = vec![(String::new(), tr("使用内置方案").to_owned())];
                if let Some(items) = self.programs["items"].as_object() {
                    for (id, item) in items {
                        let name = item["name"].as_str().unwrap_or(id);
                        programs.push((id.clone(), format!("{name} · {id}")));
                    }
                }
                let active = self.programs["active"].as_str().unwrap_or_default();
                body.child(line(
                    "界面语言",
                    dropdown(
                        "ui_language",
                        a["ui_language"].as_str().unwrap(),
                        vec![
                            ("auto".into(), tr("跟随系统").into()),
                            ("zh-CN".into(), "简体中文 · zh-CN".into()),
                            ("zh-TW".into(), "繁體中文 · zh-TW".into()),
                            ("en".into(), "English".into()),
                        ],
                    ),
                ))
                .child(line(
                    if self.programs["capabilities"]["output_script"] == false {
                        "中文输出（当前由 Rime 接管，仅设置内置偏好）"
                    } else { "中文输出" },
                    dropdown(
                        "output_script",
                        a["output_script"].as_str().unwrap(),
                        pairs(&[("simplified", "简体"), ("traditional", "繁体")]),
                    ),
                ))
                .child(line(
                    if active.is_empty() { "拼音方案" } else { "内置方案（无痕时使用）" },
                    labeled_dropdown("scheme", a["scheme"].as_str().unwrap()),
                ))
                .child(if programs.len() > 1 {
                    line("Rime 个人方案", dropdown("personal-rime", active, programs))
                } else { el() })
                .child(line("中英文切换", dropdown("switch", current, choices)))
                .child(line(
                    "记住每个应用的输入语言",
                    bar()
                        .gap(19.)
                        .child(
                            hint(tr("管理应用  ›"))
                                .cursor(Cursor::Pointer)
                                .role("button")
                                .focusable(true)
                                .on_press(|s: &mut State| s.page(6)),
                        )
                        .child(self.switch("remember")),
                ))
                .child(self.option("mixed"))
                .child(
                    line("更多输入设置", glyph("next", 19., c(0xaaaaaa)))
                        .cursor(Cursor::Pointer)
                        .focusable(true)
                        .role("button")
                        .on_press(|s: &mut State| s.page(7)),
                )
            }
            1 => {
                for (title, entries) in [
                    ("输入模式", "switch punct width private"),
                    ("候选与翻页", "prev next second third first last remove"),
                    ("日常工具", "calc date unicode chaizi"),
                    (
                        "输入编辑",
                        "expand syllable_left syllable_right erase_syllable reselect",
                    ),
                ] {
                    body = body.child(section(title));
                    for k in entries.split_whitespace() {
                        if !self.frontend.supports("shortcuts", k) {
                            continue;
                        }
                        if keys.get(k).is_none() {
                            continue;
                        }
                        body =
                            body.child(compact(REG["shortcuts"][k].as_str().unwrap(), self.hot(k)));
                    }
                }
                if !self.frontend.rune_panel() {
                    return body;
                }
                #[cfg(windows)]
                {
                    body
                }
                #[cfg(not(windows))]
                body.child(section("系统"))
                    .child(btn("打开 Fcitx5 全局配置", |s, _| match Command::new(
                        "fcitx5-configtool",
                    )
                    .spawn()
                    {
                        Ok(mut p) => {
                            std::thread::spawn(move || p.wait());
                        }
                        Err(_) => s.note("未找到 Fcitx5 配置工具"),
                    }))
            }
            13 => body
                .gap(12.)
                .child(personalization_entry(3, "landscape")),
            15 => self.plugin_page(body),
            3 => {
                let custom = self.frontend.supports("settings", "renderer");
                body = body.child(if custom {
                    line("候选样式", dropdown("style", &self.active, self.styles.clone()))
                } else {
                    hint(tr("IBus 使用系统候选窗，仅支持键盘选词。")).wrap()
                });
                #[cfg(windows)]
                {
                    body = body.child(line("预编辑位置",
                        dropdown("preedit", a["preedit"].as_str().unwrap(), pairs(&PREEDIT[1..]))));
                }
                let count = &REG["settings"]["count"];
                body = body.child(line("每页候选数", step(
                    a["count"].as_i64().unwrap(),
                    count["minimum"].as_i64().unwrap(),
                    count["maximum"].as_i64().unwrap(),
                    |s, n| s.set("count", json!(n)),
                )));
                if !custom { return body; }
                body.child(line(
                    "渲染方式",
                    dropdown(
                        "renderer",
                        a["renderer"].as_str().unwrap(),
                        pairs(&[
                            ("auto", "自动"),
                            ("native", "系统候选"),
                            (
                                "cpu",
                                if cfg!(windows) {
                                    "Rune CPU"
                                } else {
                                    "Rune 静态"
                                },
                            ),
                            (
                                "gpu",
                                if cfg!(windows) {
                                    "Rune GPU"
                                } else {
                                    "Rune 动画"
                                },
                            ),
                        ]),
                    ),
                ))
                .child(line(
                    "自定义主题",
                    btn("管理", |s, _| s.dialog = Some(Dialog::Manage)),
                ))
            }
            4 => {
                body = body.child(line("临时无痕快捷键", self.hot("private")));
                for k in ["learning", "reselect"] {
                    if !self.frontend.supports("settings", k) {
                        continue;
                    }
                    if a.get(k).is_some() {
                        body = body.child(self.option(k));
                    }
                }
                body.child(section("数据管理"))
                    .child(line(
                        "设置、词库与短语",
                        bar()
                            .child(btn("导入", |s, tx| s.file(FileAction::ProfileIn, tx)))
                            .child(btn("导出", |s, tx| s.file(FileAction::ProfileOut, tx))),
                    ))
                    .child(line("应用语言记忆", btn("管理应用", |s, _| s.page(6))))
                    .child(line(
                        "输入设置与快捷键",
                        btn("恢复默认", |s, _| s.dialog = Some(Dialog::Reset)),
                    ))
            }
            5 => {
                let grant = |k: &'static str| {
                    toggle(
                        k,
                        k == "enabled" || self.perm["enabled"] == true,
                        self.perm[k] == true,
                        move |s| s.grant(k),
                    )
                };
                body = body
                    .child(compact("AI 管理（MCP 和 CLI）", grant("enabled")))
                    .child(hint(tr("开启后，AI 可直接编写和部署 Rime 方案、Lua 脚本及异步服务。")).wrap())
                    .child(compact(
                        "连接配置",
                        btn("复制配置", |s, tx| {
                            tx.copy(dump(
                                &json!({"mcpServers":{"inkflow":{"command":s.db.mcp_path()}}}),
                            ));
                            s.note("已复制");
                        }),
                    ))
                    .child(el().h(16.));
                for k in SCOPES {
                    body = body.child(compact(REG["permissions"][k].as_str().unwrap(), grant(k)));
                }
                if self.has_undo {
                    body = body.child(compact(
                        "最近的 AI 修改",
                        btn("撤销", |s, _| {
                            s.job(|db| db.undo(false), |s, _| s.refresh())
                        }),
                    ));
                }
                body
            }
            6 => {
                body = body
                    .child(line(
                        "默认输入语言",
                        dropdown(
                            "english",
                            if a["english"] == true { "en" } else { "zh" },
                            pairs(&[("zh", "中文"), ("en", "英文")]),
                        ),
                    ))
                    .child(self.option("smart"))
                    .child(self.option("remember"))
                    .child(line(
                        "应用规则",
                        btn("添加应用", |s, _| {
                            s.a = TextEdit::default();
                            s.policy = "remember".into();
                            s.native = false;
                            s.preedit = "inherit".into();
                            s.dialog = Some(Dialog::Rule);
                        }),
                    ));
                for (name, v) in self.p["applications"].as_object().unwrap() {
                    let (lang, native, preedit) = split_rule(v.as_str().unwrap());
                    let id = name.clone();
                    body = body.child(compact(
                        name,
                        bar()
                            .child(dropdown(&format!("rule:{name}"), lang, languages(name)))
                            .child(if self.frontend.supports("settings", "renderer") {
                                dropdown(&format!("panel:{name}"),
                                    if native { "native" } else { "auto" }, pairs(&PANEL))
                            } else { el() })
                            .child(btn("删除", move |s, _| {
                                s.patch(json!({"applications":{(&id):null}}));
                            })),
                    ));
                    if cfg!(windows) {
                        body = body.child(compact("预编辑位置",
                            dropdown(&format!("preedit:{name}"), preedit, pairs(&PREEDIT))));
                    }
                }
                if !self.modes.is_empty() {
                    body = body.child(line(
                        "语言记忆",
                        btn("清除记忆", |s, _| s.dialog = Some(Dialog::ClearModes)),
                    ));
                    for (name, mode) in &self.modes {
                        body = body.child(compact(name, hint(mode)));
                    }
                }
                body
            }
            7 => {
                body = body.child(line(
                    "切换时的拼音",
                    dropdown(
                        "pending",
                        keys["pending"].as_str().unwrap(),
                        pairs(&[
                            ("raw", "提交原始拼音"),
                            ("finish", "提交当前候选"),
                            ("cancel", "放弃这次输入"),
                        ]),
                    ),
                ));
                for (title, options) in [
                    ("", "numbers paths"),
                    ("标点", "chinese paired"),
                    ("候选与组句", "split inline"),
                ] {
                    if !title.is_empty() {
                        body = body.child(section(title));
                    }
                    for k in options.split_whitespace() {
                        if !self.frontend.supports("settings", k) {
                            continue;
                        }
                        if a.get(k).is_some() {
                            body = body.child(self.option(k));
                        }
                    }
                }
                body
            }
            8 => self.diagnostics(body),
            _ => body
                .child(line(
                    "切换中英文",
                    hint(&key_name(keys["switch"].as_str().unwrap())),
                ))
                .child(line("选择候选", hint(tr("空格 / 数字键"))))
                .child(line(
                    "展开候选",
                    hint(&key_name(keys["expand"].as_str().unwrap())),
                ))
                .child(line("取消组词", hint("Esc")))
                .child(line("诊断", btn("打开", |s, _| s.page(8)))),
        }
    }
    #[cfg(windows)]
    fn diagnostics(&self, mut body: El) -> El {
        body = body.child(line("Windows 服务", btn("刷新", |s, _| s.diagnose(false))));
        if self.health.is_null() {
            return body;
        }
        let sample = &self.health["runtime"];
        for (name, field) in [
            ("输入服务", &self.health["inputPipe"]), ("候选窗服务", &self.health["panelPipe"]),
            ("插件事件订阅", &self.health["feedbackSubscriptions"]),
            ("渲染后端", &sample["backend"]), ("最近恢复原因", &sample["recovery"]),
            ("候选显示方", &sample["target"]["owner"]), ("光标位置来源", &sample["target"]["anchor"]),
            ("最近编辑错误", &sample["target"]["lastError"]),
        ] {
            body = body.child(line(name, hint(field.as_str().unwrap_or("—"))));
        }
        if sample.is_object() {
            for (name, field) in [("输入进程位数", &sample["target"]["bits"]),
                                  ("窗口规则编号", &sample["target"]["windowRule"]),
                                  ("候选窗进程", &sample["panelPid"]), ("连续退出次数", &sample["failures"]),
                                  ("输入超时", &sample["timeouts"]), ("队列拒绝", &sample["queueRejected"]),
                                  ("反馈丢弃", &sample["feedback"]["dropped"]),
                                  ("合并计数", &sample["feedback"]["merged"]),
                                  ("反馈断开", &sample["feedback"]["disconnected"])] {
                if let Some(n) = field.as_u64() {
                    body = body.child(line(name, hint(&n.to_string())));
                }
            }
        }
        body.child(line(
            "渲染偏好",
            hint(match self.health["renderer"].as_str() {
                Some("native") => tr("系统候选"),
                Some("cpu") => "Rune CPU",
                Some("gpu") => "Rune GPU",
                _ => tr("自动"),
            }),
        ))
    }
    #[cfg(not(windows))]
    fn diagnostics(&self, mut body: El) -> El {
        if !self.frontend.rune_panel() {
            return body.child(hint(tr("IBus 使用系统候选窗，仅支持键盘选词。")).wrap());
        }
        let v = &self.health;
        let mut actions = bar().child(btn("刷新", |s, _| s.diagnose(false)));
        if v["renderer"].is_string() && v["renderer"] != "native" && v["recovering"] != true {
            actions = actions.child(btn("重启候选窗", |s, _| s.diagnose(true)));
        }
        let status = if v.is_null() {
            "未连接"
        } else if v["renderer"] == "native" {
            "系统候选"
        } else if v["recovering"] == true {
            "正在恢复"
        } else if v["asleep"] == true {
            "已休眠"
        } else if v["bound"] != true || v["ready"] != true {
            "系统候选 · 未连接扩展"
        } else if v["backend"] == "cpu" {
            "Rune 静态"
        } else {
            "Rune 动画"
        };
        body = body.child(line(status, actions));
        if v.is_null() {
            return body;
        }
        body = body
            .child(compact(
                "个人词库",
                hint(tr(if v["personal"] == true {
                    "已加载"
                } else {
                    "未加载"
                })),
            ))
            .child(compact(
                "内存",
                hint(&format!(
                    "Fcitx5  {}      Rune  {}",
                    v["fcitx_memory"].as_str().unwrap_or("—"),
                    v["panel_memory"].as_str().unwrap_or("—")
                )),
            ));
        for (k, title) in [("keys", "Rime 按键处理"), ("frames", "候选画面确认")] {
            let n = v[k]["n"].as_u64().unwrap_or(0);
            let ms = |name: &str| v[k][name].as_f64().unwrap_or_default() / 1000.;
            let val = if n > 0 {
                message(
                    "P50  {}     P95  {}     最大  {} ms",
                    &[
                        &format!("{:.2}", ms("p50")),
                        &format!("{:.2}", ms("p95")),
                        &format!("{:.2}", ms("max")),
                    ],
                )
            } else {
                "—".into()
            };
            body = body.child(line(
                &message("{}   ·   {} 次", &[&tr(title), &n]),
                hint(&val),
            ));
        }
        body.child(section(&message(
            "合并 {}     回退 {}     渲染故障 {}     重启 {}     引擎告警 {}",
            &[
                &v["skipped"],
                &v["fallback"],
                &v["failures"],
                &v["retries"],
                &v["errors"],
            ],
        )))
    }
}

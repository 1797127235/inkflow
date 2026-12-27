use super::*;
use rune::{Curve, Easing};
pub(super) const PANEL: [(&str, &str); 2] = [("auto", "跟随全局"), ("native", "系统候选")];
pub(super) fn key_name(raw: &str) -> String {
    tr(match raw {
        "Shift_L,Shift_R" => "左右 Shift",
        "Shift_L" => "左 Shift",
        "Shift_R" => "右 Shift",
        "Control_L" => "左 Ctrl",
        "Control_R" => "右 Ctrl",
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
                .replace('+', " + ");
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
fn normalize(s: &str) -> String {
    s.to_lowercase().replace([' ', '\''], "")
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
    fn hot(&self, k: &'static str) -> El {
        btn(
            &key_name(self.p["shortcuts"][k].as_str().unwrap()),
            move |s, tx| s.record(k, tx),
        )
    }
    pub(super) fn switch(&self, k: &'static str) -> El {
        let a = &self.p["settings"];
        let on = a[k] == true;
        let enabled = match k {
            "correct" => a["scheme"] == "quanpin",
            "transpose" | "neighbor" => a["correct"] == true && a["scheme"] == "quanpin",
            "learning" => a["personal"] == true,
            "context" => a["learning"] == true,
            "learn_english" => a["learning"] == true && a["mixed"] == true,
            "learn_shortcuts" => a["learning"] == true && a["inline"] == true,
            "surrounding" => a["neural"] == true,
            "clock_phrases" => a["inline"] == true && a["scheme"] == "quanpin",
            "versions" => a["mixed"] == true,
            _ => true,
        };
        toggle(k, enabled, on, move |s| s.set(k, json!(!on)))
    }
    fn option(&self, k: &'static str) -> El {
        let widget = if k == "frequency_mode" {
            dropdown(
                k,
                self.p["settings"][k].as_str().unwrap_or("promote"),
                pairs(&[
                    ("promote", "优先进前五"),
                    ("linear", "每次前移一位"),
                    ("halve", "排名减半"),
                ]),
            )
        } else if let "learn_after" | "english_rows" = k {
            let suffix = tr(if k == "learn_after" { "次" } else { "个" });
            dropdown(
                k,
                &self.p["settings"][k].to_string(),
                REG["settings"][k]["enum"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|v| (v.to_string(), format!("{v} {suffix}")))
                    .collect(),
            )
        } else {
            self.switch(k)
        };
        let title = match k {
            "fuzzy" => "平翘舌  z / zh、c / ch、s / sh",
            "nasal" => "前后鼻音  an / ang、en / eng",
            "nl" => "鼻边音  n / l",
            _ => REG["settings"][k]["title"].as_str().unwrap(),
        };
        line(title, widget)
    }
    pub(super) fn render_page(&self, mut body: El) -> El {
        let a = &self.p["settings"];
        let keys = &self.p["shortcuts"];
        match self.page {
            11 => self.scenes(body),
            12 => self.packs(body),
            13 => self.phrases(body),
            14 => self.scene_editor(body),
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
                    "中文输出",
                    dropdown(
                        "output_script",
                        a["output_script"].as_str().unwrap(),
                        pairs(&[("simplified", "简体"), ("traditional", "繁体")]),
                    ),
                ))
                .child(line(
                    "拼音方案",
                    dropdown(
                        "scheme",
                        a["scheme"].as_str().unwrap(),
                        pairs(&[
                            ("quanpin", "全拼"),
                            ("xiaohe", "小鹤双拼"),
                            ("ziranma", "自然码"),
                            ("microsoft", "微软双拼"),
                            ("shoudao", "手道双拼"),
                            ("smart_abc", "智能 ABC"),
                        ]),
                    ),
                ))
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
                .child(self.option("correct"))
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
                    ("输入模式", "switch punct traditional width quick private"),
                    (
                        "候选与翻页",
                        "prev next second third first last pin fix unfix remove",
                    ),
                    ("日常工具", "calc date unicode symbol chaizi emoji"),
                    (
                        "编辑与外观",
                        "expand reading syllable_left syllable_right erase_syllable reselect edit edit_right theme",
                    ),
                ] {
                    body = body.child(section(title));
                    for k in entries.split_whitespace() {
                        if self.ibus
                            && matches!(
                                k,
                                "traditional"
                                    | "width"
                                    | "emoji"
                                    | "reselect"
                                    | "theme"
                                    | "pin"
                                    | "fix"
                                    | "unfix"
                                    | "remove"
                            )
                        {
                            continue;
                        }
                        if keys.get(k).is_none() {
                            continue;
                        }
                        body =
                            body.child(compact(REG["shortcuts"][k].as_str().unwrap(), self.hot(k)));
                    }
                }
                if self.ibus {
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
            2 | 10 => self.words(body),
            15 => body
                .gap(12.)
                .child(personalization_entry(3, "landscape"))
                .child(personalization_entry(16, "waveform")),
            16 => self.sounds(body),
            3 if self.ibus => body
                .child(hint(tr("IBus 使用系统候选窗，仅支持键盘选词。")).wrap())
                .child(line(
                    "每页候选数",
                    step(a["count"].as_i64().unwrap(), 3, 9, |s, n| {
                        s.set("count", json!(n))
                    }),
                )),
            3 => {
                let mut styles: Items = STYLE
                    .into_iter()
                    .map(|(k, v)| (format!("@{k}"), tr(v).into()))
                    .collect();
                styles.extend(
                    self.styles
                        .iter()
                        .filter(|(k, _)| {
                            k != "nocturne"
                                && (!k.starts_with("studio-")
                                    || (*k == self.active && self.style.is_empty()))
                        })
                        .cloned(),
                );
                let selected = if self.style.is_empty() {
                    self.active.clone()
                } else {
                    format!("@{}", self.style)
                };
                body = body
                    .child(line("候选样式", dropdown("style", &selected, styles)))
                    .child(line(
                        "每页候选数",
                        step(a["count"].as_i64().unwrap(), 3, 9, |s, n| {
                            s.set("count", json!(n))
                        }),
                    ));
                if !self.style.is_empty() {
                    body = body
                        .child(line(
                            "文字大小",
                            step(self.size, 14, 22, |s, n| {
                                s.style(s.style.clone(), n, s.numbers)
                            }),
                        ))
                        .child(line(
                            "显示序号",
                            toggle("show", true, self.numbers, |s| {
                                s.style(s.style.clone(), s.size, !s.numbers)
                            }),
                        ));
                }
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
                for k in [
                    "personal",
                    "learning",
                    "frequency_mode",
                    "learn_after",
                    "learn_shortcuts",
                    "learn_english",
                    "context",
                    "surrounding",
                    "reselect",
                ] {
                    if self.ibus && matches!(k, "surrounding" | "reselect") {
                        continue;
                    }
                    if a.get(k).is_some() {
                        body = body.child(self.option(k));
                    }
                }
                body.child(section("数据管理"))
                    .child(line(
                        "设置、场景、词库与短语",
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
                    .child(compact("MCP 服务", grant("enabled")))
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
                            s.dialog = Some(Dialog::Rule);
                        }),
                    ));
                for (name, v) in self.p["applications"].as_object().unwrap() {
                    let (lang, native) = split_rule(v.as_str().unwrap());
                    let id = name.clone();
                    body = body.child(compact(
                        name,
                        bar()
                            .child(dropdown(&format!("rule:{name}"), lang, pairs(&LANG)))
                            .child(dropdown(
                                &format!("panel:{name}"),
                                if native { "native" } else { "auto" },
                                pairs(&PANEL),
                            ))
                            .child(btn("删除", move |s, _| {
                                s.patch(json!({"applications":{(&id):null}}));
                            })),
                    ));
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
                    ("", "versions numbers paths suffix"),
                    ("标点", "chinese paired corner hollow"),
                    ("纠错与模糊音", "transpose neighbor fuzzy nasal nl"),
                    (
                        "候选与组句",
                        "split clock_phrases english_rows inline symbols neural predict",
                    ),
                ] {
                    if !title.is_empty() {
                        body = body.child(section(title));
                    }
                    for k in options.split_whitespace() {
                        if self.ibus && matches!(k, "paired" | "predict") {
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
        for (key, name) in [("host", "输入服务"), ("ready", "Rune 候选窗")] {
            body = body.child(line(
                name,
                hint(tr(if self.health[key] == true {
                    "已连接"
                } else {
                    "未连接"
                })),
            ));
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
        if self.ibus {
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
        for (k, title) in [("keys", "水杉按键处理"), ("frames", "候选画面确认")] {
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
    fn filtered(&self) -> Vec<&V> {
        let q = normalize(&self.query.text);
        self.rows
            .iter()
            .filter(|v| {
                q.is_empty()
                    || ["key", "value"]
                        .iter()
                        .any(|k| normalize(v[*k].as_str().unwrap_or("")).contains(&q))
            })
            .collect()
    }
    fn words(&self, mut body: El) -> El {
        let learned = self.page == 10;
        if !learned {
            if self.p["settings"]["personal"] != true {
                body = body.child(compact("个人词库已停用", btn("去启用", |s, _| s.page(4))));
            }
            body = body.child(line("已学习词频", btn("查看与调整", |s, _| s.page(10))));
        }
        let mut search = bar().w_full().h(70.).child(
            field(
                "query",
                &self.query,
                "搜索读音、单词或内容",
                false,
                |s| &mut s.query,
            )
            .grow(1.),
        );
        if !learned {
            search = search.child(primary("添加词条", |s, _| s.word(V::Null, false)));
        }
        let filtered = self.filtered();
        let offset = if self.search == self.query.text {
            self.offset
        } else {
            0
        };
        let mut tools = bar()
            .w_full()
            .h(45.)
            .child(hint(&message("{} 条", &[&filtered.len()])))
            .child(spacer());
        if offset > 0 {
            tools = tools.child(btn("上一页", move |s, _| {
                s.offset = offset.saturating_sub(16)
            }));
        }
        if filtered.len() > offset + 16 {
            tools = tools.child(btn("下一页", move |s, _| {
                s.search = s.query.text.clone();
                s.offset = offset + 16;
            }));
        }
        if learned {
            tools = tools
                .child(btn("恢复词频", |s, tx| {
                    s.file(FileAction::WeightsIn, tx)
                }))
                .child(btn("备份词频", |s, tx| {
                    s.file(FileAction::WeightsOut, tx)
                }));
        } else {
            tools = tools
                .child(btn("清理结果", |s, _| {
                    let selected = json!(s.filtered());
                    s.batch_dialog(selected, true, 0);
                }))
                .child(btn("导入", |s, tx| s.file(FileAction::WordsIn, tx)))
                .child(btn("备份词条", |s, tx| {
                    s.file(FileAction::WordsOut, tx)
                }));
        }
        body = body.child(search).child(tools);
        for v in filtered.into_iter().skip(offset).take(16) {
            let item = v.clone();
            let old = v.clone();
            let tag = KIND
                .iter()
                .find(|(k, _)| v["kind"] == *k)
                .map(|(_, x)| *x)
                .unwrap_or("");
            let mut tools = bar().child(hint(tr(tag)));
            if learned {
                tools = tools.child(hint(&v["weight"].to_string()));
            }
            tools = tools
                .child(btn(
                    if learned { "调整" } else { "编辑" },
                    move |s, _| s.word(item.clone(), false),
                ))
                .child(btn(
                    if learned { "隐藏" } else { "删除" },
                    move |s, _| s.word(old.clone(), true),
                ));
            body = body.child(data_row(
                &format!(
                    "{}    {}",
                    v["value"].as_str().unwrap_or(""),
                    v["key"].as_str().unwrap_or("")
                ),
                tools,
            ));
        }
        body
    }
    fn word(&mut self, old: V, delete: bool) {
        if self.page == 10 {
            self.a = TextEdit::new(&old["weight"].to_string());
            self.dialog = Some(Dialog::Adjust { remove: delete });
        } else {
            self.kind = old["kind"].as_str().unwrap_or("pinyin").into();
            self.a = TextEdit::new(old["key"].as_str().unwrap_or(""));
            self.b = TextEdit::new(old["value"].as_str().unwrap_or(""));
            self.dialog = Some(Dialog::Word { delete });
        }
        self.pending = old;
    }
}

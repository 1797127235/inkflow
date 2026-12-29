use super::*;
use rune::{PhysicalInput, PhysicalKeyCode};
use std::io::{BufRead, BufReader, Write};
use std::process::{ChildStdin, Command, Stdio};

#[derive(Default)]
pub(super) struct Panel {
    devices: Items,
    generation: u64,
    input: Option<ChildStdin>,
    stopping: bool,
    level: u8,
    message: &'static str,
    transcript: String,
    installed: bool,
    editing_key: Option<&'static str>,
    modifier: Option<&'static str>,
}

impl Panel {
    pub(super) fn end_recording_key(&mut self) {
        self.editing_key = None;
        self.modifier = None;
    }

    pub(super) fn testing(&self) -> bool {
        self.input.is_some()
    }

    pub(super) fn clear(&mut self) {
        // EOF cancels capture. Discard callbacks already queued by this child.
        self.generation += 1;
        self.input = None;
        self.stopping = false;
        self.level = 0;
        self.message = "";
        self.transcript.clear();
    }

    fn finish(&mut self) {
        if let Some(input) = self.input.as_mut()
            && !self.stopping
        {
            self.stopping = true;
            self.message = "正在识别…";
            let _ = input.write_all(b"S");
        }
    }

    fn event(&mut self, line: &str) {
        let Some((kind, data)) = line.split_at_checked(1) else {
            return;
        };
        match kind {
            "R" if !self.stopping => self.message = "正在听写…",
            "L" => self.level = data.parse::<u8>().unwrap_or(0).min(100),
            "P" => self.transcript = data.to_string(),
            "D" | "E" => {
                self.clear();
                if kind == "D" {
                    self.transcript = data.to_string();
                    self.message = if data.is_empty() {
                        "未识别到语音，请检查麦克风和音量"
                    } else {
                        "识别完成"
                    };
                } else {
                    self.message = if data == "mic" {
                        "无法录音，请检查设备和权限"
                    } else {
                        "识别失败，请检查语音模型"
                    };
                }
            }
            _ => {}
        }
    }
}

#[cfg(windows)]
const WORKER: &str = "voice/InkFlow-Voice.exe";
#[cfg(not(windows))]
const WORKER: &str = "lib/voice/inkflow-voice";

fn worker(db: &Store) -> Command {
    let mut cmd = Command::new(db.active_root().join(WORKER));
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    cmd.stderr(Stdio::null()).stdout(Stdio::piped());
    cmd
}

fn available(db: &Store) -> bool {
    let root = db.active_root();
    root.join(WORKER).is_file()
        && [
            "encoder.int8.onnx",
            "decoder.onnx",
            "joiner.int8.onnx",
            "tokens.txt",
            "bpe.vocab",
        ]
        .iter()
        .all(|f| {
            root.join("resources/voice")
                .join(f)
                .metadata()
                .is_ok_and(|m| m.len() > 0)
        })
}

pub(super) fn capture_key(s: &mut State, ev: &KeyEvent, _: &mut Tx) -> bool {
    if s.load_error.is_some() { return false; }
    let Some(action) = s.voice.editing_key else { return false };
    s.voice.modifier = None;
    if ev.key == Key::Escape {
        s.voice.end_recording_key();
        s.note.clear();
    } else if let Some(key) = dialogs::chord(ev) {
        s.key(action, if key == "BackSpace" { "" } else { &key });
    }
    true
}

fn physical_key(s: &mut State, event: &PhysicalInput, _: &mut Tx) -> bool {
    let Some(action) = s.voice.editing_key else { return false };
    let PhysicalInput::Key { key, pressed, mods, repeat, .. } = event else {
        return false;
    };
    if *repeat {
        return true;
    }
    use PhysicalKeyCode::*;
    let (name, other_held) = match key {
        ControlLeft => ("Control_L", mods.alt || mods.shift),
        ControlRight => ("Control_R", mods.alt || mods.shift),
        AltLeft => ("Alt_L", mods.ctrl || mods.shift),
        AltRight => ("Alt_R", mods.ctrl || mods.shift),
        ShiftLeft => ("Shift_L", mods.ctrl || mods.alt),
        ShiftRight => ("Shift_R", mods.ctrl || mods.alt),
        _ => {
            if *pressed {
                s.voice.modifier = None;
            }
            return false;
        }
    };
    // Wait for an isolated release so a chord never saves its first modifier.
    if *pressed {
        let alone = !mods.logo && !other_held && s.voice.modifier.is_none();
        s.voice.modifier = alone.then_some(name);
    } else if s.voice.modifier.take() == Some(name) {
        s.key(action, name);
    }
    true
}

impl State {
    pub(super) fn voice_shortcut(&self, action: &'static str) -> El {
        let editing = self.voice.editing_key == Some(action);
        let raw = self.p["shortcuts"][action].as_str().unwrap();
        let title = if editing {
            tr("请按快捷键…").to_owned()
        } else if raw.is_empty() {
            tr("点击设置").to_owned()
        } else {
            pages::key_name(raw)
        };
        let id = format!("shortcut-{action}");
        let mut button = row()
            .key(id.clone())
            .role("button")
            .label(format!("{}  {}", tr(REG["shortcuts"][action].as_str().unwrap()), title))
            .focusable(true)
            .center()
            .h(36.)
            .px(12.)
            .gap(10.)
            .radius(8.)
            .cursor(Cursor::Pointer)
            .fill(c(if editing { 0x263344 } else { 0x1c1c1c }))
            .hover(c(if editing { 0x263344 } else { 0x282828 }))
            .border(1., c(if editing { 0x98bfff } else { 0x343434 }))
            .child(label(&title, if editing { 0xd1e5ff } else { 0xeeeeee }))
            .on_press(move |s: &mut State, tx: &mut Tx| {
                s.close();
                s.voice.clear();
                s.voice.editing_key = Some(action);
                tx.focus(id.clone(), true);
            })
            .on_physical_input(physical_key)
            .on_focus_lost(move |s: &mut State, _| {
                if s.voice.editing_key == Some(action) {
                    s.voice.end_recording_key();
                }
            });
        if !editing {
            button = button.child(glyph("edit", 15., c(0xbababa)));
        }
        button
    }

    pub(super) fn list_mics(&mut self) {
        self.voice.installed = available(&self.db);
        let Some(handle) = self.handle.clone() else {
            return;
        };
        let mut command = worker(&self.db);
        std::thread::spawn(move || {
            let items = command
                .arg("--devices")
                .output()
                .ok()
                .filter(|v| v.status.success())
                .and_then(|v| serde_json::from_slice::<Items>(&v.stdout).ok())
                .unwrap_or_default();
            handle.update(move |s, _| {
                if s.page == 15 {
                    s.voice.devices = items;
                }
            });
        });
    }

    fn test_voice(&mut self) -> Result<()> {
        if self.voice.testing() {
            self.voice.finish();
            return Ok(());
        }
        self.voice.clear();
        let handle = self.handle.clone().context("无法启动语音输入")?;
        let mut child = worker(&self.db).stdin(Stdio::piped()).spawn()?;
        let mut input = child.stdin.take().context("无法启动语音输入")?;
        let output = child.stdout.take().context("无法启动语音输入")?;
        // Test mode adds levels, never sends text to the focused application.
        let id = self.voice.generation;
        self.voice.message = "正在打开麦克风…";
        let _ = input.write_all(b"T");
        self.voice.input = Some(input);
        let timer = handle.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs(15));
            timer.update(move |s, _| {
                if s.voice.generation == id {
                    s.voice.finish();
                }
            });
            std::thread::sleep(Duration::from_secs(10));
            timer.update(move |s, _| {
                if s.voice.generation == id {
                    s.voice.clear();
                    s.voice.message = "测试超时，请检查麦克风和模型";
                }
            });
        });
        std::thread::spawn(move || {
            for line in BufReader::new(output).lines().map_while(Result::ok) {
                let done = line.starts_with(['D', 'E']);
                handle.update(move |s, _| {
                    if s.voice.generation == id {
                        s.voice.event(&line);
                    }
                });
                if done {
                    break;
                }
            }
            let _ = child.wait();
            handle.update(move |s, _| {
                if s.voice.generation == id {
                    s.voice.clear();
                    s.voice.message = "无法启动语音输入";
                }
            });
        });
        Ok(())
    }

    fn test_box(&self) -> El {
        let v = &self.voice;
        let active = v.testing();
        let mut meter = row()
            .center_y()
            .gap(3.)
            .h(20.)
            .role("progressbar")
            .label(tr("输入音量"))
            .range_value(v.level as f64, 0., 100.);
        for i in 0..20 {
            meter = meter.child(el().size(5., 14.).radius(2.).fill(c(if i * 5 < v.level {
                0x71d6ac
            } else {
                0x393939
            })));
        }
        let status = if v.message.is_empty() {
            "试说一句，最长 15 秒"
        } else {
            v.message
        };
        let button = if v.stopping {
            hint(tr("正在识别…"))
        } else {
            primary(
                if active {
                    "结束测试"
                } else {
                    "开始测试"
                },
                |s, _| {
                    if s.test_voice().is_err() {
                        s.voice.clear();
                        s.note("无法启动语音输入");
                    }
                },
            )
        };
        let mut area = col()
            .w_full()
            .px(15.)
            .pt(13.)
            .pb(13.)
            .gap(10.)
            .radius(10.)
            .fill(c(0x181818))
            .border(1., c(0x2b2b2b))
            .child(
                row()
                    .center_y()
                    .w_full()
                    .gap(9.)
                    .child(glyph(
                        "mic",
                        18.,
                        c(if active { 0x71d6ac } else { 0xbababa }),
                    ))
                    .child(label(tr("麦克风测试"), 0xeeeeee))
                    .child(spacer())
                    .child(meter)
                    .child(spacer())
                    .child(button),
            )
            .child(hint(tr(status)));
        if !v.transcript.is_empty() {
            area = area.child(
                text(v.transcript.clone())
                    .wrap()
                    .font(TextStyle::new(15., 400.).lh(23.))
                    .color(c(0xefefef))
                    .w_full(),
            );
        }
        area
    }

    pub(super) fn voice_page(&self, body: El) -> El {
        let prefs = &self.p["settings"];
        let mut body = body.child(detail(
            "启用语音输入",
            "本机离线识别，不保存录音和听写记录",
            self.switch("voice_enabled"),
        ));
        if prefs["voice_enabled"] == true {
            let selected = prefs["voice_device"].as_str().unwrap_or("auto");
            let mut devices = vec![("auto".into(), tr("系统默认").to_owned())];
            devices.extend(self.voice.devices.clone());
            if !devices.iter().any(|(id, _)| id == selected) {
                devices.push((selected.into(), tr("设备未连接").to_owned()));
            }
            let description = |key, normal| {
                if self.voice.editing_key == Some(key) {
                    "Esc 取消，Backspace 清除"
                } else {
                    normal
                }
            };
            body = body
                .child(section("快捷键"))
                .child(detail(
                    "按住说话",
                    description("voice", "按住开始录音，松开输入文字"),
                    self.hot("voice"),
                ))
                .child(detail(
                    "免提输入",
                    description("voice_toggle", "按一次开始，再按一次结束"),
                    self.hot("voice_toggle"),
                ))
                .child(section("麦克风"))
                .child(
                    bar()
                        .w_full()
                        .h(48.)
                        .child(label(tr("输入设备"), 0xeeeeee))
                        .child(spacer())
                        .child(dropdown("voice_device", selected, devices))
                        .child(btn("刷新", |s, _| s.list_mics())),
                );
            body = body.child(if self.voice.installed {
                self.test_box()
            } else {
                label(tr("语音组件缺失，请重新安装 InkFlow"), 0xebad65)
            });
            body = body.child(section("标点展示"));
            for (id, name) in [
                ("space", "空格代替标点"),
                ("trim", "句末不加标点"),
                ("all", "保留所有标点"),
            ] {
                let on = prefs["voice_punctuation"] == id;
                let mut dot = el()
                    .size(16., 16.)
                    .radius(8.)
                    .center()
                    .border(1.5, c(if on { 0xeeeeee } else { 0x757575 }));
                if on {
                    dot = dot.child(el().size(8., 8.).radius(4.).fill(Color::WHITE));
                }
                body = body.child(
                    row()
                        .key(id)
                        .h(40.)
                        .center_y()
                        .w_full()
                        .gap(10.)
                        .px(8.)
                        .radius(7.)
                        .role("radio")
                        .label(tr(name))
                        .checked(on)
                        .focusable(true)
                        .cursor(Cursor::Pointer)
                        .hover(c(0x202020))
                        .child(dot)
                        .child(label(tr(name), 0xededeb))
                        .on_press(move |s: &mut State| s.set("voice_punctuation", json!(id))),
                );
            }
            body = body.child(section("录音设置"));
            for key in ["voice_preview", "voice_cue", "voice_mute"] {
                body = body.child(compact(
                    REG["settings"][key]["title"].as_str().unwrap(),
                    self.switch(key),
                ));
            }
        }
        body
    }
}

fn detail(title: &str, description: &str, control: El) -> El {
    col()
        .w_full()
        .child(
            row()
                .center_y()
                .w_full()
                .h(65.)
                .gap(10.)
                .child(
                    col()
                        .min_w(0.)
                        .grow(1.)
                        .gap(2.)
                        .child(
                            text(tr(title))
                                .font(TextStyle::new(15., 500.).lh(23.))
                                .color(c(0xeeeeee)),
                        )
                        .child(hint(tr(description)).truncate()),
                )
                .child(control),
        )
        .child(el().w_full().h(1.).fill(c(0x242424)))
}

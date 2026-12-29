use super::*;
use rune::{PhysicalInput, PhysicalKeyCode};
use std::process::{Command, Stdio};
#[derive(Default)]
pub(super) struct Panel {
    devices: Items,
    editing_key: Option<String>,
    modifier: Option<&'static str>,
}
impl Panel {
    pub(super) fn clear(&mut self) {
        self.editing_key = None;
        self.modifier = None;
    }
}
#[cfg(windows)]
const WORKER: &str = "workers/InkFlow-Voice.exe";
#[cfg(not(windows))]
const WORKER: &str = "lib/workers/inkflow-voice";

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

pub(super) fn capture_key(s: &mut State, ev: &KeyEvent, _: &mut Tx) -> bool {
    if s.load_error.is_some() {
        return false;
    }
    let Some(action) = s.extensions.editing_key.clone() else {
        return false;
    };
    s.extensions.modifier = None;
    if ev.key == Key::Escape {
        s.extensions.clear();
        s.note.clear();
    } else if let Some(key) = dialogs::chord(ev) {
        s.plugin_key(&action, if key == "BackSpace" { "" } else { &key });
    }
    true
}

fn physical_key(s: &mut State, event: &PhysicalInput, _: &mut Tx) -> bool {
    let Some(action) = s.extensions.editing_key.clone() else {
        return false;
    };
    let PhysicalInput::Key {
        key,
        pressed,
        mods,
        repeat,
        ..
    } = event
    else {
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
                s.extensions.modifier = None;
            }
            return false;
        }
    };
    // Wait for an isolated release so a chord never saves its first modifier.
    if *pressed {
        let alone = !mods.logo && !other_held && s.extensions.modifier.is_none();
        s.extensions.modifier = alone.then_some(name);
    } else if s.extensions.modifier.take() == Some(name) {
        s.plugin_key(&action, name);
    }
    true
}

impl State {
    pub(super) fn plugin_shortcut(&self, action: String, raw: &str) -> El {
        let editing = self.extensions.editing_key.as_ref() == Some(&action);
        let target = action.clone();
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
            .label(format!("{}  {}", action, title))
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
                s.extensions.clear();
                s.extensions.editing_key = Some(target.clone());
                tx.focus(id.clone(), true);
            })
            .on_physical_input(physical_key)
            .on_focus_lost(move |s: &mut State, _| {
                if s.extensions.editing_key.as_ref() == Some(&action) {
                    s.extensions.clear();
                }
            });
        if !editing {
            button = button.child(glyph("edit", 15., c(0xbababa)));
        }
        button
    }

    pub(super) fn list_mics(&mut self) {
        if !self.plugins["items"]
            .as_array()
            .into_iter()
            .flatten()
            .any(|p| {
                p["enabled"] == true
                    && p["options"]
                        .as_object()
                        .into_iter()
                        .flat_map(|o| o.values())
                        .any(|s| s["type"] == "device")
            })
        {
            return;
        }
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
                    s.extensions.devices = items;
                }
            });
        });
    }

    pub(super) fn plugin_update(&mut self, edit: V) {
        self.extensions.clear();
        let rev = self.plugins["revision"].as_str().unwrap_or_default();
        match self.db.configure_plugin(rev, &edit, false, false) {
            Err(e) => self.note(e),
            Ok(_) => self.refresh(),
        }
    }
    fn plugin_key(&mut self, action: &str, value: &str) {
        if let Some((id, k)) = action.split_once('.') {
            self.plugin_update(json!({"id":id,"keys":{(k):value}}))
        }
    }
    pub(super) fn plugin_page(&self, mut body: El) -> El {
        body = body.child(compact("运行状态", btn("刷新", |s, _| s.refresh())));
        for p in self.plugins["items"].as_array().into_iter().flatten() {
            let id = p["id"].as_str().unwrap();
            let enabled = p["enabled"] == true;
            let target = id.to_owned();
            body = body.child(compact(
                p["name"].as_str().unwrap_or(id),
                toggle(&format!("enable.{id}"), true, enabled, move |s| {
                    let rev = s.plugins["revision"].as_str().unwrap_or_default();
                    match s.db.set_plugin(&target, Some(!enabled), None, rev, false) {
                        Err(e) => s.note(e),
                        Ok(_) => {
                            s.refresh();
                            s.list_mics();
                        }
                    }
                }),
            ));
            let runtime = &p["runtime"];
            let mut active = false;
            let mut error = (p["observerFailure"]["version"] == p["version"])
                .then(||p["observerFailure"]["reason"].as_str()).flatten();
            for (_, info) in runtime["instances"].as_object().into_iter().flatten() {
                if info["version"] == p["version"] {
                    active |= info["running"] == true && info["phase"] != "failed";
                    error = info["lastError"]["code"].as_str().or(error);
                }
            }
            for field in ["resources", "connections"] {
                for (_, info) in runtime[field].as_object().into_iter().flatten() {
                    error = info["error"].as_str().or(error);
                }
            }
            if let Some(code) = error {
                let advice = inkflow_plugins::diagnostics::guidance();
                let hint = advice[code].as_str().unwrap_or(code);
                body = body.child(label(&format!("{} · {hint}", tr("最近异常")), 0xf9b781));
            } else if active {
                body = body.child(label(tr("运行中"), 0x77dcb2));
            }
            if !enabled {
                continue;
            }
            for (k, a) in p["actions"].as_object().into_iter().flatten() {
                let key = p["keys"]
                    .get(k)
                    .unwrap_or(&a["key"])
                    .as_str()
                    .unwrap_or_default();
                let trigger = match a["trigger"].as_str() {
                    Some("hold") => "按住",
                    Some("press") => "单击",
                    _ => "切换",
                };
                body = body.child(compact(
                    &format!("{} · {trigger}", a["title"].as_str().unwrap_or(k)),
                    self.plugin_shortcut(format!("{id}.{k}"), key),
                ));
            }
            for (k, spec) in p["options"].as_object().into_iter().flatten() {
                let name = format!("option.{id}.{k}");
                let value = &p["settings"][k];
                let selected = value.as_str().unwrap_or_default();
                let control = match spec["type"].as_str() {
                    Some("boolean") => {
                        let edit = json!({"id":id,"options":{(k):value!=true}});
                        toggle(&name, true, value == true, move |s| {
                            s.plugin_update(edit.clone())
                        })
                    }
                    Some("device") => {
                        let mut choices = vec![("auto".into(), tr("系统默认").to_owned())];
                        choices.extend(self.extensions.devices.clone());
                        if !choices.iter().any(|(k, _)| k == selected) {
                            choices.push((selected.into(), tr("设备未连接").to_owned()));
                        }
                        row()
                            .gap(6.)
                            .child(dropdown(&name, selected, choices))
                            .child(btn("刷新", |s, _| s.list_mics()))
                    }
                    Some("integer") => {
                        let v = value.as_i64().unwrap_or_default();
                        let min = spec["minimum"].as_i64().unwrap_or(v);
                        let max = spec["maximum"].as_i64().unwrap_or(v);
                        let down = json!({"id":id,"options":{(k):v.saturating_sub(1).max(min)}});
                        let up = json!({"id":id,"options":{(k):v.saturating_add(1).min(max)}});
                        row()
                            .gap(8.)
                            .center_y()
                            .child(btn("−", move |s, _| s.plugin_update(down.clone())))
                            .child(label(&v.to_string(), 0xeeeeee))
                            .child(btn("+", move |s, _| s.plugin_update(up.clone())))
                    }
                    Some("string") => dropdown(
                        &name,
                        selected,
                        spec["enum"]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .filter_map(|n| {
                                let code = n.as_str()?;
                                Some((
                                    code.into(),
                                    tr(spec["labels"][code].as_str().unwrap_or(code)).to_owned(),
                                ))
                            })
                            .collect(),
                    ),
                    _ => continue,
                };
                body = body.child(compact(spec["title"].as_str().unwrap_or(k), control));
            }
        }
        body
    }
}

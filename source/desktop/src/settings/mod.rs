//! Native Rune preferences. The window owns view state only; Store owns persisted data.
use anyhow::{Context, Result, ensure};
use inkflow_desktop::Frontend;
use inkflow_desktop::collections::{PackMode, PackPreview};
use inkflow_desktop::locale::{self, message, tr};
use inkflow_desktop::{application_policy as rule, split_rule, DEFAULT, REG, SCOPES, Store, dump, health, put, read, themes, timestamp};
use rune::{
    App, AppHandle, AppSpec, Color, Cursor, Cx, El, Key, KeyEvent, ScrollSpec, TextEdit, TextStyle,
    Tx, col, el, row, text, text_input,
};
use serde_json::{Value as V, json};
#[cfg(not(windows))]
use std::process::Command;
use std::{fs, path::PathBuf, time::Duration};
mod dialogs;
mod dictionaries;
mod icons;
mod pages;
mod plugins;
mod wheel;
mod widgets;
use icons::glyph;
use widgets::*;

const NAV: [(usize, &str, &str); 8] = [
    (0, "输入习惯", "tune"),
    (15, "功能插件", "mic"),
    (1, "快捷键", "keyboard"),
    (11, "词库管理", "book"),
    (12, "快捷短语", "phrase"),
    (13, "个性化", "look"),
    (4, "隐私与数据", "shield"),
    (5, "AI 连接", "connect"),
];
const PAGES: [&str; 16] = [
    "输入习惯",
    "快捷键",
    "",
    "视觉主题",
    "隐私与数据",
    "AI 连接",
    "应用偏好",
    "更多输入设置",
    "诊断",
    "帮助",
    "",
    "词库管理",
    "快捷短语",
    "个性化",
    "",
    "功能插件",
];
const LANG: [(&str, &str); 4] = [
    ("default", "跟随全局"),
    ("zh", "中文"),
    ("en", "英文"),
    ("remember", "记住上次"),
];
fn languages(key: &str) -> Items {
    let mut list = pairs(&LANG);
    if cfg!(windows) && key.contains('|') {
        list.insert(0, ("inherit".into(), "沿用应用语言".into()));
    }
    list
}
type Items = Vec<(String, String)>;
struct Menu {
    key: String,
    items: Items,
    selected: String,
    cursor: usize,
    wheel: Option<wheel::Wheel>,
}
enum FileAction {
    PackIn(PackMode),
    PackOut(String),
    ProfileIn,
    ProfileOut,
    ThemeIn,
    ThemeOut,
}
#[derive(Clone)]
enum Dialog {
    Reset,
    Record(String),
    Rule,
    ClearModes,
    Manage,
    ImportProfile,
    Vocab,
    Phrase,
    PackScope,
    PackImport(std::sync::Arc<PackPreview>),
    DeleteEntry(&'static str),
    #[cfg(not(windows))]
    Install {
        ibus: bool,
    },
}
struct State {
    db: Store,
    handle: Option<AppHandle<State>>,
    page: usize,
    app_parent: usize,
    p: V,
    perm: V,
    programs: V,
    plugins: V,
    has_undo: bool,
    installed: bool,
    frontend: Frontend,
    menu: Option<Menu>,
    dialog: Option<Dialog>,
    note: String,
    load_error: Option<String>,
    notice_id: u64,
    busy: bool,
    extensions: plugins::Panel,
    styles: Items,
    active: String,
    modes: Items,
    a: TextEdit,
    b: TextEdit,
    query: TextEdit,
    policy: String,
    native: bool,
    preedit: String,
    pending: V,
    health: V,
}
impl State {
    fn new() -> Self {
        let db = Store::locate().expect("InkFlow directory");
        let mut s = Self {
            frontend: db.frontend(),
            db,
            handle: None,
            page: 0,
            app_parent: 0,
            p: DEFAULT.clone(),
            perm: V::Null,
            plugins: V::Null,
            programs: V::Null,
            has_undo: false,
            installed: false,
            menu: None,
            dialog: None,
            note: String::new(),
            load_error: None,
            notice_id: 0,
            busy: false,
            extensions: Default::default(),
            styles: vec![],
            active: String::new(),
            modes: vec![],
            a: TextEdit::default(),
            b: TextEdit::default(),
            query: TextEdit::default(),
            policy: "remember".into(),
            native: false,
            preedit: "inherit".into(),
            pending: V::Null,
            health: V::Null,
        };
        s.reload(true);
        s
    }
    fn refresh(&mut self) {
        self.reload(self.load_error.is_some());
    }
    fn reload(&mut self, initialize: bool) {
        self.load_error = self.try_refresh(initialize).err().map(|err| format!("{err:#}"));
    }
    fn try_refresh(&mut self, initialize: bool) -> Result<()> {
        if initialize && self.db.installed() {
            self.db.initialize()?;
        }
        let snapshot = self.db.settings_snapshot(self.page == 3
            && self.db.frontend().rune_panel())?;
        self.p = snapshot.preferences;
        self.perm = snapshot.permissions;
        self.plugins = snapshot.plugins;
        self.programs = snapshot.programs;
        self.has_undo = snapshot.has_undo;
        locale::select(self.p["settings"]["ui_language"].as_str().unwrap_or("auto"));
        self.installed = self.db.installed();
        self.frontend = self.db.frontend();
        if let Some((active, mut choices)) = snapshot.theme {
            self.active = active;
            for (id, label) in &mut choices {
                if themes::STOCK.contains(&id.as_str()) {
                    *label = tr(label).to_owned();
                }
            }
            self.styles = choices;
        }
        if self.page == 6 {
            let path = self.db.home.join("modes.conf");
            let text = if path.try_exists()? { read(&path, 256 * 132)? } else { String::new() };
            let mut modes = Vec::new();
            for line in text.lines() {
                let (name, lang) = line.split_once('=').context("语言记忆格式无效")?;
                ensure!(inkflow_desktop::valid_app(name) && matches!(lang, "zh" | "en"),
                    "语言记忆格式无效");
                modes.push((name.into(), tr(if lang == "zh" { "中文" } else { "英文" }).into()));
            }
            self.modes = modes;
        }
        Ok(())
    }
    fn note(&mut self, msg: impl ToString) {
        self.notice_id += 1;
        self.note = tr(&msg.to_string()).chars().take(145).collect();
        let id = self.notice_id;
        if let Some(h) = self.handle.clone() {
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_secs(4));
                h.update(move |s, _| {
                    if s.notice_id == id {
                        s.note.clear()
                    }
                })
            });
        }
    }
    fn close(&mut self) {
        self.extensions.clear();
        self.dialog = None;
        self.menu = None;
        self.note.clear();
        self.pending = V::Null;
    }
    fn page(&mut self, i: usize) {
        self.close();
        self.extensions.clear();
        if i == 6 {
            self.app_parent = self.page;
        }
        self.page = i;
        self.query = TextEdit::default();
        self.refresh();
        match i {
            8 => self.diagnose(false),
            15 => self.list_mics(),
            _ => {}
        }
    }
    fn job<T: Send + 'static>(
        &mut self,
        f: impl FnOnce(Store) -> Result<T> + Send + 'static,
        done: impl FnOnce(&mut Self, T) + Send + 'static,
    ) {
        if self.busy {
            return;
        }
        let Some(h) = self.handle.clone() else { return };
        let db = self.db.clone();
        self.busy = true;
        std::thread::spawn(move || {
            let res = f(db);
            h.update(move |s, _| {
                s.busy = false;
                match res {
                    Ok(v) => done(s, v),
                    Err(e) => s.note(e),
                }
            });
        });
    }
    fn patch(&mut self, v: V) -> bool {
        if self.page == 15 {
            self.extensions.clear();
        }
        match self.db.change(v, false, false, None) {
            Ok(_) => {
                self.refresh();
                true
            }
            Err(e) => {
                self.note(e);
                false
            }
        }
    }
    fn set(&mut self, key: &str, v: V) {
        self.patch(json!({"settings":{(key):v}}));
    }
    fn key(&mut self, key: &str, v: &str) {
        if self.patch(json!({"shortcuts":{(key):v}})) {
            self.close();
        }
    }
    fn grant(&mut self, key: &str) {
        match self.db.grant(key, self.perm[key] != true) {
            Ok(_) => self.refresh(),
            Err(e) => self.note(e),
        }
    }
    fn activate(&mut self, key: String) {
        self.job(
            move |db| db.switch_theme(Some(&key), None, false, false),
            |s, _| {
                s.close();
                s.refresh()
            },
        );
    }
    fn diagnose(&mut self, restart: bool) {
        if !self.frontend.rune_panel() {
            return;
        }
        self.job(
            move |_| {
                if restart {
                    health::command("RestartPanel")?;
                    std::thread::sleep(Duration::from_millis(550));
                }
                health::command("Status")
            },
            |s, d| s.health = d,
        );
    }
    fn choose(&mut self, value: String, tx: &mut Tx) {
        let Some(menu) = self.menu.take() else { return };
        match menu.key.as_str() {
            "switch" if value == "record" => self.record("switch", tx),
            "switch" | "pending" => self.key(&menu.key, &value),
            "english" => self.set("english", json!(value == "en")),
            "style" => self.activate(value),
            name if name.starts_with("option.") => {
                let Some((id,key))=name[7..].split_once('.') else {return};
                let number=self.plugins["items"].as_array().into_iter().flatten().any(|p|p["id"]==id&&p["options"][key]["type"]=="integer");
                let v=if number {json!(value.parse::<i64>().unwrap_or_default())}else{json!(value)};
                self.plugin_update(json!({"id":id,"options":{(key):v}}));
            }
            "personal-rime" => {
                let revision = self.programs["revision"].as_str().unwrap_or_default().to_owned();
                self.job(
                    move |db| db.select_program(&value, &revision, false, false),
                    |s, _| s.refresh(),
                );
            }
            "new-rule" => self.policy = value,
            "new-native" => self.native = value == "native",
            "new-preedit" => self.preedit = value,
            k if k.starts_with("rule:") || k.starts_with("panel:") || k.starts_with("preedit:") => {
                let (mode, name) = k.split_once(':').unwrap();
                let old = self.p["applications"][name].as_str().unwrap_or("default");
                let (lang, native, preedit) = split_rule(old);
                let v = match mode {
                    "rule" => rule(&value, native, preedit),
                    "panel" => rule(lang, value == "native", preedit),
                    _ => rule(lang, native, &value),
                };
                self.patch(json!({"applications":{(name):v}}));
            }
            k => {
                let v = if REG["settings"][k]["type"] == "integer" {
                    json!(value.parse::<u64>().ok())
                } else {
                    json!(value)
                };
                self.set(k, v);
            }
        }
    }
}
fn view(s: &State, cx: &mut Cx<State>) -> El {
    #[cfg(windows)]
    let top = el().h(16.);
    #[cfg(not(windows))]
    let top = row()
        .w_full()
        .h(36.)
        .pr(13.)
        .gap(8.)
        .center_y()
        .window_drag()
        .child(el().grow(1.))
        .child(win_button("minimize", "最小化", |tx| tx.minimize()))
        .child(win_button("maximize", "最大化", |tx| {
            tx.toggle_maximized()
        }))
        .child(win_button("close", "关闭", |tx| tx.close_window()));
    if let Some(reason) = &s.load_error {
        return col().w_full().h_full().fill(c(0x101010)).child(top).child(
            col().w_full().grow(1.).px(48.).center_y().gap(16.)
            .child(label(tr("无法读取设置，请修复文件后重新加载"), 0xeeeeee))
            .child(hint(reason))
            .child(hint(&s.db.home.display().to_string()))
            .child(bar()
                .child(btn("打开配置目录", |s, _| {
                    let opener = if cfg!(windows) { "explorer.exe" } else { "xdg-open" };
                    if let Err(err) = std::process::Command::new(opener).arg(&s.db.home).spawn() {
                        s.load_error = Some(err.to_string());
                    }
                }))
                .child(primary("重新加载设置", |s, _| s.refresh()))));
    }
    let (w, h) = cx.window_size();
    let mut sidebar = col()
        .key("nav")
        .w(202.)
        .h_full()
        .fill(c(0x0c0c0c))
        .px(17.)
        .pt(20.)
        .pb(12.)
        .gap(if h < 600. { 2. } else { 4. })
        .child(
            row()
                .h(67.)
                .w_full()
                .pl(6.)
                .gap(9.)
                .window_drag()
                .child(glyph("mark", 43., Color::WHITE))
                .child(
                    col().h(43.).center_y().pt(5.).child(
                        text("InkFlow")
                            .font(TextStyle::new(21., 700.).tracking(-0.65))
                            .color(c(0xf4f4f2)),
                    ),
                ),
        );
    let available = if s.installed { h - 146. } else { h - 184. };
    let nav_height = available / (NAV.len() + 1) as f32;
    let nav_height = nav_height.clamp(37., 44.);
    for (i, name, path) in NAV {
        sidebar = sidebar.child(
            nav(
                name,
                path,
                i,
                matches!((s.page, i), (7, 0) | (3, 13))
                    || s.page == i
                    || (s.page == 6 && i == s.app_parent),
            )
            .h(nav_height),
        );
    }
    sidebar = sidebar.child(el().grow(1.).w_full().window_drag());
    #[cfg(not(windows))]
    if !s.installed {
        sidebar = sidebar.child(primary("安装输入法", |s, _| {
            s.dialog = Some(Dialog::Install { ibus: s.frontend == Frontend::IBus })
        }));
    }
    sidebar = sidebar.child(nav("帮助", "help", 9, s.page == 9).h(nav_height));
    let mut title = row().w_full().h(55.).px(40.).pt(8.).gap(9.).window_drag();
    if [3, 6, 7, 8].contains(&s.page) {
        title = title.child(
            btn("‹", |s, _| {
                s.page(match s.page {
                    6 => s.app_parent,
                    3 => 13,
                    8 => 9,
                    _ => 0,
                })
            })
            .key("back"),
        );
    }
    title = title.child(
        text(tr(PAGES[s.page]))
            .font(TextStyle::new(23., 600.).lh(35.))
            .color(c(0xf4f4f2))
            .grow(1.),
    );
    if matches!(s.page, 0 | 1 | 3) {
        title = title.child(
            row()
                .key("reset")
                .center_y()
                .h(34.)
                .gap(5.)
                .px(7.)
                .radius(7.)
                .hover(c(0x202020))
                .child(glyph("reset", 15., c(0xaaaaaa)))
                .child(label(tr("恢复默认"), 0xaaaaaa))
                .cursor(Cursor::Pointer)
                .role("button")
                .focusable(true)
                .on_press(|s: &mut State| s.dialog = Some(Dialog::Reset)),
        );
    }
    let content = col()
        .key(format!("scroll-{}", s.page))
        .grow(1.)
        .min_h(0.)
        .w_full()
        .scroll(ScrollSpec::default())
        .px(40.)
        .pt(6.)
        .pb(24.);
    let main = col()
        .grow(1.)
        .min_w(0.)
        .h_full()
        .child(top)
        .child(title)
        .child(s.render_page(content));
    let mut root = row()
        .key("inkflow")
        .w_full()
        .h_full()
        .fill(c(0x101010))
        .border(1., c(0x303030))
        .radius(if cx.is_maximized() { 0. } else { 10. })
        .child(sidebar)
        .child(el().w(1.).h_full().fill(c(0x242424)))
        .child(main)
        .child(el().absolute(0., 0.).w(202.).h(26.).window_drag());
    if let Some(dialog) = &s.dialog {
        root = root.child(s.sheet(dialog, h).key("overlay"));
    }
    if let Some(menu) = &s.menu {
        root = root.child(menu_view(menu, h));
    }
    if s.busy {
        root = root.child(
            el().key("busy")
                .absolute(0., 0.)
                .w_full()
                .h_full()
                .hit()
                .on_press(|_: &mut State| {}),
        );
    }
    if !s.note.is_empty() {
        root = root.child(
            row()
                .key("notice")
                .absolute(0., (h - 78.).max(0.))
                .w_full()
                .center()
                .child(
                    col()
                        .max_w((w - 80.).max(300.))
                        .padding(12.)
                        .radius(10.)
                        .fill(c(0x303030))
                        .child(label(&s.note, 0xeeeeee).wrap())
                        .on_press(|s: &mut State| s.note.clear()),
                ),
        );
    }
    root
}
pub fn run() -> Result<()> {
    let db = Store::locate()?;
    #[cfg(windows)]
    if std::env::args().nth(1).as_deref() == Some("--initialize") {
        return db.initialize();
    }
    // One native window per installation, with activation on repeated launches.
    fs::create_dir_all(&db.home)?;
    let lock = fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(db.home.join("settings.lock"))?;
    if lock.try_lock().is_err() {
        put(&db.home.join("raise"), timestamp().to_string())?;
        return Ok(());
    }
    rune::set_app_id("io.github.inkflow.Settings");
    let spec = AppSpec {
        min_size: Some((810., 570.)),
        on_key: Some(dialogs::on_key),
        ..AppSpec::new("InkFlow", (940., 630.), State::new, view)
    };
    let app = App::new(spec)
        .on_key_capture(plugins::capture_key)
        .color_scheme(rune::ColorScheme::Dark);
    #[cfg(not(windows))]
    let app = app
        .titlebar(rune::Titlebar::new(36.).controls(false).own_frame(true))
        .chrome(rune::Chrome {
            full_size_content: true,
            traffic_lights: None,
            drag_regions: true,
        });
    let handle = app.handle();
    let worker = handle.clone();
    let home = db.home.clone();
    app.init(move || {
        let mut s = State::new();
        s.handle = Some(handle);
        s
    })
    .on_ready(move |_| {
        let h = worker.clone();
        let root = home.clone();
        h.update(|s, tx| {
            #[cfg(windows)]
            tx.set_font_families("Microsoft YaHei UI, Microsoft JhengHei UI, Noto Sans CJK SC, Noto Sans CJK TC, Segoe UI", "Consolas");
            #[cfg(not(windows))]
            tx.set_font_families("Noto Sans CJK SC, Noto Sans CJK TC, Inter", "monospace");
            s.refresh();
        });
        std::thread::spawn(move || {
            let stamp = |f: &str| fs::metadata(root.join(f)).and_then(|m| m.modified()).ok();
            let mut changed = stamp("settings.changed");
            let mut focus = stamp("raise");
            loop {
                std::thread::sleep(Duration::from_millis(260));
                let new = stamp("settings.changed");
                if new != changed {
                    changed = new;
                    h.update(|s, _| s.refresh());
                }
                let next = stamp("raise");
                if next != focus {
                    focus = next;
                    h.show();
                    h.focus();
                }
            }
        });
    })
    .run();
    drop(lock);
    Ok(())
}

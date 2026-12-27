//! Native Rune preferences. The window owns view state only; Store owns persisted data.
use anyhow::{Context, Result, ensure};
use inkflow_desktop::locale::{self, message, tr};
use inkflow_desktop::{
    DEFAULT, REG, SCOPES, Store, dump, health, lexicon, put, read, themes, timestamp,
};
use rune::{
    App, AppHandle, AppSpec, Color, Cursor, Cx, El, Key, KeyEvent, ScrollSpec, TextEdit, TextStyle,
    Tx, col, el, row, text, text_input,
};
use serde_json::{Value as V, json};
#[cfg(not(windows))]
use std::process::Command;
use std::{fs, path::PathBuf, time::Duration};
mod dialogs;
mod icons;
mod pages;
mod scenes;
mod sounds;
mod wheel;
mod widgets;
use icons::glyph;
use widgets::*;

const NAV: [(usize, &str, &str); 8] = [
    (0, "输入习惯", "tune"),
    (11, "场景配置", "scene"),
    (1, "快捷键", "keyboard"),
    (12, "词库管理", "book"),
    (13, "快捷短语", "phrase"),
    (15, "个性化", "look"),
    (4, "隐私与数据", "shield"),
    (5, "AI 连接", "connect"),
];
const PAGES: [&str; 17] = [
    "输入习惯",
    "快捷键",
    "个人词库",
    "视觉主题",
    "隐私与数据",
    "AI 连接",
    "应用偏好",
    "更多输入设置",
    "诊断",
    "帮助",
    "已学习词频",
    "场景配置",
    "词库管理",
    "快捷短语",
    "编辑场景",
    "个性化",
    "打字音效",
];
const STYLE: [(&str, &str); 3] = themes::STYLES;
const LANG: [(&str, &str); 4] = [
    ("default", "跟随全局"),
    ("zh", "中文"),
    ("en", "英文"),
    ("remember", "记住上次"),
];
const KIND: [(&str, &str); 3] = [("pinyin", "拼音"), ("english", "英文"), ("quick", "短语")];
type Items = Vec<(String, String)>;
struct Menu {
    key: String,
    items: Items,
    selected: String,
    cursor: usize,
    wheel: Option<wheel::Wheel>,
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum FileAction {
    PackIn,
    PackOut,
    PackUpdate,
    ProfileIn,
    ProfileOut,
    ThemeIn,
    ThemeOut,
    WordsIn,
    WordsOut,
    WeightsIn,
    WeightsOut,
}
#[derive(Clone)]
enum Dialog {
    Reset,
    Record(String),
    Rule,
    ClearModes,
    Manage,
    ImportProfile,
    RestoreWeights,
    ResetWeight,
    Word {
        delete: bool,
    },
    Adjust {
        remove: bool,
    },
    Vocab,
    Phrase,
    PackImport(bool),
    DeleteEntry(&'static str),
    Batch {
        remove: bool,
    },
    #[cfg(not(windows))]
    Install {
        ibus: bool,
    },
}
struct State {
    db: Store,
    handle: Option<AppHandle<State>>,
    page: usize,
    p: V,
    perm: V,
    has_undo: bool,
    installed: bool,
    ibus: bool,
    menu: Option<Menu>,
    dialog: Option<Dialog>,
    note: String,
    notice_id: u64,
    busy: bool,
    player: inkflow_sound::Player,
    volume_drag: Option<(&'static str, i64)>,
    styles: Items,
    active: String,
    style: String,
    size: i64,
    numbers: bool,
    modes: Items,
    a: TextEdit,
    b: TextEdit,
    query: TextEdit,
    kind: String,
    policy: String,
    pack_name: String,
    native: bool,
    pending: V,
    rows: Vec<V>,
    offset: usize,
    search: String,
    health: V,
}
impl State {
    fn new() -> Self {
        let db = Store::open().expect("InkFlow directory");
        let mut s = Self {
            db,
            handle: None,
            page: 0,
            p: V::Null,
            perm: V::Null,
            has_undo: false,
            installed: false,
            ibus: false,
            menu: None,
            dialog: None,
            note: String::new(),
            notice_id: 0,
            busy: false,
            player: Default::default(),
            volume_drag: None,
            styles: vec![],
            active: String::new(),
            style: String::new(),
            size: 17,
            numbers: true,
            modes: vec![],
            a: TextEdit::default(),
            b: TextEdit::default(),
            query: TextEdit::default(),
            kind: "pinyin".into(),
            pack_name: String::new(),
            policy: "remember".into(),
            native: false,
            pending: V::Null,
            rows: vec![],
            offset: 0,
            search: String::new(),
            health: V::Null,
        };
        s.refresh();
        s
    }
    fn refresh(&mut self) {
        self.p = self.db.prefs();
        locale::select(self.p["settings"]["ui_language"].as_str().unwrap_or("auto"));
        self.perm = self.db.permissions();
        self.has_undo = !self.db.history().is_empty();
        self.installed = self.db.installed();
        #[cfg(not(windows))]
        {
            self.ibus = self.db.base.join("ibus/inkflow.xml").is_file();
        }
        if self.page == 3 {
            self.active = self.db.current();
            self.styles = self.theme_choices();
            let m = self
                .db
                .files(&self.active)
                .map(|f| themes::manifest(&f))
                .unwrap_or_default();
            self.style = if self.active == "nocturne" {
                "ink".to_owned()
            } else {
                m["nightStyle"]
                    .as_str()
                    .filter(|k| STYLE.iter().any(|v| v.0 == *k))
                    .unwrap_or("")
                    .into()
            };
            self.size = m["fontSize"]
                .as_i64()
                .filter(|_| !self.style.is_empty())
                .unwrap_or(17)
                .clamp(14, 22);
            self.numbers = m["showNumbers"].as_bool().unwrap_or(true);
        }
        if self.page == 6 {
            self.modes = read(&self.db.home.join("modes.conf"), 1_200_000)
                .unwrap_or_default()
                .lines()
                .filter_map(|x| x.split_once('='))
                .filter(|(name, lang)| {
                    inkflow_desktop::valid_app(name) && matches!(*lang, "zh" | "en")
                })
                .map(|(name, lang)| {
                    (
                        name.into(),
                        tr(if lang == "zh" { "中文" } else { "英文" }).into(),
                    )
                })
                .collect();
        }
    }
    fn theme_choices(&self) -> Items {
        let mut choices = self.db.theme_list();
        for (id, label) in &mut choices {
            if themes::STOCK.contains(&id.as_str()) || id == "moonrise" {
                *label = tr(label).to_owned();
            }
        }
        choices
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
        self.dialog = None;
        self.menu = None;
        self.note.clear();
        self.pending = V::Null;
    }
    fn page(&mut self, i: usize) {
        self.close();
        self.volume_drag = None;
        self.page = i;
        self.query = TextEdit::default();
        self.rows.clear();
        self.search.clear();
        self.offset = 0;
        self.refresh();
        match i {
            2 | 10 => self.load_words(),
            8 => self.diagnose(false),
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
        match self.db.change(v, false, false) {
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
    fn style(&mut self, mode: String, size: i64, numbers: bool) {
        self.job(
            move |db| {
                if mode == "ink" && size == 17 && numbers {
                    db.switch_theme(Some("nocturne"), None, false, false)?;
                } else {
                    let f = db.style(&mode, size, numbers)?;
                    let target = db.theme_list().into_iter().find_map(|(k, _)| {
                        (k.starts_with("studio-") && db.files(&k).ok().as_ref() == Some(&f))
                            .then_some(k)
                    });
                    if let Some(k) = target {
                        db.switch_theme(Some(&k), None, false, false)?;
                    } else {
                        let v = db.switch_theme(None, Some(f), false, false)?;
                        db.save("night.json", &v["id"])?;
                    }
                }
                Ok(())
            },
            |s, _| s.refresh(),
        );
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
        if self.ibus {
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
    fn load_words(&mut self) {
        let learned = self.page == 10;
        self.job(
            move |db| {
                let v = db.dictionary(json!({"action":if learned{"learned"}else{"list"}}))?;
                let mut rows = v.as_array().cloned().unwrap_or_default();
                if learned {
                    rows.sort_by_key(|r| std::cmp::Reverse(r["weight"].as_u64().unwrap_or(0)));
                }
                Ok(rows)
            },
            |s, rows| {
                s.rows = rows;
                s.offset = 0;
            },
        );
    }
    fn choose(&mut self, value: String, tx: &mut Tx) {
        let Some(menu) = self.menu.take() else { return };
        match menu.key.as_str() {
            k if k.starts_with("scene:") => self.choose_scene(&k[6..], &value),
            "switch" if value == "record" => self.record("switch", tx),
            "switch" | "pending" => self.key(&menu.key, &value),
            "english" => self.set("english", json!(value == "en")),
            "style" => {
                if let Some(m) = value.strip_prefix('@') {
                    self.style(m.into(), self.size, self.numbers)
                } else {
                    self.activate(value)
                }
            }
            "entry-kind" => self.kind = value,
            "new-rule" => self.policy = value,
            "new-native" => self.native = value == "native",
            k if k.starts_with("rule:") || k.starts_with("panel:") => {
                let (mode, name) = k.split_once(':').unwrap();
                let old = self.p["applications"][name].as_str().unwrap_or("default");
                let (lang, native) = split_rule(old);
                let v = if mode == "rule" {
                    rule(&value, native)
                } else {
                    rule(lang, value == "native")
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
fn split_rule(rule: &str) -> (&str, bool) {
    (
        if rule == "native" {
            "default"
        } else {
            rule.trim_end_matches("-native")
        },
        rule.ends_with("native"),
    )
}
fn rule(lang: &str, native: bool) -> String {
    if !native {
        lang.into()
    } else if lang == "default" {
        "native".into()
    } else {
        format!("{lang}-native")
    }
}
fn view(s: &State, cx: &mut Cx<State>) -> El {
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
    for (i, name, path) in NAV {
        sidebar = sidebar.child(nav(
            name,
            path,
            i,
            matches!(
                (s.page, i),
                (7, 0) | (2 | 10, 12) | (6 | 14, 11) | (3 | 16, 15)
            ) || s.page == i,
        ));
    }
    sidebar = sidebar.child(el().grow(1.).w_full().window_drag());
    #[cfg(not(windows))]
    if !s.installed {
        let caption = if s.db.base.join(".managed").is_file() {
            "升级 InkFlow"
        } else {
            "安装输入法"
        };
        sidebar = sidebar.child(primary(caption, |s, _| {
            s.dialog = Some(Dialog::Install { ibus: s.ibus })
        }));
    }
    sidebar = sidebar.child(nav("帮助", "help", 9, s.page == 9));
    let mut title = row().w_full().h(55.).px(40.).pt(8.).gap(9.).window_drag();
    if [2, 3, 6, 7, 8, 10, 14, 16].contains(&s.page) {
        title = title.child(
            btn("‹", |s, _| {
                s.page(match s.page {
                    6 | 14 => 11,
                    2 => 12,
                    3 | 16 => 15,
                    8 => 9,
                    10 => 2,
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
    if matches!(s.page, 0 | 1 | 3 | 16) {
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
    let db = Store::open()?;
    #[cfg(windows)]
    {
        db.initialize()?;
        if std::env::args().nth(1).as_deref() == Some("--initialize") {
            return Ok(());
        }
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
        poll: Some(wheel::poll),
        ..AppSpec::new("InkFlow", (940., 630.), State::new, view)
    };
    let app = App::new(spec).color_scheme(rune::ColorScheme::Dark);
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

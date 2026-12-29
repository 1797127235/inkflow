//! Rime owns composition and learning. InkFlow publishes the engine page with a focus-bound token.
use crate::config::{Options, Runtime};
use crate::rime::{Action, Context, Frame};
pub use crate::events::Event;
use std::rc::Rc;

#[derive(Default)]
pub struct KeyResult {
    pub handled: bool,
    pub commit: Option<String>,
}
type Result<T> = std::result::Result<T, i32>;
const STALE: i32 = 5;

include!("../../bindings/generated/actions.rs");
#[allow(dead_code)]
#[path = "../../bindings/generated/panel.rs"]
mod panel;
pub use panel::{COMMAND_BYTES, MAX_CANDIDATES, MAX_SHORTCUTS};

#[derive(Default)]
pub struct Page {
    pub raw: String,
    pub display: String,
    pub caret: usize,
    pub focus_end: usize,
    pub offset: u32,
    pub has_next: bool,
    pub pending: bool,
    pub selected: u32,
    pub size: u32,
    pub words: Vec<String>,
    pub annotations: Vec<String>,
    pub details: serde_json::Value,
    pub actions: [u32; MAX_CANDIDATES],
    pub chinese: bool,
    pub url: bool,
    pub tool: u32,
    pub token: u64,
}
impl Page {
    pub fn status(&self) -> &str {
        self.details["status"].as_str().unwrap_or_default()
    }
    pub fn button_count(&self) -> usize {
        self.details["buttons"]
            .as_array()
            .map_or(0, Vec::len)
            .min(MAX_SHORTCUTS)
    }
}

struct Active {
    opt: Options,
    engine: Context,
    frame: Frame,
    chinese: bool,
    expanded: bool,
    tool: u32,
    pending: Option<inkflow_services::Pending>,
}
impl Active {
    fn run(&mut self, action: Action) -> Result<KeyResult> {
        let mut frame = self.engine.run(action).map_err(|e| if e.kind() == std::io::ErrorKind::TimedOut { 11 } else { 2 })?;
        let commit = frame.commit.take();
        if frame.raw.is_empty() {
            self.pending = None;
            self.tool = 0;
            self.expanded = false;
        }
        self.frame = frame;
        Ok(KeyResult {
            handled: self.frame.handled,
            commit,
        })
    }
    fn schedule(&mut self, work: &std::path::Path) {
        self.pending = (!self.frame.raw.is_empty() && !self.frame.request.is_empty()).then(|| {
            inkflow_services::Pending::start(
                self.opt.jobs.clone(),
                work.to_owned(),
                std::mem::take(&mut self.frame.request),
            )
        });
    }
    fn render(&self, page: &mut Page) {
        let f = &self.frame;
        let (display, caret) = if self.opt.split || !f.display.is_ascii() {
            (f.display.clone(), f.cursor)
        } else {
            (f.raw.clone(), f.caret)
        };
        *page = Page {
            token: page.token.wrapping_add(1),
            size: f.size.max(1),
            offset: f.offset,
            has_next: f.has_next,
            pending: self.pending.is_some(),
            raw: f.raw.clone(),
            url: f.raw.contains("://") || f.raw.contains('@') || f.raw.starts_with("www."),
            display,
            caret,
            focus_end: caret,
            selected: f.highlighted,
            words: f.words.iter().map(|(w, _, _)| w.clone()).collect(),
            annotations: f.words.iter().map(|(_, note, _)| note.clone()).collect(),
            details: serde_json::json!({
                "theme":self.opt.theme,"hasNext":f.has_next,"expanded":self.expanded,
                "selectKeys":f.select_keys, "selectLabels":f.select_labels,
                "raw": f.raw, "preedit": f.display, "caret": f.cursor, "rawCaret": f.caret,
                "selection": f.selection, "commitPreview": f.preview, "status": f.status,
                "buttons": f.buttons,"pending":self.pending.is_some(),
                "sources":f.words.iter().map(|w|w.2).collect::<Vec<_>>(), "program":self.opt.program, "project":self.opt.project
            }),
            chinese: self.chinese,
            tool: self.tool,
            ..Default::default()
        };
        for (i, (word, _, source)) in f.words.iter().enumerate() {
            if word.chars().nth(1).is_some() {
                page.actions[i] |= CAN_EDGE;
            }
            if self.opt.learning && *source == "rime" {
                page.actions[i] |= CAN_REMOVE;
            }
            if word.contains('\n') {
                page.details["original"][i.to_string()] = word.clone().into();
                page.words[i] = word.replace('\n', " ↵ ");
            }
        }
    }
    fn pick(&mut self, slot: u32, key: u32) -> Result<KeyResult> {
        let index = self.frame.offset + slot;
        if key == HIGHLIGHT {
            return self.run(Action::Highlight(index));
        }
        if key == REMOVE {
            return self.run(Action::Delete(index));
        }
        if matches!(key, FIRST | LAST) {
            let word = &self.frame.words[slot as usize].0;
            let ch = if key == FIRST {
                word.chars().next()
            } else {
                word.chars().next_back()
            }
            .ok_or(STALE)?;
            self.run(Action::Clear)?;
            return Ok(KeyResult {
                handled: true,
                commit: Some(ch.to_string()),
            });
        }
        let mut r = self.run(Action::Select(index))?;
        if matches!(key, FINISH | REPLACE)
            && !self.frame.raw.is_empty()
            && let Some(text) = self.run(Action::Commit)?.commit
        {
            r.commit.get_or_insert_default().push_str(&text)
        }
        Ok(r)
    }
}
pub struct Session {
    rt: Rc<Runtime>,
    active: Option<Active>,
    private: bool,
    pub(crate) page_limit: u32,
    application: String,
    source: u64,
    pub page: Page,
}
fn press_event(key: u32, composing: bool) -> Option<crate::events::Event> {
    use crate::events::Event;
    match key {
        BACK | DELETE | ERASE_SYLLABLE => Some(Event::Delete),
        32 | 49..=57 | ENTER if composing => None,
        ENTER => Some(Event::Enter),
        32..=126 => Some(Event::Typing),
        _ => None,
    }
}

impl Session {
    pub fn new(rt: Rc<Runtime>) -> Self {
        Self {
            rt,
            active: None,
            private: false,
            page_limit: MAX_CANDIDATES as u32,
            application: String::new(),
            source: 0,
            page: Page::default(),
        }
    }
    /// A new field invalidates pending clicks even within the same application.
    pub fn focus(&mut self, application: &str) {
        use std::sync::atomic::{AtomicU64, Ordering};
        static NEXT: AtomicU64 = AtomicU64::new(1);
        self.bind_source(application, NEXT.fetch_add(1, Ordering::Relaxed));
        self.rt.focus_events(self.source, &self.application);
    }
    pub fn blur(&mut self) {
        if self.source == 0 { return; }
        self.rt.blur_events(self.source);
        self.source = 0;
        self.active = None;
        self.clear();
    }
    // On Windows, only the foreground notification can activate a source.
    pub fn bind_source(&mut self, application: &str, source: u64) {
        self.source = source;
        self.active = None;
        self.clear();
        self.application.clear();
        if crate::pack::valid_app(application) {
            self.application.push_str(application);
        }
    }
    pub fn set_private(&mut self, value: bool) {
        if value != self.private {
            self.active = None;
            self.clear();
            self.private = value;
        }
    }
    pub fn idle(&mut self) {
        if self.page.raw.is_empty() {
            self.active = None;
            self.clear();
        }
    }
    pub fn personal_active(&self) -> bool {
        self.active.as_ref().is_some_and(|a| a.opt.learning)
    }
    pub fn closing(&self, key: u32, result: &KeyResult) -> Option<&'static std::ffi::CStr> {
        if self.private
            || !result.handled
            || !self.page.chinese
            || self.page.url
            || !self.page.raw.is_empty()
            || !self.page.display.is_empty()
        {
            return None;
        }
        let commit = result.commit.as_deref()?;
        if !b"([<{\"'".contains(&u8::try_from(key).ok()?) {
            return None;
        }
        Some(match commit.chars().last()? {
            '（' => c"）",
            '【' => c"】",
            '〖' => c"〗",
            '《' => c"》",
            '〈' => c"〉",
            '“' => c"”",
            '‘' => c"’",
            '「' => c"」",
            '『' => c"』",
            _ => return None,
        })
    }

    // A platform that can place the cursor may commit both characters now.
    // Frontends using provisional preedit call paired only after accepting it.
    pub fn complete_pair(&mut self, key: u32, result: &mut KeyResult) -> bool {
        let Some(close) = self.closing(key, result) else {
            return false;
        };
        result
            .commit
            .as_mut()
            .unwrap()
            .push_str(close.to_str().unwrap());
        self.paired(key as u8);
        true
    }

    pub fn paired(&mut self, key: u8) {
        if matches!(key, b'"' | 39)
            && let Some(a) = &mut self.active
            && a.frame.raw.is_empty()
        {
            let _ = a.run(Action::Key(key.into(), 0));
        }
    }
    fn invalidate_failed_engine(&mut self) -> bool {
        if self.active.as_ref().is_some_and(|a| !a.engine.is_open()) {
            let composing = !self.page.raw.is_empty();
            self.active = None;
            self.clear();
            return composing;
        }
        false
    }
    pub fn clear(&mut self) {
        if let Some(a) = &mut self.active
            && a.run(Action::Clear).is_err()
        {
            self.active = None;
        }
        self.page = Page {
            token: self.page.token.wrapping_add(1),
            ..Default::default()
        };
    }
    // The current composition owns all actions emitted by its panel.
    pub fn ui_command(&mut self, token: u64, command: &str) -> Result<KeyResult> {
        if self.invalidate_failed_engine() { return Err(2); }
        let result = self.ui_command_inner(token, command);
        if result.is_err() { self.invalidate_failed_engine(); }
        result
    }
    fn ui_command_inner(&mut self, token: u64, command: &str) -> Result<KeyResult> {
        if token == 0
            || token != self.page.token
            || self.page.raw.is_empty()
            || command.len() > panel::COMMAND_BYTES
            || command.contains('\0')
        {
            return Err(STALE);
        }
        let (op, value) = command.split_once(':').ok_or(STALE)?;
        let handled = KeyResult {
            handled: true,
            commit: None,
        };
        match op {
            "select" => {
                let index = value.parse::<usize>().map_err(|_| STALE)?;
                if index >= self.page.words.len() {
                    return Err(STALE);
                }
                self.live_key(PICK, false, token, index as u32)
            }
            "page" if matches!(value, "next" | "prev") => {
                self.live_key(if value == "next" { NEXT } else { PREV }, false, token, 0)
            }
            "cancel" => {
                self.clear();
                Ok(handled)
            }
            "commit" if !self.private && !value.is_empty() => {
                self.clear();
                Ok(KeyResult {
                    handled: true,
                    commit: Some(value.to_owned()),
                })
            }
            "dispatch" if !self.private => {
                let active = self.active.as_mut().ok_or(STALE)?;
                let payload = value;
                let (name, body) = payload.split_once('\n').ok_or(STALE)?;
                if name.is_empty()
                    || name.len() > 48
                    || body.len() > panel::SERVICE_BYTES
                    || !name
                        .bytes()
                        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
                {
                    return Err(STALE);
                }
                let result = active.run(Action::Dispatch(payload.to_owned()))?;
                active.schedule(&self.rt.work);
                active.render(&mut self.page);
                Ok(result)
            }
            _ => Err(STALE),
        }
    }

    pub fn live_key(&mut self, key: u32, shift: bool, token: u64, row: u32) -> Result<KeyResult> {
        use crate::events::Event;
        if self.private {
            return self.key(key, shift, token, row);
        }
        let pressed=press_event(key,!self.page.raw.is_empty());
        let before=(self.page.offset,self.page.selected);
        let token_before=self.page.token;
        let result=self.key(key,shift,token,row)?;
        if token_before!=self.page.token{
            self.rt.publish(self.source, Event::Composition(self.page.token));
            self.rt.publish(self.source, Event::Candidates(self.page.token,self.page.selected,self.page.words.len() as u32));
        }
        if let Some(event)=pressed{self.text_press(event);return Ok(result)}
        let r=&result;
        match key {
            _ if r.handled && r.commit.as_ref().is_some_and(|s| !s.is_empty()) => {
                self.rt.publish(self.source, if key == ENTER {
                    Event::EnterCommit
                } else {
                    Event::Commit
                })
            }
            UP | DOWN | PREV | NEXT | HIGHLIGHT
                if r.handled && (self.page.offset, self.page.selected) != before =>
            {
                self.rt.publish(self.source, Event::Select)
            }
            // Numbers can select a candidate or extend a literal identifier.
            ENTER => self.rt.publish(self.source, Event::Enter),
            32 | 49..=57 => self.rt.publish(self.source, Event::Typing),
            _ => {}
        }
        Ok(result)
    }
    pub fn committed(&self, count: u32) {
        if count > 0 && !self.private {
            self.rt.publish(self.source, Event::Committed(count));
        }
    }
    pub fn text_press(&self, event: Event) {
        if !self.private {
            self.rt.publish(self.source, event);
        }
    }
    pub fn language_changed(&self, chinese: bool) {
        if !self.private {
            self.rt.publish(self.source, if chinese { Event::Chinese } else { Event::English });
        }
    }
    pub fn key(&mut self, key: u32, shift: bool, token: u64, row: u32) -> Result<KeyResult> {
        if self.invalidate_failed_engine() { return Err(2); }
        let result = self.key_inner(key, shift, token, row);
        if result.is_err() { self.invalidate_failed_engine(); }
        result
    }
    fn key_inner(&mut self, key: u32, shift: bool, token: u64, row: u32) -> Result<KeyResult> {
        if key == POLL && (token != self.page.token || !self.page.pending) {
            return Err(STALE);
        }
        if matches!(key, PREV | NEXT) && token != 0 && token != self.page.token {
            return Err(STALE);
        }
        if (F1..=F8).contains(&key) {
            let Some((name, _)) = self
                .active
                .as_ref()
                .and_then(|a| a.frame.buttons.get((key - F1) as usize))
                .filter(|_| !self.page.raw.is_empty())
            else {
                return Ok(KeyResult::default());
            };
            return self.ui_command(self.page.token, &format!("dispatch:{name}\n"));
        }
        let pointed = matches!(key, PICK | HIGHLIGHT | REMOVE | FIRST | LAST | REPLACE);
        if pointed && (token != self.page.token || row as usize >= self.page.words.len()) {
            return Err(STALE);
        }
        if key == CARET
            && (token != self.page.token
                || self.page.raw.is_empty()
                || !self.page.raw.is_char_boundary(row as usize))
        {
            return Err(STALE);
        }
        if matches!(key, REMOVE | FIRST | LAST) {
            let flag = if key == REMOVE { CAN_REMOVE } else { CAN_EDGE };
            if self.page.actions[row as usize] & flag == 0 {
                return Err(STALE);
            }
        }
        if self.page.raw.is_empty() && !pointed {
            let mut opt = self.rt.input_options(!self.private, &self.application)?;
            opt.count = opt.count.min(self.page_limit);
            if self
                .active
                .as_ref()
                .is_none_or(|a| a.opt != opt || !a.engine.is_open())
            {
                let engine = self.rt.open(&mut opt)?;
                self.active = Some(Active {
                    engine,
                    chinese: opt.chinese,
                    opt,
                    frame: Frame::default(),
                    pending: None,
                    expanded: false,
                    tool: 0,
                });
            }
        }
        let a = self.active.as_mut().ok_or(STALE)?;
        let p = &mut self.page;
        let composing = !p.raw.is_empty();
        let len = p.words.len() as u32;
        let mut done = KeyResult {
            handled: true,
            commit: None,
        };
        if key == POLL {
            if token != p.token || !composing {
                return Err(STALE);
            }
            let Some(job) = &a.pending else {
                return Err(STALE);
            };
            if !self.rt.options().is_ok_and(|opt| {
                Rc::ptr_eq(&opt.routes, &a.opt.routes) || opt.routes == a.opt.routes
            }) {
                a.pending = None;
            } else if let Some(value) = job.take() {
                let response = match value {
                    Ok(text) => format!("{}\nok\n{text}", job.request),
                    Err(reason) => format!("{}\nerror\n{reason}", job.request),
                };
                a.pending = None;
                let result = a.run(Action::Result(response))?;
                if result.commit.is_some() {
                    self.clear();
                    return Ok(done);
                }
            } else if let Ok(info) = job.progress.try_recv() {
                p.token = p.token.wrapping_add(1);
                p.details["status"] = info.into();
                return Ok(done);
            } else {
                return Ok(KeyResult::default());
            }
            a.render(p);
            return Ok(done);
        }
        let result = match key {
            UP | DOWN if len > 0 => {
                let index = p.offset + p.selected;
                match key {
                    UP if index > 0 => a.run(Action::Highlight(index - 1))?,
                    DOWN if p.selected + 1 < len || p.has_next => {
                        a.run(Action::Highlight(index + 1))?
                    }
                    _ => done,
                }
            }
            PREV | NEXT if len > 0 => a.run(Action::Page(key == PREV))?,
            EXPAND if composing => {
                a.expanded = !a.expanded;
                done
            }
            PICK | HIGHLIGHT | REPLACE | REMOVE | FIRST | LAST => a.pick(row, key)?,
            FINISH if len > 0 => a.pick(p.selected, key)?,
            PUNCT => {
                a.chinese = !a.chinese;
                a.run(Action::AsciiPunct(!a.chinese))?
            }
            // An explicit language switch is independent of editor/bindings.
            COMMIT_RAW if composing => {
                done.commit = Some(p.raw.clone());
                a.run(Action::Clear)?;
                done
            }
            CARET => a.run(Action::Caret(row))?,
            // Rime's navigator knows segment boundaries, including double pinyin
            // and already selected segments. Shift and Control are X11 masks.
            SYLLABLE_LEFT if composing => a.run(Action::Key(0xff51, 1))?,
            SYLLABLE_RIGHT if composing => a.run(Action::Key(0xff53, 1))?,
            ERASE_SYLLABLE if composing => a.run(Action::Key(0xff08, 4))?,
            UNICODE | EXPRESSION | DATE | CHAIZI if !composing => {
                a.tool = key;
                a.run(Action::Tool(key))?
            }
            _ => {
                let code = match key {
                    32..=126 => key,
                    ENTER if composing => 0xff0d,
                    ESC if composing => 0xff1b,
                    BACK => 0xff08,
                    DELETE => 0xffff,
                    UP if composing => 0xff52,
                    DOWN if composing => 0xff54,
                    PREV if composing => 0xff55,
                    NEXT if composing => 0xff56,
                    LEFT => 0xff51,
                    RIGHT => 0xff53,
                    HOME => 0xff50,
                    END => 0xff57,
                    _ => return Ok(KeyResult::default()),
                };
                if a.frame.raw.len() >= 256 && (33..=126).contains(&key) {
                    return Ok(done);
                }
                a.run(Action::Key(code, u32::from(shift)))?
            }
        };
        if self.private || matches!(key, UP | DOWN | PREV | NEXT) {
            a.pending = None;
        } else if key != EXPAND {
            a.schedule(&self.rt.work);
        }
        a.render(p);
        Ok(result)
    }
}

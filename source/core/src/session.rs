//! Rime owns composition and learning. InkFlow owns the visible page and its click tokens.
use crate::config::{Options, Runtime};
use crate::rime::{Action, Context, Frame};
pub use inkflow_sound::Event as SoundEvent;
use std::{borrow::Cow, collections::HashSet, rc::Rc};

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
pub use panel::MAX_CANDIDATES;

fn byte_at(text: &str, index: usize) -> usize {
    text.char_indices()
        .nth(index)
        .map(|(i, _)| i)
        .unwrap_or(text.len())
}
#[derive(Default)]
pub struct Page {
    pub raw: String,
    pub display: String,
    pub caret: usize,
    pub focus_end: usize,
    pub offset: u32,
    pub has_next: bool,
    pub selected: u32,
    pub size: u32,
    pub words: Vec<String>,
    pub actions: [u32; MAX_CANDIDATES],
    pub chinese: bool,
    pub url: bool,
    pub tool: u32,
    pub token: u64,
}
impl Page {
    // Literal tools must preserve a requested code point, URL or exact symbol.
    fn converts_script(&self) -> bool {
        !self.url && !matches!(self.tool, UNICODE | EXPRESSION)
    }

    fn render_traditional(&mut self) {
        for word in &mut self.words {
            crate::script::convert(word);
        }
        if self.display.is_ascii() {
            return;
        }
        // Byte widths can change even when the number of characters stays the same.
        let caret = self.display[..self.caret].chars().count();
        let end = self.display[..self.focus_end].chars().count();
        crate::script::convert(&mut self.display);
        self.caret = byte_at(&self.display, caret);
        self.focus_end = byte_at(&self.display, end);
    }
}
fn expand(text: &str) -> String {
    if !text.contains("{{") {
        return text.to_owned();
    }
    let Ok(t) = time::OffsetDateTime::now_local() else {
        return text.to_owned();
    };
    let day = [
        "星期日",
        "星期一",
        "星期二",
        "星期三",
        "星期四",
        "星期五",
        "星期六",
    ][t.weekday().number_days_from_sunday() as usize % 7];
    text.replace(
        "{{date}}",
        &format!("{:04}-{:02}-{:02}", t.year(), t.month() as u8, t.day()),
    )
    .replace("{{time}}", &format!("{:02}:{:02}", t.hour(), t.minute()))
    .replace("{{weekday}}", day)
    .replace("{{year}}", &t.year().to_string())
    .replace("{{month}}", &format!("{:02}", t.month() as u8))
    .replace("{{day}}", &format!("{:02}", t.day()))
    .replace("{{nl}}", "\n")
}

enum Target {
    Rime(u32),
    Literal(String),
}

struct Active {
    opt: Options,
    engine: Context,
    frame: Frame,
    chinese: bool,
    expanded: bool,
    tool: u32,
    targets: Vec<Target>,
}
impl Active {
    fn run(&mut self, action: Action, limit: u32) -> Result<KeyResult> {
        let mut frame = self.engine.run(action, limit).map_err(|_| 2)?;
        let mut commit = frame.commit.take();
        if self.opt.host_traditional()
            && !matches!(self.tool, UNICODE | EXPRESSION)
            && let Some(s) = &mut commit
        {
            crate::script::convert(s);
        }
        if frame.raw.is_empty() {
            self.tool = 0;
            self.expanded = false;
        }
        self.frame = frame;
        Ok(KeyResult {
            handled: self.frame.handled,
            commit,
        })
    }
    // Only explicit direct-output entries belong here. Keep the engine's
    // reading for double pinyin, but never look up a partial composition.
    fn direct_entries<'a>(opt: &'a Options, f: &Frame, tool: u32, app: &str) -> Vec<Cow<'a, str>> {
        let mut entries = Vec::new();
        if !opt.host_entries || tool != 0 || f.raw.is_empty()
            || f.caret != f.raw.len() || !f.display.is_ascii()
        {
            return entries;
        }
        let mask = opt.packs.mask(app);
        if mask == 0 && (!opt.inline || opt.vocabulary.is_empty()) {
            return entries;
        }
        let raw = f.raw.to_ascii_lowercase();
        let reading = f.display.replace([' ', '\''], "");
        for code in [raw.as_str(), reading.as_str()] {
            if opt.inline && let Some(text) = opt.vocabulary.get(code) {
                entries.push(Cow::Owned(expand(text)));
            }
            if let Some(words) = opt.packs.words.get(code) {
                for (source, word) in words {
                    if source & mask != 0 {
                        entries.push(Cow::Borrowed(word.as_str()));
                    }
                }
            }
            if raw == reading {
                break;
            }
        }
        entries
    }

    fn render(&mut self, page: &mut Page, app: &str, offset: u32, selected: u32) {
        let f = &self.frame;
        let size = if self.expanded { MAX_CANDIDATES as u32 } else { self.opt.count };
        let direct = Self::direct_entries(&self.opt, f, self.tool, app);
        let mut literals = HashSet::<&str>::new();
        let mut rows: Vec<(&str, Option<u32>)> = Vec::with_capacity(direct.len() + f.words.len());
        for word in &direct {
            if !word.is_empty() && literals.insert(word.as_ref()) {
                rows.push((word.as_ref(), None));
            }
        }
        // Keep Rime's order and original selection IDs, including identical
        // labels with different segmentation. Only hide a direct-output match.
        rows.extend(f.words.iter()
            .filter(|(_, word)| !literals.contains(word.as_str()))
            .map(|(id, word)| (word.as_str(), Some(*id))));
        let start = offset.min(rows.len().saturating_sub(1) as u32) / size * size;
        let end = rows.len().min((start + size) as usize);
        let visible = &rows[start as usize..end];
        let (display, caret) = if self.opt.split || !f.display.is_ascii() {
            (f.display.clone(), f.cursor)
        } else {
            (f.raw.clone(), f.caret)
        };
        *page = Page {
            token: page.token.wrapping_add(1),
            size,
            offset: start,
            has_next: end < rows.len(),
            raw: f.raw.clone(),
            url: f.raw.contains("://") || f.raw.contains('@') || f.raw.starts_with("www."),
            display,
            caret,
            focus_end: caret,
            selected: selected.min(visible.len().saturating_sub(1) as u32),
            words: visible.iter().map(|(word, _)| (*word).to_owned()).collect(),
            chinese: self.chinese,
            tool: self.tool,
            ..Default::default()
        };
        if self.opt.host_traditional() && page.converts_script() {
            page.render_traditional();
        }
        self.targets.clear();
        for (slot, (_, index)) in visible.iter().enumerate() {
            let label = &mut page.words[slot];
            if label.chars().count() > 1 {
                page.actions[slot] |= CAN_EDGE;
            }
            if let Some(id) = index {
                if self.opt.learning {
                    page.actions[slot] |= CAN_REMOVE;
                }
                self.targets.push(Target::Rime(*id));
            } else {
                // A template can contain a real newline or a literal ↵. Never
                // reconstruct the commit by parsing its single-line label.
                self.targets.push(Target::Literal(label.clone()));
                if label.contains('\n') {
                    *label = label.replace('\n', " ↵ ");
                }
            }
        }
    }

    fn pick(&mut self, page: &Page, slot: usize, key: u32) -> Result<KeyResult> {
        let (index, word) = match &self.targets[slot] {
            Target::Rime(id) => (Some(*id), &page.words[slot]),
            Target::Literal(text) => (None, text),
        };
        let limit = self.opt.count + 1;
        if key == REMOVE {
            return self.run(Action::Delete(index.ok_or(STALE)?), limit);
        }
        if let Some(id) = index
            && !matches!(key, FIRST | LAST)
        {
            let mut r = self.run(Action::Select(id), limit)?;
            if matches!(key, FINISH | REPLACE) && !self.frame.raw.is_empty() {
                let more = self.run(Action::Commit, limit)?;
                if let Some(text) = more.commit {
                    r.commit.get_or_insert_default().push_str(&text);
                }
            }
            return Ok(r);
        }
        let text = match key {
            FIRST => word.chars().take(1).collect(),
            LAST => word.chars().next_back().unwrap().to_string(),
            _ => word.clone(),
        };
        self.run(Action::Clear, 0)?;
        Ok(KeyResult {
            handled: true,
            commit: Some(text),
        })
    }
}

pub struct Session {
    rt: Rc<Runtime>,
    active: Option<Active>,
    private: bool,
    application: String,
    pub page: Page,
}
fn press_event(key: u32, composing: bool) -> Option<inkflow_sound::Event> {
    use inkflow_sound::Event;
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
            application: String::new(),
            page: Page::default(),
        }
    }
    /// A new field invalidates pending clicks even within the same application.
    pub fn focus(&mut self, application: &str) {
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
        if self.private || !result.handled || !self.page.chinese || self.page.url
            || !self.page.raw.is_empty() || !self.page.display.is_empty()
        {
            return None;
        }
        let commit = result.commit.as_deref()?;
        if !b"([<{\"'".contains(&u8::try_from(key).ok()?) {
            return None;
        }
        Some(match commit.chars().last()? {
            '（' => c"）", '【' => c"】", '〖' => c"〗", '《' => c"》", '〈' => c"〉",
            '“' => c"”", '‘' => c"’", '「' => c"」", '『' => c"』",
            _ => return None,
        })
    }

    // A platform that can place the cursor may commit both characters now.
    // Frontends using provisional preedit call paired only after accepting it.
    pub fn complete_pair(&mut self, key: u32, result: &mut KeyResult) -> bool {
        let Some(close) = self.closing(key, result) else { return false };
        result.commit.as_mut().unwrap().push_str(close.to_str().unwrap());
        self.paired(key as u8);
        true
    }

    pub fn paired(&mut self, key: u8) {
        if matches!(key, b'"' | 39)
            && let Some(a) = &mut self.active
            && a.frame.raw.is_empty()
        {
            let _ = a.run(Action::Key(key.into(), 0), 0);
        }
    }
    pub fn clear(&mut self) {
        if let Some(a) = &mut self.active
            && a.run(Action::Clear, 0).is_err()
        {
            self.active = None;
        }
        self.page = Page {
            token: self.page.token.wrapping_add(1),
            ..Default::default()
        };
    }
    // Only live frontends use this entry. Dictionary warmup, replay and
    // rebuilding a composition for reselection must stay silent.
    pub fn live_key(&mut self, key: u32, shift: bool, token: u64, row: u32) -> Result<KeyResult> {
        use inkflow_sound::Event;
        if self.private {
            return self.key(key, shift, token, row);
        }
        // Ordinary presses should be audible before decoding, even when an edit
        // replaces text or the engine leaves the key to the application.
        if let Some(event) = press_event(key, !self.page.raw.is_empty()) {
            self.rt.play(event);
            return self.key(key, shift, token, row);
        }
        let before = (self.page.offset, self.page.selected);
        let result = self.key(key, shift, token, row)?;
        let r = &result;
        match key {
            _ if r.handled && r.commit.as_ref().is_some_and(|s| !s.is_empty()) => {
                self.rt.play(if key == ENTER {
                    Event::EnterCommit
                } else {
                    Event::Commit
                })
            }
            UP | DOWN | PREV | NEXT
                if r.handled && (self.page.offset, self.page.selected) != before =>
            {
                self.rt.play(Event::Select)
            }
            // Numbers can select a candidate or extend a literal identifier.
            ENTER => self.rt.play(Event::Enter),
            32 | 49..=57 => self.rt.play(Event::Typing),
            _ => {}
        }
        Ok(result)
    }
    pub fn text_press(&self, event: SoundEvent) {
        if !self.private {
            self.rt.play(event);
        }
    }
    pub fn language_changed(&self, chinese: bool) {
        if !self.private {
            self.rt.language_changed(chinese);
        }
    }
    pub fn key(&mut self, key: u32, shift: bool, token: u64, row: u32) -> Result<KeyResult> {
        if matches!(key, PREV | NEXT) && token != 0 && token != self.page.token {
            return Err(STALE);
        }
        let pointed = matches!(key, PICK | REMOVE | FIRST | LAST | REPLACE);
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
            let mut opt = self.rt.input_options(!self.private)?;
            if self.active.as_ref().is_none_or(|a| a.opt != opt || !a.engine.is_open()) {
                let engine = self.rt.open(&mut opt)?;
                self.active = Some(Active {
                    engine,
                    chinese: opt.chinese,
                    opt,
                    frame: Frame::default(),
                    targets: vec![],
                    expanded: false,
                    tool: 0,
                });
            }
        }
        let a = self.active.as_mut().ok_or(STALE)?;
        let p = &mut self.page;
        let composing = !p.raw.is_empty();
        let limit = a.opt.count + 1;
        let len = p.words.len() as u32;
        let mut offset = 0;
        let mut selected = 0;
        let mut done = KeyResult {
            handled: true,
            commit: None,
        };
        let result = match key {
            UP | DOWN | PREV | NEXT if len > 0 => {
                offset = p.offset;
                selected = p.selected;
                match key {
                    DOWN if selected + 1 < len => selected += 1,
                    UP if selected > 0 => selected -= 1,
                    PREV | UP if offset > 0 => {
                        offset -= p.size;
                        selected = if key == UP { p.size - 1 } else { 0 };
                    }
                    NEXT | DOWN if p.has_next && offset + 2 * p.size < crate::rime::op::MAX_CANDIDATES => {
                        offset += p.size;
                        selected = 0;
                        a.run(Action::Read, offset + p.size + 1)?;
                    }
                    _ => {}
                }
                done
            }
            EXPAND if composing => {
                a.expanded = !a.expanded;
                a.run(Action::Read, MAX_CANDIDATES as u32 + 1)?
            }
            PICK | REPLACE | REMOVE | FIRST | LAST => a.pick(p, row as usize, key)?,
            32 | FINISH if len > 0 => a.pick(p, p.selected as usize, key)?,
            49..=57 if key - 49 < len && a.tool == 0 => a.pick(p, (key - 49) as usize, key)?,
            PUNCT => {
                a.chinese = !a.chinese;
                a.run(Action::AsciiPunct(!a.chinese), limit)?
            }
            // An explicit language switch is independent of editor/bindings.
            COMMIT_RAW if composing => {
                done.commit = Some(p.raw.clone());
                a.run(Action::Clear, 0)?;
                done
            }
            CARET => a.run(Action::Caret(row), limit)?,
            // Rime's navigator knows segment boundaries, including double pinyin
            // and already selected segments. Shift and Control are X11 masks.
            SYLLABLE_LEFT if composing => a.run(Action::Key(0xff51, 1), limit)?,
            SYLLABLE_RIGHT if composing => a.run(Action::Key(0xff53, 1), limit)?,
            ERASE_SYLLABLE if composing => a.run(Action::Key(0xff08, 4), limit)?,
            UNICODE | EXPRESSION | DATE | CHAIZI if !composing => {
                a.tool = key;
                a.run(Action::Tool(key), limit)?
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
                a.run(
                    Action::Key(code, u32::from(shift)),
                    if a.expanded { MAX_CANDIDATES as u32 + 1 } else { limit },
                )?
            }
        };
        a.render(p, &self.application, offset, selected);
        Ok(result)
    }
}

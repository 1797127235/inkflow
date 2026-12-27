//! One MSIME session owns decoding, conversion, selection and learning per input context.
use crate::config::{Options, Runtime};
use msime_engine::{
    CandidateEdge, CandidateSource as Source, Command, KeyResult, LocalInputMode,
    Session as Engine, SessionSnapshot as Snapshot, multilingual::Language,
};
use std::rc::Rc;

type Result<T> = std::result::Result<T, i32>;
const STALE: i32 = 5;

pub const UP: u32 = 256;
pub const DOWN: u32 = 257;
pub const PREV: u32 = 258;
pub const NEXT: u32 = 259;
pub const BACK: u32 = 260;
pub const DELETE: u32 = 261;
pub const LEFT: u32 = 262;
pub const RIGHT: u32 = 263;
pub const HOME: u32 = 264;
pub const END: u32 = 265;
pub const ESC: u32 = 266;
pub const ENTER: u32 = 267;
pub const EDIT_LEFT: u32 = 268;
pub const EDIT_RIGHT: u32 = 269;
pub const PICK: u32 = 270;
pub const PIN: u32 = 271;
pub const REMOVE: u32 = 272;
pub const UNFIX: u32 = 273;
pub const FIX_1: u32 = 274;
pub const FIX_5: u32 = 278;
pub const FIRST: u32 = 279;
pub const LAST: u32 = 280;
pub const FINISH: u32 = 281;
pub const QUICK: u32 = 282;
pub const PUNCT: u32 = 283;
pub const UNICODE: u32 = 284;
pub const EXPRESSION: u32 = 285;
pub const DATE: u32 = 286;
pub const SYMBOL: u32 = 287;
pub const CHAIZI: u32 = 288;
const CAN_PIN: u32 = 1;
const CAN_REMOVE: u32 = 2;
const FIXED: u32 = 4;
const CAN_EDGE: u32 = 8;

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
    pub selected: u32,
    pub size: u32,
    pub words: Vec<String>,
    pub actions: [u32; 9],
    pub chinese: bool,
    pub url: bool,
    pub prediction: bool,
    pub tool: u32,
    pub token: u64,
}
// The only change to native order is moving one existing row to the front.
// No extra decoder, synthetic candidates or duplicated dictionary lookups.
fn preferred(s: &Snapshot, opt: &Options) -> usize {
    let Some(first) = s.candidates.first() else {
        return 0;
    };
    if s.prediction
        || !s.conversion.is_empty()
        || s.local_mode != LocalInputMode::None
        || s.caret_position != s.editing_text.len()
        || s.candidates.iter().any(|c| c.fixed_position > 0)
    {
        return 0;
    }
    // Exact user-selected spellings only move a real MSIME row. A user
    // dictionary word, a manual position or editing a suffix takes precedence.
    if s.caret_edit_suffix || first.source == Source::UserDatabase {
        return 0;
    }
    if opt.inline
        && opt.scheme == "quanpin"
        && let Some(target) = opt.vocabulary.get(&s.editing_text)
        && !target.is_ascii()
        && let Some(index) = s.candidates.iter().enumerate().position(|(i, c)| {
            (s.candidate_answers_key[i] || c.source == Source::QuickPhrase)
                && c.word.as_str() == target
                && c.corrected_from.is_empty()
        })
    {
        return index;
    }
    // Select a configured English spelling only when the complete key
    // matches. Never promote an English completion over a full Han dictionary hit.
    if opt.mixed
        && s.editing_text.len() >= 4
        && !(first.source == Source::Database
            && s.candidate_answers_key[0]
            && first.corrected_from.is_empty())
        && let Some(target) = opt.vocabulary.get(&s.editing_text)
        && target.is_ascii()
        && let Some(i) = s.candidates.iter().position(|c| {
            (c.source == Source::QuickPhrase && c.word.as_str() == target)
                || (c.source == Source::EnglishDictionary
                    && c.word.as_str().eq_ignore_ascii_case(&s.editing_text))
        })
    {
        return i;
    }
    // A NeuralKeyboard row is MSIME's own rescored winner, not a separate
    // decoder. Only compare the same complete reading. A second segmentation
    // can have its own, unrelated neural row. Never replace a dictionary hit.
    if first.source == Source::Generated
        && first.sentence_association
        && first.corrected_from.is_empty()
        && !first.canonical_pinyin.is_empty()
        && s.candidate_answers_key[0]
        && let Some(index) = s.candidates.iter().enumerate().position(|(i, r)| {
            r.source == Source::NeuralKeyboard
                && r.canonical_pinyin == first.canonical_pinyin
                && r.corrected_from.is_empty()
                && s.candidate_answers_key[i]
        })
    {
        return index;
    }
    if !opt.correct {
        return 0;
    }
    let dict = |i: usize| {
        let c = &s.candidates[i];
        matches!(c.source, Source::Database | Source::UserDatabase)
            && s.candidate_answers_key[i]
            && !c.fuzzy
    };
    // A short incidental English fragment can split a typo into e.g. 你 + ho + 啊.
    // Prefer a complete native dictionary correction to that split.
    if first.source == Source::Multilingual
        && let Some(m) = &s.multilingual_conversion
        && m.segments
            .iter()
            .filter(|p| p.language == Language::English)
            .all(|p| p.input.len() < 3)
        && let Some(i) =
            (1..s.candidates.len()).find(|&i| dict(i) && !s.candidates[i].corrected_from.is_empty())
    {
        return i;
    }
    if !first.corrected_from.is_empty() {
        // A valid abbreviation may follow many corrected results (shu'r'fa).
        return (1..s.candidates.len())
            .find(|&i| {
                let row = &s.candidates[i];
                dict(i)
                    && row.corrected_from.is_empty()
                    && row
                        .pinyin
                        .as_str()
                        .bytes()
                        .filter(|b| *b != b'\'')
                        .eq(s.editing_text.bytes())
            })
            .unwrap_or(0);
    }
    // When no neural row was returned, keep the previous long-prefix fallback.
    // Only compare the engine's own alternatives and never override a user word.
    if first.source == Source::Generated
        && first.word.as_str().chars().count() >= 6
        && let Some(prefix) = s.candidates.iter().find(|c| {
            matches!(c.source, Source::Database | Source::UserDatabase)
                && !c.fuzzy
                && c.corrected_from.is_empty()
                && c.word.as_str().chars().count() >= 3
                && first
                    .pinyin
                    .as_str()
                    .strip_prefix(c.pinyin.as_str())
                    .is_some_and(|rest| rest.starts_with('\''))
        })
        && let Some(i) = s.candidates.iter().position(|c| {
            c.source == Source::Generated
                && c.pinyin == first.pinyin
                && c.corrected_from.is_empty()
                && c.word.as_str().starts_with(prefix.word.as_str())
        })
    {
        return i;
    }
    0
}

struct Active {
    opt: Options,
    engine: Engine,
    view: Snapshot,
    revision: u64,
    lead: usize,
    duplicate: Option<usize>,
    chinese: bool,
    // Keep the user's other characters intact if the decoder recalculates neighbors.
    edited: Option<String>,
}

impl Active {
    fn new(opt: Options, rt: &Runtime) -> Result<Self> {
        let engine = Engine::new(opt.native(rt.paths(opt.personal)?))
            .map_err(|e| e.code().value() as i32)?;
        Ok(Self {
            view: engine.display_snapshot(),
            revision: engine.candidate_revision(),
            engine,
            chinese: opt.chinese,
            opt,
            lead: 0,
            duplicate: None,
            edited: None,
        })
    }
    fn refresh(&mut self) {
        self.revision = self.engine.candidate_revision();
        self.view = self.engine.display_snapshot();
        // The Unicode provider accepts NUL and control codes. They are not
        // insertable text and must never reach the C strings or the panel IPC.
        if self.view.local_mode == LocalInputMode::Unicode
            && self
                .view
                .candidates
                .iter()
                .any(|c| c.word.as_str().chars().any(char::is_control))
        {
            self.view.candidates.clear();
        }
        if self.view.conversion.is_empty() {
            self.edited = None;
        }
        self.lead = preferred(&self.view, &self.opt);
        self.duplicate = None;
        // A local spelling and an English dictionary entry can have the same
        // displayed form. Collapse that duplicate only, retaining native indices.
        if !self.view.candidates.iter().any(|c| c.fixed_position > 0)
            && let Some(first) = self.view.candidates.get(self.lead)
            && matches!(
                first.source,
                Source::EnglishDictionary | Source::QuickPhrase
            )
            && self.opt.vocabulary.contains_key(&self.view.editing_text)
        {
            let label = self.label(self.lead);
            self.duplicate = (1..self.view.candidates.len()).find(|&i| {
                let row = self.reordered(i);
                let c = &self.view.candidates[row];
                matches!(c.source, Source::EnglishDictionary | Source::QuickPhrase)
                    && self.label(row) == label
            });
        }
    }
    fn count(&self) -> usize {
        self.view.candidates.len() - usize::from(self.duplicate.is_some())
    }
    fn native(&self, visible: usize) -> usize {
        self.reordered(visible + usize::from(self.duplicate.is_some_and(|index| visible >= index)))
    }
    fn reordered(&self, visible: usize) -> usize {
        if visible == 0 {
            self.lead
        } else if visible <= self.lead {
            visible - 1
        } else {
            visible
        }
    }
    fn sentence(&self) -> &str {
        self.edited.as_deref().unwrap_or(&self.view.conversion)
    }
    fn spelling<'a>(&'a self, word: &'a str) -> &'a str {
        if self.opt.mixed && word.is_ascii() {
            if let Some(v) = self
                .opt
                .vocabulary
                .get(&word.to_ascii_lowercase())
                .filter(|s| s.is_ascii())
            {
                return v;
            }
        }
        word
    }
    fn label(&self, index: usize) -> String {
        let row = &self.view.candidates[index];
        if self.view.caret_edit_suffix && index == 0 {
            return format!("{}{}", self.view.caret_edit_prefix, row.word.as_str());
        }
        if row.source == Source::Multilingual
            && let Some(mixed) = &self.view.multilingual_conversion
        {
            // Insert spaces only at language boundaries already reported by MSIME.
            return mixed
                .segments
                .iter()
                .map(|p| {
                    if p.language == Language::English {
                        self.spelling(&p.text)
                    } else {
                        p.text.as_str()
                    }
                })
                .collect::<Vec<_>>()
                .join(" ");
        }
        let word = row.word.as_str();
        if row.source == Source::EnglishDictionary && row.fixed_position == 0 {
            return self.spelling(word).to_owned();
        }
        // Uppercase runs may be emitted as part of a native generated sentence.
        if self.opt.mixed
            && row.source == Source::Generated
            && self
                .view
                .editing_text
                .bytes()
                .any(|b| b.is_ascii_uppercase())
        {
            let han = word.trim_end_matches(|c: char| c.is_ascii_alphabetic());
            if !han.is_empty() && han.len() < word.len() && !han.is_ascii() {
                return format!("{} {}", han, &word[han.len()..]);
            }
        }
        word.to_owned()
    }
    fn actions(&self, index: usize) -> u32 {
        if self.view.prediction
            || !self.view.conversion.is_empty()
            || self.view.local_mode != LocalInputMode::None
        {
            return 0;
        }
        let row = &self.view.candidates[index];
        let english = row.source == Source::EnglishDictionary;
        let mut flags = 0;
        if self.opt.personal && (row.source.is_dictionary() || english) {
            flags |= CAN_PIN;
            if english
                || (row.word.as_str().chars().count() > 1 && !row.canonical_pinyin.is_empty())
            {
                flags |= CAN_REMOVE;
            }
            if row.fixed_position > 0 {
                flags |= FIXED;
            }
        }
        if !CandidateEdge::FirstHan
            .character(row.word.as_str())
            .is_empty()
        {
            flags |= CAN_EDGE;
        }
        flags
    }
    fn pick(&mut self, index: usize, finish: bool) -> Result<KeyResult> {
        let row = self.view.candidates.get(index).ok_or(STALE)?;
        if !self.view.conversion.is_empty() {
            let text = self.sentence();
            let start = self.view.conversion_focus.0;
            let word = row.word.as_str();
            let from = byte_at(text, start);
            let to = byte_at(text, start + word.chars().count());
            let mut next = text.to_owned();
            next.replace_range(from..to, word);
            let result = self.engine.select(index);
            if result.handled {
                self.edited = Some(next);
            }
            return Ok(result);
        }
        let mut result = if finish {
            self.engine.finish(index)
        } else {
            self.engine.select(index)
        };
        if result.commit.as_deref() == Some(row.word.as_str()) {
            result.commit = Some(self.label(index));
        }
        Ok(result)
    }
    fn punctuation(&mut self, chinese: bool) -> Result<()> {
        self.engine.set_chinese_punctuation_enabled(chinese);
        self.engine
            .set_punctuation_lock(if chinese { 1 } else { 2 })
            .map_err(|_| 2)?;
        self.chinese = chinese;
        Ok(())
    }
    fn cancel(&mut self) {
        if !self.view.conversion.is_empty() {
            self.engine.command(Command::Cancel);
        }
        self.engine.command(Command::Cancel);
        self.engine.reset_context();
    }
    fn commit_edit(&mut self) -> KeyResult {
        if self.sentence() == self.view.conversion {
            self.engine.command(Command::CommitRaw)
        } else {
            // Do not train a sentence the user did not accept.
            let accepted = self.sentence().to_owned();
            self.cancel();
            KeyResult::committed(accepted)
        }
    }
    fn dispatch(
        &mut self,
        key: u32,
        shift: bool,
        visible: usize,
        offset: usize,
    ) -> Result<KeyResult> {
        let active = !self.view.editing_text.is_empty();
        let converting = !self.view.conversion.is_empty();
        let count = self.count();
        let selected = self.native(visible);
        match key {
            PIN => return Ok(self.engine.pin(selected)),
            REMOVE => return Ok(self.engine.remove(selected)),
            UNFIX => return Ok(self.engine.clear_position(selected)),
            FIX_1..=FIX_5 => {
                return Ok(self.engine.fix_position(selected, (key - FIX_1 + 1) as i32));
            }
            FIRST | LAST => {
                return Ok(self.engine.select_edge(
                    selected,
                    if key == FIRST {
                        CandidateEdge::FirstHan
                    } else {
                        CandidateEdge::LastHan
                    },
                ));
            }
            FINISH if converting => return Ok(self.commit_edit()),
            FINISH if count > 0 => return self.pick(selected, true),
            FINISH => return Ok(self.engine.command(Command::CommitRawWithoutLearning)),
            QUICK | UNICODE | EXPRESSION | DATE | SYMBOL | CHAIZI if !active => {
                let entry = match key {
                    UNICODE => b'U',
                    EXPRESSION => b'V',
                    DATE => b'T',
                    SYMBOL => b'S',
                    CHAIZI => b'C',
                    _ => b'K',
                };
                return Ok(self.engine.character(entry, true));
            }
            PUNCT => {
                self.punctuation(!self.chinese)?;
                return Ok(KeyResult::handled());
            }
            _ => {}
        }
        let ch = u8::try_from(key).unwrap_or(0);
        let literal = (active
            && !converting
            && ch == 39
            && self.view.local_mode == LocalInputMode::None
            && self.opt.scheme == "quanpin"
            && self.view.caret_position > 0)
            || (self.view.local_mode == LocalInputMode::Unicode
                && ch == b'+'
                && self.view.editing_text == "U")
            || self.view.spelling_symbols.as_bytes().contains(&ch)
            || (ch == b'\'' && self.engine.takes_local_separator());
        if converting && (key == ENTER || (key == 32 && count == 0)) {
            return Ok(self.commit_edit());
        }
        if key == PICK || (active && key == 32 && !literal && count > 0) {
            return self.pick(selected, false);
        }
        if active && ch.is_ascii_digit() && !literal {
            // An exact English lead can start an identifier (python3). Do not
            // reinterpret digits after page navigation, Chinese or corrections.
            if self.opt.versions
                && self.opt.mixed
                && !converting
                && visible == 0
                && self.view.local_mode == LocalInputMode::None
                && self.view.caret_position == self.view.editing_text.len()
                && self
                    .view
                    .candidates
                    .get(selected)
                    .is_some_and(|r| r.source == Source::Multilingual)
                && self
                    .view
                    .multilingual_conversion
                    .as_ref()
                    .and_then(|m| m.segments.last())
                    .is_some_and(|p| {
                        p.language == Language::English
                            && self
                                .view
                                .editing_text
                                .get(p.input.clone())
                                .is_some_and(|s| p.text.eq_ignore_ascii_case(s))
                    })
            {
                let mut result = self.pick(selected, true)?;
                if let Some(text) = result.commit.as_mut() {
                    text.push(' ');
                    text.push(ch as char);
                }
                return Ok(result);
            }
            if self.opt.versions
                && self.opt.mixed
                && !converting
                && visible == 0
                && self.view.local_mode == LocalInputMode::None
                && self.view.caret_position == self.view.editing_text.len()
                && self.view.candidates.get(selected).is_some_and(|row| {
                    row.source == Source::EnglishDictionary
                        && row
                            .word
                            .as_str()
                            .eq_ignore_ascii_case(&self.view.editing_text)
                })
            {
                let mut result = self.engine.command(Command::CommitRawWithoutLearning);
                if let Some(text) = result.commit.as_mut() {
                    text.push(ch as char);
                }
                return Ok(result);
            }
            if (b'1'..=b'9').contains(&ch) && u32::from(ch - b'0') <= self.opt.count {
                let at = offset + usize::from(ch - b'1');
                if at < count {
                    return self.pick(self.native(at), false);
                }
            }
            return Ok(KeyResult::unhandled());
        }
        if ch.is_ascii_alphabetic() || literal {
            let before = (converting && ch.is_ascii_alphabetic()).then(|| self.commit_edit());
            return Ok(join(before, self.engine.character(ch, shift)));
        }
        if ch.is_ascii_punctuation() {
            let before = if converting {
                Some(self.commit_edit())
            } else if active
                && count > 0
                && !(ch == b'\'' && self.opt.scheme == "quanpin")
                && (selected != 0
                    || self.view.candidates[selected].source == Source::Multilingual
                    || self.label(selected) != self.view.candidates[selected].word.as_str())
            {
                Some(self.pick(selected, true)?)
            } else {
                None
            };
            return Ok(join(before, self.engine.punctuation(ch)));
        }
        if !active {
            return Ok(KeyResult::unhandled());
        }
        if !converting && matches!(key, EDIT_LEFT | EDIT_RIGHT) && count > 0 {
            let row = &self.view.candidates[selected];
            if row.source == Source::Multilingual || !row.corrected_from.is_empty() {
                return Ok(KeyResult::handled());
            }
            if key == EDIT_LEFT {
                return Ok(self.engine.conversion_left_from(selected));
            }
        }
        Ok(self.engine.command(match key {
            LEFT if converting => Command::ConversionLeft,
            RIGHT if converting => Command::ConversionRight,
            EDIT_LEFT => Command::ConversionLeft,
            EDIT_RIGHT => Command::ConversionRight,
            LEFT => Command::MoveLeft,
            RIGHT => Command::MoveRight,
            HOME => Command::MoveHome,
            END => Command::MoveEnd,
            BACK => Command::Backspace,
            DELETE => Command::DeleteForward,
            ESC => Command::Cancel,
            ENTER if shift => Command::CommitRawWithoutLearning,
            ENTER | 32 => Command::CommitRaw,
            _ => return Ok(KeyResult::unhandled()),
        }))
    }
    fn render(&self, p: &mut Page) {
        let v = &self.view;
        p.token = p.token.wrapping_add(1);
        p.size = self.opt.count;
        p.raw.clone_from(&v.editing_text);
        p.words.clear();
        p.chinese = self.chinese;
        p.url = v.local_mode == LocalInputMode::Url;
        p.tool = match v.local_mode {
            LocalInputMode::Expression => EXPRESSION,
            LocalInputMode::Unicode => UNICODE,
            LocalInputMode::DateTime => DATE,
            LocalInputMode::Symbol => SYMBOL,
            LocalInputMode::Chaizi => CHAIZI,
            LocalInputMode::QuickPhrase => QUICK,
            _ => 0,
        };
        p.prediction = v.prediction;
        p.actions.fill(0);
        let start = p.offset as usize;
        for i in start..self.count().min(start + p.size as usize) {
            p.actions[i - start] = self.actions(self.native(i));
            p.words.push(self.label(self.native(i)));
        }
        if !v.conversion.is_empty() {
            p.display = self.sentence().to_owned();
            p.caret = byte_at(&p.display, v.conversion_focus.0);
            p.focus_end = byte_at(&p.display, v.conversion_focus.1);
        } else {
            let end = v.caret_position >= p.raw.len();
            p.display.clone_from(if end { &v.preedit } else { &p.raw });
            if end && let Some(row) = v.candidates.get(self.native(start + p.selected as usize)) {
                if !row.corrected_from.is_empty() {
                    p.display = format!("{} → {}", p.raw, row.pinyin.as_str());
                } else if row.source == Source::Multilingual {
                    p.display.clone_from(&p.raw);
                }
            }
            p.caret = if end {
                p.display.len()
            } else {
                v.caret_position
            };
            p.focus_end = p.caret;
        }
    }
}

// A punctuation key can finalize one candidate and emit a mark in the same event.
fn join(before: Option<KeyResult>, mut next: KeyResult) -> KeyResult {
    if let Some(first) = before {
        if let Some(mut text) = first.commit {
            if let Some(rest) = next.commit {
                text.push_str(&rest);
            }
            next.commit = Some(text);
        }
        next.diagnostic = next.diagnostic.or(first.diagnostic);
    }
    next
}

fn tail(text: &str) -> String {
    let start = text.char_indices().rev().nth(63).map_or(0, |(i, _)| i);
    text[start..].to_owned()
}

pub struct Session {
    rt: Rc<Runtime>,
    active: Option<Active>,
    // Preserve the user's in-session punctuation switch across idle eviction,
    // but never restore it against a newer settings generation.
    parked_punctuation: Option<(u64, bool)>,
    // Volatile, bounded and local to one input context. Never part of Page.
    history: String,
    preceding: Option<String>,
    private: bool,
    pub page: Page,
}
impl Session {
    pub fn new(rt: Rc<Runtime>) -> Self {
        Self {
            rt,
            active: None,
            parked_punctuation: None,
            history: String::new(),
            preceding: None,
            private: false,
            page: Page::default(),
        }
    }
    pub fn set_private(&mut self, value: bool) {
        if value != self.private {
            self.clear();
            self.active = None;
            self.parked_punctuation = None;
            self.private = value;
        }
    }
    pub fn idle(&mut self) {
        if !self.page.raw.is_empty() || self.page.prediction {
            return;
        }
        if let Some(mut a) = self.active.take() {
            self.parked_punctuation = Some((a.opt.generation, a.chinese));
            a.engine.reset_cache();
        }
        self.clear();
        msime_engine::release_idle_personal_models();
    }
    pub fn personal_active(&self) -> bool {
        self.active.as_ref().is_some_and(|a| a.opt.personal)
    }
    pub fn paired(&mut self, key: u8) {
        if let Some(a) = self.active.as_mut() {
            a.engine.balance_paired_punctuation_after_auto_close(key);
            // MSIME alternates quote keys even with pairing on. Consume its
            // closing half only when the frontend inserted both marks.
            if matches!(key, b'"' | 39) {
                a.engine.punctuation(key);
                a.refresh();
            }
        }
    }
    pub fn preceding(&mut self, text: &str) {
        // Fcitx supplies only text to the left of a collapsed caret.
        self.preceding = Some(tail(text));
    }
    pub fn clear(&mut self) {
        self.history.clear();
        self.preceding = None;
        // Invalidate clicks first. Never reuse a partially reset engine on unwind.
        self.page = Page {
            token: self.page.token.wrapping_add(1),
            ..Default::default()
        };
        if let Some(mut a) = self.active.take() {
            a.cancel();
            a.engine.set_rescoring_context("");
            a.refresh();
            if a.view.editing_text.is_empty() {
                self.active = Some(a);
            }
        }
    }
    pub fn key(&mut self, key: u32, shift: bool, token: u64, row: u32) -> Result<(KeyResult, u32)> {
        let pointed = matches!(key, PICK..=LAST);
        if pointed && (token != self.page.token || row as usize >= self.page.words.len()) {
            return Err(STALE);
        }
        let needed = match key {
            PIN | FIX_1..=FIX_5 => CAN_PIN,
            REMOVE => CAN_REMOVE,
            UNFIX => FIXED,
            FIRST | LAST => CAN_EDGE,
            _ => 0,
        };
        if needed != 0 && self.page.actions[row as usize] & needed == 0 {
            return Err(STALE);
        }
        let mut fallback = false;
        if self.page.raw.is_empty() && !pointed {
            let mut opt = self.rt.options();
            if self.private {
                opt.personal = false;
                opt.learning = false;
                opt.context = false;
                opt.predict = false;
                opt.vocabulary = Options::default().vocabulary;
                self.preceding = None;
            }
            if self.active.as_ref().is_none_or(|a| a.opt != opt) {
                self.active = Some(match Active::new(opt.clone(), &self.rt) {
                    Ok(engine) => engine,
                    Err(_) if opt.personal => {
                        fallback = true;
                        Active::new(
                            Options {
                                personal: false,
                                learning: false,
                                context: false,
                                ..opt
                            },
                            &self.rt,
                        )?
                    }
                    Err(rc) => return Err(rc),
                });
            }
        }
        let a = self.active.as_mut().ok_or(2)?;
        if let Some((generation, mode)) = self.parked_punctuation.take()
            && a.opt.generation == generation
            && a.chinese != mode
        {
            a.punctuation(mode)?;
        }
        if self.page.raw.is_empty() && !pointed {
            let before = self.preceding.take();
            a.engine.set_rescoring_context(if a.opt.neural {
                before.as_deref().unwrap_or(&self.history)
            } else {
                ""
            });
        }
        let p = &mut self.page;
        if a.revision != a.engine.candidate_revision() {
            return Err(STALE);
        }
        let len = p.words.len() as u32;

        let mut result = KeyResult::handled();
        if len > 0 && matches!(key, UP | DOWN) {
            p.selected = (p.selected + if key == UP { len - 1 } else { 1 }) % len;
        } else if len > 0 && matches!(key, PREV | NEXT) {
            if key == NEXT && p.offset == 0 && a.engine.expand_initial_candidates() {
                a.refresh();
            }
            if key == NEXT && ((p.offset + p.size) as usize) < a.count() {
                p.offset += p.size;
            }
            if key == PREV {
                p.offset = p.offset.saturating_sub(p.size);
            }
            p.selected = 0;
        } else {
            let visible = p.offset + if pointed { row } else { p.selected };
            result = a.dispatch(key, shift, visible as usize, p.offset as usize)?;
            a.refresh();
            if key != PUNCT {
                p.offset = 0;
                p.selected = 0;
            }
        }
        if let Some(text) = &result.commit {
            if !self.private
                && a.opt.neural
                && text.chars().all(|c| matches!(c, '\u{3400}'..='\u{9fff}'))
            {
                self.history.push_str(text);
                self.history = tail(&self.history);
            } else {
                self.history.clear();
            }
        }
        a.render(p);
        let code = result
            .diagnostic_code()
            .map_or(if fallback { 0x10000 } else { 0 }, |v| u32::from(v.value()));
        Ok((result, code))
    }
}

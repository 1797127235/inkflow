//! One MSIME session owns decoding, conversion, selection and learning per input context.
use crate::config::{Options, Runtime};
pub use inkflow_sound::Event as SoundEvent;
use msime_engine::{
    CandidateEdge, CandidateSource as Source, Command, KeyResult, LocalInputMode,
    Session as Engine, SessionSnapshot as Snapshot, multilingual::Language,
};
use std::{borrow::Cow, rc::Rc};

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
pub const EXPAND: u32 = 289;
pub const SYLLABLE_LEFT: u32 = 290;
pub const SYLLABLE_RIGHT: u32 = 291;
pub const READING: u32 = 292;
pub const CARET: u32 = 293;
pub const ERASE_SYLLABLE: u32 = 294;
pub const REPLACE: u32 = 295;
// A mode switch may commit raw text without a physical return key.
pub const COMMIT_RAW: u32 = 296;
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
    pub has_next: bool,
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
impl Page {
    // Literal tools must preserve a requested code point, URL or exact symbol.
    fn converts_script(&self) -> bool {
        !self.url && !matches!(self.tool, UNICODE | SYMBOL | EXPRESSION)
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

// Promote existing rows without changing the native index used by selection.
// No extra decoder, synthetic candidates or duplicated dictionary lookups.
fn preferred(s: &Snapshot, opt: &Options) -> usize {
    let Some(first) = s.candidates.first() else {
        return 0;
    };
    // Exact user-selected spellings only move a real MSIME row. A user
    // dictionary word, a manual position or editing a suffix takes precedence.
    if first.source == Source::UserDatabase {
        return 0;
    }
    // Once native shortcut learning is enabled, keep MSIME's learned group
    // position even if the user chose to demote a built-in expansion.
    if opt.learning
        && opt.learn_shortcuts
        && s.candidates
            .iter()
            .any(|r| r.source == Source::QuickPhrase && r.pinyin.as_str() == s.editing_text)
    {
        return 0;
    }
    if opt.scheme == "quanpin"
        && opt.inline
        && let Some(target) = opt.vocabulary.get(&s.editing_text)
        && target.is_ascii()
        && !target.eq_ignore_ascii_case(&s.editing_text)
        && let Some(i) = s
            .candidates
            .iter()
            .position(|c| c.source == Source::QuickPhrase && c.word.as_str() == target)
    {
        return i;
    }
    if !opt.packs.is_empty()
        && (!opt.inline || !opt.vocabulary.contains_key(&s.editing_text))
        && let Some(i) = s
            .candidates
            .iter()
            .position(|c| c.source == Source::QuickPhrase && c.pinyin.as_str() == s.editing_text)
    {
        return i;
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
    if opt.clock_phrases
        && opt.inline
        && opt.scheme == "quanpin"
        && ["dian", "dianban", "dianyike", "diansanke"]
            .iter()
            .any(|suffix| s.editing_text.ends_with(suffix))
        && !opt.vocabulary.contains_key(&s.editing_text)
        && first.source != Source::Database
        && let Some(i) = s.candidates.iter().position(|c| {
            c.source == Source::QuickPhrase
                && ["点", "点半", "点一刻", "点三刻"]
                    .iter()
                    .any(|end| c.word.as_str().ends_with(end))
                && c.pinyin.as_str() == s.editing_text
        })
    {
        return i;
    }
    // Select a configured English spelling only when the complete key
    // matches. Never promote an English completion over a full Han dictionary hit.
    if opt.mixed
        && s.editing_text.len() >= 4
        && !(first.source == Source::Database
            && s.candidate_answers_key[0]
            && first.corrected_from.is_empty())
        && let Some(target) = opt.english_spelling(&s.editing_text)
        && let Some(i) = s.candidates.iter().position(|c| {
            (c.source == Source::QuickPhrase && c.word.as_str() == target)
                || (c.source == Source::EnglishDictionary
                    && c.word.as_str().eq_ignore_ascii_case(&s.editing_text))
        })
    {
        return i;
    }
    // Promote only a complete MSIME mixed path with a configured technical
    // term. Two-letter strings such as "ai" are too ambiguous in quanpin.
    if opt.mixed
        && opt.scheme == "quanpin"
        && first.source == Source::Generated
        && let Some(m) = &s.multilingual_conversion
        && m.segments.iter().any(|p| p.language == Language::English)
        && m.segments
            .iter()
            .filter(|p| p.language == Language::English)
            .all(|p| {
                p.input.len() >= 3
                    && s.editing_text.get(p.input.clone()).is_some_and(|typed| {
                        typed.eq_ignore_ascii_case(&p.text)
                            && opt
                                .english_spelling(&typed.to_ascii_lowercase())
                                .is_some_and(|label| {
                                    p.input.len() >= 5
                                        || label.bytes().filter(u8::is_ascii_uppercase).count() >= 2
                                })
                    })
            })
        && let Some(index) = s
            .candidates
            .iter()
            .position(|c| c.source == Source::Multilingual)
    {
        return index;
    }
    // Mixed input can split the end of a complete Chinese reading into
    // an incidental English acronym. Respect explicit case and custom names.
    if first.source == Source::Multilingual
        && opt.scheme == "quanpin"
        && s.editing_text.bytes().all(|b| b.is_ascii_lowercase())
        && let Some(m) = &s.multilingual_conversion
        && m.segments
            .iter()
            .filter(|p| p.language == Language::English)
            .all(|p| {
                p.input.len() <= 4
                    && s.editing_text
                        .get(p.input.clone())
                        .is_some_and(|input| opt.english_spelling(input).is_none())
            })
        && let Some(row) = s.candidates.get(1)
        && matches!(row.source, Source::Database | Source::UserDatabase)
        && s.candidate_answers_key[1]
        && !row.fuzzy
    {
        if row.corrected_from.is_empty() {
            // Require a full pinyin prefix before the abbreviated syllables.
            if row
                .pinyin
                .as_str()
                .split('\'')
                .take_while(|part| part.len() > 1)
                .count()
                >= 2
                && row.pinyin.as_str() != row.canonical_pinyin.as_str()
            {
                return 1;
            }
        } else if opt.correct
            && row.pinyin == row.canonical_pinyin
            && row.word.as_str().chars().count() >= 2
        {
            return 1;
        }
    }
    let dict = |i: usize| {
        let c = &s.candidates[i];
        matches!(c.source, Source::Database | Source::UserDatabase)
            && s.candidate_answers_key[i]
            && !c.fuzzy
    };
    if !first.corrected_from.is_empty() {
        // A valid abbreviation may follow many corrected results (shu'r'fa).
        return (1..s.candidates.len())
            .find(|&i| {
                let row = &s.candidates[i];
                dict(i)
                    && row
                        .pinyin
                        .as_str()
                        .split('\'')
                        .filter(|s| s.len() == 1)
                        .count()
                        <= 1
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

    0
}

// A final neighbour can make a valid prefix look multilingual. Only accept
// the engine's top exact prefix when its full reading differs in that one key.
// No new candidate, dictionary query or inferred syllable is created.
fn final_neighbor(s: &Snapshot, opt: &Options) -> Option<usize> {
    let raw = s.editing_text.as_bytes();
    if !opt.correct
        || !opt.neighbor
        || opt.scheme != "quanpin"
        || raw.len() < 5
        || s.local_mode != LocalInputMode::None
        || s.prediction
        || !s.conversion.is_empty()
        || s.caret_edit_suffix
        || s.caret_position != raw.len()
        || s.candidates.first()?.source != Source::Multilingual
        || s.candidates.iter().any(|c| c.fixed_position > 0)
        || opt.vocabulary.contains_key(&s.editing_text)
    {
        return None;
    }
    let mix = s.multilingual_conversion.as_ref()?;
    let tail = mix.segments.last()?;
    if tail.language != Language::English
        || tail.input.len() > 3
        || opt
            .english_spelling(&tail.text.to_ascii_lowercase())
            .is_some()
    {
        return None;
    }
    let c = s.candidates.get(1)?;
    if c.source != Source::Database
        || c.fuzzy
        || !c.corrected_from.is_empty()
        || s.candidate_answers_key[1]
        || c.word.as_str().chars().count() < 2
    {
        return None;
    }
    let (&pressed, prefix) = raw.split_last()?;
    let letters = |x: &str| x.bytes().filter(|&c| c != 39).collect::<Vec<_>>();
    let full = letters(c.canonical_pinyin.as_str());
    let (&want, stem) = full.split_last()?;
    if stem != prefix || letters(c.pinyin.as_str()) != prefix {
        return None;
    }
    ["qwertyuiop", "asdfghjkl", "zxcvbnm"]
        .iter()
        .any(|row| {
            row.as_bytes()
                .windows(2)
                .any(|w| w == [pressed, want] || w == [want, pressed])
        })
        .then_some(1)
}

// A doubled final vowel can also be intentional (输入法啊). Offer the
// unextended word second, without changing Space or dropping literal input.
fn repeated_tail(s: &Snapshot, opt: &Options) -> Option<usize> {
    let raw = s.editing_text.as_bytes();
    let (&last, prefix) = raw.split_last()?;
    if !opt.correct
        || opt.scheme != "quanpin"
        || raw.len() < 5
        || !matches!(last, b'a' | b'e' | b'o')
        || prefix.last() != Some(&last)
        || s.candidates.first()?.source != Source::Generated
        || !s.candidate_answers_key[0]
        || opt.vocabulary.contains_key(&s.editing_text)
    {
        return None;
    }
    s.candidates.iter().enumerate().take(48).position(|(i, c)| {
        matches!(c.source, Source::Database | Source::UserDatabase)
            && !s.candidate_answers_key[i]
            && !c.fuzzy
            && c.corrected_from.is_empty()
            && c.pinyin == c.canonical_pinyin
            && c.word.as_str().chars().count() >= 2
            && c.pinyin
                .as_str()
                .bytes()
                .filter(|b| *b != 39)
                .eq(prefix.iter().copied())
    })
}

struct Active {
    // Freeze an expansion for the lifetime of the composition, including clicks.
    clock: std::cell::OnceCell<msime_engine::LocalDateTime>,
    opt: Options,
    engine: Engine,
    ranker: crate::ranking::Ranker,
    view: Snapshot,
    revision: u64,
    lead: usize,
    duplicates: Vec<usize>,
    correction: Option<usize>,
    expanded: bool,
    reading: bool,
    resources: String,
    chinese: bool,
    // Keep the user's other characters intact if the decoder recalculates neighbors.
    edited: Option<String>,
}

impl Active {
    fn new(opt: Options, rt: &Runtime) -> Result<Self> {
        let paths = rt.paths(opt.personal)?;
        let mut native = opt.native(paths);
        // Double pinyin depends on the native lattice for alternate readings.
        if opt.scheme == "quanpin" {
            native.sentence_association.neural_keyboard = false;
        }
        let engine = Engine::new(native).map_err(|e| e.code().value() as i32)?;
        Ok(Self {
            clock: Default::default(),
            view: engine.display_snapshot(),
            revision: engine.candidate_revision(),
            engine,
            ranker: crate::ranking::Ranker::new(rt.model.clone()),
            chinese: opt.chinese,
            lead: 0,
            duplicates: Vec::new(),
            correction: None,
            expanded: false,
            reading: false,
            resources: rt
                .paths(opt.personal)?
                .resources
                .to_string_lossy()
                .into_owned(),
            opt,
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
        let s = &self.view;
        let locked = s.prediction
            || !s.conversion.is_empty()
            || s.local_mode != LocalInputMode::None
            || s.caret_position != s.editing_text.len()
            || s.caret_edit_suffix
            || s.candidates.iter().any(|c| c.fixed_position > 0);
        self.lead = if locked {
            0
        } else {
            let preferred = preferred(s, &self.opt);
            if self.opt.neural && preferred == 0 {
                self.ranker.choose(s, &self.resources, &self.opt)
            } else {
                preferred
            }
        };
        self.correction = None;
        if !locked {
            if self.lead == 0
                && let Some(i) = final_neighbor(s, &self.opt)
            {
                self.lead = i;
                self.correction = Some(i);
            } else {
                self.correction = repeated_tail(s, &self.opt);
            }
        }
        if self.view.editing_text.is_empty() {
            self.expanded = false;
            self.reading = false;
        }
        // Only compare the first two expanded pages. A matching prefix that
        // leaves a different suffix is a distinct action, even if spelled alike.
        self.duplicates.clear();
        let v = &self.view;
        if v.local_mode == LocalInputMode::None
            && v.conversion.is_empty()
            && !v.caret_edit_suffix
            && !v.candidates.iter().any(|c| c.fixed_position > 0)
        {
            let mut seen = std::collections::HashSet::new();
            let mut duplicates = std::mem::take(&mut self.duplicates);
            for rank in 0..v.candidates.len().min(18) {
                let row = self.reordered(rank);
                if (v.candidate_answers_key[row] || v.candidates[row].source == Source::QuickPhrase)
                    && !seen.insert(self.label(row))
                {
                    duplicates.push(rank);
                }
            }
            self.duplicates = duplicates;
        }
    }
    fn count(&self) -> usize {
        self.view.candidates.len() - self.duplicates.len()
    }
    fn page_size(&self) -> u32 {
        if self.expanded { 9 } else { self.opt.count }
    }
    fn native(&self, mut visible: usize) -> usize {
        for &skip in &self.duplicates {
            if skip > visible {
                break;
            }
            visible += 1;
        }
        self.reordered(visible)
    }
    fn reordered(&self, visible: usize) -> usize {
        if visible == 0 {
            return self.lead;
        }
        // Translate a second-slot correction back into the order after
        // promoting the leader. The rest of the native list remains stable.
        let mut visible = visible;
        if let Some(index) = self.correction.filter(|&i| i != self.lead) {
            if visible == 1 {
                return index;
            }
            if visible <= index + usize::from(index < self.lead) {
                visible -= 1;
            }
        }
        if visible <= self.lead {
            visible - 1
        } else {
            visible
        }
    }
    fn sentence(&self) -> &str {
        self.edited.as_deref().unwrap_or(&self.view.conversion)
    }
    fn spelling<'a>(&'a self, word: &'a str) -> &'a str {
        if self.opt.mixed
            && word.is_ascii()
            && let Some(label) = self.opt.english_spelling(&word.to_ascii_lowercase())
        {
            return label;
        }
        word
    }
    fn english_label<'a>(&'a self, word: &'a str, typed: &'a str) -> &'a str {
        if typed.bytes().any(|c| c.is_ascii_uppercase()) && typed.eq_ignore_ascii_case(word) {
            return typed;
        }
        self.spelling(word)
    }
    // Deduplication also inspects off-page rows. Borrow ordinary labels rather
    // than allocating an owned copy for every row on every keystroke.
    fn expansion(&self, index: usize) -> Option<String> {
        let row = &self.view.candidates[index];
        let word = row.word.as_str();
        if !self.opt.inline
            || row.source != Source::QuickPhrase
            || !word.contains("{{")
            || self
                .opt
                .vocabulary
                .get(row.pinyin.as_str())
                .is_none_or(|v| v != word)
        {
            return None;
        }
        let now = self
            .clock
            .get_or_init(|| (msime_engine::Clock::default().local)());
        Some(expand(word, now))
    }
    fn label(&self, index: usize) -> Cow<'_, str> {
        let row = &self.view.candidates[index];
        if let Some(text) = self.expansion(index) {
            return Cow::Owned(text.replace('\n', " ↵ "));
        }
        if self.view.caret_edit_suffix && index == 0 {
            return Cow::Owned(format!(
                "{}{}",
                self.view.caret_edit_prefix,
                row.word.as_str()
            ));
        }
        if row.source == Source::Multilingual
            && let Some(mixed) = &self.view.multilingual_conversion
        {
            // Insert spaces only at language boundaries already reported by MSIME.
            let mut label = String::with_capacity(row.word.as_str().len() + mixed.segments.len());
            for (i, p) in mixed.segments.iter().enumerate() {
                if i != 0 {
                    label.push(' ');
                }
                if p.language == Language::English {
                    let typed = self.view.editing_text.get(p.input.clone()).unwrap_or("");
                    label.push_str(self.english_label(&p.text, typed));
                } else {
                    label.push_str(&p.text);
                }
            }
            return Cow::Owned(label);
        }
        let word = row.word.as_str();
        if row.source == Source::EnglishDictionary && row.fixed_position == 0 {
            return Cow::Borrowed(self.english_label(word, &self.view.editing_text));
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
                return Cow::Owned(format!("{} {}", han, &word[han.len()..]));
            }
        }
        Cow::Borrowed(word)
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
        if Some(index) == self.correction {
            // A normal select commits the dictionary prefix. Cancel only
            // the single unmatched keystroke that we marked as corrected.
            let result = self.engine.select(index);
            if result.commit.as_deref() == Some(row.word.as_str()) {
                self.engine.command(Command::Cancel);
            }
            return Ok(result);
        }
        let mut result = if finish {
            self.engine.finish(index)
        } else {
            self.engine.select(index)
        };
        if result.commit.as_deref() == Some(row.word.as_str()) {
            result.commit = Some(
                self.expansion(index)
                    .unwrap_or_else(|| self.label(index).into_owned()),
            );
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
        self.expanded = false;
        self.reading = false;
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
    // The language model can promote a dictionary row for this context only.
    // Space must not turn that automatic move into a global frequency vote.
    // Numeric, mouse and replacement choices still use the configured policy.
    fn confirm(&mut self, index: usize) -> Result<KeyResult> {
        if !self.opt.learning
            || index == 0
            || self.lead != index
            || self.view.candidates[index].source != Source::Database
            || self.view.candidates[0].source != Source::Database
            || self.ranker.context.is_empty()
        {
            return self.pick(index, false);
        }
        let saved = self.engine.frequency_adjustment();
        self.engine
            .set_frequency_adjustment(msime_engine::FrequencyAdjustmentOptions {
                mode: msime_engine::FrequencyAdjustmentMode::Disabled,
                ..saved
            })
            .map_err(|e| e.code().value() as i32)?;
        let result = self.pick(index, false);
        self.engine
            .set_frequency_adjustment(saved)
            .map_err(|e| e.code().value() as i32)?;
        result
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
            // Stay in the native sentence editor. Moving the raw caret here
            // would discard the current conversion and its selected spans.
            HOME | END if converting => {
                let here = self.view.conversion_focus.0;
                let end = self.view.conversion.chars().count();
                let target = if key == HOME {
                    0
                } else {
                    end.saturating_sub(1)
                };
                let command = if target < here {
                    Command::ConversionLeft
                } else {
                    Command::ConversionRight
                };
                for _ in 0..here.abs_diff(target) {
                    let result = self.engine.command(command);
                    if !result.handled || result.commit.is_some() {
                        return Ok(result);
                    }
                }
                return Ok(KeyResult::handled());
            }
            ERASE_SYLLABLE | SYLLABLE_LEFT | SYLLABLE_RIGHT
                if active && !converting && self.view.local_mode == LocalInputMode::None =>
            {
                let cuts = self.engine.segment_raw_boundaries();
                let cursor = self.view.caret_position;
                let next = if key != SYLLABLE_RIGHT {
                    cuts.into_iter().rev().find(|p| *p < cursor).unwrap_or(0)
                } else {
                    cuts.into_iter()
                        .find(|p| *p > cursor)
                        .unwrap_or(self.view.editing_text.len())
                };
                if key == ERASE_SYLLABLE {
                    // MSIME owns both the cuts and the caret. Publish one page after the edit.
                    for _ in next..cursor {
                        let result = self.engine.command(Command::Backspace);
                        if !result.handled || result.commit.is_some() {
                            return Ok(result);
                        }
                    }
                } else {
                    self.engine.set_caret(Some(next));
                }
                return Ok(KeyResult::handled());
            }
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
        if key == REPLACE {
            // Validate before MSIME selects (and learns) a partial prefix.
            if !self.view.candidate_answers_key[selected]
                || converting
                || self.view.prediction
                || self.view.local_mode != LocalInputMode::None
            {
                return Err(STALE);
            }
            return self.pick(selected, false);
        }
        if key == PICK {
            return self.pick(selected, false);
        }
        if active && key == 32 && !literal && count > 0 {
            return self.confirm(selected);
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
            if (b'1'..=b'9').contains(&ch) && u32::from(ch - b'0') <= self.page_size() {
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
        p.size = self.page_size();
        p.raw.clone_from(&v.editing_text);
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
        let visible = self.count().saturating_sub(start).min(p.size as usize);
        p.has_next = start + visible < self.count();
        p.words.resize_with(visible, String::new);
        for (slot, text) in p.words.iter_mut().enumerate() {
            let index = self.native(start + slot);
            p.actions[slot] = self.actions(index);
            match self.label(index) {
                Cow::Borrowed(s) => s.clone_into(text),
                Cow::Owned(s) => *text = s,
            }
        }
        if !v.conversion.is_empty() {
            p.display = self.sentence().to_owned();
            p.caret = byte_at(&p.display, v.conversion_focus.0);
            p.focus_end = byte_at(&p.display, v.conversion_focus.1);
        } else {
            let end = v.caret_position >= p.raw.len();
            let segmented =
                self.opt.split && v.local_mode == LocalInputMode::None && !v.caret_edit_suffix;
            p.display.clone_from(
                if end && (segmented || v.local_mode != LocalInputMode::None || v.caret_edit_suffix)
                {
                    &v.preedit
                } else {
                    &p.raw
                },
            );
            if end && let Some(row) = v.candidates.get(self.native(start + p.selected as usize)) {
                if Some(self.native(start + p.selected as usize)) == self.correction {
                    p.display = format!("{} → {}", p.raw, row.canonical_pinyin.as_str());
                } else if !row.corrected_from.is_empty() {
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
            if self.reading
                && end
                && let Some(row) = v.candidates.get(self.native(start + p.selected as usize))
            {
                let text = if row.canonical_pinyin.is_empty() {
                    row.pinyin.as_str()
                } else {
                    row.canonical_pinyin.as_str()
                };
                // Explicit lookup only. An absent gloss database must not
                // change the selected row, its original text, or the commit.
                let word = &p.words[p.selected as usize];
                let gloss = msime_engine::host::candidate_glosses(
                    &self.resources,
                    &[(word.clone(), row.source as u8)],
                )
                .ok()
                .and_then(|mut g| g.pop())
                .unwrap_or_default();
                let mut parts = vec![word.as_str()];
                if !text.is_empty() && text != word {
                    parts.push(text);
                }
                if !gloss.is_empty() {
                    parts.push(gloss.as_str());
                }
                let info: String = parts
                    .join(" · ")
                    .chars()
                    .filter(|c| !c.is_control())
                    .take(72)
                    .collect();
                p.display.push_str(" 〔");
                p.display.push_str(&info);
                p.display.push('〕');
            }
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

fn expand(text: &str, t: &msime_engine::LocalDateTime) -> String {
    let day = [
        "星期日",
        "星期一",
        "星期二",
        "星期三",
        "星期四",
        "星期五",
        "星期六",
    ][t.weekday as usize % 7];
    text.replace(
        "{{date}}",
        &format!("{:04}-{:02}-{:02}", t.year, t.month, t.day),
    )
    .replace("{{time}}", &format!("{:02}:{:02}", t.hour, t.minute))
    .replace("{{weekday}}", day)
    .replace("{{year}}", &t.year.to_string())
    .replace("{{month}}", &format!("{:02}", t.month))
    .replace("{{day}}", &format!("{:02}", t.day))
    .replace("{{nl}}", "\n")
}
pub struct Session {
    scene: String,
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
            scene: String::new(),
            rt,
            active: None,
            parked_punctuation: None,
            history: String::new(),
            preceding: None,
            private: false,
            page: Page::default(),
        }
    }
    pub fn set_scene(&mut self, name: &str) {
        if self.scene != name {
            self.clear();
            self.active = None;
            self.parked_punctuation = None;
            self.scene = name.into();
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
            a.ranker.reset();
            a.engine.set_rescoring_context("");
            a.refresh();
            if a.view.editing_text.is_empty() {
                self.active = Some(a);
            }
        }
    }
    // Only the two live frontends use this entry. Dictionary warmup, replay and
    // rebuilding a composition for reselection must stay silent.
    pub fn live_key(
        &mut self,
        key: u32,
        shift: bool,
        token: u64,
        row: u32,
    ) -> Result<(KeyResult, u32)> {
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
        let r = &result.0;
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
    pub fn key(&mut self, key: u32, shift: bool, token: u64, row: u32) -> Result<(KeyResult, u32)> {
        if matches!(key, PREV | NEXT) && token != 0 && token != self.page.token {
            return Err(STALE);
        }
        let key = if key == COMMIT_RAW { ENTER } else { key };
        let pointed = matches!(key, PICK..=LAST | REPLACE);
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
            let mut opt = self.rt.for_scene(&self.scene);
            if self.private {
                opt.personal = false;
                opt.learning = false;
                opt.context = false;
                opt.predict = false;
                opt.vocabulary = Options::default().vocabulary;
                opt.packs.clear();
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
            a.clock.take();
            let before = self.preceding.take();
            a.ranker.context.clear();
            if a.opt.neural && !self.private {
                a.ranker
                    .context
                    .push_str(before.as_deref().unwrap_or(&self.history));
            }
            if a.opt.scheme != "quanpin" {
                a.engine.set_rescoring_context(&a.ranker.context);
            }
        }
        let p = &mut self.page;
        if a.revision != a.engine.candidate_revision() {
            return Err(STALE);
        }
        let len = p.words.len() as u32;

        // The previous page owns the selected row. Preserve its script even if
        // dispatch closes the tool or starts a new composition.
        let convert = a.opt.traditional && p.converts_script();
        let mut result = KeyResult::handled();
        if key == CARET {
            if token != p.token
                || p.raw.is_empty()
                || row as usize > p.raw.len()
                || !p.raw.is_ascii()
                || p.tool != 0
                || !a.view.conversion.is_empty()
            {
                return Err(STALE);
            }
            a.engine.set_caret(Some(row as usize));
            a.refresh();
            p.offset = 0;
            p.selected = 0;
        } else if len > 0 && key == EXPAND {
            let anchor = p.offset + p.selected;
            if !a.expanded && a.engine.expand_initial_candidates() {
                a.refresh();
            }
            a.expanded = !a.expanded;
            let size = a.page_size();
            let index = anchor.min(a.count().saturating_sub(1) as u32);
            p.offset = index / size * size;
            p.selected = index % size;
        } else if len > 0 && key == READING {
            a.reading = !a.reading;
        } else if len > 0 && matches!(key, UP | DOWN | PREV | NEXT) {
            // Only widen a lazy initial-letter query when crossing its first page.
            let forward = key == NEXT || (key == DOWN && p.selected + 1 == len);
            if forward && p.offset == 0 && a.engine.expand_initial_candidates() {
                a.refresh();
            }
            let last = a.count().saturating_sub(1) as u32;
            let current = p.offset + p.selected;
            let target = match key {
                UP => current.saturating_sub(1),
                DOWN => (current + 1).min(last),
                PREV if p.offset > 0 => p.offset - p.size,
                NEXT if p.offset + p.size <= last => p.offset + p.size,
                _ => current,
            };
            p.offset = target / p.size * p.size;
            p.selected = target % p.size;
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
        if convert && let Some(text) = &mut result.commit {
            if matches!(key, FIRST | LAST) {
                // Convert the whole phrase before taking its first or last character.
                let edge = if key == FIRST {
                    CandidateEdge::FirstHan
                } else {
                    CandidateEdge::LastHan
                };
                let shown = edge.character(&p.words[row as usize]);
                if !shown.is_empty() {
                    *text = shown.to_string();
                }
            } else {
                crate::script::convert(text);
            }
        }
        a.render(p);
        if a.opt.traditional && p.converts_script() {
            p.render_traditional();
        }
        let code = result
            .diagnostic_code()
            .map_or(if fallback { 0x10000 } else { 0 }, |v| u32::from(v.value()));
        Ok((result, code))
    }
}

#[test]
fn feedback_distinguishes_presses_from_candidate_actions() {
    use inkflow_sound::Event;
    for composing in [true, false] {
        for ch in b"aZ.0'" {
            assert_eq!(press_event(u32::from(*ch), composing), Some(Event::Typing));
        }
        for key in [BACK, DELETE, ERASE_SYLLABLE] {
            assert_eq!(press_event(key, composing), Some(Event::Delete));
        }
        for key in [PICK, PREV, NEXT, ESC, LEFT, UP, DOWN] {
            assert_eq!(press_event(key, composing), None);
        }
    }
    assert_eq!(press_event(ENTER, false), Some(Event::Enter));
    assert_eq!(press_event(ENTER, true), None);
    assert_eq!(press_event(COMMIT_RAW, true), None);
    for key in [32, 49, 57] {
        assert_eq!(press_event(key, false), Some(Event::Typing));
        assert_eq!(press_event(key, true), None);
    }
}

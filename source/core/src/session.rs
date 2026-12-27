//! All candidate indices, including inserted rows, belong to a specific presentation revision.
use crate::{
    config::{Options, Runtime},
    ms::{self, Action, Effect, Engine, Result, Row, View},
};
use serde_json::{Value, json};
use std::rc::Rc;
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

fn han(s: &str) -> bool {
    !s.is_empty()
        && s.chars()
            .all(|c| matches!(c,'\u{3400}'..='\u{9fff}'|'\u{20000}'..='\u{323af}'))
}
fn byte_at(text: &str, index: u32) -> usize {
    text.char_indices()
        .nth(index as usize)
        .map(|(i, _)| i)
        .unwrap_or(text.len())
}
fn consumed() -> Effect {
    Effect {
        handled: true,
        ..Default::default()
    }
}

/// Secondary queries only read the current dictionary, with learning and context off.
/// Cache incremental prefixes; replay only after a discontinuity, never raw client text.
struct Probe {
    cfg: Value,
    engine: Option<Engine>,
    keys: String,
}
impl Probe {
    fn new(cfg: &Value, correct: bool) -> Self {
        let mut opts = cfg.clone();
        opts["learning"] = json!(false);
        opts["personal_context"] = json!(false);
        opts["frequency"] = json!({"mode":"disabled"});
        if correct {
            opts["autocorrect"] = json!(["transposition", "neighbor"])
        }
        Self {
            cfg: opts,
            engine: None,
            keys: String::new(),
        }
    }
    fn reset(&mut self) {
        self.keys.clear();
        if self.engine.as_mut().is_some_and(|e| e.reset().is_err()) {
            self.engine = None
        }
    }
    fn lookup(&mut self, keys: &str, n: u32) -> Result<Vec<Row>> {
        if !keys.starts_with(&self.keys) {
            self.reset()
        }
        if self.engine.is_none() {
            self.engine = Some(Engine::new(&self.cfg)?)
        }
        let e = self.engine.as_mut().ok_or(2)?;
        for b in keys.bytes().skip(self.keys.len()) {
            let r = e.send(Action::Char(b, false))?;
            if !r.handled || !r.text.is_empty() {
                self.reset();
                return Ok(vec![]);
            }
            self.keys.push(b as char);
        }
        let v = e.view()?;
        (0..n.min(v.total)).map(|i| e.row(v.rev, i)).collect()
    }
}

struct Active {
    opt: Options,
    primary: Engine,
    correction: Probe,
    segment: Probe,
    prefixes: Vec<(String, String)>,
    extra: Option<Row>,
    state: View,
    edited: Option<String>,
}
impl Active {
    fn new(opt: Options, rt: &Runtime) -> Result<Self> {
        let cfg = opt.config(rt.paths(opt.learning)?);
        let primary = Engine::new(&cfg)?;
        let state = primary.view()?;
        Ok(Self {
            opt,
            primary,
            state,
            edited: None,
            correction: Probe::new(&cfg, true),
            segment: Probe::new(&cfg, false),
            prefixes: vec![],
            extra: None,
        })
    }
    fn forget(&mut self) {
        self.extra = None;
        self.prefixes.clear();
        self.correction.reset();
        self.segment.reset();
    }
    // A decoded sentence can disagree with a strong dictionary prefix. Require two
    // different splits to agree before promoting a replacement. Keep the original.
    fn consensus(&mut self, top: &Row) -> Option<Row> {
        let n = top.word.chars().count();
        if !(6..=12).contains(&n) || self.state.total < 2 || top.flags & ms::SENTENCE == 0 {
            return None;
        }
        let phrase = self.primary.row(self.state.rev, 1).ok()?;
        let len = phrase.word.chars().count();
        if !(3..=n - 2).contains(&len)
            || phrase.source > 1
            || phrase.flags & ms::FUZZY != 0
            || top.word.starts_with(&phrase.word)
        {
            return None;
        }
        let wide = self.prefixes.iter().rev().find(|(_, s)| s == &phrase.word)?;
        let short = self
            .prefixes
            .iter()
            .find(|(_, s)| s.chars().count() + 2 <= len && phrase.word.starts_with(s))?;
        let mut join = |(keys, prefix): &(String, String)| -> Option<String> {
            if top
                .code
                .split('\'')
                .take(prefix.chars().count())
                .collect::<String>()
                != *keys
            {
                return None;
            }
            let rest = self.state.raw.strip_prefix(keys)?;
            let tail = self.segment.lookup(rest, 1).ok()?.pop()?;
            if tail.flags & (ms::ANSWERS | ms::FUZZY) != ms::ANSWERS
                || tail.code.replace('\'', "") != rest
                || !han(&tail.word)
            {
                return None;
            }
            let word = format!("{prefix}{}", tail.word);
            (word.chars().count() == n).then_some(word)
        };
        let word = join(wide)?;
        (join(short)? == word).then_some(Row {
            word,
            flags: ms::SENTENCE,
            ..Default::default()
        })
    }
    fn refresh(&mut self) -> Result<()> {
        self.state = self.primary.view()?;
        if self.state.conversion.is_empty() {
            self.edited = None
        }
        self.extra = None;
        if self.state.raw.is_empty() {
            self.forget();
            return Ok(());
        }
        if self.opt.scheme != "quanpin"
            || self.state.mode != 0
            || !self.state.conversion.is_empty()
            || self.state.caret as usize != self.state.raw.len()
            || self.state.raw.len() > 48
            || !self.state.raw.bytes().all(|b| b.is_ascii_alphabetic())
        {
            return Ok(());
        }
        let raw = &self.state.raw;
        let first = if self.state.total > 0 {
            self.primary.row(self.state.rev, 0)?
        } else {
            Row::default()
        };
        self.prefixes
            .retain(|(k, _)| raw.starts_with(k) && raw.len() > k.len());
        let complete = first.flags & ms::ANSWERS != 0;
        // A full answer, including accepted abbreviations, always outranks a guessed typo.
        if complete {
            if self.opt.correct && first.flags & ms::FUZZY == 0 {
                self.extra = self.consensus(&first);
            }
            let raw = &self.state.raw;
            if (self.opt.mixed || self.opt.correct)
                && raw.len() >= 2
                && han(&first.word)
                && first.code.replace('\'', "") == *raw
                && first.flags & ms::FUZZY == 0
            {
                self.prefixes.push((raw.clone(), first.word));
            }
            return Ok(());
        }
        if self.opt.mixed {
            // Bound lookups even on long input. Require an exact English dictionary hit.
            for (prefix, cn) in self
                .prefixes
                .iter()
                .rev()
                .filter(|(k, _)| (4..=20).contains(&(raw.len() - k.len())))
                .take(3)
            {
                let suffix = &raw[prefix.len()..];
                let lower = suffix.to_ascii_lowercase();
                if let Some(row) = self
                    .segment
                    .lookup(&lower, 3)
                    .unwrap_or_default()
                    .into_iter()
                    .find(|r| r.source == ms::ENGLISH && r.word.eq_ignore_ascii_case(suffix))
                {
                    let word = if suffix == lower {
                        row.word.as_str()
                    } else {
                        suffix
                    };
                    self.extra = Some(Row {
                        word: format!("{cn} {word}"),
                        ..Default::default()
                    });
                    return Ok(());
                }
            }
        }
        if self.opt.correct
            && (4..=24).contains(&raw.len())
            && raw.bytes().all(|b| b.is_ascii_lowercase())
            && let Some(r) = self
                .correction
                .lookup(raw, 1)
                .unwrap_or_default()
                .into_iter()
                .next()
            && r.source <= 1
            && r.flags & ms::ANSWERS != 0
            && !r.corrected.is_empty()
            && han(&r.word)
        {
            self.extra = Some(r)
        }
        Ok(())
    }
    fn count(&self) -> u32 {
        self.state.total + u32::from(self.extra.is_some())
    }
    fn pick(&mut self, index: u32, finish: bool) -> Result<Effect> {
        if index >= self.count() {
            return Err(5);
        }
        if let Some(extra) = &self.extra
            && index == 0
        {
            let word = extra.word.clone();
            // Never train the unmatched native row at index 0 for a synthetic candidate.
            self.primary.reset()?;
            return Ok(Effect {
                handled: true,
                text: word,
                ..Default::default()
            });
        }
        let native = index - u32::from(self.extra.is_some());
        let rev = self.state.rev;
        if !self.state.conversion.is_empty() {
            // The engine re-decodes unpinned neighbors. Keep all untouched characters as shown.
            let row = self.primary.row(rev, native)?;
            let text = self.sentence();
            let from = byte_at(text, self.state.start);
            let to = byte_at(text, self.state.start + row.word.chars().count() as u32);
            let mut next = text.to_owned();
            next.replace_range(from..to, &row.word);
            let effect = self.primary.send(Action::Pick(rev, native))?;
            if effect.handled {
                self.edited = Some(next)
            }
            return Ok(effect);
        }
        self.primary.send(if finish {
            Action::Finish(rev, native)
        } else {
            Action::Pick(rev, native)
        })
    }
    fn sentence(&self) -> &str {
        self.edited.as_deref().unwrap_or(&self.state.conversion)
    }
    fn commit_edit(&mut self) -> Result<Effect> {
        if self.sentence() == self.state.conversion {
            self.primary.send(Action::Command(ms::COMMIT))
        } else {
            // Never train the engine on a re-decoded sentence different from what was accepted.
            let text = self.sentence().to_owned();
            self.primary.reset()?;
            Ok(Effect {
                handled: true,
                text,
                ..Default::default()
            })
        }
    }
    fn dispatch(&mut self, key: u32, shift: bool, selected: u32) -> Result<Effect> {
        let active = !self.state.raw.is_empty();
        let converting = !self.state.conversion.is_empty();
        let ch = u8::try_from(key).unwrap_or(0);
        let spell = ch > 0
            && (self.state.symbols.as_bytes().contains(&ch)
                || (ch == 39 && self.state.flags & ms::SEPARATOR != 0));
        if converting && (key == ENTER || (key == 32 && self.count() == 0)) {
            return self.commit_edit();
        }
        if converting && ch.is_ascii_alphabetic() {
            let mut r = self.commit_edit()?;
            let next = self.primary.send(Action::Char(ch, shift))?;
            r.text.push_str(&next.text);
            r.handled = next.handled;
            return Ok(r);
        }
        if matches!(key, EDIT_LEFT | EDIT_RIGHT)
            && let Some(extra) = &self.extra
        {
            // Only re-ranked sentences have the native one-character-per-syllable mapping.
            if extra.flags & ms::SENTENCE == 0 {
                return Ok(consumed());
            }
            self.edited = Some(extra.word.clone());
        }
        if key == PICK {
            return self.pick(selected, false);
        }
        if active && key == 32 && !spell && self.count() != 0 {
            return self.pick(selected, false);
        }
        if ch.is_ascii_digit() && active && !spell {
            let r = self.primary.send(Action::Char(ch, false))?;
            self.state.rev = r.rev;
            if !r.handled
                && r.text.is_empty()
                && ch > b'0'
                && u32::from(ch - b'0') <= self.opt.count
                && self.state.flags & ms::PREDICTION == 0
            {
                let index = selected / self.opt.count * self.opt.count + u32::from(ch - b'1');
                if index < self.count() {
                    return self.pick(index, false);
                }
            }
            return Ok(r);
        }
        if ch.is_ascii_alphabetic() || spell {
            return self.primary.send(Action::Char(ch, shift));
        }
        if ch.is_ascii_punctuation() {
            let mut before = Effect::default();
            if converting {
                before = self.commit_edit()?
            } else if active && self.count() != 0 && (selected != 0 || self.extra.is_some()) {
                before = self.pick(selected, true)?;
            }
            let mut r = self.primary.send(Action::Punct(ch))?;
            r.text.insert_str(0, &before.text);
            r.diagnostic = r.diagnostic.max(before.diagnostic);
            return Ok(r);
        }
        if !active {
            return Ok(Effect::default());
        }
        let command = match key {
            LEFT if converting => ms::CONVERT_LEFT,
            RIGHT if converting => ms::CONVERT_RIGHT,
            EDIT_LEFT => ms::CONVERT_LEFT,
            EDIT_RIGHT => ms::CONVERT_RIGHT,
            LEFT => ms::LEFT,
            RIGHT => ms::RIGHT,
            HOME => ms::HOME,
            END => ms::END,
            BACK => ms::BACK,
            DELETE => ms::DELETE,
            ESC => ms::CANCEL,
            ENTER if shift => ms::RAW_NO_LEARN,
            ENTER | 32 => ms::COMMIT,
            _ => return Ok(Effect::default()),
        };
        self.primary.send(Action::Command(command))
    }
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
    pub token: u64,
}
pub struct Session {
    rt: Rc<Runtime>,
    active: Option<Active>,
    pub page: Page,
}
impl Session {
    pub fn new(rt: Rc<Runtime>) -> Self {
        Self {
            rt,
            active: None,
            page: Page::default(),
        }
    }
    pub fn clear(&mut self) {
        if let Some(a) = self.active.as_mut() {
            a.forget();
            if a.primary.reset().and_then(|_| a.refresh()).is_err() {
                self.active = None
            }
        }
        self.page = Page {
            token: self.page.token.wrapping_add(1),
            ..Default::default()
        };
    }
    pub fn key(&mut self, key: u32, shift: bool, token: u64, row: u32) -> Result<Effect> {
        if key == PICK && (token != self.page.token || row as usize >= self.page.words.len()) {
            return Err(5);
        }
        let mut fallback = false;
        if self.page.raw.is_empty() {
            let opt = self.rt.options();
            if self.active.as_ref().is_none_or(|a| a.opt != opt) {
                self.active = Some(match Active::new(opt.clone(), &self.rt) {
                    Ok(engine) => engine,
                    Err(_) if opt.learning => {
                        // A broken or read-only profile must not disable ordinary input.
                        fallback = true;
                        Active::new(
                            Options {
                                learning: false,
                                context: false,
                                ..opt
                            },
                            &self.rt,
                        )?
                    }
                    Err(err) => return Err(err),
                });
            }
        }
        let a = self.active.as_mut().ok_or(2)?;
        let p = &mut self.page;
        let len = p.words.len() as u32;
        let key = match key {
            45 if len > 0 && !a.state.symbols.contains('-') => PREV,
            61 if len > 0 && !a.state.symbols.contains('=') => NEXT,
            k => k,
        };
        let count = a.opt.count;
        let mut result = consumed();
        if len != 0 && matches!(key, UP | DOWN) {
            p.selected = (p.selected + if key == UP { len - 1 } else { 1 }) % len;
        } else if len != 0 && matches!(key, PREV | NEXT) {
            if key == NEXT && p.offset == 0 {
                a.primary.expand()?;
                a.state = a.primary.view()?
            }
            if key == NEXT && p.offset + count < a.count() {
                p.offset += count
            }
            if key == PREV {
                p.offset = p.offset.saturating_sub(count)
            }
            p.selected = 0;
        } else {
            result = a.dispatch(
                key,
                shift,
                p.offset + if key == PICK { row } else { p.selected },
            )?;
            a.refresh()?;
            p.offset = 0;
            p.selected = 0;
        }
        if fallback && result.diagnostic == 0 {
            result.diagnostic = 0x10000; // INK_PROFILE_UNAVAILABLE
        }
        let v = &a.state;
        p.token = p.token.wrapping_add(1);
        p.size = count;
        p.raw.clone_from(&v.raw);
        p.words.clear();
        for i in p.offset..a.count().min(p.offset + count) {
            if let Some(extra) = &a.extra
                && i == 0
            {
                p.words.push(extra.word.clone())
            } else {
                p.words
                    .push(a.primary.row(v.rev, i - u32::from(a.extra.is_some()))?.word)
            }
        }
        if !v.conversion.is_empty() {
            p.display = a.sentence().to_owned();
            p.caret = byte_at(&p.display, v.start);
            p.focus_end = byte_at(&p.display, v.end);
        } else {
            let at_end = v.caret as usize == v.raw.len();
            p.display.clone_from(if at_end { &v.shown } else { &v.raw });
            if let Some(extra) = &a.extra
                && !extra.corrected.is_empty()
                && p.selected == 0
                && p.offset == 0
            {
                p.display = format!("{} → {}", v.raw, extra.code);
            }
            p.caret = if at_end {
                p.display.len()
            } else {
                (v.caret as usize).min(p.display.len())
            };
            p.focus_end = p.caret;
        }
        Ok(result)
    }
}

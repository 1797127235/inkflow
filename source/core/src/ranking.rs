//! Apply MSIME's keyboard LM once to the final competing full readings.
//! Only immutable weights are shared. The prefix cache belongs to one input context.
use crate::config::Options;
use chinese_ime_lm::{Reranker, SentenceModel};
use msime_engine::{CandidateSource as Source, SessionSnapshot as Snapshot};
use std::{cell::OnceCell, io::Read, path::Path, rc::Rc, sync::Arc};

pub(crate) type Model = Rc<OnceCell<Option<Arc<SentenceModel>>>>;
pub(crate) struct Ranker {
    shared: Model,
    scorer: Option<Reranker>,
    pub context: String,
}

impl Ranker {
    pub fn new(shared: Model) -> Self {
        Self {
            shared,
            scorer: None,
            context: String::new(),
        }
    }
    pub fn reset(&mut self) {
        self.context.clear();
        self.scorer = None;
    }
    pub fn choose(&mut self, s: &Snapshot, resources: &str, opt: &Options) -> usize {
        let Some(first) = s.candidates.first() else {
            return 0;
        };
        if (opt.inline && opt.vocabulary.contains_key(&s.editing_text))
            || first.canonical_pinyin.is_empty()
            || !s.candidate_answers_key[0]
            || first.fuzzy
            || !first.corrected_from.is_empty()
        {
            return 0;
        }
        if opt.scheme != "quanpin" {
            if first.source != Source::Generated || !first.sentence_association {
                return 0;
            }
            return s
                .candidates
                .iter()
                .enumerate()
                .position(|(i, c)| {
                    c.source == Source::NeuralKeyboard
                        && s.candidate_answers_key[i]
                        && c.canonical_pinyin == first.canonical_pinyin
                        && c.corrected_from.is_empty()
                })
                .unwrap_or(0);
        }
        let dictionary = first.source == Source::Database;
        let len = first.word.as_str().chars().count();
        if dictionary {
            if self.context.is_empty() || len < 2 || first.pinyin != first.canonical_pinyin {
                return 0;
            }
        } else if first.source != Source::Generated || !first.sentence_association || len < 3 {
            return 0;
        }
        let mut rows = Vec::new();
        let mut words = Vec::new();
        for (i, c) in s.candidates.iter().enumerate().take(16) {
            if c.source == first.source
                && s.candidate_answers_key[i]
                && c.corrected_from.is_empty()
                && !c.fuzzy
                && c.canonical_pinyin == first.canonical_pinyin
                && c.word.as_str().chars().count() == len
            {
                rows.push(i);
                words.push(c.word.as_str());
            }
        }
        // A repeated reading is often a deliberate second pick for frequency
        // learning. Keep the same numeric slots instead of moving the last pick.
        if rows.len() < 2 || (dictionary && words.iter().any(|w| self.context.ends_with(w))) {
            return 0;
        }
        if self.scorer.is_none() {
            let model = self.shared.get_or_init(|| {
                const MAX_BYTES: u64 = 64 * 1024 * 1024;
                let path = Path::new(resources).join(msime_engine::assets::NEURAL_MODEL_KEYBOARD);
                let meta = path.symlink_metadata().ok()?;
                if !meta.is_file() || meta.len() > MAX_BYTES {
                    return None;
                }
                let mut data = Vec::with_capacity(meta.len() as usize);
                std::fs::File::open(path)
                    .ok()?
                    .take(MAX_BYTES + 1)
                    .read_to_end(&mut data)
                    .ok()?;
                if data.len() as u64 > MAX_BYTES {
                    return None;
                }
                SentenceModel::load(&data).ok().map(Arc::new)
            });
            let Some(model) = model else { return 0 };
            self.scorer = Some(Reranker::new(model.clone()));
        }
        let scores = self
            .scorer
            .as_mut()
            .unwrap()
            .log_probabilities(&self.context, &words);
        let mut best = 0;
        for i in 1..scores.len() {
            if scores[i] > scores[best] {
                best = i;
            }
        }
        // Keep the native tie-breaker for near ties. Replacing a full
        // dictionary hit needs stronger evidence than choosing a sentence.
        let margin = if dictionary { 0.25 } else { 0.05 };
        if scores[best] > scores[0] + margin {
            rows[best]
        } else {
            0
        }
    }
}

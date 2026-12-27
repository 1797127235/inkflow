//! Apply MSIME's keyboard LM once to the final competing full readings.
//! Only immutable weights are shared. The prefix cache belongs to one input context.
use crate::config::Options;
use chinese_ime_lm::{Reranker, SentenceModel};
use msime_engine::{CandidateSource as Source, SessionSnapshot as Snapshot};
use std::{cell::OnceCell, io::Read, path::Path, rc::Rc, sync::Arc};

// Two complete readings may differ only by the position of a syllable
// boundary. Do not let a prefix, abbreviation or explicit separator compete.
fn spells(key: &str, reading: &str) -> bool {
    reading.bytes().filter(|&c| c != b'\'').eq(key.bytes())
}

// A degree complement can break a near tie between native homophones.
// The host never substitutes characters or constructs a new sentence.
fn degree_complement(word: &str) -> bool {
    word.match_indices('得').any(|(at, _)| {
        let left = &word[..at];
        let right = &word[at + '得'.len_utf8()..];
        left.ends_with([
            '说', '讲', '跑', '走', '跳', '写', '画', '唱', '演', '打', '做', '学', '睡', '吃',
            '玩', '笑', '读', '开', '拍', '过',
        ]) && [
            "很", "太", "真", "多", "不错", "非常", "特别", "挺", "这么", "那么", "比较",
        ]
        .iter()
        .any(|s| right.starts_with(s))
    })
}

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
        let allow_other_cuts =
            !dictionary && len >= 4 && spells(&s.editing_text, first.canonical_pinyin.as_str());
        let mut rows = Vec::new();
        let mut words = Vec::new();
        for (i, c) in s.candidates.iter().enumerate().take(16) {
            if c.source == first.source
                && s.candidate_answers_key[i]
                && c.corrected_from.is_empty()
                && !c.fuzzy
                && (c.canonical_pinyin == first.canonical_pinyin
                    || (allow_other_cuts && spells(&s.editing_text, c.canonical_pinyin.as_str())))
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
        // MSIME returns lattice evidence in milli-nats, unlike raw word
        // frequencies. Mix it only for equal-length generated sentences.
        let score = |i: usize| {
            if dictionary {
                return scores[i];
            }
            let static_mean = s.candidates[rows[i]]
                .static_evidence()
                .map_or(0., |e| e.log_prob_milli_nats as f32 / (1000. * len as f32));
            let grammar = if degree_complement(words[i]) {
                0.12
            } else {
                0.
            };
            scores[i] + 0.2 * static_mean + grammar
        };
        let mut best = 0;
        let mut high = score(0) + if dictionary { 0.25 } else { 0.0 };
        for i in 1..rows.len() {
            let candidate = score(i);
            if candidate > high {
                high = candidate;
                best = i;
            }
        }
        rows[best]
    }
}

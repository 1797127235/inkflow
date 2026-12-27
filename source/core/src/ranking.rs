//! Apply MSIME's keyboard LM once to the final competing full readings.
//! Only immutable weights are shared. The prefix cache belongs to one input context.
use crate::config::Options;
use chinese_ime_lm::{Reranker, SentenceModel};
use msime_engine::ordering::{OrderRow, ScoredOrderRows, rerank_context, rerank_pick};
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

// This is the internal ordering API used by msime-input-runtime. Keep the
// adapter here and return an engine index, never a position in the subset.
fn sentence_pick(scorer: &mut Reranker, context: &str, s: &Snapshot, rows: &[usize]) -> usize {
    let (candidates, evidence): (Vec<_>, Vec<_>) = rows
        .iter()
        .map(|&i| {
            let c = &s.candidates[i];
            let row = OrderRow {
                text: c.word.as_str(),
                source: c.source as u8,
                answers_key: s.candidate_answers_key[i],
                corrected: !c.corrected_from.is_empty(),
            };
            let evidence = c.static_evidence().map(|mut e| {
                // MSIME averages both inputs equally. Preserve InkFlow's 1:5
                // lattice-to-LM ratio and 0.12 per-character complement bonus.
                e.log_prob_milli_nats /= 5;
                if degree_complement(row.text) {
                    e.log_prob_milli_nats += 120 * e.characters as i64;
                }
                e
            });
            (row, evidence)
        })
        .unzip();
    rerank_pick(
        scorer,
        context,
        s.scheme as u8,
        s.answered_by_pinyin_fallback,
        &ScoredOrderRows::new(&candidates, &evidence),
    )
    .map_or(0, |i| rows[i])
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
            || s.candidate_answers_key.len() != s.candidates.len()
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
            }
        }
        if rows.len() < 2 {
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
        let scorer = self.scorer.as_mut().unwrap();
        if !dictionary {
            return sentence_pick(scorer, &self.context, s, &rows);
        }

        // MSIME protects dictionary hits. InkFlow also disambiguates exact
        // homophones with preceding text, unless the user is repeating a pick.
        let words: Vec<_> = rows
            .iter()
            .map(|&i| s.candidates[i].word.as_str())
            .collect();
        if words.iter().any(|w| self.context.ends_with(w)) {
            return 0;
        }
        let context = rerank_context(&self.context, scorer.model().context_length(), len);
        let scores = scorer.log_probabilities(context, &words);
        let mut best = 0;
        let mut high = scores[0] + 0.25;
        for i in 1..rows.len() {
            if scores[i] > high {
                high = scores[i];
                best = rows[i];
            }
        }
        best
    }
}

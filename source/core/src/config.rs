use crate::ms::{self, Result};
use serde_json::{Value, json};
use std::{cell::OnceCell, path::PathBuf};

#[derive(Debug, PartialEq, Clone)]
pub struct Options {
    pub scheme: String,
    pub count: u32,
    pub chinese: bool,
    pub fuzzy: bool,
    pub nasal: bool,
    pub nl: bool,
    pub correct: bool,
    pub mixed: bool,
    pub learning: bool,
    pub context: bool,
}
impl Default for Options {
    fn default() -> Self {
        Self {
            scheme: "quanpin".into(),
            count: 5,
            chinese: true,
            fuzzy: false,
            nasal: false,
            nl: false,
            correct: true,
            mixed: true,
            learning: false,
            context: false,
        }
    }
}
impl Options {
    pub fn parse(input: &str, preview: bool) -> Self {
        let mut o = Self::default();
        for line in input.lines() {
            if let Some((name, v)) = line.split_once('=') {
                let yes = v == "1";
                match name {
                    "scheme"
                        if matches!(
                            v,
                            "quanpin"
                                | "xiaohe"
                                | "ziranma"
                                | "microsoft"
                                | "shoudao"
                                | "smart_abc"
                        ) =>
                    {
                        o.scheme = v.to_owned()
                    }
                    "count" if matches!(v, "3" | "4" | "5") => o.count = v.parse().unwrap_or(5),
                    "chinese" => o.chinese = yes,
                    "fuzzy" => o.fuzzy = yes,
                    "nasal" => o.nasal = yes,
                    "nl" => o.nl = yes,
                    "mixed" => o.mixed = yes,
                    "correct" => o.correct = yes,
                    "learning" => o.learning = yes && !preview,
                    "context" => o.context = yes,
                    _ => {}
                }
            }
        }
        o.context &= o.learning;
        o.correct &= o.scheme == "quanpin";
        o
    }
    pub fn config(&self, paths: &Value) -> Value {
        let mut fuzzy = vec![];
        if self.fuzzy {
            fuzzy.extend(["z_zh", "c_ch", "s_sh"])
        }
        if self.nasal {
            fuzzy.extend(["an_ang", "en_eng", "in_ing", "ian_iang", "uan_uang"])
        }
        if self.nl {
            fuzzy.push("n_l")
        }
        let mut v = json!({"version":1,"paths":paths,"enabled_schemes":["quanpin","shuangpin"],
            "scheme":"quanpin","learning":self.learning,"personal_context":self.context,
            "frequency":{"mode":if self.learning{"promote"}else{"disabled"},"trigger_count":2},
            "next_word_prediction":false,"helpcode":{"enabled":false},"first_page_rows":self.count,
            "punctuation":{"chinese":self.chinese,"paired":true,"lock":if self.chinese{"chinese"}else{"ascii"}},
            "fuzzy_pinyin":fuzzy,"autocorrect":[],
            "english":{"mixed_candidates":self.mixed,"minimum_prefix":4,"first_page_count":1,
                       "learn_on_enter":false,"learn_typed_spellings_on_enter":false},
            "local_modes":{"shift_letter_entry":false,"date_time_inline":false,"date_time_menu":false}});
        if self.scheme != "quanpin" {
            v["scheme"] = json!("shuangpin");
            v["shuangpin"] = json!({"profile":self.scheme});
        }
        v
    }
}

/// The platform provides paths. Unlearned and preview sessions never open the personal journal.
pub struct Runtime {
    resources: PathBuf,
    work: PathBuf,
    personal: Option<PathBuf>,
    plain: OnceCell<Value>,
    learned: OnceCell<Value>,
}
impl Runtime {
    pub fn new(resources: PathBuf, work: PathBuf, personal: Option<PathBuf>) -> Result<Self> {
        let rt = Self {
            resources,
            work,
            personal,
            plain: OnceCell::new(),
            learned: OnceCell::new(),
        };
        rt.paths(false)?;
        Ok(rt)
    }
    pub fn options(&self) -> Options {
        Options::parse(
            &std::fs::read_to_string(self.work.join("input.conf")).unwrap_or_default(),
            self.personal.is_none(),
        )
    }
    pub fn paths(&self, learning: bool) -> Result<&Value> {
        let (cell, path) = if learning {
            (&self.learned, self.personal.as_ref().ok_or(1)?)
        } else {
            (&self.plain, &self.work)
        };
        if let Some(v) = cell.get() {
            return Ok(v);
        }
        let value = ms::prepare(&self.resources, path)?;
        Ok(cell.get_or_init(|| value))
    }
}

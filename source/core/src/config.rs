use msime_engine::{BracketMarks, QuickPhraseEntry, QuoteMarks};
use msime_engine::{
    FrequencyAdjustmentMode, RuntimePaths, SchemeSet, SchemeType, SessionOptions,
    ShuangpinProfileKind, fuzzy_rule as fuzzy, multilingual::Language, prepare_runtime_paths_for,
    request_autocorrect_mask,
};
use std::{
    cell::{OnceCell, RefCell},
    collections::BTreeMap,
    path::PathBuf,
    rc::Rc,
    sync::LazyLock,
};

fn vocabulary(lines: &str) -> BTreeMap<String, String> {
    lines
        .lines()
        .filter_map(|s| {
            let (key, value) = s.trim().split_once(' ')?;
            (key.len() <= 32
                && key.bytes().all(|b| b.is_ascii_lowercase())
                && !value.trim().is_empty()
                && value.len() <= 160
                && !value.chars().any(char::is_control))
            .then(|| (key.to_owned(), value.trim().to_owned()))
        })
        .take(500)
        .collect()
}

const BUILTIN_VOCABULARY: &str = include_str!("../../../app/vocabulary.txt");
static BUILTIN_SPELLINGS: LazyLock<BTreeMap<String, String>> = LazyLock::new(|| {
    let mut words = vocabulary(BUILTIN_VOCABULARY);
    words.retain(|_, value| value.is_ascii());
    words
});

const SCHEMES: SchemeSet = SchemeSet::EMPTY
    .with(SchemeType::Quanpin)
    .with(SchemeType::Shuangpin);
type Result<T> = std::result::Result<T, i32>;

#[derive(Debug, PartialEq, Clone)]
pub struct Options {
    pub packs: Vec<Rc<Vec<(String, String)>>>,
    pub scheme: String,
    pub traditional: bool,
    pub count: u32,
    pub sound: inkflow_sound::Config,
    pub chinese: bool,
    pub fuzzy: bool,
    pub nasal: bool,
    pub nl: bool,
    pub correct: bool,
    pub transpose: bool,
    pub neighbor: bool,
    pub suffix: bool,
    pub inline: bool,
    pub english_rows: usize,
    pub vocabulary: Rc<BTreeMap<String, String>>,
    pub corner: bool,
    pub hollow: bool,
    pub paired: bool,
    pub symbols: bool,
    pub mixed: bool,
    pub neural: bool,
    pub predict: bool,
    pub versions: bool,
    pub personal: bool,
    pub generation: u64,
    pub learning: bool,
    pub learn_english: bool,
    pub learn_after: i32,
    pub frequency_mode: FrequencyAdjustmentMode,
    pub clock_phrases: bool,
    pub learn_shortcuts: bool,
    pub split: bool,
    pub context: bool,
}
impl Default for Options {
    fn default() -> Self {
        Self {
            scheme: "quanpin".into(),
            traditional: false,
            packs: Vec::new(),
            count: 5,
            sound: Default::default(),
            chinese: true,
            fuzzy: false,
            nasal: false,
            nl: false,
            correct: true,
            transpose: true,
            neighbor: true,
            suffix: true,
            inline: true,
            english_rows: 1,
            vocabulary: Rc::new(vocabulary(BUILTIN_VOCABULARY)),
            corner: false,
            hollow: false,
            paired: true,
            symbols: false,
            mixed: true,
            neural: true,
            predict: false,
            versions: true,
            personal: false,
            generation: 0,
            learning: false,
            learn_after: 2,
            frequency_mode: FrequencyAdjustmentMode::Promote,
            learn_english: false,
            clock_phrases: true,
            learn_shortcuts: false,
            split: true,
            context: false,
        }
    }
}
impl Options {
    // Only casing and word boundaries are spelling edits. A different expansion
    // belongs to exact QuickPhrase matching, never to an English segment.
    pub fn english_spelling(&self, key: &str) -> Option<&str> {
        let value = self.vocabulary.get(key)?;
        if value
            .bytes()
            .filter(|b| *b != b' ')
            .map(|b| b.to_ascii_lowercase())
            .eq(key.bytes())
        {
            return Some(value);
        }
        // Retain bundled names (including Node.js and C++) when a phrase
        // reuses their key. Removing the key still disables its preference.
        BUILTIN_SPELLINGS.get(key).map(String::as_str)
    }

    pub fn parse(input: &str, preview: bool) -> Self {
        let mut o = Self::default();
        for line in input.lines() {
            if let Some((name, v)) = line.split_once('=') {
                let yes = v == "1";
                match name {
                    field if !preview && field.starts_with("sound_") => o.sound.set(field, v),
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
                    "count" if matches!(v, "3" | "4" | "5" | "6" | "7" | "8" | "9") => {
                        o.count = v.parse().unwrap_or(5)
                    }
                    "output_script" => o.traditional = v == "traditional",
                    "chinese" => o.chinese = yes,
                    "fuzzy" => o.fuzzy = yes,
                    "nasal" => o.nasal = yes,
                    "nl" => o.nl = yes,
                    "neural" => o.neural = yes,
                    "predict" => o.predict = yes && !preview,
                    "versions" => o.versions = yes,
                    "mixed" => o.mixed = yes,
                    "correct" => o.correct = yes,
                    "transpose" => o.transpose = yes,
                    "neighbor" => o.neighbor = yes,
                    "suffix" => o.suffix = yes,
                    "inline" => o.inline = yes,
                    "english_rows" => o.english_rows = v.parse::<usize>().unwrap_or(1).clamp(1, 3),
                    "vocabulary" => o.vocabulary = Rc::new(vocabulary(&v.replace('|', "\n"))),
                    "corner" => o.corner = yes,
                    "hollow" => o.hollow = yes,
                    "paired" => o.paired = yes,
                    "symbols" => o.symbols = yes,
                    "personal" => o.personal = yes && !preview,
                    "generation" if !preview => o.generation = v.parse().unwrap_or_default(),
                    "frequency_mode" => {
                        o.frequency_mode = match v {
                            "linear" => FrequencyAdjustmentMode::Linear,
                            "halve" => FrequencyAdjustmentMode::Halve,
                            _ => FrequencyAdjustmentMode::Promote,
                        }
                    }
                    "learn_after" => o.learn_after = v.parse::<i32>().unwrap_or(2).clamp(1, 10),
                    "clock_phrases" => o.clock_phrases = yes,
                    "learn_shortcuts" => o.learn_shortcuts = yes,
                    "split" => o.split = yes,
                    "learn_english" => o.learn_english = yes,
                    "learning" => o.learning = yes && !preview,
                    "context" => o.context = yes,
                    _ => {}
                }
            }
        }
        o.personal |= o.learning;
        o.context &= o.learning;
        o.correct &= o.scheme == "quanpin";
        o
    }
    pub fn native(&self, paths: &RuntimePaths) -> SessionOptions {
        let mut opts = SessionOptions::new(paths.clone());
        opts.enabled_schemes = SCHEMES;
        opts.chaizi_traditional_output = self.traditional;
        if self.scheme != "quanpin" {
            opts.scheme = SchemeType::Shuangpin;
            opts.shuangpin_profile = match self.scheme.as_str() {
                "ziranma" => ShuangpinProfileKind::Ziranma,
                "microsoft" => ShuangpinProfileKind::Microsoft,
                "shoudao" => ShuangpinProfileKind::Shoudao,
                "smart_abc" => ShuangpinProfileKind::SmartAbc,
                _ => ShuangpinProfileKind::Xiaohe,
            };
        }
        opts.learning = self.learning;
        opts.personal_context = self.learning && self.context;
        // Let the engine reject complete pinyin, URL and tool input itself.
        opts.learn_english_on_enter = self.learning && self.mixed && self.learn_english;
        opts.learn_typed_spellings_on_enter = opts.learn_english_on_enter;
        if self.learning {
            opts.frequency.mode = self.frequency_mode;
            opts.frequency.trigger_count = self.learn_after;
            opts.quick_phrase_frequency = self.learn_shortcuts;
        }
        opts.first_page_rows = self.count as usize;
        opts.chinese_punctuation = self.chinese;
        opts.punctuation_lock = if self.chinese { 1 } else { 2 };
        if self.fuzzy {
            opts.fuzzy_pinyin.rules |= fuzzy::Z_ZH | fuzzy::C_CH | fuzzy::S_SH;
        }
        if self.nasal {
            opts.fuzzy_pinyin.rules |=
                fuzzy::AN_ANG | fuzzy::EN_ENG | fuzzy::IN_ING | fuzzy::IAN_IANG | fuzzy::UAN_UANG;
        }
        if self.nl {
            opts.fuzzy_pinyin.rules |= fuzzy::N_L;
        }
        opts.autocorrect_types = request_autocorrect_mask(
            self.correct && self.transpose,
            self.correct && self.neighbor,
        );
        opts.caret_edit_suffix = self.suffix;
        opts.paired_punctuation = self.paired;
        if self.corner {
            opts.punctuation_marks.quotes = QuoteMarks::Corner;
        }
        if self.hollow {
            opts.punctuation_marks.brackets = BracketMarks::Hollow;
        }
        opts.expressive.symbol_candidates = self.symbols;
        opts.quick_phrase_candidates = self.inline;
        // Native exact matching, merging, de-duplication and paging. No second decoder.
        if self.inline && self.scheme == "quanpin" {
            opts.quick_phrase_table = self
                .vocabulary
                .iter()
                // Exact longer English spellings can also be absent from the
                // native English dictionary. Keep short codes like ai as pinyin.
                .filter(|(k, v)| {
                    !v.is_ascii() || !v.eq_ignore_ascii_case(k) || (self.mixed && k.len() >= 4)
                })
                .map(|(k, v)| QuickPhraseEntry {
                    key: k.clone(),
                    text: v.clone(),
                })
                .collect();
        }
        if self.scheme == "quanpin" && !self.packs.is_empty() {
            opts.quick_phrase_candidates = true;
            let mut seen = std::collections::HashSet::new();
            for (key, text) in self.packs.iter().flat_map(|p| p.iter()) {
                if (!self.inline || self.vocabulary.get(key) != Some(text))
                    && seen.insert((key, text))
                {
                    opts.quick_phrase_table.push(QuickPhraseEntry {
                        key: key.clone(),
                        text: text.clone(),
                    });
                }
            }
        }
        if self.inline && self.scheme == "quanpin" && self.clock_phrases {
            // A time expression is much less ambiguous with a day or daypart.
            // MSIME does all matching. Do not replace a user's explicit entry.
            let days = [
                ("jintian", "今天"),
                ("mingtian", "明天"),
                ("houtian", "后天"),
                ("zuotian", "昨天"),
            ];
            let parts = [
                ("zaoshang", "早上"),
                ("shangwu", "上午"),
                ("xiawu", "下午"),
                ("wanshang", "晚上"),
            ];
            let simple = days
                .into_iter()
                .chain(parts)
                .map(|(k, v)| (k.to_owned(), v.to_owned()));
            let combined = days.into_iter().flat_map(|(d, day)| {
                parts
                    .into_iter()
                    .map(move |(p, part)| (format!("{d}{p}"), format!("{day}{part}")))
            });
            for (prefix, label) in simple.chain(combined) {
                for (hour, han) in [
                    ("yi", "一"),
                    ("liang", "两"),
                    ("san", "三"),
                    ("si", "四"),
                    ("wu", "五"),
                    ("liu", "六"),
                    ("qi", "七"),
                    ("ba", "八"),
                    ("jiu", "九"),
                    ("shi", "十"),
                    ("shiyi", "十一"),
                    ("shier", "十二"),
                ] {
                    for (suffix, minute) in
                        [("", ""), ("ban", "半"), ("yike", "一刻"), ("sanke", "三刻")]
                    {
                        let key = format!("{prefix}{hour}dian{suffix}");
                        if !self.vocabulary.contains_key(&key) {
                            opts.quick_phrase_table.push(QuickPhraseEntry {
                                key,
                                text: format!("{label}{han}点{minute}"),
                            });
                        }
                    }
                }
            }
        }
        opts.english.mixed_candidates = self.mixed;
        opts.english.minimum_prefix = 4;
        opts.english.first_page_count = self.english_rows;
        if self.mixed && opts.scheme == SchemeType::Quanpin {
            opts.multilingual_languages = vec![Language::Chinese, Language::English];
        }
        opts.sentence_alternatives = true;
        opts.sentence_association.neural_keyboard = self.neural;
        opts.sentence_association.show_next_on_duplicate = false;
        opts.next_word_prediction = self.predict;
        // The host sends explicit mode commands. Uppercase letters inside
        // ordinary input still go through the multilingual composer.
        opts.local_modes.expression = true;
        opts.local_modes.chaizi = true;
        opts.local_modes.shift_letter_entry = true;
        opts.local_modes.date_time_inline = false;
        opts.local_modes.date_time_menu = false;
        opts
    }
}

// Settings are atomically renamed by the desktop. Share a parsed vocabulary
// across contexts and never cache text from a composition in the runtime.
#[derive(PartialEq)]
struct FileStamp {
    modified: std::time::SystemTime,
    size: u64,
    #[cfg(unix)]
    inode: u64,
}
impl FileStamp {
    fn read(path: &std::path::Path) -> Option<Self> {
        let meta = path.symlink_metadata().ok()?;
        if !meta.is_file() || meta.len() > 2 * 1024 * 1024 {
            return None;
        }
        Some(Self {
            modified: meta.modified().ok()?,
            size: meta.len(),
            #[cfg(unix)]
            inode: std::os::unix::fs::MetadataExt::ino(&meta),
        })
    }
}
// Build the first native dictionary generation outside the Fcitx loop. The
// worker only sees paths and settings. Input, context and learning stay on
// the owning thread. Never let it outlive the plugin.
type Job = std::thread::JoinHandle<Result<RuntimePaths>>;
#[derive(Default)]
struct Preparation {
    ready: OnceCell<RuntimePaths>,
    pending: RefCell<Option<Job>>,
}
impl Preparation {
    fn start(&self, resources: &std::path::Path, dir: &std::path::Path) {
        if self.ready.get().is_some() || self.pending.borrow().is_some() {
            return;
        }
        let resources = resources.to_owned();
        let dir = dir.to_owned();
        *self.pending.borrow_mut() = std::thread::Builder::new()
            .name("inkflow-dict".into())
            .spawn(move || prepare(&resources, &dir))
            .ok();
    }
    fn finish(&self) {
        if let Some(job) = self.pending.borrow_mut().take()
            && let Ok(Ok(paths)) = job.join()
        {
            let _ = self.ready.set(paths);
        }
    }
}
impl Drop for Preparation {
    fn drop(&mut self) {
        self.finish()
    }
}
// Each scene shares the immutable word lists. Parse only after atomic replacement.
#[derive(Default)]
struct Profiles {
    base: Options,
    scenes: BTreeMap<String, Options>,
}
impl Profiles {
    fn parse(text: &str, preview: bool) -> Self {
        let mut base = Options::parse(text, preview);
        let group = |name: &str| {
            text.lines()
                .find_map(|l| l.strip_prefix(name))
                .and_then(|s| serde_json::from_str::<BTreeMap<String, serde_json::Value>>(s).ok())
                .unwrap_or_default()
        };
        let mut tables = BTreeMap::new();
        for (name, pack) in group("packs=") {
            if let Ok(entries) =
                serde_json::from_value::<Vec<(String, String)>>(pack["entries"].clone())
            {
                let items = Rc::new(entries);
                if pack["enabled"] == true {
                    base.packs.push(items.clone());
                }
                tables.insert(name, items);
            }
        }
        let mut scenes = BTreeMap::new();
        for (name, s) in group("scenes=") {
            let mut opt = base.clone();
            let flags = &s["settings"];
            opt.chinese = flags["chinese"].as_bool().unwrap_or(opt.chinese);
            opt.correct =
                opt.scheme == "quanpin" && flags["correct"].as_bool().unwrap_or(opt.correct);
            opt.paired = flags["paired"].as_bool().unwrap_or(opt.paired);
            opt.mixed = flags["mixed"].as_bool().unwrap_or(opt.mixed);
            opt.inline = flags["inline"].as_bool().unwrap_or(opt.inline);
            if flags["learning"] == false {
                opt.learning = false;
                opt.context = false;
            }
            if let Some(list) = s["packs"].as_array() {
                opt.packs = list
                    .iter()
                    .filter_map(|v| tables.get(v.as_str()?).cloned())
                    .collect();
            }
            scenes.insert(name, opt);
        }
        Self { base, scenes }
    }
    fn get(&self, name: &str) -> Options {
        self.scenes.get(name).unwrap_or(&self.base).clone()
    }
}
/// The platform provides paths. Base-only and preview sessions never open the personal journal.
pub struct Runtime {
    resources: PathBuf,
    work: PathBuf,
    personal: Option<PathBuf>,
    settings: RefCell<Option<(FileStamp, Profiles)>>,
    player: RefCell<inkflow_sound::Player>,
    pub(crate) model: crate::ranking::Model,
    plain: Preparation,
    learned: Preparation,
}
impl Runtime {
    pub fn personal_only(resources: PathBuf, profile: PathBuf) -> Self {
        Self {
            resources,
            work: PathBuf::new(),
            personal: Some(profile),
            settings: RefCell::new(None),
            player: RefCell::default(),
            model: Default::default(),
            plain: Preparation::default(),
            learned: Preparation::default(),
        }
    }
    pub fn new(resources: PathBuf, work: PathBuf, personal: Option<PathBuf>) -> Result<Self> {
        let rt = Self {
            resources,
            work,
            personal,
            settings: RefCell::new(None),
            player: RefCell::default(),
            model: Default::default(),
            plain: Preparation::default(),
            learned: Preparation::default(),
        };
        if rt.personal.is_none() {
            rt.paths(false)?;
        }
        Ok(rt)
    }
    pub fn options(&self) -> Options {
        self.for_scene("")
    }
    pub fn for_scene(&self, scene: &str) -> Options {
        self.with_profiles(|profiles| profiles.get(scene))
    }
    fn with_profiles<T: Default>(&self, read: impl FnOnce(&Profiles) -> T) -> T {
        let path = self.work.join("input.conf");
        let Some(stamp) = FileStamp::read(&path) else {
            return T::default();
        };
        let mut cache = self.settings.borrow_mut();
        if let Some((previous, value)) = cache.as_ref()
            && *previous == stamp
        {
            return read(value);
        }
        let Ok(text) = std::fs::read_to_string(&path) else {
            return T::default();
        };
        if text.lines().any(|s| !s.is_empty() && !s.contains('=')) {
            return T::default();
        }
        let profiles = Profiles::parse(&text, self.personal.is_none());
        let next = read(&profiles);
        *cache = Some((stamp, profiles));
        next
    }
    pub(crate) fn play(&self, event: inkflow_sound::Event) {
        if self.personal.is_some() {
            // Sound is global, even while the composition keeps its original scene.
            let sound = self.with_profiles(|profiles| profiles.base.sound);
            self.player.borrow_mut().play(sound, event, false);
        }
    }
    pub fn language_changed(&self, chinese: bool) {
        use inkflow_sound::Event;
        self.play(if chinese {
            Event::Chinese
        } else {
            Event::English
        });
    }
    pub fn prepare(&self, personal_allowed: bool) {
        let options = self.options();
        if options.traditional {
            crate::script::prepare();
        }
        if personal_allowed
            && options.personal
            && let Some(dir) = &self.personal
        {
            self.learned.start(&self.resources, dir);
        } else {
            self.plain.start(&self.resources, &self.work);
        }
    }
    pub fn finish(&self) {
        self.learned.finish();
        self.plain.finish();
    }
    pub fn paths(&self, learning: bool) -> Result<&RuntimePaths> {
        let (cell, path) = if learning {
            (&self.learned, self.personal.as_ref().ok_or(1)?)
        } else {
            (&self.plain, &self.work)
        };
        cell.finish();
        if let Some(v) = cell.ready.get() {
            return Ok(v);
        }
        let paths = prepare(&self.resources, path)?;
        Ok(cell.ready.get_or_init(|| paths))
    }
}
fn prepare(resources: &std::path::Path, path: &std::path::Path) -> Result<RuntimePaths> {
    let data = path.join("state");
    let cache = path.join("cache");
    for dir in [path, data.as_path(), cache.as_path()] {
        if !dir.is_absolute() || dir.is_symlink() {
            return Err(3);
        }
        let mut builder = std::fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        builder.recursive(true).create(dir).map_err(|_| 3)?;
    }
    // Keep the generation used by 0.5. A version change without new data
    // must not replace a user's working dictionary.
    prepare_runtime_paths_for(resources, &data, &cache, "quanpin-2_0_41", SCHEMES)
        .map_err(|e| e.code().value() as i32)
}

use std::{
    cell::RefCell,
    collections::{BTreeMap, HashMap, HashSet},
    path::PathBuf,
    rc::Rc,
};

fn vocabulary(raw: &str) -> Option<BTreeMap<String, String>> {
    serde_json::from_str::<BTreeMap<String, String>>(raw)
        .ok()
        .filter(|m| m.len() <= crate::pack::MAX_PHRASES
            && m.iter().all(|(k,v)| crate::pack::valid_phrase(k,v)))
}
type Result<T> = std::result::Result<T, i32>;

#[derive(Debug, PartialEq, Clone)]
pub struct Options {
    pub(crate) packs: Rc<PackIndex>,
    pub scheme: String,
    pub program: String,
    pub learning_id: String,
    rime_script: bool,
    supports_mixed: bool,
    supports_learning: bool,
    pub host_entries: bool,
    pub traditional: bool,
    pub count: u32,
    pub sound: inkflow_sound::Config,
    pub chinese: bool,
    pub inline: bool,
    pub vocabulary: Rc<BTreeMap<String, String>>,
    pub mixed: bool,
    pub learning: bool,
    pub split: bool,
}
impl Default for Options {
    fn default() -> Self {
        Self {
            scheme: crate::schemes::SCHEMES[0]["id"].as_str().unwrap().into(),
            program: String::new(),
            learning_id: String::new(),
            rime_script: false,
            supports_mixed: true,
            supports_learning: true,
            host_entries: true,
            traditional: false,
            packs: Rc::default(),
            count: 5,
            sound: Default::default(),
            chinese: true,
            inline: true,
            vocabulary: Default::default(),
            mixed: true,
            learning: false,
            split: true,
        }
    }
}

impl Options {
    fn parse(input: &str, preview: bool) -> Option<Self> {
        let mut fields = HashMap::new();
        for line in input.lines() {
            let (key, value) = line.split_once('=')?;
            if fields.insert(key, value).is_some() { return None; }
        }
        let flag = |s: &str| match s {
            "1" => Some(true),
            "0" => Some(false),
            _ => None,
        };
        let mut o = Self::default();
        let scheme = fields.remove("scheme")?;
        crate::schemes::find(scheme)?;
        o.scheme = scheme.to_owned();
        let count = fields.remove("count")?;
        o.count = count.parse().ok()?;
        if !(3..=crate::session::MAX_CANDIDATES as u32).contains(&o.count)
            || o.count.to_string() != count { return None; }
        o.traditional = match fields.remove("output_script")? {
            "simplified" => false,
            "traditional" => true,
            _ => return None,
        };
        o.chinese = flag(fields.remove("chinese")?)?;
        o.inline = flag(fields.remove("inline")?)?;
        o.split = flag(fields.remove("split")?)?;
        o.mixed = flag(fields.remove("mixed")?)?;
        o.learning = flag(fields.remove("learning")?)? && !preview;
        if let Some(id) = fields.remove("rime_program") {
            if preview { return None; }
            let valid = |id: &str| id.len() == 64 && id.bytes().all(|b| b.is_ascii_hexdigit());
            let learning = fields.remove("rime_learning_id")?;
            if !valid(id) || !valid(learning) { return None; }
            o.program = id.to_owned();
            o.learning_id = learning.to_owned();
            o.supports_mixed = flag(fields.remove("rime_supports_mixed")?)?;
            o.supports_learning = flag(fields.remove("rime_supports_learning")?)?;
            o.rime_script = flag(fields.remove("rime_script")?)?;
            o.host_entries = flag(fields.remove("rime_host_entries")?)?;
        }
        o.vocabulary = Rc::new(vocabulary(fields.remove("vocabulary")?)?);
        o.packs = Rc::new(PackIndex::parse(fields.remove("packs")?, fields.remove("pack_scopes")?)?);
        for name in ["sound_enabled", "sound_pack", "sound_volume"].into_iter()
            .chain(inkflow_sound::EVENTS.iter().flat_map(|&(_, flag, level)| [flag, level]))
        {
            if !o.sound.set(name, fields.remove(name)?) { return None; }
        }
        if preview { o.sound = Default::default(); }
        fields.is_empty().then_some(o)
    }
    pub(crate) fn host_traditional(&self) -> bool {
        self.traditional && !self.rime_script
    }
    fn for_input(mut self, personal_allowed: bool) -> Self {
        // Key sounds are read from the current settings by Runtime::play.
        // Volume changes must not invalidate an idle composition context.
        self.sound = Default::default();
        if personal_allowed {
            self.mixed &= self.supports_mixed;
            self.learning &= self.supports_learning;
        } else {
            self.program.clear();
            self.learning_id.clear();
            self.rime_script = false;
            self.host_entries = false;
            self.learning = false;
            self.packs = Default::default();
            self.vocabulary = Default::default();
        }
        self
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
    fn read(path: &std::path::Path) -> Result<Option<Self>> {
        let meta = match path.symlink_metadata() {
            Ok(meta) => meta,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(_) => return Err(2),
        };
        if !meta.is_file() || meta.len() > 2 * 1024 * 1024 { return Err(2); }
        Ok(Some(Self {
            modified: meta.modified().map_err(|_| 2)?,
            size: meta.len(),
            #[cfg(unix)]
            inode: std::os::unix::fs::MetadataExt::ino(&meta),
        }))
    }
}
/// Source numbers are local to this immutable configuration. A session keeps
/// only a mask, so switching fields never copies the dictionary or its index.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct PackIndex {
    global: u32,
    by_app: HashMap<String, u32>,
    pub words: HashMap<String, Vec<(u32, String)>>,
}

impl PackIndex {
    pub fn mask(&self, app: &str) -> u32 {
        self.global | self.by_app.get(app).copied().unwrap_or_default()
    }

    fn parse(raw: &str, scopes: &str) -> Option<Self> {
        use crate::pack::{MAX_ENTRIES, applications, valid_entry};
        let packs = serde_json::from_str::<BTreeMap<String, serde_json::Value>>(raw).ok()?;
        let scopes = serde_json::from_str::<BTreeMap<String, serde_json::Value>>(scopes).ok()?;
        if packs.len() > 32 || scopes.keys().any(|name| !packs.contains_key(name)) {
            return None;
        }
        let mut index = Self::default();
        let mut remaining = MAX_ENTRIES;
        for (n, (name, pack)) in packs.into_iter().enumerate() {
            if !crate::pack::valid_name(&name) || pack.as_object()?.len() != 2 { return None; }
            let enabled = pack["enabled"].as_bool()?;
            let source = 1u32 << n;
            if let Some(scope) = scopes.get(&name) {
                let apps = applications(scope)?;
                if scope["applications"] != serde_json::json!(apps) { return None; }
                for app in apps {
                    *index.by_app.entry(app.to_owned()).or_default() |= source;
                }
            } else {
                index.global |= source;
            }
            let entries = pack["entries"].as_array()?;
            if entries.is_empty() { return None; }
            remaining = remaining.checked_sub(entries.len())?;
            let mut unique = HashSet::new();
            for pair in entries {
                let (key, word) = (pair[0].as_str()?, pair[1].as_str()?);
                if pair.as_array()?.len() != 2 || !valid_entry(key, word) || !unique.insert((key, word)) {
                    return None;
                }
                if enabled {
                    index.words.entry(key.to_owned()).or_default().push((source, word.to_owned()));
                }
            }
        }
        Some(index)
    }
}

/// The platform provides paths. Base-only and preview sessions never open the personal journal.
pub struct Runtime {
    resources: PathBuf,
    work: PathBuf,
    personal: Option<PathBuf>,
    settings: RefCell<Option<(FileStamp, Options)>>,
    player: RefCell<inkflow_sound::Player>,
    prepared: RefCell<Option<(Options, crate::rime::Context)>>,
    plain: crate::rime::Pool,
    learned: crate::rime::Pool,
    busy_profile: RefCell<Option<(String, std::time::Instant)>>,
}
impl Runtime {
    pub fn new(resources: PathBuf, work: PathBuf, personal: Option<PathBuf>) -> Result<Self> {
        if !resources
            .join("rime/data/build/rime_ice.table.bin")
            .is_file()
        {
            return Err(2);
        }
        Ok(Self {
            resources,
            work,
            personal,
            settings: Default::default(),
            player: Default::default(),
            prepared: Default::default(),
            plain: Default::default(),
            learned: Default::default(),
            busy_profile: Default::default(),
        })
    }
    pub fn options(&self) -> Result<Options> {
        self.with_options(Clone::clone)
    }
    fn with_options<T>(&self, read: impl FnOnce(&Options) -> T) -> Result<T> {
        let path = self.work.join("input.conf");
        let mut cache = self.settings.borrow_mut();
        let Some(stamp) = FileStamp::read(&path)? else {
            cache.take();
            return Ok(read(&Options::default()));
        };
        if let Some((previous, value)) = cache.as_ref()
            && *previous == stamp
        {
            return Ok(read(value));
        }
        let text = std::fs::read_to_string(&path).map_err(|_| 2)?;
        let options = Options::parse(&text, self.personal.is_none()).ok_or(2)?;
        let next = read(&options);
        *cache = Some((stamp, options));
        Ok(next)
    }
    pub(crate) fn play(&self, event: inkflow_sound::Event) {
        if self.personal.is_some() && let Ok(sound) = self.with_options(|options| options.sound) {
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
    pub(crate) fn input_options(&self, personal_allowed: bool) -> Result<Options> {
        let mut opt = self.options()?.for_input(personal_allowed);
        if opt.learning && (self.learned.draining(&opt)
            || self.busy_profile.borrow().as_ref().is_some_and(|(id, since)|
                *id == opt.learning_id && since.elapsed() < std::time::Duration::from_secs(1)))
        {
            opt.learning = false;
        }
        Ok(opt)
    }
    pub fn prepare(&self, personal_allowed: bool) {
        let Ok(mut opt) = self.input_options(personal_allowed) else { return; };
        if self
            .prepared
            .borrow()
            .as_ref()
            .is_some_and(|(ready, ctx)| ready == &opt && ctx.is_open())
        {
            return;
        }
        if let Ok(ctx) = self.open(&mut opt) {
            self.prepared.replace(Some((opt, ctx)));
        }
    }
    pub(crate) fn open(&self, opt: &mut Options) -> Result<crate::rime::Context> {
        if let Some((ready, ctx)) = self.prepared.take()
            && ready == *opt && ctx.is_open()
        {
            return Ok(ctx);
        }
        if opt.learning {
            let profile = self.personal.as_deref().ok_or(2)?;
            match self.learned.open(&self.resources, &self.work, Some(profile), opt) {
                Ok(ctx) => {
                    self.busy_profile.take();
                    return Ok(ctx);
                }
                // Another frontend still holds the same learning directory.
                // Do not change versions, share a writer, or retry per key.
                Err(err) if err.kind() == std::io::ErrorKind::WouldBlock => {
                    self.busy_profile.replace(Some((opt.learning_id.clone(), std::time::Instant::now())));
                    opt.learning = false;
                }
                Err(_) => return Err(2),
            }
        }
        self.plain.open(&self.resources, &self.work, None, opt).map_err(|_| 2)
    }
}

use crate::assets;
use crate::join::{Config, H, Page, Panel};
use rune_psychoscript::Sources;
use serde_json::{Value, json};
use std::{fs, io::Read, path::Path, time::Instant};
const ENTRY: &str = "themes/live/index.tsx";
const STOCK: [&str; 12] = [
    "nocturne", "jade", "paper", "lilac", "blossom", "brass", "tide", "apricot", "bamboo",
    "terminal", "dusk", "whale",
];
fn library() -> Sources {
    Sources::new()
        .with("sdk/sdk.tsx", include_str!("../../../sdk/sdk.tsx"))
        .with("sdk/graphics.ts", include_str!("../../../sdk/graphics.ts"))
        .entry(ENTRY)
}
fn config(s: &str) -> Result<Config, String> {
    let m: Value = serde_json::from_str(s).map_err(|_| "E_JSON")?;
    let integer = |k: &str, lo: u64, hi: u64| -> Result<u64, String> {
        m[k].as_u64()
            .filter(|v| (lo..=hi).contains(v))
            .ok_or_else(|| format!("E_MANIFEST_{}", k.to_uppercase()))
    };
    integer("api", 2, 2)?;
    if m.get("requiresGpu").is_some_and(|v| !v.is_boolean()) {
        return Err("E_GPU".into());
    }
    if !m["name"]
        .as_str()
        .is_some_and(|s| !s.trim().is_empty() && s.len() <= 96)
    {
        return Err("E_NAME".into());
    }
    let name = match m.get("fontFamily") {
        None => "",
        Some(v) => v
            .as_str()
            .filter(|s| s.len() <= 160 && !s.contains(['\n', '\r', '\0']))
            .ok_or("E_FAMILY")?,
    };
    let font = rune::Family::try_intern(name).ok_or("E_FONT_POOL")?;
    let tracking = match m.get("tracking") {
        None => 0.,
        Some(v) => v
            .as_f64()
            .filter(|x| (-1.0..=4.0).contains(x))
            .ok_or("E_TRACKING")? as f32,
    };
    Ok(Config {
        font,
        tracking,
        height: integer("height", 32, H as u64)? as usize,
        size: integer("fontSize", 12, 27)? as f32,
        weight: integer("weight", 300, 800)? as f32,
        limit: integer("maxChars", 2, 12)? as usize,
        long_lead: m
            .get("longLead")
            .map(|v| v.as_bool().ok_or("E_LONG_LEAD"))
            .transpose()?,
        max_text_width: if m.get("maxTextWidth").is_some() {
            integer("maxTextWidth", 80, 1152)? as f32
        } else {
            1152.
        },
        center: m["center"].as_bool().ok_or("E_CENTER")?,
        fps: integer("fps", 0, 24)? as u32,
    })
}
pub fn safe_name(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 48
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}
pub fn read(p: &Path, limit: u64) -> Result<String, String> {
    let m = p.symlink_metadata().map_err(|_| "E_MISSING")?;
    if !m.is_file() || m.len() > limit {
        return Err("E_FILE".into());
    }
    let mut text = String::new();
    fs::File::open(p)
        .map_err(|_| "E_OPEN")?
        .take(limit + 1)
        .read_to_string(&mut text)
        .map_err(|_| "E_UTF8")?;
    if text.len() as u64 > limit {
        return Err("E_SIZE".into());
    }
    Ok(text)
}
#[derive(Clone, PartialEq, Eq)]
pub struct Bundle {
    pub id: String,
    manifest: String,
    files: Sources,
    images: assets::Images,
}
impl Bundle {
    pub fn draft(files: &Value) -> Result<Self, String> {
        let values = files
            .as_object()
            .filter(|o| o.len() <= 25 + assets::MAX_FILES)
            .ok_or("E_PACKAGE_SIZE")?;
        let manifest = files["manifest.json"]
            .as_str()
            .filter(|s| s.len() <= 4096)
            .ok_or("E_MANIFEST")?
            .to_owned();
        let settings: Value = serde_json::from_str(&manifest).map_err(|_| "E_JSON")?;
        let images = assets::from_files(files, &settings)?;
        if values.len() - images.len() > 25 {
            return Err("E_PACKAGE_SIZE".into());
        }
        let mut sources = library();
        let mut total = 0;
        for (name, source) in values {
            if name == "manifest.json" || name.starts_with(assets::PREFIX) {
                continue;
            }
            let (stem, ext) = name.rsplit_once('.').ok_or("E_MODULE_NAME")?;
            if !safe_name(stem) || !matches!(ext, "ts" | "tsx") {
                return Err("E_MODULE_NAME".into());
            }
            let text = source
                .as_str()
                .filter(|s| s.len() <= 65536)
                .ok_or("E_FILE")?;
            total += text.len();
            if total > 196608 {
                return Err("E_PACKAGE_SIZE".into());
            }
            sources.insert(format!("themes/live/{name}"), text.to_owned());
        }
        Ok(Self {
            id: "draft".into(),
            manifest,
            files: sources,
            images,
        })
    }
    fn rescue() -> Self {
        Self {
            id: "builtin".into(),
            images: Default::default(),
            manifest: include_str!("../../../themes/minimal/manifest.json").into(),
            files: library().with(ENTRY, include_str!("../../../themes/minimal/index.tsx")),
        }
    }
    pub fn load(root: &Path, id: &str) -> Result<Self, String> {
        Self::reload(root, id, None)
    }
    fn reload(root: &Path, id: &str, previous: Option<&Self>) -> Result<Self, String> {
        if !safe_name(id) {
            return Err("E_ID".into());
        }
        let dir = root.join("themes").join(id);
        if !dir.symlink_metadata().is_ok_and(|m| m.is_dir()) {
            return Err("E_THEME_DIR".into());
        }
        let manifest = read(&dir.join("manifest.json"), 4096)?;
        let settings: Value = serde_json::from_str(&manifest).map_err(|_| "E_JSON")?;
        let images = assets::load(
            &dir,
            &settings,
            previous.filter(|b| b.id == id).map(|b| &b.images),
        )?;
        let mut files = library();
        let mut count = 0;
        let mut total = 0;
        for item in fs::read_dir(&dir).map_err(|_| "E_DIR")? {
            let item = item.map_err(|_| "E_DIR")?;
            let name = item.file_name().to_string_lossy().to_string();
            if name.starts_with('.') || name.ends_with(".d.ts") {
                continue;
            }
            let Some((stem, ext)) = name.rsplit_once('.') else {
                continue;
            };
            if !matches!(ext, "ts" | "tsx") {
                continue;
            }
            if !safe_name(stem) {
                return Err("E_MODULE_NAME".into());
            }
            let text = read(&item.path(), 65536)?;
            total += text.len();
            count += 1;
            if count > 24 || total > 196608 {
                return Err("E_PACKAGE_SIZE".into());
            }
            files.insert(format!("themes/live/{name}"), text);
        }
        Ok(Self {
            id: id.to_owned(),
            manifest,
            files,
            images,
        })
    }
    pub fn images(&self) -> &assets::Images {
        &self.images
    }
    pub fn compile(&self, p: Option<&Page>) -> Result<Panel, String> {
        self.compile_for(p, false)
    }
    pub fn compile_for(&self, p: Option<&Page>, cpu: bool) -> Result<Panel, String> {
        let mut cfg = config(&self.manifest)?;
        // Preserve explicit limits on custom layouts. Shipped horizontal
        // themes size their tiles from the measured content.
        if cfg.long_lead.is_none()
            && cfg.limit == 12
            && cfg.max_text_width == 170.
            && matches!(
                self.id.as_str(),
                "jade"
                    | "paper"
                    | "lilac"
                    | "blossom"
                    | "brass"
                    | "tide"
                    | "apricot"
                    | "bamboo"
                    | "terminal"
                    | "dusk"
            )
        {
            cfg.long_lead = Some(true);
        }
        let mut pixels = std::collections::BTreeMap::new();
        let mut limits =
            rune_codecs::DecodeLimits::new(1024, 1024, 2 * 1024 * 1024, 10 * 1024 * 1024);
        for (name, image) in &self.images {
            let png = rune_codecs::png::decode_rgba8(&image.bytes, limits).map_err(|_| "E_PNG")?;
            if png.info.actl.is_some() {
                return Err("E_APNG_USE_FRAMES".into());
            }
            let (w, h) = (png.info.width, png.info.height);
            limits.max_pixels -= u64::from(w) * u64::from(h);
            pixels.insert(name.clone(), rune::Pixels::from_rgba(w, h, png.pixels));
        }
        // Preload decoration only. The native host can dismiss all candidate
        // pixels immediately, without calling the script during a commit.
        let mut commit_frames = Vec::new();
        let settings: Value = serde_json::from_str(&self.manifest).map_err(|_| "E_JSON")?;
        if let Some(value) = settings.get("commitFrames") {
            let names = value
                .as_array()
                .filter(|v| v.len() <= 8)
                .ok_or("E_COMMIT_FRAMES")?;
            for name in names {
                let image = name
                    .as_str()
                    .and_then(|k| pixels.get(k))
                    .filter(|image| image.size() == (64, 64))
                    .ok_or("E_COMMIT_FRAME")?;
                let mut rgba = image.rgba();
                for px in rgba.chunks_exact_mut(4) {
                    let a = u16::from(px[3]);
                    for c in &mut px[..3] {
                        *c = ((u16::from(*c) * a + 127) / 255) as u8;
                    }
                    #[cfg(windows)]
                    px.swap(0, 2);
                }
                commit_frames.extend_from_slice(&rgba);
            }
        }
        let mut panel = Panel::with_images(cfg, self.files.clone(), pixels)?;
        panel.commit_frames = commit_frames;
        if cpu {
            panel.static_mode();
        }
        let mut probe = Page::sample();
        panel.present(&probe, 0.)?;
        probe.words.truncate(1);
        panel.present(&probe, 0.33)?;
        if let Some(page) = p {
            panel.present(page, 0.)?;
        }
        Ok(panel)
    }
}
/// Run off the input path, before enabling Apply in Studio and during CLI checks.
pub fn verify(panel: &mut Panel) -> Result<(), String> {
    let mut page = Page::sample();
    for n in (1..=5).rev() {
        page.words.truncate(n);
        for i in 0..n {
            page.selected = i;
            let map = panel
                .present(&page, i as f64 / 10.)
                .map_err(|e| format!("{e} (items={n}, selected={i})"))?;
            for b in &map.bands {
                let at = map.selected((b[0] + b[2]) as f32 * 0.5, (b[1] + b[3]) as f32 * 0.5);
                if at != Some(b[4]) {
                    return Err(format!("E_HIT {b:?}"));
                }
            }
        }
    }
    Ok(())
}

pub struct Live {
    cpu: bool,
    staged: bool,
    pub panel: Panel,
    pub id: String,
    pub started: Instant,
    pub generation: u64,
    last: Option<Result<Bundle, String>>,
    active: Bundle,
    previous: Option<Bundle>,
    pub requested: String,
}
impl Live {
    pub fn new(cpu: bool, staged: bool) -> Self {
        let active = Bundle::rescue();
        Self {
            cpu,
            staged,
            panel: active.compile_for(None, cpu).expect("built-in theme"),
            id: active.id.clone(),
            started: Instant::now(),
            generation: 0,
            last: None,
            active,
            previous: None,
            requested: String::new(),
        }
    }
    // Static mode intentionally zeros the runtime FPS. Read the original
    // manifest instead, including effects which need a GPU even at rest.
    pub fn animation_rate(&self) -> u32 {
        let m: Value = serde_json::from_str(&self.active.manifest).unwrap_or_default();
        m["fps"].as_u64().unwrap_or(0).min(24) as u32
    }
    pub fn prefers_gpu(&self) -> bool {
        let m: Value = serde_json::from_str(&self.active.manifest).unwrap_or_default();
        m["fps"].as_u64().unwrap_or(0) > 0 || m["requiresGpu"].as_bool() == Some(true)
    }
    pub fn activate(&mut self, root: &Path) {
        self.staged = false;
        self.report(root, None);
    }
    fn report(&self, root: &Path, error: Option<&str>) {
        if self.staged {
            return;
        }
        let state = root.join("state");
        let reason = error.map(|e| e.split_whitespace().next().unwrap_or("E_THEME"));
        let status = json!({"api":2,"active":self.id,"requested":self.requested,"generation":self.generation,
            "error":reason,"pid":std::process::id(),"backend":if self.cpu {"cpu"}else{"gpu"},"fps":self.panel.cfg.fps});
        let tmp = state.join(format!(".ui-{}.tmp", std::process::id()));
        if fs::write(&tmp, status.to_string()).is_ok() {
            let _ = fs::rename(tmp, state.join("ui.json"));
        }
        if std::env::var_os("INKFLOW_PRIVATE_TEST").is_some() {
            eprintln!("Theme {status} {error:?}");
        }
    }
    pub fn cycle(&self, root: &Path) {
        let i = STOCK
            .iter()
            .position(|x| *x == self.id)
            .map(|x| (x + 1) % STOCK.len())
            .unwrap_or(0);
        let tmp = root.join(".switch");
        if fs::write(&tmp, STOCK[i]).is_ok() {
            let _ = fs::rename(tmp, root.join("active"));
        }
    }
    pub fn check(&mut self, root: &Path, page: Option<&Page>, scene: &str) -> bool {
        let selected = read(&root.join("active"), 96).unwrap_or_default();
        let id = if scene.is_empty() {
            selected.trim()
        } else {
            scene
        };
        let previous = self.last.as_ref().and_then(|v| v.as_ref().ok());
        let next = Bundle::reload(root, id, previous);
        if self.requested == id && self.last.as_ref() == Some(&next) {
            return false;
        }
        self.last = Some(next.clone());
        self.requested = if safe_name(id) { id.into() } else { "?".into() };
        match next.and_then(|b| b.compile_for(page, self.cpu).map(|p| (b, p))) {
            Ok((b, p)) => {
                let old = std::mem::replace(&mut self.active, b);
                self.previous = (old.id == id).then_some(old);
                self.panel = p;
                self.id = self.active.id.clone();
                self.generation += 1;
                self.started = Instant::now();
                self.report(root, None);
                true
            }
            Err(e) => {
                // Do not feed a new app's input to a different scene's stale script.
                if self.id != id {
                    let safe = Bundle::rescue();
                    self.panel = safe.compile_for(None, self.cpu).expect("built-in theme");
                    self.id = safe.id.clone();
                    self.active = safe;
                    self.previous = None;
                    self.generation += 1;
                    self.report(root, Some(&e));
                    return true;
                }
                self.report(root, Some(&e));
                false
            }
        }
    }
    pub fn recover(&mut self, root: &Path, page: &Page, error: &str) {
        let previous = self
            .previous
            .take()
            .and_then(|b| b.compile_for(Some(page), self.cpu).ok().map(|p| (b, p)));
        let (b, p) = previous.unwrap_or_else(|| {
            let safe = Bundle::rescue();
            let p = safe.compile_for(None, self.cpu).unwrap();
            (safe, p)
        });
        self.id = b.id.clone();
        self.active = b;
        self.panel = p;
        self.generation += 1;
        self.started = Instant::now();
        self.report(root, Some(error));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn manifest_limits() {
        let base = Bundle::rescue();
        let mut m: Value = serde_json::from_str(&base.manifest).unwrap();
        assert!(config(&m.to_string()).is_ok());
        m["requiresGpu"] = json!(false);
        assert!(config(&m.to_string()).is_ok());
        for (key, value) in [
            ("fps", json!(99)),
            ("requiresGpu", json!("yes")),
            ("height", json!(385)),
            ("tracking", json!(-2)),
            ("fontFamily", json!([])),
            ("api", json!(1)),
        ] {
            let old = m[key].take();
            m[key] = value;
            assert!(config(&m.to_string()).is_err());
            m[key] = old;
        }
        assert!(!safe_name("../foo"));
        assert!(safe_name("local-A_1"));
    }

    #[test]
    fn whale_poses_are_transparent_and_keep_hit_regions() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let bundle = Bundle::load(&root, "whale").unwrap();
        let mut panel = bundle.compile_for(None, true).unwrap();
        assert_eq!(panel.commit_frames.len(), 8 * crate::join::COMMIT_BYTES);
        assert!(
            panel
                .commit_frames
                .chunks_exact(4)
                .all(|p| p[..3].iter().all(|c| *c <= p[3]))
        );
        let mut painter = crate::surface::Painter::new(true, panel.cfg.height);
        let mut page = Page::sample();
        page.words[0] = "海面上的鲸鱼正在轻轻唱歌的故事".into();
        page.words
            .extend(["鲸", "鲸语", "鲸落", "鲸群"].map(String::from));
        for n in (1..=9).rev() {
            page.words.truncate(n);
            page.selected = n - 1;
            page.activity = "idle";
            let map = panel.present(&page, 0.).unwrap();
            assert_eq!(map.selected(map.width as f32 - 42., 35.), None);
            assert!(map.bands.iter().all(|b| b[1] >= 64));
            for i in 0..n {
                let b = map.bands.iter().find(|b| b[4] == i).unwrap();
                assert_eq!(map.selected(b[0] as f32 + 0.5, b[1] as f32 + 0.5), Some(i));
            }
            let mut idle = vec![0; map.width * map.height * 4];
            assert!(painter.draw(&mut panel, map.width, &mut idle));
            let end = map.width * 58 * 4;
            assert_eq!(idle[3], 0);
            assert!(idle[..end].chunks_exact(4).any(|p| p[3] == 255));
            // Repainting an idle desk need not move anything. Sample actual
            // transitions from typing to rest, daydreaming, sleep and wake-up.
            let mut previous = idle[..end].to_vec();
            for (activity, time) in [
                ("typing", 0.1),
                ("idle", 1.1),
                ("idle", 3.1),
                ("idle", 8.1),
                ("idle", 9.6),
                ("typing", 9.7),
                ("selecting", 9.8),
                ("selecting", 10.2),
            ] {
                page.activity = activity;
                let next = panel.present(&page, time).unwrap();
                assert_eq!(next.bands, map.bands);
                let mut other = vec![0; idle.len()];
                assert!(painter.draw(&mut panel, map.width, &mut other));
                assert!(previous != other[..end], "{activity} at {time}");
                previous.copy_from_slice(&other[..end]);
                let row = map.width * 64 * 4;
                assert!(idle[row..] == other[row..]);
            }
        }
    }

    #[test]
    fn whale_typing_tempo_uses_edits_not_repaints() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let bundle = Bundle::load(&root, "whale").unwrap();
        let mut panel = bundle.compile_for(None, true).unwrap();
        let mut painter = crate::surface::Painter::new(true, panel.cfg.height);
        let mut page = Page::sample();
        page.activity = "typing";
        let mut frame = |ms: u32, raw: &str| {
            page.raw = raw.into();
            let map = panel.present(&page, f64::from(ms) / 1000.).unwrap();
            let mut pixels = vec![0; map.width * map.height * 4];
            assert!(painter.draw(&mut panel, map.width, &mut pixels));
            pixels.truncate(map.width * 58 * 4);
            pixels
        };

        let left = frame(0, "n");
        let right = frame(350, "ni");
        assert!(left != right);
        assert!(frame(490, "ni") == right);
        let down = frame(530, "ni");
        assert!(down != right);

        assert!(frame(1200, "n") == left);
        assert!(frame(1300, "ni") == right);
        assert!(frame(1350, "ni") == down);
        assert!(frame(1400, "nih") == left);
        let rush = [
            frame(1500, "niha"),
            frame(1550, "niha"),
            frame(1600, "nihao"),
            frame(1650, "nihao"),
        ];
        for (i, pose) in rush.iter().enumerate() {
            assert!(pose != &left && pose != &right && pose != &down);
            assert!(!rush[..i].contains(pose));
        }
        assert!(frame(1700, "nihaos") == rush[0]);
        assert!(frame(2000, "nihaos") == down);
        assert!(frame(2050, "nihao") == left);
    }

    #[test]
    fn reject_broken_or_missing_stickers() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let mut bundle = Bundle::load(&root, "whale").unwrap();
        let mut m: Value = serde_json::from_str(&bundle.manifest).unwrap();
        for invalid in [
            json!(["watch-0.png"]),
            json!(["missing.png"]),
            json!(vec!["heart-0.png"; 9]),
        ] {
            m["commitFrames"] = invalid;
            let mut bad = bundle.clone();
            bad.manifest = m.to_string();
            assert!(bad.compile(None).is_err());
        }
        // The initial render uses the resting hands before the first timeout.
        let initial = "type-down.png";
        bundle.images.get_mut(initial).unwrap().bytes = (&b"\x89PNG\r\n\x1a\n"[..]).into();
        assert!(matches!(bundle.compile(None), Err(e) if e == "E_PNG"));
        bundle.images.remove(initial);
        assert!(bundle.compile(None).is_err());
    }
}

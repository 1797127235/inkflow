use crate::assets;
use crate::join::{COMMIT_FRAMES, COMMIT_SIDE, Config, H, MAX_CANDIDATES, Page, Panel, W};
use rune_psychoscript::Sources;
use serde_json::{Value, json};
use std::{fs, path::Path, time::Instant};
const ENTRY: &str = "themes/live/index.tsx";
fn library() -> Sources {
    Sources::new()
        .with("sdk/sdk.tsx", include_str!("../../../sdk/sdk.tsx"))
        .with("sdk/graphics.ts", include_str!("../../../sdk/graphics.ts"))
        .entry(ENTRY)
}
fn config(m: &Value) -> Result<Config, String> {
    let integer = |k: &str, lo: u64, hi: u64| -> Result<u64, String> {
        m[k].as_u64()
            .filter(|v| (lo..=hi).contains(v))
            .ok_or_else(|| format!("E_MANIFEST_{}", k.to_uppercase()))
    };
    integer("api", 2, 2)?;
    if m.get("requiresGpu").is_some_and(|v| !v.is_boolean()) {
        return Err("E_GPU".into());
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
            integer("maxTextWidth", 80, W as u64)? as f32
        } else {
            W as f32
        },
        center: m["center"].as_bool().ok_or("E_CENTER")?,
        fps: integer("fps", 0, 24)? as u32,
    })
}
pub use assets::safe_name;
pub use assets::read;
#[derive(Clone, PartialEq, Eq)]
pub struct Bundle {
    pub id: String,
    manifest: Value,
    files: Sources,
    images: assets::Images,
}
impl Bundle {
    pub fn draft(files: &Value) -> Result<Self, String> {
        let (manifest, images) = assets::sources(files)?;
        Ok(Self::from_sources("draft", files, manifest, images))
    }
    fn from_sources(id: &str, files: &Value, manifest: Value, images: assets::Images) -> Self {
        let mut sources = library();
        for (name, source) in files.as_object().unwrap() {
            if assets::module(name) {
                sources.insert(format!("themes/live/{name}"), source.as_str().unwrap().to_owned());
            }
        }
        Self {
            id: id.into(),
            manifest,
            files: sources,
            images,
        }
    }
    fn rescue() -> Self {
        Self {
            id: "builtin".into(),
            images: Default::default(),
            manifest: serde_json::from_str(include_str!("../../../themes/minimal/manifest.json")).unwrap(),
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
        let cached = previous.filter(|b| b.id == id).map(|b| &b.images);
        let (files, manifest, images) = assets::directory(&dir, cached)?;
        Ok(Self::from_sources(id, &files, manifest, images))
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
        if let Some(value) = self.manifest.get("commitFrames") {
            let names = value
                .as_array()
                .filter(|v| v.len() <= COMMIT_FRAMES)
                .ok_or("E_COMMIT_FRAMES")?;
            for name in names {
                let image = name
                    .as_str()
                    .and_then(|k| pixels.get(k))
                    .filter(|image| image.size() == (COMMIT_SIDE as u32, COMMIT_SIDE as u32))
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
    for n in 1..=MAX_CANDIDATES {
        let mut page = Page::sample_with_count(n);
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
        let m = &self.active.manifest;
        m["fps"].as_u64().unwrap_or(0).min(24) as u32
    }
    pub fn prefers_gpu(&self) -> bool {
        let m = &self.active.manifest;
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
    pub fn check(&mut self, root: &Path, page: Option<&Page>, id: &str) -> bool {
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
                // Never pass input to the previous script after a theme change.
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

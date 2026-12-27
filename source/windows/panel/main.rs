// The TSF DLL never loads Rune or runs theme scripts. A long-lived worker owns
// the renderer, and the host's stdin pipe bounds its lifetime.
use inkflow_panel::{
    assets,
    join::{Map, Page},
    surface::Painter,
    theme::{self, Bundle, Live},
};
use std::{
    fs,
    io::{self, Read},
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

#[cfg(windows)]
#[path = "../ipc/listener.rs"]
mod listener;
#[cfg(windows)]
mod server;

struct Themes {
    stock: PathBuf,
    user: PathBuf,
}

impl Themes {
    fn root(&self, id: &str) -> &Path {
        if theme::safe_name(id) && self.user.join("themes").join(id).is_dir() {
            &self.user
        } else {
            &self.stock
        }
    }
    fn active(&self) -> String {
        theme::read(&self.user.join("active"), 96)
            .map(|s| s.trim().to_owned())
            .unwrap_or_else(|_| "nocturne".to_owned())
    }
    fn check(&self, id: &str) -> Result<(), String> {
        let bundle = Bundle::load(self.root(id), id)?;
        Self::verify(&bundle, false)
    }
    fn verify(bundle: &Bundle, gpu: bool) -> Result<(), String> {
        let id = &bundle.id;
        let mut panel = bundle.compile_for(None, !gpu)?;
        theme::verify(&mut panel)?;
        let mut painter = if gpu {
            Painter::try_gpu(panel.cfg.height)?
        } else {
            Painter::new(true, panel.cfg.height)
        };
        let sample = Page::sample();
        let map = panel.present(&sample, 0.)?;
        let mut rgba = vec![0; map.width * map.height * 4];
        if !painter.draw(&mut panel, map.width, &mut rgba)
            || !rgba.chunks_exact(4).any(|p| p[3] > 0)
        {
            return Err(format!("{id}: paint failed"));
        }
        println!("{id} {}x{} OK", map.width, map.height);
        Ok(())
    }
    // Same manifest, tsx and optional modules as the Studio export format.
    // Validate before making a new theme visible to the worker.
    fn import(&self, id: &str, path: &Path) -> Result<(), String> {
        let dir = self.user.join("themes");
        let dest = dir.join(id);
        if !theme::safe_name(id) || dest.exists() || self.stock.join("themes").join(id).exists() {
            return Err("Choose a new theme ID".into());
        }
        let json = theme::read(path, assets::PACKAGE_LIMIT)?;
        let value: serde_json::Value =
            serde_json::from_str(json.trim_start_matches('\u{feff}')).map_err(|e| e.to_string())?;
        let mut files = match &value["modules"] {
            serde_json::Value::Null => serde_json::Map::new(),
            serde_json::Value::Object(m)
                if !m.contains_key("index.tsx") && !m.contains_key("manifest.json") =>
            {
                m.clone()
            }
            _ => return Err("E_MODULE_NAME".into()),
        };
        files.insert("manifest.json".into(), value["manifest"].to_string().into());
        files.insert("index.tsx".into(), value["tsx"].clone());
        let mut files = serde_json::Value::Object(files);
        assets::attach(&mut files, &value["assets"])?;
        let mut bundle = Bundle::draft(&files)?;
        bundle.id = id.into();
        Self::verify(&bundle, false)?;
        fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let tmp = dir.join(format!(".import-{}", std::process::id()));
        fs::create_dir(&tmp).map_err(|e| e.to_string())?;
        let write = || -> io::Result<()> {
            if !bundle.images().is_empty() {
                fs::create_dir(tmp.join("assets"))?;
                for (name, image) in bundle.images() {
                    fs::write(tmp.join("assets").join(name), &*image.bytes)?;
                }
            }
            for (name, text) in files.as_object().unwrap() {
                if name.starts_with(assets::PREFIX) {
                    continue;
                }
                fs::write(tmp.join(name), text.as_str().unwrap())?;
            }
            fs::rename(&tmp, &dest)
        };
        if let Err(e) = write() {
            let _ = fs::remove_dir_all(&tmp);
            return Err(e.to_string());
        }
        self.activate(id)
    }
    fn select(&self, id: &str) -> Result<(), String> {
        self.check(id)?;
        self.activate(id)
    }
    fn activate(&self, id: &str) -> Result<(), String> {
        fs::create_dir_all(&self.user).map_err(|e| e.to_string())?;
        let tmp = self.user.join(format!(".active-{}", std::process::id()));
        fs::write(&tmp, id)
            .and_then(|_| fs::rename(&tmp, self.user.join("active")))
            .map_err(|e| e.to_string())?;
        let _ = fs::write(self.user.join("studio/settings.changed"), id);
        Ok(())
    }
}

struct Render {
    themes: Themes,
    live: Live,
    painter: Painter,
    gpu: bool,
    gpu_failed: bool,
    check_at: Instant,
    fps: u32,
    revision: u64,
    scene_theme: String,
}

impl Render {
    fn new(themes: Themes) -> Self {
        let live = Live::new(true, true);
        Self {
            themes,
            painter: Painter::new(true, live.panel.cfg.height),
            live,
            gpu: false,
            gpu_failed: false,
            check_at: Instant::now(),
            fps: 0,
            revision: 0,
            scene_theme: String::new(),
        }
    }

    fn refresh(&mut self, page: &Page) {
        let now = Instant::now();
        if now < self.check_at {
            return;
        }
        self.check_at = now + Duration::from_millis(250);
        let id = if self.scene_theme.is_empty() {
            self.themes.active()
        } else {
            self.scene_theme.clone()
        };
        let root = self.themes.root(&id);
        let mut changed = self.live.check(root, Some(page), &id);
        let backend = std::env::var("INKFLOW_RENDERER").unwrap_or_else(|_| {
            theme::read(
                &self.themes.user.join("studio/applications.conf"),
                1_200_000,
            )
            .unwrap_or_default()
            .lines()
            .find_map(|line| line.strip_prefix("renderer=").map(str::to_owned))
            .unwrap_or_default()
        });
        let gpu =
            !self.gpu_failed && backend != "cpu" && (backend == "gpu" || self.live.prefers_gpu());
        if gpu != self.gpu {
            let painter = if gpu {
                match Painter::try_gpu(self.live.panel.cfg.height) {
                    Ok(p) => Some(p),
                    Err(_) => {
                        self.gpu_failed = true;
                        None
                    }
                }
            } else {
                Some(Painter::new(true, self.live.panel.cfg.height))
            };
            if let Some(painter) = painter {
                let mut next = Live::new(!gpu, true);
                next.check(root, Some(page), &id);
                self.live = next;
                self.painter = painter;
                self.gpu = gpu;
                changed = true;
            }
        }
        if changed {
            self.revision += 1;
            self.painter.reset();
            self.fps = self.live.animation_rate();
        }
    }

    fn draw(&mut self, page: &Page) -> Result<(Map, Vec<u8>), String> {
        let seconds = self.live.started.elapsed().as_secs_f64();
        let map = self.live.panel.present(page, seconds)?;
        let mut pixels = vec![0; map.width * map.height * 4];
        if !self
            .painter
            .draw(&mut self.live.panel, map.width, &mut pixels)
        {
            return Err("E_PAINT".into());
        }
        // UpdateLayeredWindow expects premultiplied BGRA.
        for px in pixels.chunks_exact_mut(4) {
            px.swap(0, 2);
        }
        Ok((map, pixels))
    }

    fn frame(&mut self, page: &Page, cached: Option<u64>) -> Result<Vec<u8>, String> {
        self.refresh(page);
        if self.fps == 0 && cached == Some(self.revision) {
            return Ok(Vec::new());
        }
        let (map, pixels) = self.draw(page).or_else(|e| {
            self.live.recover(&self.themes.user, page, &e);
            self.revision += 1;
            self.painter.reset();
            self.fps = self.live.animation_rate();
            self.draw(page)
        })?;
        // The high byte of the backend word counts optional 64x64 BGRA
        // decoration frames. Keep the existing pipe's total size bound.
        let mut frames = self.live.panel.commit_frames.as_slice();
        if pixels.len() + 10 * map.bands.len() + frames.len() > 1152 * 384 * 4 + 1200 * 10 {
            frames = &[];
        }
        let mut output =
            Vec::with_capacity(16 + 10 * map.bands.len() + pixels.len() + frames.len());
        // LE u16 words followed by tightly packed premultiplied pixels.
        for n in [
            map.width,
            map.height,
            self.fps as usize,
            self.live.panel.cfg.center as usize,
            self.gpu as usize | ((frames.len() / inkflow_panel::join::COMMIT_BYTES) << 8),
            map.bands.len(),
        ]
        .into_iter()
        .chain(map.bands.into_iter().flatten())
        {
            output.extend_from_slice(&(n as u16).to_le_bytes());
        }
        output.extend_from_slice(&pixels);
        output.extend_from_slice(frames);
        Ok(output)
    }
}

fn main() -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let themes = Themes {
        stock: exe.parent().unwrap().to_owned(),
        user: PathBuf::from(std::env::var_os("LOCALAPPDATA").ok_or("missing LOCALAPPDATA")?)
            .join("InkFlow"),
    };
    let args: Vec<_> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        #[cfg(windows)]
        Some("--serve") => {
            std::thread::spawn(|| {
                let _ = io::stdin().read(&mut [0]);
                std::process::exit(0);
            });
            server::run(Render::new(themes)).map_err(|e| e.to_string())
        }
        Some("--thumbnail") if args.len() == 2 => {
            let id = &args[1];
            inkflow_panel::surface::thumbnail(&Bundle::load(themes.root(id), id)?)
        }
        Some("--check-gpu") if args.len() == 2 => {
            let id = &args[1];
            Themes::verify(&Bundle::load(themes.root(id), id)?, true)
        }
        Some("--check") if args.len() > 1 => {
            for id in &args[1..] {
                themes.check(id)?;
            }
            Ok(())
        }
        Some("--select") if args.len() == 2 => themes.select(&args[1]),
        Some("--import") if args.len() == 3 => themes.import(&args[1], Path::new(&args[2])),
        Some("--list") => {
            let active = themes.active();
            for root in [&themes.stock, &themes.user] {
                for dir in fs::read_dir(root.join("themes"))
                    .into_iter()
                    .flatten()
                    .flatten()
                {
                    let id = dir.file_name().to_string_lossy().to_string();
                    if theme::safe_name(&id)
                        && root == themes.root(&id)
                        && let Ok(m) = theme::read(&dir.path().join("manifest.json"), 4096)
                        && let Ok(value) = serde_json::from_str::<serde_json::Value>(&m)
                    {
                        println!(
                            "{} {id:<16} {}",
                            if id == active { "*" } else { " " },
                            value["name"].as_str().unwrap_or("?")
                        );
                    }
                }
            }
            Ok(())
        }
        _ => Err(
            "usage: InkFlow-Panel --list | --check ID... | --check-gpu ID | --select ID | --import ID FILE".into(),
        ),
    }
}

#[test]
fn import_and_reload() {
    let temp = std::env::temp_dir().join(format!("inkflow-themes-{}", std::process::id()));
    fs::create_dir(&temp).unwrap();
    let themes = Themes {
        user: temp.join("user"),
        stock: temp.join("stock"),
    };
    let export = temp.join("example.json");
    fs::write(&export, include_str!("../../../docs/moonrise.json")).unwrap();
    assert!(themes.import("../bad", &export).is_err());
    themes.import("sample", &export).unwrap();
    assert!(themes.import("sample", &export).is_err());
    assert_eq!(themes.active(), "sample");
    let entry = themes.user.join("themes/sample/index.tsx");
    let mut render = Render::new(themes);
    render.gpu_failed = true; // deterministic CPU path, even on a GPU host
    let page = Page::sample();
    let original = render.frame(&page, None).unwrap();
    assert!(!original.is_empty());
    let revision = Some(render.revision);
    assert!(render.frame(&page, revision).unwrap().is_empty());

    fs::write(&entry, "export default ???").unwrap();
    render.check_at = Instant::now();
    assert!(render.frame(&page, revision).unwrap().is_empty());
    assert_eq!(render.frame(&page, None).unwrap(), original);
    fs::write(&entry, include_str!("../../../themes/nocturne/index.tsx")).unwrap();
    render.check_at = Instant::now();
    let next = render.frame(&page, revision).unwrap();
    assert!(!next.is_empty() && next != original);

    fs::write(&entry, include_str!("../../../themes/cyber/index.tsx")).unwrap();
    fs::write(
        entry.with_file_name("manifest.json"),
        include_str!("../../../themes/cyber/manifest.json"),
    )
    .unwrap();
    render.check_at = Instant::now();
    let animated = render.frame(&page, None).unwrap();
    assert_eq!(render.fps, 18);
    render.live.started -= Duration::from_millis(350);
    let later = render.frame(&page, Some(render.revision)).unwrap();
    assert!(!later.is_empty() && later != animated);
    fs::remove_dir_all(&temp).unwrap();
}

// The TSF DLL never loads Rune or runs theme scripts. A long-lived worker owns
// the renderer, and the host's stdin pipe bounds its lifetime.
use inkflow_panel::{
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
        }
    }

    fn refresh(&mut self, page: &Page) {
        let now = Instant::now();
        if now < self.check_at {
            return;
        }
        self.check_at = now + Duration::from_millis(250);
        let id = self.themes.active();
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
        if pixels.len() + 10 * map.bands.len() + frames.len() > inkflow_panel::join::W * inkflow_panel::join::H * 4 + inkflow_panel::join::BANDS * 10 {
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
        _ => Err(
            "usage: InkFlow-Panel --check ID... | --check-gpu ID".into(),
        ),
    }
}

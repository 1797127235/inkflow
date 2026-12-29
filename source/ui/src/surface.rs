use crate::join::Panel;
use rune::{
    gpu,
    render::{Gpu, OFFSCREEN_FORMAT, Offscreen, Renderer},
};
use rune_staging::Readback;

// Keep the full SDK layout viewport. Only transfer the occupied band to
// the CPU, rounded up to a reusable size, and copy directly into the slot.
pub struct Surface {
    target: Offscreen,
    bank: Option<(usize, Readback)>,
}
impl Surface {
    pub fn new(gpu: &Gpu, width: usize, height: usize) -> Self {
        let texture = gpu.device.create_texture(&gpu::TextureDescriptor {
            label: Some("candidate viewport"),
            size: gpu::Extent3d {
                width: width as u32,
                height: height as u32,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: gpu::TextureDimension::D2,
            format: OFFSCREEN_FORMAT,
            usage: gpu::TextureUsages::RENDER_ATTACHMENT | gpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        Self {
            target: Offscreen::from_texture(texture),
            bank: None,
        }
    }
    pub fn draw(
        &mut self,
        gpu: &Gpu,
        renderer: &mut Renderer,
        panel: &mut Panel,
        width: usize,
        dst: &mut [u8],
    ) {
        let band = width.next_multiple_of(64).min(self.target.width as usize);
        if self.bank.as_ref().is_none_or(|(w, _)| *w < band) {
            self.bank = Some((
                band,
                Readback::new(
                    &gpu.device,
                    "candidate pixels",
                    band as u32,
                    self.target.height,
                    4,
                ),
            ));
        }
        let bank = &self.bank.as_ref().unwrap().1;
        panel.draw_band(gpu, renderer, &self.target, bank);
        let buffer = bank.buffer();
        buffer.slice(..).map_async(gpu::MapMode::Read, |_| {});
        gpu::health::poll(&gpu.device, gpu::PollType::wait_indefinitely()).expect("candidate GPU");
        {
            let data = buffer
                .slice(..)
                .get_mapped_range()
                .expect("candidate pixels");
            for (out, row) in dst
                .chunks_exact_mut(width * 4)
                .zip(data.chunks_exact(bank.padded_row() as usize))
            {
                out.copy_from_slice(&row[..width * 4]);
            }
        }
        buffer.unmap();
    }
}

use rune::render::cpu_boot::CpuPainter;

pub enum Painter {
    Static(Box<CpuPainter>, Vec<u8>),
    Animated(Box<(Gpu, Renderer, Surface)>),
}
impl Painter {
    pub fn new(cpu: bool, height: usize) -> Self {
        if cpu {
            return Self::Static(Box::new(CpuPainter::new(1)), Vec::new());
        }
        let gpu = Gpu::headless();
        let renderer = Renderer::new(&gpu.device, OFFSCREEN_FORMAT);
        let surface = Surface::new(&gpu, 1, height);
        Self::Animated(Box::new((gpu, renderer, surface)))
    }
    pub fn try_gpu(height: usize) -> Result<Self, String> {
        let gpu = Gpu::try_new(Gpu::instance(), None)?;
        let renderer = Renderer::try_new(&gpu.device, OFFSCREEN_FORMAT)?;
        let surface = Surface::new(&gpu, 1, height);
        Ok(Self::Animated(Box::new((gpu, renderer, surface))))
    }
    // Discard transient pixels without tearing down the renderer, font
    // atlas, GPU device, or the currently loaded theme.
    pub fn trim(&mut self) {
        match self {
            Self::Static(painter, canvas) => {
                painter.forget();
                *canvas = Vec::new();
            }
            Self::Animated(target) => target.2.bank = Default::default(),
        }
    }
    pub fn reset(&mut self) {
        if let Self::Static(painter, canvas) = self {
            painter.forget();
            canvas.clear();
        }
    }
    pub fn draw(&mut self, panel: &mut Panel, width: usize, dst: &mut [u8]) -> bool {
        let height = panel.cfg.height;
        match self {
            Self::Static(painter, canvas) => {
                canvas.resize(panel.cfg.width * height * 4, 0);
                if let Err(reason) = panel.draw_static(painter, canvas) {
                    if std::env::var_os("INKFLOW_PRIVATE_TEST").is_some() {
                        eprintln!("InkFlow CPU paint: {reason:?}");
                    }
                    painter.forget();
                    return false;
                }
                for (out, row) in dst
                    .chunks_exact_mut(width * 4)
                    .zip(canvas.chunks_exact(panel.cfg.width * 4))
                {
                    for (a, b) in out.chunks_exact_mut(4).zip(row.chunks_exact(4)) {
                        a.copy_from_slice(&[b[2], b[1], b[0], b[3]]);
                    }
                }
            }
            Self::Animated(target) => {
                let (gpu, renderer, surface) = target.as_mut();
                if surface.target.height as usize != height
                    || surface.target.width as usize != panel.cfg.width
                {
                    *surface = Surface::new(gpu, panel.cfg.width, height)
                }
                surface.draw(gpu, renderer, panel, width, dst);
            }
        }
        true
    }
}

// A settings preview is a single frame rendered in the isolated draft checker.
// The reply is a pair of little-endian dimensions followed by straight RGBA8.
pub fn thumbnail(bundle: &crate::theme::Bundle) -> Result<(), String> {
    use std::io::Write;
    let page = crate::join::Page {
        raw: "chun".into(),
        words: ["春", "纯", "唇", "淳", "醇"].map(String::from).to_vec(),
        ..crate::join::Page::sample()
    };
    let mut panel = bundle.compile_for(Some(&page), true)?;
    let map = panel.present(&page, 0.25)?;
    let (w, h) = (map.width, map.height);
    let mut pixels = vec![0; w * h * 4];
    if !Painter::new(true, h).draw(&mut panel, w, &mut pixels) {
        return Err("E_THUMBNAIL".into());
    }
    for pixel in pixels.chunks_exact_mut(4) {
        let a = pixel[3] as u32;
        if a > 0 && a < 255 {
            for channel in &mut pixel[..3] {
                *channel = ((*channel as u32 * 255 + a / 2) / a).min(255) as u8;
            }
        }
    }
    let mut out = std::io::stdout().lock();
    out.write_all(&(w as u32).to_le_bytes())
        .and_then(|_| out.write_all(&(h as u32).to_le_bytes()))
        .and_then(|_| out.write_all(&pixels))
        .map_err(|e| e.to_string())
}

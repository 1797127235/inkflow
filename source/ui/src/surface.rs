use inkflow_panel::join::{Panel, W};
use rune::{
    gpu,
    render::{Gpu, OFFSCREEN_FORMAT, Offscreen, Renderer},
};
use rune_staging::Readback;

// Keep the full SDK layout viewport. Only transfer the occupied band to
// the CPU, rounded up to a reusable size, and copy directly into the slot.
pub struct Surface {
    target: Offscreen,
    banks: [Option<Readback>; 3],
}
impl Surface {
    pub fn new(gpu: &Gpu, height: usize) -> Self {
        let texture = gpu.device.create_texture(&gpu::TextureDescriptor {
            label: Some("candidate viewport"),
            size: gpu::Extent3d {
                width: W as u32,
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
            banks: Default::default(),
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
        const BAND: usize = W / 3;
        let index = (width - 1) / BAND;
        let bank = self.banks[index].get_or_insert_with(|| {
            Readback::new(
                &gpu.device,
                "candidate pixels",
                ((index + 1) * BAND) as u32,
                self.target.height,
                4,
            )
        });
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

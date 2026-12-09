//! Off-screen rendering for render tests and screenshots (no window).

use crate::actions::Action;
use crate::app::Core;
use crate::game::World;
use crate::gpu::{texture, Gpu};
use crate::render::Renderer;
use crate::screens::Screen;

pub struct Headless {
    pub gpu: Gpu,
    pub renderer: Renderer,
    pub core: Core,
    pub size: (u32, u32),
    pub dpr: f32,
}

pub const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

impl Headless {
    pub fn new(size: (u32, u32), dpr: f32) -> Result<Headless, String> {
        let world = World::load()?;
        let backends = match std::env::var("TIDEMARK_BACKEND").ok().as_deref() {
            Some("gl") => wgpu::Backends::GL,
            Some("vulkan") => wgpu::Backends::VULKAN,
            _ => wgpu::Backends::all(),
        };
        let (gpu, _) = Gpu::new(backends, None, None)?;
        let logical = [size.0 as f32 / dpr, size.1 as f32 / dpr];
        let mut core = Core::new(world, logical, dpr);
        core.resize(logical, dpr, [0.0; 4]);
        let renderer = Renderer::new(&gpu, FORMAT, size, &core.world.pack, core.state());
        Ok(Headless {
            gpu,
            renderer,
            core,
            size,
            dpr,
        })
    }

    /// Run animations to completion (bounded) so the frame is settled.
    pub fn settle(&mut self) {
        for _ in 0..240 {
            if !self.core.tick(1.0 / 60.0) && !self.core.camera.is_animating() {
                break;
            }
        }
        self.core.ui.toast = None;
    }

    pub fn action(&mut self, a: Action) {
        self.core.action(a);
        self.settle();
    }

    /// Render one frame and return RGBA8 pixels.
    pub fn frame(&mut self) -> Vec<u8> {
        let (w, h) = self.size;
        let (tex, view) = texture(
            &self.gpu.device,
            "headless out",
            self.size,
            FORMAT,
            1,
            wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        );
        let logical = [w as f32 / self.dpr, h as f32 / self.dpr];
        self.core
            .render(&self.gpu, &mut self.renderer, &view, logical, self.dpr);
        // render again so text atlas growth / lazily created buffers settle
        self.core
            .render(&self.gpu, &mut self.renderer, &view, logical, self.dpr);
        let row = (w * 4).div_ceil(256) * 256;
        let buf = self.gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("readback"),
            size: (row * h) as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut enc = self.gpu.device.create_command_encoder(&Default::default());
        enc.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &tex,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: Default::default(),
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &buf,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(row),
                    rows_per_image: Some(h),
                },
            },
            wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
        );
        self.gpu.queue.submit(Some(enc.finish()));
        let slice = buf.slice(..);
        slice.map_async(wgpu::MapMode::Read, |r| r.expect("map readback"));
        self.gpu
            .device
            .poll(wgpu::PollType::wait_indefinitely())
            .expect("poll");
        let data = slice.get_mapped_range().expect("mapped range");
        let mut out = Vec::with_capacity((w * h * 4) as usize);
        for y in 0..h {
            let s = (y * row) as usize;
            out.extend_from_slice(&data[s..s + (w * 4) as usize]);
        }
        out
    }

    pub fn screen(&self) -> Screen {
        self.core.ui.screen
    }
}

#[cfg(not(target_os = "android"))]
pub fn write_png(path: &std::path::Path, size: (u32, u32), rgba: &[u8]) -> Result<(), String> {
    let f = std::fs::File::create(path).map_err(|e| e.to_string())?;
    let mut enc = png::Encoder::new(std::io::BufWriter::new(f), size.0, size.1);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    let mut w = enc.write_header().map_err(|e| e.to_string())?;
    w.write_image_data(rgba).map_err(|e| e.to_string())
}

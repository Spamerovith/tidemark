//! Frame composition: map scene -> blur -> composite + UI.

use tidemark_core::pack::WorldPack;
use tidemark_core::state::MapState;

use crate::gpu::{Gpu, Post, Targets};
use crate::map_gfx::{MapFrame, MapGfx};
use crate::ui::icons::IconCache;
use crate::ui::text::{TextItem, TextSys};
use crate::ui::{theme, Layer, UiGfx, LAYERS};

pub struct Renderer {
    pub format: wgpu::TextureFormat,
    pub samples: u32,
    post: Post,
    targets: Targets,
    pub map: MapGfx,
    ui: UiGfx,
    pub text: TextSys,
    pub icons: IconCache,
}

/// What to draw this frame.
pub struct FrameDesc<'a> {
    pub map: MapFrame<'a>,
    pub labels: &'a [TextItem],
    /// Composite brightness / saturation of the map (menu background is dimmed).
    pub brightness: f32,
    pub saturation: f32,
    pub layers: &'a [Layer],
}

impl Renderer {
    pub fn new(
        gpu: &Gpu,
        format: wgpu::TextureFormat,
        size: (u32, u32),
        pack: &WorldPack,
        state: &MapState,
    ) -> Renderer {
        let samples = gpu.msaa_for(format);
        log::info!(
            "renderer: {format:?}, MSAA x{samples}, {}x{}",
            size.0,
            size.1
        );
        let post = Post::new(&gpu.device, format, samples);
        let targets = post.targets(&gpu.device, size);
        let map = MapGfx::new(&gpu.device, &gpu.queue, format, samples, pack, state);
        let mut ui = UiGfx::new(&gpu.device, format, samples);
        ui.set_backdrop(&gpu.device, &targets.blurred, post.sampler());
        let text = TextSys::new(&gpu.device, &gpu.queue, format, samples, LAYERS + 1);
        Renderer {
            format,
            samples,
            post,
            targets,
            map,
            ui,
            text,
            icons: IconCache::default(),
        }
    }

    pub fn size(&self) -> (u32, u32) {
        self.targets.size
    }

    pub fn resize(&mut self, gpu: &Gpu, size: (u32, u32)) {
        if size == self.targets.size || size.0 == 0 || size.1 == 0 {
            return;
        }
        self.targets = self.post.targets(&gpu.device, size);
        self.ui
            .set_backdrop(&gpu.device, &self.targets.blurred, self.post.sampler());
    }

    pub fn render(&mut self, gpu: &Gpu, out: &wgpu::TextureView, f: &FrameDesc) {
        let (device, queue) = (&gpu.device, &gpu.queue);
        let size = self.targets.size;
        self.map.prepare(queue, &f.map);
        self.text.prepare(device, queue, 0, size, f.labels);
        self.ui
            .prepare(device, queue, &mut self.text, size, f.layers);

        let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("frame"),
        });
        {
            let o = theme::OCEAN;
            let (view, resolve) = match &self.targets.msaa {
                Some(m) => (m, Some(&self.targets.scene)),
                None => (&self.targets.scene, None),
            };
            let store = if resolve.is_some() {
                wgpu::StoreOp::Discard
            } else {
                wgpu::StoreOp::Store
            };
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("scene"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view,
                    depth_slice: None,
                    resolve_target: resolve,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: o[0] as f64,
                            g: o[1] as f64,
                            b: o[2] as f64,
                            a: 1.0,
                        }),
                        store,
                    },
                })],
                ..Default::default()
            });
            self.map.draw(&mut pass, f.map.camera);
            self.text.render(0, &mut pass);
        }
        self.post.blur(device, queue, &mut enc, &self.targets);
        {
            let (view, resolve, store) = match &self.targets.msaa {
                Some(m) => (m, Some(out), wgpu::StoreOp::Discard),
                None => (out, None, wgpu::StoreOp::Store),
            };
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("final"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view,
                    depth_slice: None,
                    resolve_target: resolve,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store,
                    },
                })],
                ..Default::default()
            });
            self.post.composite(
                device,
                queue,
                &mut pass,
                &self.targets,
                f.brightness,
                f.saturation,
            );
            self.ui.render(&mut pass, &self.text);
        }
        queue.submit(Some(enc.finish()));
        self.text.end_frame();
    }
}

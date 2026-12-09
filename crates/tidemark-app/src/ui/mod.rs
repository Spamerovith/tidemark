//! Own UI toolkit on wgpu: draw lists, glass panels, icons, text, layout.

pub mod icons;
pub mod layout;
pub mod text;

use wgpu::util::DeviceExt;

use icons::{Icon, IconCache, IconMesh};
use text::{TextItem, TextSys};

pub type Rgba = [f32; 4];

pub const fn rgb8(c: [u8; 3], a: f32) -> Rgba {
    [
        c[0] as f32 / 255.0,
        c[1] as f32 / 255.0,
        c[2] as f32 / 255.0,
        a,
    ]
}

pub fn with_alpha(c: Rgba, a: f32) -> Rgba {
    [c[0], c[1], c[2], c[3] * a]
}

/// Design tokens of "Midnight Atlas".
pub mod theme {
    use super::{rgb8, Rgba};
    use tidemark_core::palette;

    pub const OCEAN: Rgba = rgb8(palette::OCEAN, 1.0);
    pub const ACCENT: Rgba = rgb8(palette::ACCENT, 1.0);
    pub const ACCENT_INK: Rgba = rgb8(palette::ACCENT_INK, 1.0);
    pub const TEXT: Rgba = rgb8(palette::TEXT, 1.0);
    pub const TEXT_DIM: Rgba = rgb8(palette::TEXT_DIM, 1.0);
    /// Glass panel tint rgba(13,21,37,.64).
    pub const GLASS: Rgba = [13.0 / 255.0, 21.0 / 255.0, 37.0 / 255.0, 0.64];
    /// Glass border rgba(255,255,255,.09).
    pub const GLASS_BORDER: Rgba = [1.0, 1.0, 1.0, 0.09];
    /// Secondary button fill rgba(255,255,255,.06) and border .1.
    pub const BUTTON: Rgba = [1.0, 1.0, 1.0, 0.06];
    pub const BUTTON_BORDER: Rgba = [1.0, 1.0, 1.0, 0.10];
    pub const SHADOW: Rgba = [0.0, 0.0, 0.0, 0.35];
    pub const DANGER: Rgba = [0.93, 0.45, 0.42, 1.0];
}

#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Quad {
    pub rect: [f32; 4],
    /// radius, border width, kind, softness
    pub params: [f32; 4],
    pub fill: Rgba,
    pub border: Rgba,
    pub fill2: Rgba,
}

pub const KIND_SOLID: f32 = 0.0;
pub const KIND_GLASS: f32 = 1.0;
pub const KIND_SHADOW: f32 = 2.0;
pub const KIND_GRADIENT: f32 = 3.0;

impl Quad {
    pub fn solid(rect: [f32; 4], radius: f32, fill: Rgba) -> Quad {
        Quad {
            rect,
            params: [radius, 0.0, KIND_SOLID, 0.0],
            fill,
            border: [0.0; 4],
            fill2: [0.0; 4],
        }
    }
    pub fn glass(rect: [f32; 4], radius: f32, border_w: f32) -> Quad {
        Quad {
            rect,
            params: [radius, border_w, KIND_GLASS, 0.0],
            fill: theme::GLASS,
            border: theme::GLASS_BORDER,
            // fill2.a is the panel opacity for glass
            fill2: [0.0, 0.0, 0.0, 1.0],
        }
    }
    pub fn shadow(rect: [f32; 4], radius: f32, soft: f32, color: Rgba) -> Quad {
        Quad {
            rect,
            params: [radius, 0.0, KIND_SHADOW, soft],
            fill: color,
            border: [0.0; 4],
            fill2: [0.0; 4],
        }
    }
    pub fn gradient(rect: [f32; 4], top: Rgba, bottom: Rgba) -> Quad {
        Quad {
            rect,
            params: [0.0, 0.0, KIND_GRADIENT, 0.0],
            fill: top,
            border: [0.0; 4],
            fill2: bottom,
        }
    }
    pub fn with_border(mut self, w: f32, c: Rgba) -> Quad {
        self.params[1] = w;
        self.border = c;
        self
    }
    /// Multiply all alphas (fade).
    pub fn faded(mut self, a: f32) -> Quad {
        // glass keeps its tint strength in fill.a; its opacity is fill2.a
        if self.params[2] != KIND_GLASS {
            self.fill[3] *= a;
        }
        self.border[3] *= a;
        self.fill2[3] *= a;
        self
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub struct TriVert {
    pub p: [f32; 2],
    pub color: Rgba,
}

/// One drawing layer: quads, then triangles (icons), then text.
#[derive(Default)]
pub struct Layer {
    pub quads: Vec<Quad>,
    pub tris: Vec<TriVert>,
    pub texts: Vec<TextItem>,
}

impl Layer {
    pub fn mesh(&mut self, m: &IconMesh, at: [f32; 2], scale: f32, color: Rgba) {
        for &i in &m.idx {
            let v = m.verts[i as usize];
            self.tris.push(TriVert {
                p: [at[0] + v[0] * scale, at[1] + v[1] * scale],
                color,
            });
        }
    }

    pub fn icon(
        &mut self,
        cache: &mut IconCache,
        icon: Icon,
        at: [f32; 2],
        size: f32,
        stroke: f32,
        color: Rgba,
    ) {
        let m = cache.get(icon, size, stroke);
        for &i in &m.idx {
            let v = m.verts[i as usize];
            self.tris.push(TriVert {
                p: [at[0] + v[0], at[1] + v[1]],
                color,
            });
        }
    }

    pub fn clear(&mut self) {
        self.quads.clear();
        self.tris.clear();
        self.texts.clear();
    }
}

pub const LAYERS: usize = 4;

pub struct UiGfx {
    quad_pipe: wgpu::RenderPipeline,
    tri_pipe: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    screen_buf: wgpu::Buffer,
    bind: Option<wgpu::BindGroup>,
    buffers: Vec<(Option<wgpu::Buffer>, Option<wgpu::Buffer>)>,
    counts: Vec<(u32, u32)>,
}

impl UiGfx {
    pub fn new(device: &wgpu::Device, format: wgpu::TextureFormat, samples: u32) -> UiGfx {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("ui"),
            source: wgpu::ShaderSource::Wgsl(include_str!("../shaders/ui.wgsl").into()),
        });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("ui"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("ui"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let target = [Some(wgpu::ColorTargetState {
            format,
            blend: Some(wgpu::BlendState::ALPHA_BLENDING),
            write_mask: wgpu::ColorWrites::ALL,
        })];
        let ms = wgpu::MultisampleState {
            count: samples,
            ..Default::default()
        };
        let quad_pipe = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("ui quads"),
            layout: Some(&pl),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_quad"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<Quad>() as u64,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &wgpu::vertex_attr_array![0 => Float32x4, 1 => Float32x4, 2 => Float32x4, 3 => Float32x4, 4 => Float32x4],
                })],
            },
            primitive: Default::default(),
            depth_stencil: None,
            multisample: ms,
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_quad"),
                compilation_options: Default::default(),
                targets: &target,
            }),
            multiview_mask: None,
            cache: None,
        });
        let tri_pipe = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("ui tris"),
            layout: Some(&pl),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_tri"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<TriVert>() as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32x4],
                })],
            },
            primitive: Default::default(),
            depth_stencil: None,
            multisample: ms,
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_tri"),
                compilation_options: Default::default(),
                targets: &target,
            }),
            multiview_mask: None,
            cache: None,
        });
        let screen_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("ui screen"),
            contents: &[0u8; 16],
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        UiGfx {
            quad_pipe,
            tri_pipe,
            layout,
            screen_buf,
            bind: None,
            buffers: (0..LAYERS).map(|_| (None, None)).collect(),
            counts: vec![(0, 0); LAYERS],
        }
    }

    /// Rebind the blurred backdrop (after a resize).
    pub fn set_backdrop(
        &mut self,
        device: &wgpu::Device,
        blurred: &wgpu::TextureView,
        sampler: &wgpu::Sampler,
    ) {
        self.bind = Some(device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("ui"),
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: self.screen_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(blurred),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(sampler),
                },
            ],
        }));
    }

    fn upload(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        slot: &mut Option<wgpu::Buffer>,
        data: &[u8],
    ) {
        if data.is_empty() {
            return;
        }
        let need = (data.len() as u64).next_power_of_two().max(1024);
        if slot.as_ref().map(|b| b.size() < need).unwrap_or(true) {
            *slot = Some(device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("ui"),
                size: need,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }));
        }
        queue.write_buffer(slot.as_ref().unwrap(), 0, data);
    }

    pub fn prepare(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        text: &mut TextSys,
        size: (u32, u32),
        layers: &[Layer],
    ) {
        queue.write_buffer(
            &self.screen_buf,
            0,
            bytemuck::cast_slice(&[size.0 as f32, size.1 as f32, 0.0, 0.0]),
        );
        for (i, l) in layers.iter().enumerate().take(LAYERS) {
            let (qb, tb) = &mut self.buffers[i];
            Self::upload(device, queue, qb, bytemuck::cast_slice(&l.quads));
            Self::upload(device, queue, tb, bytemuck::cast_slice(&l.tris));
            self.counts[i] = (l.quads.len() as u32, l.tris.len() as u32);
            text.prepare(device, queue, i + 1, size, &l.texts);
        }
        for (i, c) in self.counts.iter_mut().enumerate().skip(layers.len()) {
            *c = (0, 0);
            text.prepare(device, queue, i + 1, size, &[]);
        }
    }

    pub fn render(&self, pass: &mut wgpu::RenderPass<'_>, text: &TextSys) {
        let Some(bind) = &self.bind else { return };
        for i in 0..LAYERS {
            let (nq, nt) = self.counts[i];
            if nq > 0 {
                pass.set_pipeline(&self.quad_pipe);
                pass.set_bind_group(0, bind, &[]);
                pass.set_vertex_buffer(0, self.buffers[i].0.as_ref().unwrap().slice(..));
                pass.draw(0..6, 0..nq);
            }
            if nt > 0 {
                pass.set_pipeline(&self.tri_pipe);
                pass.set_bind_group(0, bind, &[]);
                pass.set_vertex_buffer(0, self.buffers[i].1.as_ref().unwrap().slice(..));
                pass.draw(0..nt, 0..1);
            }
            text.render(i + 1, pass);
        }
    }
}

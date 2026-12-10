//! GPU side of the map: province fills, border lines, selection outline.

use std::collections::HashMap;

use tidemark_core::geom::P2;
use tidemark_core::pack::{WorldPack, NO_COUNTRY};
use tidemark_core::palette;
use tidemark_core::state::MapState;
use wgpu::util::DeviceExt;

use crate::camera::Camera;

pub const TEX_W: u32 = 2048;
const NONE: u32 = u32::MAX;
/// Country fills are drawn at this opacity over the ocean (design A).
pub const FILL_OPACITY: f32 = 0.55;

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct FillVert {
    p: [f32; 2],
    prov: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub struct LineVert {
    pub p: [f32; 2],
    pub miter: [f32; 2],
    pub side: f32,
    pub ab: [u32; 2],
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct ViewUniform {
    scale: [f32; 2],
    offset: [f32; 2],
    upp: f32,
    wrap0: f32,
    dpr: f32,
    prov_alpha: f32,
    selected: u32,
    flash: u32,
    flash_t: f32,
    time: f32,
    accent: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct PassUniform {
    mode: u32,
    pulse: f32,
    _p: [f32; 2],
}

struct Mesh {
    vb: wgpu::Buffer,
    ib: wgpu::Buffer,
    n: u32,
}

struct LodGpu {
    tolerance: f32,
    fill: Mesh,
    lines: Mesh,
}

/// Per-frame map drawing parameters.
pub struct MapFrame<'a> {
    pub camera: &'a Camera,
    pub selected: Option<u32>,
    pub flash: Option<(u32, f32)>,
    pub time: f32,
    /// 0..1 strength of the selection glow pulse.
    pub pulse: f32,
    pub show_province_borders: bool,
}

/// Border segments one front can follow, and fronts shown at once.
pub const MAX_SEGMENTS: usize = 32;
const MAX_FRONTS: usize = 1024;

/// A front inside a province: everything closer than `radius` to one of the
/// `segments` (x1, y1, x2, y2) belongs to the attacker.
#[derive(Clone, Debug)]
pub struct FrontShape {
    pub province: u32,
    pub attacker: u16,
    pub radius: f32,
    pub segments: Vec<[f32; 4]>,
}

/// Per (province, attacker): its front segments and how deep it is.
pub type FrontCache = HashMap<(u32, u16), (Vec<[f32; 4]>, f32)>;

pub struct MapGfx {
    fill_pipe: wgpu::RenderPipeline,
    line_pipe: wgpu::RenderPipeline,
    view_buf: wgpu::Buffer,
    pass_buf: wgpu::Buffer,
    pass_stride: u32,
    bind0: wgpu::BindGroup,
    bind1: wgpu::BindGroup,
    color_tex: wgpu::Texture,
    owner_tex: wgpu::Texture,
    capture_tex: wgpu::Texture,
    /// Per province: advance direction, front position, attacker colour + 1.
    captures: Vec<[f32; 4]>,
    /// Provinces with a front in them.
    captured: Vec<u32>,
    /// Border segments of the fronts, one row per front.
    segment_tex: wgpu::Texture,
    segments: Vec<[f32; 4]>,
    lods: Vec<LodGpu>,
    selection: Option<(u32, Mesh)>,
    /// Per country: 1 the player, 2 at war with the player.
    pub sides: Vec<u8>,
    /// Provinces being fought over (sorted).
    pub marked: Vec<u32>,
    colors: Vec<[u8; 4]>,
    owners: Vec<u32>,
}

/// Fill colour of a province: country colour over the ocean, or bare land.
pub fn fill_color(owner: u16, state: &MapState) -> [u8; 4] {
    if owner == NO_COUNTRY {
        let l = palette::LAND;
        return [l[0], l[1], l[2], 255];
    }
    let c = state.countries[owner as usize].color;
    let o = palette::OCEAN;
    let mix = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * FILL_OPACITY).round() as u8;
    [mix(o[0], c[0]), mix(o[1], c[1]), mix(o[2], c[2]), 255]
}

fn tint(c: &mut [u8; 4], to: [u8; 3], k: f32) {
    for i in 0..3 {
        c[i] = (c[i] as f32 + (to[i] as f32 - c[i] as f32) * k).round() as u8;
    }
}

/// Expand polylines into a triangle mesh with per-vertex miter vectors.
/// Each input is `(points, a, b)`; a polyline whose first and last points
/// coincide is treated as closed.
pub fn build_lines<'a>(
    arcs: impl Iterator<Item = (&'a [P2], u32, u32)>,
) -> (Vec<LineVert>, Vec<u32>) {
    let mut v = Vec::new();
    let mut idx = Vec::new();
    let mut pts: Vec<P2> = Vec::new();
    for (src, a, b) in arcs {
        pts.clear();
        for p in src {
            if pts.last() != Some(p) {
                pts.push(*p);
            }
        }
        let n = pts.len();
        if n < 2 {
            continue;
        }
        let closed = n > 2 && pts[0] == pts[n - 1];
        let base = v.len() as u32;
        for i in 0..n {
            let prev = if i > 0 {
                Some(pts[i - 1])
            } else if closed {
                Some(pts[n - 2])
            } else {
                None
            };
            let next = if i + 1 < n {
                Some(pts[i + 1])
            } else if closed {
                Some(pts[1])
            } else {
                None
            };
            let p = pts[i];
            let nrm = |d: [f32; 2]| {
                let l = (d[0] * d[0] + d[1] * d[1]).sqrt().max(1e-12);
                [-d[1] / l, d[0] / l]
            };
            let n0 = prev.map(|q| nrm([p[0] - q[0], p[1] - q[1]]));
            let n1 = next.map(|q| nrm([q[0] - p[0], q[1] - p[1]]));
            let miter = match (n0, n1) {
                (Some(a), Some(b)) => {
                    let s = [a[0] + b[0], a[1] + b[1]];
                    let l = (s[0] * s[0] + s[1] * s[1]).sqrt();
                    if l < 1e-4 {
                        b
                    } else {
                        let m = [s[0] / l, s[1] / l];
                        let d = (m[0] * b[0] + m[1] * b[1]).max(0.4);
                        [m[0] / d, m[1] / d]
                    }
                }
                (Some(a), None) => a,
                (None, Some(b)) => b,
                (None, None) => [0.0, 1.0],
            };
            v.push(LineVert {
                p,
                miter,
                side: 1.0,
                ab: [a, b],
            });
            v.push(LineVert {
                p,
                miter,
                side: -1.0,
                ab: [a, b],
            });
        }
        for i in 0..n as u32 - 1 {
            let k = base + i * 2;
            idx.extend_from_slice(&[k, k + 1, k + 2, k + 1, k + 3, k + 2]);
        }
    }
    (v, idx)
}

/// Texture rows: enough for every province the map can be cut into.
fn tex_rows(n: usize) -> u32 {
    (n.max(tidemark_core::rules::MAX_PROVINCES) as u32 + 384).div_ceil(TEX_W)
}

fn build_lods(device: &wgpu::Device, pack: &WorldPack) -> Vec<LodGpu> {
    pack.lods
        .iter()
        .map(|l| {
            let fv: Vec<FillVert> = l
                .verts
                .iter()
                .zip(&l.vert_prov)
                .map(|(p, &prov)| FillVert { p: *p, prov })
                .collect();
            let fill = mesh(device, "fill", bytemuck::cast_slice(&fv), &l.indices);
            let (lv, li) = build_lines(l.borders.iter().map(|b| (l.arc_points(b), b.a, b.b)));
            let lines = mesh(device, "borders", bytemuck::cast_slice(&lv), &li);
            LodGpu {
                tolerance: l.tolerance,
                fill,
                lines,
            }
        })
        .collect()
}

impl MapGfx {
    pub fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        format: wgpu::TextureFormat,
        samples: u32,
        pack: &WorldPack,
        state: &MapState,
    ) -> MapGfx {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("map"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders/map.wgsl").into()),
        });
        let rows = tex_rows(pack.provinces.len());
        let mk_tex = |label: &str, format| {
            device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d {
                    width: TEX_W,
                    height: rows,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            })
        };
        let color_tex = mk_tex("province colours", wgpu::TextureFormat::Rgba8Unorm);
        let owner_tex = mk_tex("province owners", wgpu::TextureFormat::R32Uint);
        let capture_tex = mk_tex("province fronts", wgpu::TextureFormat::Rgba32Float);
        let segment_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("front segments"),
            size: wgpu::Extent3d {
                width: MAX_SEGMENTS as u32,
                height: MAX_FRONTS as u32,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba32Float,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let view_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("map view"),
            size: std::mem::size_of::<ViewUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let align = device.limits().min_uniform_buffer_offset_alignment.max(16);
        let pass_stride = (std::mem::size_of::<PassUniform>() as u32).div_ceil(align) * align;
        let mut pass_data = vec![0u8; (pass_stride * 4) as usize];
        for mode in 0..4u32 {
            let u = PassUniform {
                mode,
                pulse: 0.0,
                _p: [0.0; 2],
            };
            let o = (mode * pass_stride) as usize;
            pass_data[o..o + std::mem::size_of::<PassUniform>()]
                .copy_from_slice(bytemuck::bytes_of(&u));
        }
        let pass_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("map passes"),
            contents: &pass_data,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let tex_entry = |binding, sample_type| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::VERTEX,
            ty: wgpu::BindingType::Texture {
                sample_type,
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };
        let layout0 = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("map 0"),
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
                tex_entry(1, wgpu::TextureSampleType::Float { filterable: false }),
                tex_entry(2, wgpu::TextureSampleType::Uint),
                tex_entry(3, wgpu::TextureSampleType::Float { filterable: false }),
                wgpu::BindGroupLayoutEntry {
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ..tex_entry(4, wgpu::TextureSampleType::Float { filterable: false })
                },
            ],
        });
        let layout1 = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("map 1"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: true,
                    min_binding_size: wgpu::BufferSize::new(
                        std::mem::size_of::<PassUniform>() as u64
                    ),
                },
                count: None,
            }],
        });
        let cv = color_tex.create_view(&Default::default());
        let ov = owner_tex.create_view(&Default::default());
        let fv = capture_tex.create_view(&Default::default());
        let sv = segment_tex.create_view(&Default::default());
        let bind0 = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("map 0"),
            layout: &layout0,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: view_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&cv),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(&ov),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::TextureView(&fv),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: wgpu::BindingResource::TextureView(&sv),
                },
            ],
        });
        let bind1 = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("map 1"),
            layout: &layout1,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                    buffer: &pass_buf,
                    offset: 0,
                    size: wgpu::BufferSize::new(std::mem::size_of::<PassUniform>() as u64),
                }),
            }],
        });
        let fill_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("map fill"),
            bind_group_layouts: &[Some(&layout0)],
            immediate_size: 0,
        });
        let line_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("map lines"),
            bind_group_layouts: &[Some(&layout0), Some(&layout1)],
            immediate_size: 0,
        });
        let ms = wgpu::MultisampleState {
            count: samples,
            ..Default::default()
        };
        let fill_pipe = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("map fill"),
            layout: Some(&fill_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_fill"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<FillVert>() as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![0 => Float32x2, 1 => Uint32],
                })],
            },
            primitive: Default::default(),
            depth_stencil: None,
            multisample: ms,
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_fill"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
        let line_pipe = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("map lines"),
            layout: Some(&line_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_line"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<LineVert>() as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32x2, 2 => Float32, 3 => Uint32x2],
                })],
            },
            primitive: Default::default(),
            depth_stencil: None,
            multisample: ms,
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_line"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });

        let lods = build_lods(device, pack);

        let mut g = MapGfx {
            fill_pipe,
            line_pipe,
            view_buf,
            pass_buf,
            pass_stride,
            bind0,
            bind1,
            color_tex,
            owner_tex,
            capture_tex,
            captures: vec![[0.0; 4]; (TEX_W * rows) as usize],
            captured: Vec::new(),
            segment_tex,
            segments: Vec::new(),
            lods,
            selection: None,
            sides: Vec::new(),
            marked: Vec::new(),
            colors: vec![[0; 4]; (TEX_W * rows) as usize],
            owners: vec![NONE; (TEX_W * rows) as usize],
        };
        g.refresh_all(queue, state);
        // a new texture holds no fronts
        g.upload_captures(queue, 0, rows);
        g
    }

    /// Show how far each front has got.
    pub fn set_fronts(&mut self, queue: &wgpu::Queue, state: &MapState, fronts: &[FrontShape]) {
        let mut next: Vec<(u32, [f32; 4])> = Vec::with_capacity(fronts.len());
        let mut segments: Vec<[f32; 4]> = Vec::new();
        for f in fronts.iter().take(MAX_FRONTS) {
            if (f.province as usize) >= self.captures.len() {
                continue;
            }
            let c = self.display_color(f.attacker, state);
            let packed = c[0] as u32 * 65536 + c[1] as u32 * 256 + c[2] as u32;
            let count = f.segments.len().min(MAX_SEGMENTS);
            let row = next.len();
            segments.extend_from_slice(&f.segments[..count]);
            segments.resize((row + 1) * MAX_SEGMENTS, [0.0; 4]);
            next.push((
                f.province,
                [row as f32, f.radius, packed as f32 + 1.0, count as f32],
            ));
        }
        if segments != self.segments && !segments.is_empty() {
            queue.write_texture(
                self.segment_tex.as_image_copy(),
                bytemuck::cast_slice(&segments),
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(MAX_SEGMENTS as u32 * 16),
                    rows_per_image: None,
                },
                wgpu::Extent3d {
                    width: MAX_SEGMENTS as u32,
                    height: next.len() as u32,
                    depth_or_array_layers: 1,
                },
            );
        }
        self.segments = segments;
        let mut dirty: Vec<u32> = Vec::new();
        for &p in &self.captured {
            if !next.iter().any(|n| n.0 == p) {
                self.captures[p as usize] = [0.0; 4];
                dirty.push(p / TEX_W);
            }
        }
        for &(p, v) in &next {
            if self.captures[p as usize] != v {
                self.captures[p as usize] = v;
                dirty.push(p / TEX_W);
            }
        }
        self.captured = next.iter().map(|n| n.0).collect();
        dirty.sort_unstable();
        dirty.dedup();
        for row in dirty {
            self.upload_captures(queue, row, row + 1);
        }
    }

    fn upload_captures(&self, queue: &wgpu::Queue, r0: u32, r1: u32) {
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &self.capture_tex,
                mip_level: 0,
                origin: wgpu::Origin3d { x: 0, y: r0, z: 0 },
                aspect: Default::default(),
            },
            bytemuck::cast_slice(&self.captures[(r0 * TEX_W) as usize..(r1 * TEX_W) as usize]),
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(TEX_W * 16),
                rows_per_image: None,
            },
            wgpu::Extent3d {
                width: TEX_W,
                height: r1 - r0,
                depth_or_array_layers: 1,
            },
        );
    }

    /// Re-create the meshes after provinces were cut or restored.
    pub fn rebuild_geometry(&mut self, device: &wgpu::Device, pack: &WorldPack) {
        self.lods = build_lods(device, pack);
        self.selection = None;
    }

    /// Re-upload every province colour and owner (after load or colour edits).
    pub fn refresh_all(&mut self, queue: &wgpu::Queue, state: &MapState) {
        for (i, &o) in state.owners.iter().enumerate().take(self.colors.len()) {
            self.paint(i, o, state);
        }
        let rows = (self.colors.len() as u32) / TEX_W;
        self.upload_rows(queue, 0, rows);
    }

    /// Update the given provinces (after ownership edits).
    pub fn refresh_provinces(&mut self, queue: &wgpu::Queue, state: &MapState, provinces: &[u32]) {
        if provinces.is_empty() {
            return;
        }
        let mut r0 = u32::MAX;
        let mut r1 = 0;
        for &p in provinces {
            let o = state.owners[p as usize];
            self.paint(p as usize, o, state);
            r0 = r0.min(p / TEX_W);
            r1 = r1.max(p / TEX_W + 1);
        }
        self.upload_rows(queue, r0, r1);
    }

    /// Colour and owner texel of one province. The war side is stored in the
    /// high half of the owner so the shader can draw front lines.
    fn paint(&mut self, p: usize, o: u16, state: &MapState) {
        let side = self.sides.get(o as usize).copied().unwrap_or(0);
        let mut c = self.display_color(o, state);
        if self.marked.binary_search(&(p as u32)).is_ok() {
            tint(&mut c, [0xF0, 0xC0, 0x70], 0.22);
        }
        self.colors[p] = c;
        self.owners[p] = if o == NO_COUNTRY {
            NONE
        } else {
            o as u32 | ((side as u32) << 16)
        };
    }

    /// A country's land as drawn: its colour, tinted by its side in the war.
    fn display_color(&self, o: u16, state: &MapState) -> [u8; 4] {
        let mut c = fill_color(o, state);
        match self.sides.get(o as usize).copied().unwrap_or(0) {
            1 => tint(&mut c, [0x6E, 0x8F, 0x86], 0.45),
            2 => tint(&mut c, [0xB4, 0x52, 0x48], 0.62),
            _ => {}
        }
        c
    }

    fn upload_rows(&self, queue: &wgpu::Queue, r0: u32, r1: u32) {
        let s = (r0 * TEX_W) as usize;
        let e = (r1 * TEX_W) as usize;
        let origin = wgpu::Origin3d { x: 0, y: r0, z: 0 };
        let size = wgpu::Extent3d {
            width: TEX_W,
            height: r1 - r0,
            depth_or_array_layers: 1,
        };
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &self.color_tex,
                mip_level: 0,
                origin,
                aspect: Default::default(),
            },
            bytemuck::cast_slice(&self.colors[s..e]),
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(TEX_W * 4),
                rows_per_image: None,
            },
            size,
        );
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &self.owner_tex,
                mip_level: 0,
                origin,
                aspect: Default::default(),
            },
            bytemuck::cast_slice(&self.owners[s..e]),
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(TEX_W * 4),
                rows_per_image: None,
            },
            size,
        );
    }

    /// Build the selection outline from the detailed rings of a province.
    pub fn set_selection(&mut self, device: &wgpu::Device, pack: &WorldPack, sel: Option<u32>) {
        let Some(p) = sel else {
            self.selection = None;
            return;
        };
        if self.selection.as_ref().map(|s| s.0) == Some(p) {
            return;
        }
        let lod = pack.detailed();
        let rings: Vec<Vec<P2>> = lod
            .province_rings(p)
            .iter()
            .map(|r| {
                let mut v = lod.ring_points(r).to_vec();
                v.push(v[0]);
                v
            })
            .collect();
        let (lv, li) = build_lines(rings.iter().map(|r| (r.as_slice(), p, p)));
        self.selection = if li.is_empty() {
            None
        } else {
            Some((p, mesh(device, "selection", bytemuck::cast_slice(&lv), &li)))
        };
    }

    /// Detail level for the current zoom: coarse while its error is sub-pixel.
    fn pick_lod(&self, cam: &Camera) -> &LodGpu {
        for l in &self.lods {
            if l.tolerance * cam.zoom <= 0.9 * cam.dpr.max(1.0) {
                return l;
            }
        }
        self.lods.last().unwrap()
    }

    pub fn prepare(&self, queue: &wgpu::Queue, f: &MapFrame) {
        let cam = f.camera;
        let (k0, _) = cam.wrap_range();
        let sx = 2.0 * cam.zoom / cam.viewport[0];
        let sy = -2.0 * cam.zoom / cam.viewport[1];
        // province borders fade in between 18 and 30 logical px per map unit
        let lz = cam.zoom / cam.dpr;
        let prov_alpha = if f.show_province_borders {
            ((lz - 14.0) / 16.0).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let a = palette::ACCENT;
        let u = ViewUniform {
            scale: [sx, sy],
            offset: [-cam.center[0] * sx, -cam.center[1] * sy],
            upp: cam.upp(),
            wrap0: k0 as f32,
            dpr: cam.dpr,
            prov_alpha,
            selected: f.selected.unwrap_or(NONE),
            flash: f.flash.map(|x| x.0).unwrap_or(NONE),
            flash_t: f.flash.map(|x| x.1).unwrap_or(1.0),
            time: f.time,
            accent: [
                a[0] as f32 / 255.0,
                a[1] as f32 / 255.0,
                a[2] as f32 / 255.0,
                1.0,
            ],
        };
        queue.write_buffer(&self.view_buf, 0, bytemuck::bytes_of(&u));
        let pu = PassUniform {
            mode: 2,
            pulse: f.pulse,
            _p: [0.0; 2],
        };
        queue.write_buffer(
            &self.pass_buf,
            (2 * self.pass_stride) as u64,
            bytemuck::bytes_of(&pu),
        );
    }

    pub fn draw(&self, pass: &mut wgpu::RenderPass<'_>, cam: &Camera) {
        let (k0, k1) = cam.wrap_range();
        let copies = 0..(k1 - k0 + 1) as u32;
        let lod = self.pick_lod(cam);
        pass.set_bind_group(0, &self.bind0, &[]);
        // coast glow under the fills: it only shows over the sea
        pass.set_pipeline(&self.line_pipe);
        pass.set_vertex_buffer(0, lod.lines.vb.slice(..));
        pass.set_index_buffer(lod.lines.ib.slice(..), wgpu::IndexFormat::Uint32);
        pass.set_bind_group(1, &self.bind1, &[self.pass_stride]);
        pass.draw_indexed(0..lod.lines.n, 0, copies.clone());

        pass.set_pipeline(&self.fill_pipe);
        pass.set_vertex_buffer(0, lod.fill.vb.slice(..));
        pass.set_index_buffer(lod.fill.ib.slice(..), wgpu::IndexFormat::Uint32);
        pass.draw_indexed(0..lod.fill.n, 0, copies.clone());

        pass.set_pipeline(&self.line_pipe);
        pass.set_vertex_buffer(0, lod.lines.vb.slice(..));
        pass.set_index_buffer(lod.lines.ib.slice(..), wgpu::IndexFormat::Uint32);
        pass.set_bind_group(1, &self.bind1, &[self.pass_stride]);
        if self.sides.contains(&2) {
            pass.draw_indexed(0..lod.lines.n, 0, copies.clone());
        }
        pass.set_bind_group(1, &self.bind1, &[0]);
        pass.draw_indexed(0..lod.lines.n, 0, copies.clone());
        if let Some((_, sel)) = &self.selection {
            pass.set_vertex_buffer(0, sel.vb.slice(..));
            pass.set_index_buffer(sel.ib.slice(..), wgpu::IndexFormat::Uint32);
            for mode in [2u32, 3] {
                pass.set_bind_group(1, &self.bind1, &[mode * self.pass_stride]);
                pass.draw_indexed(0..sel.n, 0, copies.clone());
            }
        }
    }
}

fn mesh(device: &wgpu::Device, label: &str, verts: &[u8], idx: &[u32]) -> Mesh {
    // wgpu rejects zero-sized buffers; keep a dummy element
    let verts = if verts.is_empty() {
        &[0u8; 32][..]
    } else {
        verts
    };
    let idx_bytes: &[u8] = if idx.is_empty() {
        bytemuck::cast_slice(&[0u32; 3])
    } else {
        bytemuck::cast_slice(idx)
    };
    Mesh {
        vb: device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some(label),
            contents: verts,
            usage: wgpu::BufferUsages::VERTEX,
        }),
        ib: device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some(label),
            contents: idx_bytes,
            usage: wgpu::BufferUsages::INDEX,
        }),
        n: idx.len() as u32,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn straight_line_has_unit_miters() {
        let pts = [[0.0, 0.0], [1.0, 0.0], [2.0, 0.0]];
        let (v, i) = build_lines(std::iter::once((&pts[..], 0, NONE)));
        assert_eq!(v.len(), 6);
        assert_eq!(i.len(), 12);
        for x in &v {
            assert!(
                (x.miter[0]).abs() < 1e-6 && (x.miter[1] - 1.0).abs() < 1e-6,
                "{x:?}"
            );
        }
    }

    #[test]
    fn right_angle_miter_is_longer() {
        let pts = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0]];
        let (v, _) = build_lines(std::iter::once((&pts[..], 0, 1)));
        let m = v[2].miter;
        let len = (m[0] * m[0] + m[1] * m[1]).sqrt();
        assert!((len - std::f32::consts::SQRT_2).abs() < 1e-4, "{len}");
    }

    #[test]
    fn closed_ring_joins_at_start() {
        let pts = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0], [0.0, 0.0]];
        let (v, _) = build_lines(std::iter::once((&pts[..], 0, 0)));
        assert_eq!(v[0].miter, v[v.len() - 2].miter);
        let m = v[0].miter;
        assert!(((m[0] * m[0] + m[1] * m[1]).sqrt() - std::f32::consts::SQRT_2).abs() < 1e-4);
    }

    #[test]
    fn duplicates_and_degenerate_inputs() {
        let one = [[0.0, 0.0], [0.0, 0.0]];
        let (v, i) = build_lines(std::iter::once((&one[..], 0, 0)));
        assert!(v.is_empty() && i.is_empty());
    }
}

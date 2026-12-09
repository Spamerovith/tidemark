//! GPU context, render targets and full-screen post passes (blur, composite).

use std::sync::Arc;

use wgpu::util::DeviceExt;

pub struct Gpu {
    pub instance: wgpu::Instance,
    pub adapter: wgpu::Adapter,
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pub backend: wgpu::Backend,
}

impl Gpu {
    /// Create a context for the given backends. If `window` is given, a
    /// surface is created first so the adapter can present to it.
    pub fn new(
        backends: wgpu::Backends,
        window: Option<(
            Arc<winit::window::Window>,
            winit::event_loop::OwnedDisplayHandle,
        )>,
    ) -> Result<(Gpu, Option<wgpu::Surface<'static>>), String> {
        let mut desc = match &window {
            Some((_, display)) => {
                wgpu::InstanceDescriptor::new_with_display_handle(Box::new(display.clone()))
            }
            None => wgpu::InstanceDescriptor::new_without_display_handle(),
        };
        desc.backends = backends;
        desc.flags = wgpu::InstanceFlags::empty();
        let instance = wgpu::Instance::new(desc);
        let surface = match window {
            Some((w, _)) => Some(
                instance
                    .create_surface(w)
                    .map_err(|e| format!("surface: {e}"))?,
            ),
            None => None,
        };
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::LowPower,
            force_fallback_adapter: false,
            compatible_surface: surface.as_ref(),
            apply_limit_buckets: false,
        }))
        .map_err(|e| format!("adapter: {e}"))?;
        let info = adapter.get_info();
        log::info!(
            "adapter: {} ({:?}, {:?}, driver {})",
            info.name,
            info.backend,
            info.device_type,
            info.driver_info
        );
        let base = if info.backend == wgpu::Backend::Gl {
            wgpu::Limits::downlevel_webgl2_defaults()
        } else {
            wgpu::Limits::downlevel_defaults()
        };
        let limits = base.using_resolution(adapter.limits());
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("tidemark"),
            required_features: wgpu::Features::empty(),
            required_limits: limits,
            memory_hints: wgpu::MemoryHints::MemoryUsage,
            ..Default::default()
        }))
        .map_err(|e| format!("device: {e}"))?;
        device.on_uncaptured_error(Arc::new(|e| log::error!("wgpu: {e}")));
        Ok((
            Gpu {
                instance,
                adapter,
                device,
                queue,
                backend: info.backend,
            },
            surface,
        ))
    }

    /// Highest of 4/2/1 samples supported for `format`.
    pub fn msaa_for(&self, format: wgpu::TextureFormat) -> u32 {
        let f = self.adapter.get_texture_format_features(format);
        [4, 2]
            .into_iter()
            .find(|&s| f.flags.sample_count_supported(s))
            .unwrap_or(1)
    }
}

pub fn texture(
    device: &wgpu::Device,
    label: &str,
    size: (u32, u32),
    format: wgpu::TextureFormat,
    samples: u32,
    usage: wgpu::TextureUsages,
) -> (wgpu::Texture, wgpu::TextureView) {
    let t = device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d {
            width: size.0.max(1),
            height: size.1.max(1),
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: samples,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage,
        view_formats: &[],
    });
    let v = t.create_view(&Default::default());
    (t, v)
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct PostUniform {
    texel: [f32; 2],
    brightness: f32,
    saturation: f32,
}

/// Off-screen targets that depend on the output size.
pub struct Targets {
    pub size: (u32, u32),
    pub msaa: Option<wgpu::TextureView>,
    pub scene: wgpu::TextureView,
    /// blur chain: 1/2, 1/4, 1/8, then the 1/4 result used by glass panels
    pub levels: Vec<(wgpu::TextureView, (u32, u32))>,
    pub blurred: wgpu::TextureView,
}

pub struct Post {
    pub format: wgpu::TextureFormat,
    pub samples: u32,
    sampler: wgpu::Sampler,
    layout: wgpu::BindGroupLayout,
    down: wgpu::RenderPipeline,
    up: wgpu::RenderPipeline,
    composite: wgpu::RenderPipeline,
    uniforms: Vec<wgpu::Buffer>,
}

impl Post {
    pub fn new(device: &wgpu::Device, format: wgpu::TextureFormat, samples: u32) -> Post {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("post"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shaders/post.wgsl").into()),
        });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("post"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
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
            label: Some("post"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let make = |fs: &str, samples: u32| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(fs),
                layout: Some(&pl),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vs_full"),
                    compilation_options: Default::default(),
                    buffers: &[],
                },
                primitive: Default::default(),
                depth_stencil: None,
                multisample: wgpu::MultisampleState {
                    count: samples,
                    ..Default::default()
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(fs),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format,
                        blend: None,
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("post"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let uniforms = (0..6)
            .map(|_| {
                device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("post uniform"),
                    contents: bytemuck::bytes_of(&PostUniform {
                        texel: [0.0; 2],
                        brightness: 1.0,
                        saturation: 1.0,
                    }),
                    usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                })
            })
            .collect();
        Post {
            format,
            samples,
            sampler,
            down: make("fs_down", 1),
            up: make("fs_up", 1),
            composite: make("fs_composite", samples),
            layout,
            uniforms,
        }
    }

    pub fn targets(&self, device: &wgpu::Device, size: (u32, u32)) -> Targets {
        let usage = wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING;
        let msaa = (self.samples > 1).then(|| {
            texture(
                device,
                "msaa",
                size,
                self.format,
                self.samples,
                wgpu::TextureUsages::RENDER_ATTACHMENT,
            )
            .1
        });
        let scene = texture(device, "scene", size, self.format, 1, usage).1;
        let mut levels = Vec::new();
        let mut s = size;
        for i in 0..3 {
            s = ((s.0 / 2).max(1), (s.1 / 2).max(1));
            levels.push((
                texture(device, &format!("blur{i}"), s, self.format, 1, usage).1,
                s,
            ));
        }
        let q = levels[1].1;
        let blurred = texture(device, "blurred", q, self.format, 1, usage).1;
        Targets {
            size,
            msaa,
            scene,
            levels,
            blurred,
        }
    }

    fn bind(&self, device: &wgpu::Device, slot: usize, src: &wgpu::TextureView) -> wgpu::BindGroup {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("post"),
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: self.uniforms[slot].as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(src),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
            ],
        })
    }

    fn full_pass(
        &self,
        enc: &mut wgpu::CommandEncoder,
        bg: &wgpu::BindGroup,
        pipe: &wgpu::RenderPipeline,
        dst: &wgpu::TextureView,
    ) {
        let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("post"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: dst,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                    store: wgpu::StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        pass.set_pipeline(pipe);
        pass.set_bind_group(0, bg, &[]);
        pass.draw(0..3, 0..1);
    }

    /// Blur the scene into `t.blurred` (dual Kawase: 3 downsamples, 1 upsample).
    pub fn blur(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        enc: &mut wgpu::CommandEncoder,
        t: &Targets,
    ) {
        let mut src = (&t.scene, t.size);
        for (i, (dst, _)) in t.levels.iter().enumerate() {
            let u = PostUniform {
                texel: [1.0 / src.1 .0 as f32, 1.0 / src.1 .1 as f32],
                brightness: 1.0,
                saturation: 1.0,
            };
            queue.write_buffer(&self.uniforms[i], 0, bytemuck::bytes_of(&u));
            let bg = self.bind(device, i, src.0);
            self.full_pass(enc, &bg, &self.down, dst);
            src = (dst, t.levels[i].1);
        }
        let u = PostUniform {
            texel: [1.0 / src.1 .0 as f32, 1.0 / src.1 .1 as f32],
            brightness: 1.0,
            saturation: 1.0,
        };
        queue.write_buffer(&self.uniforms[3], 0, bytemuck::bytes_of(&u));
        let bg = self.bind(device, 3, src.0);
        self.full_pass(enc, &bg, &self.up, &t.blurred);
    }

    /// Draw the scene texture into an open pass with a colour adjustment.
    pub fn composite<'a>(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        pass: &mut wgpu::RenderPass<'a>,
        t: &Targets,
        brightness: f32,
        saturation: f32,
    ) {
        let u = PostUniform {
            texel: [1.0 / t.size.0 as f32, 1.0 / t.size.1 as f32],
            brightness,
            saturation,
        };
        queue.write_buffer(&self.uniforms[4], 0, bytemuck::bytes_of(&u));
        let bg = self.bind(device, 4, &t.scene);
        pass.set_pipeline(&self.composite);
        pass.set_bind_group(0, &bg, &[]);
        pass.draw(0..3, 0..1);
    }

    pub fn sampler(&self) -> &wgpu::Sampler {
        &self.sampler
    }
}

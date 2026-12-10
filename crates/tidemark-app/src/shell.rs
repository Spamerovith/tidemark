//! Platform-independent runtime: owns the GPU, the surface and the game
//! core, routes pointer gestures and draws frames. The desktop (winit) and
//! Android (android-activity) runners are thin wrappers around it.

use std::time::Instant;

use crate::actions::Action;
use crate::app::Core;
use crate::game::World;
use crate::gpu::Gpu;
use crate::input::{Gesture, Gestures};
use crate::render::Renderer;
use crate::screens::Screen;
use crate::strings::trf;

/// Where the current pointer gesture is routed.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Target {
    None,
    Ui(Action),
    Map,
    Blocked,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TouchPhase {
    Down,
    Move,
    Up,
    Cancel,
}

pub type SurfaceFactory<'a> = &'a dyn Fn(&wgpu::Instance) -> Result<wgpu::Surface<'static>, String>;
pub type DisplayFactory<'a> = &'a dyn Fn() -> Option<Box<dyn wgpu::wgt::WgpuHasDisplayHandle>>;

struct Surface {
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
}

pub struct Shell {
    pub core: Option<Core>,
    pub error: Option<String>,
    gpu: Option<Gpu>,
    surface: Option<Surface>,
    renderer: Option<Renderer>,
    gestures: Gestures,
    target: Target,
    last: Instant,
    start: Instant,
    /// Physical size, density (physical px per logical px), insets in physical px.
    size: (u32, u32),
    dpr: f32,
    insets: [f32; 4],
}

impl Default for Shell {
    fn default() -> Self {
        Shell::new()
    }
}

impl Shell {
    pub fn new() -> Shell {
        Shell {
            core: None,
            error: None,
            gpu: None,
            surface: None,
            renderer: None,
            gestures: Gestures::new(1.0),
            target: Target::None,
            last: Instant::now(),
            start: Instant::now(),
            size: (1, 1),
            dpr: 1.0,
            insets: [0.0; 4],
        }
    }

    pub fn now(&self) -> f64 {
        self.start.elapsed().as_secs_f64()
    }

    fn logical(&self) -> [f32; 2] {
        [self.size.0 as f32 / self.dpr, self.size.1 as f32 / self.dpr]
    }

    /// Load the world once. Returns false (with `error` set) on failure.
    pub fn ensure_core(&mut self) -> bool {
        if self.core.is_some() {
            return true;
        }
        if self.error.is_some() {
            return false;
        }
        let t = Instant::now();
        match World::load() {
            Ok(w) => {
                let mut c = Core::new(w, self.logical(), self.dpr);
                c.resize(self.logical(), self.dpr, self.insets);
                self.core = Some(c);
                log::info!(
                    "world loaded in {:.0} ms",
                    t.elapsed().as_secs_f64() * 1000.0
                );
                true
            }
            Err(e) => {
                let msg = trf("error.no_data", &[&e]);
                log::error!("{msg}");
                self.error = Some(msg);
                false
            }
        }
    }

    /// Create (or recreate after the window came back) the surface.
    pub fn attach(
        &mut self,
        size: (u32, u32),
        dpr: f32,
        display: DisplayFactory,
        make: SurfaceFactory,
    ) -> Result<(), String> {
        self.set_metrics(size, dpr, self.insets);
        if !self.ensure_core() {
            return Err(self.error.clone().unwrap_or_default());
        }
        if self.gpu.is_none() {
            let order: Vec<wgpu::Backends> = match std::env::var("TIDEMARK_BACKEND").ok().as_deref()
            {
                Some("gl") => vec![wgpu::Backends::GL],
                Some("vulkan") => vec![wgpu::Backends::VULKAN],
                _ if cfg!(target_os = "android") => {
                    vec![wgpu::Backends::VULKAN, wgpu::Backends::GL]
                }
                _ => vec![wgpu::Backends::PRIMARY, wgpu::Backends::GL],
            };
            let mut last_err = String::new();
            for b in order {
                match Gpu::new(b, display(), Some(make)) {
                    Ok((g, s)) => {
                        self.gpu = Some(g);
                        self.configure(s.expect("surface requested"));
                        return Ok(());
                    }
                    Err(e) => {
                        log::warn!("backend {b:?} failed: {e}");
                        last_err = e;
                    }
                }
            }
            let msg = trf("error.no_gpu", &[&last_err]);
            self.error = Some(msg.clone());
            return Err(msg);
        }
        let s = make(&self.gpu.as_ref().unwrap().instance)?;
        self.configure(s);
        Ok(())
    }

    /// The window is going away: drop the surface, keep everything else.
    pub fn detach(&mut self) {
        self.surface = None;
        let gs = self.gestures.cancel_all();
        self.handle(gs);
    }

    pub fn has_surface(&self) -> bool {
        self.surface.is_some()
    }

    fn configure(&mut self, surface: wgpu::Surface<'static>) {
        let gpu = self.gpu.as_ref().unwrap();
        let caps = surface.get_capabilities(&gpu.adapter);
        let format = caps
            .formats
            .iter()
            .copied()
            .find(|f| {
                matches!(
                    f,
                    wgpu::TextureFormat::Rgba8Unorm | wgpu::TextureFormat::Bgra8Unorm
                )
            })
            .unwrap_or(caps.formats[0]);
        let alpha = if caps.alpha_modes.contains(&wgpu::CompositeAlphaMode::Opaque) {
            wgpu::CompositeAlphaMode::Opaque
        } else {
            caps.alpha_modes[0]
        };
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            color_space: Default::default(),
            width: self.size.0.max(1),
            height: self.size.1.max(1),
            present_mode: wgpu::PresentMode::Fifo,
            desired_maximum_frame_latency: 2,
            alpha_mode: alpha,
            view_formats: vec![],
        };
        surface.configure(&gpu.device, &config);
        self.surface = Some(Surface { surface, config });
        let core = self.core.as_mut().unwrap();
        match &mut self.renderer {
            Some(r) if r.format == format => r.resize(gpu, self.size),
            _ => {
                self.renderer = Some(Renderer::new(
                    gpu,
                    format,
                    self.size,
                    &core.world.pack,
                    core.state(),
                ));
                core.gpu_dirty_all = true;
                core.selection_dirty = true;
            }
        }
        self.last = Instant::now();
    }

    /// New window size / density / insets (physical px).
    pub fn set_metrics(&mut self, size: (u32, u32), dpr: f32, insets: [f32; 4]) {
        let changed = size != self.size || dpr != self.dpr || insets != self.insets;
        self.size = (size.0.max(1), size.1.max(1));
        self.dpr = dpr.max(0.5);
        self.insets = insets;
        self.gestures.set_dpr(self.dpr);
        if !changed {
            return;
        }
        if let (Some(gpu), Some(surf)) = (&self.gpu, &mut self.surface) {
            surf.config.width = self.size.0;
            surf.config.height = self.size.1;
            surf.surface.configure(&gpu.device, &surf.config);
        }
        if let (Some(gpu), Some(r)) = (&self.gpu, &mut self.renderer) {
            r.resize(gpu, self.size);
        }
        let logical = self.logical();
        if let Some(c) = &mut self.core {
            c.resize(logical, self.dpr, self.insets);
        }
    }

    /// Draw a frame. Returns true if another frame should follow (animation).
    pub fn redraw(&mut self) -> bool {
        let dt = self.last.elapsed().as_secs_f32().min(0.1);
        self.last = Instant::now();
        let logical = self.logical();
        let dpr = self.dpr;
        let (Some(gpu), Some(surf), Some(r), Some(core)) =
            (&self.gpu, &self.surface, &mut self.renderer, &mut self.core)
        else {
            return false;
        };
        let busy = core.tick(dt);
        let frame = match surf.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(t)
            | wgpu::CurrentSurfaceTexture::Suboptimal(t) => t,
            wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => {
                surf.surface.configure(&gpu.device, &surf.config);
                return true;
            }
            other => {
                log::warn!("surface: {other:?}");
                return true;
            }
        };
        let view = frame.texture.create_view(&Default::default());
        core.render(gpu, r, &view, logical, dpr);
        gpu.queue.present(frame);
        busy || core.camera.is_animating() || core.flash.is_some() || !core.sweeps.is_empty()
    }

    pub fn touch(&mut self, id: u64, phase: TouchPhase, pos: [f32; 2]) {
        let now = self.now();
        let gs = match phase {
            TouchPhase::Down => self.gestures.down(id, pos, now),
            TouchPhase::Move => self.gestures.moved(id, pos, now),
            TouchPhase::Up => self.gestures.up(id, pos, now),
            TouchPhase::Cancel => self.gestures.cancel_all(),
        };
        self.handle(gs);
    }

    pub fn wheel(&mut self, at: [f32; 2], steps: f32) {
        if let Some(c) = &mut self.core {
            if c.ui.screen == Screen::Map {
                c.camera.zoom_at(at, 1.15f32.powf(steps));
            }
        }
    }

    /// System back. Returns false if the app should leave (main menu).
    pub fn back(&mut self) -> bool {
        self.core.as_mut().map(|c| c.back()).unwrap_or(false)
    }

    pub fn autosave(&mut self) {
        if let Some(c) = &mut self.core {
            c.autosave();
        }
    }

    /// Look for a newer release. Does nothing while one is already offered
    /// or being downloaded.
    pub fn check_updates(&mut self) {
        if let Some(c) = &mut self.core {
            c.updater.start_check();
        }
    }

    fn handle(&mut self, gs: Vec<Gesture>) {
        for g in gs {
            self.pointer(g);
        }
    }

    fn pointer(&mut self, g: Gesture) {
        let Some(core) = &mut self.core else { return };
        match g {
            Gesture::Down { pos } => {
                core.camera.stop();
                core.stroke_abort();
                self.target = match core.ui.hit_test(pos).copied() {
                    Some(h) if h.disabled => Target::Blocked,
                    Some(h) => {
                        core.ui.set_pressed(Some(h.action));
                        Target::Ui(h.action)
                    }
                    None if core.ui.screen == Screen::Map => Target::Map,
                    None => Target::None,
                };
                if self.target == Target::Map {
                    core.stroke_begin(pos);
                }
            }
            Gesture::Cancel => {
                core.ui.set_pressed(None);
                if let Target::Ui(_) = self.target {
                    self.target = Target::Blocked;
                }
            }
            Gesture::Tap { pos } | Gesture::DoubleTap { pos } => match self.target {
                Target::Ui(a) => {
                    core.ui.set_pressed(None);
                    if core.ui.hit_test(pos).map(|h| h.action) == Some(a) {
                        core.action(a);
                    }
                }
                Target::Map => {
                    core.stroke_abort();
                    if matches!(g, Gesture::DoubleTap { .. }) {
                        core.camera.animate_zoom(pos, 2.2, 0.32);
                    } else {
                        core.tap_map(pos);
                    }
                }
                _ => {}
            },
            Gesture::Pan { delta } => {
                if self.target == Target::Map {
                    if core.drawing.is_some() {
                        core.stroke_move(delta);
                    } else {
                        core.camera.pan_px(delta);
                    }
                }
            }
            Gesture::Zoom { at, factor } => {
                if self.target == Target::Map {
                    // a second finger: this is a pinch, not a stroke
                    core.stroke_abort();
                    core.camera.zoom_at(at, factor);
                }
            }
            Gesture::Fling { velocity } => {
                if self.target == Target::Map && core.drawing.is_none() {
                    core.camera.fling(velocity);
                }
            }
            Gesture::Up { .. } => {
                core.ui.set_pressed(None);
                core.stroke_end();
            }
        }
    }
}

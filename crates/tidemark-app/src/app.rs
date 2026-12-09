//! Application: winit event handling, screens, sessions and the frame loop.

use std::sync::Arc;
use std::time::Instant;

use tidemark_core::pack::NO_COUNTRY;
use tidemark_core::state::{Changed, MapState};
use winit::application::ApplicationHandler;
use winit::event::{ElementState, MouseButton, MouseScrollDelta, TouchPhase, WindowEvent};
use winit::event_loop::ActiveEventLoop;
use winit::keyboard::{Key, NamedKey};
use winit::window::{Window, WindowId};

use crate::actions::Action;
use crate::camera::Camera;
use crate::game::{self, Mode, Session, Settings, Tool, World};
use crate::gpu::Gpu;
use crate::input::{Gesture, Gestures};
use crate::labels;
use crate::map_gfx::MapFrame;
use crate::platform;
use crate::render::{FrameDesc, Renderer};
use crate::screens::{self, Overlay, Screen, Ui, View};
use crate::strings::{tr, trf};

/// Where the current pointer gesture is routed.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Target {
    None,
    Ui(Action),
    Map,
    Blocked,
}

struct Surface {
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
}

/// Game logic and UI state, independent of the window/GPU (also used headless).
pub struct Core {
    pub world: World,
    pub settings: Settings,
    pub ui: Ui,
    pub session: Option<Session>,
    /// Map shown behind the main menu when no session is open.
    pub menu_session: Session,
    pub camera: Camera,
    pub menu_camera: Camera,
    pub flash: Option<(u32, f32)>,
    pub pulse: f32,
    pub time: f32,
    /// Province colours/owners on the GPU need a full refresh.
    pub gpu_dirty_all: bool,
    pub gpu_dirty: Vec<u32>,
    pub selection_dirty: bool,
    pub exit_requested: bool,
}

impl Core {
    pub fn new(world: World, size: [f32; 2], dpr: f32) -> Core {
        let menu_session = Session::new(&world, Mode::Editor);
        let mut ui = Ui::new();
        ui.continue_line = continue_line(&world);
        let phys = [size[0] * dpr, size[1] * dpr];
        let mut menu_camera = Camera::new(phys, dpr);
        frame_europe(&mut menu_camera);
        Core {
            settings: Settings::load(),
            camera: Camera::new(phys, dpr),
            menu_camera,
            world,
            ui,
            session: None,
            menu_session,
            flash: None,
            pulse: 0.0,
            time: 0.0,
            gpu_dirty_all: true,
            gpu_dirty: Vec::new(),
            selection_dirty: true,
            exit_requested: false,
        }
    }

    /// `size` is in logical px.
    pub fn resize(&mut self, size: [f32; 2], dpr: f32, insets_px: [f32; 4]) {
        let phys = [size[0] * dpr, size[1] * dpr];
        self.camera.set_viewport(phys, dpr);
        self.menu_camera.set_viewport(phys, dpr);
        frame_europe(&mut self.menu_camera);
        self.ui.insets = insets_px.map(|v| v / dpr);
    }

    pub fn state(&self) -> &MapState {
        self.session
            .as_ref()
            .map(|s| &s.state)
            .unwrap_or(&self.menu_session.state)
    }

    pub fn active_camera(&self) -> &Camera {
        match self.ui.screen {
            Screen::Menu => &self.menu_camera,
            Screen::Map => &self.camera,
        }
    }

    fn mark(&mut self, ch: &Changed) {
        if !ch.countries.is_empty() {
            self.gpu_dirty_all = true;
        }
        self.gpu_dirty.extend_from_slice(&ch.provinces);
    }

    // ------------------------------------------------------------ sessions

    fn open_session(&mut self, s: Session, camera: Option<[f32; 3]>) {
        self.session = Some(s);
        self.gpu_dirty_all = true;
        self.selection_dirty = true;
        match camera {
            Some(c) if c[2] > 0.0 => {
                self.camera.center = [c[0], c[1]];
                self.camera.zoom = c[2];
                self.camera.pan_px([0.0, 0.0]);
            }
            _ => {
                self.camera.center = self.menu_camera.center;
                self.camera.zoom = self.menu_camera.zoom;
                self.camera.pan_px([0.0, 0.0]);
            }
        }
        self.ui.go(Screen::Map);
        self.ui.card = crate::anim::Spring::new(0.0);
        if !self.settings.hints_seen {
            self.ui.push(Overlay::Hints(0));
        }
    }

    fn start(&mut self, mode: Mode) {
        // the editor keeps working on its own slot; free play starts fresh
        if mode == Mode::Editor {
            if let Some(r) = game::read_save(Mode::Editor) {
                match r {
                    Ok(g) => {
                        let s = Session::from_save(&self.world, &g);
                        self.open_session(s, Some(g.camera));
                        return;
                    }
                    Err(e) => self.ui.toast(trf("toast.load_failed", &[&e])),
                }
            }
        }
        let s = Session::new(&self.world, mode);
        self.open_session(s, None);
    }

    fn continue_latest(&mut self) {
        if let Some(g) = game::latest_save() {
            let s = Session::from_save(&self.world, &g);
            self.open_session(s, Some(g.camera));
        }
    }

    /// Save the session to its slot. Returns an error text on failure.
    pub fn save(&mut self) -> Result<(), String> {
        let cam = [
            self.camera.center[0],
            self.camera.center[1],
            self.camera.zoom,
        ];
        let Some(s) = &mut self.session else {
            return Ok(());
        };
        let g = s.to_save(&self.world, cam, game::now_secs());
        game::write_save(&g, s.mode)?;
        s.dirty = false;
        self.ui.continue_line = continue_line(&self.world);
        Ok(())
    }

    pub fn autosave(&mut self) {
        if self.session.as_ref().map(|s| s.dirty).unwrap_or(false) {
            if let Err(e) = self.save() {
                log::error!("autosave failed: {e}");
            }
        }
    }

    // ------------------------------------------------------------ actions

    pub fn action(&mut self, a: Action) {
        log::debug!("action {a:?}");
        match a {
            Action::Play => self.start(Mode::Play),
            Action::Editor => self.start(Mode::Editor),
            Action::Continue => self.continue_latest(),
            Action::Scenarios => self.ui.toast(tr("toast.scenarios_stage")),
            Action::OpenSettings => {
                self.sync_toggles();
                self.ui.push(Overlay::Settings)
            }
            Action::CloseSettings => {
                self.ui.pop();
            }
            Action::OpenAbout => self.ui.push(Overlay::About),
            Action::CloseAbout => {
                self.ui.pop();
            }
            Action::Pause => self.ui.push(Overlay::Pause),
            Action::Resume => {
                self.ui.pop();
            }
            Action::Save => match self.save() {
                Ok(()) => {
                    self.ui.pop();
                    self.ui.toast(tr("toast.saved"));
                }
                Err(e) => self.ui.toast(trf("toast.save_failed", &[&e])),
            },
            Action::ExitToMenu => {
                if let Err(e) = self.save() {
                    self.ui.toast(trf("toast.save_failed", &[&e]));
                }
                self.ui.go(Screen::Menu);
                self.selection_dirty = true;
            }
            Action::ToolSelect => self.set_tool(Tool::Select),
            Action::ToolPaint => self.set_tool(Tool::Paint),
            Action::ToolWave => self.ui.toast(tr("toast.wave_stage")),
            Action::ToolLayers => {
                if self.ui.top() == Some(Overlay::Layers) {
                    self.ui.pop();
                } else {
                    self.sync_toggles();
                    self.ui.push(Overlay::Layers);
                }
            }
            Action::CloseLayers => {
                self.ui.pop();
            }
            Action::CloseCard => self.select(None),
            Action::MakeActive => {
                if let Some(s) = &mut self.session {
                    if let Some(p) = s.selected {
                        let o = s.owner_of(p);
                        if o != NO_COUNTRY {
                            s.active = Some(o);
                            s.dirty = true;
                            let name = s.country_name(o).to_string();
                            let msg = match s.mode {
                                Mode::Editor => {
                                    s.tool = Tool::Paint;
                                    trf("toast.active", &[&name])
                                }
                                Mode::Play => trf("toast.playing_as", &[&name]),
                            };
                            self.ui.toast(msg);
                        }
                    }
                }
            }
            Action::Undo | Action::Redo => {
                let Some(s) = &mut self.session else { return };
                let r = if a == Action::Undo {
                    s.history.undo(&mut s.state)
                } else {
                    s.history.redo(&mut s.state)
                };
                match r {
                    Some(ch) => {
                        s.apply_changed(&self.world, &ch);
                        self.flash = ch.provinces.last().map(|&p| (p, 0.0));
                        self.mark(&ch);
                    }
                    None => self.ui.toast(tr(if a == Action::Undo {
                        "toast.nothing_undo"
                    } else {
                        "toast.nothing_redo"
                    })),
                }
            }
            Action::ToggleLabels => {
                self.settings.show_labels = !self.settings.show_labels;
                self.settings.store();
                self.sync_toggles();
            }
            Action::ToggleProvinceBorders => {
                self.settings.show_province_borders = !self.settings.show_province_borders;
                self.settings.store();
                self.sync_toggles();
            }
            Action::ToggleHints => {
                self.settings.hints_seen = !self.settings.hints_seen;
                self.settings.store();
                self.sync_toggles();
            }
            Action::HintNext => {
                if let Some(Overlay::Hints(n)) = self.ui.top() {
                    self.ui.pop();
                    if n < 2 {
                        self.ui.push(Overlay::Hints(n + 1));
                    } else {
                        self.finish_hints();
                    }
                }
            }
            Action::HintSkip => {
                self.ui.pop();
                self.finish_hints();
            }
            Action::Backdrop => {
                if matches!(
                    self.ui.top(),
                    Some(Overlay::Pause | Overlay::Settings | Overlay::About | Overlay::Layers)
                ) {
                    self.ui.pop();
                }
            }
            Action::Absorb => {}
        }
    }

    fn finish_hints(&mut self) {
        self.settings.hints_seen = true;
        self.settings.store();
    }

    fn sync_toggles(&mut self) {
        let s = self.settings.clone();
        self.ui.set_toggle(Action::ToggleLabels, s.show_labels);
        self.ui
            .set_toggle(Action::ToggleProvinceBorders, s.show_province_borders);
        self.ui.set_toggle(Action::ToggleHints, !s.hints_seen);
    }

    fn set_tool(&mut self, t: Tool) {
        if let Some(s) = &mut self.session {
            s.tool = t;
        }
    }

    fn select(&mut self, p: Option<u32>) {
        if let Some(s) = &mut self.session {
            if s.selected != p {
                s.selected = p;
                self.selection_dirty = true;
                if p.is_some() {
                    self.ui.card.target = 1.0;
                    if self.ui.card.value < 0.05 {
                        self.ui.card.value = 0.0;
                    }
                    self.pulse = 1.0;
                } else {
                    self.ui.card.target = 0.0;
                }
            }
        }
    }

    /// A tap on the map at physical screen position `pos`.
    pub fn tap_map(&mut self, pos: [f32; 2]) {
        if self.ui.screen != Screen::Map {
            return;
        }
        let p = self.camera.to_map(pos);
        let hit = self.world.hit(p);
        let Some(s) = &mut self.session else { return };
        match (s.tool, hit) {
            (Tool::Paint, Some(prov)) if s.mode == Mode::Editor => {
                let Some(active) = s.active else {
                    self.ui.toast(tr("toast.choose_first"));
                    self.select(Some(prov));
                    return;
                };
                let e = s.state.edit_set_owner(&[prov], active);
                let ch = s.history.commit(&mut s.state, e);
                s.apply_changed(&self.world, &ch);
                if !ch.provinces.is_empty() {
                    self.flash = Some((prov, 0.0));
                }
                self.mark(&ch);
                self.select(Some(prov));
            }
            (_, h) => self.select(h),
        }
    }

    pub fn back(&mut self) -> bool {
        if self.ui.top().is_some() {
            if let Some(Overlay::Hints(_)) = self.ui.top() {
                self.finish_hints();
            }
            self.ui.pop();
            return true;
        }
        match self.ui.screen {
            Screen::Map => {
                if self.session.as_ref().and_then(|s| s.selected).is_some() {
                    self.select(None);
                } else {
                    self.ui.push(Overlay::Pause);
                }
                true
            }
            Screen::Menu => false,
        }
    }

    /// Advance animations. Returns true while something moves.
    pub fn tick(&mut self, dt: f32) -> bool {
        self.time += dt;
        let mut busy = self.ui.tick(dt);
        if self.ui.screen == Screen::Map {
            busy |= self.camera.tick(dt);
        }
        if let Some((p, t)) = self.flash {
            let t = t + dt / 0.55;
            self.flash = if t >= 1.0 { None } else { Some((p, t)) };
            busy = true;
        }
        if self.pulse > 0.0 {
            self.pulse = (self.pulse - dt / 1.2).max(0.0);
            busy = true;
        }
        busy
    }

    /// Build map labels and UI layers for a frame.
    pub fn build_frame(
        &mut self,
        r: &mut Renderer,
        size: [f32; 2],
        dpr: f32,
    ) -> (Vec<crate::ui::text::TextItem>, Vec<crate::ui::Layer>) {
        let labels = if self.settings.show_labels {
            let s = self.session.as_ref().unwrap_or(&self.menu_session);
            labels::build(&self.world, s, self.active_camera(), &mut r.text, 140)
        } else {
            Vec::new()
        };
        let view = View {
            world: &self.world,
            session: self.session.as_ref(),
            settings: &self.settings,
            size,
            dpr,
        };
        let layers = screens::build_layers(&mut self.ui, &view, &mut r.text, &mut r.icons);
        (labels, layers)
    }

    /// Push pending state changes to the GPU.
    pub fn sync_gpu(&mut self, gpu: &Gpu, r: &mut Renderer) {
        if self.gpu_dirty_all {
            let st = self.state().clone();
            r.map.refresh_all(&gpu.queue, &st);
            self.gpu_dirty_all = false;
            self.gpu_dirty.clear();
        } else if !self.gpu_dirty.is_empty() {
            let d = std::mem::take(&mut self.gpu_dirty);
            let st = self
                .session
                .as_ref()
                .map(|s| &s.state)
                .unwrap_or(&self.menu_session.state);
            r.map.refresh_provinces(&gpu.queue, st, &d);
        }
        if self.selection_dirty {
            let sel = if self.ui.screen == Screen::Map {
                self.session.as_ref().and_then(|s| s.selected)
            } else {
                None
            };
            r.map.set_selection(&gpu.device, &self.world.pack, sel);
            self.selection_dirty = false;
        }
    }

    pub fn render(
        &mut self,
        gpu: &Gpu,
        r: &mut Renderer,
        out: &wgpu::TextureView,
        size: [f32; 2],
        dpr: f32,
    ) {
        self.sync_gpu(gpu, r);
        let (labels, layers) = self.build_frame(r, size, dpr);
        let menu = self.ui.screen == Screen::Menu;
        let selected = if menu {
            None
        } else {
            self.session.as_ref().and_then(|s| s.selected)
        };
        let cam = self.active_camera().clone();
        let desc = FrameDesc {
            map: MapFrame {
                camera: &cam,
                selected,
                flash: if menu { None } else { self.flash },
                time: self.time,
                pulse: self.pulse,
                show_province_borders: self.settings.show_province_borders,
            },
            labels: &labels,
            brightness: if menu { 0.78 } else { 1.0 },
            saturation: if menu { 0.8 } else { 1.0 },
            layers: &layers,
        };
        r.render(gpu, out, &desc);
    }
}

fn continue_line(world: &World) -> Option<String> {
    let g = game::latest_save()?;
    let mode = if g.mode == "play" {
        Mode::Play
    } else {
        Mode::Editor
    };
    let mut parts = vec![mode.title().to_string(), g.era.clone()];
    if let Some(tag) = &g.active_country {
        if let Some(c) = world.pack.countries.iter().find(|c| &c.tag == tag) {
            parts.push(c.name.clone());
        }
    }
    Some(parts.join(" · "))
}

/// Frame Europe like the menu mockup (lon -12..26).
fn frame_europe(c: &mut Camera) {
    let w = 38.0;
    let z = c.viewport[0] / w;
    c.zoom = z.clamp(c.min_zoom(), c.max_zoom());
    c.center = [7.0, -60.0];
    c.pan_px([0.0, 0.0]);
}

// ---------------------------------------------------------------- winit app

pub struct App {
    core: Option<Core>,
    error: Option<String>,
    window: Option<Arc<Window>>,
    gpu: Option<Gpu>,
    surface: Option<Surface>,
    renderer: Option<Renderer>,
    gestures: Gestures,
    target: Target,
    last: Instant,
    start: Instant,
    mouse: [f32; 2],
    mouse_down: bool,
}

impl App {
    pub fn new() -> App {
        App {
            core: None,
            error: None,
            window: None,
            gpu: None,
            surface: None,
            renderer: None,
            gestures: Gestures::new(1.0),
            target: Target::None,
            last: Instant::now(),
            start: Instant::now(),
            mouse: [0.0; 2],
            mouse_down: false,
        }
    }

    fn now(&self) -> f64 {
        self.start.elapsed().as_secs_f64()
    }

    fn size_dpr(&self) -> ([f32; 2], f32) {
        let w = self.window.as_ref().unwrap();
        let s = w.inner_size();
        let dpr = w.scale_factor() as f32;
        ([s.width as f32 / dpr, s.height as f32 / dpr], dpr)
    }

    fn init_gpu(&mut self, el: &ActiveEventLoop) -> Result<(), String> {
        let window = self.window.clone().unwrap();
        let display = el.owned_display_handle();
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
                match Gpu::new(b, Some((window.clone(), display.clone()))) {
                    Ok((g, s)) => {
                        self.gpu = Some(g);
                        let s = s.unwrap();
                        self.configure(s);
                        break;
                    }
                    Err(e) => {
                        log::warn!("backend {b:?} failed: {e}");
                        last_err = e;
                    }
                }
            }
            if self.gpu.is_none() {
                return Err(last_err);
            }
        } else {
            let gpu = self.gpu.as_ref().unwrap();
            let s = gpu
                .instance
                .create_surface(window)
                .map_err(|e| e.to_string())?;
            self.configure(s);
        }
        Ok(())
    }

    fn configure(&mut self, surface: wgpu::Surface<'static>) {
        let gpu = self.gpu.as_ref().unwrap();
        let size = self.window.as_ref().unwrap().inner_size();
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
            width: size.width.max(1),
            height: size.height.max(1),
            present_mode: wgpu::PresentMode::Fifo,
            desired_maximum_frame_latency: 2,
            alpha_mode: alpha,
            view_formats: vec![],
        };
        surface.configure(&gpu.device, &config);
        self.surface = Some(Surface { surface, config });
        let core = self.core.as_ref().unwrap();
        match &mut self.renderer {
            Some(r) if r.format == format => {
                r.resize(gpu, (config_w(&self.surface), config_h(&self.surface)))
            }
            _ => {
                self.renderer = Some(Renderer::new(
                    gpu,
                    format,
                    (size.width.max(1), size.height.max(1)),
                    &core.world.pack,
                    core.state(),
                ));
                self.core.as_mut().unwrap().gpu_dirty_all = true;
                self.core.as_mut().unwrap().selection_dirty = true;
            }
        }
    }

    fn resized(&mut self) {
        let Some(win) = &self.window else { return };
        let s = win.inner_size();
        if let (Some(gpu), Some(surf)) = (&self.gpu, &mut self.surface) {
            if s.width > 0 && s.height > 0 {
                surf.config.width = s.width;
                surf.config.height = s.height;
                surf.surface.configure(&gpu.device, &surf.config);
                if let Some(r) = &mut self.renderer {
                    r.resize(gpu, (s.width, s.height));
                }
            }
        }
        let (size, dpr) = self.size_dpr();
        self.gestures.set_dpr(dpr);
        if let Some(c) = &mut self.core {
            c.resize(size, dpr, platform::insets_px());
        }
        win.request_redraw();
    }

    fn redraw(&mut self) {
        let dt = self.last.elapsed().as_secs_f32().min(0.1);
        self.last = Instant::now();
        let (size, dpr) = self.size_dpr();
        let (Some(gpu), Some(surf), Some(r), Some(core)) =
            (&self.gpu, &self.surface, &mut self.renderer, &mut self.core)
        else {
            return;
        };
        let busy = core.tick(dt);
        let frame = match surf.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(t)
            | wgpu::CurrentSurfaceTexture::Suboptimal(t) => t,
            wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => {
                surf.surface.configure(&gpu.device, &surf.config);
                self.window.as_ref().unwrap().request_redraw();
                return;
            }
            other => {
                log::warn!("surface: {other:?}");
                self.window.as_ref().unwrap().request_redraw();
                return;
            }
        };
        let view = frame.texture.create_view(&Default::default());
        core.render(gpu, r, &view, size, dpr);
        gpu.queue.present(frame);
        if busy || core.camera.is_animating() || core.flash.is_some() {
            self.window.as_ref().unwrap().request_redraw();
        }
    }

    fn pointer(&mut self, g: Gesture) {
        let Some(core) = &mut self.core else { return };
        match g {
            Gesture::Down { pos } => {
                core.camera.stop();
                self.target = match core.ui.hit_test(pos).copied() {
                    Some(h) if h.disabled => Target::Blocked,
                    Some(h) => {
                        core.ui.set_pressed(Some(h.action));
                        Target::Ui(h.action)
                    }
                    None if core.ui.screen == Screen::Map => Target::Map,
                    None => Target::None,
                };
            }
            Gesture::Cancel => {
                core.ui.set_pressed(None);
                if let Target::Ui(_) = self.target {
                    self.target = Target::Blocked;
                }
            }
            Gesture::Tap { pos } => match self.target {
                Target::Ui(a) => {
                    core.ui.set_pressed(None);
                    if core.ui.hit_test(pos).map(|h| h.action) == Some(a) {
                        core.action(a);
                    }
                }
                Target::Map => core.tap_map(pos),
                _ => {}
            },
            Gesture::DoubleTap { pos } => {
                if self.target == Target::Map {
                    core.camera.animate_zoom(pos, 2.2, 0.32);
                } else if let Target::Ui(a) = self.target {
                    core.ui.set_pressed(None);
                    if core.ui.hit_test(pos).map(|h| h.action) == Some(a) {
                        core.action(a);
                    }
                }
            }
            Gesture::Pan { delta } => {
                if self.target == Target::Map {
                    core.camera.pan_px(delta);
                }
            }
            Gesture::Zoom { at, factor } => {
                if self.target == Target::Map {
                    core.camera.zoom_at(at, factor);
                }
            }
            Gesture::Fling { velocity } => {
                if self.target == Target::Map {
                    core.camera.fling(velocity);
                }
            }
            Gesture::Up { .. } => {
                core.ui.set_pressed(None);
            }
        }
        if let Some(w) = &self.window {
            w.request_redraw();
        }
    }

    fn handle_gestures(&mut self, gs: Vec<Gesture>) {
        for g in gs {
            self.pointer(g);
        }
    }
}

impl Default for App {
    fn default() -> Self {
        App::new()
    }
}

fn config_w(s: &Option<Surface>) -> u32 {
    s.as_ref().map(|s| s.config.width).unwrap_or(1)
}

fn config_h(s: &Option<Surface>) -> u32 {
    s.as_ref().map(|s| s.config.height).unwrap_or(1)
}

impl ApplicationHandler for App {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if self.window.is_none() {
            let attrs = Window::default_attributes()
                .with_title("Tidemark")
                .with_inner_size(winit::dpi::LogicalSize::new(390.0, 844.0));
            match el.create_window(attrs) {
                Ok(w) => self.window = Some(Arc::new(w)),
                Err(e) => {
                    log::error!("window: {e}");
                    el.exit();
                    return;
                }
            }
        }
        let (size, dpr) = self.size_dpr();
        if self.core.is_none() && self.error.is_none() {
            match World::load() {
                Ok(w) => self.core = Some(Core::new(w, size, dpr)),
                Err(e) => {
                    let msg = trf("error.no_data", &[&e]);
                    log::error!("{msg}");
                    self.error = Some(msg);
                }
            }
        }
        if self.core.is_none() {
            el.exit();
            return;
        }
        if let Err(e) = self.init_gpu(el) {
            log::error!("{}", trf("error.no_gpu", &[&e]));
            el.exit();
            return;
        }
        self.gestures.set_dpr(dpr);
        if let Some(c) = &mut self.core {
            c.resize(size, dpr, platform::insets_px());
        }
        self.last = Instant::now();
        self.window.as_ref().unwrap().request_redraw();
    }

    fn suspended(&mut self, _el: &ActiveEventLoop) {
        if let Some(c) = &mut self.core {
            c.autosave();
        }
        // the native window is gone on Android; keep the device and renderer
        self.surface = None;
        self.gestures.cancel_all();
    }

    fn window_event(&mut self, el: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => {
                if let Some(c) = &mut self.core {
                    c.autosave();
                }
                el.exit();
            }
            WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => self.resized(),
            WindowEvent::RedrawRequested => self.redraw(),
            WindowEvent::Touch(t) => {
                let p = [t.location.x as f32, t.location.y as f32];
                let now = self.now();
                let gs = match t.phase {
                    TouchPhase::Started => self.gestures.down(t.id, p, now),
                    TouchPhase::Moved => self.gestures.moved(t.id, p, now),
                    TouchPhase::Ended => self.gestures.up(t.id, p, now),
                    TouchPhase::Cancelled => self.gestures.cancel_all(),
                };
                self.handle_gestures(gs);
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.mouse = [position.x as f32, position.y as f32];
                if self.mouse_down {
                    let now = self.now();
                    let gs = self.gestures.moved(u64::MAX, self.mouse, now);
                    self.handle_gestures(gs);
                }
            }
            WindowEvent::MouseInput {
                state,
                button: MouseButton::Left,
                ..
            } => {
                let now = self.now();
                let gs = if state == ElementState::Pressed {
                    self.mouse_down = true;
                    self.gestures.down(u64::MAX, self.mouse, now)
                } else {
                    self.mouse_down = false;
                    self.gestures.up(u64::MAX, self.mouse, now)
                };
                self.handle_gestures(gs);
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let dy = match delta {
                    MouseScrollDelta::LineDelta(_, y) => y,
                    MouseScrollDelta::PixelDelta(p) => p.y as f32 / 60.0,
                };
                if let Some(c) = &mut self.core {
                    if c.ui.screen == Screen::Map {
                        c.camera.zoom_at(self.mouse, 1.15f32.powf(dy));
                    }
                }
                if let Some(w) = &self.window {
                    w.request_redraw();
                }
            }
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => {
                let back = matches!(
                    event.logical_key,
                    Key::Named(NamedKey::BrowserBack)
                        | Key::Named(NamedKey::GoBack)
                        | Key::Named(NamedKey::Escape)
                );
                if back {
                    let handled = self.core.as_mut().map(|c| c.back()).unwrap_or(false);
                    if !handled {
                        if let Some(c) = &mut self.core {
                            c.autosave();
                        }
                        platform::leave(el);
                    }
                    if let Some(w) = &self.window {
                        w.request_redraw();
                    }
                }
            }
            WindowEvent::Focused(false) => {
                let gs = self.gestures.cancel_all();
                self.handle_gestures(gs);
                if let Some(c) = &mut self.core {
                    c.autosave();
                }
            }
            _ => {}
        }
        if self
            .core
            .as_ref()
            .map(|c| c.exit_requested)
            .unwrap_or(false)
        {
            el.exit();
        }
    }

    fn about_to_wait(&mut self, _el: &ActiveEventLoop) {
        if let (Some(w), Some(c)) = (&self.window, &self.core) {
            if c.camera.is_animating() && c.ui.screen == Screen::Map {
                w.request_redraw();
            }
        }
    }
}

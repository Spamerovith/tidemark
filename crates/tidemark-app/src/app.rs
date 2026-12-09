//! Game logic and UI state: sessions, actions, map taps, frame building.

use tidemark_core::pack::NO_COUNTRY;
use tidemark_core::state::{Changed, MapState};

use crate::actions::Action;
use crate::camera::Camera;
use crate::game::{self, Mode, Session, Settings, Tool, World};
use crate::gpu::Gpu;
use crate::labels;
use crate::map_gfx::MapFrame;
use crate::render::{FrameDesc, Renderer};
use crate::screens::{self, Overlay, Screen, Ui, View};
use crate::strings::{tr, trf};
use crate::update::{self, Updater};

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
    pub updater: Updater,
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
            updater: {
                let mut u = Updater::default();
                u.start_check();
                u
            },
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
            Action::UpdateNow => match &self.updater.state {
                update::State::Ready { .. } => self.install_update(),
                _ => self.updater.start_download(),
            },
            Action::UpdateLater => {
                self.updater.dismissed = true;
                if self.ui.top() == Some(Overlay::Update) {
                    self.ui.pop();
                }
            }
            Action::Absorb => {}
        }
    }

    fn install_update(&mut self) {
        // make sure nothing is lost even if the installer kills the process
        self.autosave();
        match self.updater.install() {
            0 => {}
            1 => self.ui.toast(tr("update.permission")),
            _ => self.ui.toast(tr("update.install_failed")),
        }
    }

    fn poll_updates(&mut self) {
        for m in self.updater.poll() {
            match m {
                update::Msg::Available(_) if !self.updater.dismissed => {
                    // an update card above everything except a running hint
                    self.ui.overlays.retain(|o| *o != Overlay::Update);
                    self.ui.push(Overlay::Update);
                }
                update::Msg::Downloaded(_) => self.install_update(),
                update::Msg::Failed(_)
                    if matches!(self.updater.state, update::State::Failed(_)) =>
                {
                    self.ui.toast(tr("update.failed"))
                }
                _ => {}
            }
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
            if self.ui.top() == Some(Overlay::Update) {
                self.updater.dismissed = true;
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
        self.poll_updates();
        let mut busy =
            self.ui.tick(dt) || self.updater.busy() && self.ui.top() == Some(Overlay::Update);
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
            updater: &self.updater,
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

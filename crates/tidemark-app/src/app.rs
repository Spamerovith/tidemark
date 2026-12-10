//! Game logic and UI state: sessions, actions, map taps, frame building.

use tidemark_core::pack::NO_COUNTRY;
use tidemark_core::save::SaveGame;
use tidemark_core::state::{Changed, MapState};
use tidemark_core::strategic::SiteKind;

use crate::actions::Action;
use crate::app_play::Drawing;
use crate::camera::Camera;
use crate::game::{self, Mode, Session, Settings, Tool, World};
use crate::gpu::Gpu;
use crate::labels;
use crate::map_gfx::{FrontCache, MapFrame};
use crate::platform;
use crate::render::{FrameDesc, Renderer};
use crate::screens::{self, Overlay, SaveRow, Screen, Ui, View};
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
    /// Editor: regions changing hands: (province, old owner, 0..1).
    pub sweeps: Vec<(u32, u16, f32)>,
    /// Editor: regions taken by tapping, with whom they belonged to.
    pub taken: std::collections::HashMap<u32, u16>,
    /// "Start over" was tapped once.
    pub reset_armed: bool,
    pub pulse: f32,
    pub time: f32,
    /// Province colours/owners on the GPU need a full refresh.
    pub gpu_dirty_all: bool,
    pub gpu_dirty: Vec<u32>,
    pub selection_dirty: bool,
    pub exit_requested: bool,
    pub updater: Updater,
    /// Provinces were cut or restored: meshes need a rebuild.
    pub geometry_dirty: bool,
    /// The AI cut provinces and the meshes are not rebuilt yet.
    pub cuts_pending: bool,
    pub rebuild_wait: f32,
    pub warn_wait: f32,
    pub drawing: Option<Drawing>,
    /// Country waiting for a new name from the text dialog.
    pub renaming: Option<u16>,
    /// Suggested name of a save waiting for the text dialog.
    pub naming_save: Option<String>,
    /// Per (province, attacker): the border an attack starts from and how
    /// deep the province is. Cleared when land changes hands.
    pub front_cache: FrontCache,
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
            geometry_dirty: false,
            cuts_pending: false,
            rebuild_wait: 0.0,
            warn_wait: 0.0,
            drawing: None,
            renaming: None,
            naming_save: None,
            front_cache: Default::default(),
            sweeps: Vec::new(),
            taken: Default::default(),
            reset_armed: false,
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

    pub(crate) fn mark(&mut self, ch: &Changed) {
        if !ch.countries.is_empty() {
            self.gpu_dirty_all = true;
        }
        self.gpu_dirty.extend_from_slice(&ch.provinces);
    }

    // ------------------------------------------------------------ sessions

    pub(crate) fn open_session(&mut self, s: Session, camera: Option<[f32; 3]>) {
        self.session = Some(s);
        self.sweeps.clear();
        self.taken.clear();
        self.reset_armed = false;
        if let Some(s) = &mut self.session {
            if s.mode == Mode::Editor {
                s.tool = Tool::Paint;
            }
        }
        self.geometry_dirty = true;
        self.cuts_pending = false;
        self.drawing = None;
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
                        let s = Session::from_save(&mut self.world, &g);
                        self.open_session(s, Some(g.camera));
                        return;
                    }
                    Err(e) => self.ui.toast(trf("toast.load_failed", &[&e])),
                }
            }
        }
        self.world.restore(&[]);
        let mut s = Session::new(&self.world, mode);
        s.difficulty = self.settings.difficulty;
        self.open_session(s, None);
    }

    fn continue_latest(&mut self) {
        let g =
            game::latest_save().or_else(|| game::list_saves().into_iter().next().map(|e| e.game));
        if let Some(g) = g {
            let s = Session::from_save(&mut self.world, &g);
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

    /// "Save": ask how to call it (without a dialog, use the suggestion).
    fn ask_save_name(&mut self) {
        let Some(s) = &self.session else { return };
        let mut name = match s.active {
            Some(c) => s.country_name(c).to_string(),
            None => s.mode.title().to_string(),
        };
        let taken = game::list_saves();
        let base = name.clone();
        let mut n = 2;
        while taken.iter().any(|e| e.game.title == name) {
            name = format!("{base} {n}");
            n += 1;
        }
        if platform::prompt_text(tr("saves.name_title"), &name) {
            self.naming_save = Some(name);
        } else {
            self.save_as(&name);
        }
    }

    /// The answer of the name dialog, once there is one.
    pub fn poll_save_name(&mut self) {
        if self.naming_save.is_none() {
            return;
        }
        let Some(text) = platform::take_text() else {
            return;
        };
        self.naming_save = None;
        // an empty answer means the dialog was cancelled
        let name = text.trim();
        if !name.is_empty() {
            self.save_as(name);
        }
    }

    /// Keep the current game as a save called `name`.
    pub fn save_as(&mut self, name: &str) {
        let cam = [
            self.camera.center[0],
            self.camera.center[1],
            self.camera.zoom,
        ];
        let Some(s) = &self.session else { return };
        let mut g = s.to_save(&self.world, cam, game::now_secs());
        g.title = name.to_string();
        match game::write_named(&g).and_then(|()| self.save()) {
            Ok(()) => {
                if self.ui.top() == Some(Overlay::Pause) {
                    self.ui.pop();
                }
                self.ui.toast(trf("toast.saved_as", &[name]));
            }
            Err(e) => self.ui.toast(trf("toast.save_failed", &[&e])),
        }
    }

    fn refresh_saves(&mut self) {
        let now = game::now_secs();
        self.ui.saves = game::list_saves()
            .into_iter()
            .map(|e| {
                let g = &e.game;
                let name = if g.title.is_empty() {
                    tr("saves.auto").to_string()
                } else {
                    g.title.clone()
                };
                // short enough for one line: country (or mode), year, age
                let country = g
                    .active_country
                    .as_ref()
                    .and_then(|t| self.world.pack.countries.iter().find(|c| &c.tag == t));
                let mut detail = vec![match (&g.play, country) {
                    (Some(_), Some(c)) => c.name.clone(),
                    _ => Mode::Editor.title().to_string(),
                }];
                if let Some(p) = &g.play {
                    detail.push(trf("saves.year", &[&p.year().to_string()]));
                }
                detail.push(ago(now.saturating_sub(g.saved_at)));
                SaveRow {
                    file: e.file,
                    name,
                    detail: detail.join(" · "),
                }
            })
            .collect();
    }

    fn open_saves(&mut self) {
        self.refresh_saves();
        self.ui.saves_page = 0;
        self.ui.delete_armed = None;
        self.ui.push(Overlay::Saves);
    }

    fn load_save(&mut self, i: usize) {
        let Some(file) = self.ui.saves.get(i).map(|r| r.file.clone()) else {
            return;
        };
        let Some(e) = game::list_saves().into_iter().find(|e| e.file == file) else {
            return;
        };
        // the game being left is kept in its autosave slot
        self.autosave();
        self.drawing = None;
        let s = Session::from_save(&mut self.world, &e.game);
        self.open_session(s, Some(e.game.camera));
        if let Some(s) = &mut self.session {
            s.dirty = true;
        }
        self.geometry_dirty = true;
        self.gpu_dirty_all = true;
        self.selection_dirty = true;
    }

    /// The first tap arms the button, the second one deletes.
    fn delete_save(&mut self, i: u16) {
        if self.ui.delete_armed != Some(i) {
            self.ui.delete_armed = Some(i);
            self.ui.toast(tr("saves.confirm_delete"));
            return;
        }
        self.ui.delete_armed = None;
        let Some(file) = self.ui.saves.get(i as usize).map(|r| r.file.clone()) else {
            return;
        };
        if let Err(e) = game::delete_save(&file) {
            self.ui.toast(trf("toast.save_failed", &[&e]));
        }
        self.refresh_saves();
        self.ui.continue_line = continue_line(&self.world);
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
            Action::Scenarios => self.ui.push(Overlay::Scenarios),
            Action::CloseScenarios => {
                self.ui.pop();
            }
            Action::StartScenario(i) => self.start_scenario(i as usize),
            Action::CycleDifficulty => {
                self.settings.difficulty = self.settings.difficulty.next();
                self.settings.store();
            }
            Action::CycleSpeed => {
                if let Some(s) = &mut self.session {
                    s.speed = (s.speed + 1) % 4;
                }
            }
            Action::SetStance(i) => self.set_stance(i),
            Action::BuyStep(i) => self.ui.buy_step = i,
            Action::PlaceAirDefence => self.place_site(SiteKind::AirDefence),
            Action::PlaceSilo => self.place_site(SiteKind::Silo),
            Action::Strike => self.strike_selected(),
            Action::CycleBrush => {
                if let Some(s) = &mut self.session {
                    s.brush = (s.brush + 1) % 3;
                    s.tool = Tool::Wave;
                }
            }
            Action::KeepPlaying => self.keep_playing(),
            Action::DeclareWar => self.declare_war(),
            Action::OfferPeace => self.offer_peace(),
            Action::OfferAlliance => self.offer_alliance(),
            Action::LeaveAlliance => self.leave_alliance(),
            Action::OpenArmy => self.open_panel(Overlay::Army),
            Action::OpenScience => self.open_panel(Overlay::Science),
            Action::ClosePanel => {
                self.ui.pop();
            }
            Action::Buy(i) => self.buy(i as usize),
            Action::Research(i) => self.research(i as usize),
            Action::ResearchTab(i) => self.ui.research_tab = i,
            Action::SelectTech(i) => self.select_tech(i as usize),
            Action::ShowTech(i) => {
                self.select_tech(i as usize);
                // asked for from the army screen or from the map
                if self.ui.top() != Some(Overlay::Science) {
                    if self.ui.top() == Some(Overlay::Army) {
                        self.ui.pop();
                    }
                    self.open_panel(Overlay::Science);
                }
            }
            Action::ArmyTab(i) => {
                self.ui.army_tab = i;
                self.ui.army_pick = 0;
            }
            Action::ArmyPick(i) => self.ui.army_pick = i,
            Action::Build(i) => self.build(i as usize),
            Action::NewCountry => self.new_country(),
            Action::PickCountry => {
                if let Some(s) = &mut self.session {
                    s.active = None;
                    s.tool = Tool::Paint;
                }
                self.select(None);
                self.ui.toast(tr("editor.pick"));
            }
            Action::ResetMap => self.reset_map(),
            Action::CycleColor => self.cycle_color(),
            Action::Annex => self.annex(),
            Action::Rename => self.rename_selected(),
            Action::ExportMap => self.export_map(),
            Action::ImportMap => self.import_map(),
            Action::ToggleSound => {
                self.settings.sound = !self.settings.sound;
                self.settings.store();
                self.sync_toggles();
            }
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
            Action::Save => self.ask_save_name(),
            Action::OpenSaves => self.open_saves(),
            Action::CloseSaves => {
                self.ui.pop();
            }
            Action::LoadSave(i) => self.load_save(i as usize),
            Action::DeleteSave(i) => self.delete_save(i),
            Action::SavesPage(i) => {
                self.ui.saves_page = i;
                self.ui.delete_armed = None;
            }
            Action::ExitToMenu => {
                if let Err(e) = self.save() {
                    self.ui.toast(trf("toast.save_failed", &[&e]));
                }
                self.ui.go(Screen::Menu);
                self.selection_dirty = true;
                self.session = None;
                self.drawing = None;
                self.world.restore(&[]);
                self.geometry_dirty = true;
                self.gpu_dirty_all = true;
            }
            Action::ToolSelect => self.set_tool(Tool::Select),
            Action::ToolPaint => self.set_tool(Tool::Paint),
            Action::ToolWave => {
                let ready = self.session.as_ref().is_some_and(|s| s.active.is_some());
                if ready {
                    self.set_tool(Tool::Wave);
                    self.select(None);
                    self.ui.toast(tr("wave.how"));
                } else {
                    self.ui.toast(tr("toast.choose_first"));
                }
            }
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
                let mut started = false;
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
                                Mode::Play => {
                                    if s.play.is_none() {
                                        s.begin_play(&self.world, o);
                                        started = true;
                                    }
                                    trf("wave.start", &[&name])
                                }
                            };
                            self.ui.toast(msg);
                        }
                    }
                }
                if started
                    || self
                        .session
                        .as_ref()
                        .is_some_and(|s| s.mode == Mode::Editor)
                {
                    self.select(None);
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
                    Some(
                        Overlay::Pause
                            | Overlay::Saves
                            | Overlay::Settings
                            | Overlay::About
                            | Overlay::Layers
                            | Overlay::Army
                    )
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
        self.ui.set_toggle(Action::ToggleSound, s.sound);
    }

    fn set_tool(&mut self, t: Tool) {
        if let Some(s) = &mut self.session {
            s.tool = t;
        }
    }

    pub(crate) fn select(&mut self, p: Option<u32>) {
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
            (Tool::Paint, Some(prov)) if s.mode == Mode::Editor => self.edit_tap(prov),
            (_, h) => self.select(h),
        }
    }

    /// Editor: the first tap chooses a country, the next ones give it
    /// regions. Tapping a region just taken gives it back.
    fn edit_tap(&mut self, prov: u32) {
        let Some(s) = &mut self.session else { return };
        self.reset_armed = false;
        let owner = s.owner_of(prov);
        let Some(active) = s.active else {
            if owner != NO_COUNTRY {
                s.active = Some(owner);
                s.dirty = true;
                let name = s.country_name(owner).to_string();
                self.flash = Some((prov, 0.0));
                self.select(None);
                self.ui.toast(trf("editor.chosen", &[&name]));
            }
            return;
        };
        let to = if owner != active {
            self.taken.insert(prov, owner);
            active
        } else if let Some(before) = self.taken.remove(&prov) {
            before
        } else {
            self.flash = Some((prov, 0.0));
            return;
        };
        let e = s.state.edit_set_owner(&[prov], to);
        let ch = s.history.commit(&mut s.state, e);
        s.apply_changed(&self.world, &ch);
        self.sweep(&[(prov, owner)]);
        self.mark(&ch);
        self.select(None);
    }

    /// Animate regions changing hands.
    pub(crate) fn sweep(&mut self, changed: &[(u32, u16)]) {
        for &(p, old) in changed.iter().take(64) {
            self.sweeps.retain(|w| w.0 != p);
            self.sweeps.push((p, old, 0.0));
            self.flash = Some((p, 0.0));
        }
    }

    /// Editor: back to the untouched map.
    fn reset_map(&mut self) {
        if !self.reset_armed {
            self.reset_armed = true;
            self.ui.toast(tr("editor.reset_confirm"));
            return;
        }
        let camera = [
            self.camera.center[0],
            self.camera.center[1],
            self.camera.zoom,
        ];
        self.drawing = None;
        self.world.restore(&[]);
        let s = Session::new(&self.world, Mode::Editor);
        self.open_session(s, Some(camera));
        self.select(None);
        if let Err(e) = self.save() {
            self.ui.toast(trf("toast.save_failed", &[&e]));
        } else {
            self.ui.toast(tr("editor.reset_done"));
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
        busy |= self.tick_game(dt);
        if self.ui.screen == Screen::Map {
            busy |= self.camera.tick(dt);
        }
        if let Some((p, t)) = self.flash {
            let t = t + dt / 0.55;
            self.flash = if t >= 1.0 { None } else { Some((p, t)) };
            busy = true;
        }
        if !self.sweeps.is_empty() {
            for w in &mut self.sweeps {
                w.2 += dt / 0.7;
            }
            self.sweeps.retain(|w| w.2 < 1.0);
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
            camera: match self.ui.screen {
                Screen::Menu => &self.menu_camera,
                Screen::Map => &self.camera,
            },
            drawing: self.drawing.as_ref(),
            size,
            dpr,
        };
        let layers = screens::build_layers(&mut self.ui, &view, &mut r.text, &mut r.icons);
        (labels, layers)
    }

    /// Push pending state changes to the GPU.
    pub fn sync_gpu(&mut self, gpu: &Gpu, r: &mut Renderer) {
        if self.geometry_dirty {
            r.map.rebuild_geometry(&gpu.device, &self.world.pack);
            self.geometry_dirty = false;
            self.selection_dirty = true;
        }
        // who is on which side, for the front lines
        let sides = self.sides();
        if sides != r.map.sides || self.marked() != r.map.marked {
            r.map.sides = sides;
            r.map.marked = self.marked();
            self.gpu_dirty_all = true;
        }
        if self.gpu_dirty_all || !self.gpu_dirty.is_empty() {
            self.front_cache.clear();
        }
        let fronts = self.fronts();
        r.map.set_fronts(&gpu.queue, self.state(), &fronts);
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
    match game::latest_save() {
        Some(g) => Some(describe(world, &g)),
        // only named saves are left: the load button must stay
        None => game::list_saves().first().map(|e| describe(world, &e.game)),
    }
}

/// "Mode · era · country" of a save.
fn describe(world: &World, g: &SaveGame) -> String {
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
    parts.join(" · ")
}

fn ago(secs: u64) -> String {
    let n = |v: u64| v.to_string();
    match secs {
        0..=59 => tr("saves.now").to_string(),
        60..=3599 => trf("saves.minutes", &[&n(secs / 60)]),
        3600..=86_399 => trf("saves.hours", &[&n(secs / 3600)]),
        _ => trf("saves.days", &[&n(secs / 86_400)]),
    }
}

/// Frame Europe like the menu mockup (lon -12..26).
fn frame_europe(c: &mut Camera) {
    let w = 38.0;
    let z = c.viewport[0] / w;
    c.zoom = z.clamp(c.min_zoom(), c.max_zoom());
    c.center = [7.0, -60.0];
    c.pan_px([0.0, 0.0]);
}

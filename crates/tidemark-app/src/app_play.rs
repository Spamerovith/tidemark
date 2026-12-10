//! Drawing strokes, running the game clock and the editor's country tools.

use std::collections::{BTreeMap, HashMap};

use tidemark_core::geom::P2;
use tidemark_core::military::{Stance, Tech, BUILDINGS, UNITS};
use tidemark_core::pack::{WorldPack, NO_COUNTRY, NO_PROVINCE};
use tidemark_core::palette;
use tidemark_core::rules::{AttackError, Event, Goal, Outcome, Tick, MAX_PROVINCES};
use tidemark_core::save::SaveGame;
use tidemark_core::scenario;
use tidemark_core::split::{self, Cut, Stroke};
use tidemark_core::state::{Changed, CountryState, Edit, MapState};
use tidemark_core::strategic::{SiteError, SiteKind, StrikeError};
use tidemark_core::tech::CATEGORIES;
use tidemark_core::LANDING_WEEKS;

use crate::app::Core;
use crate::game::{self, Mode, Session, Tool};
use crate::map_gfx::{FrontCache, FrontShape, MAX_SEGMENTS};
use crate::platform::{self, Sound};
use crate::play_ui::short;
use crate::screens::{Overlay, Screen};
use crate::strings::{tr, trf};

/// Stroke width presets, logical px.
pub const BRUSH_PX: [f32; 3] = [18.0, 32.0, 56.0];
/// Game speed multipliers.
pub const SPEEDS: [f32; 4] = [0.0, 1.0, 2.0, 4.0];
/// Seconds between mesh rebuilds caused by the AI.
const REBUILD_PERIOD: f32 = 0.8;

/// A line being drawn by the finger, in physical screen px.
#[derive(Clone, Debug, Default)]
pub struct Drawing {
    pub points: Vec<[f32; 2]>,
}

impl Core {
    /// True if a one-finger drag on the map should draw instead of pan.
    pub fn wave_ready(&self) -> bool {
        if self.ui.screen != Screen::Map {
            return false;
        }
        let Some(s) = &self.session else { return false };
        if s.tool != Tool::Wave {
            return false;
        }
        match s.mode {
            Mode::Editor => s.active.is_some(),
            Mode::Play => s.play.as_ref().is_some_and(|p| p.outcome.is_none()),
        }
    }

    /// Start drawing. A drag only draws when it begins on the active
    /// country's land; anywhere else it moves the map as usual.
    pub fn stroke_begin(&mut self, pos: [f32; 2]) -> bool {
        self.drawing = None;
        if !self.wave_ready() {
            return false;
        }
        let Some(s) = &self.session else { return false };
        if s.mode == Mode::Play {
            let p = self.camera.to_map(pos);
            let own = self
                .world
                .hit(p)
                .is_some_and(|h| Some(s.owner_of(h)) == s.active);
            if !own {
                return false;
            }
        }
        self.drawing = Some(Drawing { points: vec![pos] });
        true
    }

    pub fn stroke_move(&mut self, delta: [f32; 2]) {
        if let Some(d) = &mut self.drawing {
            if let Some(&last) = d.points.last() {
                d.points.push([last[0] + delta[0], last[1] + delta[1]]);
            }
        }
    }

    pub fn stroke_abort(&mut self) {
        self.drawing = None;
    }

    /// The finger was lifted: attack along the drawn line.
    pub fn stroke_end(&mut self) {
        let Some(d) = self.drawing.take() else { return };
        let length: f32 = d
            .points
            .windows(2)
            .map(|w| (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]))
            .sum();
        if length < 24.0 * self.camera.dpr {
            return;
        }
        let brush = self.session.as_ref().map(|s| s.brush).unwrap_or(1) as usize;
        let width = BRUSH_PX[brush.min(2)] * self.camera.dpr / self.camera.zoom;
        let points: Vec<P2> = d.points.iter().map(|&p| self.camera.to_map(p)).collect();
        self.attack(Stroke::new(&points, width).filled());
    }

    /// Attack (play) or repaint (editor) the strip under a stroke in map space.
    pub fn attack(&mut self, stroke: Stroke) {
        let Some(s) = &mut self.session else { return };
        let Some(active) = s.active else { return };
        match s.mode {
            Mode::Play => {
                let Some(play) = &mut s.play else { return };
                let plan = match play.plan(&self.world.pack, &s.state, active, stroke, None) {
                    Ok(p) => p,
                    Err(e) => {
                        let text = match e {
                            AttackError::NotFromOwnLand => tr("wave.from_home").to_string(),
                            AttackError::NoTarget => tr("wave.no_target").to_string(),
                            AttackError::NoArmy => tr("wave.no_army").to_string(),
                            AttackError::NoRoute => tr("wave.no_route").to_string(),
                            AttackError::NotAtWar(c) => {
                                trf("wave.not_at_war", &[s.country_name(c)])
                            }
                        };
                        self.ui.toast(text);
                        return;
                    }
                };
                if let Some(cut) = play.execute(&mut self.world.pack, &mut s.state, &plan) {
                    s.cuts.push(cut);
                    self.world.reindex();
                    self.geometry_dirty = true;
                    self.gpu_dirty_all = true;
                }
                s.dirty = true;
                self.ui.toast(if plan.landing {
                    trf("wave.landing", &[&format!("{LANDING_WEEKS:.0}")])
                } else {
                    tr("wave.launched").to_string()
                });
                if s.speed == 0 {
                    s.speed = 1;
                }
            }
            Mode::Editor => {
                let covers =
                    split::cover(&self.world.pack, &stroke, |p| s.state.owner(p) != active);
                if covers.is_empty() {
                    self.ui.toast(tr("wave.no_target"));
                    return;
                }
                let to_split: Vec<u32> = covers
                    .iter()
                    .filter(|c| c.split)
                    .map(|c| c.province)
                    .collect();
                let keys: Vec<String> = to_split
                    .iter()
                    .map(|&p| self.world.pack.provinces[p as usize].key.clone())
                    .collect();
                let pieces = split::apply_cut(&mut self.world.pack, &stroke, &to_split);
                for pc in &pieces {
                    let o = s.state.owner(pc.parent);
                    s.state.owners.push(o);
                }
                let targets: Vec<u32> = covers
                    .iter()
                    .filter_map(|c| match pieces.iter().find(|p| p.parent == c.province) {
                        Some(p) => Some(p.child),
                        None if c.split => None,
                        None => Some(c.province),
                    })
                    .collect();
                if !pieces.is_empty() {
                    s.cuts.push(Cut {
                        stroke,
                        provinces: keys,
                    });
                    self.world.reindex();
                    self.geometry_dirty = true;
                    self.gpu_dirty_all = true;
                }
                let e: Edit = s.state.edit_set_owner(&targets, active);
                let ch = s.history.commit(&mut s.state, e);
                s.apply_changed(&self.world, &ch);
                s.dirty = true;
                self.mark(&ch);
            }
        }
        self.sound(Sound::Attack);
        self.select(None);
    }

    fn sound(&self, s: Sound) {
        if self.settings.sound {
            platform::play_sound(s);
        }
    }

    /// Advance the running game and wave animations. True while they move.
    pub fn tick_game(&mut self, dt: f32) -> bool {
        self.poll_rename();
        self.poll_save_name();
        let mut busy =
            self.drawing.is_some() || self.renaming.is_some() || self.naming_save.is_some();
        self.rebuild_wait = (self.rebuild_wait - dt).max(0.0);
        self.warn_wait = (self.warn_wait - dt).max(0.0);

        if self.ui.screen != Screen::Map
            || self
                .ui
                .overlays
                .iter()
                .any(|o| !matches!(o, Overlay::Hints(_)))
        {
            return busy;
        }
        let Some(s) = &mut self.session else {
            return busy;
        };
        let speed = SPEEDS[s.speed.min(3) as usize];
        let Some(play) = &mut s.play else { return busy };
        if play.outcome.is_some() || speed == 0.0 {
            return busy;
        }
        busy = true;
        let tick = play.advance(&mut self.world.pack, &mut s.state, dt * speed);
        let outcome = play.outcome;
        let player = play.player;
        if !tick.cuts.is_empty() {
            s.cuts.extend(tick.cuts);
            self.world.reindex();
            self.cuts_pending = true;
        }
        if self.cuts_pending && self.rebuild_wait == 0.0 {
            self.cuts_pending = false;
            self.rebuild_wait = REBUILD_PERIOD;
            self.geometry_dirty = true;
            self.gpu_dirty_all = true;
        }
        if !tick.changed.is_empty() {
            let mine = tick
                .changed
                .iter()
                .rev()
                .find(|&&p| s.state.owner(p) == player)
                .copied();
            if let Some(p) = mine {
                self.flash = Some((p, 0.0));
            }
            let ch = Changed {
                provinces: tick.changed,
                countries: Vec::new(),
            };
            s.apply_changed(&self.world, &ch);
            self.gpu_dirty.extend_from_slice(&ch.provinces);
        }
        // tell the player what concerns them
        let mut alarm = false;
        let mut news: Option<String> = None;
        for e in &tick.events {
            let name = |c| s.country_name(c).to_string();
            let mine = s
                .play
                .as_ref()
                .map(|p| p.enemies(player))
                .unwrap_or_default();
            match *e {
                Event::WarDeclared { by, on } if on == player => {
                    news = Some(trf("war.declared_on_you", &[&name(by)]));
                    alarm = true;
                }
                Event::AllyJoined {
                    ally,
                    helping,
                    against,
                } if against == player => {
                    news = Some(trf("ally.against_you", &[&name(ally), &name(helping)]));
                    alarm = true;
                }
                Event::AllyJoined { ally, helping, .. } if helping == player => {
                    news = Some(trf("ally.helps_you", &[&name(ally)]));
                }
                Event::AllyJoined { ally, helping, .. } if ally == player => {
                    news = Some(trf("ally.you_joined", &[&name(helping)]));
                    alarm = true;
                }
                Event::Capitulated { country, to } if to == player => {
                    news = Some(trf("war.you_won", &[&name(country)]));
                    self.gpu_dirty_all = true;
                }
                Event::Capitulated { country, to } if country != player => {
                    news.get_or_insert(trf("war.capitulated", &[&name(country), &name(to)]));
                }
                Event::Encircled { country, troops }
                    if country == player || mine.contains(&country) =>
                {
                    news = Some(trf("war.pocket", &[&short(troops), &name(country)]));
                    alarm |= country == player;
                }
                Event::PocketSurrendered { country, troops }
                    if country == player || mine.contains(&country) =>
                {
                    news = Some(trf("war.surrender", &[&short(troops), &name(country)]));
                }
                Event::Landed {
                    attacker,
                    defender,
                    success,
                } if attacker == player || defender == player => {
                    news = Some(match (attacker == player, success) {
                        (true, true) => trf("war.landed", &[&name(defender)]),
                        (true, false) => tr("war.landing_failed").to_string(),
                        (false, true) => trf("war.enemy_landed", &[&name(attacker)]),
                        (false, false) => trf("war.enemy_repelled", &[&name(attacker)]),
                    });
                    alarm |= attacker != player && success;
                }
                Event::OffensiveFailed { attacker, .. } if attacker == player => {
                    news = Some(tr("war.failed").to_string());
                }
                Event::Nuked {
                    by,
                    on,
                    at,
                    intercepted,
                } => {
                    self.ui.blasts.push((at, 0.0, intercepted));
                    if on == player {
                        news = Some(if intercepted {
                            trf("nuke.we_stopped", &[&name(by)])
                        } else {
                            trf("nuke.on_us", &[&name(by)])
                        });
                        alarm = true;
                    } else {
                        news.get_or_insert(trf("nuke.elsewhere", &[&name(by), &name(on)]));
                    }
                }
                Event::FocusOpened { country } if country == player => {
                    news = Some(tr("war.focus_open").to_string());
                    alarm = true;
                }
                Event::Researched {
                    country,
                    tech: Tech::Independence,
                } if mine.contains(&country) => {
                    news = Some(trf("war.focus_enemy", &[&name(country)]));
                }
                Event::Researched { country, tech } if country == player => {
                    news = Some(trf("science.ready", &[tech.info().name]));
                }
                Event::Peace { a, b } if a == player || b == player => {
                    let other = if a == player { b } else { a };
                    news = Some(trf("war.peace", &[&name(other)]));
                }
                _ => {}
            }
        }
        if let Some(n) = news {
            self.ui.toast(n);
        }
        if outcome.is_some() {
            s.dirty = true;
            self.drawing = None;
            self.ui.push(Overlay::Outcome);
        }
        match outcome {
            Some(Outcome::Victory) => self.sound(Sound::Victory),
            Some(_) => self.sound(Sound::Defeat),
            None if alarm => self.sound(Sound::Alarm),
            None => {}
        }
        busy
    }

    /// Which side each country is on: 1 the player, 2 at war with them.
    pub fn sides(&self) -> Vec<u8> {
        let Some(s) = &self.session else {
            return Vec::new();
        };
        let Some(play) = &s.play else {
            return Vec::new();
        };
        let mut v = vec![0u8; s.state.countries.len()];
        if let Some(x) = v.get_mut(play.player as usize) {
            *x = 1;
        }
        for e in play.enemies(play.player) {
            if let Some(x) = v.get_mut(e as usize) {
                *x = 2;
            }
        }
        v
    }

    /// Every front for the renderer: province, direction, position and who
    /// The fronts inside provinces: how far each has got from the border it
    /// started at, on every side where the attacker touches the province.
    pub fn fronts(&mut self) -> Vec<FrontShape> {
        let Some(s) = &self.session else {
            return Vec::new();
        };
        let Some(play) = &s.play else {
            return self.sweep_shapes();
        };
        // the leading attacker of every province that is being fought over
        let mut leading: BTreeMap<u32, (u16, f32)> = BTreeMap::new();
        for f in &play.front {
            if (f.province as usize) < self.world.pack.provinces.len() {
                let e = leading.entry(f.province).or_insert((f.attacker, 0.0));
                if f.progress >= e.1 {
                    *e = (f.attacker, f.progress);
                }
            }
        }
        let missing: HashMap<u32, u16> = leading
            .iter()
            .filter(|(&p, &(a, _))| !self.front_cache.contains_key(&(p, a)))
            .map(|(&p, &(a, _))| (p, a))
            .collect();
        if !missing.is_empty() {
            let found = border_shapes(&self.world.pack, &s.state, &missing);
            self.front_cache.extend(found);
        }
        leading
            .into_iter()
            .filter_map(|(province, (attacker, progress))| {
                let (segments, reach) = self.front_cache.get(&(province, attacker))?;
                (!segments.is_empty()).then(|| FrontShape {
                    province,
                    attacker,
                    radius: reach * progress.clamp(0.0, 1.0),
                    segments: segments.clone(),
                })
            })
            .collect()
    }

    /// Editor captures: the old colour draws back to the old owner's border
    /// while the new one floods in.
    fn sweep_shapes(&mut self) -> Vec<FrontShape> {
        let Some(s) = &self.session else {
            return Vec::new();
        };
        let missing: HashMap<u32, u16> = self
            .sweeps
            .iter()
            .filter(|w| (w.0 as usize) < self.world.pack.provinces.len())
            .filter(|w| !self.front_cache.contains_key(&(w.0, w.1)))
            .map(|w| (w.0, w.1))
            .collect();
        if !missing.is_empty() {
            let found = border_shapes(&self.world.pack, &s.state, &missing);
            self.front_cache.extend(found);
        }
        self.sweeps
            .iter()
            .filter_map(|&(province, old, t)| {
                let (segments, reach) = self.front_cache.get(&(province, old))?;
                let left = (1.0 - t.clamp(0.0, 1.0)).powi(2);
                (!segments.is_empty()).then(|| FrontShape {
                    province,
                    attacker: old,
                    radius: reach * left,
                    segments: segments.clone(),
                })
            })
            .collect()
    }

    /// Areas of the drawn offensives and landings the player takes part in.
    pub fn marked(&self) -> Vec<u32> {
        let Some(play) = self.session.as_ref().and_then(|s| s.play.as_ref()) else {
            return Vec::new();
        };
        let mut v: Vec<u32> = play
            .offensives
            .iter()
            .filter(|o| !o.auto && (o.attacker == play.player || o.defender == play.player))
            .flat_map(|o| o.targets.iter().copied())
            .chain(
                play.landings
                    .iter()
                    .filter(|l| l.attacker == play.player || l.defender == play.player)
                    .flat_map(|l| l.targets.iter().copied()),
            )
            .collect();
        v.sort_unstable();
        v
    }

    /// Order the whole army to attack or to dig in.
    pub fn set_stance(&mut self, index: u8) {
        let Some(s) = &mut self.session else { return };
        let Some(play) = &mut s.play else { return };
        let player = play.player as usize;
        let Some(f) = play.forces.get_mut(player) else {
            return;
        };
        let (stance, news) = if index == 1 {
            (Stance::Defend, "stance.defend_on")
        } else {
            (Stance::Attack, "stance.attack_on")
        };
        f.stance = stance;
        s.dirty = true;
        self.ui.toast(tr(news));
    }

    pub(crate) fn open_panel(&mut self, o: Overlay) {
        if self.session.as_ref().is_some_and(|s| s.play.is_some()) {
            self.select(None);
            self.ui.push(o);
        } else {
            self.ui.toast(tr("toast.choose_first"));
        }
    }

    /// Declare war on the owner of the selected province.
    pub fn declare_war(&mut self) {
        let Some(s) = &mut self.session else { return };
        let Some(c) = s.selected.map(|p| s.owner_of(p)) else {
            return;
        };
        let name = s.country_name(c).to_string();
        let Some(play) = &mut s.play else { return };
        if play.declare_war(play.player, c) {
            let helpers = play.allies(play.player);
            let with_us = helpers.iter().any(|&a| play.at_war(a, c));
            s.dirty = true;
            s.tool = Tool::Wave;
            self.select(None);
            self.ui.toast(trf(
                if with_us {
                    "war.declared_with_allies"
                } else {
                    "war.declared"
                },
                &[&name],
            ));
            self.sound(Sound::Alarm);
        }
    }

    pub fn offer_peace(&mut self) {
        let Some(s) = &mut self.session else { return };
        let Some(c) = s.selected.map(|p| s.owner_of(p)) else {
            return;
        };
        let name = s.country_name(c).to_string();
        let Some(play) = &mut s.play else { return };
        let key = if play.offer_peace(c) {
            s.dirty = true;
            "war.peace"
        } else {
            "war.peace_refused"
        };
        self.select(None);
        self.ui.toast(trf(key, &[&name]));
    }

    pub fn offer_alliance(&mut self) {
        let Some(s) = &mut self.session else { return };
        let Some(c) = s.selected.map(|p| s.owner_of(p)) else {
            return;
        };
        let name = s.country_name(c).to_string();
        let Some(play) = &mut s.play else { return };
        let key = if play.offer_alliance(c) {
            s.dirty = true;
            "ally.made"
        } else {
            "ally.refused"
        };
        self.select(None);
        self.ui.toast(trf(key, &[&name]));
    }

    pub fn leave_alliance(&mut self) {
        let Some(s) = &mut self.session else { return };
        let Some(play) = &mut s.play else { return };
        play.leave_alliance(play.player);
        s.dirty = true;
        self.select(None);
        self.ui.toast(tr("ally.left"));
    }

    pub fn buy(&mut self, index: usize) {
        let Some(&unit) = UNITS.get(index) else {
            return;
        };
        let batches = crate::army_ui::STEPS[self.ui.buy_step as usize % 4];
        let Some(s) = &mut self.session else { return };
        let Some(play) = &mut s.play else { return };
        let player = play.player as usize;
        let bought = play
            .forces
            .get_mut(player)
            .map_or(0, |f| f.buy_many(unit, batches));
        if bought > 0 {
            s.dirty = true;
        } else {
            self.ui.toast(tr("army.cannot"));
        }
    }

    /// Put an air defence or a silo on the selected province.
    pub fn place_site(&mut self, kind: SiteKind) {
        let Some(s) = &mut self.session else { return };
        let Some(province) = s.selected else { return };
        let Some(play) = &mut s.play else { return };
        let player = play.player;
        let news = match play.build_site(&self.world.pack, &s.state, player, kind, province) {
            Ok(()) => {
                s.dirty = true;
                match kind {
                    SiteKind::AirDefence => "site.aa_built",
                    SiteKind::Silo => "site.silo_built",
                }
            }
            Err(SiteError::NotYours) => "site.not_yours",
            Err(SiteError::Occupied) => "site.occupied",
            Err(SiteError::Limit) => "site.limit",
            Err(SiteError::Money) => "site.money",
            Err(SiteError::NeedsScience) => "site.science",
        };
        self.ui.toast(tr(news));
    }

    /// The first tap arms the launch, the second one fires.
    pub fn strike_selected(&mut self) {
        let Some(s) = &mut self.session else { return };
        let Some(province) = s.selected else { return };
        let Some(play) = &mut s.play else { return };
        if self.ui.strike_armed != Some(province) {
            self.ui.strike_armed = Some(province);
            self.ui.toast(tr("nuke.confirm"));
            return;
        }
        self.ui.strike_armed = None;
        let player = play.player;
        let mut tick = Tick::default();
        let news = match play.strike(&self.world.pack, &s.state, player, province, &mut tick) {
            Ok(hit) => {
                s.dirty = true;
                let at = self.world.pack.provinces[province as usize].label;
                self.ui.blasts.push((at, 0.0, !hit));
                if hit {
                    "nuke.hit"
                } else {
                    "nuke.stopped"
                }
            }
            Err(StrikeError::NotAtWar) => "nuke.not_at_war",
            Err(StrikeError::NoSilo) => "nuke.no_silo",
        };
        self.ui.toast(tr(news));
        self.sound(Sound::Alarm);
    }

    /// Start or cancel research.
    pub fn research(&mut self, index: usize) {
        let Some(tech) = Tech::all().nth(index) else {
            return;
        };
        let Some(s) = &mut self.session else { return };
        let Some(play) = &mut s.play else { return };
        if play.research(tech) {
            s.dirty = true;
        }
    }

    /// Show a technology's details (and its branch).
    pub fn select_tech(&mut self, index: usize) {
        let Some(tech) = Tech::all().nth(index) else {
            return;
        };
        self.ui.research_pick = Some(tech);
        let category = tech.info().category;
        if let Some(i) = CATEGORIES.iter().position(|&c| c == category) {
            self.ui.research_tab = i as u8;
        }
    }

    pub fn build(&mut self, index: usize) {
        let Some(&b) = BUILDINGS.get(index) else {
            return;
        };
        let Some(s) = &mut self.session else { return };
        let Some(play) = &mut s.play else { return };
        if play.build(b) {
            s.dirty = true;
        } else {
            self.ui.toast(tr("economy.no_money"));
        }
    }

    pub fn start_scenario(&mut self, index: usize) {
        let Some(sc) = scenario::SCENARIOS.get(index) else {
            return;
        };
        self.world.restore(&[]);
        let s = Session::scenario(&self.world, sc, self.settings.difficulty);
        self.open_session(s, None);
        self.ui.toast(tr("scenario.choose_country"));
    }

    /// After a victory or time-out the game can go on without a goal.
    pub fn keep_playing(&mut self) {
        if let Some(play) = self.session.as_mut().and_then(|s| s.play.as_mut()) {
            play.goal = Goal::Free;
            play.outcome = None;
        }
        self.ui.overlays.retain(|o| *o != Overlay::Outcome);
    }

    /// Editor: found a new country on the selected province.
    pub fn new_country(&mut self) {
        let Some(s) = &mut self.session else { return };
        let Some(p) = s.selected else { return };
        if s.state.countries.len() >= NO_COUNTRY as usize - 1 {
            return;
        }
        let mut n = 1;
        let (tag, name) = loop {
            let tag = format!("U{n:02}");
            if s.state.country_by_tag(&tag).is_none() {
                break (tag, trf("editor.country_name", &[&n.to_string()]));
            }
            n += 1;
        };
        s.state.countries.push(CountryState {
            tag,
            name: name.clone(),
            color: NEW_COLORS[(n - 1) % NEW_COLORS.len()],
        });
        let id = (s.state.countries.len() - 1) as u16;
        s.recount(&self.world);
        let e = s.state.edit_set_owner(&[p], id);
        let ch = s.history.commit(&mut s.state, e);
        s.apply_changed(&self.world, &ch);
        s.active = Some(id);
        s.tool = Tool::Paint;
        self.gpu_dirty_all = true;
        self.ui.toast(trf("toast.active", &[&name]));
    }

    /// Editor: ask for a new name for the selected country.
    pub fn rename_selected(&mut self) {
        let Some(s) = &self.session else { return };
        let Some(c) = s.selected.map(|p| s.owner_of(p)) else {
            return;
        };
        if c == NO_COUNTRY {
            return;
        }
        if platform::prompt_text(tr("editor.rename_title"), s.country_name(c)) {
            self.renaming = Some(c);
        } else {
            self.ui.toast(tr("editor.rename_unavailable"));
        }
    }

    fn poll_rename(&mut self) {
        let Some(c) = self.renaming else { return };
        let Some(text) = platform::take_text() else {
            return;
        };
        self.renaming = None;
        let name = text.trim();
        if let Some(s) = &mut self.session {
            if !name.is_empty() && (c as usize) < s.state.countries.len() {
                s.state.countries[c as usize].name = name.to_string();
                s.dirty = true;
            }
        }
    }

    /// Editor: put the whole map on the clipboard as text.
    pub fn export_map(&mut self) {
        let Some(s) = &self.session else { return };
        let g = s.to_save(&self.world, [0.0, 0.0, 0.0], game::now_secs());
        let key = if platform::set_clipboard(&g.to_json()) {
            "editor.exported"
        } else {
            "editor.export_failed"
        };
        self.ui.pop();
        self.ui.toast(tr(key));
    }

    /// Editor: replace the map with one from the clipboard.
    pub fn import_map(&mut self) {
        let parsed = platform::get_clipboard().and_then(|t| SaveGame::from_json(t.trim()).ok());
        self.ui.pop();
        let Some(mut g) = parsed else {
            self.ui.toast(tr("editor.import_failed"));
            return;
        };
        g.mode = Mode::Editor.key().into();
        g.play = None;
        // a map cut into more pieces than the renderer holds is refused
        let pieces: usize = g.cuts.iter().map(|c| c.provinces.len()).sum();
        if pieces > MAX_PROVINCES.saturating_sub(self.world.pack.provinces.len()) {
            self.ui.toast(tr("editor.import_failed"));
            return;
        }
        let s = Session::from_save(&mut self.world, &g);
        self.open_session(s, None);
        if let Some(s) = &mut self.session {
            s.dirty = true;
        }
        self.gpu_dirty_all = true;
        self.ui.toast(tr("editor.imported"));
    }

    /// Editor: next colour for the selected country.
    pub fn cycle_color(&mut self) {
        let Some(s) = &mut self.session else { return };
        let Some(p) = s.selected else { return };
        let c = s.owner_of(p);
        if c == NO_COUNTRY {
            return;
        }
        let from = s.state.countries[c as usize].color;
        let all: Vec<[u8; 3]> = NEW_COLORS
            .iter()
            .chain(palette::COUNTRY_COLORS.iter())
            .copied()
            .collect();
        let next = all
            .iter()
            .position(|&x| x == from)
            .map(|i| (i + 1) % all.len())
            .unwrap_or(0);
        let e = Edit::SetColor {
            country: c,
            from,
            to: all[next],
        };
        let ch = s.history.commit(&mut s.state, e);
        s.apply_changed(&self.world, &ch);
        self.mark(&ch);
    }

    /// Editor: give the whole country under the selection to the active one.
    pub fn annex(&mut self) {
        let Some(s) = &mut self.session else { return };
        let (Some(p), Some(active)) = (s.selected, s.active) else {
            return;
        };
        let from = s.owner_of(p);
        if from == active || from == NO_COUNTRY {
            return;
        }
        let all: Vec<u32> = (0..s.state.owners.len() as u32)
            .filter(|&i| s.state.owner(i) == from)
            .collect();
        let e = s.state.edit_set_owner(&all, active);
        let ch = s.history.commit(&mut s.state, e);
        s.apply_changed(&self.world, &ch);
        self.mark(&ch);
        let changed: Vec<(u32, u16)> = all.iter().map(|&p| (p, from)).collect();
        self.sweep(&changed);
        self.select(None);
    }
}

const NEW_COLORS: [[u8; 3]; 8] = [
    [0xB0, 0x55, 0x55],
    [0xA8, 0x8A, 0x50],
    [0x52, 0x89, 0x6A],
    [0x4C, 0x86, 0xB8],
    [0x7D, 0x74, 0xA3],
    [0xB8, 0x6A, 0x86],
    [0x3F, 0x96, 0x9A],
    [0x9C, 0x6E, 0x54],
];

/// For each attacked province: the line segments it shares with the
/// attacker's land, and how far its farthest point is from them.
fn border_shapes(pack: &WorldPack, state: &MapState, wanted: &HashMap<u32, u16>) -> FrontCache {
    let lod = pack.detailed();
    let mut lines: HashMap<u32, Vec<&[[f32; 2]]>> = HashMap::new();
    for b in &lod.borders {
        if b.len < 2 || b.b == NO_PROVINCE {
            continue;
        }
        for (inside, outside) in [(b.a, b.b), (b.b, b.a)] {
            if let Some(&attacker) = wanted.get(&inside) {
                if state.owner(outside) == attacker {
                    lines.entry(inside).or_default().push(lod.arc_points(b));
                }
            }
        }
    }
    wanted
        .iter()
        .map(|(&p, &attacker)| {
            let segments = lines
                .get(&p)
                .map(|l| thin(l, MAX_SEGMENTS))
                .unwrap_or_default();
            let mut reach = 0.0f32;
            for ring in lod.province_rings(p) {
                for &q in lod.ring_points(ring) {
                    let near = segments
                        .iter()
                        .map(|s| segment_distance(q, s))
                        .fold(f32::MAX, f32::min);
                    if near < f32::MAX {
                        reach = reach.max(near);
                    }
                }
            }
            ((p, attacker), (segments, reach))
        })
        .collect()
}

/// At most `max` segments that follow the given polylines.
fn thin(lines: &[&[[f32; 2]]], max: usize) -> Vec<[f32; 4]> {
    // longest first, in case there are more pieces than segments
    let mut lines: Vec<&[[f32; 2]]> = lines.to_vec();
    lines.sort_by_key(|l| std::cmp::Reverse(l.len()));
    lines.truncate(max);
    let total: usize = lines.iter().map(|l| l.len() - 1).sum();
    let spare = max - lines.len();
    let mut out = Vec::with_capacity(max);
    for l in lines {
        let n = l.len() - 1;
        let parts = (1 + spare * n / total.max(1)).min(n);
        for k in 0..parts {
            let (a, b) = (l[k * n / parts], l[(k + 1) * n / parts]);
            out.push([a[0], a[1], b[0], b[1]]);
        }
    }
    out
}

fn segment_distance(p: [f32; 2], s: &[f32; 4]) -> f32 {
    let (dx, dy) = (s[2] - s[0], s[3] - s[1]);
    let len = dx * dx + dy * dy;
    let t = if len > 0.0 {
        (((p[0] - s[0]) * dx + (p[1] - s[1]) * dy) / len).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (p[0] - s[0] - dx * t).hypot(p[1] - s[1] - dy * t)
}

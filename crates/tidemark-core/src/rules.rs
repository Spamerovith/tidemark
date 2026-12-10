//! Play mode: wars, offensives that fight their way over a drawn area,
//! encirclements, capitulation, a simple AI and scenario goals.
//!
//! Everything is deterministic: the only randomness comes from a seeded
//! generator stored in [`PlayState`].

use std::collections::BTreeMap;
use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::alliance::Alliance;
use crate::geom::{ring_crossings, P2};
use crate::military::{
    province_worth, starting_forces, Building, Effect, Forces, Spoils, Stance, Tech, Unit, Worth,
};
use crate::pack::{WorldPack, NO_COUNTRY, NO_PROVINCE};
use crate::split::{self, Cover, Cut, Stroke};
use crate::state::{CountryId, MapState};
use crate::strategic::Site;
use crate::war::{Front, Landing, LANDING_WEEKS};

/// The map stops being cut finer once it has this many provinces.
pub const MAX_PROVINCES: usize = 16_000;
/// Game weeks per second at normal speed.
pub const WEEKS_PER_SEC: f32 = 1.0;
/// Seconds between two AI turns (one country per turn).
const AI_PERIOD: f32 = 0.4;
/// Weeks an encircled force holds out.
const POCKET_WEEKS: f32 = 6.0;
/// A war with no fighting ends after this many weeks.
const PEACE_AFTER: f32 = 80.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Difficulty {
    Easy,
    Normal,
    Hard,
}

impl Difficulty {
    pub fn next(self) -> Difficulty {
        match self {
            Difficulty::Easy => Difficulty::Normal,
            Difficulty::Normal => Difficulty::Hard,
            Difficulty::Hard => Difficulty::Easy,
        }
    }
    /// Combat multiplier of the AI against the player.
    pub(crate) fn ai_strength(self) -> f32 {
        match self {
            Difficulty::Easy => 0.75,
            Difficulty::Normal => 1.1,
            Difficulty::Hard => 1.35,
        }
    }
    /// Chance that an AI starts a new war on its turn.
    fn aggression(self) -> f32 {
        match self {
            Difficulty::Easy => 0.004,
            Difficulty::Normal => 0.012,
            Difficulty::Hard => 0.025,
        }
    }
    /// Weeks before anybody may declare war on the player.
    fn grace(self) -> f32 {
        match self {
            Difficulty::Easy => 150.0,
            Difficulty::Normal => 60.0,
            Difficulty::Hard => 20.0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Goal {
    /// No win condition.
    Free,
    /// Hold `percent` of all claimed land before the end of `year`.
    Share { percent: u8, year: u32 },
    /// Be the only country left.
    LastStanding,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Outcome {
    Victory,
    /// The capital fell or no land is left.
    Defeat,
    /// The deadline passed.
    TimeOut,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct War {
    /// The side that declared.
    pub a: CountryId,
    pub b: CountryId,
    #[serde(default)]
    pub started: f32,
    /// Week of the latest fighting.
    pub last: f32,
    /// Soldiers lost by `a` and `b`.
    #[serde(default)]
    pub losses_a: f32,
    #[serde(default)]
    pub losses_b: f32,
}

impl War {
    pub(crate) fn involves(&self, x: CountryId, y: CountryId) -> bool {
        (self.a == x && self.b == y) || (self.a == y && self.b == x)
    }
}

/// An attack in progress.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Offensive {
    pub attacker: CountryId,
    pub defender: CountryId,
    /// Provinces still to be taken.
    pub targets: Vec<u32>,
    /// Ground gained towards the next province, km².
    pub progress: f32,
    /// Weeks without any advance.
    pub stalled: f32,
    /// Where the drawn line began, or the enemy capital (map space).
    pub origin: P2,
    /// Pressing along the whole border (no line was drawn).
    #[serde(default)]
    pub auto: bool,
}

/// An encircled part of a country.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Pocket {
    pub country: CountryId,
    pub captor: CountryId,
    pub provinces: Vec<u32>,
    pub troops: f32,
    pub weeks_left: f32,
    pub at: P2,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    WarDeclared {
        by: CountryId,
        on: CountryId,
    },
    Peace {
        a: CountryId,
        b: CountryId,
    },
    /// A nuclear strike, or its interception.
    Nuked {
        by: CountryId,
        on: CountryId,
        at: P2,
        intercepted: bool,
    },
    /// A national focus can now be researched.
    /// `ally` entered the war to defend `helping`.
    AllyJoined {
        ally: CountryId,
        helping: CountryId,
        against: CountryId,
    },
    FocusOpened {
        country: CountryId,
    },
    Encircled {
        country: CountryId,
        troops: f32,
    },
    PocketSurrendered {
        country: CountryId,
        troops: f32,
    },
    Capitulated {
        country: CountryId,
        to: CountryId,
    },
    OffensiveFailed {
        attacker: CountryId,
        defender: CountryId,
    },
    Researched {
        country: CountryId,
        tech: Tech,
    },
    Landed {
        attacker: CountryId,
        defender: CountryId,
        success: bool,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PlayState {
    pub player: CountryId,
    pub difficulty: Difficulty,
    pub goal: Goal,
    pub start_year: u32,
    /// Weeks since the start.
    pub weeks: f32,
    /// Capital position per country.
    pub capitals: Vec<P2>,
    #[serde(default)]
    pub forces: Vec<Forces>,
    #[serde(default)]
    pub wars: Vec<War>,
    #[serde(default)]
    pub offensives: Vec<Offensive>,
    #[serde(default)]
    pub pockets: Vec<Pocket>,
    /// Provinces the front is moving through.
    #[serde(default)]
    pub front: Vec<Front>,
    #[serde(default)]
    pub landings: Vec<Landing>,
    pub outcome: Option<Outcome>,
    rng: u64,
    ai_clock: f32,
    #[serde(default)]
    pocket_clock: f32,
    /// Area of every country at the start.
    #[serde(default)]
    pub(crate) initial_area: Vec<f32>,
    /// `(Ukraine, Russia)`, for the national focus.
    #[serde(default)]
    pub(crate) rivals: Option<(CountryId, CountryId)>,
    /// Ukraine and Russia have been at war in this game.
    #[serde(default)]
    pub(crate) fought: bool,
    /// Air defences and missile silos standing on the map.
    #[serde(default)]
    pub sites: Vec<Site>,
    /// Countries that were hit by a nuclear strike.
    #[serde(default)]
    pub(crate) nuked: Vec<CountryId>,
    #[serde(default)]
    pub alliances: Vec<Alliance>,
    /// No AI launches a bomb before this week.
    #[serde(default)]
    pub(crate) ai_nuke_after: f32,
    /// News not yet handed to a tick.
    #[serde(skip)]
    pub(crate) pending: Vec<Event>,
}

/// What an attack would involve.
#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    pub stroke: Stroke,
    pub attacker: CountryId,
    /// Provinces (or parts) under the drawn area.
    pub targets: Vec<Cover>,
    /// The area can only be reached from the sea.
    pub landing: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AttackError {
    /// The line does not start on the attacker's land.
    NotFromOwnLand,
    /// Nothing to take under the line.
    NoTarget,
    /// The land belongs to a country that is not at war with the attacker.
    NotAtWar(CountryId),
    /// No army left.
    NoArmy,
    /// Neither a land border nor a coast to land on.
    NoRoute,
}

/// Result of advancing the clock.
#[derive(Debug, Default, PartialEq)]
pub struct Tick {
    /// Provinces whose owner changed.
    pub changed: Vec<u32>,
    /// Cuts made by the AI (the geometry changed).
    pub cuts: Vec<Cut>,
    pub events: Vec<Event>,
}

/// Province containing the point.
pub fn province_at(pack: &WorldPack, p: P2) -> Option<u32> {
    (0..pack.provinces.len() as u32).find(|&i| province_contains(pack, i, p))
}

pub(crate) fn province_contains(pack: &WorldPack, province: u32, p: P2) -> bool {
    if !pack.provinces[province as usize].bbox.contains(p) {
        return false;
    }
    let lod = pack.detailed();
    lod.province_rings(province)
        .iter()
        .filter(|r| ring_crossings(lod.ring_points(r), p))
        .count()
        % 2
        == 1
}

/// Total area per country.
pub fn areas(pack: &WorldPack, state: &MapState) -> Vec<f32> {
    let mut a = vec![0.0; state.countries.len()];
    for (p, &o) in pack.provinces.iter().zip(&state.owners) {
        if o != NO_COUNTRY {
            a[o as usize] += p.area_km2;
        }
    }
    a
}

/// Which provinces touch which, and which touch the sea.
pub(crate) struct Graph {
    pub next: Vec<Vec<u32>>,
    pub coast: Vec<bool>,
}

impl Graph {
    pub(crate) fn build(pack: &WorldPack) -> Graph {
        let n = pack.provinces.len();
        let mut next = vec![Vec::new(); n];
        let mut coast = vec![false; n];
        for b in &pack.detailed().borders {
            if b.len < 2 {
                continue;
            }
            if b.b == NO_PROVINCE {
                coast[b.a as usize] = true;
            } else if b.a != b.b {
                next[b.a as usize].push(b.b);
                next[b.b as usize].push(b.a);
            }
        }
        Graph { next, coast }
    }
}

impl PlayState {
    pub fn new(
        pack: &WorldPack,
        state: &MapState,
        player: CountryId,
        difficulty: Difficulty,
        goal: Goal,
        start_year: u32,
        seed: u64,
    ) -> PlayState {
        let n = state.countries.len();
        // capital: the designed label point if still owned, else the biggest province
        let mut biggest: Vec<(f32, P2)> = vec![(0.0, [0.0, 0.0]); n];
        for (p, &o) in pack.provinces.iter().zip(&state.owners) {
            if o != NO_COUNTRY && p.area_km2 > biggest[o as usize].0 {
                biggest[o as usize] = (p.area_km2, p.label);
            }
        }
        let capitals = (0..n)
            .map(|c| match pack.countries.get(c).map(|d| d.label) {
                Some(l)
                    if province_at(pack, l)
                        .map(|p| state.owner(p) == c as CountryId)
                        .unwrap_or(false) =>
                {
                    l
                }
                _ => biggest[c].1,
            })
            .collect();
        let mut play = PlayState {
            player,
            difficulty,
            goal,
            start_year,
            weeks: 0.0,
            capitals,
            forces: starting_forces(pack, state, start_year),
            wars: Vec::new(),
            offensives: Vec::new(),
            pockets: Vec::new(),
            front: Vec::new(),
            landings: Vec::new(),
            outcome: None,
            rng: seed | 1,
            ai_clock: 0.0,
            pocket_clock: 0.0,
            initial_area: areas(pack, state),
            rivals: None,
            fought: false,
            sites: Vec::new(),
            nuked: Vec::new(),
            alliances: Vec::new(),
            ai_nuke_after: 0.0,
            pending: Vec::new(),
        };
        play.form_alliances(state);
        play.arm_nuclear_powers(pack, state);
        play
    }

    pub fn year(&self) -> u32 {
        self.start_year + (self.weeks / 52.0) as u32
    }

    pub fn war(&self, a: CountryId, b: CountryId) -> Option<&War> {
        self.wars.iter().find(|w| w.involves(a, b))
    }

    pub fn at_war(&self, a: CountryId, b: CountryId) -> bool {
        self.war(a, b).is_some()
    }

    pub fn fighting(&self, c: CountryId) -> bool {
        self.wars.iter().any(|w| w.a == c || w.b == c)
    }

    /// Countries at war with `c`.
    pub fn enemies(&self, c: CountryId) -> Vec<CountryId> {
        self.wars
            .iter()
            .filter_map(|w| {
                if w.a == c {
                    Some(w.b)
                } else if w.b == c {
                    Some(w.a)
                } else {
                    None
                }
            })
            .collect()
    }

    /// Allies cannot attack each other; the allies of `on` join in.
    pub fn declare_war(&mut self, by: CountryId, on: CountryId) -> bool {
        if self.allied(by, on) || !self.open_war(by, on) {
            return false;
        }
        self.call_allies(by, on);
        if by == self.player {
            for enemy in self.enemies(by) {
                if enemy == on || self.allied(enemy, on) {
                    self.join_player(enemy);
                }
            }
        }
        true
    }

    /// A war between exactly these two.
    pub(crate) fn open_war(&mut self, by: CountryId, on: CountryId) -> bool {
        if by == on || on == NO_COUNTRY || by == NO_COUNTRY || self.at_war(by, on) {
            return false;
        }
        self.wars.push(War {
            a: by,
            b: on,
            started: self.weeks,
            last: self.weeks,
            losses_a: 0.0,
            losses_b: 0.0,
        });
        true
    }

    /// Overall strength of `c` when fighting `enemy`.
    pub fn power_against(&self, c: CountryId, enemy: CountryId) -> f32 {
        let none = Forces::default();
        let e = self.forces.get(enemy as usize).unwrap_or(&none);
        self.forces
            .get(c as usize)
            .map(|f| f.strength(e).total)
            .unwrap_or(0.0)
    }

    /// Ask `other` to stop the war. The AI agrees when it is not winning.
    pub fn offer_peace(&mut self, other: CountryId) -> bool {
        let me = self.player;
        let Some(w) = self.war(me, other).copied() else {
            return false;
        };
        let ours = self.power_against(me, other);
        let theirs = self.power_against(other, me);
        let long = self.weeks - w.started > 40.0;
        if theirs < ours * 0.9 || long && theirs < ours * 1.6 {
            self.make_peace(me, other);
            true
        } else {
            false
        }
    }

    fn make_peace(&mut self, a: CountryId, b: CountryId) {
        self.wars.retain(|w| !w.involves(a, b));
        self.offensives.retain(|o| {
            !((o.attacker == a && o.defender == b) || (o.attacker == b && o.defender == a))
        });
        self.pockets
            .retain(|p| !((p.country == a && p.captor == b) || (p.country == b && p.captor == a)));
        self.landings.retain(|l| {
            !((l.attacker == a && l.defender == b) || (l.attacker == b && l.defender == a))
        });
    }

    /// Buy one batch of a unit for the player.
    pub fn buy(&mut self, u: Unit) -> bool {
        self.forces
            .get_mut(self.player as usize)
            .map(|f| f.buy(u))
            .unwrap_or(false)
    }

    /// Start researching `t` for the player, or drop it if it is running.
    /// False if it is locked or every slot is busy.
    pub fn research(&mut self, t: Tech) -> bool {
        let year = self.year();
        let Some(f) = self.forces.get_mut(self.player as usize) else {
            return false;
        };
        if f.progress(t).is_some() {
            f.cancel_research(t);
            true
        } else {
            f.start_research(t, year)
        }
    }

    /// Build a factory, refinery or power plant for the player.
    pub fn build(&mut self, b: Building) -> bool {
        self.forces
            .get_mut(self.player as usize)
            .map(|f| f.build(b))
            .unwrap_or(false)
    }

    /// Make sure every country has forces (new editor countries, old saves).
    pub fn ensure_forces(&mut self, pack: &WorldPack, state: &MapState) {
        if self.forces.len() < state.countries.len() {
            let fresh = starting_forces(pack, state, self.start_year);
            let have = self.forces.len();
            self.forces.extend_from_slice(&fresh[have..]);
        }
        if self.initial_area.len() < state.countries.len() {
            let now = areas(pack, state);
            let have = self.initial_area.len();
            self.initial_area.extend_from_slice(&now[have..]);
        }
        if self.capitals.len() < state.countries.len() {
            self.capitals.resize(state.countries.len(), [0.0, 0.0]);
        }
        // saves of older versions may hold countries running at a loss
        for f in &mut self.forces {
            f.balance();
        }
    }

    pub(crate) fn random(&mut self) -> f32 {
        // xorshift64*
        self.rng ^= self.rng >> 12;
        self.rng ^= self.rng << 25;
        self.rng ^= self.rng >> 27;
        let v = self.rng.wrapping_mul(0x2545_F491_4F6C_DD1D);
        (v >> 40) as f32 / (1u64 << 24) as f32
    }

    fn pick<T: Copy>(&mut self, items: &[T]) -> T {
        items[(self.random() * items.len() as f32) as usize % items.len()]
    }

    /// Share of all claimed land held by a country, 0..1.
    pub fn share(&self, area: &[f32], c: CountryId) -> f32 {
        let total: f32 = area.iter().sum();
        if total <= 0.0 {
            0.0
        } else {
            area.get(c as usize).copied().unwrap_or(0.0) / total
        }
    }

    /// Work out what an offensive over the drawn area would attack. With
    /// `only` set, only that owner's provinces are targeted.
    pub fn plan(
        &self,
        pack: &WorldPack,
        state: &MapState,
        attacker: CountryId,
        stroke: Stroke,
        only: Option<CountryId>,
    ) -> Result<Plan, AttackError> {
        let start = *stroke.points.first().ok_or(AttackError::NoTarget)?;
        let r = stroke.width * 0.5;
        let own_start = [[0.0, 0.0], [r, 0.0], [-r, 0.0], [0.0, r], [0.0, -r]]
            .iter()
            .any(|d| {
                province_at(pack, [start[0] + d[0], start[1] + d[1]])
                    .map(|p| state.owner(p) == attacker)
                    .unwrap_or(false)
            });
        if !own_start {
            return Err(AttackError::NotFromOwnLand);
        }
        if self
            .forces
            .get(attacker as usize)
            .map(|f| f.troops < 500.0 && f.tanks + f.e_tanks < 5.0)
            .unwrap_or(true)
        {
            return Err(AttackError::NoArmy);
        }
        let busy: HashSet<u32> = self
            .offensives
            .iter()
            .filter(|o| o.attacker == attacker)
            .flat_map(|o| o.targets.iter().copied())
            .chain(
                self.landings
                    .iter()
                    .filter(|l| l.attacker == attacker)
                    .flat_map(|l| l.targets.iter().copied()),
            )
            .collect();
        let all = split::cover(pack, &stroke, |p| {
            let o = state.owner(p);
            o != attacker && !busy.contains(&p) && only.map(|c| o == c).unwrap_or(true)
        });
        if all.is_empty() {
            return Err(AttackError::NoTarget);
        }
        let mut targets: Vec<Cover> = all
            .iter()
            .filter(|c| {
                let o = state.owner(c.province);
                o == NO_COUNTRY || self.at_war(attacker, o)
            })
            .copied()
            .collect();
        if targets.is_empty() {
            let neutral = all
                .iter()
                .max_by(|a, b| a.area_km2.total_cmp(&b.area_km2))
                .map(|c| state.owner(c.province))
                .unwrap_or(NO_COUNTRY);
            return Err(AttackError::NotAtWar(neutral));
        }
        // what can be walked to from our border
        let graph = Graph::build(pack);
        let wanted: HashSet<u32> = targets.iter().map(|c| c.province).collect();
        let mut reached: HashSet<u32> = wanted
            .iter()
            .copied()
            .filter(|&p| {
                graph.next[p as usize]
                    .iter()
                    .any(|&q| state.owner(q) == attacker)
            })
            .collect();
        let mut stack: Vec<u32> = reached.iter().copied().collect();
        while let Some(p) = stack.pop() {
            for &q in &graph.next[p as usize] {
                if wanted.contains(&q) && reached.insert(q) {
                    stack.push(q);
                }
            }
        }
        let landing = reached.is_empty();
        if landing {
            let have_coast = state
                .owners
                .iter()
                .enumerate()
                .any(|(p, &o)| o == attacker && graph.coast[p]);
            if !have_coast || !wanted.iter().any(|&p| graph.coast[p as usize]) {
                return Err(AttackError::NoRoute);
            }
        } else {
            targets.retain(|c| reached.contains(&c.province));
        }
        let mut count = pack.provinces.len();
        for c in &mut targets {
            if c.split {
                if count >= MAX_PROVINCES {
                    c.split = false;
                    c.area_km2 = pack.provinces[c.province as usize].area_km2;
                } else {
                    count += 1;
                }
            }
        }
        Ok(Plan {
            stroke,
            attacker,
            targets,
            landing,
        })
    }

    /// Cut the provinces and start the offensive. Returns the cut if the
    /// geometry changed.
    pub fn execute(
        &mut self,
        pack: &mut WorldPack,
        state: &mut MapState,
        plan: &Plan,
    ) -> Option<Cut> {
        let to_split: Vec<u32> = plan
            .targets
            .iter()
            .filter(|t| t.split)
            .map(|t| t.province)
            .collect();
        let keys: Vec<String> = to_split
            .iter()
            .map(|&p| pack.provinces[p as usize].key.clone())
            .collect();
        let pieces = split::apply_cut(pack, &plan.stroke, &to_split);
        for pc in &pieces {
            debug_assert_eq!(pc.child as usize, state.owners.len());
            let o = state.owner(pc.parent);
            state.owners.push(o);
        }
        let mut by_defender: Vec<(CountryId, Vec<u32>)> = Vec::new();
        for c in &plan.targets {
            let target = match pieces.iter().find(|p| p.parent == c.province) {
                Some(p) => p.child,
                None if c.split => continue,
                None => c.province,
            };
            let owner = state.owner(target);
            match by_defender.iter_mut().find(|d| d.0 == owner) {
                Some(d) => d.1.push(target),
                None => by_defender.push((owner, vec![target])),
            }
        }
        let origin = plan.stroke.points[0];
        let end = plan.stroke.points.last().copied().unwrap_or(origin);
        for (defender, targets) in by_defender {
            if plan.landing {
                self.landings.push(Landing {
                    attacker: plan.attacker,
                    defender,
                    targets,
                    weeks_left: LANDING_WEEKS,
                    at: end,
                });
            } else {
                self.offensives.push(Offensive {
                    attacker: plan.attacker,
                    defender,
                    targets,
                    progress: 0.0,
                    stalled: 0.0,
                    origin,
                    auto: false,
                });
            }
        }
        (!pieces.is_empty()).then(|| Cut {
            stroke: plan.stroke.clone(),
            provinces: keys,
        })
    }

    /// Advance the game by `dt` seconds (already scaled by game speed).
    pub fn advance(&mut self, pack: &mut WorldPack, state: &mut MapState, dt: f32) -> Tick {
        let mut tick = Tick::default();
        if self.outcome.is_some() {
            return tick;
        }
        self.ensure_forces(pack, state);
        tick.events.append(&mut self.pending);
        let weeks = dt * WEEKS_PER_SEC;
        self.weeks += weeks;
        let owners = state.owners.clone();

        let area = areas(pack, state);
        for c in 0..self.forces.len() {
            if area.get(c).copied().unwrap_or(0.0) <= 0.0 {
                continue;
            }
            let at_war = self.fighting(c as CountryId);
            if self.kept(&area, c as CountryId) >= crate::war::WHOLE {
                self.forces[c].volunteers(weeks);
            }
            for tech in self.forces[c].step(weeks, at_war) {
                tick.events.push(Event::Researched {
                    country: c as CountryId,
                    tech,
                });
            }
        }

        self.update_sites(state, weeks);
        self.update_focus(pack, state, &mut tick);
        self.fight(pack, state, weeks, &mut tick);
        self.run_landings(pack, state, weeks, &mut tick);

        self.pocket_clock += weeks;
        if self.pocket_clock >= 1.0 {
            let passed = self.pocket_clock;
            self.pocket_clock = 0.0;
            self.update_pockets(pack, state, passed, &mut tick);
        }

        // quiet wars fade away
        let quiet: Vec<(CountryId, CountryId)> = self
            .wars
            .iter()
            .filter(|w| {
                w.a != self.player && w.b != self.player && self.weeks - w.last > PEACE_AFTER
            })
            .map(|w| (w.a, w.b))
            .collect();
        for (a, b) in quiet {
            self.make_peace(a, b);
            tick.events.push(Event::Peace { a, b });
        }

        self.ai_clock += dt;
        while self.ai_clock >= AI_PERIOD {
            self.ai_clock -= AI_PERIOD;
            self.ai_turn(pack, state, &mut tick);
        }
        self.hand_over(pack, state, &owners);
        self.check_goal(pack, state);
        tick
    }

    /// A country is the sum of its regions: whatever changed hands since
    /// `before` takes its people, money, resources and part of the army from
    /// the old owner to the new one.
    pub fn hand_over(&mut self, pack: &WorldPack, state: &MapState, before: &[CountryId]) {
        // (old owner, new owner, is it the new owner's own land) -> worth
        let mut moved: BTreeMap<(CountryId, CountryId, bool), Worth> = BTreeMap::new();
        let mut worth = Vec::new();
        for (p, (&from, &to)) in before.iter().zip(&state.owners).enumerate() {
            if from == to {
                continue;
            }
            if worth.is_empty() {
                worth = province_worth(pack);
            }
            let home = pack
                .countries
                .get(pack.provinces[p].country as usize)
                .zip(state.countries.get(to as usize))
                .is_some_and(|(born, now)| born.tag == now.tag);
            moved.entry((from, to, home)).or_default().add(worth[p]);
        }
        if moved.is_empty() {
            return;
        }
        // what each loser had before: what it still holds plus what it lost
        let mut had: BTreeMap<CountryId, Worth> = BTreeMap::new();
        for (p, o) in state.owners.iter().enumerate() {
            if moved.keys().any(|k| k.0 == *o) {
                had.entry(*o).or_default().add(worth[p]);
            }
        }
        for (&(from, _, _), &w) in &moved {
            had.entry(from).or_default().add(w);
        }
        for (&(from, to, home), &w) in &moved {
            let part = had.entry(from).or_default().split_off(w);
            let spoils = match self.forces.get_mut(from as usize) {
                Some(f) => f.cede(part),
                // nobody's land brings only what the region itself holds
                None => Spoils {
                    people: w.people,
                    gdp: w.wealth,
                    ..Spoils::default()
                },
            };
            if let Some(f) = self.forces.get_mut(to as usize) {
                f.seize(&spoils, home);
            }
        }
        // a country without land has nothing left
        for &(from, _, _) in moved.keys() {
            if !state.owners.contains(&from) {
                if let Some(f) = self.forces.get_mut(from as usize) {
                    *f = Forces {
                        balanced: true,
                        ..Forces::default()
                    };
                }
            }
        }
    }

    /// The whole country goes to the winner.
    pub(crate) fn capitulate(
        &mut self,
        state: &mut MapState,
        country: CountryId,
        to: CountryId,
        tick: &mut Tick,
    ) {
        // already settled earlier in this step
        if country == NO_COUNTRY || !self.at_war(country, to) {
            return;
        }
        // the player is not annexed: the game ends instead
        if country == self.player {
            self.outcome = Some(Outcome::Defeat);
        } else {
            for (p, o) in state.owners.iter_mut().enumerate() {
                if *o == country {
                    *o = to;
                    tick.changed.push(p as u32);
                }
            }
        }
        self.leave_alliance(country);
        self.wars.retain(|w| w.a != country && w.b != country);
        self.offensives
            .retain(|o| o.attacker != country && o.defender != country);
        self.pockets
            .retain(|p| p.country != country && p.captor != country);
        self.landings
            .retain(|l| l.attacker != country && l.defender != country);
        self.front.retain(|f| f.attacker != country);
        tick.events.push(Event::Capitulated { country, to });
    }

    /// Find parts of warring countries that are cut off and surrounded.
    fn update_pockets(
        &mut self,
        pack: &WorldPack,
        state: &mut MapState,
        weeks: f32,
        tick: &mut Tick,
    ) {
        if self.wars.is_empty() {
            self.pockets.clear();
            return;
        }
        let graph = Graph::build(pack);
        let area = areas(pack, state);
        let warring: HashSet<CountryId> = self.wars.iter().flat_map(|w| [w.a, w.b]).collect();
        let mut seen = vec![false; pack.provinces.len()];
        let mut found: Vec<Pocket> = Vec::new();
        for start in 0..pack.provinces.len() {
            let c = state.owner(start as u32);
            if seen[start] || !warring.contains(&c) {
                continue;
            }
            seen[start] = true;
            let mut group = vec![start as u32];
            let mut stack = vec![start as u32];
            let mut coast = false;
            let mut open = false;
            let mut around: HashMap<CountryId, u32> = HashMap::new();
            while let Some(p) = stack.pop() {
                coast |= graph.coast[p as usize];
                for &q in &graph.next[p as usize] {
                    let o = state.owner(q);
                    if o == c {
                        if !seen[q as usize] {
                            seen[q as usize] = true;
                            group.push(q);
                            stack.push(q);
                        }
                    } else if o != NO_COUNTRY && self.at_war(c, o) {
                        *around.entry(o).or_default() += 1;
                    } else {
                        open = true;
                    }
                }
            }
            if coast || open {
                continue;
            }
            let Some((&captor, _)) = around
                .iter()
                .max_by_key(|(id, n)| (**n, std::cmp::Reverse(**id)))
            else {
                continue;
            };
            let size: f32 = group
                .iter()
                .map(|&p| pack.provinces[p as usize].area_km2)
                .sum();
            let share = size / area[c as usize].max(1.0);
            let capital = group
                .iter()
                .any(|&p| province_contains(pack, p, self.capitals[c as usize]));
            if capital || share > 0.4 {
                continue;
            }
            group.sort_unstable();
            let biggest = group
                .iter()
                .copied()
                .max_by(|&a, &b| {
                    pack.provinces[a as usize]
                        .area_km2
                        .total_cmp(&pack.provinces[b as usize].area_km2)
                })
                .unwrap_or(group[0]);
            found.push(Pocket {
                country: c,
                captor,
                troops: (self.forces[c as usize].troops * share).round(),
                weeks_left: POCKET_WEEKS,
                at: pack.provinces[biggest as usize].label,
                provinces: group,
            });
        }
        // keep the countdown of pockets that were already there
        for p in &mut found {
            match self.pockets.iter().find(|old| {
                old.country == p.country && old.provinces.iter().any(|x| p.provinces.contains(x))
            }) {
                Some(old) => {
                    p.weeks_left = old.weeks_left - weeks;
                    p.troops = old.troops;
                }
                None => tick.events.push(Event::Encircled {
                    country: p.country,
                    troops: p.troops,
                }),
            }
        }
        let (done, holding): (Vec<Pocket>, Vec<Pocket>) =
            found.into_iter().partition(|p| p.weeks_left <= 0.0);
        self.pockets = holding;
        for p in done {
            for &id in &p.provinces {
                state.owners[id as usize] = p.captor;
                tick.changed.push(id);
            }
            let f = &mut self.forces[p.country as usize];
            f.troops = (f.troops - p.troops).max(0.0);
            tick.events.push(Event::PocketSurrendered {
                country: p.country,
                troops: p.troops,
            });
        }
    }

    /// One country (preferably one at war) gets to act.
    fn ai_turn(&mut self, pack: &WorldPack, state: &MapState, tick: &mut Tick) {
        let area = areas(pack, state);
        let player = self.player;
        let alive: Vec<CountryId> = (0..area.len() as CountryId)
            .filter(|&c| c != player && area[c as usize] > 0.0)
            .collect();
        if alive.is_empty() {
            return;
        }
        let fighting: Vec<CountryId> = alive
            .iter()
            .copied()
            .filter(|&c| self.fighting(c))
            .collect();
        let c = if !fighting.is_empty() && self.random() < 0.75 {
            self.pick(&fighting)
        } else {
            self.pick(&alive)
        };
        // an invaded country has nobody left to call up
        let invaded = self.fighting(c) && self.kept(&area, c) < crate::war::WHOLE;
        self.ai_shop(c, !invaded);
        // everyone at war watches the front and gives orders
        for &a in &fighting {
            self.ai_orders(a);
        }
        if self.fighting(c) {
            let kept = self.kept(&area, c);
            self.ai_strategic(pack, state, c, kept, tick);
        }

        // neighbouring (own province, foreign province, foreign owner)
        let mut options: Vec<(u32, u32, CountryId)> = Vec::new();
        for b in &pack.detailed().borders {
            if b.len < 2 || b.b == NO_PROVINCE {
                continue;
            }
            let (oa, ob) = (state.owner(b.a), state.owner(b.b));
            if oa == c && ob != c && ob != NO_COUNTRY {
                options.push((b.a, b.b, ob));
            } else if ob == c && oa != c && oa != NO_COUNTRY {
                options.push((b.b, b.a, oa));
            }
        }
        if options.is_empty() {
            return;
        }
        if !self.fighting(c) && self.random() < self.difficulty.aggression() {
            let (_, _, target) = self.pick(&options);
            let protected = target == player && self.weeks < self.difficulty.grace();
            // its friends count too
            let friends: f32 = self
                .allies(target)
                .iter()
                .map(|&a| self.power_against(a, c))
                .sum();
            if !protected
                && self.power_against(c, target)
                    > (self.power_against(target, c) + friends * 0.6) * 1.9
                && self.declare_war(c, target)
            {
                tick.events.push(Event::WarDeclared { by: c, on: target });
            }
        }
    }

    /// Dig in when the enemies are stronger, advance when they are not.
    fn ai_orders(&mut self, c: CountryId) {
        let enemies = self.enemies(c);
        let Some(&first) = enemies.first() else {
            if let Some(f) = self.forces.get_mut(c as usize) {
                f.stance = Stance::Attack;
            }
            return;
        };
        let theirs: f32 = enemies.iter().map(|&e| self.power_against(e, c)).sum();
        let mine = self.power_against(c, first);
        if let Some(f) = self.forces.get_mut(c as usize) {
            f.stance = if mine < theirs {
                Stance::Defend
            } else {
                Stance::Attack
            };
        }
    }

    /// The AI picks research, builds up its economy and buys what it can use.
    fn ai_shop(&mut self, c: CountryId, recruit: bool) {
        let year = self.year();
        let war = self.fighting(c);
        let roll = self.random();
        let tech_roll = self.random();
        let Some(f) = self.forces.get_mut(c as usize) else {
            return;
        };
        if f.projects.len() < f.slots() {
            let open: Vec<Tech> = Tech::all()
                .filter(|&t| f.can_research(t, year) && f.progress(t).is_none())
                .collect();
            // more slots first, drones when there is a war, then anything
            let wanted = open
                .iter()
                .copied()
                .find(|t| t.info().effects.iter().any(|e| e.0 == Effect::Slot))
                .filter(|_| tech_roll < 0.6)
                .or_else(|| open.iter().copied().find(|&t| war && t == Tech::Fpv));
            let any = open
                .get((tech_roll * open.len() as f32) as usize % open.len().max(1))
                .copied();
            if let Some(t) = wanted.or(any) {
                f.start_research(t, year);
            }
        }
        // a country short of something builds it first
        if f.fuel_factor() < 1.0 {
            f.build(Building::Refinery);
        }
        if f.power_factor() < 1.0 {
            f.build(Building::PowerPlant);
        }
        // spare money goes into factories
        if tech_roll > 0.97 || f.money > f.building_price(Building::Factory) * 6.0 {
            f.build(Building::Factory);
        }
        if !recruit {
            return;
        }
        let fuel_ok = f.fuel_factor() >= 1.0;
        let power_ok = f.power_factor() >= 1.0;
        // the AI does not grow far beyond its starting army
        if f.troops > f.initial_troops * 1.35 + 20_000.0 && roll < 0.45 {
            return;
        }
        let unit = if roll < 0.4 {
            Unit::Troops
        } else if roll < 0.55 && power_ok && f.has(Tech::ElectricTank) {
            Unit::ElectricTanks
        } else if roll < 0.62 && fuel_ok {
            Unit::Tanks
        } else if roll < 0.74 && fuel_ok {
            Unit::Aircraft
        } else if f.has(Tech::Fpv) && year >= 2015 {
            Unit::Drones
        } else {
            Unit::Troops
        };
        if (war && tech_roll < 0.4) || roll < 0.1 {
            f.buy(unit);
        }
    }

    fn check_goal(&mut self, pack: &WorldPack, state: &MapState) {
        if self.outcome.is_some() {
            return;
        }
        let area = areas(pack, state);
        let player = self.player;
        let mine = area.get(player as usize).copied().unwrap_or(0.0);
        if mine <= 0.0 {
            self.outcome = Some(Outcome::Defeat);
            return;
        }
        let others = area
            .iter()
            .enumerate()
            .any(|(c, &a)| c != player as usize && a > 0.0);
        match self.goal {
            Goal::Free => {}
            Goal::LastStanding => {
                if !others {
                    self.outcome = Some(Outcome::Victory);
                }
            }
            Goal::Share { percent, year } => {
                if self.share(&area, player) * 100.0 >= percent as f32 {
                    self.outcome = Some(Outcome::Victory);
                } else if self.year() > year {
                    self.outcome = Some(Outcome::TimeOut);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pack::tests::tiny_pack;

    fn army(troops: f32) -> Forces {
        Forces {
            troops,
            initial_troops: troops,
            gdp: 500.0,
            population: 20.0,
            ..Forces::default()
        }
    }

    fn setup(mine: f32, theirs: f32) -> (WorldPack, MapState, PlayState) {
        let mut pack = tiny_pack();
        for d in &mut pack.provinces {
            d.area_km2 = 20_000.0;
        }
        let state = MapState::from_pack(&pack);
        let mut play = PlayState::new(&pack, &state, 0, Difficulty::Easy, Goal::Free, 2026, 7);
        play.forces = vec![army(mine), army(theirs)];
        (pack, state, play)
    }

    fn strike() -> Stroke {
        Stroke::new(&[[5.0, 5.0], [18.0, 5.0]], 3.0)
    }

    #[test]
    fn attack_needs_a_war_and_must_start_at_home() {
        let (pack, state, mut play) = setup(100_000.0, 1000.0);
        let back = Stroke::new(&[[15.0, 5.0], [5.0, 5.0]], 2.0);
        assert_eq!(
            play.plan(&pack, &state, 0, back, None),
            Err(AttackError::NotFromOwnLand)
        );
        assert_eq!(
            play.plan(&pack, &state, 0, strike(), None),
            Err(AttackError::NotAtWar(1))
        );
        play.declare_war(0, 1);
        assert!(play.plan(&pack, &state, 0, strike(), None).is_ok());
    }

    #[test]
    fn a_stronger_army_wins_the_battle_over_time() {
        let (mut pack, mut state, mut play) = setup(500_000.0, 20_000.0);
        play.declare_war(0, 1);
        let plan = play.plan(&pack, &state, 0, strike(), None).unwrap();
        play.execute(&mut pack, &mut state, &plan);
        assert_eq!(state.owners[2], 1, "the land is not taken at once");
        assert_eq!(play.offensives.len(), 1);
        assert!(!play.offensives[0].auto);
        // recruits of the new land may later outnumber the losses
        let mut lowest = f32::MAX;
        for _ in 0..40 {
            play.advance(&mut pack, &mut state, 0.5);
            lowest = lowest.min(play.forces[0].troops);
        }
        assert_eq!(state.owners[2], 0);
        assert!(lowest < 500_000.0, "winning costs lives");
    }

    #[test]
    fn a_weak_attack_fails() {
        let (mut pack, mut state, mut play) = setup(5_000.0, 800_000.0);
        play.declare_war(0, 1);
        let plan = play.plan(&pack, &state, 0, strike(), None).unwrap();
        play.execute(&mut pack, &mut state, &plan);
        let mut failed = false;
        for _ in 0..20 {
            // fighting only: the AI's counter-attack is not what is tested
            let mut t = Tick::default();
            play.fight(&pack, &mut state, 0.5, &mut t);
            failed |= t
                .events
                .iter()
                .any(|e| matches!(e, Event::OffensiveFailed { .. }));
        }
        assert!(failed);
        assert_eq!(state.owners[2], 1);
    }

    #[test]
    fn taking_the_capital_ends_the_country() {
        let (mut pack, mut state, mut play) = setup(900_000.0, 1_000.0);
        play.goal = Goal::LastStanding;
        play.declare_war(0, 1);
        let all = Stroke::new(&[[5.0, 5.0], [19.0, 5.0]], 14.0);
        let plan = play.plan(&pack, &state, 0, all, None).unwrap();
        play.execute(&mut pack, &mut state, &plan);
        for _ in 0..60 {
            play.advance(&mut pack, &mut state, 0.5);
        }
        assert!(state.owners.iter().all(|&o| o == 0));
        assert_eq!(play.outcome, Some(Outcome::Victory));
        assert!(play.wars.is_empty());
    }

    #[test]
    fn declaring_war_is_enough_to_advance_and_it_takes_time() {
        let (mut pack, mut state, mut play) = setup(900_000.0, 20_000.0);
        play.forces[1].population = 0.5;
        play.declare_war(0, 1);
        play.advance(&mut pack, &mut state, 1.0);
        assert_eq!(state.owners[1], 1, "not in one week");
        let part = play.front.iter().find(|f| f.province == 1).unwrap();
        assert!(part.progress > 0.0 && part.progress < 1.0);
        assert!(part.dir[0] > 0.9, "moving east, {:?}", part.dir);
        for _ in 0..400 {
            play.advance(&mut pack, &mut state, 0.5);
        }
        assert_eq!(state.owners[1], 0);
    }

    #[test]
    fn equal_armies_do_not_move() {
        let (mut pack, mut state, mut play) = setup(300_000.0, 300_000.0);
        play.declare_war(0, 1);
        for _ in 0..40 {
            play.advance(&mut pack, &mut state, 0.5);
        }
        assert_eq!(state.owners, vec![0, 1], "defence beats an equal attack");
    }

    #[test]
    fn across_water_only_a_landing_works() {
        let (mut pack, mut state, mut play) = setup(900_000.0, 5_000.0);
        // cut the shared border: two islands
        for lod in &mut pack.lods {
            lod.borders[0].b = NO_PROVINCE;
            let mut other = lod.borders[0];
            other.a = 1;
            lod.borders.push(other);
        }
        play.declare_war(0, 1);
        for _ in 0..20 {
            play.advance(&mut pack, &mut state, 0.5);
        }
        assert_eq!(state.owners, vec![0, 1], "no walking over the sea");
        let over = Stroke::new(&[[5.0, 5.0], [19.0, 5.0]], 14.0);
        let plan = play.plan(&pack, &state, 0, over, None).unwrap();
        assert!(plan.landing);
        play.execute(&mut pack, &mut state, &plan);
        play.advance(&mut pack, &mut state, LANDING_WEEKS - 1.0);
        assert_eq!(state.owners[1], 1, "still at sea");
        let t = play.advance(&mut pack, &mut state, 1.5);
        assert_eq!(state.owners[1], 0);
        assert!(t
            .events
            .iter()
            .any(|e| matches!(e, Event::Landed { success: true, .. })));
    }

    #[test]
    fn losing_the_capital_is_defeat() {
        let (mut pack, mut state, mut play) = setup(1000.0, 1000.0);
        state.owners[0] = 1;
        play.advance(&mut pack, &mut state, 0.1);
        assert_eq!(play.outcome, Some(Outcome::Defeat));
    }

    #[test]
    fn a_game_saved_by_the_previous_version_still_loads() {
        let old = r#"{"player":0,"difficulty":"Normal","goal":"Free","start_year":2026,
            "weeks":12.5,"power":[10.0,20.0],"capitals":[[5.0,5.0],[15.0,5.0]],
            "wars":[{"a":0,"b":1,"last":3.0}],"pending":[],"outcome":null,
            "rng":7,"ai_clock":0.1}"#;
        let mut play: PlayState = serde_json::from_str(old).unwrap();
        let pack = tiny_pack();
        let state = MapState::from_pack(&pack);
        play.ensure_forces(&pack, &state);
        assert_eq!(play.forces.len(), 2);
        assert!(play.at_war(0, 1));
    }

    #[test]
    fn peace_is_accepted_by_the_weaker_side() {
        let (_, _, mut play) = setup(100_000.0, 10_000.0);
        play.declare_war(0, 1);
        assert!(play.offer_peace(1));
        assert!(!play.at_war(0, 1));
        let (_, _, mut play) = setup(10_000.0, 100_000.0);
        play.declare_war(0, 1);
        assert!(!play.offer_peace(1));
    }
}

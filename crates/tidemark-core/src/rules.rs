//! Play mode rules: power, attacks that sweep along a stroke, a simple AI
//! (war and peace, no alliances) and scenario goals.
//!
//! Everything is deterministic: the only randomness comes from a seeded
//! generator stored in [`PlayState`].

use serde::{Deserialize, Serialize};

use crate::geom::{ring_crossings, P2};
use crate::pack::{WorldPack, NO_COUNTRY, NO_PROVINCE};
use crate::split::{self, Cover, Cut, Stroke};
use crate::state::{CountryId, MapState};

/// The map stops being cut finer once it has this many provinces.
pub const MAX_PROVINCES: usize = 16_000;
/// Game weeks per second at normal speed.
pub const WEEKS_PER_SEC: f32 = 1.0;
/// Seconds a wave needs to travel one stroke.
const WAVE_SECS: f32 = 1.4;
/// Seconds between two AI turns (one country per turn).
const AI_PERIOD: f32 = 0.45;
/// A war ends after this many quiet weeks.
const PEACE_AFTER: f32 = 30.0;
/// The AI strikes the player no sooner than this many weeks after the latest
/// fight between them, so a capture can be seen and defended.
const PLAYER_RESPITE: [f32; 3] = [14.0, 8.0, 4.0];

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
    fn ai_income(self) -> f32 {
        match self {
            Difficulty::Easy => 0.6,
            Difficulty::Normal => 0.85,
            Difficulty::Hard => 1.15,
        }
    }
    /// Chance that an AI with enough power starts a new war on its turn.
    fn aggression(self) -> f32 {
        match self {
            Difficulty::Easy => 0.04,
            Difficulty::Normal => 0.10,
            Difficulty::Hard => 0.18,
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
    pub a: CountryId,
    pub b: CountryId,
    /// Week of the latest attack.
    pub last: f32,
}

/// A province that will change hands when the wave reaches it.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Pending {
    pub province: u32,
    pub owner: CountryId,
    /// Seconds left.
    pub delay: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PlayState {
    pub player: CountryId,
    pub difficulty: Difficulty,
    pub goal: Goal,
    pub start_year: u32,
    /// Weeks since the start.
    pub weeks: f32,
    /// Stored power per country.
    pub power: Vec<f32>,
    /// Capital position per country.
    pub capitals: Vec<P2>,
    pub wars: Vec<War>,
    pub pending: Vec<Pending>,
    pub outcome: Option<Outcome>,
    rng: u64,
    ai_clock: f32,
}

/// What an attack would do.
#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    pub stroke: Stroke,
    pub attacker: CountryId,
    /// Targets the attacker can pay for, in wave order, with their cost.
    pub targets: Vec<(Cover, f32)>,
    /// Targets left out for lack of power.
    pub unaffordable: usize,
    pub cost: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AttackError {
    /// The stroke does not start on the attacker's land.
    NotFromOwnLand,
    /// Nothing to take under the stroke.
    NoTarget,
    /// Not enough power for even the first province.
    NoPower,
}

/// Result of advancing the clock.
#[derive(Debug, Default, PartialEq)]
pub struct Tick {
    /// Provinces whose owner changed.
    pub changed: Vec<u32>,
    /// Cuts made by the AI (the geometry changed).
    pub cuts: Vec<Cut>,
    /// Countries that attacked the player during this step.
    pub attacked_by: Vec<CountryId>,
}

/// Power gained per second by a country of `area_km2`.
pub fn income(area_km2: f32) -> f32 {
    6.0 + 1.6 * (area_km2.max(0.0) / 1000.0).sqrt()
}

/// The most power a country can store.
pub fn capacity(area_km2: f32) -> f32 {
    150.0 + income(area_km2) * 30.0
}

/// Province containing the point.
pub fn province_at(pack: &WorldPack, p: P2) -> Option<u32> {
    (0..pack.provinces.len() as u32).find(|&i| province_contains(pack, i, p))
}

fn province_contains(pack: &WorldPack, province: u32, p: P2) -> bool {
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
        let area = areas(pack, state);
        // capital: the designed label point if still owned, else the biggest province
        let mut biggest: Vec<(f32, P2)> = vec![(0.0, [0.0, 0.0]); n];
        for (p, &o) in pack.provinces.iter().zip(&state.owners) {
            if o != NO_COUNTRY && p.area_km2 > biggest[o as usize].0 {
                biggest[o as usize] = (p.area_km2, p.label);
            }
        }
        let capitals = (0..n)
            .map(|c| {
                let designed = pack.countries.get(c).map(|d| d.label);
                match designed {
                    Some(l)
                        if province_at(pack, l)
                            .map(|p| state.owner(p) == c as CountryId)
                            .unwrap_or(false) =>
                    {
                        l
                    }
                    _ => biggest[c].1,
                }
            })
            .collect();
        PlayState {
            player,
            difficulty,
            goal,
            start_year,
            weeks: 0.0,
            power: area.iter().map(|&a| capacity(a) * 0.5).collect(),
            capitals,
            wars: Vec::new(),
            pending: Vec::new(),
            outcome: None,
            rng: seed | 1,
            ai_clock: 0.0,
        }
    }

    pub fn year(&self) -> u32 {
        self.start_year + (self.weeks / 52.0) as u32
    }

    pub fn at_war(&self, a: CountryId, b: CountryId) -> bool {
        self.wars
            .iter()
            .any(|w| (w.a == a && w.b == b) || (w.a == b && w.b == a))
    }

    fn fought_recently(&self, a: CountryId, b: CountryId) -> bool {
        let respite = PLAYER_RESPITE[self.difficulty as usize];
        self.wars.iter().any(|w| {
            ((w.a == a && w.b == b) || (w.a == b && w.b == a)) && self.weeks - w.last < respite
        })
    }

    fn declare(&mut self, a: CountryId, b: CountryId) {
        let now = self.weeks;
        match self
            .wars
            .iter_mut()
            .find(|w| (w.a == a && w.b == b) || (w.a == b && w.b == a))
        {
            Some(w) => w.last = now,
            None => self.wars.push(War { a, b, last: now }),
        }
    }

    fn random(&mut self) -> f32 {
        // xorshift64*
        self.rng ^= self.rng >> 12;
        self.rng ^= self.rng << 25;
        self.rng ^= self.rng >> 27;
        let v = self.rng.wrapping_mul(0x2545_F491_4F6C_DD1D);
        (v >> 40) as f32 / (1u64 << 24) as f32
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

    /// Cost of taking `area_km2` from `owner`.
    fn cost(&self, attacker: CountryId, owner: CountryId, area_km2: f32, capital: bool) -> f32 {
        let base = 3.0 * (area_km2.max(1.0) / 1000.0).powf(0.75);
        let defence = if owner == NO_COUNTRY {
            0.4
        } else {
            let theirs = self.power.get(owner as usize).copied().unwrap_or(0.0);
            let ours = self.power.get(attacker as usize).copied().unwrap_or(0.0);
            1.0 + 0.8 * (theirs / (ours + 1.0)).min(1.0)
        };
        (base * defence * if capital { 2.5 } else { 1.0 }).max(4.0)
    }

    /// Work out what an attack along `stroke` would take. With `only` set,
    /// only that owner's provinces are targeted.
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
        let busy: std::collections::HashSet<u32> =
            self.pending.iter().map(|p| p.province).collect();
        let covers = split::cover(pack, &stroke, |p| {
            let o = state.owner(p);
            o != attacker && !busy.contains(&p) && only.map(|c| o == c).unwrap_or(true)
        });
        if covers.is_empty() {
            return Err(AttackError::NoTarget);
        }
        let mut budget = self.power.get(attacker as usize).copied().unwrap_or(0.0);
        let mut targets = Vec::new();
        let mut spent = 0.0;
        let total = covers.len();
        for mut c in covers {
            if c.split && pack.provinces.len() + targets.len() >= MAX_PROVINCES {
                c.split = false;
                c.area_km2 = pack.provinces[c.province as usize].area_km2;
            }
            let owner = state.owner(c.province);
            let capital = owner != NO_COUNTRY
                && province_contains(pack, c.province, self.capitals[owner as usize]);
            let cost = self.cost(attacker, owner, c.area_km2, capital);
            if cost > budget {
                break; // the wave runs out here
            }
            budget -= cost;
            spent += cost;
            targets.push((c, cost));
        }
        if targets.is_empty() {
            return Err(AttackError::NoPower);
        }
        Ok(Plan {
            unaffordable: total - targets.len(),
            cost: spent,
            stroke,
            attacker,
            targets,
        })
    }

    /// Pay for the plan, cut the provinces and start the wave. Returns the cut
    /// if the geometry changed.
    pub fn execute(
        &mut self,
        pack: &mut WorldPack,
        state: &mut MapState,
        plan: &Plan,
    ) -> Option<Cut> {
        let to_split: Vec<u32> = plan
            .targets
            .iter()
            .filter(|t| t.0.split)
            .map(|t| t.0.province)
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
        let length = plan.stroke.length().max(1e-3);
        for (c, cost) in &plan.targets {
            let target = match pieces.iter().find(|p| p.parent == c.province) {
                Some(p) => p.child,
                None if c.split => continue,
                None => c.province,
            };
            let owner = state.owner(target);
            if owner != NO_COUNTRY {
                self.declare(plan.attacker, owner);
            }
            self.power[plan.attacker as usize] -= cost;
            if owner != NO_COUNTRY {
                let p = &mut self.power[owner as usize];
                *p = (*p - cost * 0.35).max(0.0);
            }
            self.pending.push(Pending {
                province: target,
                owner: plan.attacker,
                delay: 0.12 + WAVE_SECS * (c.along / length).clamp(0.0, 1.0),
            });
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
        self.weeks += dt * WEEKS_PER_SEC;
        for p in &mut self.pending {
            p.delay -= dt;
        }
        let due: Vec<Pending> = self
            .pending
            .iter()
            .filter(|p| p.delay <= 0.0)
            .copied()
            .collect();
        self.pending.retain(|p| p.delay > 0.0);
        for p in due {
            state.owners[p.province as usize] = p.owner;
            tick.changed.push(p.province);
        }

        let area = areas(pack, state);
        for (c, &a) in area.iter().enumerate() {
            if a <= 0.0 {
                self.power[c] = 0.0;
                continue;
            }
            let mult = if c as CountryId == self.player {
                1.0
            } else {
                self.difficulty.ai_income()
            };
            self.power[c] = (self.power[c] + income(a) * mult * dt).min(capacity(a));
        }
        let now = self.weeks;
        self.wars.retain(|w| {
            now - w.last < PEACE_AFTER && area[w.a as usize] > 0.0 && area[w.b as usize] > 0.0
        });

        self.ai_clock += dt;
        while self.ai_clock >= AI_PERIOD {
            self.ai_clock -= AI_PERIOD;
            self.ai_turn(pack, state, &area, &mut tick);
        }
        self.check_goal(pack, state);
        tick
    }

    /// One country (preferably one at war) gets a chance to attack a neighbour.
    fn ai_turn(
        &mut self,
        pack: &mut WorldPack,
        state: &mut MapState,
        area: &[f32],
        tick: &mut Tick,
    ) {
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
            .filter(|&c| self.wars.iter().any(|w| w.a == c || w.b == c))
            .collect();
        let pool = if !fighting.is_empty() && self.random() < 0.65 {
            &fighting
        } else {
            &alive
        };
        let c = pool[(self.random() * pool.len() as f32) as usize % pool.len()];
        if self.power[c as usize] < capacity(area[c as usize]) * 0.45 {
            return;
        }
        let new_war = self.random() < self.difficulty.aggression();
        // neighbouring (own, foreign) province pairs
        let mut options: Vec<(u32, u32)> = Vec::new();
        for b in &pack.detailed().borders {
            if b.len < 2 || b.b == NO_PROVINCE {
                continue;
            }
            let (oa, ob) = (state.owner(b.a), state.owner(b.b));
            let pair = if oa == c && ob != c {
                (b.a, b.b, ob)
            } else if ob == c && oa != c {
                (b.b, b.a, oa)
            } else {
                continue;
            };
            let target = pair.2;
            if target == player && self.fought_recently(c, player) {
                continue;
            }
            // a grace period for the player on lower difficulties
            if target == player && !self.at_war(c, player) {
                let grace = match self.difficulty {
                    Difficulty::Easy => 80.0,
                    Difficulty::Normal => 30.0,
                    Difficulty::Hard => 10.0,
                };
                if self.weeks < grace {
                    continue;
                }
            }
            if target == NO_COUNTRY || self.at_war(c, target) || new_war {
                options.push((pair.0, pair.1));
            }
        }
        if options.is_empty() {
            return;
        }
        for _ in 0..3 {
            let (from, to) =
                options[(self.random() * options.len() as f32) as usize % options.len()];
            let (a, b) = (&pack.provinces[from as usize], &pack.provinces[to as usize]);
            let width = (b.bbox.width().min(b.bbox.height()) * 0.8).clamp(0.3, 5.0);
            // very long hops (across oceans, around the date line) are skipped
            if (a.label[0] - b.label[0]).abs() > 40.0 {
                continue;
            }
            let stroke = Stroke::new(&[a.label, b.label], width);
            let owner = state.owner(to);
            let Ok(plan) = self.plan(pack, state, c, stroke, Some(owner)) else {
                continue;
            };
            if owner == player {
                tick.attacked_by.push(c);
            }
            if let Some(cut) = self.execute(pack, state, &plan) {
                tick.cuts.push(cut);
            }
            return;
        }
    }

    fn check_goal(&mut self, pack: &WorldPack, state: &MapState) {
        let area = areas(pack, state);
        let player = self.player;
        let mine = area.get(player as usize).copied().unwrap_or(0.0);
        let capital_lost = province_at(pack, self.capitals[player as usize])
            .map(|p| state.owner(p) != player)
            .unwrap_or(false);
        if mine <= 0.0 || capital_lost {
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

    fn setup() -> (WorldPack, MapState, PlayState) {
        let mut pack = tiny_pack();
        for d in &mut pack.provinces {
            d.area_km2 = 50_000.0;
        }
        let state = MapState::from_pack(&pack);
        let mut play = PlayState::new(&pack, &state, 0, Difficulty::Easy, Goal::Free, 2026, 7);
        play.power = vec![1000.0, 0.0];
        (pack, state, play)
    }

    #[test]
    fn attack_must_start_at_home() {
        let (pack, state, play) = setup();
        let s = Stroke::new(&[[15.0, 5.0], [5.0, 5.0]], 2.0);
        assert_eq!(
            play.plan(&pack, &state, 0, s, None),
            Err(AttackError::NotFromOwnLand)
        );
    }

    #[test]
    fn wave_takes_the_strip_after_a_delay() {
        let (mut pack, mut state, mut play) = setup();
        let s = Stroke::new(&[[5.0, 5.0], [18.0, 5.0]], 3.0);
        let plan = play.plan(&pack, &state, 0, s, None).unwrap();
        assert_eq!(plan.targets.len(), 1);
        assert!(plan.targets[0].0.split);
        let cut = play.execute(&mut pack, &mut state, &plan).unwrap();
        assert_eq!(cut.provinces, vec!["B-1".to_string()]);
        assert_eq!(state.owners, vec![0, 1, 1]);
        assert!(play.at_war(0, 1));
        assert!(play.power[0] < 1000.0);
        let t = play.advance(&mut pack, &mut state, 3.0);
        assert_eq!(t.changed, vec![2]);
        assert_eq!(state.owners, vec![0, 1, 0]);
    }

    #[test]
    fn no_power_no_attack() {
        let (pack, state, mut play) = setup();
        play.power = vec![0.0, 0.0];
        let s = Stroke::new(&[[5.0, 5.0], [18.0, 5.0]], 3.0);
        assert_eq!(
            play.plan(&pack, &state, 0, s, None),
            Err(AttackError::NoPower)
        );
    }

    #[test]
    fn taking_everything_wins_last_standing() {
        let (mut pack, mut state, mut play) = setup();
        play.goal = Goal::LastStanding;
        state.owners[1] = 0;
        play.advance(&mut pack, &mut state, 0.1);
        assert_eq!(play.outcome, Some(Outcome::Victory));
    }

    #[test]
    fn losing_the_capital_is_defeat() {
        let (mut pack, mut state, mut play) = setup();
        state.owners[0] = 1;
        play.advance(&mut pack, &mut state, 0.1);
        assert_eq!(play.outcome, Some(Outcome::Defeat));
    }
}

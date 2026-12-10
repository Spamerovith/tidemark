//! The fighting itself.
//!
//! Declaring war is enough: both armies press along the shared border and the
//! stronger one slowly moves the front. A drawn offensive concentrates the
//! army on one area. Land across the sea has to be reached by a landing.
//! Defending is much easier than attacking.

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::geom::P2;
use crate::military::{Effect, Forces, Stance, Tech};
use crate::pack::{WorldPack, NO_COUNTRY};
use crate::rules::{areas, province_contains, Event, Graph, Offensive, PlayState, Tick};
use crate::state::{CountryId, MapState};

/// A defender is worth this many times its strength.
const DEFENCE: f32 = 1.6;
/// The attacker needs this advantage over the entrenched defender to move.
const BREAKTHROUGH: f32 = 0.8;
/// km² per week gained for each point of advantage.
const ADVANCE: f32 = 700.0;
/// Soldiers lost per week for every point of enemy strength.
const LOSSES_PER_POWER: f32 = 2.2;
/// Outnumbered by more than this, a defence starts to fall apart.
const THIN_LINE: f32 = 3.5;
/// Outnumbered by more than this, an army does not counter-attack.
const NO_COUNTER: f32 = 2.5;
/// A drawn offensive moves even without the advantage, down to this ratio.
const ASSAULT_LEAST: f32 = 0.12;
/// How fast such an assault goes, and how bloody it is.
const ASSAULT_PACE: f32 = 0.6;
const ASSAULT_COST: f32 = 3.0;
/// A drawn offensive that cannot advance is called off after this many weeks.
const STALL_LIMIT: f32 = 8.0;
/// Nobody gains ground unless the defender's enemies together are at least
/// this strong compared with the defender's whole army.
const OVERMATCH: f32 = 0.8;
/// Defence of an army ordered to dig in.
const DUG_IN: f32 = 1.5;
/// Share of the usual losses of an army that is dug in.
const DUG_IN_LOSSES: f32 = 0.7;
/// Defence of Ukraine fighting for its independence: 600 thousand can hold a
/// million, but three million still break through 400 thousand.
const LAST_STAND: f32 = 3.2;
/// It works in full while the attacker has at most this many soldiers per
/// defender, and fades as the odds get worse.
const LAST_STAND_ODDS: f32 = 2.0;
/// How many more soldiers the attacker loses against it, and the share of the
/// usual losses the defender takes.
const LAST_STAND_LOSSES: f32 = 4.6;
const LAST_STAND_SAVED: f32 = 0.45;
/// Defence of Ukraine's second focus against anyone, what its attackers
/// lose, and what it loses itself.
const FORTRESS: f32 = 2.2;
const FORTRESS_LOSSES: f32 = 2.0;
const FORTRESS_SAVED: f32 = 0.65;
/// A front under the defender's air defence moves this much slower.
const UNDER_AA: f32 = 0.75;
/// A country that has lost land can no longer call up new people.
pub(crate) const WHOLE: f32 = 0.97;
/// A wide front gains more in total than a narrow one, up to this factor.
const WIDTH_BONUS: f32 = 3.0;
/// Weeks after which the strong and weak sectors of a front move elsewhere.
const SECTOR_WEEKS: f32 = 14.0;
/// Preparing a landing takes this long.
pub const LANDING_WEEKS: f32 = 8.0;

/// A province the front is moving through.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Front {
    pub province: u32,
    pub attacker: CountryId,
    /// 0..1: how much of it is already taken.
    pub progress: f32,
    /// Direction of the advance (unit vector, map space).
    pub dir: [f32; 2],
}

/// A landing from the sea being prepared.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Landing {
    pub attacker: CountryId,
    pub defender: CountryId,
    pub targets: Vec<u32>,
    pub weeks_left: f32,
    /// Where it is headed (map space).
    pub at: P2,
}

/// 0.3..1.7, different for every province and changing over time.
fn unevenness(province: u32, sector: u32) -> f32 {
    let h = (province.wrapping_mul(2_654_435_761) ^ sector.wrapping_mul(40_503))
        .wrapping_mul(2_246_822_519);
    0.3 + (h >> 22) as f32 / 1023.0 * 1.4
}

fn pair(a: CountryId, b: CountryId) -> (CountryId, CountryId) {
    (a.min(b), a.max(b))
}

impl PlayState {
    /// Combat multiplier of `c` fighting `foe` (difficulty).
    fn boost(&self, c: CountryId, foe: CountryId) -> f32 {
        if foe == self.player && c != self.player {
            self.difficulty.ai_strength()
        } else {
            1.0
        }
    }

    /// Strength `c` can bring against `foe`. Several wars split the army,
    /// and the strongest enemy gets most of it: a beaten remnant does not
    /// tie down half of it.
    fn committed(&self, c: CountryId, foe: CountryId) -> f32 {
        let theirs = self.power_against(foe, c);
        let all: f32 = self
            .enemies(c)
            .iter()
            .map(|&e| self.power_against(e, c))
            .sum();
        let share = if all > theirs {
            (theirs / all).sqrt().max(0.2)
        } else {
            1.0
        };
        let aid = if c == self.player {
            self.aid(c, foe)
        } else {
            0.0
        };
        self.power_against(c, foe) * self.boost(c, foe) * share + aid
    }

    /// Whether the enemies of `def` are strong enough to push it back at all.
    fn overmatched(&self, att: CountryId, def: CountryId) -> bool {
        if def == NO_COUNTRY {
            return true;
        }
        let against: f32 = self
            .enemies(def)
            .iter()
            .map(|&e| self.power_against(e, def) * self.boost(e, def))
            .sum();
        against >= self.power_against(def, att) * OVERMATCH
    }

    /// Strength of `c` when holding its ground against `foe`.
    fn holding(&self, c: CountryId, foe: CountryId) -> f32 {
        if c == NO_COUNTRY {
            return 1.0;
        }
        let f = &self.forces[c as usize];
        // the defences do not stack: the strongest one counts
        let mut dug: f32 = if f.stance == Stance::Defend {
            DUG_IN
        } else {
            1.0
        };
        if self.last_stand(c, foe) {
            dug = dug.max(self.resolve(c, foe));
        }
        if f.has(Tech::Unbreakable) {
            dug = dug.max(FORTRESS);
        }
        let mut wall = DEFENCE * (1.0 + f.bonus(Effect::Defence)) * dug;
        // a thin line cannot be held everywhere: the more the defender is
        // outnumbered, the less the ground helps (the focuses are their own)
        let odds = self.outnumbered(c, foe);
        if odds > THIN_LINE && !self.last_stand(c, foe) && !f.has(Tech::Unbreakable) {
            wall = 1.0 + (wall - 1.0) * (THIN_LINE / odds).powi(2);
        }
        self.committed(c, foe) * wall
    }

    /// How many soldiers `foe` has for each one of `c`.
    fn outnumbered(&self, c: CountryId, foe: CountryId) -> f32 {
        let troops = |c: CountryId| self.forces.get(c as usize).map_or(0.0, |f| f.troops);
        troops(foe) / troops(c).max(1.0)
    }

    /// Is `c` making its last stand against `foe` (the Ukrainian focus)?
    pub fn last_stand(&self, c: CountryId, foe: CountryId) -> bool {
        self.rivals == Some((c, foe))
            && self
                .forces
                .get(c as usize)
                .is_some_and(|f| f.has(Tech::Independence))
    }

    /// How many times harder the last stand of `c` is to break right now:
    /// no spirit holds against an attacker many times its number.
    fn resolve(&self, c: CountryId, foe: CountryId) -> f32 {
        let troops = |c: CountryId| self.forces.get(c as usize).map_or(0.0, |f| f.troops);
        let odds = troops(foe) / troops(c).max(1.0);
        (LAST_STAND * (LAST_STAND_ODDS / odds.max(LAST_STAND_ODDS)).powf(0.7)).max(DUG_IN)
    }

    /// Area `att` has fought its way into: land born `def` that it holds, and
    /// how far its fronts have got.
    fn ground(&self, pack: &WorldPack, state: &MapState, att: CountryId, def: CountryId) -> f32 {
        let taken: f32 = pack
            .provinces
            .iter()
            .zip(&state.owners)
            .filter(|(p, &o)| p.country == def && o == att)
            .map(|(p, _)| p.area_km2)
            .sum();
        let pushing: f32 = self
            .front
            .iter()
            .filter(|f| f.attacker == att && state.owner(f.province) == def)
            .map(|f| pack.provinces[f.province as usize].area_km2 * f.progress)
            .sum();
        taken + pushing
    }

    /// Open Ukraine's national focus while Russia is winning the war. The AI
    /// takes it at once.
    pub(crate) fn update_focus(&mut self, pack: &WorldPack, state: &MapState, tick: &mut Tick) {
        let (Some(ukr), Some(rus)) = (state.country_by_tag("UKR"), state.country_by_tag("RUS"))
        else {
            return;
        };
        self.rivals = Some((ukr, rus));
        let fighting = self.at_war(ukr, rus);
        self.fought |= fighting;
        let over = self.fought && !fighting;
        let losing =
            fighting && self.ground(pack, state, rus, ukr) > self.ground(pack, state, ukr, rus);
        let year = self.year();
        let player = self.player;
        let Some(f) = self.forces.get_mut(ukr as usize) else {
            return;
        };
        let news = losing && !f.focus_open && !f.has(Tech::Independence)
            || over && !f.second_open && !f.has(Tech::Unbreakable);
        f.focus_open = losing;
        f.second_open = over;
        if news {
            tick.events.push(Event::FocusOpened { country: ukr });
        }
        if ukr == player {
            return;
        }
        for focus in [Tech::Independence, Tech::Unbreakable] {
            if f.can_research(focus, year) && f.progress(focus).is_none() {
                // whatever else was being studied can wait
                if f.projects.len() >= f.slots() {
                    f.projects.pop();
                }
                f.start_research(focus, year);
            }
        }
    }

    /// Every war has both armies pressing along the border.
    fn open_fronts(&mut self) {
        let mut missing = Vec::new();
        for w in &self.wars {
            for (att, def) in [(w.a, w.b), (w.b, w.a)] {
                if !self
                    .offensives
                    .iter()
                    .any(|o| o.auto && o.attacker == att && o.defender == def)
                {
                    missing.push((att, def));
                }
            }
        }
        for (attacker, defender) in missing {
            self.offensives.push(Offensive {
                attacker,
                defender,
                targets: Vec::new(),
                progress: 0.0,
                stalled: 0.0,
                origin: self
                    .capitals
                    .get(defender as usize)
                    .copied()
                    .unwrap_or_default(),
                auto: true,
            });
        }
    }

    /// One step of the war: the fronts move, both sides bleed, defenders
    /// mobilise and beaten countries give up.
    pub(crate) fn fight(
        &mut self,
        pack: &WorldPack,
        state: &mut MapState,
        weeks: f32,
        tick: &mut Tick,
    ) {
        if self.wars.is_empty() && self.offensives.is_empty() {
            self.front.clear();
            return;
        }
        self.open_fronts();
        let graph = Graph::build(pack);
        let mut owned: HashMap<CountryId, Vec<u32>> = HashMap::new();
        for (p, &o) in state.owners.iter().enumerate() {
            owned.entry(o).or_default().push(p as u32);
        }
        // pairs whose armies touch, and sides that are gaining ground
        let mut contact: HashSet<(CountryId, CountryId)> = HashSet::new();
        let mut advancing: HashSet<(CountryId, CountryId)> = HashSet::new();
        let mut assaults: HashSet<(CountryId, CountryId)> = HashSet::new();
        let mut pushed: HashSet<(u32, CountryId)> = HashSet::new();
        let mut lost_land: HashMap<CountryId, CountryId> = HashMap::new();

        let mut i = 0;
        while i < self.offensives.len() {
            let (att, def, auto) = {
                let o = &self.offensives[i];
                (o.attacker, o.defender, o.auto)
            };
            if def != NO_COUNTRY && !self.at_war(att, def) {
                self.offensives.remove(i);
                continue;
            }
            if !auto {
                self.offensives[i]
                    .targets
                    .retain(|&p| state.owner(p) == def);
                if self.offensives[i].targets.is_empty() {
                    self.offensives.remove(i);
                    continue;
                }
            }
            let pool: &[u32] = if auto {
                owned.get(&def).map(Vec::as_slice).unwrap_or(&[])
            } else {
                &self.offensives[i].targets
            };
            let touches = |p: u32| {
                graph.next[p as usize]
                    .iter()
                    .copied()
                    .find(|&q| state.owner(q) == att)
            };
            // only land next to ours can be attacked: no jumping over water
            let reach: Vec<(u32, u32)> = pool
                .iter()
                .copied()
                .filter(|&p| state.owner(p) == def)
                .filter_map(|p| touches(p).map(|from| (p, from)))
                .collect();

            let focus = if !auto {
                1.45
            } else if self
                .offensives
                .iter()
                .any(|o| !o.auto && o.attacker == att && o.defender == def)
            {
                // the army is busy with the drawn offensive
                0.7
            } else {
                1.0
            };
            let ratio = self.committed(att, def) * focus / (self.holding(def, att) + 0.5);
            let f = &self.forces[att as usize];
            let mobility = (1.0
                + ((f.tanks + f.e_tanks) / (f.troops / 200.0 + 1.0)).min(1.0) * 0.6
                + f.bonus(Effect::Speed) * 0.6)
                .min(2.0);
            let hopeless = ratio < BREAKTHROUGH || !self.overmatched(att, def);
            // an army told to dig in only moves where an arrow was drawn
            let holding_back = auto && f.stance == Stance::Defend;
            // an ordered assault goes in even against the odds: slowly and
            // at a heavy price
            let assault = !auto && hopeless && ratio >= ASSAULT_LEAST;
            // far fewer soldiers can hold for a while, but not take land back
            let too_few = auto && def != NO_COUNTRY && self.outnumbered(att, def) > NO_COUNTER;
            let speed = if holding_back || too_few || f.troops < 500.0 {
                0.0
            } else if assault {
                ADVANCE * ratio.min(0.8) * ASSAULT_PACE * mobility
            } else if hopeless {
                0.0
            } else {
                // an army many times bigger finds the gaps and pours through
                let flood = (self.outnumbered(def, att) / THIN_LINE)
                    .sqrt()
                    .clamp(1.0, 2.0);
                ADVANCE * (ratio - 0.62).min(1.6) * mobility * flood
            };
            if !reach.is_empty() && def != NO_COUNTRY {
                contact.insert(pair(att, def));
            }
            if reach.is_empty() || speed <= 0.0 {
                if !auto {
                    self.offensives[i].stalled += weeks;
                    if self.offensives[i].stalled > STALL_LIMIT {
                        tick.events.push(Event::OffensiveFailed {
                            attacker: att,
                            defender: def,
                        });
                        self.offensives.remove(i);
                        continue;
                    }
                }
                i += 1;
                continue;
            }
            self.offensives[i].stalled = 0.0;
            advancing.insert((att, def));
            if assault {
                assaults.insert((att, def));
            }

            // The whole line moves at once, from every side where we touch
            // the enemy. Some sectors surge ahead while others lag.
            let sector = (self.weeks / SECTOR_WEEKS) as u32;
            let weights: Vec<f32> = reach
                .iter()
                .map(|&(p, _)| {
                    let around = &graph.next[p as usize];
                    let ours = around.iter().filter(|&&q| state.owner(q) == att).count();
                    // attacked from most sides: it crumbles faster
                    let squeezed = if ours * 3 >= around.len().max(1) * 2 {
                        1.8
                    } else {
                        1.0
                    };
                    unevenness(p, sector) * squeezed
                })
                .collect();
            let total = speed * weeks * (reach.len() as f32).sqrt().min(WIDTH_BONUS);
            let sum: f32 = weights.iter().sum();
            for ((p, from), weight) in reach.into_iter().zip(weights) {
                // aircraft cannot help where the enemy's air defence stands
                let covered = self.shielded(def, pack.provinces[p as usize].label);
                let share = total * weight / sum * if covered { UNDER_AA } else { 1.0 };
                let capital =
                    def != NO_COUNTRY && province_contains(pack, p, self.capitals[def as usize]);
                let need = (pack.provinces[p as usize].area_km2 + 1500.0)
                    * if capital { 2.5 } else { 1.0 };
                let k = match self
                    .front
                    .iter()
                    .position(|f| f.province == p && f.attacker == att)
                {
                    Some(k) => k,
                    None => {
                        let a = pack.provinces[from as usize].label;
                        let b = pack.provinces[p as usize].label;
                        let d = [b[0] - a[0], b[1] - a[1]];
                        let len = d[0].hypot(d[1]).max(1e-4);
                        self.front.push(Front {
                            province: p,
                            attacker: att,
                            progress: 0.0,
                            dir: [d[0] / len, d[1] / len],
                        });
                        self.front.len() - 1
                    }
                };
                pushed.insert((p, att));
                self.front[k].progress += share / need;
                if self.front[k].progress >= 1.0 {
                    self.front.remove(k);
                    state.owners[p as usize] = att;
                    tick.changed.push(p);
                    if def != NO_COUNTRY {
                        lost_land.insert(def, att);
                    }
                }
            }
            i += 1;
        }

        // ground that is no longer being pushed is slowly won back
        for f in &mut self.front {
            if !pushed.contains(&(f.province, f.attacker)) {
                f.progress -= weeks * 0.04;
            }
        }
        let wars = &self.wars;
        self.front.retain(|f| {
            let owner = state.owner(f.province);
            f.progress > 0.0
                && owner != f.attacker
                && (owner == NO_COUNTRY || wars.iter().any(|w| w.involves(f.attacker, owner)))
        });

        self.casualties(&contact, &advancing, &assaults, weeks);
        self.mobilise(&areas(pack, state), weeks);
        self.surrenders(pack, state, &lost_land, &graph, tick);
    }

    /// Losses depend on how strong the other side is, so a small army can
    /// never grind down a far bigger one. Attacking costs more.
    fn casualties(
        &mut self,
        contact: &HashSet<(CountryId, CountryId)>,
        advancing: &HashSet<(CountryId, CountryId)>,
        assaults: &HashSet<(CountryId, CountryId)>,
        weeks: f32,
    ) {
        for n in 0..self.wars.len() {
            let (a, b) = (self.wars[n].a, self.wars[n].b);
            if !contact.contains(&pair(a, b)) {
                continue;
            }
            let pa = self.committed(a, b);
            let pb = self.committed(b, a);
            // storming a defence costs more than holding it
            let cost = |side: (CountryId, CountryId)| {
                if assaults.contains(&side) {
                    ASSAULT_COST
                } else if advancing.contains(&side) {
                    1.9
                } else if advancing.contains(&(side.1, side.0)) {
                    0.4
                } else {
                    1.0
                }
            };
            let engaged = |own: f32, foe: f32| foe.min(own * 4.0 + 5.0);
            let lose = |f: &mut Forces, enemy_power: f32| -> f32 {
                let fallen = enemy_power * LOSSES_PER_POWER * weeks;
                let before = f.troops;
                f.bleed((fallen / f.troops.max(1.0)).min(0.06 * weeks.max(0.05)));
                before - f.troops
            };
            // how much worse or better a side fares than usual
            let toll = |me: CountryId, foe: CountryId| {
                let mut k = if self.last_stand(me, foe) {
                    LAST_STAND_SAVED
                } else if self.forces[me as usize].has(Tech::Unbreakable) {
                    FORTRESS_SAVED
                } else if self.forces[me as usize].stance == Stance::Defend {
                    DUG_IN_LOSSES
                } else {
                    1.0
                };
                if self.last_stand(foe, me) {
                    // as bloody as the defence is strong
                    let full = (self.resolve(foe, me) - 1.0) / (LAST_STAND - 1.0);
                    k *= 1.0 + (LAST_STAND_LOSSES - 1.0) * full;
                } else if self.forces[foe as usize].has(Tech::Unbreakable)
                    && advancing.contains(&(me, foe))
                {
                    k *= FORTRESS_LOSSES;
                }
                k
            };
            let (ta, tb) = (toll(a, b), toll(b, a));
            let lost_a = lose(
                &mut self.forces[a as usize],
                engaged(pa, pb) * cost((a, b)) * ta,
            );
            let lost_b = lose(
                &mut self.forces[b as usize],
                engaged(pb, pa) * cost((b, a)) * tb,
            );
            let now = self.weeks;
            let w = &mut self.wars[n];
            w.losses_a += lost_a;
            w.losses_b += lost_b;
            if advancing.contains(&(a, b)) || advancing.contains(&(b, a)) {
                w.last = now;
            }
        }
    }

    /// Share of its starting land `c` still holds.
    pub(crate) fn kept(&self, area: &[f32], c: CountryId) -> f32 {
        let i = c as usize;
        area.get(i).copied().unwrap_or(0.0)
            / self.initial_area.get(i).copied().unwrap_or(0.0).max(1.0)
    }

    /// A country that has been attacked calls up its people, as long as the
    /// enemy has not marched in.
    fn mobilise(&mut self, area: &[f32], weeks: f32) {
        let attacked: HashSet<CountryId> = self.wars.iter().map(|w| w.b).collect();
        for c in attacked {
            if self.kept(area, c) < WHOLE {
                continue;
            }
            let Some(f) = self.forces.get_mut(c as usize) else {
                continue;
            };
            // slowly, up to 0.4% of the people or 40% above the standing army
            let goal = (f.population * 4_000.0).max(f.initial_troops * 1.4);
            if f.troops < goal {
                f.troops = (f.troops + f.population * 60.0 * weeks).min(goal);
            }
        }
    }

    /// A country gives up only when nearly beaten: three quarters of its land
    /// gone, or more than half together with the capital, or no army left.
    fn surrenders(
        &mut self,
        pack: &WorldPack,
        state: &mut MapState,
        lost_land: &HashMap<CountryId, CountryId>,
        graph: &Graph,
        tick: &mut Tick,
    ) {
        let area = areas(pack, state);
        let mut beaten: Vec<(CountryId, CountryId)> = Vec::new();
        for (&c, &victor) in lost_land {
            let i = c as usize;
            let kept = area.get(i).copied().unwrap_or(0.0)
                / self.initial_area.get(i).copied().unwrap_or(0.0).max(1.0);
            let capital_lost = crate::rules::province_at(pack, self.capitals[i])
                .map(|p| state.owner(p) != c)
                .unwrap_or(false);
            if kept < 0.25 || capital_lost && kept < 0.45 {
                beaten.push((c, victor));
            }
        }
        for w in &self.wars {
            for (c, victor) in [(w.a, w.b), (w.b, w.a)] {
                let f = &self.forces[c as usize];
                if f.initial_troops > 0.0 && f.troops < f.initial_troops * 0.02 {
                    beaten.push((c, victor));
                }
            }
        }
        beaten.sort_unstable();
        for (country, victor) in beaten {
            let had = self.at_war(country, victor);
            self.capitulate(state, country, victor, tick);
            if had && victor == self.player {
                self.coalition(state, graph, tick);
            }
        }
    }

    /// Neighbours grow afraid of a player who swallows countries.
    fn coalition(&mut self, state: &MapState, graph: &Graph, tick: &mut Tick) {
        let me = self.player;
        let mut neighbours: Vec<CountryId> = Vec::new();
        for (p, &o) in state.owners.iter().enumerate() {
            if o != me {
                continue;
            }
            for &q in &graph.next[p] {
                let n = state.owner(q);
                if n != me && n != NO_COUNTRY && !self.at_war(me, n) && !neighbours.contains(&n) {
                    neighbours.push(n);
                }
            }
        }
        neighbours.sort_unstable();
        let mut joined = 0;
        for n in neighbours {
            let serious = self.power_against(n, me) > self.power_against(me, n) * 0.25;
            if joined < 2 && serious && self.random() < 0.35 && self.declare_war(n, me) {
                joined += 1;
                tick.events.push(Event::WarDeclared { by: n, on: me });
            }
        }
    }

    /// Move landings along and put ashore the ones that are ready.
    pub(crate) fn run_landings(
        &mut self,
        pack: &WorldPack,
        state: &mut MapState,
        weeks: f32,
        tick: &mut Tick,
    ) {
        if self.landings.is_empty() {
            return;
        }
        for l in &mut self.landings {
            l.weeks_left -= weeks;
        }
        let (ready, waiting): (Vec<Landing>, Vec<Landing>) = std::mem::take(&mut self.landings)
            .into_iter()
            .partition(|l| l.weeks_left <= 0.0);
        self.landings = waiting;
        if ready.is_empty() {
            return;
        }
        let graph = Graph::build(pack);
        for l in ready {
            let (att, def) = (l.attacker, l.defender);
            if def != NO_COUNTRY && !self.at_war(att, def) {
                continue;
            }
            let mut targets: Vec<u32> = l
                .targets
                .iter()
                .copied()
                .filter(|&p| state.owner(p) == def)
                .collect();
            let far = |p: u32| {
                let q = pack.provinces[p as usize].label;
                (q[0] - l.at[0]).hypot(q[1] - l.at[1])
            };
            let beach = targets
                .iter()
                .copied()
                .filter(|&p| graph.coast[p as usize])
                .min_by(|&a, &b| far(a).total_cmp(&far(b)));
            // coming from the sea is the hardest attack of all
            let success =
                beach.is_some() && self.committed(att, def) > self.holding(def, att) * 0.7;
            if let (true, Some(beach)) = (success, beach) {
                state.owners[beach as usize] = att;
                tick.changed.push(beach);
                targets.retain(|&p| p != beach);
                if !targets.is_empty() {
                    self.offensives.push(Offensive {
                        attacker: att,
                        defender: def,
                        targets,
                        progress: 0.0,
                        stalled: 0.0,
                        origin: l.at,
                        auto: false,
                    });
                }
            } else {
                self.forces[att as usize].bleed(0.03);
            }
            tick.events.push(Event::Landed {
                attacker: att,
                defender: def,
                success,
            });
        }
    }
}

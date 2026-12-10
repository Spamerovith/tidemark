//! Air defences and nuclear missile silos placed on the map, and strikes.

use serde::{Deserialize, Serialize};

use crate::geom::P2;
use crate::military::{province_worth, Tech, Worth};
use crate::pack::{WorldPack, NO_COUNTRY};
use crate::rules::{Event, PlayState, Tick};
use crate::state::{CountryId, MapState};

/// Price in $bn.
pub const AIR_DEFENCE_PRICE: f32 = 2.0;
pub const SILO_PRICE: f32 = 12.0;
/// The most one country can have of each.
pub const AIR_DEFENCE_MAX: usize = 12;
pub const SILO_MAX: usize = 5;
/// How far an air defence reaches, in map units (about degrees).
pub const AIR_DEFENCE_REACH: f32 = 5.0;
/// How far from its aim a nuclear bomb destroys.
pub const BLAST: f32 = 1.6;
/// Weeks until a new silo can fire, and between two launches.
pub const SILO_BUILD: f32 = 8.0;
pub const SILO_RELOAD: f32 = 20.0;
/// Chance one air defence stops a bomb; better with the research.
const INTERCEPT: f32 = 0.35;
const INTERCEPT_MODERN: f32 = 0.5;
const INTERCEPT_MOST: f32 = 0.9;

/// Countries that start a modern game with the bomb.
const NUCLEAR: [&str; 9] = [
    "USA", "RUS", "CHN", "FRA", "GBR", "IND", "PAK", "PRK", "ISR",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SiteKind {
    AirDefence,
    Silo,
}

/// Something built on a province.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Site {
    pub kind: SiteKind,
    pub owner: CountryId,
    pub province: u32,
    pub at: P2,
    /// Weeks until a silo can fire (0 = loaded).
    pub ready_in: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SiteError {
    NotYours,
    /// The province already has one of this kind.
    Occupied,
    Limit,
    Money,
    NeedsScience,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StrikeError {
    NotAtWar,
    /// No silo is loaded.
    NoSilo,
}

fn distance(a: P2, b: P2) -> f32 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

impl PlayState {
    pub fn site(&self, province: u32, kind: SiteKind) -> Option<&Site> {
        self.sites
            .iter()
            .find(|s| s.province == province && s.kind == kind)
    }

    pub fn sites_of(&self, c: CountryId, kind: SiteKind) -> usize {
        self.sites
            .iter()
            .filter(|s| s.owner == c && s.kind == kind)
            .count()
    }

    pub fn loaded_silos(&self, c: CountryId) -> usize {
        self.sites
            .iter()
            .filter(|s| s.owner == c && s.kind == SiteKind::Silo && s.ready_in <= 0.0)
            .count()
    }

    pub fn may_build_silos(&self, c: CountryId) -> bool {
        self.forces
            .get(c as usize)
            .is_some_and(|f| f.nuclear_power || f.has(Tech::NuclearWeapons))
    }

    /// Whether an air defence of `c` covers the point.
    pub fn shielded(&self, c: CountryId, at: P2) -> bool {
        self.sites.iter().any(|s| {
            s.owner == c
                && s.kind == SiteKind::AirDefence
                && distance(s.at, at) <= AIR_DEFENCE_REACH
        })
    }

    /// Chance that `c` shoots down a bomb aimed at `at`.
    pub fn interception(&self, c: CountryId, at: P2) -> f32 {
        let one = if self
            .forces
            .get(c as usize)
            .is_some_and(|f| f.has(Tech::AirDefence))
        {
            INTERCEPT_MODERN
        } else {
            INTERCEPT
        };
        let near = self
            .sites
            .iter()
            .filter(|s| {
                s.owner == c
                    && s.kind == SiteKind::AirDefence
                    && distance(s.at, at) <= AIR_DEFENCE_REACH
            })
            .count();
        (1.0 - (1.0 - one).powi(near as i32)).min(INTERCEPT_MOST)
    }

    /// Build on a province of `c`.
    pub fn build_site(
        &mut self,
        pack: &WorldPack,
        state: &MapState,
        c: CountryId,
        kind: SiteKind,
        province: u32,
    ) -> Result<(), SiteError> {
        if state.owner(province) != c {
            return Err(SiteError::NotYours);
        }
        if self.site(province, kind).is_some() {
            return Err(SiteError::Occupied);
        }
        let (price, most) = match kind {
            SiteKind::AirDefence => (AIR_DEFENCE_PRICE, AIR_DEFENCE_MAX),
            SiteKind::Silo => (SILO_PRICE, SILO_MAX),
        };
        if kind == SiteKind::Silo && !self.may_build_silos(c) {
            return Err(SiteError::NeedsScience);
        }
        if self.sites_of(c, kind) >= most {
            return Err(SiteError::Limit);
        }
        let Some(f) = self.forces.get_mut(c as usize) else {
            return Err(SiteError::NotYours);
        };
        if f.money < price {
            return Err(SiteError::Money);
        }
        f.money -= price;
        self.sites.push(Site {
            kind,
            owner: c,
            province,
            at: pack.provinces[province as usize].label,
            ready_in: if kind == SiteKind::Silo {
                SILO_BUILD
            } else {
                0.0
            },
        });
        Ok(())
    }

    /// Fire a loaded silo of `by` at an enemy province. `Ok(true)` if the
    /// bomb got through.
    pub fn strike(
        &mut self,
        pack: &WorldPack,
        state: &MapState,
        by: CountryId,
        province: u32,
        tick: &mut Tick,
    ) -> Result<bool, StrikeError> {
        let on = state.owner(province);
        if on == NO_COUNTRY || !self.at_war(by, on) {
            return Err(StrikeError::NotAtWar);
        }
        let Some(silo) = self
            .sites
            .iter_mut()
            .find(|s| s.owner == by && s.kind == SiteKind::Silo && s.ready_in <= 0.0)
        else {
            return Err(StrikeError::NoSilo);
        };
        silo.ready_in = SILO_RELOAD;
        let at = pack.provinces[province as usize].label;
        let stopped = self.random() < self.interception(on, at);
        if !stopped {
            self.devastate(pack, state, on, province);
        }
        tick.events.push(Event::Nuked {
            by,
            on,
            at,
            intercepted: stopped,
        });
        Ok(!stopped)
    }

    /// What a bomb does to the country it falls on.
    fn devastate(&mut self, pack: &WorldPack, state: &MapState, on: CountryId, province: u32) {
        let at = pack.provinces[province as usize].label;
        let worth = province_worth(pack);
        let (mut all, mut hit) = (Worth::default(), Worth::default());
        for (p, &o) in state.owners.iter().enumerate() {
            if o != on {
                continue;
            }
            all.add(worth[p]);
            if p == province as usize || distance(pack.provinces[p].label, at) <= BLAST {
                hit.add(worth[p]);
            }
        }
        let share = all.split_off(hit);
        if let Some(f) = self.forces.get_mut(on as usize) {
            f.population *= 1.0 - share.people * 0.4;
            f.gdp *= 1.0 - share.wealth * 0.7;
            f.base_income *= 1.0 - share.wealth * 0.7;
            // the army suffers even when the bomb falls on empty land
            let dead = (0.02 + share.people * 0.4).min(0.12);
            for v in [
                &mut f.troops,
                &mut f.tanks,
                &mut f.e_tanks,
                &mut f.aircraft,
                &mut f.drones,
            ] {
                *v *= 1.0 - dead;
            }
        }
        self.sites
            .retain(|s| s.owner != on || distance(s.at, at) > BLAST);
        if !self.nuked.contains(&on) {
            self.nuked.push(on);
        }
    }

    /// Silos reload; whatever stood on lost land is gone.
    pub(crate) fn update_sites(&mut self, state: &MapState, weeks: f32) {
        self.sites.retain(|s| {
            (s.province as usize) < state.owners.len() && state.owner(s.province) == s.owner
        });
        for s in &mut self.sites {
            s.ready_in = (s.ready_in - weeks).max(0.0);
        }
    }

    /// In a modern game the nuclear powers start with silos and air defence.
    pub(crate) fn arm_nuclear_powers(&mut self, pack: &WorldPack, state: &MapState) {
        if self.start_year < 2000 {
            return;
        }
        for tag in NUCLEAR {
            let Some(c) = state.country_by_tag(tag) else {
                continue;
            };
            let Some(f) = self.forces.get_mut(c as usize) else {
                continue;
            };
            f.nuclear_power = true;
            // silos in the two biggest regions, air defence over the capital
            let mut mine: Vec<u32> = (0..pack.provinces.len() as u32)
                .filter(|&p| state.owner(p) == c)
                .collect();
            mine.sort_by(|&a, &b| {
                pack.provinces[b as usize]
                    .area_km2
                    .total_cmp(&pack.provinces[a as usize].area_km2)
            });
            let site = |kind, province: u32, at| Site {
                kind,
                owner: c,
                province,
                at,
                ready_in: 0.0,
            };
            for &p in mine.iter().take(2) {
                self.sites
                    .push(site(SiteKind::Silo, p, pack.provinces[p as usize].label));
            }
            let capital = self.capitals[c as usize];
            let near = |p: &u32| distance(pack.provinces[*p as usize].label, capital);
            if let Some(&p) = mine.iter().min_by(|a, b| near(a).total_cmp(&near(b))) {
                self.sites.push(site(
                    SiteKind::AirDefence,
                    p,
                    pack.provinces[p as usize].label,
                ));
            }
        }
    }

    /// The AI covers its land with air defence. Nuclear powers also build
    /// silos and, very rarely, use the bomb.
    pub(crate) fn ai_strategic(
        &mut self,
        pack: &WorldPack,
        state: &MapState,
        c: CountryId,
        kept: f32,
        tick: &mut Tick,
    ) {
        let money = self.forces.get(c as usize).map_or(0.0, |f| f.money);
        let build = self.random();
        let fire = self.random();
        let mine: Vec<u32> = (0..state.owners.len() as u32)
            .filter(|&p| state.owner(p) == c)
            .collect();
        if mine.is_empty() {
            return;
        }
        let place = mine[(self.random() * mine.len() as f32) as usize % mine.len()];
        if build < 0.15
            && money > AIR_DEFENCE_PRICE * 3.0
            && self.sites_of(c, SiteKind::AirDefence) < 3
        {
            // an occupied province simply means no new one this time
            let _ = self.build_site(pack, state, c, SiteKind::AirDefence, place);
        } else if build > 0.95
            && money > SILO_PRICE * 2.0
            && self.sites_of(c, SiteKind::Silo) < 2
            // only the countries that really have the bomb build more
            && self.forces[c as usize].nuclear_power
        {
            let _ = self.build_site(pack, state, c, SiteKind::Silo, place);
        }
        // the last resort: nearly overrun, or answering a bomb. Even then
        // rarely, and the world sees at most one such launch in four years
        let chance = if self.nuked.contains(&c) {
            0.03
        } else if kept < 0.4 {
            0.008
        } else {
            0.0
        };
        if fire >= chance
            || self.weeks < self.ai_nuke_after
            || !self.forces[c as usize].nuclear_power
            || self.loaded_silos(c) == 0
        {
            return;
        }
        // aim at the most populous enemy region
        let enemies = self.enemies(c);
        let worth = province_worth(pack);
        let target = (0..state.owners.len() as u32)
            .filter(|&p| enemies.contains(&state.owner(p)))
            .max_by(|&a, &b| {
                worth[a as usize]
                    .people
                    .total_cmp(&worth[b as usize].people)
            });
        if let Some(t) = target {
            if self.strike(pack, state, c, t, tick).is_ok() {
                self.ai_nuke_after = self.weeks + 208.0;
            }
        }
    }
}

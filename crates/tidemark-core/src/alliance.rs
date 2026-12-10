//! Defensive alliances: whoever attacks one member fights them all.

use serde::{Deserialize, Serialize};

use crate::rules::{Event, PlayState};
use crate::state::{CountryId, MapState};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Alliance {
    pub name: String,
    pub members: Vec<CountryId>,
}

/// Share of an ally's strength that reaches the player's front.
const AID: f32 = 0.25;

type Start = (&'static str, &'static [&'static str]);

const IN_1914: &[Start] = &[
    ("Антанта", &["RUS", "FRA", "GBR", "SRB"]),
    ("Центральные державы", &["DEU", "AUH"]),
];

const IN_1936: &[Start] = &[
    ("Ось", &["DEU", "ITA", "JPN"]),
    ("Союзники", &["GBR", "FRA", "POL"]),
];

const IN_1989: &[Start] = &[
    (
        "НАТО",
        &[
            "USA", "CAN", "GBR", "FRA", "DEU", "ITA", "ESP", "PRT", "NLD", "BEL", "LUX", "DNK",
            "NOR", "ISL", "GRC", "TUR",
        ],
    ),
    (
        "Варшавский договор",
        &["RUS", "POL", "CZE", "HUN", "ROU", "BGR"],
    ),
];

const TODAY: &[Start] = &[
    (
        "НАТО",
        &[
            "USA", "CAN", "GBR", "FRA", "DEU", "ITA", "ESP", "PRT", "NLD", "BEL", "LUX", "DNK",
            "NOR", "ISL", "GRC", "TUR", "POL", "CZE", "SVK", "HUN", "ROU", "BGR", "EST", "LVA",
            "LTU", "SVN", "HRV", "ALB", "MNE", "MKD", "FIN", "SWE",
        ],
    ),
    ("ОДКБ", &["RUS", "BLR", "KAZ", "KGZ", "TJK"]),
];

impl PlayState {
    pub(crate) fn form_alliances(&mut self, state: &MapState) {
        let start = match self.start_year {
            0..=1925 => IN_1914,
            1926..=1950 => IN_1936,
            1951..=2005 => IN_1989,
            _ => TODAY,
        };
        self.alliances = start
            .iter()
            .map(|&(name, tags)| Alliance {
                name: name.into(),
                members: tags
                    .iter()
                    .filter_map(|t| state.country_by_tag(t))
                    .collect(),
            })
            .filter(|a| a.members.len() > 1)
            .collect();
    }

    pub fn alliance_of(&self, c: CountryId) -> Option<&Alliance> {
        self.alliances.iter().find(|a| a.members.contains(&c))
    }

    pub fn allied(&self, a: CountryId, b: CountryId) -> bool {
        a != b && self.alliance_of(a).is_some_and(|x| x.members.contains(&b))
    }

    /// The other members of the alliance of `c`.
    pub fn allies(&self, c: CountryId) -> Vec<CountryId> {
        self.alliance_of(c)
            .map(|a| a.members.iter().copied().filter(|&m| m != c).collect())
            .unwrap_or_default()
    }

    /// The player asks `other` for an alliance. It agrees if the player is
    /// worth having: not far weaker, or fighting the same enemy.
    pub fn offer_alliance(&mut self, other: CountryId) -> bool {
        let me = self.player;
        if me == other || self.at_war(me, other) || self.allied(me, other) {
            return false;
        }
        let common = self
            .enemies(me)
            .iter()
            .any(|e| self.enemies(other).contains(e));
        let worth = self.power_against(me, other) >= self.power_against(other, me) * 0.4;
        // nobody joins a country that is at war with their allies
        if !(common || worth) || self.allies(other).iter().any(|&a| self.at_war(me, a)) {
            return false;
        }
        let mine = self.alliances.iter().position(|a| a.members.contains(&me));
        let theirs = self
            .alliances
            .iter()
            .position(|a| a.members.contains(&other));
        match (mine, theirs) {
            // two blocs do not merge
            (Some(_), Some(_)) => return false,
            (Some(i), None) => self.alliances[i].members.push(other),
            (None, Some(i)) => self.alliances[i].members.push(me),
            (None, None) => self.alliances.push(Alliance {
                name: "Ваш союз".into(),
                members: vec![me, other],
            }),
        }
        // the new friends join the wars already being fought
        for enemy in self.enemies(me) {
            self.join_player(enemy);
        }
        for enemy in self.enemies(other) {
            if !self.allied(me, enemy) && self.open_war(me, enemy) {
                self.pending.push(Event::AllyJoined {
                    ally: me,
                    helping: other,
                    against: enemy,
                });
            }
        }
        true
    }

    /// The allies of the player march with them against `enemy`.
    pub(crate) fn join_player(&mut self, enemy: CountryId) {
        let me = self.player;
        for ally in self.allies(me) {
            if ally != enemy && !self.allied(ally, enemy) && self.open_war(ally, enemy) {
                self.pending.push(Event::AllyJoined {
                    ally,
                    helping: me,
                    against: enemy,
                });
            }
        }
    }

    /// Troops, planes and supplies the allies of `c` send to its fight with
    /// `foe`, as strength. It counts even for allies with no border there.
    pub(crate) fn aid(&self, c: CountryId, foe: CountryId) -> f32 {
        self.allies(c)
            .into_iter()
            .filter(|&a| self.at_war(a, foe))
            .map(|a| self.power_against(a, foe) * AID)
            .sum()
    }

    /// Take `c` out of its alliance.
    pub fn leave_alliance(&mut self, c: CountryId) {
        for a in &mut self.alliances {
            a.members.retain(|&m| m != c);
        }
        self.alliances.retain(|a| a.members.len() > 1);
    }

    /// The allies of `on` come to its defence against `by`.
    pub(crate) fn call_allies(&mut self, by: CountryId, on: CountryId) {
        for ally in self.allies(on) {
            if ally != by && !self.allied(ally, by) && self.open_war(by, ally) {
                self.pending.push(Event::AllyJoined {
                    ally,
                    helping: on,
                    against: by,
                });
            }
        }
    }
}

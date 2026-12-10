//! Built-in scenarios: a starting year, a goal and, for historical ones, who
//! owns what.
//!
//! Historical borders are **approximate**: whole modern countries are grouped
//! into the states of the era, so no third-party historical dataset (and its
//! licence) is needed.

use crate::pack::{WorldPack, NO_COUNTRY};
use crate::rules::Goal;
use crate::state::{CountryState, MapState};

/// A state of the era, built from modern countries.
pub struct Group {
    /// Existing tag to extend, or a new tag.
    pub tag: &'static str,
    pub name: &'static str,
    pub color: [u8; 3],
    /// Modern country tags it covers.
    pub members: &'static [&'static str],
}

pub struct Scenario {
    pub id: &'static str,
    pub name: &'static str,
    pub summary: &'static str,
    pub year: u32,
    pub goal: Goal,
    pub groups: &'static [Group],
}

const fn g(
    tag: &'static str,
    name: &'static str,
    color: [u8; 3],
    members: &'static [&'static str],
) -> Group {
    Group {
        tag,
        name,
        color,
        members,
    }
}

const RED: [u8; 3] = [0xB0, 0x55, 0x55];
const BLUE: [u8; 3] = [0x4C, 0x86, 0xB8];
const PINK: [u8; 3] = [0xB8, 0x6A, 0x86];
const GREY: [u8; 3] = [0x6E, 0x76, 0x82];
const GREEN: [u8; 3] = [0x52, 0x89, 0x6A];
const OCHRE: [u8; 3] = [0xA8, 0x8A, 0x50];
const VIOLET: [u8; 3] = [0x7D, 0x74, 0xA3];
const BROWN: [u8; 3] = [0x9C, 0x6E, 0x54];

const WORLD_1914: &[Group] = &[
    g(
        "RUS",
        "Российская империя",
        GREEN,
        &[
            "UKR", "BLR", "FIN", "POL", "EST", "LVA", "LTU", "MDA", "GEO", "ARM", "AZE", "KAZ",
            "UZB", "TKM", "KGZ", "TJK",
        ],
    ),
    g(
        "GBR",
        "Британская империя",
        PINK,
        &[
            "IND", "PAK", "BGD", "LKA", "MMR", "AUS", "NZL", "CAN", "EGY", "SDN", "SDS", "SSD",
            "ZAF", "BWA", "ZWE", "ZMB", "MWI", "KEN", "UGA", "NGA", "GHA", "SLE", "GMB", "MYS",
            "SGP", "JAM", "TTO", "GUY", "BLZ", "CYP", "PNG", "FJI", "IRL",
        ],
    ),
    g(
        "FRA",
        "Франция",
        BLUE,
        &[
            "DZA", "TUN", "MAR", "MRT", "SEN", "MLI", "NER", "TCD", "CAF", "COG", "GAB", "GIN",
            "CIV", "BFA", "BEN", "MDG", "VNM", "LAO", "KHM", "DJI",
        ],
    ),
    g(
        "DEU",
        "Германская империя",
        GREY,
        &["TZA", "NAM", "CMR", "TGO", "RWA", "BDI"],
    ),
    g(
        "AUH",
        "Австро-Венгрия",
        OCHRE,
        &["AUT", "HUN", "CZE", "SVK", "SVN", "HRV", "BIH"],
    ),
    g(
        "TUR",
        "Османская империя",
        BROWN,
        &["SYR", "IRQ", "LBN", "JOR", "ISR", "PSE", "PSX", "YEM"],
    ),
    g("JPN", "Японская империя", RED, &["KOR", "PRK", "TWN"]),
    g("ITA", "Королевство Италия", VIOLET, &["LBY", "ERI", "SOM"]),
    g("BEL", "Бельгия", OCHRE, &["COD"]),
    g("PRT", "Португалия", GREEN, &["AGO", "MOZ", "GNB", "TLS"]),
    g("NLD", "Нидерланды", BROWN, &["IDN", "SUR"]),
    g("SRB", "Сербия", VIOLET, &["MKD", "KOS", "XKX"]),
];

const WORLD_1936: &[Group] = &[
    g(
        "RUS",
        "СССР",
        RED,
        &[
            "UKR", "BLR", "GEO", "ARM", "AZE", "KAZ", "UZB", "TKM", "KGZ", "TJK",
        ],
    ),
    g(
        "GBR",
        "Британская империя",
        PINK,
        &[
            "IND", "PAK", "BGD", "LKA", "MMR", "AUS", "NZL", "CAN", "SDN", "SDS", "SSD", "ZAF",
            "BWA", "ZWE", "ZMB", "MWI", "KEN", "UGA", "TZA", "NGA", "GHA", "SLE", "GMB", "MYS",
            "SGP", "JAM", "TTO", "GUY", "BLZ", "CYP", "PNG", "FJI", "ISR", "PSE", "PSX", "JOR",
        ],
    ),
    g(
        "FRA",
        "Франция",
        BLUE,
        &[
            "DZA", "TUN", "MAR", "MRT", "SEN", "MLI", "NER", "TCD", "CAF", "COG", "GAB", "GIN",
            "CIV", "BFA", "BEN", "CMR", "TGO", "MDG", "VNM", "LAO", "KHM", "DJI", "SYR", "LBN",
        ],
    ),
    g("DEU", "Германия", GREY, &[]),
    g("ITA", "Италия", GREEN, &["LBY", "ERI", "SOM", "ETH", "ALB"]),
    g("JPN", "Японская империя", OCHRE, &["KOR", "PRK", "TWN"]),
    g("CZE", "Чехословакия", VIOLET, &["SVK"]),
    g(
        "YUG",
        "Югославия",
        BROWN,
        &["SRB", "HRV", "BIH", "SVN", "MNE", "MKD", "KOS", "XKX"],
    ),
    g("BEL", "Бельгия", OCHRE, &["COD", "RWA", "BDI"]),
    g("PRT", "Португалия", GREEN, &["AGO", "MOZ", "GNB", "TLS"]),
    g("NLD", "Нидерланды", BROWN, &["IDN", "SUR"]),
];

const WORLD_1989: &[Group] = &[
    g(
        "RUS",
        "СССР",
        RED,
        &[
            "UKR", "BLR", "EST", "LVA", "LTU", "MDA", "GEO", "ARM", "AZE", "KAZ", "UZB", "TKM",
            "KGZ", "TJK",
        ],
    ),
    g("CZE", "Чехословакия", VIOLET, &["SVK"]),
    g(
        "YUG",
        "Югославия",
        BROWN,
        &["SRB", "HRV", "BIH", "SVN", "MNE", "MKD", "KOS", "XKX"],
    ),
    g("ETH", "Эфиопия", GREEN, &["ERI"]),
    g("SDN", "Судан", OCHRE, &["SDS", "SSD"]),
];

pub const SCENARIOS: &[Scenario] = &[
    Scenario {
        id: "ww1",
        name: "1914 · Великая война",
        summary: "Империи делят мир. Получите 30% суши до 1925 года.",
        year: 1914,
        goal: Goal::Share {
            percent: 30,
            year: 1925,
        },
        groups: WORLD_1914,
    },
    Scenario {
        id: "ww2",
        name: "1936 · Перед бурей",
        summary: "Получите 35% суши до 1950 года.",
        year: 1936,
        goal: Goal::Share {
            percent: 35,
            year: 1950,
        },
        groups: WORLD_1936,
    },
    Scenario {
        id: "cold",
        name: "1989 · Конец холодной войны",
        summary: "Получите 40% суши до 2010 года.",
        year: 1989,
        goal: Goal::Share {
            percent: 40,
            year: 2010,
        },
        groups: WORLD_1989,
    },
    Scenario {
        id: "rise",
        name: "Сегодня · Подъём",
        summary: "Современный мир. Получите 25% суши до 2045 года.",
        year: 2026,
        goal: Goal::Share {
            percent: 25,
            year: 2045,
        },
        groups: &[],
    },
    Scenario {
        id: "last",
        name: "Сегодня · Последняя держава",
        summary: "Останьтесь единственной страной на карте.",
        year: 2026,
        goal: Goal::LastStanding,
        groups: &[],
    },
];

pub fn by_id(id: &str) -> Option<&'static Scenario> {
    SCENARIOS.iter().find(|s| s.id == id)
}

impl Scenario {
    /// The starting map. Tags missing from the data are ignored.
    pub fn build(&self, pack: &WorldPack) -> MapState {
        let mut state = MapState::from_pack(pack);
        let original = state.owners.clone();
        for group in self.groups {
            let id = match state.country_by_tag(group.tag) {
                Some(i) => i,
                None => {
                    state.countries.push(CountryState {
                        tag: group.tag.into(),
                        name: group.name.into(),
                        color: group.color,
                    });
                    (state.countries.len() - 1) as u16
                }
            };
            let c = &mut state.countries[id as usize];
            c.name = group.name.into();
            c.color = group.color;
            for (p, &o) in original.iter().enumerate() {
                if o != NO_COUNTRY
                    && pack
                        .countries
                        .get(o as usize)
                        .map(|d| group.members.contains(&d.tag.as_str()))
                        .unwrap_or(false)
                {
                    state.owners[p] = id;
                }
            }
        }
        state
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pack::tests::tiny_pack;

    #[test]
    fn no_country_belongs_to_two_groups() {
        for s in SCENARIOS {
            let mut seen = std::collections::HashSet::new();
            for g in s.groups {
                for m in g.members {
                    assert!(seen.insert(m), "{} lists {m} twice", s.id);
                }
            }
        }
    }

    #[test]
    fn grouping_moves_provinces() {
        let s = Scenario {
            id: "t",
            name: "t",
            summary: "t",
            year: 1,
            goal: Goal::Free,
            groups: &[Group {
                tag: "NEW",
                name: "Новая",
                color: [1, 1, 1],
                members: &["BBB"],
            }],
        };
        let st = s.build(&tiny_pack());
        assert_eq!(st.countries.len(), 3);
        assert_eq!(st.owners, vec![0, 2]);
    }
}

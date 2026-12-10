//! Save games (JSON). Saves store only differences from the pack's initial
//! state, keyed by stable province keys and country tags, so they survive
//! data updates that keep those keys.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::pack::{WorldPack, NO_COUNTRY};
use crate::rules::PlayState;
use crate::split::Cut;
use crate::state::{CountryState, MapState};

pub const SAVE_FORMAT: u32 = 1;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SaveGame {
    pub format: u32,
    /// Content id of the pack the save was made with (informational).
    pub pack_id: String,
    /// Unix seconds.
    pub saved_at: u64,
    /// "editor" or "play".
    pub mode: String,
    /// Name the player gave this save (empty for autosaves).
    #[serde(default)]
    pub title: String,
    /// Era label shown to the player (e.g. "Сегодня").
    pub era: String,
    /// Active country tag.
    pub active_country: Option<String>,
    /// Camera `[center_x, center_y, zoom]`.
    pub camera: [f32; 3],
    /// Province key -> owner tag ("" = unowned), only where it differs from the pack.
    pub owners: BTreeMap<String, String>,
    /// Country tag -> colour "#rrggbb", only where it differs from the pack.
    pub colors: BTreeMap<String, String>,
    /// Countries that are not in the pack (editor and scenarios), in order.
    #[serde(default)]
    pub new_countries: Vec<SavedCountry>,
    /// Country tag -> name, only where it differs from the pack.
    #[serde(default)]
    pub names: BTreeMap<String, String>,
    /// Province splits, replayed before owners are applied.
    #[serde(default)]
    pub cuts: Vec<Cut>,
    /// Running game, if one was started.
    #[serde(default)]
    pub play: Option<PlayState>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SavedCountry {
    pub tag: String,
    pub name: String,
    /// "#rrggbb"
    pub color: String,
}

#[derive(Debug)]
pub enum SaveError {
    Json(serde_json::Error),
    Format(u32),
}

impl std::fmt::Display for SaveError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SaveError::Json(e) => write!(f, "save is damaged: {e}"),
            SaveError::Format(v) => write!(f, "save format {v} is not supported"),
        }
    }
}

impl std::error::Error for SaveError {}

/// Result of applying a save: keys that no longer exist are reported.
#[derive(Debug, Default, PartialEq)]
pub struct ApplyReport {
    pub unknown_provinces: Vec<String>,
    pub unknown_countries: Vec<String>,
}

pub fn color_hex(c: [u8; 3]) -> String {
    format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2])
}

pub fn parse_hex(s: &str) -> Option<[u8; 3]> {
    let s = s.strip_prefix('#')?;
    if s.len() != 6 {
        return None;
    }
    let v = u32::from_str_radix(s, 16).ok()?;
    Some([(v >> 16) as u8, (v >> 8) as u8, v as u8])
}

impl SaveGame {
    /// Capture the difference between `state` and the pack.
    pub fn capture(pack: &WorldPack, pack_id: &str, state: &MapState) -> SaveGame {
        let mut owners = BTreeMap::new();
        for (i, p) in pack.provinces.iter().enumerate() {
            let o = state.owners[i];
            if o != p.country {
                let tag = if o == NO_COUNTRY {
                    String::new()
                } else {
                    state.countries[o as usize].tag.clone()
                };
                owners.insert(p.key.clone(), tag);
            }
        }
        let mut colors = BTreeMap::new();
        for (c, def) in state.countries.iter().zip(&pack.countries) {
            if c.color != def.color {
                colors.insert(c.tag.clone(), color_hex(c.color));
            }
        }
        let new_countries = state
            .countries
            .iter()
            .skip(pack.countries.len())
            .map(|c| SavedCountry {
                tag: c.tag.clone(),
                name: c.name.clone(),
                color: color_hex(c.color),
            })
            .collect();
        let names = state
            .countries
            .iter()
            .zip(&pack.countries)
            .filter(|(c, d)| c.name != d.name)
            .map(|(c, _)| (c.tag.clone(), c.name.clone()))
            .collect();
        SaveGame {
            format: SAVE_FORMAT,
            pack_id: pack_id.to_string(),
            saved_at: 0,
            mode: "editor".into(),
            title: String::new(),
            era: String::new(),
            active_country: None,
            camera: [0.0, 0.0, 1.0],
            owners,
            colors,
            new_countries,
            names,
            cuts: Vec::new(),
            play: None,
        }
    }

    /// Rebuild a state from the pack plus this save. The saved cuts must
    /// already be replayed onto `pack` (see [`crate::split::replay`]).
    pub fn restore(&self, pack: &WorldPack) -> (MapState, ApplyReport) {
        let mut state = MapState::from_pack(pack);
        let mut rep = ApplyReport::default();
        for c in &self.new_countries {
            state.countries.push(CountryState {
                tag: c.tag.clone(),
                name: c.name.clone(),
                color: parse_hex(&c.color).unwrap_or([128, 128, 128]),
            });
        }
        let key_index: std::collections::HashMap<&str, usize> = pack
            .provinces
            .iter()
            .enumerate()
            .map(|(i, p)| (p.key.as_str(), i))
            .collect();
        for (key, tag) in &self.owners {
            let Some(&pi) = key_index.get(key.as_str()) else {
                rep.unknown_provinces.push(key.clone());
                continue;
            };
            if tag.is_empty() {
                state.owners[pi] = NO_COUNTRY;
            } else if let Some(c) = state.country_by_tag(tag) {
                state.owners[pi] = c;
            } else {
                rep.unknown_countries.push(tag.clone());
            }
        }
        for (tag, name) in &self.names {
            if let Some(c) = state.country_by_tag(tag) {
                state.countries[c as usize].name = name.clone();
            }
        }
        for (tag, hex) in &self.colors {
            match (state.country_by_tag(tag), parse_hex(hex)) {
                (Some(c), Some(col)) => state.countries[c as usize].color = col,
                _ => rep.unknown_countries.push(tag.clone()),
            }
        }
        rep.unknown_countries.sort();
        rep.unknown_countries.dedup();
        (state, rep)
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).expect("save serializes")
    }

    pub fn from_json(s: &str) -> Result<SaveGame, SaveError> {
        let g: SaveGame = serde_json::from_str(s).map_err(SaveError::Json)?;
        if g.format != SAVE_FORMAT {
            return Err(SaveError::Format(g.format));
        }
        Ok(g)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pack::tests::tiny_pack;
    use crate::state::History;

    #[test]
    fn capture_restore_roundtrip() {
        let pack = tiny_pack();
        let mut s = MapState::from_pack(&pack);
        let mut h = History::default();
        let e = s.edit_set_owner(&[1], 0);
        h.commit(&mut s, e);
        s.countries[1].color = [10, 20, 30];
        let mut g = SaveGame::capture(&pack, "id", &s);
        g.active_country = Some("AAA".into());
        assert_eq!(g.owners.len(), 1);
        assert_eq!(g.owners["B-1"], "AAA");
        assert_eq!(g.colors["BBB"], "#0a141e");
        let json = g.to_json();
        let g2 = SaveGame::from_json(&json).unwrap();
        assert_eq!(g, g2);
        let (s2, rep) = g2.restore(&pack);
        assert_eq!(rep, ApplyReport::default());
        assert_eq!(s2, s);
    }

    #[test]
    fn unknown_keys_are_reported() {
        let pack = tiny_pack();
        let s = MapState::from_pack(&pack);
        let mut g = SaveGame::capture(&pack, "id", &s);
        g.owners.insert("ZZZ-9".into(), "AAA".into());
        g.owners.insert("A-1".into(), "QQQ".into());
        let (_, rep) = g.restore(&pack);
        assert_eq!(rep.unknown_provinces, vec!["ZZZ-9".to_string()]);
        assert_eq!(rep.unknown_countries, vec!["QQQ".to_string()]);
    }

    #[test]
    fn unowned_roundtrip() {
        let pack = tiny_pack();
        let mut s = MapState::from_pack(&pack);
        s.owners[0] = NO_COUNTRY;
        let g = SaveGame::capture(&pack, "id", &s);
        assert_eq!(g.owners["A-1"], "");
        assert_eq!(g.restore(&pack).0, s);
    }

    #[test]
    fn rejects_other_format() {
        let pack = tiny_pack();
        let s = MapState::from_pack(&pack);
        let mut g = SaveGame::capture(&pack, "id", &s);
        g.format = 99;
        assert!(matches!(
            SaveGame::from_json(&g.to_json()),
            Err(SaveError::Format(99))
        ));
        assert!(SaveGame::from_json("{").is_err());
    }

    #[test]
    fn hex() {
        assert_eq!(parse_hex("#3de0c5"), Some([0x3d, 0xe0, 0xc5]));
        assert_eq!(parse_hex("3de0c5"), None);
        assert_eq!(color_hex([0x3d, 0xe0, 0xc5]), "#3de0c5");
    }
}

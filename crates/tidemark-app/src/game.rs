//! Loaded world, the current session (map state + history + selection),
//! user settings and save slots.

use serde::{Deserialize, Serialize};
use tidemark_core::geom::P2;
use tidemark_core::index::HitIndex;
use tidemark_core::pack::{WorldPack, NO_COUNTRY};
use tidemark_core::save::SaveGame;
use tidemark_core::state::{Changed, CountryId, History, MapState};

use crate::platform;
use crate::strings::tr;

pub struct World {
    pub pack: WorldPack,
    pub pack_id: String,
    pub index: HitIndex,
}

impl World {
    pub fn load() -> Result<World, String> {
        let bytes = platform::load_asset("world.tmw")?;
        let pack_id = WorldPack::content_id(&bytes);
        let pack = WorldPack::from_bytes(&bytes).map_err(|e| e.to_string())?;
        let index = HitIndex::build(&pack);
        log::info!(
            "world: {} provinces, {} countries, pack {pack_id}",
            pack.provinces.len(),
            pack.countries.len()
        );
        Ok(World {
            pack,
            pack_id,
            index,
        })
    }

    pub fn hit(&self, p: P2) -> Option<u32> {
        self.index.hit(self.pack.detailed(), p)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Mode {
    Editor,
    Play,
}

impl Mode {
    pub fn slot(self) -> &'static str {
        match self {
            Mode::Editor => "editor.json",
            Mode::Play => "play.json",
        }
    }
    pub fn key(self) -> &'static str {
        match self {
            Mode::Editor => "editor",
            Mode::Play => "play",
        }
    }
    pub fn title(self) -> &'static str {
        match self {
            Mode::Editor => tr("mode.editor"),
            Mode::Play => tr("mode.play"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    Select,
    Paint,
}

pub struct Session {
    pub mode: Mode,
    pub state: MapState,
    pub history: History,
    pub active: Option<CountryId>,
    pub selected: Option<u32>,
    pub tool: Tool,
    pub dirty: bool,
    /// Current area per country (km²).
    pub country_area: Vec<f32>,
    /// Province count per country.
    pub country_provinces: Vec<u32>,
    /// Label anchor per country (None = owns nothing).
    pub country_label: Vec<Option<P2>>,
}

impl Session {
    pub fn new(world: &World, mode: Mode) -> Session {
        let state = MapState::from_pack(&world.pack);
        let mut s = Session {
            mode,
            state,
            history: History::default(),
            active: None,
            selected: None,
            tool: Tool::Select,
            dirty: false,
            country_area: Vec::new(),
            country_provinces: Vec::new(),
            country_label: Vec::new(),
        };
        s.recount(world);
        s
    }

    /// Recompute per-country aggregates after ownership changes.
    pub fn recount(&mut self, world: &World) {
        let n = self.state.countries.len();
        self.country_area = vec![0.0; n];
        self.country_provinces = vec![0; n];
        let mut biggest: Vec<(f32, Option<P2>)> = vec![(0.0, None); n];
        for (i, &o) in self.state.owners.iter().enumerate() {
            if o == NO_COUNTRY {
                continue;
            }
            let p = &world.pack.provinces[i];
            self.country_area[o as usize] += p.area_km2;
            self.country_provinces[o as usize] += 1;
            let b = &mut biggest[o as usize];
            if p.area_km2 > b.0 {
                *b = (p.area_km2, Some(p.label));
            }
        }
        self.country_label = (0..n)
            .map(|c| {
                if self.country_provinces[c] == 0 {
                    return None;
                }
                let lbl = world.pack.countries.get(c).map(|d| d.label);
                match lbl {
                    // keep the designed label point while the country still holds it
                    Some(l)
                        if world
                            .hit(l)
                            .map(|p| self.state.owners[p as usize] == c as u16)
                            .unwrap_or(false) =>
                    {
                        Some(l)
                    }
                    _ => biggest[c].1,
                }
            })
            .collect();
    }

    pub fn apply_changed(&mut self, world: &World, ch: &Changed) {
        if !ch.provinces.is_empty() || !ch.countries.is_empty() {
            self.dirty = true;
            self.recount(world);
        }
    }

    pub fn owner_of(&self, p: u32) -> CountryId {
        self.state.owner(p)
    }

    pub fn country_name(&self, c: CountryId) -> &str {
        self.state.country(c).map(|c| c.name.as_str()).unwrap_or("")
    }

    pub fn to_save(&self, world: &World, camera: [f32; 3], now: u64) -> SaveGame {
        let mut g = SaveGame::capture(&world.pack, &world.pack_id, &self.state);
        g.saved_at = now;
        g.mode = self.mode.key().into();
        g.era = tr("era.today").into();
        g.active_country = self
            .active
            .map(|c| self.state.countries[c as usize].tag.clone());
        g.camera = camera;
        g
    }

    pub fn from_save(world: &World, g: &SaveGame) -> Session {
        let mode = if g.mode == "play" {
            Mode::Play
        } else {
            Mode::Editor
        };
        let (state, rep) = g.restore(&world.pack);
        if !rep.unknown_provinces.is_empty() || !rep.unknown_countries.is_empty() {
            log::warn!(
                "save refers to {} unknown provinces and {} unknown countries",
                rep.unknown_provinces.len(),
                rep.unknown_countries.len()
            );
        }
        let mut s = Session::new(world, mode);
        s.state = state;
        s.active = g
            .active_country
            .as_deref()
            .and_then(|t| s.state.country_by_tag(t));
        s.recount(world);
        s
    }
}

pub fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub fn write_save(g: &SaveGame, mode: Mode) -> Result<(), String> {
    platform::write_atomic(&platform::user_file(mode.slot()), g.to_json().as_bytes())
        .map_err(|e| e.to_string())
}

pub fn read_save(mode: Mode) -> Option<Result<SaveGame, String>> {
    let s = std::fs::read_to_string(platform::user_file(mode.slot())).ok()?;
    Some(SaveGame::from_json(&s).map_err(|e| e.to_string()))
}

/// The most recently written save among both slots.
pub fn latest_save() -> Option<SaveGame> {
    [Mode::Editor, Mode::Play]
        .into_iter()
        .filter_map(|m| read_save(m).and_then(|r| r.ok()))
        .max_by_key(|g| g.saved_at)
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub show_labels: bool,
    pub show_province_borders: bool,
    pub hints_seen: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            show_labels: true,
            show_province_borders: true,
            hints_seen: false,
        }
    }
}

impl Settings {
    pub fn load() -> Settings {
        std::fs::read_to_string(platform::user_file("settings.json"))
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn store(&self) {
        let json = serde_json::to_string_pretty(self).expect("settings serialize");
        if let Err(e) =
            platform::write_atomic(&platform::user_file("settings.json"), json.as_bytes())
        {
            log::warn!("settings not saved: {e}");
        }
    }
}

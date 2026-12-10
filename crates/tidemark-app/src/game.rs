//! Loaded world, the current session (map state + history + selection),
//! user settings and save slots.

use serde::{Deserialize, Serialize};
use tidemark_core::geom::P2;
use tidemark_core::index::HitIndex;
use tidemark_core::military::{province_worth, Worth};
use tidemark_core::pack::{WorldPack, NO_COUNTRY};
use tidemark_core::rules::{Difficulty, Goal, PlayState};
use tidemark_core::save::SaveGame;
use tidemark_core::scenario::Scenario;
use tidemark_core::split::{self, Cut};
use tidemark_core::state::{Changed, CountryId, History, MapState};

use crate::platform;
use crate::strings::tr;

pub struct World {
    pub pack: WorldPack,
    pub pack_id: String,
    pub index: HitIndex,
    /// What each province holds: people, economy, resources.
    pub worth: Vec<Worth>,
    /// The pack as loaded, before any province was cut.
    pristine: WorldPack,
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
            pristine: pack.clone(),
            worth: province_worth(&pack),
            pack,
            pack_id,
            index,
        })
    }

    /// Drop all cuts, then replay the given ones. Returns true if the
    /// geometry differs from what it was before.
    pub fn restore(&mut self, cuts: &[Cut]) -> bool {
        let was_cut = self.pack.provinces.len() != self.pristine.provinces.len();
        if !was_cut && cuts.is_empty() {
            return false;
        }
        self.pack = self.pristine.clone();
        split::replay(&mut self.pack, cuts);
        self.reindex();
        true
    }

    /// Rebuild the tap index after the geometry changed.
    pub fn reindex(&mut self) {
        self.index = HitIndex::build(&self.pack);
        self.worth = province_worth(&self.pack);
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
    /// Editor: tap or drag to repaint whole provinces.
    Paint,
    /// Draw a line: the wave takes the strip (in the editor, for free).
    Wave,
}

pub struct Session {
    pub mode: Mode,
    pub state: MapState,
    pub history: History,
    pub active: Option<CountryId>,
    pub selected: Option<u32>,
    pub tool: Tool,
    pub dirty: bool,
    /// Province splits made so far.
    pub cuts: Vec<Cut>,
    /// The running game (play mode, once a country is chosen).
    pub play: Option<PlayState>,
    /// Game speed: 0 = paused.
    pub speed: u8,
    /// Stroke width preset: 0..=2.
    pub brush: u8,
    /// Era shown to the player.
    pub era: String,
    /// Goal and year for a game that has not started yet.
    pub goal: Goal,
    pub year: u32,
    pub difficulty: Difficulty,
    /// Current area per country (km²).
    pub country_area: Vec<f32>,
    /// Province count per country.
    pub country_provinces: Vec<u32>,
    /// Label anchor per country (None = owns nothing).
    pub country_label: Vec<Option<P2>>,
}

impl Session {
    /// A session on the untouched map. The world must not contain cuts.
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
            cuts: Vec::new(),
            play: None,
            speed: 1,
            brush: 1,
            era: tr("era.today").into(),
            goal: Goal::Free,
            year: 2026,
            difficulty: Difficulty::Normal,
            country_area: Vec::new(),
            country_provinces: Vec::new(),
            country_label: Vec::new(),
        };
        s.recount(world);
        s
    }

    pub fn scenario(world: &World, sc: &Scenario, difficulty: Difficulty) -> Session {
        let mut s = Session::new(world, Mode::Play);
        s.state = sc.build(&world.pack);
        s.era = sc.name.split(" · ").next().unwrap_or(sc.name).into();
        s.goal = sc.goal;
        s.year = sc.year;
        s.difficulty = difficulty;
        s.recount(world);
        s
    }

    /// Choose the player's country and start the clock.
    pub fn begin_play(&mut self, world: &World, country: CountryId) {
        self.active = Some(country);
        self.play = Some(PlayState::new(
            &world.pack,
            &self.state,
            country,
            self.difficulty,
            self.goal,
            self.year,
            now_secs(),
        ));
        // the first step is to pick an enemy
        self.tool = Tool::Select;
        self.speed = 1;
        self.dirty = true;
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
        g.era = self.era.clone();
        g.cuts = self.cuts.clone();
        g.play = self.play.clone();
        g.active_country = self
            .active
            .map(|c| self.state.countries[c as usize].tag.clone());
        g.camera = camera;
        g
    }

    /// Load a save, replaying its cuts onto the world.
    pub fn from_save(world: &mut World, g: &SaveGame) -> Session {
        let mode = if g.mode == "play" {
            Mode::Play
        } else {
            Mode::Editor
        };
        world.restore(&g.cuts);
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
        s.cuts = g.cuts.clone();
        s.play = g.play.clone();
        if !g.era.is_empty() {
            s.era = g.era.clone();
        }
        if let Some(p) = &s.play {
            s.goal = p.goal;
            s.year = p.start_year;
            s.difficulty = p.difficulty;
        }
        if let Some(p) = &mut s.play {
            p.ensure_forces(&world.pack, &s.state);
        }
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

/// Folder of the saves the player named.
const SAVE_DIR: &str = "saves";

/// One line of the load list.
#[derive(Clone, Debug)]
pub struct SaveEntry {
    /// Path relative to the user directory.
    pub file: String,
    pub game: SaveGame,
}

/// Every save on disk: autosaves and named ones, newest first.
pub fn list_saves() -> Vec<SaveEntry> {
    let mut files: Vec<String> = [Mode::Play, Mode::Editor]
        .into_iter()
        .map(|m| m.slot().to_string())
        .collect();
    if let Ok(dir) = std::fs::read_dir(platform::user_file(SAVE_DIR)) {
        files.extend(dir.filter_map(|e| {
            let name = e.ok()?.file_name().into_string().ok()?;
            name.ends_with(".json")
                .then(|| format!("{SAVE_DIR}/{name}"))
        }));
    }
    let mut out: Vec<SaveEntry> = files
        .into_iter()
        .filter_map(|file| {
            let s = std::fs::read_to_string(platform::user_file(&file)).ok()?;
            let game = SaveGame::from_json(&s).ok()?;
            Some(SaveEntry { file, game })
        })
        .collect();
    out.sort_by(|a, b| {
        b.game
            .saved_at
            .cmp(&a.game.saved_at)
            .then_with(|| b.file.cmp(&a.file))
    });
    out
}

/// Store a save under the player's name. The same name overwrites.
pub fn write_named(g: &SaveGame) -> Result<(), String> {
    let old = list_saves()
        .into_iter()
        .find(|e| e.file.starts_with(SAVE_DIR) && e.game.title == g.title);
    let file = match old {
        Some(e) => e.file,
        None => {
            let mut n = 0;
            loop {
                let file = format!("{SAVE_DIR}/{}-{n}.json", g.saved_at);
                if !platform::user_file(&file).exists() {
                    break file;
                }
                n += 1;
            }
        }
    };
    platform::write_atomic(&platform::user_file(&file), g.to_json().as_bytes())
        .map_err(|e| e.to_string())
}

pub fn delete_save(file: &str) -> Result<(), String> {
    std::fs::remove_file(platform::user_file(file)).map_err(|e| e.to_string())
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
    pub difficulty: Difficulty,
    pub sound: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            show_labels: true,
            show_province_borders: true,
            hints_seen: false,
            difficulty: Difficulty::Normal,
            sound: true,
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

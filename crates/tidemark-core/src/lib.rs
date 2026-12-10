//! Tidemark core: the platform-independent, deterministic part of the game.
//!
//! * [`pack`] — binary world pack (countries, provinces, triangulated geometry)
//! * [`index`] — spatial index for tapping provinces
//! * [`state`] — ownership state, undoable edits
//! * [`save`] — JSON save games
//! * [`split`] — cutting provinces along a stroke
//! * [`rules`] — play mode: power, attacks, AI, goals
//! * [`geom`], [`projection`] — geometry helpers and the map projection
//! * [`palette`] — the Midnight Atlas colours shared by data and app

pub mod alliance;
pub mod geom;
pub mod index;
pub mod military;
pub mod pack;
pub mod palette;
pub mod projection;
pub mod rules;
pub mod save;
pub mod scenario;
pub mod split;
pub mod state;
pub mod strategic;
pub mod tech;
mod war;
pub use war::{Front, Landing, LANDING_WEEKS};

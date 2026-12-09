//! Tidemark core: the platform-independent, deterministic part of the game.
//!
//! * [`pack`] — binary world pack (countries, provinces, triangulated geometry)
//! * [`index`] — spatial index for tapping provinces
//! * [`state`] — ownership state, undoable edits
//! * [`save`] — JSON save games
//! * [`geom`], [`projection`] — geometry helpers and the map projection
//! * [`palette`] — the Midnight Atlas colours shared by data and app

pub mod geom;
pub mod index;
pub mod pack;
pub mod palette;
pub mod projection;
pub mod save;
pub mod state;

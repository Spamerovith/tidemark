//! Mutable map state (who owns what) with undoable edits.

use crate::pack::{WorldPack, NO_COUNTRY};

/// Index into [`MapState::countries`]; [`NO_COUNTRY`] means unowned.
pub type CountryId = u16;

#[derive(Clone, Debug, PartialEq)]
pub struct CountryState {
    pub tag: String,
    pub name: String,
    pub color: [u8; 3],
}

#[derive(Clone, Debug, PartialEq)]
pub struct MapState {
    pub countries: Vec<CountryState>,
    /// Owner per province.
    pub owners: Vec<CountryId>,
}

/// A reversible change. Edits store both old and new values so that undo
/// never depends on recomputation.
#[derive(Clone, Debug, PartialEq)]
pub enum Edit {
    /// Change owners of provinces: `(province, from, to)`.
    SetOwners(Vec<(u32, CountryId, CountryId)>),
    /// Change a country's colour.
    SetColor {
        country: CountryId,
        from: [u8; 3],
        to: [u8; 3],
    },
}

impl Edit {
    pub fn inverse(&self) -> Edit {
        match self {
            Edit::SetOwners(v) => {
                Edit::SetOwners(v.iter().rev().map(|&(p, f, t)| (p, t, f)).collect())
            }
            Edit::SetColor { country, from, to } => Edit::SetColor {
                country: *country,
                from: *to,
                to: *from,
            },
        }
    }

    pub fn is_noop(&self) -> bool {
        match self {
            Edit::SetOwners(v) => v.iter().all(|&(_, f, t)| f == t),
            Edit::SetColor { from, to, .. } => from == to,
        }
    }
}

/// What changed after applying an edit (for incremental GPU updates).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Changed {
    pub provinces: Vec<u32>,
    pub countries: Vec<CountryId>,
}

impl MapState {
    pub fn from_pack(pack: &WorldPack) -> MapState {
        MapState {
            countries: pack
                .countries
                .iter()
                .map(|c| CountryState {
                    tag: c.tag.clone(),
                    name: c.name.clone(),
                    color: c.color,
                })
                .collect(),
            owners: pack.provinces.iter().map(|p| p.country).collect(),
        }
    }

    pub fn owner(&self, province: u32) -> CountryId {
        self.owners
            .get(province as usize)
            .copied()
            .unwrap_or(NO_COUNTRY)
    }

    pub fn country(&self, id: CountryId) -> Option<&CountryState> {
        self.countries.get(id as usize)
    }

    pub fn country_by_tag(&self, tag: &str) -> Option<CountryId> {
        self.countries
            .iter()
            .position(|c| c.tag == tag)
            .map(|i| i as CountryId)
    }

    /// Number of provinces owned by a country.
    pub fn province_count(&self, id: CountryId) -> usize {
        self.owners.iter().filter(|&&o| o == id).count()
    }

    /// Build an edit that assigns `provinces` to `to` (no-ops skipped).
    pub fn edit_set_owner(&self, provinces: &[u32], to: CountryId) -> Edit {
        Edit::SetOwners(
            provinces
                .iter()
                .filter_map(|&p| {
                    let f = self.owner(p);
                    (f != to).then_some((p, f, to))
                })
                .collect(),
        )
    }

    pub fn apply(&mut self, e: &Edit) -> Changed {
        let mut ch = Changed::default();
        match e {
            Edit::SetOwners(v) => {
                for &(p, f, t) in v {
                    let slot = &mut self.owners[p as usize];
                    debug_assert_eq!(*slot, f, "edit applied to a different state");
                    *slot = t;
                    ch.provinces.push(p);
                }
            }
            Edit::SetColor { country, to, .. } => {
                self.countries[*country as usize].color = *to;
                ch.countries.push(*country);
            }
        }
        ch
    }
}

/// Undo/redo stack around a [`MapState`].
#[derive(Clone, Debug)]
pub struct History {
    undo: Vec<Edit>,
    redo: Vec<Edit>,
    limit: usize,
}

impl Default for History {
    fn default() -> Self {
        History {
            undo: Vec::new(),
            redo: Vec::new(),
            limit: 256,
        }
    }
}

impl History {
    pub fn with_limit(limit: usize) -> History {
        History {
            limit: limit.max(1),
            ..Default::default()
        }
    }

    /// Apply a new edit and record it. Clears the redo stack.
    pub fn commit(&mut self, state: &mut MapState, e: Edit) -> Changed {
        if e.is_noop() {
            return Changed::default();
        }
        let ch = state.apply(&e);
        self.undo.push(e);
        if self.undo.len() > self.limit {
            self.undo.remove(0);
        }
        self.redo.clear();
        ch
    }

    pub fn undo(&mut self, state: &mut MapState) -> Option<Changed> {
        let e = self.undo.pop()?;
        let ch = state.apply(&e.inverse());
        self.redo.push(e);
        Some(ch)
    }

    pub fn redo(&mut self, state: &mut MapState) -> Option<Changed> {
        let e = self.redo.pop()?;
        let ch = state.apply(&e);
        self.undo.push(e);
        Some(ch)
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    pub fn clear(&mut self) {
        self.undo.clear();
        self.redo.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pack::tests::tiny_pack;
    use proptest::prelude::*;

    #[test]
    fn paint_undo_redo() {
        let pack = tiny_pack();
        let mut s = MapState::from_pack(&pack);
        let mut h = History::default();
        let initial = s.clone();
        let e = s.edit_set_owner(&[0, 1], 1);
        assert_eq!(e, Edit::SetOwners(vec![(0, 0, 1)]));
        let ch = h.commit(&mut s, e);
        assert_eq!(ch.provinces, vec![0]);
        assert_eq!(s.owners, vec![1, 1]);
        assert_eq!(s.province_count(1), 2);
        h.undo(&mut s).unwrap();
        assert_eq!(s, initial);
        h.redo(&mut s).unwrap();
        assert_eq!(s.owners, vec![1, 1]);
        assert!(h.redo(&mut s).is_none());
    }

    #[test]
    fn noop_is_not_recorded() {
        let pack = tiny_pack();
        let mut s = MapState::from_pack(&pack);
        let mut h = History::default();
        let e = s.edit_set_owner(&[0], 0);
        h.commit(&mut s, e);
        assert!(!h.can_undo());
    }

    proptest! {
        /// Any sequence of edits followed by the same number of undos
        /// restores the initial state; redoing everything reaches the final one.
        #[test]
        fn undo_restores(ops in prop::collection::vec((0u32..2, 0u16..3), 1..40)) {
            let pack = tiny_pack();
            let mut s = MapState::from_pack(&pack);
            let initial = s.clone();
            let mut h = History::with_limit(1000);
            for (p, c) in &ops {
                let to = if *c == 2 { NO_COUNTRY } else { *c };
                let e = s.edit_set_owner(&[*p], to);
                h.commit(&mut s, e);
            }
            let fin = s.clone();
            while h.undo(&mut s).is_some() {}
            prop_assert_eq!(&s, &initial);
            while h.redo(&mut s).is_some() {}
            prop_assert_eq!(&s, &fin);
        }
    }
}

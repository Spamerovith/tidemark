//! Shared-border topology.
//!
//! Province rings from the source share vertices along common borders. We cut
//! every ring at *junctions* (points where the set of neighbouring points
//! changes between rings) into arcs, and deduplicate arcs so that a border
//! between two provinces exists exactly once. Simplifying arcs instead of
//! rings keeps neighbouring provinces watertight (no gaps, no overlaps).

use std::collections::HashMap;

/// Ring as a cyclic list of point ids (no repeated closing point).
#[derive(Clone, Debug)]
pub struct SrcRing {
    pub owner: u32,
    pub pts: Vec<u32>,
}

#[derive(Clone, Debug)]
pub struct Arc {
    /// Point ids, junction to junction inclusive. Closed arcs start and end
    /// at the same point.
    pub pts: Vec<u32>,
    /// Rings using this arc: `(ring, reversed)`.
    pub users: Vec<(u32, bool)>,
}

impl Arc {
    pub fn is_closed(&self) -> bool {
        self.pts.first() == self.pts.last()
    }
}

#[derive(Debug, Default)]
pub struct Topology {
    pub arcs: Vec<Arc>,
    /// Per ring: its arcs in order with orientation (`true` = reversed).
    pub ring_arcs: Vec<Vec<(u32, bool)>>,
}

/// Remove consecutive duplicate points and a repeated closing point.
pub fn clean_ring(pts: &mut Vec<u32>) {
    pts.dedup();
    while pts.len() > 1 && pts.first() == pts.last() {
        pts.pop();
    }
}

pub fn build(rings: &[SrcRing], n_points: usize) -> Topology {
    // 1. junctions
    const UNSEEN: (u32, u32) = (u32::MAX, u32::MAX);
    let mut nb: Vec<(u32, u32)> = vec![UNSEEN; n_points];
    let mut junction = vec![false; n_points];
    for r in rings {
        let n = r.pts.len();
        for i in 0..n {
            let p = r.pts[i] as usize;
            let a = r.pts[(i + n - 1) % n];
            let b = r.pts[(i + 1) % n];
            let pair = if a < b { (a, b) } else { (b, a) };
            if nb[p] == UNSEEN {
                nb[p] = pair;
            } else if nb[p] != pair {
                junction[p] = true;
            }
        }
    }
    // A point visited twice by the same ring is also a junction.
    let mut seen_in: Vec<u32> = vec![u32::MAX; n_points];
    for (ri, r) in rings.iter().enumerate() {
        for &p in &r.pts {
            if seen_in[p as usize] == ri as u32 {
                junction[p as usize] = true;
            }
            seen_in[p as usize] = ri as u32;
        }
    }
    // Rings without junctions get their smallest point id as one, so that
    // two identical junction-less rings (an enclave and its hole) agree.
    for r in rings {
        if !r.pts.iter().any(|&p| junction[p as usize]) {
            if let Some(&m) = r.pts.iter().min() {
                junction[m as usize] = true;
            }
        }
    }

    // 2. cut into arcs and deduplicate
    let mut topo = Topology::default();
    let mut lookup: HashMap<Vec<u32>, u32> = HashMap::new();
    for (ri, r) in rings.iter().enumerate() {
        let n = r.pts.len();
        let first = r
            .pts
            .iter()
            .position(|&p| junction[p as usize])
            .expect("ring has a junction");
        let mut list = Vec::new();
        let mut cur = vec![r.pts[first]];
        for k in 1..=n {
            let p = r.pts[(first + k) % n];
            cur.push(p);
            if junction[p as usize] {
                let arc = std::mem::replace(&mut cur, vec![p]);
                let (canon, rev) = canonical(&arc);
                let id = *lookup.entry(canon.clone()).or_insert_with(|| {
                    topo.arcs.push(Arc {
                        pts: canon,
                        users: Vec::new(),
                    });
                    (topo.arcs.len() - 1) as u32
                });
                topo.arcs[id as usize].users.push((ri as u32, rev));
                list.push((id, rev));
            }
        }
        topo.ring_arcs.push(list);
    }
    topo
}

/// Canonical orientation of an arc so that both traversal directions map to
/// the same key. Returns the canonical sequence and whether `arc` is reversed
/// relative to it.
fn canonical(arc: &[u32]) -> (Vec<u32>, bool) {
    let n = arc.len();
    let fwd_first = if arc[0] != arc[n - 1] {
        arc[0] < arc[n - 1]
    } else {
        // closed arc: compare second and second-to-last point
        n < 3 || arc[1] <= arc[n - 2]
    };
    if fwd_first {
        (arc.to_vec(), false)
    } else {
        let mut r = arc.to_vec();
        r.reverse();
        (r, true)
    }
}

/// Expand a ring back into points from its arcs (used by tests and checks).
pub fn ring_points(topo: &Topology, ring: usize, arc_pts: &[Vec<u32>]) -> Vec<u32> {
    let mut out: Vec<u32> = Vec::new();
    for &(a, rev) in &topo.ring_arcs[ring] {
        let pts = &arc_pts[a as usize];
        let it: Box<dyn Iterator<Item = &u32>> = if rev {
            Box::new(pts.iter().rev())
        } else {
            Box::new(pts.iter())
        };
        for &p in it {
            if out.last() != Some(&p) {
                out.push(p);
            }
        }
    }
    clean_ring(&mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    /// Rotate a ring so that comparisons ignore the starting point.
    fn norm(mut v: Vec<u32>) -> Vec<u32> {
        let m = v
            .iter()
            .enumerate()
            .min_by_key(|(_, p)| **p)
            .map(|(i, _)| i)
            .unwrap_or(0);
        v.rotate_left(m);
        v
    }

    /// Grid of `w x h` unit cells; each cell is a square ring with points on
    /// the shared grid lattice, subdivided `k` times per edge.
    fn grid(w: usize, h: usize, k: usize) -> (Vec<SrcRing>, usize) {
        let gw = w * k + 1;
        let id = |x: usize, y: usize| (y * gw + x) as u32;
        let mut rings = Vec::new();
        for cy in 0..h {
            for cx in 0..w {
                let (x0, y0) = (cx * k, cy * k);
                let mut pts = Vec::new();
                for i in 0..k {
                    pts.push(id(x0 + i, y0));
                }
                for i in 0..k {
                    pts.push(id(x0 + k, y0 + i));
                }
                for i in 0..k {
                    pts.push(id(x0 + k - i, y0 + k));
                }
                for i in 0..k {
                    pts.push(id(x0, y0 + k - i));
                }
                rings.push(SrcRing {
                    owner: (cy * w + cx) as u32,
                    pts,
                });
            }
        }
        (rings, gw * (h * k + 1))
    }

    #[test]
    fn two_squares_share_one_arc() {
        let (rings, n) = grid(2, 1, 3);
        let t = build(&rings, n);
        let shared: Vec<_> = t.arcs.iter().filter(|a| a.users.len() == 2).collect();
        assert_eq!(shared.len(), 1);
        assert_eq!(shared[0].pts.len(), 4);
        // users traverse it in opposite directions
        assert_ne!(shared[0].users[0].1, shared[0].users[1].1);
        let arc_pts: Vec<Vec<u32>> = t.arcs.iter().map(|a| a.pts.clone()).collect();
        for (i, r) in rings.iter().enumerate() {
            assert_eq!(norm(ring_points(&t, i, &arc_pts)), norm(r.pts.clone()));
        }
    }

    #[test]
    fn enclave_shares_whole_ring() {
        // outer square 0..4 with a hole that equals the enclave ring
        let outer = SrcRing {
            owner: 0,
            pts: vec![0, 1, 2, 3],
        };
        let hole = SrcRing {
            owner: 0,
            pts: vec![7, 6, 5, 4],
        };
        let encl = SrcRing {
            owner: 1,
            pts: vec![4, 5, 6, 7],
        };
        let t = build(&[outer, hole, encl], 8);
        assert_eq!(t.arcs.len(), 2);
        let a = &t.arcs[t.ring_arcs[1][0].0 as usize];
        assert_eq!(a.users.len(), 2);
        assert!(a.is_closed());
    }

    proptest! {
        /// Every interior grid edge ends up in exactly one arc with two users
        /// and rings reconstruct exactly from arcs.
        #[test]
        fn grid_topology(w in 1usize..5, h in 1usize..5, k in 1usize..4) {
            let (rings, n) = grid(w, h, k);
            let t = build(&rings, n);
            let arc_pts: Vec<Vec<u32>> = t.arcs.iter().map(|a| a.pts.clone()).collect();
            for (i, r) in rings.iter().enumerate() {
                prop_assert_eq!(norm(ring_points(&t, i, &arc_pts)), norm(r.pts.clone()));
            }
            let shared_edges: usize = t.arcs.iter().filter(|a| a.users.len() == 2).map(|a| a.pts.len() - 1).sum();
            let interior = (w - 1) * h * k + (h - 1) * w * k;
            prop_assert_eq!(shared_edges, interior);
            for a in &t.arcs {
                prop_assert!(a.users.len() <= 2);
            }
        }
    }
}

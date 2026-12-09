//! Build one level of detail: simplify arcs, assemble merged province
//! polygons from arcs, triangulate them, and emit border polylines.

use std::collections::HashMap;

use tidemark_core::geom::{ring_crossings, seg_dist2, signed_area, simplify_dp, Bbox, P2};
use tidemark_core::pack::{BorderArc, Lod, RingRef, NO_PROVINCE};

use crate::topology::{clean_ring, Topology};

/// Simplify one arc. Endpoints are always kept; an open arc with interior
/// points keeps its farthest interior point and a closed arc keeps three
/// anchors, so that no ring can collapse to a line.
pub fn simplify_arc(ids: &[u32], pts: &[[f64; 2]], tol: f64) -> Vec<u32> {
    let n = ids.len();
    if n <= 3 {
        return ids.to_vec();
    }
    let closed = ids[0] == ids[n - 1];
    let anchors: Vec<usize> = if closed {
        if n <= 4 {
            return ids.to_vec();
        }
        vec![0, (n - 1) / 3, 2 * (n - 1) / 3, n - 1]
    } else {
        let (a, b) = (pts[ids[0] as usize], pts[ids[n - 1] as usize]);
        let far = (1..n - 1)
            .max_by(|&i, &j| {
                seg_dist2(pts[ids[i] as usize], a, b).total_cmp(&seg_dist2(
                    pts[ids[j] as usize],
                    a,
                    b,
                ))
            })
            .unwrap();
        vec![0, far, n - 1]
    };
    let mut out = vec![ids[0]];
    for w in anchors.windows(2) {
        let seg: Vec<[f64; 2]> = ids[w[0]..=w[1]].iter().map(|&i| pts[i as usize]).collect();
        let kept = simplify_dp(&seg, tol);
        // map kept coordinates back to ids (DP returns a subsequence)
        let mut k = 0;
        for (off, &id) in ids[w[0]..=w[1]].iter().enumerate() {
            if k < kept.len() && pts[id as usize] == kept[k] {
                if off > 0 {
                    out.push(id);
                }
                k += 1;
            }
        }
    }
    out
}

pub struct LodInput<'a> {
    pub topo: &'a Topology,
    /// Projected coordinates per point id.
    pub pts: &'a [[f64; 2]],
    /// Group (final province) per source ring.
    pub ring_group: &'a [u32],
    pub n_groups: usize,
    /// Arcs to omit from borders (antimeridian cuts, polar edges).
    pub hidden_arc: &'a [bool],
}

pub struct LodParams {
    pub tolerance: f64,
    /// Rings smaller than this (map units²) are dropped, except each
    /// province's largest outer ring when `keep_largest` is set.
    pub min_ring_area: f64,
    pub keep_largest: bool,
}

#[derive(Default, Debug)]
pub struct LodStats {
    pub dropped_rings: usize,
    pub broken_chains: usize,
    pub earcut_failures: usize,
    pub empty_provinces: usize,
}

pub fn build_lod(inp: &LodInput, prm: &LodParams) -> (Lod, LodStats) {
    let topo = inp.topo;
    let mut stats = LodStats::default();
    let arc_s: Vec<Vec<u32>> = topo
        .arcs
        .iter()
        .map(|a| simplify_arc(&a.pts, inp.pts, prm.tolerance))
        .collect();

    // directed arc uses per group
    let mut group_uses: Vec<Vec<(u32, bool)>> = vec![Vec::new(); inp.n_groups];
    for (ai, arc) in topo.arcs.iter().enumerate() {
        // cancel pairs of opposite uses inside the same group
        let mut per_group: HashMap<u32, (i32, i32)> = HashMap::new();
        for &(r, rev) in &arc.users {
            let g = inp.ring_group[r as usize];
            let e = per_group.entry(g).or_default();
            if rev {
                e.1 += 1
            } else {
                e.0 += 1
            }
        }
        let mut gs: Vec<_> = per_group.into_iter().collect();
        gs.sort_by_key(|x| x.0);
        for (g, (f, r)) in gs {
            let net = f - r;
            for _ in 0..net.max(0) {
                group_uses[g as usize].push((ai as u32, false));
            }
            for _ in 0..(-net).max(0) {
                group_uses[g as usize].push((ai as u32, true));
            }
        }
    }

    let mut lod = Lod {
        tolerance: prm.tolerance as f32,
        ..Default::default()
    };
    for (g, uses) in group_uses.iter().enumerate() {
        let rings = chain(uses, &arc_s, &mut stats);
        let polys = to_polygons(rings, inp.pts, prm, &mut stats);
        let first_ring = lod.rings.len() as u32;
        for poly in &polys {
            emit_polygon(&mut lod, poly, inp.pts, g as u32, &mut stats);
        }
        let n = lod.rings.len() as u32 - first_ring;
        if n == 0 {
            stats.empty_provinces += 1;
        }
        lod.prov_rings.push([first_ring, n]);
    }

    // borders
    for (ai, arc) in topo.arcs.iter().enumerate() {
        if inp.hidden_arc[ai] {
            continue;
        }
        let mut groups: Vec<u32> = arc
            .users
            .iter()
            .map(|&(r, _)| inp.ring_group[r as usize])
            .collect();
        groups.sort_unstable();
        groups.dedup();
        let (a, b) = match groups.as_slice() {
            [a] if arc.users.len() == 1 => (*a, NO_PROVINCE),
            [_] => continue, // internal to a merged province
            [a, b, ..] => (*a, *b),
            [] => continue,
        };
        let pts = &arc_s[ai];
        if pts.len() < 2 {
            continue;
        }
        let start = lod.border_pts.len() as u32;
        lod.border_pts
            .extend(pts.iter().map(|&i| to_p2(inp.pts[i as usize])));
        lod.borders.push(BorderArc {
            start,
            len: pts.len() as u32,
            a,
            b,
        });
    }
    (lod, stats)
}

fn to_p2(p: [f64; 2]) -> P2 {
    [p[0] as f32, p[1] as f32]
}

/// Chain directed arcs into closed rings of point ids.
fn chain(uses: &[(u32, bool)], arc_s: &[Vec<u32>], stats: &mut LodStats) -> Vec<Vec<u32>> {
    let ends = |&(a, rev): &(u32, bool)| {
        let p = &arc_s[a as usize];
        if rev {
            (p[p.len() - 1], p[0])
        } else {
            (p[0], p[p.len() - 1])
        }
    };
    let mut by_start: HashMap<u32, Vec<usize>> = HashMap::new();
    for (i, u) in uses.iter().enumerate() {
        by_start.entry(ends(u).0).or_default().push(i);
    }
    for v in by_start.values_mut() {
        v.reverse(); // pop() takes the earliest
    }
    let mut used = vec![false; uses.len()];
    let mut rings = Vec::new();
    for start in 0..uses.len() {
        if used[start] {
            continue;
        }
        let origin = ends(&uses[start]).0;
        let mut cur = start;
        let mut ring: Vec<u32> = Vec::new();
        let mut ok = false;
        loop {
            used[cur] = true;
            if let Some(v) = by_start.get_mut(&ends(&uses[cur]).0) {
                v.retain(|&x| x != cur);
            }
            let (a, rev) = uses[cur];
            let p = &arc_s[a as usize];
            if rev {
                ring.extend(p.iter().rev().copied());
            } else {
                ring.extend(p.iter().copied());
            }
            let end = ends(&uses[cur]).1;
            if end == origin {
                ok = true;
                break;
            }
            match by_start.get_mut(&end).and_then(|v| v.pop()) {
                Some(nx) => cur = nx,
                None => break,
            }
        }
        if !ok {
            stats.broken_chains += 1;
            continue;
        }
        clean_ring(&mut ring);
        if ring.len() >= 3 {
            rings.push(ring);
        }
    }
    rings
}

struct Poly {
    outer: Vec<u32>,
    holes: Vec<Vec<u32>>,
}

fn ring_f32(r: &[u32], pts: &[[f64; 2]]) -> Vec<P2> {
    r.iter().map(|&i| to_p2(pts[i as usize])).collect()
}

/// Classify rings by orientation (positive area = outer) and attach holes.
fn to_polygons(
    rings: Vec<Vec<u32>>,
    pts: &[[f64; 2]],
    prm: &LodParams,
    stats: &mut LodStats,
) -> Vec<Poly> {
    let mut outers: Vec<(Vec<u32>, f64, Bbox, Vec<P2>)> = Vec::new();
    let mut holes: Vec<(Vec<u32>, f64)> = Vec::new();
    for r in rings {
        let f = ring_f32(&r, pts);
        let a = signed_area(&f);
        if a > 0.0 {
            let b = Bbox::from_points(&f);
            outers.push((r, a, b, f));
        } else {
            holes.push((r, -a));
        }
    }
    let largest = outers
        .iter()
        .enumerate()
        .max_by(|a, b| a.1 .1.total_cmp(&b.1 .1))
        .map(|x| x.0);
    let keep: Vec<bool> = outers
        .iter()
        .enumerate()
        .map(|(i, o)| o.1 >= prm.min_ring_area || (prm.keep_largest && Some(i) == largest))
        .collect();
    stats.dropped_rings += keep.iter().filter(|k| !**k).count();
    let mut polys: Vec<Poly> = outers
        .iter()
        .map(|o| Poly {
            outer: o.0.clone(),
            holes: Vec::new(),
        })
        .collect();
    for (h, area) in holes {
        if area < prm.min_ring_area {
            stats.dropped_rings += 1;
            continue;
        }
        let hf = ring_f32(&h, pts);
        let hb = Bbox::from_points(&hf);
        // probe: midpoint of the first edge, nudged into the hole
        let probe = hole_probe(&hf);
        let owner = outers
            .iter()
            .enumerate()
            .filter(|(_, o)| {
                o.2.contains(hb.min) && o.2.contains(hb.max) && ring_crossings(&o.3, probe)
            })
            .min_by(|a, b| a.1 .1.total_cmp(&b.1 .1))
            .map(|x| x.0);
        match owner {
            Some(o) => polys[o].holes.push(h),
            None => stats.dropped_rings += 1,
        }
    }
    polys
        .into_iter()
        .zip(keep)
        .filter(|(_, k)| *k)
        .map(|(p, _)| p)
        .collect()
}

fn hole_probe(h: &[P2]) -> P2 {
    // centroid of the first triangle-ish fan point that lies inside the hole
    let n = h.len();
    for i in 0..n {
        let a = h[i];
        let b = h[(i + 1) % n];
        let c = h[(i + 2) % n];
        let m = [(a[0] + b[0] + c[0]) / 3.0, (a[1] + b[1] + c[1]) / 3.0];
        if ring_crossings(h, m) {
            return m;
        }
    }
    h[0]
}

fn emit_polygon(lod: &mut Lod, poly: &Poly, pts: &[[f64; 2]], prov: u32, stats: &mut LodStats) {
    let base = lod.verts.len() as u32;
    let mut flat: Vec<f64> = Vec::new();
    let mut hole_idx: Vec<usize> = Vec::new();
    let push_ring = |lod: &mut Lod, r: &[u32], flat: &mut Vec<f64>| {
        let start = lod.verts.len() as u32;
        for &i in r {
            let p = pts[i as usize];
            flat.push(p[0]);
            flat.push(p[1]);
            lod.verts.push(to_p2(p));
            lod.vert_prov.push(prov);
        }
        lod.rings.push(RingRef {
            start,
            len: r.len() as u32,
            province: prov,
        });
    };
    push_ring(lod, &poly.outer, &mut flat);
    for h in &poly.holes {
        hole_idx.push(flat.len() / 2);
        push_ring(lod, h, &mut flat);
    }
    match earcutr::earcut(&flat, &hole_idx, 2) {
        Ok(tris) if !tris.is_empty() => lod
            .indices
            .extend(tris.into_iter().map(|i| base + i as u32)),
        _ => stats.earcut_failures += 1,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::topology::{build, SrcRing};

    #[test]
    fn closed_arc_keeps_triangle() {
        let pts: Vec<[f64; 2]> = (0..40)
            .map(|i| {
                let t = i as f64 / 40.0 * std::f64::consts::TAU;
                [t.cos(), t.sin()]
            })
            .collect();
        let mut ids: Vec<u32> = (0..40).collect();
        ids.push(0);
        let s = simplify_arc(&ids, &pts, 100.0);
        assert_eq!(s.first(), s.last());
        assert!(s.len() >= 4, "{s:?}");
    }

    #[test]
    fn merged_squares_become_one_ring_and_borders_skip_interior() {
        // 2x1 squares, points: 0(0,0) 1(1,0) 2(2,0) 3(2,1) 4(1,1) 5(0,1)
        // map space is y-down: these rings are clockwise on screen => positive area
        let pts = vec![
            [0.0, 0.0],
            [1.0, 0.0],
            [2.0, 0.0],
            [2.0, 1.0],
            [1.0, 1.0],
            [0.0, 1.0],
        ];
        let rings = vec![
            SrcRing {
                owner: 0,
                pts: vec![0, 1, 4, 5],
            },
            SrcRing {
                owner: 1,
                pts: vec![1, 2, 3, 4],
            },
        ];
        let topo = build(&rings, pts.len());
        let hidden = vec![false; topo.arcs.len()];
        let prm = LodParams {
            tolerance: 0.0,
            min_ring_area: 0.0,
            keep_largest: true,
        };
        // merged into a single group
        let (lod, st) = build_lod(
            &LodInput {
                topo: &topo,
                pts: &pts,
                ring_group: &[0, 0],
                n_groups: 1,
                hidden_arc: &hidden,
            },
            &prm,
        );
        assert_eq!(st.broken_chains, 0);
        assert_eq!(lod.rings.len(), 1);
        assert_eq!(lod.rings[0].len, 6);
        assert_eq!(lod.indices.len(), 3 * 4);
        assert!(lod.borders.iter().all(|b| b.b == NO_PROVINCE));
        // separate groups: one interior border
        let (lod, _) = build_lod(
            &LodInput {
                topo: &topo,
                pts: &pts,
                ring_group: &[0, 1],
                n_groups: 2,
                hidden_arc: &hidden,
            },
            &prm,
        );
        assert_eq!(lod.rings.len(), 2);
        assert_eq!(lod.borders.iter().filter(|b| b.b != NO_PROVINCE).count(), 1);
        // triangulated area equals polygon area
        let tri_area: f64 = lod
            .indices
            .chunks(3)
            .map(|t| {
                signed_area(&[
                    lod.verts[t[0] as usize],
                    lod.verts[t[1] as usize],
                    lod.verts[t[2] as usize],
                ])
                .abs()
            })
            .sum();
        assert!((tri_area - 2.0).abs() < 1e-6);
    }
}

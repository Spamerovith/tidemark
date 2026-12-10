//! Cutting provinces along a stroke.
//!
//! A stroke (polyline + width) is turned into a strip polygon. Provinces that
//! the strip covers only partly are split in two: the original keeps what is
//! outside the strip and a new province gets the covered part. Geometry,
//! border lines and areas are updated in every level of detail.
//!
//! The operation is deterministic, so a save only needs the list of [`Cut`]s:
//! replaying them on the pristine pack recreates the same provinces.

use i_overlay::core::fill_rule::FillRule;
use i_overlay::core::overlay_rule::OverlayRule;
use i_overlay::float::single::SingleFloatOverlay;
use serde::{Deserialize, Serialize};

use crate::geom::{ring_crossings, signed_area, Bbox, P2};
use crate::index::wrap_x;
use crate::pack::{BorderArc, Lod, ProvinceDef, RingRef, WorldPack, NO_PROVINCE};

type Pt = [f64; 2];
type Contour = Vec<Pt>;
type Shapes = Vec<Vec<Contour>>;

/// A thick polyline in map units.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Stroke {
    pub points: Vec<P2>,
    pub width: f32,
    /// Also take everything the line encloses (closed from its end back to
    /// its start), not only the strip along it.
    #[serde(default)]
    pub fill: bool,
}

/// One replayable split operation.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Cut {
    pub stroke: Stroke,
    /// Keys of the provinces that were split, in order.
    pub provinces: Vec<String>,
}

/// How a stroke covers one province.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cover {
    pub province: u32,
    /// Share of the province inside the strip, 0..1.
    pub fraction: f32,
    /// Covered area, km².
    pub area_km2: f32,
    /// Distance along the stroke where the strip reaches the province.
    pub along: f32,
    /// True if the province has to be cut; false if it is taken whole.
    pub split: bool,
}

/// Slivers below this share of a province are ignored.
const MIN_FRACTION: f32 = 0.08;
/// Above this share the whole province is taken.
const WHOLE_FRACTION: f32 = 0.80;
/// Pieces smaller than this are never created, km².
const MIN_PIECE_KM2: f32 = 400.0;

impl Stroke {
    /// Normalise so that the first point lies in the canonical world copy and
    /// consecutive duplicates are removed.
    pub fn new(points: &[P2], width: f32) -> Stroke {
        let mut out: Vec<P2> = Vec::with_capacity(points.len());
        let shift = points.first().map(|p| wrap_x(p[0]) - p[0]).unwrap_or(0.0);
        let min_step = (width * 0.25).max(1e-3);
        for (i, p) in points.iter().enumerate() {
            let q = [p[0] + shift, p[1]];
            let far = out
                .last()
                .map(|l| (l[0] - q[0]).hypot(l[1] - q[1]) >= min_step)
                .unwrap_or(true);
            if far || (i + 1 == points.len() && out.len() < 2) {
                out.push(q);
            }
        }
        Stroke {
            points: out,
            width,
            fill: false,
        }
    }

    /// The same stroke, taking the whole enclosed area.
    pub fn filled(mut self) -> Stroke {
        self.fill = true;
        self
    }

    pub fn length(&self) -> f32 {
        self.points
            .windows(2)
            .map(|w| (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]))
            .sum()
    }

    pub fn bbox(&self) -> Bbox {
        let mut b = Bbox::from_points(&self.points);
        let r = self.width * 0.5;
        b.min = [b.min[0] - r, b.min[1] - r];
        b.max = [b.max[0] + r, b.max[1] + r];
        b
    }

    /// Distance along the polyline of the point nearest to `p`.
    pub fn along(&self, p: P2) -> f32 {
        let mut best = (f32::MAX, 0.0);
        let mut acc = 0.0;
        for w in self.points.windows(2) {
            let d = [w[1][0] - w[0][0], w[1][1] - w[0][1]];
            let l2 = d[0] * d[0] + d[1] * d[1];
            let t = if l2 > 0.0 {
                (((p[0] - w[0][0]) * d[0] + (p[1] - w[0][1]) * d[1]) / l2).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let q = [w[0][0] + d[0] * t, w[0][1] + d[1] * t];
            let dist = (p[0] - q[0]).hypot(p[1] - q[1]);
            if dist < best.0 {
                best = (dist, acc + l2.sqrt() * t);
            }
            acc += l2.sqrt();
        }
        best.1
    }

    /// The strip as polygons with holes: union of segment quads and round joints.
    pub fn polygon(&self) -> Shapes {
        let r = self.width as f64 * 0.5;
        let mut parts: Vec<Contour> = Vec::new();
        for p in &self.points {
            parts.push(
                (0..12)
                    .map(|i| {
                        // a fixed table keeps the result identical on every platform
                        let (c, s) = CIRCLE12[i];
                        [p[0] as f64 + r * c, p[1] as f64 + r * s]
                    })
                    .collect(),
            );
        }
        for w in self.points.windows(2) {
            let a = [w[0][0] as f64, w[0][1] as f64];
            let b = [w[1][0] as f64, w[1][1] as f64];
            let d = [b[0] - a[0], b[1] - a[1]];
            let l = (d[0] * d[0] + d[1] * d[1]).sqrt();
            if l < 1e-9 {
                continue;
            }
            let n = [-d[1] / l * r, d[0] / l * r];
            parts.push(vec![
                [a[0] - n[0], a[1] - n[1]],
                [b[0] - n[0], b[1] - n[1]],
                [b[0] + n[0], b[1] + n[1]],
                [a[0] + n[0], a[1] + n[1]],
            ]);
        }
        if parts.is_empty() {
            return Vec::new();
        }
        let empty: Vec<Contour> = Vec::new();
        let strip = parts.overlay(&empty, OverlayRule::Subject, FillRule::NonZero);
        if !self.fill || self.points.len() < 3 {
            return strip;
        }
        let ring: Vec<Contour> = vec![self
            .points
            .iter()
            .map(|p| [p[0] as f64, p[1] as f64])
            .collect()];
        let inside = ring.overlay(&empty, OverlayRule::Subject, FillRule::EvenOdd);
        let a: Vec<Contour> = strip.into_iter().flatten().collect();
        let b: Vec<Contour> = inside.into_iter().flatten().collect();
        a.overlay(&b, OverlayRule::Union, FillRule::NonZero)
    }
}

const H: f64 = 0.866_025_403_784_438_6;
const CIRCLE12: [(f64, f64); 12] = [
    (1.0, 0.0),
    (H, 0.5),
    (0.5, H),
    (0.0, 1.0),
    (-0.5, H),
    (-H, 0.5),
    (-1.0, 0.0),
    (-H, -0.5),
    (-0.5, -H),
    (0.0, -1.0),
    (0.5, -H),
    (H, -0.5),
];

fn province_contours(lod: &Lod, p: u32) -> Vec<Contour> {
    lod.province_rings(p)
        .iter()
        .filter(|r| r.len >= 3)
        .map(|r| {
            lod.ring_points(r)
                .iter()
                .map(|q| [q[0] as f64, q[1] as f64])
                .collect()
        })
        .collect()
}

fn to_f32(c: &[Pt]) -> Vec<P2> {
    c.iter().map(|q| [q[0] as f32, q[1] as f32]).collect()
}

/// Area of shapes returned by the overlay (outer contours minus holes).
fn shapes_area(s: &Shapes) -> f64 {
    s.iter()
        .map(|shape| {
            shape
                .iter()
                .enumerate()
                .map(|(i, c)| {
                    let a = signed_area(&to_f32(c)).abs();
                    if i == 0 {
                        a
                    } else {
                        -a
                    }
                })
                .sum::<f64>()
        })
        .sum()
}

fn contours_area(c: &[Contour]) -> f64 {
    let empty: Vec<Contour> = Vec::new();
    shapes_area(
        &c.to_vec()
            .overlay(&empty, OverlayRule::Subject, FillRule::EvenOdd),
    )
}

/// Which provinces the stroke would take, ordered along the stroke.
pub fn cover(pack: &WorldPack, stroke: &Stroke, eligible: impl Fn(u32) -> bool) -> Vec<Cover> {
    if stroke.points.is_empty() {
        return Vec::new();
    }
    let strip = stroke.polygon();
    let strip_contours: Vec<Contour> = strip.iter().flatten().cloned().collect();
    let bbox = stroke.bbox();
    let lod = pack.detailed();
    let mut out = Vec::new();
    for (i, def) in pack.provinces.iter().enumerate() {
        let p = i as u32;
        if !def.bbox.intersects(&bbox) || !eligible(p) {
            continue;
        }
        let poly = province_contours(lod, p);
        let inter = poly.overlay(&strip_contours, OverlayRule::Intersect, FillRule::EvenOdd);
        if inter.is_empty() {
            continue;
        }
        let total = contours_area(&poly);
        if total <= 0.0 {
            continue;
        }
        let fraction = (shapes_area(&inter) / total).clamp(0.0, 1.0) as f32;
        let area = def.area_km2 * fraction;
        if fraction < MIN_FRACTION && area < MIN_PIECE_KM2 * 4.0 {
            continue;
        }
        let split = fraction < WHOLE_FRACTION
            && area >= MIN_PIECE_KM2
            && def.area_km2 - area >= MIN_PIECE_KM2;
        // a small remainder that cannot be cut goes along only if mostly covered
        if !split && fraction < 0.5 {
            continue;
        }
        // where the strip first reaches this province
        let along = inter
            .iter()
            .flatten()
            .flatten()
            .map(|q| stroke.along([q[0] as f32, q[1] as f32]))
            .fold(f32::MAX, f32::min);
        out.push(Cover {
            province: p,
            fraction: if split { fraction } else { 1.0 },
            area_km2: if split { area } else { def.area_km2 },
            along,
            split,
        });
    }
    out.sort_by(|a, b| {
        a.along
            .total_cmp(&b.along)
            .then(a.province.cmp(&b.province))
    });
    out
}

/// A province created by a cut.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Piece {
    /// The province that was cut (it keeps the part outside the strip).
    pub parent: u32,
    /// The new province covering the part inside the strip.
    pub child: u32,
}

/// Split every listed province along the stroke. Provinces that turn out not
/// to be divisible are skipped.
pub fn apply_cut(pack: &mut WorldPack, stroke: &Stroke, provinces: &[u32]) -> Vec<Piece> {
    let strip = stroke.polygon();
    let strip_contours: Vec<Contour> = strip.iter().flatten().cloned().collect();
    let mut pieces: Vec<Piece> = Vec::new();
    // geometry per LOD: (inside, outside, original)
    let mut geo: Vec<Vec<(Shapes, Shapes, Vec<Contour>)>> = vec![Vec::new(); pack.lods.len()];
    let detailed = pack.lods.len() - 1;
    for &p in provinces {
        if p as usize >= pack.provinces.len() {
            continue;
        }
        let per_lod: Vec<(Shapes, Shapes, Vec<Contour>)> = pack
            .lods
            .iter()
            .map(|lod| {
                let poly = province_contours(lod, p);
                let inside =
                    poly.overlay(&strip_contours, OverlayRule::Intersect, FillRule::EvenOdd);
                let outside =
                    poly.overlay(&strip_contours, OverlayRule::Difference, FillRule::EvenOdd);
                (inside, outside, poly)
            })
            .collect();
        let (a_in, a_out) = (
            shapes_area(&per_lod[detailed].0),
            shapes_area(&per_lod[detailed].1),
        );
        if a_in <= 1e-9 || a_out <= 1e-9 {
            continue;
        }
        let child = (pack.provinces.len() + pieces.len()) as u32;
        pieces.push(Piece { parent: p, child });
        for (l, g) in per_lod.into_iter().enumerate() {
            geo[l].push(g);
        }
    }
    if pieces.is_empty() {
        return pieces;
    }

    // province records
    for (i, pc) in pieces.iter().enumerate() {
        let (inside, outside, _) = &geo[detailed][i];
        let (a_in, a_out) = (shapes_area(inside), shapes_area(outside));
        let share = (a_in / (a_in + a_out)) as f32;
        let parent = pack.provinces[pc.parent as usize].clone();
        let child = ProvinceDef {
            key: format!("{}~{}", parent.key, pc.child),
            name: parent.name.clone(),
            country: parent.country,
            label: interior_point(inside).unwrap_or(parent.label),
            area_km2: parent.area_km2 * share,
            bbox: shapes_bbox(inside),
        };
        let p = &mut pack.provinces[pc.parent as usize];
        p.area_km2 -= child.area_km2;
        p.label = interior_point(outside).unwrap_or(p.label);
        p.bbox = shapes_bbox(outside);
        pack.provinces.push(child);
    }

    for (l, lod) in pack.lods.iter_mut().enumerate() {
        update_borders(lod, &strip_contours, &pieces, &geo[l]);
        update_fill(lod, &pieces, &geo[l]);
    }
    pieces
}

fn shapes_bbox(s: &Shapes) -> Bbox {
    let mut b = Bbox::EMPTY;
    for q in s.iter().flatten().flatten() {
        b.add([q[0] as f32, q[1] as f32]);
    }
    b
}

/// A point well inside the shapes: centroid of the largest triangle.
fn interior_point(s: &Shapes) -> Option<P2> {
    let mut best: Option<(f64, P2)> = None;
    for shape in s {
        let (flat, tris) = triangulate(shape);
        for t in tris.chunks_exact(3) {
            let v = |i: usize| [flat[t[i] * 2], flat[t[i] * 2 + 1]];
            let (a, b, c) = (v(0), v(1), v(2));
            let area = ((b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1])).abs();
            if best.map(|x| area > x.0).unwrap_or(true) {
                best = Some((
                    area,
                    [
                        ((a[0] + b[0] + c[0]) / 3.0) as f32,
                        ((a[1] + b[1] + c[1]) / 3.0) as f32,
                    ],
                ));
            }
        }
    }
    best.map(|b| b.1)
}

/// Earcut one shape (outer contour first, then holes).
fn triangulate(shape: &[Contour]) -> (Vec<f64>, Vec<usize>) {
    let mut flat = Vec::new();
    let mut holes = Vec::new();
    for (i, c) in shape.iter().enumerate() {
        if i > 0 {
            holes.push(flat.len() / 2);
        }
        for q in c {
            flat.extend_from_slice(&[q[0], q[1]]);
        }
    }
    let tris = earcutr::earcut(&flat, &holes, 2).unwrap_or_default();
    (flat, tris)
}

/// Replace the fill geometry of parents and append that of children.
fn update_fill(lod: &mut Lod, pieces: &[Piece], geo: &[(Shapes, Shapes, Vec<Contour>)]) {
    let changed: std::collections::HashSet<u32> = pieces.iter().map(|p| p.parent).collect();
    let mut kept = Vec::with_capacity(lod.indices.len());
    for t in lod.indices.chunks_exact(3) {
        if !changed.contains(&lod.vert_prov[t[0] as usize]) {
            kept.extend_from_slice(t);
        }
    }
    lod.indices = kept;
    // old rings stay in the array but become empty
    for pc in pieces {
        let [s, n] = lod.prov_rings[pc.parent as usize];
        for r in &mut lod.rings[s as usize..(s + n) as usize] {
            r.len = 0;
        }
    }
    for (pc, g) in pieces.iter().zip(geo) {
        let range = add_shapes(lod, pc.parent, &g.1);
        lod.prov_rings[pc.parent as usize] = range;
    }
    for (pc, g) in pieces.iter().zip(geo) {
        debug_assert_eq!(pc.child as usize, lod.prov_rings.len());
        let range = add_shapes(lod, pc.child, &g.0);
        lod.prov_rings.push(range);
    }
}

fn add_shapes(lod: &mut Lod, province: u32, shapes: &Shapes) -> [u32; 2] {
    let first = lod.rings.len() as u32;
    for shape in shapes {
        let base = lod.verts.len() as u32;
        let (flat, tris) = triangulate(shape);
        for c in shape {
            lod.rings.push(RingRef {
                start: lod.verts.len() as u32,
                len: c.len() as u32,
                province,
            });
            for q in c {
                lod.verts.push([q[0] as f32, q[1] as f32]);
                lod.vert_prov.push(province);
            }
        }
        debug_assert_eq!(flat.len() / 2, lod.verts.len() - base as usize);
        lod.indices
            .extend(tris.into_iter().map(|i| base + i as u32));
    }
    [first, lod.rings.len() as u32 - first]
}

fn inside_contours(c: &[Vec<P2>], p: P2) -> bool {
    c.iter().filter(|r| ring_crossings(r, p)).count() % 2 == 1
}

/// Parameters (0..1) where segment `a`-`b` crosses any edge, plus both ends.
fn crossings(a: Pt, b: Pt, edges: &[(Pt, Pt)]) -> Vec<f64> {
    let mut t = vec![0.0, 1.0];
    let d = [b[0] - a[0], b[1] - a[1]];
    let (lo_x, hi_x) = (a[0].min(b[0]), a[0].max(b[0]));
    let (lo_y, hi_y) = (a[1].min(b[1]), a[1].max(b[1]));
    for &(c, e) in edges {
        if c[0].max(e[0]) < lo_x
            || c[0].min(e[0]) > hi_x
            || c[1].max(e[1]) < lo_y
            || c[1].min(e[1]) > hi_y
        {
            continue;
        }
        let f = [e[0] - c[0], e[1] - c[1]];
        let den = d[0] * f[1] - d[1] * f[0];
        if den.abs() < 1e-15 {
            continue;
        }
        let w = [c[0] - a[0], c[1] - a[1]];
        let s = (w[0] * f[1] - w[1] * f[0]) / den;
        let u = (w[0] * d[1] - w[1] * d[0]) / den;
        if s > 1e-9 && s < 1.0 - 1e-9 && (-1e-9..=1.0 + 1e-9).contains(&u) {
            t.push(s);
        }
    }
    t.sort_by(f64::total_cmp);
    t
}

fn edges_of(contours: &[Contour]) -> Vec<(Pt, Pt)> {
    contours
        .iter()
        .flat_map(|c| (0..c.len()).map(move |i| (c[i], c[(i + 1) % c.len()])))
        .collect()
}

fn lerp(a: Pt, b: Pt, t: f64) -> P2 {
    [
        (a[0] + (b[0] - a[0]) * t) as f32,
        (a[1] + (b[1] - a[1]) * t) as f32,
    ]
}

fn push_arc(lod: &mut Lod, pts: &[P2], a: u32, b: u32) {
    if pts.len() < 2 {
        return;
    }
    let start = lod.border_pts.len() as u32;
    lod.border_pts.extend_from_slice(pts);
    lod.borders.push(BorderArc {
        start,
        len: pts.len() as u32,
        a,
        b,
    });
}

/// Hand the parts of existing borders that lie inside the strip over to the
/// new provinces, and add the cut lines between parent and child.
fn update_borders(
    lod: &mut Lod,
    strip: &[Contour],
    pieces: &[Piece],
    geo: &[(Shapes, Shapes, Vec<Contour>)],
) {
    let child_of: std::collections::HashMap<u32, u32> =
        pieces.iter().map(|p| (p.parent, p.child)).collect();
    let strip32: Vec<Vec<P2>> = strip.iter().map(|c| to_f32(c)).collect();
    let strip_edges = edges_of(strip);
    let old = lod.borders.len();
    for i in 0..old {
        let arc = lod.borders[i];
        if arc.len < 2 || !(child_of.contains_key(&arc.a) || child_of.contains_key(&arc.b)) {
            continue;
        }
        let pts: Vec<P2> = lod.arc_points(&arc).to_vec();
        lod.borders[i].len = 0;
        let mut run: Vec<P2> = Vec::new();
        let mut run_in = false;
        let sides = |inside: bool| {
            let side = |s: u32| match child_of.get(&s) {
                Some(&c) if inside && s != NO_PROVINCE => c,
                _ => s,
            };
            (side(arc.a), side(arc.b))
        };
        for w in pts.windows(2) {
            let a = [w[0][0] as f64, w[0][1] as f64];
            let b = [w[1][0] as f64, w[1][1] as f64];
            let ts = crossings(a, b, &strip_edges);
            for s in ts.windows(2) {
                if s[1] - s[0] < 1e-9 {
                    continue;
                }
                let inside = inside_contours(&strip32, lerp(a, b, (s[0] + s[1]) * 0.5));
                if run.is_empty() {
                    run.push(lerp(a, b, s[0]));
                    run_in = inside;
                } else if inside != run_in {
                    let (x, y) = sides(run_in);
                    push_arc(lod, &run, x, y);
                    run = vec![lerp(a, b, s[0])];
                    run_in = inside;
                }
                run.push(lerp(a, b, s[1]));
            }
        }
        let (x, y) = sides(run_in);
        push_arc(lod, &run, x, y);
    }
    // cut lines: strip edges that run through a split province
    for (pc, g) in pieces.iter().zip(geo) {
        let original = &g.2;
        let orig32: Vec<Vec<P2>> = original.iter().map(|c| to_f32(c)).collect();
        let orig_edges = edges_of(original);
        for c in strip {
            let mut run: Vec<P2> = Vec::new();
            for i in 0..c.len() {
                let (a, b) = (c[i], c[(i + 1) % c.len()]);
                for s in crossings(a, b, &orig_edges).windows(2) {
                    if s[1] - s[0] < 1e-9 {
                        continue;
                    }
                    if inside_contours(&orig32, lerp(a, b, (s[0] + s[1]) * 0.5)) {
                        if run.is_empty() {
                            run.push(lerp(a, b, s[0]));
                        }
                        run.push(lerp(a, b, s[1]));
                    } else {
                        push_arc(lod, &run, pc.parent, pc.child);
                        run.clear();
                    }
                }
            }
            push_arc(lod, &run, pc.parent, pc.child);
        }
    }
}

/// Replay saved cuts onto a pristine pack.
pub fn replay(pack: &mut WorldPack, cuts: &[Cut]) {
    for cut in cuts {
        let ids: Vec<u32> = {
            let map: std::collections::HashMap<&str, u32> = pack
                .provinces
                .iter()
                .enumerate()
                .map(|(i, p)| (p.key.as_str(), i as u32))
                .collect();
            cut.provinces
                .iter()
                .filter_map(|k| map.get(k.as_str()).copied())
                .collect()
        };
        apply_cut(pack, &cut.stroke, &ids);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::index::HitIndex;
    use crate::pack::tests::tiny_pack;
    use proptest::prelude::*;

    fn big_pack() -> WorldPack {
        let mut p = tiny_pack();
        for d in &mut p.provinces {
            d.area_km2 = 1_000_000.0;
        }
        p
    }

    fn tri_area(lod: &Lod, prov: u32) -> f64 {
        lod.indices
            .chunks_exact(3)
            .filter(|t| lod.vert_prov[t[0] as usize] == prov)
            .map(|t| {
                let v: Vec<P2> = t.iter().map(|&i| lod.verts[i as usize]).collect();
                signed_area(&v).abs()
            })
            .sum()
    }

    #[test]
    fn stroke_through_the_middle_splits_both_squares() {
        let mut p = big_pack();
        let s = Stroke::new(&[[-2.0, 5.0], [22.0, 5.0]], 4.0);
        let c = cover(&p, &s, |_| true);
        assert_eq!(c.len(), 2);
        assert!(c.iter().all(|c| c.split));
        assert!(c[0].along <= c[1].along);
        let ids: Vec<u32> = c.iter().map(|c| c.province).collect();
        let area0 = tri_area(p.detailed(), 0);
        let pieces = apply_cut(&mut p, &s, &ids);
        assert_eq!(pieces.len(), 2);
        assert_eq!(p.provinces.len(), 4);
        let parent = tri_area(p.detailed(), pieces[0].parent);
        let child = tri_area(p.detailed(), pieces[0].child);
        assert!((parent + child - area0).abs() < 0.01 * area0);
        let idx = HitIndex::build(&p);
        let lod = p.detailed();
        let x = if pieces[0].parent == 0 { 5.0 } else { 15.0 };
        assert_eq!(idx.hit(lod, [x, 5.0]), Some(pieces[0].child));
        assert_eq!(idx.hit(lod, [x, 1.0]), Some(pieces[0].parent));
    }

    #[test]
    fn replay_gives_the_same_pack() {
        let mut a = big_pack();
        let s = Stroke::new(&[[-2.0, 3.0], [22.0, 6.0]], 3.0);
        let ids: Vec<u32> = cover(&a, &s, |_| true).iter().map(|c| c.province).collect();
        let cut = Cut {
            stroke: s.clone(),
            provinces: ids
                .iter()
                .map(|&i| a.provinces[i as usize].key.clone())
                .collect(),
        };
        apply_cut(&mut a, &s, &ids);
        let mut b = big_pack();
        replay(&mut b, &[cut]);
        assert_eq!(a, b);
    }

    #[test]
    fn a_loop_takes_what_it_encloses() {
        let p = big_pack();
        // a U around the middle of the second square, back to the first
        let u = Stroke::new(&[[5.0, 1.0], [19.0, 1.0], [19.0, 9.0], [5.0, 9.0]], 1.0);
        let strip = cover(&p, &u, |i| i == 1);
        let filled = cover(&p, &u.clone().filled(), |i| i == 1);
        let share = |c: &[Cover]| c.iter().map(|c| c.fraction).sum::<f32>();
        assert!(share(&strip) < 0.4, "{strip:?}");
        assert!(share(&filled) > 0.75, "{filled:?}");
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(48))]
        #[test]
        fn area_is_preserved(y0 in 0.5f32..9.5, y1 in 0.5f32..9.5, w in 0.5f32..5.0) {
            let mut p = big_pack();
            let before: Vec<f64> = (0..2).map(|i| tri_area(p.detailed(), i)).collect();
            let km: f32 = p.provinces.iter().map(|d| d.area_km2).sum();
            let s = Stroke::new(&[[1.0, y0], [19.0, y1]], w);
            let ids: Vec<u32> = cover(&p, &s, |_| true).iter().filter(|c| c.split).map(|c| c.province).collect();
            let pieces = apply_cut(&mut p, &s, &ids);
            for pc in pieces {
                let sum = tri_area(p.detailed(), pc.parent) + tri_area(p.detailed(), pc.child);
                prop_assert!((sum - before[pc.parent as usize]).abs() < 0.01 * before[pc.parent as usize]);
            }
            let km2: f32 = p.provinces.iter().map(|d| d.area_km2).sum();
            prop_assert!((km - km2).abs() < 1.0);
        }
    }
}

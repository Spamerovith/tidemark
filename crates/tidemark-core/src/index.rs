//! Spatial index for tapping provinces (CPU side).
//!
//! A uniform grid over the world; each cell lists the rings whose bounding
//! box touches it. A query checks only those rings with an even-odd test,
//! which handles holes and multi-part provinces.

use crate::geom::{ring_crossings, Bbox, P2};
use crate::pack::{Lod, WorldPack};
use crate::projection::WORLD_W;

pub struct HitIndex {
    origin: P2,
    cell: f32,
    cols: usize,
    rows: usize,
    /// CSR layout: cell -> ring indices.
    cell_start: Vec<u32>,
    cell_items: Vec<u32>,
    ring_bbox: Vec<Bbox>,
}

impl HitIndex {
    /// Build over the detailed LOD of the pack.
    pub fn build(pack: &WorldPack) -> HitIndex {
        Self::build_lod(pack.detailed(), 1.0)
    }

    pub fn build_lod(lod: &Lod, cell: f32) -> HitIndex {
        let mut world = Bbox::EMPTY;
        let ring_bbox: Vec<Bbox> = lod
            .rings
            .iter()
            .map(|r| Bbox::from_points(lod.ring_points(r)))
            .collect();
        for b in &ring_bbox {
            world.union(b);
        }
        if world.is_empty() {
            world = Bbox {
                min: [0.0, 0.0],
                max: [1.0, 1.0],
            };
        }
        let cols = ((world.width() / cell).ceil() as usize).max(1);
        let rows = ((world.height() / cell).ceil() as usize).max(1);
        let cell_of = |x: f32, y: f32| -> (usize, usize) {
            let c = (((x - world.min[0]) / cell) as isize).clamp(0, cols as isize - 1) as usize;
            let r = (((y - world.min[1]) / cell) as isize).clamp(0, rows as isize - 1) as usize;
            (c, r)
        };
        let mut counts = vec![0u32; cols * rows + 1];
        for b in &ring_bbox {
            let (c0, r0) = cell_of(b.min[0], b.min[1]);
            let (c1, r1) = cell_of(b.max[0], b.max[1]);
            for r in r0..=r1 {
                for c in c0..=c1 {
                    counts[r * cols + c] += 1;
                }
            }
        }
        let mut cell_start = vec![0u32; cols * rows + 1];
        for i in 0..cols * rows {
            cell_start[i + 1] = cell_start[i] + counts[i];
        }
        let mut fill = cell_start.clone();
        let mut cell_items = vec![0u32; cell_start[cols * rows] as usize];
        for (ri, b) in ring_bbox.iter().enumerate() {
            let (c0, r0) = cell_of(b.min[0], b.min[1]);
            let (c1, r1) = cell_of(b.max[0], b.max[1]);
            for r in r0..=r1 {
                for c in c0..=c1 {
                    let k = r * cols + c;
                    cell_items[fill[k] as usize] = ri as u32;
                    fill[k] += 1;
                }
            }
        }
        HitIndex {
            origin: world.min,
            cell,
            cols,
            rows,
            cell_start,
            cell_items,
            ring_bbox,
        }
    }

    /// Province under the map-space point, if any. Longitude wraps around.
    pub fn hit(&self, lod: &Lod, p: P2) -> Option<u32> {
        let x = wrap_x(p[0]);
        let p = [x, p[1]];
        let c = ((p[0] - self.origin[0]) / self.cell).floor();
        let r = ((p[1] - self.origin[1]) / self.cell).floor();
        if c < 0.0 || r < 0.0 || c as usize >= self.cols || r as usize >= self.rows {
            return None;
        }
        let k = r as usize * self.cols + c as usize;
        // Even-odd per province: toggle on every ring that contains the point.
        let mut best: Option<(u32, bool)> = None;
        let mut toggles: Vec<(u32, bool)> = Vec::new();
        for &ri in &self.cell_items[self.cell_start[k] as usize..self.cell_start[k + 1] as usize] {
            if !self.ring_bbox[ri as usize].contains(p) {
                continue;
            }
            let ring = &lod.rings[ri as usize];
            if ring_crossings(lod.ring_points(ring), p) {
                match toggles.iter_mut().find(|t| t.0 == ring.province) {
                    Some(t) => t.1 = !t.1,
                    None => toggles.push((ring.province, true)),
                }
            }
        }
        for t in toggles {
            if t.1 {
                best = Some(t);
                break;
            }
        }
        best.map(|b| b.0)
    }
}

/// Wrap a longitude-like x coordinate into [-180, 180).
pub fn wrap_x(x: f32) -> f32 {
    let half = WORLD_W * 0.5;
    (x + half).rem_euclid(WORLD_W) - half
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pack::tests::tiny_pack;

    #[test]
    fn hit_two_squares() {
        let p = tiny_pack();
        let idx = HitIndex::build_lod(&p.lods[0], 3.0);
        assert_eq!(idx.hit(&p.lods[0], [5.0, 5.0]), Some(0));
        assert_eq!(idx.hit(&p.lods[0], [15.0, 2.0]), Some(1));
        assert_eq!(idx.hit(&p.lods[0], [25.0, 2.0]), None);
        assert_eq!(idx.hit(&p.lods[0], [5.0, -1.0]), None);
        // wrapped longitude
        assert_eq!(idx.hit(&p.lods[0], [365.0, 5.0]), Some(0));
    }

    #[test]
    fn wrap() {
        assert_eq!(wrap_x(0.0), 0.0);
        assert_eq!(wrap_x(190.0), -170.0);
        assert_eq!(wrap_x(-190.0), 170.0);
        assert_eq!(wrap_x(180.0), -180.0);
    }
}

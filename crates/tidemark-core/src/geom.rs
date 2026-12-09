//! Basic planar geometry used by the map model.
//!
//! Map space: x grows east, y grows south (screen-like). Units are
//! "projected degrees" (see [`crate::projection`]).

/// A 2D point in map space.
pub type P2 = [f32; 2];

/// Axis-aligned bounding box `[min_x, min_y, max_x, max_y]`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bbox {
    pub min: P2,
    pub max: P2,
}

impl Bbox {
    pub const EMPTY: Bbox = Bbox {
        min: [f32::INFINITY, f32::INFINITY],
        max: [f32::NEG_INFINITY, f32::NEG_INFINITY],
    };

    pub fn from_points(pts: &[P2]) -> Bbox {
        let mut b = Bbox::EMPTY;
        for p in pts {
            b.add(*p);
        }
        b
    }

    pub fn add(&mut self, p: P2) {
        self.min[0] = self.min[0].min(p[0]);
        self.min[1] = self.min[1].min(p[1]);
        self.max[0] = self.max[0].max(p[0]);
        self.max[1] = self.max[1].max(p[1]);
    }

    pub fn union(&mut self, o: &Bbox) {
        if o.is_empty() {
            return;
        }
        self.add(o.min);
        self.add(o.max);
    }

    pub fn is_empty(&self) -> bool {
        self.min[0] > self.max[0] || self.min[1] > self.max[1]
    }

    pub fn contains(&self, p: P2) -> bool {
        p[0] >= self.min[0] && p[0] <= self.max[0] && p[1] >= self.min[1] && p[1] <= self.max[1]
    }

    pub fn intersects(&self, o: &Bbox) -> bool {
        !(o.min[0] > self.max[0]
            || o.max[0] < self.min[0]
            || o.min[1] > self.max[1]
            || o.max[1] < self.min[1])
    }

    pub fn center(&self) -> P2 {
        [
            (self.min[0] + self.max[0]) * 0.5,
            (self.min[1] + self.max[1]) * 0.5,
        ]
    }

    pub fn width(&self) -> f32 {
        self.max[0] - self.min[0]
    }

    pub fn height(&self) -> f32 {
        self.max[1] - self.min[1]
    }
}

/// Signed area of a ring (shoelace). Ring may or may not repeat the first point.
/// In map space (y down) a ring that is clockwise on screen has positive area.
pub fn signed_area(ring: &[P2]) -> f64 {
    let n = ring.len();
    if n < 3 {
        return 0.0;
    }
    let mut s = 0.0f64;
    for i in 0..n {
        let a = ring[i];
        let b = ring[(i + 1) % n];
        s += a[0] as f64 * b[1] as f64 - b[0] as f64 * a[1] as f64;
    }
    s * 0.5
}

/// Even-odd crossing test of a point against one ring (closing edge implied).
pub fn ring_crossings(ring: &[P2], p: P2) -> bool {
    let n = ring.len();
    if n < 3 {
        return false;
    }
    let (px, py) = (p[0], p[1]);
    let mut inside = false;
    let mut j = n - 1;
    for i in 0..n {
        let (xi, yi) = (ring[i][0], ring[i][1]);
        let (xj, yj) = (ring[j][0], ring[j][1]);
        if (yi > py) != (yj > py) {
            let x = xi + (py - yi) / (yj - yi) * (xj - xi);
            if px < x {
                inside = !inside;
            }
        }
        j = i;
    }
    inside
}

/// Squared distance from point `p` to segment `a`-`b` (f64 for stability).
pub fn seg_dist2(p: [f64; 2], a: [f64; 2], b: [f64; 2]) -> f64 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let l2 = dx * dx + dy * dy;
    let t = if l2 > 0.0 {
        (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / l2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let (qx, qy) = (a[0] + t * dx - p[0], a[1] + t * dy - p[1]);
    qx * qx + qy * qy
}

/// Douglas–Peucker simplification of an open polyline. Endpoints are kept.
pub fn simplify_dp(pts: &[[f64; 2]], tol: f64) -> Vec<[f64; 2]> {
    if pts.len() <= 2 {
        return pts.to_vec();
    }
    let tol2 = tol * tol;
    let mut keep = vec![false; pts.len()];
    keep[0] = true;
    keep[pts.len() - 1] = true;
    let mut stack = vec![(0usize, pts.len() - 1)];
    while let Some((i, j)) = stack.pop() {
        let mut best = -1.0f64;
        let mut k = 0usize;
        for (n, p) in pts.iter().enumerate().take(j).skip(i + 1) {
            let d = seg_dist2(*p, pts[i], pts[j]);
            if d > best {
                best = d;
                k = n;
            }
        }
        if best > tol2 {
            keep[k] = true;
            stack.push((i, k));
            stack.push((k, j));
        }
    }
    pts.iter()
        .zip(keep)
        .filter(|(_, k)| *k)
        .map(|(p, _)| *p)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn square_area_and_inside() {
        let sq = [[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]];
        assert_eq!(signed_area(&sq).abs(), 100.0);
        assert!(ring_crossings(&sq, [5.0, 5.0]));
        assert!(!ring_crossings(&sq, [15.0, 5.0]));
        assert!(!ring_crossings(&sq, [-0.1, 5.0]));
    }

    #[test]
    fn dp_keeps_endpoints_and_corners() {
        let line = [
            [0.0, 0.0],
            [1.0, 0.001],
            [2.0, 0.0],
            [2.0, 5.0],
            [2.001, 6.0],
            [2.0, 7.0],
        ];
        let s = simplify_dp(&line, 0.01);
        assert_eq!(s.first(), Some(&[0.0, 0.0]));
        assert_eq!(s.last(), Some(&[2.0, 7.0]));
        assert!(s.contains(&[2.0, 0.0]));
        assert_eq!(s.len(), 3);
    }

    #[test]
    fn bbox_ops() {
        let b = Bbox::from_points(&[[1.0, 2.0], [-1.0, 5.0]]);
        assert_eq!(b.min, [-1.0, 2.0]);
        assert_eq!(b.max, [1.0, 5.0]);
        assert!(b.contains([0.0, 3.0]));
        assert!(b.intersects(&Bbox {
            min: [0.5, 4.0],
            max: [3.0, 9.0]
        }));
        assert!(!b.intersects(&Bbox {
            min: [1.5, 4.0],
            max: [3.0, 9.0]
        }));
    }
}

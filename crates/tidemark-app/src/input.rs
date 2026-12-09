//! Touch/mouse gesture recognition: tap, double tap, pan with fling, pinch.

use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Gesture {
    /// Pointer went down (for UI press feedback / map capture decisions).
    Down {
        pos: [f32; 2],
    },
    Tap {
        pos: [f32; 2],
    },
    DoubleTap {
        pos: [f32; 2],
    },
    Pan {
        delta: [f32; 2],
    },
    Zoom {
        at: [f32; 2],
        factor: f32,
    },
    /// Pan ended with this release velocity (px/s).
    Fling {
        velocity: [f32; 2],
    },
    /// The gesture that started at `Down` will not become a tap.
    Cancel,
    /// Last pointer released.
    Up {
        pos: [f32; 2],
    },
}

#[derive(Clone, Debug)]
struct Touch {
    start: [f32; 2],
    pos: [f32; 2],
    t0: f64,
}

pub struct Gestures {
    touches: BTreeMap<u64, Touch>,
    /// pixels a finger may move before a tap becomes a pan
    slop: f32,
    panning: bool,
    multi: bool,
    pinch_ref: Option<(f32, [f32; 2])>,
    last_tap: Option<([f32; 2], f64)>,
    /// recent (time, position) samples of the primary pointer for fling velocity
    samples: Vec<(f64, [f32; 2])>,
}

const TAP_MAX_S: f64 = 0.45;
const DOUBLE_TAP_S: f64 = 0.32;

impl Gestures {
    pub fn new(dpr: f32) -> Gestures {
        Gestures {
            touches: BTreeMap::new(),
            slop: 9.0 * dpr,
            panning: false,
            multi: false,
            pinch_ref: None,
            last_tap: None,
            samples: Vec::new(),
        }
    }

    pub fn set_dpr(&mut self, dpr: f32) {
        self.slop = 9.0 * dpr;
    }

    pub fn active(&self) -> bool {
        !self.touches.is_empty()
    }

    fn centroid_dist(&self) -> Option<(f32, [f32; 2])> {
        let mut it = self.touches.values();
        let a = it.next()?.pos;
        let b = it.next()?.pos;
        let d = ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)).sqrt();
        Some((d.max(1.0), [(a[0] + b[0]) * 0.5, (a[1] + b[1]) * 0.5]))
    }

    pub fn down(&mut self, id: u64, pos: [f32; 2], t: f64) -> Vec<Gesture> {
        let mut out = Vec::new();
        self.touches.insert(
            id,
            Touch {
                start: pos,
                pos,
                t0: t,
            },
        );
        if self.touches.len() == 1 {
            self.panning = false;
            self.multi = false;
            self.samples.clear();
            self.samples.push((t, pos));
            out.push(Gesture::Down { pos });
        } else {
            if !self.multi && !self.panning {
                out.push(Gesture::Cancel);
            }
            self.multi = true;
            self.pinch_ref = self.centroid_dist();
        }
        out
    }

    pub fn moved(&mut self, id: u64, pos: [f32; 2], t: f64) -> Vec<Gesture> {
        let mut out = Vec::new();
        let Some(tc) = self.touches.get_mut(&id) else {
            return out;
        };
        let prev = tc.pos;
        tc.pos = pos;
        if self.touches.len() >= 2 {
            if let (Some((d0, c0)), Some((d1, c1))) = (self.pinch_ref, self.centroid_dist()) {
                out.push(Gesture::Pan {
                    delta: [c1[0] - c0[0], c1[1] - c0[1]],
                });
                out.push(Gesture::Zoom {
                    at: c1,
                    factor: d1 / d0,
                });
                self.pinch_ref = Some((d1, c1));
            }
            return out;
        }
        let tc = &self.touches[&id];
        if !self.panning {
            let d = ((pos[0] - tc.start[0]).powi(2) + (pos[1] - tc.start[1]).powi(2)).sqrt();
            if d > self.slop {
                self.panning = true;
                if !self.multi {
                    out.push(Gesture::Cancel);
                }
                out.push(Gesture::Pan {
                    delta: [pos[0] - tc.start[0], pos[1] - tc.start[1]],
                });
            }
        } else {
            out.push(Gesture::Pan {
                delta: [pos[0] - prev[0], pos[1] - prev[1]],
            });
        }
        self.samples.push((t, pos));
        let cutoff = t - 0.1;
        self.samples.retain(|s| s.0 >= cutoff);
        out
    }

    pub fn up(&mut self, id: u64, pos: [f32; 2], t: f64) -> Vec<Gesture> {
        let mut out = Vec::new();
        let Some(tc) = self.touches.remove(&id) else {
            return out;
        };
        if !self.touches.is_empty() {
            // pinch -> one finger: continue as a pan from the remaining finger
            self.pinch_ref = None;
            self.panning = true;
            self.samples.clear();
            return out;
        }
        if !self.multi && !self.panning && t - tc.t0 < TAP_MAX_S {
            if let Some((p, lt)) = self.last_tap {
                let d = ((p[0] - pos[0]).powi(2) + (p[1] - pos[1]).powi(2)).sqrt();
                if t - lt < DOUBLE_TAP_S && d < self.slop * 4.0 {
                    out.push(Gesture::DoubleTap { pos });
                    self.last_tap = None;
                    out.push(Gesture::Up { pos });
                    return out;
                }
            }
            out.push(Gesture::Tap { pos });
            self.last_tap = Some((pos, t));
        } else if self.panning && !self.multi {
            self.samples.push((t, pos));
            if let (Some(a), Some(b)) = (self.samples.first(), self.samples.last()) {
                let dt = (b.0 - a.0) as f32;
                if dt > 0.008 {
                    out.push(Gesture::Fling {
                        velocity: [(b.1[0] - a.1[0]) / dt, (b.1[1] - a.1[1]) / dt],
                    });
                }
            }
        } else if !self.multi {
            out.push(Gesture::Cancel);
        }
        out.push(Gesture::Up { pos });
        out
    }

    /// Abort everything (e.g. window lost focus or touch cancelled by the OS).
    pub fn cancel_all(&mut self) -> Vec<Gesture> {
        let had = !self.touches.is_empty();
        self.touches.clear();
        self.panning = false;
        self.multi = false;
        self.pinch_ref = None;
        if had {
            vec![Gesture::Cancel]
        } else {
            vec![]
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tap_and_double_tap() {
        let mut g = Gestures::new(1.0);
        g.down(1, [10.0, 10.0], 0.0);
        let e = g.up(1, [11.0, 10.0], 0.1);
        assert!(e.contains(&Gesture::Tap { pos: [11.0, 10.0] }));
        g.down(1, [12.0, 10.0], 0.2);
        let e = g.up(1, [12.0, 10.0], 0.25);
        assert!(e.iter().any(|x| matches!(x, Gesture::DoubleTap { .. })));
    }

    #[test]
    fn slow_press_is_not_a_tap() {
        let mut g = Gestures::new(1.0);
        g.down(1, [10.0, 10.0], 0.0);
        let e = g.up(1, [10.0, 10.0], 1.0);
        assert!(!e.iter().any(|x| matches!(x, Gesture::Tap { .. })));
    }

    #[test]
    fn drag_pans_and_flings() {
        let mut g = Gestures::new(1.0);
        g.down(1, [0.0, 0.0], 0.0);
        let mut total = [0.0f32; 2];
        let mut cancelled = false;
        for i in 1..=10 {
            for e in g.moved(1, [i as f32 * 10.0, 0.0], i as f64 * 0.01) {
                match e {
                    Gesture::Pan { delta } => {
                        total[0] += delta[0];
                        total[1] += delta[1];
                    }
                    Gesture::Cancel => cancelled = true,
                    _ => {}
                }
            }
        }
        assert!(cancelled);
        assert!((total[0] - 100.0).abs() < 1e-3);
        let e = g.up(1, [100.0, 0.0], 0.11);
        let v = e
            .iter()
            .find_map(|x| {
                if let Gesture::Fling { velocity } = x {
                    Some(*velocity)
                } else {
                    None
                }
            })
            .unwrap();
        assert!(v[0] > 500.0, "{v:?}");
        assert!(!e.iter().any(|x| matches!(x, Gesture::Tap { .. })));
    }

    #[test]
    fn pinch_zooms_around_centroid() {
        let mut g = Gestures::new(1.0);
        g.down(1, [100.0, 100.0], 0.0);
        g.down(2, [200.0, 100.0], 0.01);
        let e = g.moved(2, [300.0, 100.0], 0.02);
        let z = e
            .iter()
            .find_map(|x| {
                if let Gesture::Zoom { factor, .. } = x {
                    Some(*factor)
                } else {
                    None
                }
            })
            .unwrap();
        assert!((z - 2.0).abs() < 1e-4);
        let up = g.up(2, [300.0, 100.0], 0.03);
        assert!(up.is_empty());
        let e = g.up(1, [100.0, 100.0], 0.04);
        assert!(!e.iter().any(|x| matches!(x, Gesture::Tap { .. })));
    }
}

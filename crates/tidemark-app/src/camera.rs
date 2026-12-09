//! Map camera: pan, pinch zoom, fling inertia and animated zoom.

use tidemark_core::index::wrap_x;
use tidemark_core::projection::{world_y_range, WORLD_W};

#[derive(Clone, Debug)]
pub struct Camera {
    /// Map-space point at the viewport centre.
    pub center: [f32; 2],
    /// Physical pixels per map unit.
    pub zoom: f32,
    /// Viewport in physical pixels.
    pub viewport: [f32; 2],
    /// Physical pixels per logical pixel.
    pub dpr: f32,
    /// Fling velocity in map units per second.
    velocity: [f32; 2],
    /// Running zoom/move animation.
    zoom_anim: Option<ZoomAnim>,
}

#[derive(Clone, Debug)]
struct ZoomAnim {
    from: f32,
    to: f32,
    anchor_px: [f32; 2],
    anchor_map: [f32; 2],
    t: f32,
    dur: f32,
    /// Slide the anchor to the viewport centre while zooming.
    slide: bool,
}

impl Camera {
    pub fn new(viewport: [f32; 2], dpr: f32) -> Camera {
        let mut c = Camera {
            center: [12.0, -55.0],
            zoom: 1.0,
            viewport,
            dpr,
            velocity: [0.0; 2],
            zoom_anim: None,
        };
        c.zoom = c.min_zoom() * 3.0;
        c.clamp();
        c
    }

    pub fn min_zoom(&self) -> f32 {
        let (top, bottom) = world_y_range();
        let h = (bottom - top) * 0.82;
        (self.viewport[1] / h).max(self.viewport[0] / (WORLD_W * 1.6))
    }

    pub fn max_zoom(&self) -> f32 {
        420.0 * self.dpr
    }

    /// Map units per physical pixel.
    pub fn upp(&self) -> f32 {
        1.0 / self.zoom
    }

    pub fn set_viewport(&mut self, viewport: [f32; 2], dpr: f32) {
        self.viewport = viewport;
        self.dpr = dpr;
        self.clamp();
    }

    pub fn to_map(&self, s: [f32; 2]) -> [f32; 2] {
        [
            (s[0] - self.viewport[0] * 0.5) / self.zoom + self.center[0],
            (s[1] - self.viewport[1] * 0.5) / self.zoom + self.center[1],
        ]
    }

    pub fn to_screen(&self, p: [f32; 2]) -> [f32; 2] {
        [
            (p[0] - self.center[0]) * self.zoom + self.viewport[0] * 0.5,
            (p[1] - self.center[1]) * self.zoom + self.viewport[1] * 0.5,
        ]
    }

    /// Visible map rectangle `[min_x, min_y, max_x, max_y]` (unwrapped).
    pub fn visible(&self) -> [f32; 4] {
        let a = self.to_map([0.0, 0.0]);
        let b = self.to_map(self.viewport);
        [a[0], a[1], b[0], b[1]]
    }

    /// Range of world copies `k` (offset `k * 360`) that intersect the view.
    pub fn wrap_range(&self) -> (i32, i32) {
        let v = self.visible();
        let k0 = ((v[0] + 180.0) / WORLD_W).floor() as i32;
        let k1 = ((v[2] + 180.0) / WORLD_W).floor() as i32;
        (k0, k1.max(k0))
    }

    pub fn pan_px(&mut self, d: [f32; 2]) {
        self.zoom_anim = None;
        self.center[0] -= d[0] / self.zoom;
        self.center[1] -= d[1] / self.zoom;
        self.clamp();
    }

    /// Zoom by `factor` keeping the screen point `at` fixed.
    pub fn zoom_at(&mut self, at: [f32; 2], factor: f32) {
        self.zoom_anim = None;
        let before = self.to_map(at);
        self.zoom = (self.zoom * factor).clamp(self.min_zoom(), self.max_zoom());
        let after = self.to_map(at);
        self.center[0] += before[0] - after[0];
        self.center[1] += before[1] - after[1];
        self.clamp();
    }

    pub fn fling(&mut self, v_px: [f32; 2]) {
        let max = 6000.0 * self.dpr;
        let len = (v_px[0] * v_px[0] + v_px[1] * v_px[1]).sqrt();
        let k = if len > max { max / len } else { 1.0 };
        self.velocity = [-v_px[0] * k / self.zoom, -v_px[1] * k / self.zoom];
    }

    pub fn stop(&mut self) {
        self.velocity = [0.0; 2];
        self.zoom_anim = None;
    }

    /// Smoothly zoom by `factor` around a screen point.
    pub fn animate_zoom(&mut self, at: [f32; 2], factor: f32, dur: f32) {
        let to = (self.zoom * factor).clamp(self.min_zoom(), self.max_zoom());
        self.velocity = [0.0; 2];
        self.zoom_anim = Some(ZoomAnim {
            from: self.zoom,
            to,
            anchor_px: at,
            anchor_map: self.to_map(at),
            t: 0.0,
            dur,
            slide: false,
        });
    }

    /// Smoothly move so that `p` is centred with the given zoom.
    pub fn animate_to(&mut self, p: [f32; 2], zoom: f32, dur: f32) {
        let at = self.to_screen(p);
        self.velocity = [0.0; 2];
        self.zoom_anim = Some(ZoomAnim {
            from: self.zoom,
            to: zoom.clamp(self.min_zoom(), self.max_zoom()),
            anchor_px: at,
            anchor_map: p,
            t: 0.0,
            dur,
            slide: true,
        });
    }

    pub fn is_animating(&self) -> bool {
        self.zoom_anim.is_some() || self.velocity != [0.0, 0.0]
    }

    /// Advance animations. Returns true if the camera moved.
    pub fn tick(&mut self, dt: f32) -> bool {
        let mut moved = false;
        if let Some(mut a) = self.zoom_anim.take() {
            let t = (a.t + dt).min(a.dur);
            let k = ease_out_cubic(t / a.dur);
            self.zoom = a.from * (a.to / a.from).powf(k);
            let anchor_px = if a.slide {
                let c = [self.viewport[0] * 0.5, self.viewport[1] * 0.5];
                [
                    a.anchor_px[0] + (c[0] - a.anchor_px[0]) * k,
                    a.anchor_px[1] + (c[1] - a.anchor_px[1]) * k,
                ]
            } else {
                a.anchor_px
            };
            // keep anchor_map under anchor_px
            self.center[0] = a.anchor_map[0] - (anchor_px[0] - self.viewport[0] * 0.5) / self.zoom;
            self.center[1] = a.anchor_map[1] - (anchor_px[1] - self.viewport[1] * 0.5) / self.zoom;
            self.clamp();
            moved = true;
            if t < a.dur {
                a.t = t;
                self.zoom_anim = Some(a);
            }
        }
        let speed = (self.velocity[0].powi(2) + self.velocity[1].powi(2)).sqrt() * self.zoom;
        if speed > 8.0 * self.dpr {
            self.center[0] += self.velocity[0] * dt;
            self.center[1] += self.velocity[1] * dt;
            let decay = (-4.5 * dt).exp();
            self.velocity = [self.velocity[0] * decay, self.velocity[1] * decay];
            self.clamp();
            moved = true;
        } else {
            self.velocity = [0.0; 2];
        }
        moved
    }

    fn clamp(&mut self) {
        self.zoom = self.zoom.clamp(self.min_zoom(), self.max_zoom());
        self.center[0] = wrap_x(self.center[0]);
        let (top, bottom) = world_y_range();
        let half_h = self.viewport[1] * 0.5 / self.zoom;
        let lo = top + half_h - 10.0;
        let hi = bottom - half_h + 10.0;
        self.center[1] = if lo > hi {
            (top + bottom) * 0.5
        } else {
            self.center[1].clamp(lo, hi)
        };
    }
}

pub fn ease_out_cubic(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(3)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn screen_map_roundtrip_and_zoom_anchor() {
        let mut c = Camera::new([1080.0, 2400.0], 3.0);
        let p = c.to_map([300.0, 700.0]);
        let s = c.to_screen(p);
        assert!((s[0] - 300.0).abs() < 1e-3 && (s[1] - 700.0).abs() < 1e-3);
        c.zoom_at([300.0, 700.0], 2.0);
        let s2 = c.to_screen(p);
        assert!(
            (s2[0] - 300.0).abs() < 0.5 && (s2[1] - 700.0).abs() < 0.5,
            "{s2:?}"
        );
    }

    #[test]
    fn zoom_is_clamped_and_center_wraps() {
        let mut c = Camera::new([1080.0, 2400.0], 3.0);
        c.zoom_at([0.0, 0.0], 1e-6);
        assert_eq!(c.zoom, c.min_zoom());
        c.zoom_at([0.0, 0.0], 1e9);
        assert_eq!(c.zoom, c.max_zoom());
        c.pan_px([-1e7, 0.0]);
        assert!(c.center[0] >= -180.0 && c.center[0] < 180.0);
    }

    #[test]
    fn fling_decays() {
        let mut c = Camera::new([1080.0, 2400.0], 3.0);
        c.fling([3000.0, 0.0]);
        let x0 = c.center[0];
        let mut n = 0;
        while c.tick(1.0 / 60.0) {
            n += 1;
            assert!(n < 600);
        }
        assert_ne!(c.center[0], x0);
    }

    #[test]
    fn animated_zoom_finishes_at_target() {
        let mut c = Camera::new([1080.0, 2400.0], 3.0);
        let z = c.zoom;
        c.animate_zoom([540.0, 1200.0], 2.0, 0.3);
        for _ in 0..40 {
            c.tick(1.0 / 60.0);
        }
        assert!((c.zoom - z * 2.0).abs() / z < 1e-3);
        assert!(!c.is_animating());
    }
}

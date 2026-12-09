//! Springs and tweens for UI motion.

/// Critically-damped-ish spring towards a target.
#[derive(Clone, Copy, Debug)]
pub struct Spring {
    pub value: f32,
    pub velocity: f32,
    pub target: f32,
    pub stiffness: f32,
    pub damping: f32,
}

impl Spring {
    pub fn new(v: f32) -> Spring {
        Spring {
            value: v,
            velocity: 0.0,
            target: v,
            stiffness: 420.0,
            damping: 32.0,
        }
    }

    pub fn snappy(v: f32) -> Spring {
        Spring {
            stiffness: 700.0,
            damping: 42.0,
            ..Spring::new(v)
        }
    }

    /// Advance; returns true while still moving.
    pub fn step(&mut self, dt: f32) -> bool {
        // semi-implicit Euler in small sub-steps for stability
        let n = ((dt / 0.004).ceil() as usize).clamp(1, 32);
        let h = dt / n as f32;
        for _ in 0..n {
            let a = self.stiffness * (self.target - self.value) - self.damping * self.velocity;
            self.velocity += a * h;
            self.value += self.velocity * h;
        }
        if (self.target - self.value).abs() < 1e-3 && self.velocity.abs() < 1e-2 {
            self.value = self.target;
            self.velocity = 0.0;
            false
        } else {
            true
        }
    }

    pub fn settled(&self) -> bool {
        self.value == self.target && self.velocity == 0.0
    }
}

/// Linear time tween 0..1 with an easing applied on read.
#[derive(Clone, Copy, Debug)]
pub struct Tween {
    pub t: f32,
    pub dur: f32,
}

impl Tween {
    pub fn new(dur: f32) -> Tween {
        Tween { t: 0.0, dur }
    }
    pub fn done(dur: f32) -> Tween {
        Tween { t: dur, dur }
    }
    pub fn step(&mut self, dt: f32) -> bool {
        if self.t >= self.dur {
            return false;
        }
        self.t = (self.t + dt).min(self.dur);
        true
    }
    pub fn linear(&self) -> f32 {
        if self.dur <= 0.0 {
            1.0
        } else {
            (self.t / self.dur).clamp(0.0, 1.0)
        }
    }
    pub fn eased(&self) -> f32 {
        crate::camera::ease_out_cubic(self.linear())
    }
    pub fn running(&self) -> bool {
        self.t < self.dur
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spring_settles_on_target() {
        let mut s = Spring::new(0.0);
        s.target = 1.0;
        let mut frames = 0;
        while s.step(1.0 / 60.0) {
            frames += 1;
            assert!(frames < 240, "spring never settled");
        }
        assert_eq!(s.value, 1.0);
        assert!(s.settled());
    }

    #[test]
    fn tween_progresses() {
        let mut t = Tween::new(0.2);
        assert!(t.step(0.1));
        assert!((t.linear() - 0.5).abs() < 1e-6);
        t.step(1.0);
        assert!(!t.running());
        assert_eq!(t.eased(), 1.0);
    }
}

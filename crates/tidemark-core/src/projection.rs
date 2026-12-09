//! Miller cylindrical projection.
//!
//! Chosen over Mercator because it is finite at the poles (Antarctica and the
//! Arctic islands stay on the map) while mid-latitudes look Mercator-like.
//! Map units: x = longitude in degrees (-180..180), y = -Miller(lat) expressed
//! in degrees, i.e. north is up on screen and y grows southwards.

/// World width in map units (one full turn of longitude).
pub const WORLD_W: f32 = 360.0;

/// Miller y (in degrees) for latitude in degrees; positive northwards.
pub fn miller_deg(lat: f64) -> f64 {
    let phi = lat.clamp(-90.0, 90.0).to_radians();
    let y = 1.25 * (std::f64::consts::FRAC_PI_4 + 0.4 * phi).tan().ln();
    y.to_degrees()
}

/// Inverse of [`miller_deg`].
pub fn inv_miller_deg(y: f64) -> f64 {
    let yr = y.to_radians();
    (2.5 * ((0.8 * yr).exp().atan() - std::f64::consts::FRAC_PI_4)).to_degrees()
}

/// Project lon/lat (degrees) to map space.
pub fn project(lon: f64, lat: f64) -> [f64; 2] {
    [lon, -miller_deg(lat)]
}

/// Unproject map space to lon/lat (degrees).
pub fn unproject(p: [f64; 2]) -> [f64; 2] {
    [p[0], inv_miller_deg(-p[1])]
}

/// Top and bottom of the projected world (y of +90 and -90 latitude).
pub fn world_y_range() -> (f32, f32) {
    (-miller_deg(90.0) as f32, -miller_deg(-90.0) as f32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip() {
        for lat in [-89.0, -60.0, -10.0, 0.0, 33.3, 55.75, 80.0] {
            let p = project(37.6, lat);
            let q = unproject(p);
            assert!((q[1] - lat).abs() < 1e-9, "{lat} -> {:?}", q);
            assert_eq!(q[0], 37.6);
        }
    }

    #[test]
    fn poles_are_finite() {
        let (top, bottom) = world_y_range();
        assert!(top.is_finite() && bottom.is_finite());
        assert!(top < 0.0 && bottom > 0.0);
        assert!((top + bottom).abs() < 1e-3);
    }
}

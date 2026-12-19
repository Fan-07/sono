//! Sono's spectrogram palette: monochrome ink that ends in a red hot point.
//! Quiet is black, louder climbs through greys to white, and only the very loudest
//! cells turn red, so your eye goes to what matters.

const DARK: &[(f32, [u8; 3])] = &[
    (0.00, [0, 0, 0]),
    (0.30, [24, 24, 26]),
    (0.55, [88, 88, 92]),
    (0.78, [178, 178, 182]),
    (0.92, [244, 244, 244]),
    (1.00, [255, 59, 48]),
];

const LIGHT: &[(f32, [u8; 3])] = &[
    (0.00, [255, 255, 255]),
    (0.30, [236, 236, 238]),
    (0.55, [170, 170, 174]),
    (0.78, [84, 84, 88]),
    (0.92, [16, 16, 18]),
    (1.00, [215, 25, 33]),
];

fn ramp(stops: &[(f32, [u8; 3])], t: f32) -> [u8; 3] {
    let t = t.clamp(0.0, 1.0);
    for w in stops.windows(2) {
        let (a, ca) = w[0];
        let (b, cb) = w[1];
        if t <= b {
            let f = (t - a) / (b - a);
            return std::array::from_fn(|i| {
                (ca[i] as f32 + (cb[i] as f32 - ca[i] as f32) * f).round() as u8
            });
        }
    }
    stops.last().unwrap().1
}

/// Colour for a level `t` in 0..1 on a dark background.
pub fn dark(t: f32) -> [u8; 3] {
    ramp(DARK, t)
}

/// Colour for a level `t` in 0..1 on a light background.
pub fn light(t: f32) -> [u8; 3] {
    ramp(LIGHT, t)
}

/// Map dBFS to 0..1 over `[floor, 0]`.
pub fn level(db: f32, floor: f32) -> f32 {
    ((db - floor) / -floor).clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    #[test]
    fn endpoints_and_monotonic_brightness() {
        assert_eq!(super::dark(0.0), [0, 0, 0]);
        assert_eq!(super::dark(1.0), [255, 59, 48]);
        assert_eq!(super::light(0.0), [255, 255, 255]);
        let lum = |c: [u8; 3]| c[0] as u32 + c[1] as u32 + c[2] as u32;
        let mut last = 0;
        for i in 0..=90 {
            let l = lum(super::dark(i as f32 / 100.0));
            assert!(l >= last);
            last = l;
        }
        assert_eq!(super::level(-40.0, -80.0), 0.5);
    }
}

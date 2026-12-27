//! Finds the beats in what's playing and says how hard each one hits, so the interface can move
//! with the music. Made to cost next to nothing: a loudness and a bass level per look, no
//! spectrum.

/// How many of the newest samples to hand to [`BeatFinder::look`].
pub const WINDOW: usize = 2048;
/// Beats closer together than this are one beat: the interface needs a moment to settle.
const APART: f32 = 0.24;

#[derive(Default)]
pub struct BeatFinder {
    /// The bass and everything, as they were over the last half second or so, and at the last look.
    usual: [f32; 2],
    before: [f32; 2],
    since: f32,
    /// How loud the song is around here, 0..1.
    loud: f32,
}

impl BeatFinder {
    /// `samples`: the newest mono samples, `dt`: seconds since the last look, `volume`: Sono's own
    /// volume, already in the samples (turning it down doesn't make a song calmer).
    /// On a beat: how hard it hits, from just above 0 (a soft song) to 1 (as intense as it gets).
    pub fn look(&mut self, samples: &[f32], sample_rate: u32, dt: f32, volume: f32) -> Option<f32> {
        self.since += dt;
        if samples.is_empty() || volume < 0.005 {
            return None;
        }
        // bass: two gentle low-pass filters at about 150 Hz
        let k = 1.0 - (-std::f32::consts::TAU * 150.0 / sample_rate as f32).exp();
        let (mut a, mut b, mut bass, mut all) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
        for &s in samples {
            a += k * (s - a);
            b += k * (a - b);
            bass += b * b;
            all += s * s;
        }
        let rms = |sum: f32| (sum / samples.len() as f32).sqrt() / volume;
        let now = [rms(bass), rms(all)];

        // -36 dB and under is hushed, -13 dB is a wall of sound
        let db = 20.0 * (now[1] + 1e-9).log10();
        let loud = ((db + 36.0) / 23.0).clamp(0.0, 1.0);
        self.loud += (loud - self.loud) * (dt / 0.8).min(1.0);

        // a beat: the bass (or, in songs without any, everything) jumps above its usual level
        let jump = |i: usize| if now[i] > self.before[i] * 1.12 { now[i] / (self.usual[i] + 1e-4) } else { 0.0 };
        let hit = jump(0).max(jump(1));
        let beat = hit > 1.35 && self.since >= APART && now[1] > 0.004;

        for i in 0..2 {
            self.usual[i] += (now[i] - self.usual[i]) * (dt / 0.45).min(1.0);
        }
        self.before = now;
        if !beat {
            return None;
        }
        self.since = 0.0;
        let punch = ((hit - 1.35) / 1.4).clamp(0.0, 1.0);
        Some((self.loud * (0.7 + 0.3 * punch)).clamp(0.05, 1.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: u32 = 44_100;

    /// Ten seconds of a kick drum twice a second over a soft chord.
    fn song(gain: f32, kick: f32) -> Vec<f32> {
        (0..RATE as usize * 10)
            .map(|i| {
                let t = i as f32 / RATE as f32;
                let into = t % 0.5;
                let drum = kick * (-into * 14.0).exp() * (std::f32::consts::TAU * 60.0 * into).sin();
                let chord = 0.08 * ((t * 1382.0).sin() + (t * 1741.0).sin());
                gain * (drum + chord)
            })
            .collect()
    }

    fn beats(song: &[f32], volume: f32) -> Vec<f32> {
        let hop = RATE as usize / 30;
        let mut f = BeatFinder::default();
        (WINDOW..song.len()).step_by(hop).filter_map(|i| f.look(&song[i - WINDOW..i], RATE, 1.0 / 30.0, volume)).collect()
    }

    fn mean(v: &[f32]) -> f32 {
        v.iter().sum::<f32>() / v.len().max(1) as f32
    }

    #[test]
    fn finds_every_kick_once() {
        let n = beats(&song(1.0, 0.8), 1.0).len();
        assert!((18..=21).contains(&n), "{n}");
    }

    #[test]
    fn intense_songs_hit_harder_than_soft_ones() {
        let (hard, soft) = (mean(&beats(&song(1.0, 0.9), 1.0)), mean(&beats(&song(0.08, 0.9), 1.0)));
        assert!(hard > 0.6 && soft < 0.25, "{hard} {soft}");
    }

    /// A wall of guitars and a bass that never stops, squashed as loud as records are.
    #[test]
    fn hears_the_drums_in_a_loud_dense_mix() {
        let mut seed = 7u32;
        let song: Vec<f32> = (0..RATE as usize * 10)
            .map(|i| {
                let t = i as f32 / RATE as f32;
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let noise = seed as f32 / u32::MAX as f32 * 2.0 - 1.0;
                let into = t % 0.5;
                let drum = 1.1 * (-into * 12.0).exp() * (std::f32::consts::TAU * 58.0 * into).sin();
                let bass = 0.22 * (std::f32::consts::TAU * 82.0 * t).sin();
                (1.4 * (drum + bass + 0.25 * noise)).tanh()
            })
            .collect();
        let b = beats(&song, 1.0);
        assert!((16..=24).contains(&b.len()) && mean(&b) > 0.65, "{} {}", b.len(), mean(&b));
    }

    #[test]
    fn the_volume_makes_no_difference() {
        let quiet = beats(&song(0.2, 0.8), 0.2);
        let full = beats(&song(1.0, 0.8), 1.0);
        assert_eq!(quiet.len(), full.len());
        assert!((mean(&quiet) - mean(&full)).abs() < 0.05);
    }

    #[test]
    fn nothing_jumps_in_silence_or_a_steady_tone() {
        assert!(beats(&vec![0.0; RATE as usize * 3], 1.0).is_empty());
        assert!(beats(&song(1.0, 0.0), 1.0).len() <= 1); // (the moment it starts)
    }
}

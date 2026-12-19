//! The tone modem. Data is written into a band of the spectrogram as a grid of dots:
//! every symbol (46 ms) the band holds 31 *pairs* of carriers, and in each pair either the
//! upper (1) or the lower (0) carrier sounds. Reading a bit only compares two neighbouring
//! carriers, so it doesn't care about volume, EQ or the loudness of the surrounding music.

use std::f64::consts::TAU;
use std::sync::Arc;

use realfft::{RealFftPlanner, RealToComplex};

/// Symbol length: 2048 samples at 44.1 kHz. Everything is defined in seconds and hertz so
/// that a file resampled to another rate still decodes.
pub const SYMBOL_SECONDS: f64 = 2048.0 / 44100.0;
pub const PAIRS: usize = 31;
pub const CARRIERS: usize = PAIRS * 2;
/// Carriers sit 3 DFT bins apart (64.6 Hz).
pub const SPACING_BINS: usize = 3;
pub const PREAMBLE_SYMBOLS: usize = 16;
/// Lower edge of the data band, tried in this order. 15 kHz is nearly inaudible; the lower
/// ones survive heavier compression but are easier to hear.
pub const BAND_PRESETS_HZ: [f64; 3] = [15000.0, 10000.0, 5000.0];

pub fn spacing_hz() -> f64 {
    SPACING_BINS as f64 / SYMBOL_SECONDS
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Band {
    /// DFT bin (of a one-symbol window) of the lowest carrier.
    pub first_bin: usize,
}

impl Band {
    pub fn from_low_hz(hz: f64) -> Band {
        Band {
            first_bin: (hz * SYMBOL_SECONDS).round() as usize,
        }
    }
    pub fn carrier_hz(&self, k: usize) -> f64 {
        (self.first_bin + SPACING_BINS * k) as f64 / SYMBOL_SECONDS
    }
    pub fn low_hz(&self) -> f64 {
        self.carrier_hz(0)
    }
    pub fn high_hz(&self) -> f64 {
        self.carrier_hz(CARRIERS - 1)
    }
    pub fn fits(&self, sample_rate: u32) -> bool {
        self.high_hz() + 2.0 * spacing_hz() < 0.49 * sample_rate as f64
    }
}

pub fn symbol_len(sample_rate: u32) -> usize {
    (SYMBOL_SECONDS * sample_rate as f64).round() as usize
}

/// Sample index where symbol `i` of a frame starting at `origin` begins.
pub fn symbol_start(origin: usize, i: usize, sample_rate: u32) -> usize {
    origin + (i as f64 * SYMBOL_SECONDS * sample_rate as f64).round() as usize
}

/// The fixed pseudo-random preamble that marks the start of every frame.
pub fn preamble() -> Vec<[bool; PAIRS]> {
    let mut lfsr: u16 = 0xACE1;
    (0..PREAMBLE_SYMBOLS)
        .map(|_| {
            let mut s = [false; PAIRS];
            for b in &mut s {
                let bit = (lfsr ^ (lfsr >> 2) ^ (lfsr >> 3) ^ (lfsr >> 5)) & 1;
                lfsr = (lfsr >> 1) | (bit << 15);
                *b = bit == 1;
            }
            s
        })
        .collect()
}

/// Add the tones for `symbols` to `out` (a mono track), frame starting at `origin`.
pub fn synthesize(
    out: &mut [f32],
    sample_rate: u32,
    band: Band,
    origin: usize,
    symbols: &[[bool; PAIRS]],
    amp: f32,
) {
    let sr = sample_rate as f64;
    // Fixed random-looking phases keep the summed tones from lining up into loud peaks.
    let phases: Vec<f64> = (0..CARRIERS)
        .map(|k| ((k * 7919 + 13) % 97) as f64 / 97.0 * TAU)
        .collect();
    for (i, sym) in symbols.iter().enumerate() {
        let s0 = symbol_start(origin, i, sample_rate);
        let s1 = symbol_start(origin, i + 1, sample_rate).min(out.len());
        if s0 >= s1 {
            break;
        }
        let len = s1 - s0;
        let ramp = (len as f64 * 0.08) as usize;
        for (p, &bit) in sym.iter().enumerate() {
            let k = 2 * p + bit as usize;
            let w = TAU * band.carrier_hz(k) / sr;
            for n in 0..len {
                // Tukey taper: soft edges so symbols don't click or smear across the band.
                let g = if n < ramp {
                    0.5 - 0.5 * (std::f64::consts::PI * n as f64 / ramp as f64).cos()
                } else if n >= len - ramp {
                    0.5 - 0.5 * (std::f64::consts::PI * (len - 1 - n) as f64 / ramp as f64).cos()
                } else {
                    1.0
                };
                out[s0 + n] += (amp as f64 * g * (w * (s0 + n) as f64 + phases[k]).sin()) as f32;
            }
        }
    }
}

/// Reads soft bits out of one-symbol windows.
pub struct Demod {
    pub n: usize,
    fft: Arc<dyn RealToComplex<f32>>,
    window: Vec<f32>,
    bins: Vec<usize>,
    buf: Vec<f32>,
    spec: Vec<realfft::num_complex::Complex<f32>>,
}

impl Demod {
    pub fn new(sample_rate: u32, band: Band) -> Demod {
        let n = symbol_len(sample_rate);
        let fft = RealFftPlanner::<f32>::new().plan_fft_forward(n);
        let bins = (0..CARRIERS)
            .map(|k| (band.carrier_hz(k) * n as f64 / sample_rate as f64).round() as usize)
            .collect();
        let spec = fft.make_output_vec();
        Demod {
            n,
            fft,
            window: crate::dsp::hann(n),
            bins,
            buf: vec![0.0; n],
            spec,
        }
    }

    /// Soft value per pair in -1..1 (positive = 1) for the window starting at `start`.
    pub fn soft(&mut self, x: &[f32], start: usize) -> [f32; PAIRS] {
        for i in 0..self.n {
            self.buf[i] = x.get(start + i).copied().unwrap_or(0.0) * self.window[i];
        }
        let _ = self.fft.process(&mut self.buf, &mut self.spec);
        let mut out = [0.0; PAIRS];
        for (p, o) in out.iter_mut().enumerate() {
            let lo = self.spec[self.bins[2 * p]].norm();
            let hi = self.spec[self.bins[2 * p + 1]].norm();
            *o = (hi - lo) / (hi + lo + 1e-9);
        }
        out
    }

    pub fn bits(&mut self, x: &[f32], start: usize) -> [bool; PAIRS] {
        self.soft(x, start).map(|v| v > 0.0)
    }

    /// How well the preamble matches at `origin`: about 1.0 for a clean frame, ~0 for music.
    pub fn preamble_score(
        &mut self,
        x: &[f32],
        origin: usize,
        sample_rate: u32,
        pre: &[[bool; PAIRS]],
    ) -> f32 {
        let mut total = 0.0;
        for (s, expect) in pre.iter().enumerate() {
            let soft = self.soft(x, symbol_start(origin, s, sample_rate));
            total += soft
                .iter()
                .zip(expect)
                .map(|(v, &e)| if e { *v } else { -*v })
                .sum::<f32>();
        }
        total / (pre.len() * PAIRS) as f32
    }
}

const DETECT_THRESHOLD: f32 = 0.45;

/// Find every frame start (sample index, score) in `x` for this band.
pub fn find_frames(x: &[f32], sample_rate: u32, band: Band) -> Vec<(usize, f32)> {
    let mut demod = Demod::new(sample_rate, band);
    let n = demod.n;
    let hop = (n / 8).max(1);
    if x.len() < n * PREAMBLE_SYMBOLS {
        return vec![];
    }
    let pre = preamble();
    let n_frames = (x.len() - n) / hop + 1;
    let soft: Vec<[f32; PAIRS]> = (0..n_frames).map(|j| demod.soft(x, j * hop)).collect();
    let per_symbol = (n as f64 / hop as f64).round() as usize;
    let span = per_symbol * PREAMBLE_SYMBOLS;
    let score = |j: usize| -> f32 {
        let mut t = 0.0;
        for (s, expect) in pre.iter().enumerate() {
            let Some(v) = soft.get(j + s * per_symbol) else {
                return 0.0;
            };
            t += v
                .iter()
                .zip(expect)
                .map(|(v, &e)| if e { *v } else { -*v })
                .sum::<f32>();
        }
        t / (PREAMBLE_SYMBOLS * PAIRS) as f32
    };
    let scores: Vec<f32> = (0..n_frames).map(score).collect();

    let mut found: Vec<(usize, f32)> = Vec::new();
    let mut j = 0;
    while j < n_frames {
        if scores[j] > DETECT_THRESHOLD {
            // best coarse position nearby
            let end = (j + per_symbol * 2).min(n_frames);
            let best = (j..end)
                .max_by(|&a, &b| scores[a].total_cmp(&scores[b]))
                .unwrap();
            // refine to a few samples with exact windows
            let coarse = best * hop;
            let step = (hop / 8).max(1);
            let lo = coarse.saturating_sub(hop);
            let (origin, sc) = (lo..=coarse + hop)
                .step_by(step)
                .map(|o| (o, demod.preamble_score(x, o, sample_rate, &pre)))
                .max_by(|a, b| a.1.total_cmp(&b.1))
                .unwrap();
            found.push((origin, sc));
            j = best + span;
        } else {
            j += 1;
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn band_presets_are_on_bins_and_fit() {
        let b = Band::from_low_hz(15000.0);
        assert!((b.low_hz() - 15000.0).abs() < 25.0);
        assert!(b.high_hz() < 19000.0);
        assert!(b.fits(44100) && b.fits(48000) && !b.fits(32000));
        assert!(Band::from_low_hz(5000.0).fits(22050));
    }

    #[test]
    fn preamble_is_balanced() {
        let ones: usize = preamble()
            .iter()
            .map(|s| s.iter().filter(|&&b| b).count())
            .sum();
        let total = PREAMBLE_SYMBOLS * PAIRS;
        assert!(
            ones > total * 2 / 5 && ones < total * 3 / 5,
            "{ones}/{total}"
        );
    }

    #[test]
    fn symbols_roundtrip_and_are_found() {
        for sr in [44100u32, 48000] {
            let band = Band::from_low_hz(15000.0);
            let mut x = vec![0.0f32; sr as usize * 3];
            let mut syms = preamble();
            let data: Vec<[bool; PAIRS]> = (0..20)
                .map(|i| std::array::from_fn(|p| (i * 31 + p * 7) % 3 == 0))
                .collect();
            syms.extend(&data);
            let origin = 12345;
            synthesize(&mut x, sr, band, origin, &syms, 0.01);
            let found = find_frames(&x, sr, band);
            assert_eq!(found.len(), 1, "sr {sr}: {found:?}");
            assert!(
                (found[0].0 as i64 - origin as i64).abs() < 40,
                "sr {sr}: {found:?}"
            );
            assert!(found[0].1 > 0.9);
            let mut d = Demod::new(sr, band);
            for (i, want) in data.iter().enumerate() {
                let got = d.bits(&x, symbol_start(found[0].0, PREAMBLE_SYMBOLS + i, sr));
                assert_eq!(&got, want, "sr {sr} symbol {i}");
            }
        }
    }

    #[test]
    fn noise_alone_is_not_detected() {
        let mut seed = 1u32;
        let x: Vec<f32> = (0..44100 * 5)
            .map(|_| {
                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                (seed >> 8) as f32 / (1u32 << 24) as f32 - 0.5
            })
            .collect();
        assert!(find_frames(&x, 44100, Band::from_low_hz(15000.0)).is_empty());
    }
}

//! Clearing regions of the spectrogram (time × frequency rectangles) before writing into
//! them, so the music underneath can't scramble the data or muddy the ink.

use realfft::RealFftPlanner;

#[derive(Clone, Copy, Debug)]
pub struct Rect {
    pub t0: f64,
    pub t1: f64,
    pub f0: f64,
    pub f1: f64,
}

/// Remove everything inside `rects` from one channel, via STFT with perfect reconstruction
/// (sqrt-Hann analysis/synthesis, 75% overlap). Outside the rectangles the audio is unchanged.
pub fn clear(x: &mut [f32], sample_rate: u32, rects: &[Rect]) {
    if rects.is_empty() || x.is_empty() {
        return;
    }
    const N: usize = 2048;
    const HOP: usize = N / 4;
    let sr = sample_rate as f64;
    let bin_hz = sr / N as f64;
    let mut planner = RealFftPlanner::<f32>::new();
    let fwd = planner.plan_fft_forward(N);
    let inv = planner.plan_fft_inverse(N);
    let win: Vec<f32> = crate::dsp::hann(N).iter().map(|w| w.sqrt()).collect();

    // pad N on both sides so every sample is covered by a full set of windows
    let mut padded = vec![0.0f32; x.len() + 2 * N];
    padded[N..N + x.len()].copy_from_slice(x);
    let mut out = vec![0.0f32; padded.len()];
    let mut buf = vec![0.0f32; N];
    let mut spec = fwd.make_output_vec();
    let frames = (padded.len() - N) / HOP + 1;
    for f in 0..frames {
        let s = f * HOP;
        let t = (s as f64 + N as f64 / 2.0 - N as f64) / sr; // frame centre, in original time
        let active: Vec<&Rect> = rects.iter().filter(|r| t >= r.t0 && t <= r.t1).collect();
        for i in 0..N {
            buf[i] = padded[s + i] * win[i];
        }
        if !active.is_empty() {
            let _ = fwd.process(&mut buf, &mut spec);
            for (k, c) in spec.iter_mut().enumerate() {
                let hz = k as f64 * bin_hz;
                for r in &active {
                    // 2-bin linear taper at the edges keeps the cut from ringing
                    let edge = 2.0 * bin_hz;
                    let g = if hz < r.f0 - edge || hz > r.f1 + edge {
                        1.0
                    } else if hz < r.f0 {
                        ((r.f0 - hz) / edge) as f32
                    } else if hz > r.f1 {
                        ((hz - r.f1) / edge) as f32
                    } else {
                        0.0
                    };
                    *c *= g;
                }
            }
            let _ = inv.process(&mut spec, &mut buf);
            for b in &mut buf {
                *b /= N as f32;
            }
        }
        for i in 0..N {
            out[s + i] += buf[i] * win[i];
        }
    }
    // sum of hann windows at 75% overlap is 2
    let len = x.len();
    for (d, s) in x.iter_mut().zip(&out[N..N + len]) {
        *d = s * 0.5;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(f: f64, n: usize) -> Vec<f32> {
        (0..n)
            .map(|i| (0.3 * (std::f64::consts::TAU * f * i as f64 / 44100.0).sin()) as f32)
            .collect()
    }

    #[test]
    fn untouched_outside_and_cleared_inside() {
        let n = 44100;
        let mut x: Vec<f32> = tone(1000.0, n)
            .iter()
            .zip(tone(16000.0, n))
            .map(|(a, b)| a + b)
            .collect();
        let original_low = tone(1000.0, n);
        clear(
            &mut x,
            44100,
            &[Rect {
                t0: -1.0,
                t1: 10.0,
                f0: 15000.0,
                f1: 17000.0,
            }],
        );
        let err: f32 = x[2048..n - 2048]
            .iter()
            .zip(&original_low[2048..n - 2048])
            .map(|(a, b)| (a - b).abs())
            .fold(0.0, f32::max);
        assert!(err < 1e-3, "residual {err}");
    }

    #[test]
    fn no_rects_means_identity() {
        let mut x = tone(440.0, 10000);
        let y = x.clone();
        clear(&mut x, 44100, &[]);
        assert_eq!(x, y);
    }
}

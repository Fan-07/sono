//! Spectrum analysis: live bands for visualizers, and whole-file spectrograms for the graph.

use std::sync::Arc;

use realfft::{RealFftPlanner, RealToComplex};

/// Periodic Hann window.
pub fn hann(n: usize) -> Vec<f32> {
    (0..n)
        .map(|i| (0.5 - 0.5 * (2.0 * std::f64::consts::PI * i as f64 / n as f64).cos()) as f32)
        .collect()
}

/// Folds one analysis window into `n_bands` log-spaced bands, scaled to 0..1 over a dB range.
pub struct BandMapper {
    pub n_fft: usize,
    pub sample_rate: u32,
    pub n_bands: usize,
    pub fmin: f32,
    pub fmax: f32,
    fft: Arc<dyn RealToComplex<f32>>,
    window: Vec<f32>,
    scale: f32,
    /// For each band: (first bin, last bin exclusive) or an interpolation point.
    bands: Vec<BandBins>,
    scratch_in: Vec<f32>,
    scratch_out: Vec<realfft::num_complex::Complex<f32>>,
}

enum BandBins {
    Range(usize, usize),
    Interp(usize, f32),
}

impl BandMapper {
    pub fn new(n_fft: usize, sample_rate: u32, fmin: f32, fmax: f32, n_bands: usize) -> Self {
        let n_bands = n_bands.max(1);
        let nyq = sample_rate as f32 / 2.0;
        let fmax = fmax.min(nyq);
        let fmin = fmin.max(1.0).min(fmax - 1.0);
        let bin_hz = sample_rate as f32 / n_fft as f32;
        let n_bins = n_fft / 2 + 1;
        let ratio = (fmax / fmin).powf(1.0 / n_bands as f32);
        let bands = (0..n_bands)
            .map(|i| {
                let lo = fmin * ratio.powi(i as i32);
                let hi = lo * ratio;
                let b0 = (lo / bin_hz).ceil() as usize;
                let b1 = ((hi / bin_hz).ceil() as usize).min(n_bins);
                if b1 > b0 {
                    BandBins::Range(b0, b1)
                } else {
                    // Narrower than one FFT bin (the bass end): interpolate at the band centre
                    // instead of repeating the nearest bin, so low bars stay distinct.
                    let c = (lo * hi).sqrt() / bin_hz;
                    let i0 = (c.floor() as usize).min(n_bins - 2);
                    BandBins::Interp(i0, c - i0 as f32)
                }
            })
            .collect();
        let window = hann(n_fft);
        let scale = 2.0 / window.iter().sum::<f32>();
        let fft = RealFftPlanner::<f32>::new().plan_fft_forward(n_fft);
        let scratch_out = fft.make_output_vec();
        Self {
            n_fft,
            sample_rate,
            n_bands,
            fmin,
            fmax,
            fft,
            window,
            scale,
            bands,
            scratch_in: vec![0.0; n_fft],
            scratch_out,
        }
    }

    /// `frame`: the newest mono samples (zero-padded at the front if short).
    /// Returns values in 0..1, where 0 is `floor_db` and 1 is 0 dBFS.
    pub fn magnitudes(&mut self, frame: &[f32], floor_db: f32) -> Vec<f32> {
        let n = self.n_fft;
        let take = frame.len().min(n);
        self.scratch_in.fill(0.0);
        for (i, &s) in frame[frame.len() - take..].iter().enumerate() {
            let j = n - take + i;
            self.scratch_in[j] = s * self.window[j];
        }
        let _ = self
            .fft
            .process(&mut self.scratch_in, &mut self.scratch_out);
        let mag: Vec<f32> = self
            .scratch_out
            .iter()
            .map(|c| c.norm() * self.scale)
            .collect();
        self.bands
            .iter()
            .map(|b| {
                let v = match *b {
                    BandBins::Range(a, z) => mag[a..z].iter().cloned().fold(0.0, f32::max),
                    BandBins::Interp(i, w) => mag[i] + (mag[i + 1] - mag[i]) * w,
                };
                let db = 20.0 * (v + 1e-12).log10();
                ((db - floor_db) / -floor_db).clamp(0.0, 1.0)
            })
            .collect()
    }
}

/// Fast-attack / gravity-decay motion with falling peak caps.
pub struct Smoother {
    pub values: Vec<f32>,
    pub peaks: Vec<f32>,
    age: Vec<f32>,
    pub fall_rate: f32,
    pub peak_hold: f32,
    pub peak_fall: f32,
}

impl Smoother {
    pub fn new(n: usize) -> Self {
        Self {
            values: vec![0.0; n],
            peaks: vec![0.0; n],
            age: vec![0.0; n],
            fall_rate: 1.6,
            peak_hold: 0.45,
            peak_fall: 0.7,
        }
    }

    #[allow(clippy::needless_range_loop)] // newer clippy nags; four arrays in step read clearer indexed
    pub fn update(&mut self, target: &[f32], dt: f32) -> &[f32] {
        let dt = dt.clamp(0.0, 0.1);
        if target.len() != self.values.len() {
            *self = Smoother::new(target.len());
        }
        for i in 0..target.len() {
            self.values[i] = target[i].max(self.values[i] - self.fall_rate * dt);
            if self.values[i] >= self.peaks[i] {
                self.peaks[i] = self.values[i];
                self.age[i] = 0.0;
            } else {
                self.age[i] += dt;
                if self.age[i] > self.peak_hold {
                    self.peaks[i] = (self.peaks[i] - self.peak_fall * dt).max(self.values[i]);
                }
            }
        }
        &self.values
    }
}

/// A whole-file spectrogram: `cols` time columns × `bins` linear frequency bins, in dBFS.
#[derive(Clone, Debug, serde::Serialize)]
pub struct Spectrogram {
    pub sample_rate: u32,
    pub start: f64,
    pub end: f64,
    pub cols: usize,
    pub bins: usize,
    /// Column-major: `db[col * bins + bin]`. Bin 0 is 0 Hz, the last bin is Nyquist.
    pub db: Vec<f32>,
}

impl Spectrogram {
    pub fn max_hz(&self) -> f64 {
        self.sample_rate as f64 / 2.0
    }
    pub fn at(&self, col: usize, bin: usize) -> f32 {
        self.db[col * self.bins + bin]
    }
}

/// Spectrogram of `mono[start..end]` (seconds) pooled into at most `max_cols` columns.
/// Every sample is analysed (hop = n_fft/4); columns take the loudest frame they cover, so
/// short events are never skipped however far you zoom out.
pub fn spectrogram(
    mono: &[f32],
    sample_rate: u32,
    start: f64,
    end: f64,
    n_fft: usize,
    max_cols: usize,
) -> Spectrogram {
    let sr = sample_rate as f64;
    let a = ((start.max(0.0) * sr) as usize).min(mono.len());
    let z = ((end * sr) as usize).clamp(a, mono.len());
    let hop = (n_fft / 4).max(1);
    let n_frames = ((z - a) / hop).max(1);
    let cols = n_frames.min(max_cols.max(1));
    let bins = n_fft / 2 + 1;
    let fft = RealFftPlanner::<f32>::new().plan_fft_forward(n_fft);
    let window = hann(n_fft);
    let scale = 2.0 / window.iter().sum::<f32>();
    let mut buf = vec![0.0f32; n_fft];
    let mut out = fft.make_output_vec();
    let mut pooled = vec![0.0f32; cols * bins];
    for f in 0..n_frames {
        let centre = a + f * hop;
        let s0 = centre as isize - (n_fft / 2) as isize;
        for (i, b) in buf.iter_mut().enumerate() {
            let idx = s0 + i as isize;
            *b = if idx >= 0 && (idx as usize) < mono.len() {
                mono[idx as usize] * window[i]
            } else {
                0.0
            };
        }
        let _ = fft.process(&mut buf, &mut out);
        let col = f * cols / n_frames;
        let dst = &mut pooled[col * bins..(col + 1) * bins];
        for (d, c) in dst.iter_mut().zip(&out) {
            *d = d.max(c.norm() * scale);
        }
    }
    let db = pooled.iter().map(|&m| 20.0 * (m + 1e-9).log10()).collect();
    Spectrogram {
        sample_rate,
        start: a as f64 / sr,
        end: z as f64 / sr,
        cols,
        bins,
        db,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine(f: f32, sr: u32, secs: f32, amp: f32) -> Vec<f32> {
        (0..(sr as f32 * secs) as usize)
            .map(|i| amp * (2.0 * std::f32::consts::PI * f * i as f32 / sr as f32).sin())
            .collect()
    }

    #[test]
    fn full_scale_sine_reads_near_top_in_the_right_band() {
        let mut m = BandMapper::new(4096, 44100, 20.0, 16000.0, 64);
        let mags = m.magnitudes(&sine(1000.0, 44100, 0.2, 1.0), -75.0);
        let best = mags
            .iter()
            .cloned()
            .enumerate()
            .fold((0, 0.0), |a, (i, v)| if v > a.1 { (i, v) } else { a });
        let expected = ((1000.0f32 / 20.0).ln() / (16000.0f32 / 20.0).ln() * 64.0) as usize;
        assert!(best.1 > 0.95, "peak {}", best.1);
        assert!((best.0 as i32 - expected as i32).abs() <= 1);
    }

    #[test]
    fn silence_is_zero_and_short_frames_work() {
        let mut m = BandMapper::new(4096, 44100, 20.0, 16000.0, 32);
        assert!(m.magnitudes(&[0.0; 4096], -75.0).iter().all(|&v| v == 0.0));
        assert_eq!(m.magnitudes(&[0.1; 10], -75.0).len(), 32);
        assert_eq!(m.magnitudes(&[], -75.0).len(), 32);
    }

    #[test]
    fn bass_bands_are_interpolated_not_duplicated() {
        let mut m = BandMapper::new(4096, 44100, 20.0, 16000.0, 120);
        let mut s = sine(45.0, 44100, 0.2, 0.5);
        for (a, b) in s.iter_mut().zip(sine(5000.0, 44100, 0.2, 0.1)) {
            *a += b;
        }
        let mags = m.magnitudes(&s, -75.0);
        let low = &mags[..20];
        let dupes = low.windows(2).filter(|w| w[0] == w[1]).count();
        assert!(dupes < 3, "{dupes} duplicated neighbours: {low:?}");
    }

    #[test]
    fn smoother_attacks_instantly_and_falls_with_peak_hold() {
        let mut s = Smoother::new(1);
        assert_eq!(s.update(&[1.0], 0.016)[0], 1.0);
        let v = s.update(&[0.0], 0.05)[0];
        assert!(v > 0.9 && v < 1.0);
        assert_eq!(s.peaks[0], 1.0);
        for _ in 0..40 {
            s.update(&[0.0], 0.05);
        }
        assert_eq!(s.values[0], 0.0);
        assert!(s.peaks[0] < 1.0);
    }

    #[test]
    fn spectrogram_finds_a_tone_and_pools_columns() {
        let mut x = vec![0.0f32; 44100 * 2];
        x.extend(sine(3000.0, 44100, 0.05, 0.5)); // a 50 ms blip at the end
        let sg = spectrogram(&x, 44100, 0.0, 10.0, 2048, 50);
        assert!(sg.cols <= 50 && sg.bins == 1025);
        let bin = (3000.0 / (44100.0 / 2048.0)) as usize;
        let last = sg.cols - 1;
        assert!(
            sg.at(last, bin) > -12.0,
            "blip lost in pooling: {}",
            sg.at(last, bin)
        );
        assert!(sg.at(0, bin) < -100.0);
    }
}

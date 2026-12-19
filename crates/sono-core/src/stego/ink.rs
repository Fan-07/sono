//! "Ink": drawing text or a picture into the spectrogram so it can be *seen* in the graph.
//! Text is written in the dot-matrix font, each lit pixel a short tone burst that shows up
//! as a round dot.

use std::f64::consts::TAU;
use std::path::Path;

use super::notch::Rect;
use crate::Error;

#[derive(Clone, Debug)]
pub enum InkContent {
    Text(String),
    /// Brightness 0..1, row-major, top row first.
    Image {
        width: usize,
        height: usize,
        pixels: Vec<f32>,
    },
}

#[derive(Clone, Debug)]
pub struct Ink {
    pub content: InkContent,
    pub low_hz: f64,
    pub high_hz: f64,
    /// Where it starts, in seconds.
    pub start: f64,
    /// Seconds per pixel column.
    pub column_seconds: f64,
    /// Level of the loudest pixel, dBFS.
    pub level_db: f32,
}

impl Ink {
    pub fn text(text: &str) -> Ink {
        Ink {
            content: InkContent::Text(text.into()),
            low_hz: 8000.0,
            high_hz: 13500.0,
            start: 1.0,
            column_seconds: 0.12,
            level_db: -30.0,
        }
    }

    pub fn image(content: InkContent) -> Ink {
        Ink {
            content,
            low_hz: 6000.0,
            high_hz: 13500.0,
            start: 1.0,
            column_seconds: 0.04,
            level_db: -32.0,
        }
    }

    fn grid(&self) -> (usize, usize, Vec<f32>) {
        match &self.content {
            InkContent::Text(t) => {
                let rows = crate::font::render(t);
                let w = rows.first().map_or(0, Vec::len);
                (
                    w,
                    rows.len(),
                    rows.iter().flatten().map(|&b| b as u8 as f32).collect(),
                )
            }
            InkContent::Image {
                width,
                height,
                pixels,
            } => (*width, *height, pixels.clone()),
        }
    }

    pub fn duration(&self) -> f64 {
        self.grid().0 as f64 * self.column_seconds
    }

    pub fn rect(&self) -> Rect {
        let pad = (self.high_hz - self.low_hz) / 16.0;
        Rect {
            t0: self.start - 0.1,
            t1: self.start + self.duration() + 0.1,
            f0: self.low_hz - pad,
            f1: self.high_hz + pad,
        }
    }

    /// Add the ink to a mono track.
    pub fn draw(&self, out: &mut [f32], sample_rate: u32) {
        let (w, h, px) = self.grid();
        if w == 0 || h == 0 {
            return;
        }
        let sr = sample_rate as f64;
        let amp = 10f64.powf(self.level_db as f64 / 20.0);
        let row_hz = |y: usize| {
            if h == 1 {
                self.low_hz
            } else {
                self.high_hz - (self.high_hz - self.low_hz) * y as f64 / (h - 1) as f64
            }
        };
        let col = self.column_seconds * sr;
        let start = self.start * sr;
        let dots = matches!(self.content, InkContent::Text(_));
        for y in 0..h {
            let wv = TAU * row_hz(y) / sr;
            let phase = y as f64 * 1.7;
            if dots {
                // each lit pixel: a Gaussian burst -> a round dot on the graph
                for x in 0..w {
                    if px[y * w + x] <= 0.0 {
                        continue;
                    }
                    let centre = start + (x as f64 + 0.5) * col;
                    let sigma = col * 0.22;
                    let a = (centre - 3.0 * sigma).max(0.0) as usize;
                    let z = ((centre + 3.0 * sigma) as usize).min(out.len());
                    for (n, o) in out.iter_mut().enumerate().take(z).skip(a) {
                        let d = (n as f64 - centre) / sigma;
                        *o += (amp * (-0.5 * d * d).exp() * (wv * n as f64 + phase).sin()) as f32;
                    }
                }
            } else {
                // pictures: one continuous tone per row, brightness interpolated across columns
                let row_amp = amp / (h as f64).sqrt();
                let a = start as usize;
                let z = ((start + w as f64 * col) as usize).min(out.len());
                for (n, o) in out.iter_mut().enumerate().take(z).skip(a) {
                    let pos = (n as f64 - start) / col - 0.5;
                    let i0 = pos.floor().clamp(0.0, (w - 1) as f64) as usize;
                    let i1 = (i0 + 1).min(w - 1);
                    let fr = (pos - i0 as f64).clamp(0.0, 1.0);
                    let v = px[y * w + i0] as f64 * (1.0 - fr) + px[y * w + i1] as f64 * fr;
                    if v > 0.0 {
                        *o += (row_amp * v * v * (wv * n as f64 + phase).sin()) as f32;
                    }
                }
            }
        }
    }
}

/// Load a picture for ink, scaled to `rows` frequency rows.
pub fn load_image(path: &Path, rows: usize) -> Result<InkContent, Error> {
    let img =
        image::open(path).map_err(|e| Error::Unsupported(format!("{}: {e}", path.display())))?;
    let rows = rows.clamp(8, 128);
    let cols = ((img.width() as f64 / img.height().max(1) as f64) * rows as f64 * 1.5)
        .round()
        .clamp(8.0, 600.0) as u32;
    let g = img
        .resize_exact(cols, rows as u32, image::imageops::FilterType::Triangle)
        .to_luma8();
    let pixels = g.pixels().map(|p| p.0[0] as f32 / 255.0).collect();
    Ok(InkContent::Image {
        width: cols as usize,
        height: rows,
        pixels,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dsp::spectrogram;

    #[test]
    fn text_shows_up_as_dots_in_the_spectrogram() {
        let sr = 44100;
        let ink = Ink {
            start: 0.2,
            ..Ink::text("I")
        };
        let mut x = vec![0.0f32; sr as usize * 2];
        ink.draw(&mut x, sr);
        let sg = spectrogram(&x, sr, 0.0, 2.0, 2048, 400);
        // the 'I' stem: middle column, rows 1..5 lit; centre row frequency
        let mid_row_hz = ink.high_hz - (ink.high_hz - ink.low_hz) * 3.0 / 6.0;
        let bin = (mid_row_hz / (sr as f64 / 2048.0)).round() as usize;
        let stem_t = ink.start + 2.5 * ink.column_seconds;
        let col = ((stem_t / 2.0) * sg.cols as f64) as usize;
        let gap_col = ((ink.start + 0.5 * ink.column_seconds) / 2.0 * sg.cols as f64) as usize;
        assert!(
            sg.at(col, bin) > sg.at(gap_col, bin) + 20.0,
            "stem {} vs gap {}",
            sg.at(col, bin),
            sg.at(gap_col, bin)
        );
    }
}

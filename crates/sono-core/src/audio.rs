//! Decoding any supported file into interleaved f32 samples, and writing WAV.

use std::fs::File;
use std::path::Path;

use symphonia::core::codecs::audio::AudioDecoderOptions;
use symphonia::core::errors::Error as SymError;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, TrackType};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;

use crate::Error;

/// File extensions Sono can open.
pub const EXTENSIONS: &[&str] = &[
    "mp3", "flac", "wav", "wave", "ogg", "oga", "m4a", "mp4", "aac", "alac", "aif", "aiff", "caf",
    "mka", "mkv", "webm",
];

pub fn is_audio_path(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| EXTENSIONS.contains(&e.to_ascii_lowercase().as_str()))
}

/// Decoded audio: interleaved samples.
#[derive(Clone, Debug)]
pub struct Audio {
    pub sample_rate: u32,
    pub channels: usize,
    pub samples: Vec<f32>,
}

impl Audio {
    pub fn new(sample_rate: u32, channels: usize, samples: Vec<f32>) -> Self {
        Self { sample_rate, channels: channels.max(1), samples }
    }

    pub fn frames(&self) -> usize {
        self.samples.len() / self.channels
    }

    pub fn duration(&self) -> f64 {
        self.frames() as f64 / self.sample_rate as f64
    }

    /// Mono mix (mean of channels).
    pub fn mono(&self) -> Vec<f32> {
        if self.channels == 1 {
            return self.samples.clone();
        }
        let c = self.channels;
        self.samples.chunks_exact(c).map(|f| f.iter().sum::<f32>() / c as f32).collect()
    }

    /// Stereo copy: mono is duplicated, surround is downmixed.
    pub fn to_stereo(&self) -> Audio {
        let samples = match self.channels {
            2 => self.samples.clone(),
            1 => self.samples.iter().flat_map(|&s| [s, s]).collect(),
            c => self
                .samples
                .chunks_exact(c)
                .flat_map(|f| {
                    let m = f.iter().sum::<f32>() / c as f32;
                    [m, m]
                })
                .collect(),
        };
        Audio::new(self.sample_rate, 2, samples)
    }
}

/// Append interleaved `from`-channel audio to `out` as `to` channels: each frame is mixed
/// down to one value and copied to every output channel, except that stereo-from-mono and
/// the reverse keep their usual meaning.
fn remix_into(src: &[f32], from: usize, to: usize, out: &mut Vec<f32>) {
    for f in src.chunks_exact(from) {
        let m = f.iter().sum::<f32>() / from as f32;
        out.extend(std::iter::repeat_n(m, to));
    }
}

/// Decode a whole file into memory.
pub fn decode(path: &Path) -> Result<Audio, Error> {
    let file = File::open(path).map_err(|e| Error::Io(path.display().to_string(), e))?;
    let mss = MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(ext);
    }
    let unsupported = |why: String| Error::Unsupported(format!("{}: {why}", path.display()));

    let mut format = symphonia::default::get_probe()
        .probe(&hint, mss, FormatOptions::default(), MetadataOptions::default())
        .map_err(|e| unsupported(e.to_string()))?;
    let track = format
        .default_track(TrackType::Audio)
        .ok_or_else(|| unsupported("no audio track".into()))?;
    let params = track
        .codec_params
        .as_ref()
        .and_then(|p| p.audio())
        .ok_or_else(|| unsupported("no audio codec parameters".into()))?
        .clone();
    let track_id = track.id;
    let mut decoder = symphonia::default::get_codecs()
        .make_audio_decoder(&params, &AudioDecoderOptions::default())
        .map_err(|e| unsupported(e.to_string()))?;

    let mut rate = params.sample_rate.unwrap_or(0);
    let mut channels = params.channels.as_ref().map(|c| c.count()).unwrap_or(0);
    let mut samples: Vec<f32> = Vec::new();
    let mut chunk: Vec<f32> = Vec::new();

    loop {
        let packet = match format.next_packet() {
            Ok(Some(p)) => p,
            Ok(None) => break,
            Err(SymError::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => break,
            Err(SymError::ResetRequired) => break,
            Err(e) => return Err(unsupported(e.to_string())),
        };
        if packet.track_id != track_id {
            continue;
        }
        match decoder.decode(&packet) {
            Ok(buf) => {
                let (r, c) = (buf.spec().rate(), buf.spec().channels().count());
                if buf.frames() == 0 || c == 0 {
                    continue;
                }
                // the first sound decides the format; a stream that changes part way (spliced
                // files, radio rips) is made to fit instead of playing garbled
                if samples.is_empty() {
                    rate = r;
                    channels = c;
                } else if r != rate {
                    continue; // can't be blended in without resampling: rare, and skipped
                }
                chunk.resize(buf.samples_interleaved(), 0.0);
                buf.copy_to_slice_interleaved(&mut chunk);
                if c == channels {
                    samples.extend_from_slice(&chunk);
                } else {
                    remix_into(&chunk, c, channels, &mut samples);
                }
            }
            Err(SymError::DecodeError(_)) => continue, // skip a corrupt frame, keep going
            Err(e) => return Err(unsupported(e.to_string())),
        }
    }
    if samples.is_empty() || rate == 0 || channels == 0 {
        return Err(unsupported("contains no audio".into()));
    }
    Ok(Audio::new(rate, channels, samples))
}

/// Write 16-bit (`bits = 16`) or 32-bit float (`bits = 32`) WAV.
pub fn write_wav(path: &Path, audio: &Audio, bits: u16) -> Result<(), Error> {
    let io = |e: hound::Error| Error::Io(path.display().to_string(), std::io::Error::other(e));
    let float = bits == 32;
    let spec = hound::WavSpec {
        channels: audio.channels as u16,
        sample_rate: audio.sample_rate,
        bits_per_sample: if float { 32 } else { 16 },
        sample_format: if float { hound::SampleFormat::Float } else { hound::SampleFormat::Int },
    };
    let mut w = hound::WavWriter::create(path, spec).map_err(io)?;
    for &s in &audio.samples {
        if float {
            w.write_sample(s).map_err(io)?;
        } else {
            // TPDF dither keeps quiet code tones from turning into distortion at 16 bits.
            let d = (rand::random::<f32>() - rand::random::<f32>()) / 32768.0;
            let v = ((s + d).clamp(-1.0, 1.0) * 32767.0).round() as i16;
            w.write_sample(v).map_err(io)?;
        }
    }
    w.finalize().map_err(io)
}

/// Resample to `rate` (high quality FFT resampler; used once per track, not in real time).
pub fn resample(audio: &Audio, rate: u32) -> Result<Audio, Error> {
    if audio.sample_rate == rate {
        return Ok(audio.clone());
    }
    use rubato::audioadapter_buffers::direct::InterleavedSlice;
    use rubato::{Fft, FixedSync, Resampler};
    let err = |e: &dyn std::fmt::Display| Error::Unsupported(format!("resampling failed: {e}"));
    let c = audio.channels;
    let frames = audio.frames();
    let input = InterleavedSlice::new(&audio.samples[..frames * c], c, frames).map_err(|e| err(&e))?;
    let mut rs = Fft::<f32>::new(audio.sample_rate as usize, rate as usize, 1024, c, FixedSync::Input)
        .map_err(|e| err(&e))?;
    let out = rs.process_all(&input, frames, None).map_err(|e| err(&e))?;
    Ok(Audio::new(rate, c, out.take_data()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remixing_keeps_frames_lined_up() {
        let mut out = vec![];
        remix_into(&[0.2, 0.4], 1, 2, &mut out);
        assert_eq!(out, [0.2, 0.2, 0.4, 0.4], "mono becomes both sides");
        out.clear();
        remix_into(&[1.0, 0.0, 0.5, 0.5], 2, 1, &mut out);
        assert_eq!(out, [0.5, 0.5], "stereo becomes its average");
        out.clear();
        remix_into(&[1.0, 0.0, 0.0, 0.0, 0.0, 1.0], 6, 2, &mut out);
        assert_eq!(out.len(), 2, "one frame in, one frame out");
    }

    #[test]
    fn written_wavs_decode_back() {
        let dir = std::env::temp_dir().join(format!("sono-audio-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("a.wav");
        let a = Audio::new(8000, 2, (0..1600).map(|i| (i as f32 / 1600.0) - 0.5).collect());
        write_wav(&f, &a, 16).unwrap();
        let b = decode(&f).unwrap();
        assert_eq!((b.sample_rate, b.channels, b.samples.len()), (8000, 2, 1600));
        std::fs::remove_dir_all(&dir).ok();
    }
}

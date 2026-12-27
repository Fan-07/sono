//! Decoding any supported file into interleaved f32 samples, and writing WAV.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

use symphonia::core::codecs::audio::AudioDecoderOptions;
use symphonia::core::errors::Error as SymError;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, TrackType};
use symphonia::core::io::{MediaSource, MediaSourceStream};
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
    let ext = path.extension().and_then(|e| e.to_str());
    let mut samples: Vec<f32> = Vec::new();
    let (rate, channels) = decode_source(Box::new(file), ext, &path.display().to_string(), |_, _, chunk| {
        samples.extend_from_slice(chunk);
        true
    })?;
    if samples.is_empty() {
        return Err(Error::Unsupported(format!("{}: contains no audio", path.display())));
    }
    Ok(Audio::new(rate, channels, samples))
}

/// A source that can only be read forwards, like a download as it arrives. Decoding
/// from one starts as soon as the first bytes are in.
pub struct Forward<R: Read + Send>(std::sync::Mutex<R>);

impl<R: Read + Send> Forward<R> {
    pub fn new(r: R) -> Forward<R> {
        Forward(std::sync::Mutex::new(r))
    }
}

impl<R: Read + Send> Read for Forward<R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        self.0.get_mut().map_err(|_| std::io::Error::other("poisoned"))?.read(buf)
    }
}

impl<R: Read + Send> Seek for Forward<R> {
    fn seek(&mut self, _: SeekFrom) -> std::io::Result<u64> {
        Err(std::io::Error::new(std::io::ErrorKind::Unsupported, "can't seek in a stream"))
    }
}

impl<R: Read + Send> MediaSource for Forward<R> {
    fn is_seekable(&self) -> bool {
        false
    }
    fn byte_len(&self) -> Option<u64> {
        None
    }
}

/// Decode audio from any source, handing over interleaved samples a packet at a time as
/// `on(rate, channels, samples)`; `on` returns `false` to stop early. `ext` helps guess
/// the format, `name` is for error messages. Returns the rate and channel count.
pub fn decode_source(src: Box<dyn MediaSource>, ext: Option<&str>, name: &str, mut on: impl FnMut(u32, usize, &[f32]) -> bool) -> Result<(u32, usize), Error> {
    let mss = MediaSourceStream::new(src, Default::default());
    let mut hint = Hint::new();
    if let Some(ext) = ext {
        hint.with_extension(ext);
    }
    let unsupported = |why: String| Error::Unsupported(format!("{name}: {why}"));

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
    let mut chunk: Vec<f32> = Vec::new();
    let mut remix: Vec<f32> = Vec::new();
    let mut any = false;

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
                if !any {
                    rate = r;
                    channels = c;
                } else if r != rate {
                    continue; // can't be blended in without resampling: rare, and skipped
                }
                chunk.resize(buf.samples_interleaved(), 0.0);
                buf.copy_to_slice_interleaved(&mut chunk);
                if c != channels {
                    remix.clear();
                    remix_into(&chunk, c, channels, &mut remix);
                    std::mem::swap(&mut chunk, &mut remix);
                }
                if chunk.is_empty() || rate == 0 || channels == 0 {
                    continue;
                }
                any = true;
                if !on(rate, channels, &chunk) {
                    break;
                }
            }
            Err(SymError::DecodeError(_)) => continue, // skip a corrupt frame, keep going
            Err(e) => return Err(unsupported(e.to_string())),
        }
    }
    if !any || rate == 0 || channels == 0 {
        return Err(unsupported("contains no audio".into()));
    }
    Ok((rate, channels))
}

/// A long song being decoded a packet at a time, which can be jumped in.
pub struct Reader {
    format: Box<dyn symphonia::core::formats::FormatReader>,
    decoder: Box<dyn symphonia::core::codecs::audio::AudioDecoder>,
    track: u32,
    base: Option<symphonia::core::units::TimeBase>,
    /// Its length in seconds, when the file says.
    pub duration: Option<f64>,
}

impl Reader {
    pub fn open(src: Box<dyn MediaSource>, ext: Option<&str>) -> Result<Reader, String> {
        let mut hint = Hint::new();
        if let Some(ext) = ext {
            hint.with_extension(ext);
        }
        let why = |e: SymError| e.to_string();
        let mss = MediaSourceStream::new(src, Default::default());
        let format = symphonia::default::get_probe().probe(&hint, mss, FormatOptions::default(), MetadataOptions::default()).map_err(why)?;
        let t = format.default_track(TrackType::Audio).ok_or("no audio track")?;
        let params = t.codec_params.as_ref().and_then(|p| p.audio()).ok_or("no audio codec parameters")?;
        let decoder = symphonia::default::get_codecs().make_audio_decoder(params, &AudioDecoderOptions::default()).map_err(why)?;
        let duration = params.sample_rate.zip(t.num_frames).map(|(r, n)| n as f64 / r as f64).filter(|d| *d > 0.0);
        Ok(Reader { track: t.id, base: t.time_base, duration, decoder, format })
    }

    /// The next bit of sound, into `out` (interleaved), with its rate and channels. `None` at
    /// the end.
    pub fn next(&mut self, out: &mut Vec<f32>) -> Result<Option<(u32, usize)>, String> {
        loop {
            let packet = match self.format.next_packet() {
                Ok(Some(p)) => p,
                Ok(None) | Err(SymError::ResetRequired) => return Ok(None),
                Err(SymError::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => return Ok(None),
                Err(e) => return Err(e.to_string()),
            };
            if packet.track_id != self.track {
                continue;
            }
            match self.decoder.decode(&packet) {
                Ok(buf) => {
                    let (rate, ch) = (buf.spec().rate(), buf.spec().channels().count());
                    if buf.frames() == 0 || ch == 0 || rate == 0 {
                        continue;
                    }
                    out.resize(buf.samples_interleaved(), 0.0);
                    buf.copy_to_slice_interleaved(&mut *out);
                    return Ok(Some((rate, ch)));
                }
                Err(SymError::DecodeError(_)) => {} // skip a corrupt frame, keep going
                Err(e) => return Err(e.to_string()),
            }
        }
    }

    /// Go to about `secs`; where it really carries on comes back.
    pub fn seek(&mut self, secs: f64) -> Result<f64, String> {
        use symphonia::core::formats::{SeekMode, SeekTo};
        use symphonia::core::units::Time;
        let time = Time::try_from_secs_f64(secs.max(0.0)).ok_or("no such time")?;
        // (coarse: an exact one reads through everything before it, which online means
        // downloading it all)
        let to = self.format.seek(SeekMode::Coarse, SeekTo::Time { time, track_id: Some(self.track) }).map_err(|e| e.to_string())?;
        self.decoder.reset();
        Ok(self.base.and_then(|b| b.calc_time(to.actual_ts)).map_or(secs, |t| t.as_secs_f64()))
    }
}

/// Resampling a little at a time, for audio that arrives in pieces (same quality as
/// `resample`). Pieces in, pieces out; `finish` once the input ends.
pub struct Rechunk {
    rs: Option<rubato::Fft<f32>>,
    ch: usize,
    pending: Vec<f32>,
    out: Vec<f32>,
    /// Output frames still to drop: the resampler's own delay.
    skip: usize,
    total_in: usize,
    total_out: usize,
    ratio: f64,
}

impl Rechunk {
    pub fn new(from: u32, to: u32, channels: usize) -> Result<Rechunk, Error> {
        use rubato::{Fft, FixedSync, Resampler};
        let ch = channels.max(1);
        let rs = if from == to || from == 0 {
            None
        } else {
            Some(Fft::<f32>::new(from as usize, to as usize, 1024, ch, FixedSync::Input).map_err(|e| Error::Unsupported(format!("resampling failed: {e}")))?)
        };
        let skip = rs.as_ref().map_or(0, |r| r.output_delay());
        let out = vec![0.0; rs.as_ref().map_or(0, |r| r.output_frames_max()) * ch];
        Ok(Rechunk { rs, ch, pending: Vec::new(), out, skip, total_in: 0, total_out: 0, ratio: if from == 0 { 1.0 } else { to as f64 / from as f64 } })
    }

    fn run(&mut self, frames: usize, partial: bool, emit: &mut dyn FnMut(&[f32])) -> Result<usize, Error> {
        use rubato::audioadapter_buffers::direct::InterleavedSlice;
        use rubato::{Indexing, Resampler};
        let err = |e: &dyn std::fmt::Display| Error::Unsupported(format!("resampling failed: {e}"));
        let Some(rs) = self.rs.as_mut() else { return Ok(0) };
        let need = rs.input_frames_next();
        if self.pending.len() < need * self.ch {
            self.pending.resize(need * self.ch, 0.0);
        }
        let input = InterleavedSlice::new(&self.pending[..need * self.ch], self.ch, need).map_err(|e| err(&e))?;
        let max = self.out.len() / self.ch;
        let mut output = InterleavedSlice::new_mut(&mut self.out[..], self.ch, max).map_err(|e| err(&e))?;
        let idx = if partial { Some(Indexing::new().partial_len(frames)) } else { None };
        let (used, made) = rs.process_into_buffer(&input, &mut output, idx.as_ref()).map_err(|e| err(&e))?;
        let mut piece = &self.out[..made * self.ch];
        let drop = self.skip.min(made);
        self.skip -= drop;
        piece = &piece[drop * self.ch..];
        if partial {
            // past the end: only as much as the input was worth
            let want = (self.total_in as f64 * self.ratio).ceil() as usize;
            let room = want.saturating_sub(self.total_out);
            piece = &piece[..piece.len().min(room * self.ch)];
        }
        self.total_out += piece.len() / self.ch;
        if !piece.is_empty() {
            emit(piece);
        }
        Ok(used.min(frames))
    }

    /// Add interleaved samples; whatever's ready comes out through `emit`.
    pub fn push(&mut self, input: &[f32], emit: &mut dyn FnMut(&[f32])) -> Result<(), Error> {
        let frames_in = input.len() / self.ch;
        self.total_in += frames_in;
        if self.rs.is_none() {
            self.total_out += frames_in;
            emit(input);
            return Ok(());
        }
        self.pending.extend_from_slice(&input[..frames_in * self.ch]);
        loop {
            let need = self.rs.as_ref().map_or(usize::MAX, rubato::Resampler::input_frames_next);
            if self.pending.len() / self.ch < need {
                return Ok(());
            }
            let used = self.run(need, false, emit)?;
            self.pending.drain(..used * self.ch);
        }
    }

    /// The input ended: let out what's left.
    pub fn finish(&mut self, emit: &mut dyn FnMut(&[f32])) -> Result<(), Error> {
        if self.rs.is_none() {
            return Ok(());
        }
        let want = (self.total_in as f64 * self.ratio).ceil() as usize;
        let mut rounds = 0;
        while self.total_out < want && rounds < 64 {
            let left = self.pending.len() / self.ch;
            self.run(left, true, emit)?;
            self.pending.clear();
            rounds += 1;
        }
        Ok(())
    }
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

#[cfg(test)]
mod rechunk_tests {
    use super::*;

    #[test]
    fn resampling_in_pieces_matches_all_at_once() {
        let rate = 44_100;
        let tone: Vec<f32> = (0..rate * 2).flat_map(|i| {
            let v = (i as f32 * 440.0 * std::f32::consts::TAU / rate as f32).sin() * 0.5;
            [v, -v]
        }).collect();
        let whole = resample(&Audio::new(rate as u32, 2, tone.clone()), 48_000).unwrap();
        let mut rc = Rechunk::new(rate as u32, 48_000, 2).unwrap();
        let mut out = Vec::new();
        for piece in tone.chunks(1152 * 2) {
            rc.push(piece, &mut |p| out.extend_from_slice(p)).unwrap();
        }
        rc.finish(&mut |p| out.extend_from_slice(p)).unwrap();
        let frames = out.len() / 2;
        assert!(frames.abs_diff(whole.frames()) <= 2, "{frames} vs {}", whole.frames());
        // same sound, sample for sample (away from the very ends)
        for i in (1000..frames - 1000).step_by(997) {
            assert!((out[i * 2] - whole.samples[i * 2]).abs() < 1e-3, "frame {i}");
        }
    }

    /// A download that arrives a few bytes at a time.
    struct Trickle(std::io::Cursor<Vec<u8>>);
    impl Read for Trickle {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            let n = buf.len().min(777);
            self.0.read(&mut buf[..n])
        }
    }

    #[test]
    fn decodes_while_it_arrives() {
        let mut wav = std::io::Cursor::new(Vec::new());
        {
            let spec = hound::WavSpec { channels: 2, sample_rate: 22_050, bits_per_sample: 16, sample_format: hound::SampleFormat::Int };
            let mut w = hound::WavWriter::new(&mut wav, spec).unwrap();
            for i in 0..22_050i32 {
                w.write_sample((i % 3000) as i16).unwrap();
                w.write_sample(-((i % 3000) as i16)).unwrap();
            }
            w.finalize().unwrap();
        }
        let bytes = wav.into_inner();
        let mut got = Vec::new();
        let mut calls = 0;
        let (rate, ch) = decode_source(Box::new(Forward::new(Trickle(std::io::Cursor::new(bytes)))), Some("wav"), "test", |_, _, s| {
            calls += 1;
            got.extend_from_slice(s);
            true
        })
        .unwrap();
        assert_eq!((rate, ch), (22_050, 2));
        assert_eq!(got.len(), 22_050 * 2);
        assert!(calls > 1, "handed over in pieces");
        assert!((got[2 * 1000] - 1000.0 / 32768.0).abs() < 1e-6);
    }

    #[test]
    fn same_rate_passes_through() {
        let mut rc = Rechunk::new(48_000, 48_000, 2).unwrap();
        let mut out = Vec::new();
        rc.push(&[0.1, 0.2, 0.3, 0.4], &mut |p| out.extend_from_slice(p)).unwrap();
        rc.finish(&mut |p| out.extend_from_slice(p)).unwrap();
        assert_eq!(out, [0.1, 0.2, 0.3, 0.4]);
    }
}

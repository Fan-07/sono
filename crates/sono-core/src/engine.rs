//! Real-time playback through the system's audio output (ALSA/PipeWire on Linux, WASAPI on
//! Windows). The stream lives on its own thread; everything else talks to shared state.

use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SampleFormat, SizedSample};

use crate::Error;
use crate::audio::{self, Audio};

const TAP_LEN: usize = 1 << 15;

struct State {
    /// Stereo, at the device's sample rate.
    track: Option<Arc<Audio>>,
    /// Where we are, in frames. Fractional, so the track can play faster or slower than
    /// the device's rate (see `speed`).
    pos: f64,
    playing: bool,
    finished: bool,
    volume: f32,
    /// Playback speed: 1.0 is normal. Like a record player, faster is also higher.
    speed: f64,
}

/// The slowest and fastest Sono will play.
pub const MIN_SPEED: f64 = 0.1;
pub const MAX_SPEED: f64 = 10.0;

struct Tap {
    ring: Vec<f32>,
    written: usize,
}

struct Shared {
    state: Mutex<State>,
    tap: Mutex<Tap>,
    latency: AtomicUsize,
    error: Mutex<Option<String>>,
}

pub struct Engine {
    shared: Arc<Shared>,
    pub sample_rate: u32,
    pub channels: usize,
    pub device_name: String,
    _alive: mpsc::Sender<()>,
}

/// A track decoded and converted for this engine; prepare it off the UI thread.
pub struct Prepared(Arc<Audio>);

impl Prepared {
    pub fn duration(&self) -> f64 {
        self.0.duration()
    }
}

/// Output devices worth showing a person: hardware and sound servers, not ALSA's internal
/// plugins, each name once.
pub fn output_devices() -> Vec<String> {
    const HIDE: [&str; 5] = ["Discard all samples", "Plugin", "Open Sound System", "upmix", "downmix"];
    let host = cpal::default_host();
    let mut out: Vec<String> = Vec::new();
    for name in host
        .output_devices()
        .map(|ds| ds.filter_map(|d| d.description().ok().map(|x| x.name().to_string())).collect::<Vec<_>>())
        .unwrap_or_default()
    {
        if !HIDE.iter().any(|h| name.contains(h)) && !out.contains(&name) {
            out.push(name);
        }
    }
    out
}

impl Engine {
    /// Open the default output, or the first device whose name contains `device`.
    pub fn new(device: Option<&str>) -> Result<Engine, Error> {
        let shared = Arc::new(Shared {
            state: Mutex::new(State { track: None, pos: 0.0, playing: false, finished: false, volume: 0.8, speed: 1.0 }),
            tap: Mutex::new(Tap { ring: vec![0.0; TAP_LEN], written: 0 }),
            latency: AtomicUsize::new(0),
            error: Mutex::new(None),
        });
        let (ready_tx, ready_rx) = mpsc::channel::<Result<(u32, usize, String), String>>();
        let (alive_tx, alive_rx) = mpsc::channel::<()>();
        let sh = shared.clone();
        let want = device.map(|d| d.to_lowercase());
        std::thread::Builder::new()
            .name("sono-audio".into())
            .spawn(move || {
                let started = (|| -> Result<(cpal::Stream, u32, usize, String), String> {
                    let host = cpal::default_host();
                    let dev = match &want {
                        None => host.default_output_device().ok_or("no audio output device found")?,
                        Some(w) => host
                            .output_devices()
                            .map_err(|e| e.to_string())?
                            .find(|d| d.description().map(|x| x.name().to_lowercase().contains(w.as_str())).unwrap_or(false))
                            .ok_or_else(|| format!("no output device matching '{w}'"))?,
                    };
                    let name = dev.description().map(|x| x.name().to_string()).unwrap_or_else(|_| "output".into());
                    let supported = dev.default_output_config().map_err(|e| e.to_string())?;
                    let config = supported.config();
                    let (rate, ch) = (config.sample_rate, config.channels as usize);
                    let stream = match supported.sample_format() {
                        SampleFormat::I16 => build::<i16>(&dev, config, sh.clone()),
                        SampleFormat::I32 => build::<i32>(&dev, config, sh.clone()),
                        SampleFormat::U16 => build::<u16>(&dev, config, sh.clone()),
                        _ => build::<f32>(&dev, config, sh.clone()),
                    }
                    .map_err(|e| e.to_string())?;
                    stream.play().map_err(|e| e.to_string())?;
                    Ok((stream, rate, ch, name))
                })();
                match started {
                    Ok((stream, rate, ch, name)) => {
                        let _ = ready_tx.send(Ok((rate, ch, name)));
                        let _ = alive_rx.recv(); // keep the stream alive until the Engine drops
                        drop(stream);
                    }
                    Err(e) => {
                        let _ = ready_tx.send(Err(e));
                    }
                }
            })
            .map_err(|e| Error::Device(e.to_string()))?;
        let (sample_rate, channels, device_name) = ready_rx
            .recv()
            .map_err(|_| Error::Device("audio thread stopped".into()))?
            .map_err(Error::Device)?;
        Ok(Engine { shared, sample_rate, channels, device_name, _alive: alive_tx })
    }

    /// Decode and convert a file for this engine (slow; no locks held).
    pub fn prepare(&self, path: &Path) -> Result<Prepared, Error> {
        let a = audio::decode(path)?;
        self.prepare_audio(&a)
    }

    pub fn prepare_audio(&self, a: &Audio) -> Result<Prepared, Error> {
        Ok(Prepared(Arc::new(audio::resample(&a.to_stereo(), self.sample_rate)?)))
    }

    /// Swap in a prepared track and start playing it from the beginning.
    pub fn load(&self, p: Prepared, autoplay: bool) {
        let mut s = self.shared.state.lock().unwrap();
        s.track = Some(p.0);
        s.pos = 0.0;
        s.finished = false;
        s.playing = autoplay;
    }

    pub fn unload(&self) {
        let mut s = self.shared.state.lock().unwrap();
        s.track = None;
        s.playing = false;
        s.pos = 0.0;
    }

    pub fn play(&self) {
        let mut s = self.shared.state.lock().unwrap();
        if s.finished {
            s.pos = 0.0;
            s.finished = false;
        }
        s.playing = s.track.is_some();
    }
    pub fn pause(&self) {
        self.shared.state.lock().unwrap().playing = false;
    }
    pub fn toggle(&self) {
        if self.is_playing() { self.pause() } else { self.play() }
    }
    pub fn is_playing(&self) -> bool {
        self.shared.state.lock().unwrap().playing
    }
    pub fn is_finished(&self) -> bool {
        self.shared.state.lock().unwrap().finished
    }
    pub fn has_track(&self) -> bool {
        self.shared.state.lock().unwrap().track.is_some()
    }
    pub fn position(&self) -> f64 {
        let s = self.shared.state.lock().unwrap();
        s.pos / self.sample_rate as f64
    }
    pub fn duration(&self) -> f64 {
        let s = self.shared.state.lock().unwrap();
        s.track.as_ref().map_or(0.0, |t| t.duration())
    }
    pub fn seek_to(&self, secs: f64) {
        let mut s = self.shared.state.lock().unwrap();
        let frames = s.track.as_ref().map_or(0, |t| t.frames());
        s.pos = (secs.max(0.0) * self.sample_rate as f64).min(frames as f64);
        s.finished = s.pos >= frames as f64 && frames > 0;
        if s.finished {
            s.playing = false;
        }
    }
    pub fn seek_by(&self, secs: f64) {
        self.seek_to(self.position() + secs);
    }
    pub fn volume(&self) -> f32 {
        self.shared.state.lock().unwrap().volume
    }
    pub fn set_volume(&self, v: f32) {
        self.shared.state.lock().unwrap().volume = v.clamp(0.0, 1.0);
    }
    pub fn speed(&self) -> f64 {
        self.shared.state.lock().unwrap().speed
    }
    /// Play faster or slower, from `MIN_SPEED` to `MAX_SPEED` (1.0 is normal).
    pub fn set_speed(&self, speed: f64) {
        let speed = if speed.is_finite() { speed.clamp(MIN_SPEED, MAX_SPEED) } else { 1.0 };
        self.shared.state.lock().unwrap().speed = speed;
    }
    /// A device error (e.g. headphones unplugged), if one happened.
    pub fn error(&self) -> Option<String> {
        self.shared.error.lock().unwrap().clone()
    }

    /// The newest `n` mono samples *as heard*: trailing the write position by the output
    /// latency, so visuals match the speakers rather than the buffer.
    pub fn window(&self, n: usize) -> Vec<f32> {
        let n = n.min(TAP_LEN / 2);
        let lat = self.shared.latency.load(Ordering::Relaxed).min(TAP_LEN / 2);
        let tap = self.shared.tap.lock().unwrap();
        let end = tap.written.saturating_sub(lat);
        let start = end.saturating_sub(n);
        let mut out = vec![0.0; n - (end - start)];
        out.extend((start..end).map(|i| tap.ring[i % TAP_LEN]));
        out
    }
}

/// The stereo sample at a fractional frame position, blending the two nearest frames
/// (silence past the end).
fn sample_at(t: &Audio, pos: f64) -> (f32, f32) {
    let n = t.frames();
    if pos < 0.0 || pos >= n as f64 {
        return (0.0, 0.0);
    }
    let i = pos as usize;
    let k = (pos - i as f64) as f32;
    let a = (t.samples[i * 2], t.samples[i * 2 + 1]);
    if k == 0.0 || i + 1 >= n {
        return a;
    }
    let b = (t.samples[i * 2 + 2], t.samples[i * 2 + 3]);
    (a.0 + (b.0 - a.0) * k, a.1 + (b.1 - a.1) * k)
}

fn build<T>(dev: &cpal::Device, config: cpal::StreamConfig, sh: Arc<Shared>) -> Result<cpal::Stream, cpal::Error>
where
    T: SizedSample + FromSample<f32>,
{
    let ch = config.channels as usize;
    let rate = config.sample_rate as f64;
    let err_sh = sh.clone();
    let mut mono: Vec<f32> = Vec::new();
    dev.build_output_stream(
        config,
        move |data: &mut [T], info: &cpal::OutputCallbackInfo| {
            let ts = info.timestamp();
            let lat = ts.playback.saturating_duration_since(ts.callback).as_secs_f64();
            sh.latency.store((lat * rate) as usize, Ordering::Relaxed);
            let frames = data.len() / ch;
            mono.clear();
            {
                let mut s = sh.state.lock().unwrap();
                let vol = s.volume;
                let speed = s.speed;
                let active = s.playing && s.track.is_some();
                let track = s.track.clone();
                for f in 0..frames {
                    let (l, r) = if active {
                        let t = track.as_ref().unwrap();
                        let (l, r) = sample_at(t, s.pos);
                        if s.pos < t.frames() as f64 {
                            s.pos += speed;
                        }
                        (l, r)
                    } else {
                        (0.0, 0.0)
                    };
                    let out = &mut data[f * ch..(f + 1) * ch];
                    if ch == 1 {
                        out[0] = T::from_sample((l + r) * 0.5 * vol);
                    } else {
                        out[0] = T::from_sample(l * vol);
                        out[1] = T::from_sample(r * vol);
                        for o in &mut out[2..] {
                            *o = T::from_sample(0.0f32);
                        }
                    }
                    if active {
                        // what the visualizer sees is what you hear: quieter when turned down
                        mono.push((l + r) * 0.5 * vol);
                    }
                }
                if active && s.pos >= s.track.as_ref().unwrap().frames() as f64 {
                    s.finished = true;
                    s.playing = false;
                }
            }
            if !mono.is_empty() {
                let mut tap = sh.tap.lock().unwrap();
                for &m in &mono {
                    let w = tap.written % TAP_LEN;
                    tap.ring[w] = m;
                    tap.written += 1;
                }
            }
        },
        move |e| {
            *err_sh.error.lock().unwrap() = Some(e.to_string());
        },
        None,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn in_between_samples_are_blended() {
        let t = Audio::new(48_000, 2, vec![0.0, 1.0, 1.0, 0.0, 0.5, 0.5]);
        assert_eq!(sample_at(&t, 0.0), (0.0, 1.0));
        assert_eq!(sample_at(&t, 0.5), (0.5, 0.5));
        assert_eq!(sample_at(&t, 1.25), (0.875, 0.125));
        assert_eq!(sample_at(&t, 2.0), (0.5, 0.5), "the last frame plays as is");
        assert_eq!(sample_at(&t, 3.0), (0.0, 0.0), "past the end is silence");
        assert_eq!(sample_at(&t, -1.0), (0.0, 0.0));
    }
}

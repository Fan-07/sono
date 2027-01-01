//! Real-time playback through the system's audio output (ALSA/PipeWire on Linux, WASAPI on
//! Windows). The stream lives on its own thread; everything else talks to shared state.

use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Condvar, Mutex};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SampleFormat, SizedSample};

use crate::Error;
use crate::audio::{self, Audio};
use crate::blend::{self, Plan};

const TAP_LEN: usize = 1 << 15;

struct State {
    /// Stereo, at the device's sample rate.
    track: Option<Arc<Pcm>>,
    /// Where we are, in frames. Fractional, so the track can play faster or slower than
    /// the device's rate (see `speed`).
    pos: f64,
    playing: bool,
    finished: bool,
    volume: f32,
    /// Playback speed: 1.0 is normal. Like a record player, faster is also higher.
    speed: f64,
    /// Waiting for a song that's still downloading to catch up.
    buffering: bool,
    /// The song that takes over near the end of this one (see `Engine::arm`).
    next: Option<Next>,
    /// The song before, still sounding under this one.
    tail: Option<Tail>,
    /// How many times `next` has taken over.
    blends: u64,
    /// Songs the audio thread is done with. Freeing them takes a moment, which that thread
    /// doesn't have, so another one does it.
    spent: Vec<Arc<Pcm>>,
    fade: Fade,
    /// Another one on top, for falling asleep: picking or pausing a song doesn't end it.
    lull: Fade,
}

struct Next {
    track: Arc<Pcm>,
    plan: Plan,
}

struct Tail {
    track: Arc<Pcm>,
    pos: f64,
    /// Frames since the new song started.
    at: f64,
    plan: Plan,
}

/// Loudness on top of the volume, for getting out of another app's way (and back) smoothly.
struct Fade {
    level: f32,
    target: f32,
    /// Change per frame.
    step: f32,
    /// What playing normally means now: 1, or less while ducked.
    base: f32,
    /// Pause once it's silent.
    pausing: bool,
}

impl Fade {
    fn new() -> Fade {
        Fade { level: 1.0, target: 1.0, step: 0.0, base: 1.0, pausing: false }
    }
    fn to(&mut self, target: f32, frames: f64) {
        self.target = target;
        self.step = ((target - self.level).abs() as f64 / frames.max(1.0)) as f32;
    }
    /// Forget any fade: at normal loudness right away.
    fn settle(&mut self) {
        self.pausing = false;
        self.level = self.base;
        self.target = self.base;
    }
    fn advance(&mut self) -> f32 {
        if self.level < self.target {
            self.level = (self.level + self.step).min(self.target);
        } else if self.level > self.target {
            self.level = (self.level - self.step).max(self.target);
        }
        self.level
    }
}

impl State {
    fn new() -> State {
        State {
            track: None,
            pos: 0.0,
            playing: false,
            finished: false,
            volume: 0.8,
            speed: 1.0,
            buffering: false,
            next: None,
            tail: None,
            blends: 0,
            spent: Vec::with_capacity(8),
            fade: Fade::new(),
            lull: Fade::new(),
        }
    }

    /// Tell whoever fills a long song where in it we are.
    fn mark(&self) {
        if let Some(t) = &self.track {
            t.heard.store(self.pos as usize, Ordering::Relaxed);
        }
    }

    /// Stop the song before, if it's still sounding.
    fn drop_tail(&mut self) {
        if let Some(t) = self.tail.take() {
            self.spent.push(t.track);
        }
    }

    /// Fill `data` (`ch` channels a frame) with the next stretch of sound, and `mono` with
    /// what was heard, for the visualizer.
    fn render<T: SizedSample + FromSample<f32>>(&mut self, data: &mut [T], ch: usize, rate: f64, mono: &mut Vec<f32>) {
        let frames = data.len() / ch;
        let (vol, speed) = (self.volume, self.speed);
        // every song that may sound in this stretch, held for as long as it lasts
        let main = self.track.clone();
        let next = self.next.as_ref().map(|n| n.track.clone());
        let tail = self.tail.as_ref().map(|t| t.track.clone());
        let main = main.as_ref().map(|t| Held::new(t));
        let next = next.as_ref().map(|t| Held::new(t));
        let tail = tail.as_ref().map(|t| Held::new(t));
        let (mut now, mut before) = (main.as_ref(), tail.as_ref());
        let mut waiting = false;
        for f in 0..frames {
            let (mut l, mut r) = (0.0, 0.0);
            let active = self.playing && now.is_some();
            if active {
                let mut song = now.unwrap();
                // time for the next song to take over: it's the playing one from here on
                // (or it has run out: a rounding error mustn't leave it waiting for good)
                let ran_out = song.done && self.pos >= song.have as f64;
                if self.next.as_ref().is_some_and(|n| ran_out || self.pos >= n.plan.out_at * rate) {
                    let n = self.next.take().unwrap();
                    self.drop_tail();
                    let old = self.track.replace(n.track).unwrap();
                    let over = (self.pos - n.plan.out_at * rate).max(0.0);
                    if n.plan.len > 0.0 {
                        self.tail = Some(Tail { track: old, pos: self.pos, at: 0.0, plan: n.plan });
                    } else {
                        self.spent.push(old);
                    }
                    // (a seek can land well past the moment it was due: still from its start)
                    self.pos = n.plan.in_at * rate + if over < speed { over } else { 0.0 };
                    self.blends += 1;
                    before = now;
                    now = next.as_ref();
                    song = now.unwrap();
                }
                // a song still downloading: wait for it rather than run off the end
                // (or, in a long one, for the part that was jumped to)
                if (!song.done && self.pos + 1.0 >= song.have as f64) || self.pos < song.from as f64 {
                    waiting = true;
                } else {
                    (l, r) = song.at(self.pos);
                    if self.pos < song.have as f64 {
                        self.pos += speed;
                    }
                }
                if let (Some(t), Some(b)) = (self.tail.as_mut(), before) {
                    let (out, inn) = t.plan.gains(t.at / rate);
                    let (tl, tr) = b.at(t.pos);
                    // two songs at once can add up to more than fits: round it off
                    (l, r) = (soften(l * inn + tl * out), soften(r * inn + tr * out));
                    t.pos += speed;
                    t.at += speed;
                    let over = t.at >= t.plan.len * rate || t.pos >= b.have as f64;
                    if over && t.at >= t.plan.rise * rate {
                        self.drop_tail();
                    }
                }
                let level = self.fade.advance();
                // squared, since ears hear loudness that way: a straight line sounds like it
                // drops late
                let lull = self.lull.advance();
                l *= lull * lull;
                r *= lull * lull;
                l *= level;
                r *= level;
                if self.fade.pausing && level <= 0.0 {
                    self.playing = false;
                    self.fade.settle();
                }
            }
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
        self.buffering = waiting;
        self.mark();
        if self.playing && self.next.is_none() && now.is_some_and(|s| s.done && self.pos >= s.have as f64) {
            self.finished = true;
            self.playing = false;
        }
    }
}

/// A song while the audio thread reads it.
struct Held<'a> {
    pieces: std::sync::RwLockReadGuard<'a, Vec<Vec<f32>>>,
    /// The first frame that's here (only in a long song can it be past the start).
    from: usize,
    have: usize,
    done: bool,
}

impl<'a> Held<'a> {
    fn new(p: &'a Pcm) -> Held<'a> {
        // (`done` before `frames`: once it's set, `frames` is final. Both behind the lock: a
        // long song that's jumped back in is taken out of `done` behind it)
        let pieces = p.pieces.read().unwrap();
        let done = p.is_done();
        Held { from: p.floor.load(Ordering::Acquire), have: p.frames(), done, pieces }
    }
    fn at(&self, pos: f64) -> (f32, f32) {
        if pos < self.from as f64 {
            return (0.0, 0.0);
        }
        sample_at(&self.pieces, self.have, pos)
    }
}

/// Leaves normal levels alone and bends the ones that would clip.
fn soften(x: f32) -> f32 {
    const KNEE: f32 = 0.9;
    let over = x.abs() - KNEE;
    if over <= 0.0 { x } else { x.signum() * (KNEE + (1.0 - KNEE) * (over / (1.0 - KNEE)).tanh()) }
}

/// Frames per piece of a track's audio.
const CHUNK: usize = 1 << 16;

/// A track's audio, stereo at the device's rate, that can still be arriving while it
/// plays: a song streams in as it downloads, and playback waits (silently) if it catches
/// up with the download. Kept in fixed-size pieces, so adding to it never moves what's
/// already there (the audio thread reads it at the same time).
///
/// A long one (`windowed`: an hour's mix, a radio station) is only here around the spot that's
/// playing: unpacked, it would take over a gigabyte an hour. What has been heard is let go
/// again (its pieces are left empty), and jumping elsewhere starts it over from there.
pub struct Pcm {
    pieces: std::sync::RwLock<Vec<Vec<f32>>>,
    frames: AtomicUsize,
    /// How long it's expected to be, in frames, while it's still arriving.
    expected: AtomicUsize,
    done: std::sync::atomic::AtomicBool,
    /// Nothing is listening any more (another song started): stop fetching.
    abandoned: std::sync::atomic::AtomicBool,
    failed: Mutex<Option<String>>,
    windowed: bool,
    /// A radio station: it has no length and no end, and there's no jumping in it.
    live: bool,
    /// The first frame that's still here.
    floor: AtomicUsize,
    /// The frame that's playing, for whoever fills a long song.
    heard: AtomicUsize,
}

impl Pcm {
    fn new(expected: usize) -> Pcm {
        Pcm {
            windowed: false,
            live: false,
            floor: AtomicUsize::new(0),
            heard: AtomicUsize::new(0),
            pieces: std::sync::RwLock::new(Vec::new()),
            frames: AtomicUsize::new(0),
            expected: AtomicUsize::new(expected),
            done: std::sync::atomic::AtomicBool::new(false),
            abandoned: std::sync::atomic::AtomicBool::new(false),
            failed: Mutex::new(None),
        }
    }

    fn complete(samples: &[f32]) -> Pcm {
        let p = Pcm::new(0);
        p.push(samples);
        p.finish();
        p
    }

    /// Add interleaved stereo samples at the end.
    pub fn push(&self, mut samples: &[f32]) {
        let mut pieces = self.pieces.write().unwrap();
        while samples.len() >= 2 {
            if pieces.len() <= self.frames.load(Ordering::Relaxed) / CHUNK {
                pieces.push(Vec::with_capacity(CHUNK * 2));
            }
            let last = pieces.last_mut().unwrap();
            let room = CHUNK * 2 - last.len();
            let n = room.min(samples.len() & !1);
            last.extend_from_slice(&samples[..n]);
            samples = &samples[n..];
            self.frames.fetch_add(n / 2, Ordering::Release);
        }
    }

    /// Let go of what's well before frame `keep`.
    fn trim(&self, keep: usize) {
        let (from, to) = (self.floor.load(Ordering::Relaxed) / CHUNK, keep / CHUNK);
        if to <= from {
            return;
        }
        // (freed once the lock is open again: that takes a moment the audio thread doesn't have)
        let mut old = Vec::with_capacity(to - from);
        let mut pieces = self.pieces.write().unwrap();
        let to = to.min(pieces.len());
        old.extend(pieces[from.min(to)..to].iter_mut().map(std::mem::take));
        self.floor.fetch_max(to * CHUNK, Ordering::Release);
        drop(pieces);
    }

    /// Forget all of it and carry on from `frame`.
    fn restart(&self, frame: usize) {
        let mut fresh: Vec<Vec<f32>> = Vec::new();
        fresh.resize_with(frame / CHUNK, Vec::new);
        if !frame.is_multiple_of(CHUNK) {
            let mut p = Vec::with_capacity(CHUNK * 2);
            p.resize(frame % CHUNK * 2, 0.0);
            fresh.push(p);
        }
        let mut pieces = self.pieces.write().unwrap();
        let old = std::mem::replace(&mut *pieces, fresh);
        self.done.store(false, Ordering::Release);
        self.floor.store(frame, Ordering::Release);
        self.frames.store(frame, Ordering::Release);
        drop(pieces);
        drop(old);
        *self.failed.lock().unwrap() = None;
    }

    /// Everything has arrived.
    pub fn finish(&self) {
        self.done.store(true, Ordering::Release);
    }

    /// It stopped arriving partway: what's there still plays, then it ends.
    pub fn fail(&self, why: String) {
        *self.failed.lock().unwrap() = Some(why);
        self.finish();
    }

    pub fn frames(&self) -> usize {
        self.frames.load(Ordering::Acquire)
    }
    pub fn is_done(&self) -> bool {
        self.done.load(Ordering::Acquire)
    }
    pub fn failed(&self) -> Option<String> {
        self.failed.lock().unwrap().clone()
    }
    /// Whoever's filling it should stop: nobody will play it.
    pub fn is_abandoned(&self) -> bool {
        self.abandoned.load(Ordering::Relaxed)
    }
    pub fn abandon(&self) {
        self.abandoned.store(true, Ordering::Relaxed);
    }
    /// `n` frames from `from` (as many as there are), mixed down to mono.
    fn mono(&self, from: usize, n: usize) -> Vec<f32> {
        let pieces = self.pieces.read().unwrap();
        let end = (from + n).min(self.frames());
        (from..end)
            .map(|i| {
                let (p, j) = (&pieces[i / CHUNK], (i % CHUNK) * 2);
                (p[j] + p[j + 1]) * 0.5
            })
            .collect()
    }
    /// Its length in frames: what's arrived once it's all in, the expected length before.
    fn length(&self) -> usize {
        if self.live {
            return 0;
        }
        let have = self.frames();
        if self.is_done() { have } else { have.max(self.expected.load(Ordering::Relaxed)) }
    }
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
    /// How many times the output still has to be opened again (see `Engine::silence`).
    reopening: Mutex<usize>,
    open_again: Condvar,
    error: Mutex<Option<String>>,
}

impl Shared {
    fn reopened(&self) {
        let mut n = self.reopening.lock().unwrap();
        *n = n.saturating_sub(1);
        self.open_again.notify_all();
    }
}

pub struct Engine {
    shared: Arc<Shared>,
    pub sample_rate: u32,
    pub channels: usize,
    pub device_name: String,
    /// Asks the audio thread to close the output and open it again. (Dropping it ends the thread.)
    cut: mpsc::Sender<()>,
}

/// A track decoded and converted for this engine; prepare it off the UI thread.
pub struct Prepared(Arc<Pcm>, u32);

impl Prepared {
    pub fn duration(&self) -> f64 {
        self.0.length() as f64 / self.1 as f64
    }
    /// It won't be played after all: a song streaming into it stops downloading.
    pub fn abandon(&self) {
        self.0.abandon();
    }
}

/// A song being fed to the engine as it downloads: see `Engine::stream`.
pub struct Feed {
    pcm: Arc<Pcm>,
    resampler: Option<audio::Rechunk>,
    stereo: Vec<f32>,
    rate: u32,
    /// Where a long song was last jumped to, in frames.
    jumped: usize,
}

/// What a long song needs next (see `Feed::room`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Room {
    /// More of it.
    More,
    /// Nothing for now: there's enough ahead.
    Enough,
    /// To carry on from here instead, in seconds: someone jumped.
    From(f64),
    /// Nothing ever again: it was skipped.
    Gone,
}

/// Seconds of a long song kept ready ahead of what's playing, and kept behind it (so a small
/// step back is instant).
const READY: f64 = 90.0;
const BEHIND: f64 = 45.0;
/// A jump this far (seconds) past what's here isn't waited for: it starts over from there.
const FAR: f64 = 10.0;

impl Feed {
    /// Add freshly decoded samples (any rate, any channel count).
    pub fn push(&mut self, rate: u32, channels: usize, samples: &[f32]) -> Result<(), Error> {
        if self.resampler.is_none() {
            self.resampler = Some(audio::Rechunk::new(rate, self.rate, 2)?);
        }
        self.stereo.clear();
        match channels {
            1 => self.stereo.extend(samples.iter().flat_map(|&s| [s, s])),
            2 => self.stereo.extend_from_slice(samples),
            n => self.stereo.extend(samples.chunks(n).flat_map(|f| [f[0], f[1]])),
        }
        let pcm = &self.pcm;
        self.resampler.as_mut().unwrap().push(&self.stereo, &mut |p| pcm.push(p))
    }

    /// The download and decode finished.
    pub fn finish(mut self) {
        self.end();
    }

    /// `finish`, for a long song, which can still be jumped back in.
    pub fn end(&mut self) {
        let pcm = self.pcm.clone();
        if let Some(mut r) = self.resampler.take() {
            let _ = r.finish(&mut |p| pcm.push(p));
        }
        pcm.expected.store(pcm.frames(), Ordering::Relaxed);
        pcm.finish();
    }

    /// A long song stopped arriving: what's there plays, then it ends (unless it's jumped in).
    pub fn cut_short(&mut self, why: String) {
        self.pcm.fail(why);
    }

    /// What a long song needs now. Also lets go of what has been heard.
    pub fn room(&self) -> Room {
        let p = &self.pcm;
        if p.is_abandoned() {
            return Room::Gone;
        }
        let secs = |s: f64| (s * self.rate as f64) as usize;
        let (heard, have, done) = (p.heard.load(Ordering::Relaxed), p.frames(), p.is_done());
        let ahead = !done && heard > have.max(self.jumped) + secs(FAR);
        if !p.live && (heard < p.floor.load(Ordering::Acquire) || ahead) {
            return Room::From(heard as f64 / self.rate as f64);
        }
        p.trim(heard.saturating_sub(secs(BEHIND)));
        if done || have > heard + secs(READY) { Room::Enough } else { Room::More }
    }

    /// Someone jumped to `to` (seconds), and what's pushed from here on starts at `from`: there,
    /// or a little before.
    pub fn jump(&mut self, to: f64, from: f64) {
        let frame = |s: f64| (s.max(0.0) * self.rate as f64) as usize;
        self.jumped = frame(to);
        self.resampler = None;
        self.pcm.restart(frame(from.min(to)));
    }

    /// What's pushed from here on comes from another connection: it may sound different inside.
    pub fn reconnected(&mut self) {
        self.resampler = None;
    }

    pub fn fail(self, why: String) {
        self.pcm.fail(why);
    }

    /// Seconds of audio in so far.
    pub fn buffered(&self) -> f64 {
        self.pcm.frames() as f64 / self.rate as f64
    }

    /// Whether the song was skipped: stop downloading it.
    pub fn abandoned(&self) -> bool {
        self.pcm.is_abandoned()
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
            state: Mutex::new(State::new()),
            tap: Mutex::new(Tap { ring: vec![0.0; TAP_LEN], written: 0 }),
            latency: AtomicUsize::new(0),
            reopening: Mutex::new(0),
            open_again: Condvar::new(),
            error: Mutex::new(None),
        });
        let (ready_tx, ready_rx) = mpsc::channel::<Result<(u32, usize, String), String>>();
        let (cut_tx, cut_rx) = mpsc::channel::<()>();
        let sh = shared.clone();
        let want = device.map(|d| d.to_lowercase());
        std::thread::Builder::new()
            .name("sono-audio".into())
            .spawn(move || {
                let started = (|| -> Result<(Output, String), String> {
                    let dev = find_device(want.as_deref())?;
                    let name = dev.description().map(|x| x.name().to_string()).unwrap_or_else(|_| "output".into());
                    let supported = dev.default_output_config().map_err(|e| e.to_string())?;
                    Ok((Output::open(&dev, supported.config(), supported.sample_format(), &sh)?, name))
                })();
                let (mut out, name) = match started {
                    Ok(ok) => ok,
                    Err(e) => {
                        let _ = ready_tx.send(Err(e));
                        return;
                    }
                };
                let (config, format) = (out.config, out.format);
                let _ = ready_tx.send(Ok((config.sample_rate, config.channels as usize, name)));
                // the stream lives here until the Engine drops; see `silence` for the asks
                while cut_rx.recv().is_ok() {
                    out.close();
                    sh.latency.store(0, Ordering::Relaxed);
                    // (songs are already converted to this rate, so it has to stay the same)
                    match find_device(want.as_deref()).and_then(|dev| Output::open(&dev, config, format, &sh)) {
                        Ok(o) => out = o,
                        Err(e) => *sh.error.lock().unwrap() = Some(e),
                    }
                    sh.reopened();
                }
            })
            .map_err(|e| Error::Device(e.to_string()))?;
        let (sample_rate, channels, device_name) = ready_rx
            .recv()
            .map_err(|_| Error::Device("audio thread stopped".into()))?
            .map_err(Error::Device)?;
        Ok(Engine { shared, sample_rate, channels, device_name, cut: cut_tx })
    }

    /// Decode and convert a file for this engine (slow; no locks held).
    pub fn prepare(&self, path: &Path) -> Result<Prepared, Error> {
        let a = audio::decode(path)?;
        self.prepare_audio(&a)
    }

    pub fn prepare_audio(&self, a: &Audio) -> Result<Prepared, Error> {
        let a = audio::resample(&a.to_stereo(), self.sample_rate)?;
        Ok(Prepared(Arc::new(Pcm::complete(&a.samples)), self.sample_rate))
    }

    /// A track that will arrive bit by bit (a song as it downloads): feed the `Feed`
    /// from another thread, and `load` the `Prepared` once a little has arrived.
    /// `expected_secs` is how long the song is said to be, for the time bar meanwhile.
    pub fn stream(&self, expected_secs: f64) -> (Prepared, Feed) {
        let expected = (expected_secs.max(0.0) * self.sample_rate as f64) as usize;
        let pcm = Arc::new(Pcm::new(expected));
        (Prepared(pcm.clone(), self.sample_rate), Feed { pcm, resampler: None, stereo: Vec::new(), rate: self.sample_rate, jumped: 0 })
    }

    /// `stream`, for something long (or, `live`, endless): only the part around what's playing
    /// is kept, and the `Feed` says what it needs next (see `long::feed`).
    pub fn stream_long(&self, expected_secs: f64, live: bool) -> (Prepared, Feed) {
        let expected = (expected_secs.max(0.0) * self.sample_rate as f64) as usize;
        let pcm = Arc::new(Pcm { windowed: true, live, ..Pcm::new(expected) });
        (Prepared(pcm.clone(), self.sample_rate), Feed { pcm, resampler: None, stereo: Vec::new(), rate: self.sample_rate, jumped: 0 })
    }

    /// Swap in a prepared track and start playing it from the beginning.
    pub fn load(&self, p: Prepared, autoplay: bool) {
        let mut s = self.shared.state.lock().unwrap();
        if let Some(old) = s.track.replace(p.0) {
            old.abandon();
        }
        s.next = None;
        s.drop_tail();
        s.fade.settle();
        s.buffering = false;
        s.pos = 0.0;
        s.finished = false;
        s.playing = autoplay;
    }

    pub fn unload(&self) {
        let mut s = self.shared.state.lock().unwrap();
        if let Some(old) = s.track.take() {
            old.abandon();
        }
        s.next = None;
        s.drop_tail();
        s.fade.settle();
        s.playing = false;
        s.pos = 0.0;
    }

    /// Work out how `next` should follow the song now playing (`album`: they follow each
    /// other on one album). None if that song isn't all here yet.
    pub fn plan_blend(&self, next: &Prepared, album: bool) -> Option<Plan> {
        let now = self.shared.state.lock().unwrap().track.clone()?;
        if !now.is_done() || now.failed().is_some() || !next.0.is_done() || now.windowed || next.0.windowed {
            return None;
        }
        let rate = self.sample_rate as f64;
        let n = (blend::LISTEN * rate) as usize;
        let tail = now.mono(now.frames().saturating_sub(n), n);
        let head = next.0.mono(0, n);
        Some(blend::plan(&tail, now.frames() as f64 / rate, &head, next.0.frames() as f64 / rate, self.sample_rate, album))
    }

    /// Have `next` take over from the playing song at the moment `plan` says, by itself.
    /// `blends` counts up when it has. Loading another song cancels it.
    pub fn arm(&self, next: Prepared, plan: Plan) {
        let mut s = self.shared.state.lock().unwrap();
        if s.track.is_some() {
            s.next = Some(Next { track: next.0, plan });
        }
    }

    /// Cancel `arm`. False if there was nothing to cancel (it has already taken over, say).
    pub fn disarm(&self) -> bool {
        self.shared.state.lock().unwrap().next.take().is_some()
    }

    /// How many times an armed song has taken over. (Also frees the songs that are done with,
    /// so call it now and then.)
    pub fn blends(&self) -> u64 {
        let (n, spent) = {
            let mut s = self.shared.state.lock().unwrap();
            let spent = if s.spent.is_empty() { Vec::new() } else { std::mem::replace(&mut s.spent, Vec::with_capacity(8)) };
            (s.blends, spent)
        };
        drop(spent);
        n
    }

    /// Whether the whole song is here (not still downloading, cut short, or too long to be).
    pub fn has_whole_track(&self) -> bool {
        self.shared.state.lock().unwrap().track.as_ref().is_some_and(|t| t.is_done() && t.failed().is_none() && !t.windowed)
    }

    /// Fade out over `secs`, then pause. It counts as paused from the start of the fade.
    pub fn fade_out(&self, secs: f64) {
        let mut s = self.shared.state.lock().unwrap();
        if s.playing {
            s.fade.pausing = true;
            s.fade.to(0.0, secs * self.sample_rate as f64);
        }
    }

    /// Play, coming in from silence over `secs` (or from wherever a fade out had got to).
    pub fn fade_in(&self, secs: f64) {
        let faded = self.shared.state.lock().unwrap().playing;
        self.play();
        let mut s = self.shared.state.lock().unwrap();
        if !faded {
            s.fade.level = 0.0;
        }
        let base = s.fade.base;
        s.fade.to(base, secs * self.sample_rate as f64);
    }

    /// Head for `level` (1: normal, 0: silent) over `secs`, whatever is playing, for the sleep
    /// timer. The volume setting stays as it is. While paused it jumps there.
    pub fn lull(&self, level: f32, secs: f64) {
        let mut s = self.shared.state.lock().unwrap();
        let level = level.clamp(0.0, 1.0);
        s.lull.to(level, secs * self.sample_rate as f64);
        if !s.playing {
            s.lull.level = level;
        }
    }

    /// Play at `level` (0 to 1) of the normal loudness from now on, getting there over `secs`.
    /// The volume setting stays as it is.
    pub fn duck(&self, level: f32, secs: f64) {
        let mut s = self.shared.state.lock().unwrap();
        s.fade.base = level.clamp(0.0, 1.0);
        if !s.playing {
            s.fade.settle();
        } else if !s.fade.pausing {
            let base = s.fade.base;
            s.fade.to(base, secs * self.sample_rate as f64);
        }
    }

    pub fn play(&self) {
        let mut s = self.shared.state.lock().unwrap();
        if s.finished {
            s.pos = 0.0;
            s.finished = false;
            s.mark();
        }
        s.playing = s.track.is_some();
        // (caught while fading out: come back up instead)
        if s.fade.pausing {
            s.fade.pausing = false;
            let base = s.fade.base;
            s.fade.to(base, 0.2 * self.sample_rate as f64);
        }
    }
    /// Silent at once, along with a song still fading out under this one.
    pub fn pause(&self) {
        let mut s = self.shared.state.lock().unwrap();
        s.playing = false;
        s.fade.settle();
    }
    /// `pause` for when another song was picked: also drops the sound already handed to the
    /// device. Phones can queue up a good part of a second of it (more over Bluetooth), and
    /// after a plain pause that still plays to its end. The only way to take it back is to
    /// close the output, so it's closed and opened again, on its own thread.
    /// Call `wait_open` before playing the new song.
    pub fn silence(&self) {
        let sounding = self.shared.state.lock().unwrap().playing;
        self.pause();
        // (computers queue a few hundredths of a second: not worth it there)
        if !sounding || !cfg!(target_os = "android") {
            return;
        }
        let queued = self.shared.latency.load(Ordering::Relaxed) as f64 / self.sample_rate as f64;
        eprintln!("sono: another song was picked, dropping {:.0} ms of sound", queued * 1000.0); // (for the phone test)
        *self.shared.reopening.lock().unwrap() += 1;
        if self.cut.send(()).is_err() {
            self.shared.reopened();
        }
    }

    /// Wait until the output closed by `silence` is open again (not for long: it opens much
    /// quicker than a song does).
    pub fn wait_open(&self) {
        let n = self.shared.reopening.lock().unwrap();
        let _ = self.shared.open_again.wait_timeout_while(n, std::time::Duration::from_secs(2), |n| *n > 0);
    }

    pub fn toggle(&self) {
        if self.is_playing() { self.pause() } else { self.play() }
    }
    pub fn is_playing(&self) -> bool {
        let s = self.shared.state.lock().unwrap();
        s.playing && !s.fade.pausing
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
        s.track.as_ref().map_or(0.0, |t| t.length() as f64 / self.sample_rate as f64)
    }
    /// The song is all in, so `duration` is how long it really is and not what its name said.
    pub fn is_whole(&self) -> bool {
        self.shared.state.lock().unwrap().track.as_ref().is_some_and(|t| t.is_done() && t.failed().is_none())
    }
    /// Waiting for a downloading song to catch up.
    pub fn is_buffering(&self) -> bool {
        self.shared.state.lock().unwrap().buffering
    }
    /// Why the playing song stopped arriving partway, if it did.
    pub fn stream_error(&self) -> Option<String> {
        self.shared.state.lock().unwrap().track.as_ref().and_then(|t| t.failed())
    }
    pub fn seek_to(&self, secs: f64) {
        let mut s = self.shared.state.lock().unwrap();
        if s.track.as_ref().is_some_and(|t| t.live) {
            return;
        }
        let frames = s.track.as_ref().map_or(0, |t| t.length());
        s.drop_tail();
        s.pos = (secs.max(0.0) * self.sample_rate as f64).min(frames as f64);
        s.finished = s.pos >= frames as f64 && frames > 0;
        s.mark();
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

/// The stereo sample at a fractional frame position in `n` frames held in `pieces`,
/// blending the two nearest frames (silence past the end).
fn sample_at(pieces: &[Vec<f32>], n: usize, pos: f64) -> (f32, f32) {
    if pos < 0.0 || pos >= n as f64 {
        return (0.0, 0.0);
    }
    let i = pos as usize;
    let k = (pos - i as f64) as f32;
    let at = |i: usize| {
        let p = &pieces[i / CHUNK];
        let j = (i % CHUNK) * 2;
        (p[j], p[j + 1])
    };
    let a = at(i);
    if k == 0.0 || i + 1 >= n {
        return a;
    }
    let b = at(i + 1);
    (a.0 + (b.0 - a.0) * k, a.1 + (b.1 - a.1) * k)
}

fn find_device(want: Option<&str>) -> Result<cpal::Device, String> {
    let host = cpal::default_host();
    match want {
        None => host.default_output_device().ok_or_else(|| "no audio output device found".into()),
        Some(w) => host
            .output_devices()
            .map_err(|e| e.to_string())?
            .find(|d| d.description().map(|x| x.name().to_lowercase().contains(w)).unwrap_or(false))
            .ok_or_else(|| format!("no output device matching '{w}'")),
    }
}

/// The open sound output.
struct Output {
    stream: Option<cpal::Stream>,
    /// Off once it's being closed, so what it complains about then is ignored.
    live: Arc<AtomicBool>,
    config: cpal::StreamConfig,
    format: SampleFormat,
}

impl Output {
    fn open(dev: &cpal::Device, config: cpal::StreamConfig, format: SampleFormat, sh: &Arc<Shared>) -> Result<Output, String> {
        let live = Arc::new(AtomicBool::new(true));
        let (sh, l) = (sh.clone(), live.clone());
        let stream = match format {
            SampleFormat::I16 => build::<i16>(dev, config, sh, l),
            SampleFormat::I32 => build::<i32>(dev, config, sh, l),
            SampleFormat::U16 => build::<u16>(dev, config, sh, l),
            _ => build::<f32>(dev, config, sh, l),
        }
        .map_err(|e| e.to_string())?;
        stream.play().map_err(|e| e.to_string())?;
        Ok(Output { stream: Some(stream), live, config, format })
    }

    fn close(&mut self) {
        self.live.store(false, Ordering::SeqCst);
        self.stream = None;
    }
}

fn build<T>(dev: &cpal::Device, config: cpal::StreamConfig, sh: Arc<Shared>, live: Arc<AtomicBool>) -> Result<cpal::Stream, cpal::Error>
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
            mono.clear();
            sh.state.lock().unwrap().render(data, ch, rate, &mut mono);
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
            // (closing a stream can count as an error too: that's nothing to recover from)
            if live.load(Ordering::SeqCst) {
                *err_sh.error.lock().unwrap() = Some(e.to_string());
            }
        },
        None,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn in_between_samples_are_blended() {
        let p = Pcm::complete(&[0.0, 1.0, 1.0, 0.0, 0.5, 0.5]);
        let t = p.pieces.read().unwrap();
        assert_eq!(sample_at(&t, 3, 0.0), (0.0, 1.0));
        assert_eq!(sample_at(&t, 3, 0.5), (0.5, 0.5));
        assert_eq!(sample_at(&t, 3, 1.25), (0.875, 0.125));
        assert_eq!(sample_at(&t, 3, 2.0), (0.5, 0.5), "the last frame plays as is");
        assert_eq!(sample_at(&t, 3, 3.0), (0.0, 0.0), "past the end is silence");
        assert_eq!(sample_at(&t, 3, -1.0), (0.0, 0.0));
    }

    const RATE: f64 = 1000.0;

    /// A song of `n` frames all at `level`.
    fn flat(n: usize, level: f32) -> Arc<Pcm> {
        Arc::new(Pcm::complete(&vec![level; n * 2]))
    }
    fn playing(track: Arc<Pcm>) -> State {
        State { track: Some(track), playing: true, volume: 1.0, ..State::new() }
    }
    fn hear(s: &mut State, frames: usize) -> Vec<f32> {
        let mut data = vec![0.0f32; frames * 2];
        s.render(&mut data, 2, RATE, &mut Vec::new());
        data.chunks(2).map(|f| f[0]).collect()
    }
    fn plan(kind: blend::Kind, out_at: f64, len: f64) -> Plan {
        Plan { kind, out_at, in_at: 0.0, len, rise: len, hold: false }
    }

    #[test]
    fn a_gapless_join_misses_no_sample() {
        let ramp = |from: usize, n: usize| Arc::new(Pcm::complete(&(from..from + n).flat_map(|i| [i as f32 / 1000.0; 2]).collect::<Vec<_>>()));
        // however the join falls in the stretches the device asks for
        for block in [7, 50, 100, 333] {
            let mut s = playing(ramp(0, 100));
            s.next = Some(Next { track: ramp(100, 100), plan: plan(blend::Kind::Gapless, 0.1, 0.0) });
            let mut out = Vec::new();
            while !s.finished {
                out.extend(hear(&mut s, block));
            }
            for (i, v) in out[..200].iter().enumerate() {
                assert!((v - i as f32 / 1000.0).abs() < 1e-6, "sample {i} is {v}, in stretches of {block}");
            }
            assert_eq!((s.blends, s.spent.len()), (1, 1));
        }
    }

    #[test]
    fn a_join_a_hair_past_the_end_still_happens() {
        let mut s = playing(flat(100, 0.4));
        s.next = Some(Next { track: flat(100, 0.2), plan: plan(blend::Kind::Gapless, 0.1 + 1e-9, 0.0) });
        hear(&mut s, 150);
        assert_eq!((s.blends, s.pos), (1, 50.0));
    }

    #[test]
    fn songs_cross_and_the_new_one_is_the_playing_one() {
        let (a, b) = (flat(1000, 0.4), flat(1000, 0.4));
        let mut s = playing(a);
        s.next = Some(Next { track: b.clone(), plan: plan(blend::Kind::Beats, 0.5, 0.4) });
        let before = hear(&mut s, 500);
        assert!(before.iter().all(|&v| v == 0.4) && s.blends == 0);
        let during = hear(&mut s, 400);
        assert_eq!(s.blends, 1);
        assert!(Arc::ptr_eq(s.track.as_ref().unwrap(), &b));
        assert_eq!(s.pos, 400.0, "the time shown is the new song's");
        assert!(during.iter().all(|&v| (0.39..0.6).contains(&v)), "no dip and no jump");
        let after = hear(&mut s, 100);
        assert!(s.tail.is_none() && after.iter().all(|&v| v == 0.4));
        assert!(!s.finished);
    }

    #[test]
    fn a_blend_can_be_paused() {
        let mut s = playing(flat(1000, 0.4));
        s.next = Some(Next { track: flat(1000, 0.4), plan: plan(blend::Kind::Beats, 0.5, 0.4) });
        hear(&mut s, 600);
        s.playing = false;
        assert!(hear(&mut s, 300).iter().all(|&v| v == 0.0), "both songs go quiet");
        assert!(s.tail.is_some(), "and carry on together after");
    }

    #[test]
    fn a_seek_past_the_moment_still_starts_the_next_from_its_beginning() {
        let mut s = playing(flat(1000, 0.4));
        s.next = Some(Next { track: flat(1000, 0.2), plan: plan(blend::Kind::Beats, 0.5, 0.4) });
        s.pos = 950.0;
        hear(&mut s, 10);
        assert_eq!((s.blends, s.pos), (1, 10.0));
        hear(&mut s, 390);
        assert_eq!(hear(&mut s, 1), [0.2], "back to full loudness though the old one ran out early");
    }

    #[test]
    fn fading_out_ends_in_a_pause() {
        let mut s = playing(flat(1000, 0.5));
        s.fade.pausing = true;
        s.fade.to(0.0, 100.0);
        let out = hear(&mut s, 200);
        assert!(out.windows(2).all(|w| w[1] <= w[0]), "always quieter");
        assert!(out[50] > 0.2 && out[50] < 0.3 && out[150] == 0.0);
        assert!(!s.playing && !s.finished);
        assert!((s.pos - 100.0).abs() < 2.0, "it stays where it went silent");
        s.playing = true;
        assert_eq!(hear(&mut s, 1), [0.5], "plain play is at full loudness again");
    }

    #[test]
    fn ducking_goes_down_and_comes_back() {
        let mut s = playing(flat(1000, 0.5));
        s.fade.base = 0.2;
        s.fade.to(0.2, 100.0);
        assert!((hear(&mut s, 200)[199] - 0.1).abs() < 1e-6);
        s.fade.base = 1.0;
        s.fade.to(1.0, 100.0);
        assert_eq!(hear(&mut s, 200)[199], 0.5);
    }

    #[test]
    fn the_lull_goes_on_into_another_song() {
        let mut s = playing(flat(1000, 0.4));
        s.lull.to(0.5, 100.0);
        assert!((hear(&mut s, 200)[199] - 0.1).abs() < 1e-6, "half way down sounds like a quarter");
        s.track = Some(flat(1000, 0.8));
        s.fade.settle();
        assert!((hear(&mut s, 1)[0] - 0.2).abs() < 1e-6);
        assert_eq!(s.volume, 1.0, "the volume setting isn't touched");
    }

    #[test]
    fn only_what_would_clip_is_bent() {
        assert_eq!((soften(0.5), soften(-0.9)), (0.5, -0.9));
        assert!(soften(1.6) <= 1.0 && soften(-1.6) >= -1.0 && soften(1.2) > soften(1.0));
    }

    /// A long song's feed, and the player playing it, one frame a millisecond.
    fn long(expected: usize, live: bool) -> (State, Feed) {
        let pcm = Arc::new(Pcm { windowed: true, live, ..Pcm::new(expected) });
        let feed = Feed { pcm: pcm.clone(), resampler: None, stereo: Vec::new(), rate: RATE as u32, jumped: 0 };
        (playing(pcm), feed)
    }
    /// Push frames `from..to`, each one its own number (over a million).
    fn count(f: &mut Feed, from: usize, to: usize) {
        let bit: Vec<f32> = (from..to).flat_map(|i| [i as f32 / 1e6; 2]).collect();
        f.push(RATE as u32, 2, &bit).unwrap();
    }
    fn held(p: &Pcm) -> usize {
        p.pieces.read().unwrap().iter().map(|p| p.len() / 2).sum()
    }

    #[test]
    fn a_long_song_is_only_kept_around_what_plays() {
        let (mut s, mut f) = long(1_000_000, false);
        let (mut have, mut at) = (0, 0);
        while at < 600_000 {
            while f.room() == Room::More {
                count(&mut f, have, have + 5000);
                have += 5000;
            }
            assert_eq!(f.room(), Room::Enough);
            let out = hear(&mut s, 10_000);
            assert!((out[9_999] - (at + 9_999) as f32 / 1e6).abs() < 1e-6, "the right part plays at {at}");
            at += 10_000;
            assert!(held(&f.pcm) < 300_000, "{} frames kept at {at}", held(&f.pcm));
        }
        assert_eq!(f.pcm.length(), 1_000_000);
    }

    #[test]
    fn a_long_song_can_be_jumped_in() {
        let (mut s, mut f) = long(1_000_000, false);
        count(&mut f, 0, 20_000);
        for to in [700_123usize, 65_536, 12] {
            s.pos = to as f64;
            s.mark();
            assert_eq!(f.room(), if to == 12 && f.pcm.floor.load(Ordering::Relaxed) == 0 { Room::More } else { Room::From(to as f64 / RATE) });
            assert_eq!(hear(&mut s, 10), [0.0; 10], "quiet until it's there");
            assert!(s.buffering && !s.finished);
            // (a seek lands a little early)
            let from = to.saturating_sub(300);
            f.jump(to as f64 / RATE, from as f64 / RATE);
            assert_eq!(f.room(), Room::More);
            count(&mut f, from, from + 5000);
            assert!((hear(&mut s, 1)[0] - to as f32 / 1e6).abs() < 1e-6, "plays from {to}");
        }
    }

    #[test]
    fn a_long_song_ends_and_starts_over() {
        let (mut s, mut f) = long(250_000, false);
        for i in 0..20 {
            count(&mut f, i * 10_000, (i + 1) * 10_000);
            hear(&mut s, 9_000);
            f.room();
        }
        f.end();
        assert_eq!(f.pcm.length(), 200_000, "its real length, once that's known");
        assert_eq!(f.room(), Room::Enough);
        hear(&mut s, 30_000);
        assert!(s.finished);
        // round again
        (s.pos, s.finished, s.playing) = (0.0, false, true);
        s.mark();
        hear(&mut s, 10);
        assert!(!s.finished && s.buffering);
        assert_eq!(f.room(), Room::From(0.0));
        f.jump(0.0, 0.0);
        hear(&mut s, 10);
        assert!(!s.finished, "it isn't over just because none of it is here yet");
        count(&mut f, 0, 100);
        assert_eq!(hear(&mut s, 2)[1], 1.0 / 1e6);
    }

    #[test]
    fn radio_has_no_length() {
        let (mut s, mut f) = long(0, true);
        count(&mut f, 0, 200_000);
        assert_eq!((f.pcm.length(), f.room()), (0, Room::Enough));
        hear(&mut s, 199_999);
        assert_eq!(f.room(), Room::More);
        hear(&mut s, 10);
        assert!(s.buffering && !s.finished, "it waits for more");
    }

    #[test]
    fn audio_arriving_in_pieces_lines_up() {
        let p = Pcm::new(10);
        assert_eq!(p.length(), 10, "the expected length while it arrives");
        let mut want = Vec::new();
        // more than one piece's worth, in odd-sized bits
        let total = CHUNK + CHUNK / 2 + 7;
        let mut i = 0;
        while i < total {
            let n = (1000 + i % 333).min(total - i);
            let bit: Vec<f32> = (i..i + n).flat_map(|f| [f as f32, -(f as f32)]).collect();
            want.extend_from_slice(&bit);
            p.push(&bit);
            i += n;
        }
        p.finish();
        assert_eq!(p.frames(), total);
        assert_eq!(p.length(), total);
        let t = p.pieces.read().unwrap();
        assert_eq!(t.len(), 2);
        for f in [0, 1, CHUNK - 1, CHUNK, CHUNK + 1, total - 1] {
            assert_eq!(sample_at(&t, total, f as f64), (f as f32, -(f as f32)), "frame {f}");
        }
    }
}

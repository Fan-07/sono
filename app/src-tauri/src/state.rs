//! Shared state and the background "ticker" that feeds the visualizer and advances the queue.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::Serialize;
use sono_core::audio::Audio;
use sono_core::dsp::{BandMapper, Smoother};
use sono_core::engine::Engine;
use sono_core::library::Library;
use sono_core::stego::Found;
use tauri::{AppHandle, Emitter, Manager};

#[derive(Clone, Serialize, Debug)]
pub struct QItem {
    pub id: String,
    pub path: PathBuf,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub album_id: String,
    pub duration: f64,
}

#[derive(Clone, Copy, Serialize, serde::Deserialize, PartialEq, Eq, Debug, Default)]
#[serde(rename_all = "lowercase")]
pub enum Repeat {
    #[default]
    Off,
    All,
    One,
}

#[derive(Default)]
pub struct Queue {
    pub items: Vec<QItem>,
    pub order: Vec<usize>,
    pub at: usize,
    pub shuffle: bool,
    pub repeat: Repeat,
}

impl Queue {
    pub fn current(&self) -> Option<&QItem> {
        self.order.get(self.at).and_then(|&i| self.items.get(i))
    }

    pub fn reorder(&mut self) {
        let cur = self.order.get(self.at).copied();
        let n = self.items.len();
        self.order = (0..n).collect();
        if self.shuffle && n > 1 {
            let mut seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(7);
            for i in (1..n).rev() {
                seed ^= seed << 13;
                seed ^= seed >> 7;
                seed ^= seed << 17;
                self.order.swap(i, (seed % (i as u64 + 1)) as usize);
            }
            // keep the playing track first so shuffling doesn't jump
            if let Some(c) = cur {
                let p = self.order.iter().position(|&i| i == c).unwrap();
                self.order.swap(0, p);
            }
        }
        self.at = cur.and_then(|c| self.order.iter().position(|&i| i == c)).unwrap_or(0);
    }
}

pub struct Loaded {
    pub mono: Arc<Vec<f32>>,
    pub sample_rate: u32,
    pub found: Vec<Found>,
}

pub struct AppState {
    engine: Mutex<Option<Arc<Engine>>>,
    pub queue: Mutex<Queue>,
    pub library: Mutex<Library>,
    pub lib_path: PathBuf,
    pub covers: Mutex<HashMap<String, Option<String>>>,
    pub cipher: Mutex<Option<Loaded>>,
    pub carrier: Mutex<Option<(PathBuf, Arc<Audio>)>>,
    pub revealed_file: Mutex<Option<(String, Vec<u8>)>>,
    pub loading: AtomicBool,
    /// Bumped by every request to start a track, so a slow decode that's been overtaken
    /// by a newer click doesn't load over it.
    pub generation: AtomicU64,
}

impl AppState {
    pub fn new(data_dir: PathBuf) -> AppState {
        let lib_path = data_dir.join("library.json");
        AppState {
            engine: Mutex::new(None),
            queue: Mutex::new(Queue::default()),
            library: Mutex::new(Library::load(&lib_path)),
            lib_path,
            covers: Mutex::new(HashMap::new()),
            cipher: Mutex::new(None),
            carrier: Mutex::new(None),
            revealed_file: Mutex::new(None),
            loading: AtomicBool::new(false),
            generation: AtomicU64::new(0),
        }
    }

    /// The audio engine, opened on first use (so the app starts even without a sound card).
    pub fn engine(&self) -> Result<Arc<Engine>, String> {
        let mut e = self.engine.lock().unwrap();
        if e.is_none() {
            // SONO_DEVICE picks an output by (part of) its name, like `sono play --device`
            let want = std::env::var("SONO_DEVICE").ok().filter(|d| !d.is_empty());
            *e = Some(Arc::new(Engine::new(want.as_deref()).map_err(|e| e.to_string())?));
        }
        Ok(e.as_ref().unwrap().clone())
    }

    pub fn engine_if_open(&self) -> Option<Arc<Engine>> {
        self.engine.lock().unwrap().clone()
    }
}

#[derive(Clone, Serialize)]
pub struct Status {
    pub track: Option<QItem>,
    pub position: f64,
    pub duration: f64,
    pub playing: bool,
    pub volume: f32,
    pub shuffle: bool,
    pub repeat: Repeat,
    pub index: usize,
    pub count: usize,
    pub loading: bool,
    pub up_next: Vec<QItem>,
}

pub fn status(st: &AppState) -> Status {
    let q = st.queue.lock().unwrap();
    let e = st.engine_if_open();
    Status {
        track: q.current().cloned(),
        position: e.as_ref().map_or(0.0, |e| e.position()),
        duration: e.as_ref().map_or(0.0, |e| e.duration()),
        playing: e.as_ref().is_some_and(|e| e.is_playing()),
        volume: e.as_ref().map_or(0.8, |e| e.volume()),
        shuffle: q.shuffle,
        repeat: q.repeat,
        index: q.at,
        count: q.items.len(),
        loading: st.loading.load(Ordering::Relaxed),
        up_next: q.order.iter().skip(q.at + 1).take(30).filter_map(|&i| q.items.get(i).cloned()).collect(),
    }
}

/// Decode and start the track at queue position `at`. Unplayable files are skipped.
pub fn start(app: &AppHandle, at: usize) -> Result<(), String> {
    let st = app.state::<AppState>();
    let engine = st.engine()?;
    let generation = st.generation.fetch_add(1, Ordering::SeqCst) + 1;
    let current = || st.generation.load(Ordering::SeqCst) == generation;
    let n = st.queue.lock().unwrap().items.len();
    let mut at = at;
    let mut last_err = String::from("nothing to play");
    for _ in 0..n.max(1) {
        let path = {
            let mut q = st.queue.lock().unwrap();
            if at >= q.order.len() {
                return Err(last_err);
            }
            q.at = at;
            match q.current() {
                Some(i) => i.path.clone(),
                None => return Err(last_err),
            }
        };
        st.loading.store(true, Ordering::Relaxed);
        let _ = app.emit("sono://status", status(&st));
        let prepared = engine.prepare(&path);
        if !current() {
            // someone asked for a different track while this one was decoding
            return Ok(());
        }
        st.loading.store(false, Ordering::Relaxed);
        match prepared {
            Ok(p) => {
                engine.load(p, true);
                let _ = app.emit("sono://status", status(&st));
                return Ok(());
            }
            Err(e) => {
                last_err = e.to_string();
                let _ = app.emit("sono://toast", format!("Skipped {}", path.file_name().unwrap_or_default().to_string_lossy()));
                at += 1;
            }
        }
    }
    st.loading.store(false, Ordering::Relaxed);
    let _ = app.emit("sono://status", status(&st));
    Err(last_err)
}

#[derive(Clone, Serialize)]
struct Frame {
    bands: Vec<u8>,
    peaks: Vec<u8>,
    position: f64,
    playing: bool,
}

pub const BANDS: usize = 48;

/// ~60 Hz: spectrum frames for the visualizer, and moving on when a track ends.
pub fn spawn_ticker(app: AppHandle) {
    std::thread::Builder::new()
        .name("sono-ticker".into())
        .spawn(move || {
            let mut mapper: Option<BandMapper> = None;
            let mut smoother = Smoother::new(BANDS);
            let mut last = Instant::now();
            let mut idle_frames = 0u32;
            loop {
                std::thread::sleep(Duration::from_millis(16));
                let st = app.state::<AppState>();
                let Some(engine) = st.engine_if_open() else { continue };
                let dt = last.elapsed().as_secs_f32();
                last = Instant::now();

                if engine.is_finished() && !st.loading.load(Ordering::Relaxed) {
                    let next = {
                        let q = st.queue.lock().unwrap();
                        match q.repeat {
                            Repeat::One => Some(q.at),
                            _ if q.at + 1 < q.items.len() => Some(q.at + 1),
                            Repeat::All if !q.items.is_empty() => Some(0),
                            _ => None,
                        }
                    };
                    let one = st.queue.lock().unwrap().repeat == Repeat::One;
                    match next {
                        Some(_) if one => {
                            engine.seek_to(0.0);
                            engine.play();
                        }
                        Some(i) => {
                            let _ = start(&app, i);
                        }
                        None => {
                            engine.seek_to(0.0);
                            engine.pause();
                            let _ = app.emit("sono://status", status(&st));
                        }
                    }
                }

                let playing = engine.is_playing();
                // keep emitting briefly after pausing so the bars can fall
                idle_frames = if playing { 0 } else { idle_frames.saturating_add(1) };
                if idle_frames > 90 && !idle_frames.is_multiple_of(15) {
                    continue;
                }
                if mapper.as_ref().is_none_or(|m| m.sample_rate != engine.sample_rate) {
                    mapper = Some(BandMapper::new(4096, engine.sample_rate, 35.0, 16000.0, BANDS));
                }
                let target = if playing { mapper.as_mut().unwrap().magnitudes(&engine.window(4096), -70.0) } else { vec![0.0; BANDS] };
                smoother.update(&target, dt);
                let q8 = |v: &[f32]| v.iter().map(|x| (x.clamp(0.0, 1.0) * 255.0) as u8).collect();
                let _ = app.emit("sono://frame", Frame { bands: q8(&smoother.values), peaks: q8(&smoother.peaks), position: engine.position(), playing });
            }
        })
        .expect("ticker thread");
}

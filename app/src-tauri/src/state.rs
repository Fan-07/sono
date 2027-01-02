//! Shared state and the background "ticker" that feeds the visualizer and advances the queue.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicU8, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use sono_core::beat::{self, BeatFinder};
use sono_core::audio::Audio;
use sono_core::dsp::{BandMapper, Smoother};
use sono_core::engine::{Engine, Prepared};
use sono_core::library::Library;
use sono_core::long;
use sono_core::stego::Found;
use tauri::{AppHandle, Emitter, Manager};

#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct QItem {
    pub id: String,
    pub path: PathBuf,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub album_id: String,
    pub duration: f64,
    /// Online songs: where to fetch the audio (into `path`, a cache file) before playing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    /// Online songs: their cover art.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub art: Option<String>,
    /// Online songs: the song as its library lists it, which is what downloading it takes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub song: Option<Box<sono_core::online::WebTrack>>,
}

#[derive(Clone, Copy, Serialize, serde::Deserialize, PartialEq, Eq, Debug, Default)]
#[serde(rename_all = "lowercase")]
pub enum Repeat {
    #[default]
    Off,
    All,
    One,
}

#[derive(Default, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Queue {
    pub items: Vec<QItem>,
    pub order: Vec<usize>,
    pub at: usize,
    pub shuffle: bool,
    pub repeat: Repeat,
    /// The songs Sono added by itself because they go with what was playing (see `similar`).
    pub similar: Vec<String>,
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

    /// Where Previous goes: the song before, or round to the last one unless repeat is off.
    pub fn prev_index(&self) -> Option<usize> {
        match self.at {
            0 if self.repeat == Repeat::Off || self.items.len() < 2 => None,
            0 => Some(self.items.len() - 1),
            at => Some(at - 1),
        }
    }

    /// Where Next goes: the following track, wrapping round unless repeat is off.
    pub fn next_index(&self) -> Option<usize> {
        let n = self.items.len();
        if n == 0 {
            None
        } else if self.at + 1 < n {
            Some(self.at + 1)
        } else if self.repeat == Repeat::Off {
            None
        } else {
            Some(0)
        }
    }

    /// The first song after this one that `plays`, going round when everything repeats.
    pub fn next_that(&self, plays: impl Fn(&QItem) -> bool) -> Option<&QItem> {
        let again = if self.repeat == Repeat::Off { 0 } else { self.at };
        let after = self.order.iter().skip(self.at + 1).chain(self.order.iter().take(again));
        after.filter_map(|&i| self.items.get(i)).find(|i| plays(i))
    }

    /// Put tracks right after the current one ("Play next"), or at the end of what was picked:
    /// before any similar songs Sono lined up after that.
    pub fn add(&mut self, new: Vec<QItem>, next: bool) {
        let first = self.items.len();
        let ids = first..first + new.len();
        // (picked by hand now, even if Sono had chosen it before)
        self.similar.retain(|id| !new.iter().any(|n| n.id == *id));
        self.items.extend(new);
        if first == 0 {
            self.order = ids.collect();
            self.at = 0;
        } else if next {
            let at = (self.at + 1).min(self.order.len());
            self.order.splice(at..at, ids);
        } else {
            let at = self.similar_from().map_or(self.order.len(), |i| self.at + 1 + i);
            self.order.splice(at..at, ids);
        }
    }

    /// Take the track at play position `pos` out of the queue. The playing one stays put.
    pub fn remove(&mut self, pos: usize) -> bool {
        if pos >= self.order.len() || pos == self.at {
            return false;
        }
        let gone = self.order.remove(pos);
        self.items.remove(gone);
        for i in &mut self.order {
            if *i > gone {
                *i -= 1;
            }
        }
        if pos < self.at {
            self.at -= 1;
        }
        true
    }

    /// The places (in play order, first to last) of songs still to come that are where they're
    /// said to be: `(place, id)`.
    fn still_there(&self, songs: &[(usize, String)]) -> Vec<usize> {
        let mut at: Vec<usize> = songs
            .iter()
            .filter(|(pos, id)| *pos > self.at && self.order.get(*pos).and_then(|&i| self.items.get(i)).is_some_and(|i| &i.id == id))
            .map(|(pos, _)| *pos)
            .collect();
        at.sort_unstable();
        at.dedup();
        at
    }

    /// Take these songs out of what's still to come.
    pub fn remove_many(&mut self, songs: &[(usize, String)]) {
        for pos in self.still_there(songs).into_iter().rev() {
            self.remove(pos);
        }
    }

    /// Move these songs right after the playing one, keeping their order.
    pub fn play_next(&mut self, songs: &[(usize, String)]) {
        let at = self.still_there(songs);
        let moved: Vec<usize> = at.iter().map(|&pos| self.order[pos]).collect();
        // (picked by hand now, even if Sono had chosen it)
        let ids: Vec<String> = moved.iter().map(|&i| self.items[i].id.clone()).collect();
        self.similar.retain(|id| !ids.contains(id));
        for pos in at.into_iter().rev() {
            self.order.remove(pos);
        }
        let to = (self.at + 1).min(self.order.len());
        self.order.splice(to..to, moved);
    }

    /// Drop everything after the playing track.
    pub fn clear_upcoming(&mut self) {
        let keep: Vec<QItem> = self.order.iter().take(self.at + 1).filter_map(|&i| self.items.get(i).cloned()).collect();
        self.order = (0..keep.len()).collect();
        self.items = keep;
        self.at = self.at.min(self.items.len().saturating_sub(1));
    }

    /// Leave the current song for the next one after it that's in `here` (by id). With none
    /// left that can play, the queue empties.
    pub fn skip_to_one_of(&mut self, here: &HashSet<String>) {
        let next = (self.at + 1..self.order.len()).find(|&i| self.order.get(i).and_then(|&i| self.items.get(i)).is_some_and(|i| here.contains(&i.id)));
        match next {
            Some(i) => self.at = i,
            None => {
                self.items.clear();
                self.order.clear();
                self.similar.clear();
                self.at = 0;
            }
        }
    }

    /// Take every song that plays from one of these files out of the queue. Returns whether
    /// there's a song left to carry on with: the current one if it stays, or else the next
    /// that does.
    pub fn leave_files(&mut self, gone: &HashSet<PathBuf>) -> bool {
        let stays = |i: &usize| self.items.get(*i).is_some_and(|i| !gone.contains(&i.path));
        let before = self.order.iter().take(self.at).filter(|i| stays(i)).count();
        let more = self.order.iter().skip(self.at).any(&stays);
        // where each song that stays ends up in `items`
        let mut to = Vec::with_capacity(self.items.len());
        let mut n = 0;
        for i in 0..self.items.len() {
            to.push(stays(&i).then_some(n));
            n += stays(&i) as usize;
        }
        self.order = self.order.iter().filter_map(|&i| to.get(i).copied().flatten()).collect();
        self.items.retain(|i| !gone.contains(&i.path));
        // (past the end: round to the first one, like Next does unless repeat is off)
        self.at = if more { before } else { 0 };
        more || (self.repeat != Repeat::Off && !self.items.is_empty())
    }

    /// What plays when the current track runs out on its own.
    pub fn after_end(&self) -> Option<usize> {
        match self.repeat {
            Repeat::One if !self.items.is_empty() => Some(self.at),
            _ => self.next_index(),
        }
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
    pub session_path: PathBuf,
    pub covers: Mutex<HashMap<String, Option<String>>>,
    /// Small covers made before, so the library's pictures are there right away next time.
    pub covers_dir: PathBuf,
    /// Albums that were merged, and what's needed to take them apart again.
    pub merges: Mutex<Vec<sono_core::library::Merge>>,
    /// merges.json, with the covers that were replaced beside it.
    pub merges_dir: PathBuf,
    pub cipher: Mutex<Option<Loaded>>,
    pub carrier: Mutex<Option<(PathBuf, Arc<Audio>)>>,
    pub revealed_file: Mutex<Option<(String, Vec<u8>)>>,
    pub loading: AtomicBool,
    /// A song that was picked and is still being looked up, and what follows it. It's not in the
    /// queue yet, but it's what the screen shows: the song before has stopped.
    pub coming: Mutex<Option<Vec<QItem>>>,
    /// The id of the song that's in the player. Usually the queue's own song, but not while
    /// another one is opening, or after that one couldn't.
    pub loaded: Mutex<Option<String>>,
    /// Whether songs that have been played carry a hidden message, by path (with the file's
    /// modified time, so an edited file gets scanned again).
    pub hidden: Mutex<HashMap<PathBuf, (u64, Option<Hidden>)>>,
    /// Whether the interface moves with the beat (Max animations), so beats are worth looking for.
    pub beats: AtomicBool,
    /// What the interface needs from the ticker: see `VISUALS_*`.
    pub visuals: AtomicU8,
    /// Who gets to change the song: the newest request to start one (see `Starts`).
    pub starts: Starts,
    /// The next song is being started after one ran out (see `advance`).
    pub advancing: AtomicBool,
    /// Held for a whole library rescan or addition, so two can't overwrite each other's work.
    pub scanning: Mutex<()>,
}

impl AppState {
    pub fn new(data_dir: PathBuf) -> AppState {
        let lib_path = data_dir.join("library.json");
        let data_dir = &data_dir;
        AppState {
            engine: Mutex::new(None),
            queue: Mutex::new(Queue::default()),
            library: Mutex::new(Library::load(&lib_path)),
            lib_path,
            session_path: data_dir.join("session.json"),
            covers: Mutex::new(HashMap::new()),
            covers_dir: data_dir.join("covers"),
            merges: Mutex::new(std::fs::read(data_dir.join("merges").join("merges.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()),
            merges_dir: data_dir.join("merges"),
            cipher: Mutex::new(None),
            carrier: Mutex::new(None),
            revealed_file: Mutex::new(None),
            loading: AtomicBool::new(false),
            coming: Mutex::new(None),
            loaded: Mutex::new(None),
            hidden: Mutex::new(HashMap::new()),
            beats: AtomicBool::new(false),
            visuals: AtomicU8::new(VISUALS_FULL),
            starts: Starts::default(),
            advancing: AtomicBool::new(false),
            scanning: Mutex::new(()),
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

/// Every request to change the song (Next, a click, a song running out) takes a ticket,
/// and only the newest ticket may touch the player. Checking the ticket and acting on it
/// happen under one lock: otherwise a slow, older request could pass its check, then a
/// newer one load its song, and then the older one load right over it, so the song you
/// picked never plays.
#[derive(Default)]
pub struct Starts {
    newest: AtomicU64,
    turn: Mutex<()>,
}

impl Starts {
    /// A new request: every older one stops counting.
    pub fn begin(&self) -> u64 {
        self.newest.fetch_add(1, Ordering::SeqCst) + 1
    }

    /// The newest ticket so far (to act later only if nothing has changed the song since).
    pub fn latest(&self) -> u64 {
        self.newest.load(Ordering::SeqCst)
    }

    pub fn is_current(&self, ticket: u64) -> bool {
        self.newest.load(Ordering::SeqCst) == ticket
    }

    /// Run `f` only if `ticket` is still the newest. A newer request that begins meanwhile
    /// waits its turn, so it always acts after this, never before.
    pub fn if_current<R>(&self, ticket: u64, f: impl FnOnce() -> R) -> Option<R> {
        let _turn = self.turn.lock().unwrap_or_else(|e| e.into_inner());
        self.is_current(ticket).then(f)
    }
}

#[derive(Clone, Serialize)]
pub struct Status {
    pub track: Option<QItem>,
    pub position: f64,
    pub duration: f64,
    /// `duration` was measured: until all of a song is in, it's only what its name said.
    pub exact: bool,
    pub playing: bool,
    pub volume: f32,
    /// Playback speed, 1.0 = normal.
    pub speed: f64,
    pub shuffle: bool,
    pub repeat: Repeat,
    pub index: usize,
    pub count: usize,
    pub loading: bool,
    pub up_next: Vec<QItem>,
    /// Where in `up_next` the songs Sono chose begin, if it chose any.
    pub similar_from: Option<usize>,
    /// Set when the playing song carries a hidden message.
    pub hidden: Option<Hidden>,
}

#[derive(Clone, Copy, Serialize, Debug, PartialEq)]
pub struct Hidden {
    pub copies: usize,
    pub locked: bool,
}

/// Nothing to draw: the window is hidden.
pub const VISUALS_OFF: u8 = 0;
// (anything in between: only the playback position, for the mini player's progress bar)
/// The full visualizer.
pub const VISUALS_FULL: u8 = 2;

fn modified_secs(path: &std::path::Path) -> u64 {
    let modified = std::fs::metadata(path).and_then(|m| m.modified()).ok();
    modified.and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs())
}

/// Songs longer than this (seconds) aren't looked through for hidden messages by themselves:
/// that takes unpacking all of it.
const SCAN_UP_TO: f64 = 40.0 * 60.0;

/// Check, in the background, whether the song now playing carries a hidden message; the
/// Listen screen shows a hint if it does. Waits a moment first so skipping through songs
/// doesn't start a scan for each.
pub fn spawn_scan(app: &AppHandle, path: PathBuf) {
    let app = app.clone();
    std::thread::spawn(move || {
        let st = app.state::<AppState>();
        let modified = modified_secs(&path);
        if st.hidden.lock().unwrap().get(&path).is_some_and(|(m, _)| *m == modified) {
            let _ = app.emit("sono://status", status(&st));
            return;
        }
        std::thread::sleep(Duration::from_millis(600));
        let still_playing = || st.queue.lock().unwrap().current().is_some_and(|i| i.path == path);
        if !still_playing() {
            return;
        }
        let found = sono_core::audio::decode(&path)
            .map(|a| sono_core::stego::scan_mono(&a.mono(), a.sample_rate))
            .unwrap_or_default();
        let hidden = (!found.is_empty()).then(|| Hidden { copies: found.len(), locked: found.iter().any(|f| f.encrypted) });
        st.hidden.lock().unwrap().insert(path.clone(), (modified, hidden));
        if hidden.is_some() && still_playing() {
            let _ = app.emit("sono://status", status(&st));
        }
    });
}

/// The song to show: the one that was just picked, even while it's still being looked up.
fn shown(st: &AppState) -> Option<QItem> {
    let coming = st.coming.lock().unwrap().as_ref().and_then(|c| c.first().cloned());
    coming.or_else(|| st.queue.lock().unwrap().current().cloned())
}

/// Where in the song we are, and how long it is. While a picked song loads, the player still
/// holds the one before: its time isn't the new song's, which hasn't started.
fn progress(st: &AppState, engine: Option<&Engine>) -> (f64, f64) {
    if st.loading.load(Ordering::Relaxed) {
        return (0.0, shown(st).map_or(0.0, |i| i.duration));
    }
    engine.map_or((0.0, 0.0), |e| (e.position(), e.duration()))
}

pub fn status(st: &AppState) -> Status {
    let e = st.engine_if_open();
    let (position, duration) = progress(st, e.as_deref());
    let coming = st.coming.lock().unwrap().clone();
    let q = st.queue.lock().unwrap();
    let short = |i: &QItem| QItem { song: None, ..i.clone() }; // (this is sent often)
    let up_next = match &coming {
        Some(c) => c.iter().skip(1).map(short).collect(),
        None => q.order.iter().skip(q.at + 1).take(30).filter_map(|&i| q.items.get(i)).map(short).collect(),
    };
    let similar_from = if coming.is_none() { q.similar_from() } else { None };
    let track = coming.and_then(|c| c.into_iter().next()).or_else(|| q.current().cloned());
    Status {
        hidden: track.as_ref().and_then(|i| st.hidden.lock().unwrap().get(&i.path).and_then(|(_, h)| *h)),
        track,
        position,
        duration,
        exact: !st.loading.load(Ordering::Relaxed) && e.as_ref().is_some_and(|e| e.is_whole()),
        playing: e.as_ref().is_some_and(|e| e.is_playing()),
        volume: e.as_ref().map_or(0.8, |e| e.volume()),
        speed: e.as_ref().map_or(1.0, |e| e.speed()),
        shuffle: q.shuffle,
        repeat: q.repeat,
        similar_from,
        index: q.at,
        count: q.items.len(),
        loading: st.loading.load(Ordering::Relaxed) || e.as_ref().is_some_and(|e| e.is_buffering()),
        up_next,
    }
}

/// Whether the music goes on by itself after this song.
fn follows(q: &Queue) -> bool {
    q.after_end().is_some() || crate::similar::carries_on(q)
}

/// Just what's playing and where: cheaper than `status` for things that poll.
#[cfg_attr(mobile, allow(dead_code))] // the media keys read it; phones have none yet
pub struct Now {
    pub track: Option<QItem>,
    pub position: f64,
    pub duration: f64,
    pub playing: bool,
    pub speed: f64,
}

#[cfg_attr(mobile, allow(dead_code))]
pub fn now(st: &AppState) -> Now {
    // (a song that ran out with another to follow is between two songs, not paused. Android
    // would take Sono's place as the music player away, and not give it back with the screen off)
    let between = st.advancing.load(Ordering::SeqCst) || (st.engine_if_open().is_some_and(|e| e.is_finished()) && follows(&st.queue.lock().unwrap()));
    let e = st.engine_if_open();
    let (position, duration) = progress(st, e.as_deref());
    Now {
        track: shown(st),
        position,
        duration,
        // (a song that's loading plays in a moment: the phone's player shouldn't blink to
        // "paused" and back on every switch)
        playing: between || st.loading.load(Ordering::Relaxed) || e.as_ref().is_some_and(|e| e.is_playing()),
        speed: e.as_ref().map_or(1.0, |e| e.speed()),
    }
}

/// A song was picked, but what to play for it still has to be looked up online: the song
/// you're leaving stops now, not when the answer arrives, and the picked one (`coming`, then
/// what follows it) is what the screen shows meanwhile. Hand the ticket to `still_wanted`
/// once it has: a newer pick may have been made meanwhile.
pub fn hush(app: &AppHandle, coming: impl FnOnce(&AppState) -> Vec<QItem>) -> u64 {
    let st = app.state::<AppState>();
    let ticket = st.starts.begin();
    st.starts.if_current(ticket, || {
        if let Some(e) = st.engine_if_open() {
            e.silence();
        }
    });
    let coming = Some(coming(&st)).filter(|c| !c.is_empty());
    st.starts.if_current(ticket, || {
        *st.coming.lock().unwrap() = coming;
        st.loading.store(true, Ordering::Relaxed);
    });
    let _ = app.emit("sono://status", status(&st));
    ticket
}

/// The look-up after a `hush` came to nothing: stop showing "loading" (the old song is still
/// there, paused).
pub fn unhush(app: &AppHandle, ticket: u64) {
    let st = app.state::<AppState>();
    if st.starts.if_current(ticket, || settled(&st)).is_some() {
        let _ = app.emit("sono://status", status(&st));
    }
}

/// Pause, and call off a song that's still on its way.
pub fn hold(app: &AppHandle) {
    let st = app.state::<AppState>();
    let ticket = st.starts.begin();
    st.starts.if_current(ticket, || {
        // the queue is already on a song that's still opening: the player holds the one before
        // it. Without that one, Play starts the right song
        let opening = st.loading.load(Ordering::Relaxed) && st.coming.lock().unwrap().is_none();
        settled(&st);
        if let Some(e) = st.engine_if_open() {
            e.silence();
            if opening {
                e.unload();
            }
        }
    });
    let _ = app.emit("sono://status", status(&st));
}

/// Offline mode was just turned on: the music pauses, and Play carries on from there. A song
/// that isn't on this device for good is stopped instead (even if some of it is still in the
/// cache), and the next one in the queue that is waits in its place. Returns the title of the
/// song that had to stop.
pub fn leave_online(app: &AppHandle) -> Option<String> {
    let st = app.state::<AppState>();
    // (also calls off a song that's on its way)
    let ticket = st.starts.begin();
    let web = app.state::<crate::web::WebState>();
    let picked = st.coming.lock().unwrap().as_ref().and_then(|c| c.first().cloned()).filter(|i| !crate::web::here_for_good(&web, i));
    let queued: Vec<QItem> = {
        let q = st.queue.lock().unwrap();
        q.order.iter().skip(q.at).filter_map(|&i| q.items.get(i).cloned()).collect()
    };
    let here: HashSet<String> = queued.into_iter().filter(|i| crate::web::here_for_good(&web, i)).map(|i| i.id).collect();
    let stopped = st.starts.if_current(ticket, || {
        // the queue is already on a song that's still opening: the player holds the one before it
        let opening = st.loading.load(Ordering::Relaxed) && st.coming.lock().unwrap().is_none();
        settled(&st);
        let engine = st.engine_if_open();
        let mut q = st.queue.lock().unwrap();
        let gone = q.current().filter(|i| !here.contains(&i.id)).map(|i| i.title.clone());
        if let Some(e) = engine {
            if gone.is_some() || opening {
                e.silence();
                e.unload();
            } else {
                e.pause();
            }
        }
        if gone.is_some() {
            q.skip_to_one_of(&here);
        }
        gone
    })?;
    save_session(&st); // (or the next start would bring the stopped song back)
    let _ = app.emit("sono://status", status(&st));
    picked.map(|i| i.title).or(stopped)
}

/// These files are about to be deleted: songs that play from them leave the queue, and if one
/// is playing now, it stops. Returns the place in the queue to play on from, if it was.
pub fn leave_files(app: &AppHandle, gone: &HashSet<PathBuf>) -> Option<usize> {
    let st = app.state::<AppState>();
    let hit = |i: Option<&QItem>| i.is_some_and(|i| gone.contains(&i.path));
    let coming = hit(st.coming.lock().unwrap().as_ref().and_then(|c| c.first()));
    let playing = coming || hit(st.queue.lock().unwrap().current());
    let on = if playing {
        // (also calls off a song that's on its way)
        let ticket = st.starts.begin();
        st.starts.if_current(ticket, || {
            let engine = st.engine_if_open();
            let sounding = st.loading.load(Ordering::Relaxed) || engine.as_ref().is_some_and(|e| e.is_playing());
            settled(&st);
            if let Some(e) = engine {
                e.silence();
                e.unload();
            }
            *st.loaded.lock().unwrap() = None;
            let mut q = st.queue.lock().unwrap();
            (q.leave_files(gone) && sounding).then_some(q.at)
        })
    } else {
        st.queue.lock().unwrap().leave_files(gone);
        None
    };
    save_session(&st); // (or the next start would bring them back)
    let _ = app.emit("sono://status", status(&st));
    on.flatten()
}

/// Nothing is on its way any more: the queue's own song shows again.
fn settled(st: &AppState) {
    *st.coming.lock().unwrap() = None;
    st.loading.store(false, Ordering::Relaxed);
}

/// Open a file for playing. Songs are handed over as soon as a moment of them is decoded, the
/// rest following while they play: decoding a whole song first took a phone a second or more,
/// and that was the silence after every switch.
fn open_file(app: &AppHandle, engine: &Engine, path: &std::path::Path, expected: f64) -> Result<Prepared, String> {
    let app = app.clone();
    open_quick(engine, path, expected, move || {
        // the time bar can show the exact length now
        let _ = app.emit("sono://status", status(&app.state::<AppState>()));
    })
}

/// A radio station.
pub fn is_live(i: &QItem) -> bool {
    i.url.as_deref().is_some_and(long::is_live)
}

/// Too long to keep in memory whole: it's played a stretch at a time instead.
pub fn is_long(i: &QItem) -> bool {
    is_live(i) || i.duration >= long::LONG
}

/// Open something long, from its file if it's here, else straight from where it is online
/// (none of it is kept). None: it's not long, or only plays once it has been downloaded.
fn open_long(engine: &Engine, i: &QItem) -> Option<Result<Prepared, String>> {
    let here = i.path.is_file();
    let url = i.url.clone().filter(|u| !u.starts_with(sono_core::ytm::STREAM_PREFIX));
    if !is_long(i) || !(here || url.is_some()) {
        return None;
    }
    let live = is_live(i);
    let (prepared, feed) = engine.stream_long(i.duration, live);
    let (tell, ready) = std::sync::mpsc::channel();
    let path = i.path.clone();
    let spawned = std::thread::Builder::new().name("sono-long".into()).spawn(move || {
        let open = || match &url {
            Some(u) if !here => sono_core::online::open_long(u),
            _ => long::file(&path),
        };
        long::feed(feed, live, open, |r| drop(tell.send(r)));
    });
    if let Err(e) = spawned {
        return Some(Err(e.to_string()));
    }
    Some(match ready.recv_timeout(Duration::from_secs(45)) {
        Ok(r) => r.map(|()| prepared),
        Err(_) => {
            prepared.abandon();
            Err("that took too long to start".into())
        }
    })
}

/// `open_file`, telling `whole` once all of the song is in.
fn open_quick(engine: &Engine, path: &std::path::Path, expected: f64, whole: impl FnOnce() + Send + 'static) -> Result<Prepared, String> {
    // how long it is isn't known: a time bar that grows as it plays would be worse than a wait
    if expected <= 0.0 {
        return engine.prepare(path).map_err(|e| e.to_string());
    }
    let file = std::fs::File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let (prepared, mut feed) = engine.stream(expected);
    let (ready, is_ready) = std::sync::mpsc::channel::<Result<(), String>>();
    let path = path.to_path_buf();
    std::thread::spawn(move || {
        let ext = path.extension().and_then(|e| e.to_str());
        let mut told = false;
        let done = sono_core::audio::decode_source(Box::new(file), ext, &path.display().to_string(), |rate, ch, samples| {
            if feed.push(rate, ch, samples).is_err() {
                return false;
            }
            if !told && feed.buffered() >= 1.0 {
                told = true;
                let _ = ready.send(Ok(()));
            }
            !feed.abandoned()
        });
        // (a file that's damaged partway plays up to there)
        if feed.buffered() == 0.0 {
            let why = done.err().map_or_else(|| "contains no audio".to_string(), |e| e.to_string());
            feed.fail(why.clone());
            let _ = ready.send(Err(why));
            return;
        }
        let skipped = feed.abandoned();
        feed.finish();
        let _ = ready.send(Ok(()));
        if !skipped {
            whole();
        }
    });
    is_ready.recv().unwrap_or_else(|_| Err("couldn't open that song".into())).map(|_| prepared)
}

/// Nothing new could start: back to the queue as it was (`before`, if another one took its
/// place), on the song at `was_at`. Says whether that's the song in the player: if not, Play
/// has to open it again, or it would play one song under another one's name.
fn back_to(st: &AppState, before: Option<Queue>, was_at: usize) -> bool {
    let mut q = st.queue.lock().unwrap();
    if let Some(before) = before {
        *q = before;
    } else if was_at < q.order.len() {
        q.at = was_at;
    }
    settled(st);
    let loaded = st.loaded.lock().unwrap();
    q.current().is_some_and(|i| loaded.as_ref() == Some(&i.id))
}

/// What to tell about a song that couldn't play.
fn cant_play(item: &QItem, on_the_web: bool, offline: bool) -> String {
    let title = &item.title;
    if offline && crate::connection::offline_mode() {
        format!("Offline mode is on, and “{title}” isn't saved on this device. Turn it off in Settings to stream it.")
    } else if offline {
        format!("You're offline, and “{title}” isn't saved on this device yet.")
    } else if is_live(item) {
        format!("{title} isn't on the air right now")
    } else if item.url.as_deref().is_some_and(|u| u.starts_with(sono_core::catalog::PREVIEW_PREFIX)) {
        format!("Sono couldn't find “{title}” anywhere it can play from.")
    } else if on_the_web {
        format!("Couldn't reach “{title}” right now. Try again in a bit.")
    } else {
        format!("Couldn't play “{title}”. Its file may be gone or damaged.")
    }
}

/// Play on from queue position `at`. Songs that can't play are skipped.
pub fn start(app: &AppHandle, at: usize) -> Result<(), String> {
    open_at(app, at, true, None)
}

/// Play the song at queue position `at`: the one that was asked for, so if it can't play,
/// nothing else does in its place. `before`: the queue this one took the place of, which comes
/// back then.
pub fn pick(app: &AppHandle, at: usize, before: Option<Queue>) -> Result<(), String> {
    open_at(app, at, false, before)
}

/// `start` (`or_next`) with a queue to go back to, for playing a whole new list.
pub fn open_at(app: &AppHandle, at: usize, or_next: bool, before: Option<Queue>) -> Result<(), String> {
    let st = app.state::<AppState>();
    let engine = st.engine().inspect_err(|_| settled(&st))?;
    let ticket = st.starts.begin();
    let current = || st.starts.is_current(ticket);
    let (n, was_at) = {
        let q = st.queue.lock().unwrap();
        (q.items.len(), q.at)
    };
    let mut at = at;
    let mut last_err = String::from("nothing to play");
    // online songs passed over because there's no internet: told once at the end, not
    // a toast per song
    let mut offline_skips = 0usize;
    // and the ones that were known not to play
    let mut passed: Vec<String> = Vec::new();
    let mut before = before;
    let mut give_up = |last_err: String, offline_skips: usize| {
        // nothing new could start: point the queue back at the song you were on (still
        // loaded, paused if a try silenced it), or the screen would name a song that
        // isn't the one in the player
        // (a newer request owns the queue and the spinner now: leave them be)
        let mine = st.starts.if_current(ticket, || {
            if !back_to(&st, before.take(), was_at) {
                engine.unload();
            }
        });
        if mine.is_none() {
            return Ok(());
        }
        let _ = app.emit("sono://status", status(&st));
        if offline_skips > 0 && or_next {
            Err(if crate::connection::offline_mode() { MODE_NOTHING } else { OFFLINE_NOTHING }.to_string())
        } else {
            Err(last_err)
        }
    };
    for _ in 0..n.max(1) {
        if !current() {
            return Ok(()); // something newer was picked while the last try failed
        }
        let item = {
            let mut q = st.queue.lock().unwrap();
            // (the last ones couldn't play, but the queue goes round)
            if at >= q.order.len() && or_next && q.repeat == Repeat::All {
                at = 0;
            }
            if at >= q.order.len() {
                drop(q);
                return give_up(last_err, offline_skips);
            }
            q.at = at;
            match q.current() {
                Some(i) => i.clone(),
                None => {
                    drop(q);
                    return give_up(last_err, offline_skips);
                }
            }
        };
        let QItem { id, path, url, title, artist, duration: expected, .. } = item.clone();
        // an online song that isn't saved yet, while offline: don't even try
        let needs_web = url.is_some() && !path.exists();
        if needs_web && !crate::connection::is_online() {
            offline_skips += 1;
            if !or_next {
                return give_up(cant_play(&item, true, true), offline_skips);
            }
            at += 1;
            continue;
        }
        // it was tried a moment ago, in vain: straight on to the next, no silence while it fails again
        if or_next && crate::web::cant_now(&item) {
            last_err = cant_play(&item, needs_web, false);
            passed.push(title);
            at += 1;
            continue;
        }
        // the song you're leaving goes quiet right away, instead of playing on while the new
        // one opens (which, for an online song, can take a while): skipping should sound
        // like skipping. It's paused, not unloaded, in case nothing else can start.
        let hushed = st.starts.if_current(ticket, || {
            engine.silence();
            // (it's in the queue by now)
            *st.coming.lock().unwrap() = None;
            st.loading.store(true, Ordering::Relaxed);
        });
        if hushed.is_none() {
            return Ok(());
        }
        let _ = app.emit("sono://status", status(&st));
        // online songs not in the cache yet start playing as they download (and land in
        // the cache as they go); YouTube Music tracks download cleanly via ytm + JioSaavn fallback
        let prepared = match (open_long(&engine, &item), url.as_deref()) {
            (Some(p), _) => p,
            (None, Some(u)) if !path.exists() && !u.starts_with(sono_core::ytm::STREAM_PREFIX) => crate::web::stream(app, &engine, &path, u, expected),
            _ => crate::web::fetch_with_meta(&path, url.as_deref(), Some(&title), Some(&artist), expected)
                .and_then(|_| open_file(app, &engine, &path, expected)),
        };
        if needs_web && prepared.is_ok() {
            crate::connection::worked(app);
        }
        let prepared = match prepared {
            Ok(p) => {
                engine.wait_open();
                // swapped in only if nobody picked another song while this one opened
                // (checked and loaded in one go: see `Starts`)
                let mut p = Some(p);
                let loaded = st.starts.if_current(ticket, || {
                    engine.load(p.take().unwrap(), true);
                    *st.loaded.lock().unwrap() = Some(id);
                    st.loading.store(false, Ordering::Relaxed);
                });
                if loaded.is_none() {
                    // overtaken: a song still downloading stops
                    if let Some(p) = p {
                        p.abandon();
                    }
                    return Ok(());
                }
                Ok(())
            }
            Err(e) => {
                if !current() {
                    return Ok(());
                }
                Err(e)
            }
        };
        match prepared {
            Ok(()) => {
                crate::web::note_cant(&path, false);
                let _ = app.emit("sono://status", status(&st));
                if let Some(item) = st.queue.lock().unwrap().current().cloned() {
                    crate::history::record_play(app, &item);
                }
                if is_live(&item) {
                    std::thread::spawn(move || sono_core::radio::played(&item.id));
                } else if expected < SCAN_UP_TO {
                    spawn_scan(app, path);
                }
                crate::web::prefetch_next(app);
                crate::similar::top_up(app);
                match passed.as_slice() {
                    [] => {}
                    [title] => drop(app.emit("sono://toast", format!("Skipped “{title}”, it can't play right now"))),
                    more => drop(app.emit("sono://toast", format!("Skipped {} songs that can't play right now", more.len()))),
                }
                if offline_skips > 0 {
                    let _ = app.emit("sono://toast", offline_skipped(offline_skips));
                }
                return Ok(());
            }
            Err(e) => {
                eprintln!("sono: couldn't play {title}: {e}");
                // a song that had to come from the web: was it the connection?
                let offline = needs_web && !path.exists() && !crate::connection::check(app);
                if !or_next {
                    return give_up(cant_play(&item, needs_web, offline), offline as usize);
                }
                if offline {
                    offline_skips += 1;
                } else {
                    crate::web::note_cant(&path, true);
                    last_err = cant_play(&item, needs_web, false);
                    let _ = app.emit("sono://toast", if is_live(&item) { last_err.clone() } else { format!("Skipped “{title}”, it can't play right now") });
                }
                at += 1;
            }
        }
    }
    give_up(last_err, offline_skips)
}

const MODE_NOTHING: &str = "Offline mode is on, and these online songs aren't saved on this device. Turn it off in Settings to stream them.";
const OFFLINE_NOTHING: &str = "You're offline, and these online songs aren't saved on this computer yet. Download songs (the arrow next to them) to play them anywhere.";

fn offline_skipped(n: usize) -> String {
    let why = if crate::connection::offline_mode() { "Offline mode is on" } else { "You're offline" };
    if n == 1 {
        format!("{why}, so 1 online song that isn't saved was skipped")
    } else {
        format!("{why}, so {n} online songs that aren't saved were skipped")
    }
}

/// The sound device stopped (unplugged, switched off): open whatever output the system uses
/// now and carry on from the same spot, at the same volume and speed.
fn recover_audio(app: &AppHandle, old: Arc<Engine>) {
    let st = app.state::<AppState>();
    let (pos, volume, speed) = (old.position(), old.volume(), old.speed());
    let ticket = st.starts.latest();
    {
        let mut e = st.engine.lock().unwrap();
        if !e.as_ref().is_some_and(|e| Arc::ptr_eq(e, &old)) {
            return; // already replaced
        }
        *e = None;
    }
    drop(old); // closes the dead stream
    let engine = match st.engine() {
        Ok(e) => e,
        Err(e) => {
            let _ = app.emit("sono://toast", format!("Lost the sound output ({e}). Plug something in and press Play."));
            let _ = app.emit("sono://status", status(&st));
            return;
        }
    };
    engine.set_volume(volume);
    engine.set_speed(speed);
    let item = st.queue.lock().unwrap().current().cloned();
    if let Some(item) = item
        && let Ok(p) = open_long(&engine, &item).unwrap_or_else(|| engine.prepare(&item.path).map_err(|e| e.to_string()))
    {
        st.starts.if_current(ticket, || {
            engine.load(p, true);
            engine.seek_to(pos);
            *st.loaded.lock().unwrap() = Some(item.id.clone());
        });
    }
    let _ = app.emit("sono://toast", format!("Sound moved to {}", engine.device_name));
    let _ = app.emit("sono://status", status(&st));
}

/// `start`, for music that should keep going: when nothing that's left in the queue can play,
/// on to a song that goes with it. The last try is one that's on this device.
pub fn go_on(app: &AppHandle, at: usize) -> Result<(), String> {
    let st = app.state::<AppState>();
    let mut before = st.starts.latest();
    let mut r = start(app, at);
    for here in [false, false, true] {
        // (each start takes one ticket: any more, and another song was picked meanwhile)
        let ticket = before + 1;
        if r.is_ok() || !st.starts.is_current(ticket) || !crate::similar::carries_on(&st.queue.lock().unwrap()) {
            break;
        }
        // still on the way to a song, for the screen and for the phone's own player
        st.starts.if_current(ticket, || st.loading.store(true, Ordering::Relaxed));
        let _ = app.emit("sono://status", status(&st));
        let found = crate::similar::wait_for_one(app, ticket, here);
        if st.starts.if_current(ticket, || settled(&st)).is_none() {
            return Ok(());
        }
        if found {
            let next = st.queue.lock().unwrap().at + 1;
            before = ticket;
            r = start(app, next);
        } else {
            let _ = app.emit("sono://status", status(&st));
        }
    }
    r
}

/// The song ran out: start the next one on a thread of its own, since an online song may
/// have to be fetched first and the visualizer, the progress bar and the session saves
/// mustn't stop meanwhile. If nothing can play, stop instead of trying again ten times a
/// second. `None`: the queue is through, and a similar song is still being looked for.
fn advance(app: &AppHandle, at: Option<usize>) {
    let st = app.state::<AppState>();
    if st.advancing.swap(true, Ordering::SeqCst) {
        return;
    }
    let worker = app.clone();
    let spawned = std::thread::Builder::new().name("sono-advance".into()).spawn(move || {
        let app = worker;
        let st = app.state::<AppState>();
        let at = match at {
            Some(at) => at,
            None => {
                let ticket = st.starts.latest();
                if crate::similar::wait_for_one(&app, ticket, false) && st.starts.is_current(ticket) {
                    st.queue.lock().unwrap().at + 1
                } else {
                    // nothing goes with it: stop at the end (unless another song was picked)
                    st.starts.if_current(ticket, || {
                        if let Some(engine) = st.engine_if_open() {
                            engine.seek_to(0.0);
                            engine.pause();
                        }
                    });
                    st.advancing.store(false, Ordering::SeqCst);
                    let _ = app.emit("sono://status", status(&st));
                    return;
                }
            }
        };
        if let Err(e) = go_on(&app, at) {
            if let Some(engine) = st.engine_if_open()
                && engine.is_finished()
            {
                engine.seek_to(0.0);
                engine.pause();
            }
            let _ = app.emit("sono://toast", e);
            let _ = app.emit("sono://status", status(&st));
        }
        st.advancing.store(false, Ordering::SeqCst);
    });
    if spawned.is_err() {
        st.advancing.store(false, Ordering::SeqCst);
    }
}

/// Play was pressed: resume, or, if the song on screen never got loaded (a restored
/// session whose song couldn't be opened yet, say), start it properly. Returns false when
/// a song is on its way (or was set off just now) instead.
pub fn play_or_start(app: &AppHandle, engine: &Engine) -> bool {
    let st = app.state::<AppState>();
    // the song that was picked is on its way and plays by itself: what's in the player still is
    // the one before it, which was left
    if st.loading.load(Ordering::Relaxed) {
        return false;
    }
    if engine.has_track() {
        // (after a restart nothing has looked ahead yet)
        if !engine.is_playing() {
            crate::web::prefetch_next(app);
            crate::similar::top_up(app);
        }
        return true;
    }
    let at = {
        let q = st.queue.lock().unwrap();
        if q.current().is_none() {
            return true;
        }
        q.at
    };
    st.loading.store(true, Ordering::Relaxed);
    let app = app.clone();
    std::thread::spawn(move || {
        if let Err(e) = pick(&app, at, None) {
            let _ = app.emit("sono://toast", e);
        }
    });
    false
}

// ---------------------------------------------------------------- session

/// What's remembered between launches: the queue and where you were in it.
#[derive(Serialize, Deserialize)]
struct Session {
    queue: Queue,
    position: f64,
}

impl Queue {
    /// Repair a queue read from disk, so a damaged file can't point past the end.
    fn sanitize(&mut self) {
        let n = self.items.len();
        let mut seen = vec![false; n];
        let ok = self.order.len() == n && self.order.iter().all(|&i| i < n && !std::mem::replace(&mut seen[i], true));
        if !ok {
            self.order = (0..n).collect();
        }
        if self.at >= n {
            self.at = 0;
        }
    }
}

/// Write the session file (whole queue + position). Written to a temp file first so a crash
/// mid-write can't leave a broken one behind.
pub fn save_session(st: &AppState) {
    let position = progress(st, st.engine_if_open().as_deref()).0;
    let json = {
        let q = st.queue.lock().unwrap();
        serde_json::to_vec(&serde_json::json!({ "queue": &*q, "position": position }))
    };
    let Ok(json) = json else { return };
    if let Some(dir) = st.session_path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    // (the ticker, quitting and restarting can all save at once: each writes its own file)
    let _ = sono_core::library::write_replace(&st.session_path, &json);
}

/// Put back the last session's queue, with its song loaded (paused) where it was left.
pub fn restore_session(app: &AppHandle) {
    let st = app.state::<AppState>();
    let Some(session) = std::fs::read(&st.session_path).ok().and_then(|b| serde_json::from_slice::<Session>(&b).ok()) else {
        return;
    };
    let mut queue = session.queue;
    queue.sanitize();
    let Some(item) = queue.current().cloned() else { return };
    *st.queue.lock().unwrap() = queue;
    let _ = app.emit("sono://status", status(&st));

    let app = app.clone();
    std::thread::spawn(move || {
        let st = app.state::<AppState>();
        // read first: a song picked while the sound device opens must win
        let ticket = st.starts.latest();
        let Ok(engine) = st.engine() else { return };
        // (nothing goes online by itself: Play does)
        let id = item.id.clone();
        let here = QItem { url: None, ..item };
        let Ok(prepared) = open_long(&engine, &here).unwrap_or_else(|| engine.prepare(&here.path).map_err(|e| e.to_string())) else { return };
        // if a song was picked while this one decoded, that one wins
        let loaded = st.starts.if_current(ticket, || {
            engine.load(prepared, false);
            engine.seek_to(session.position);
            *st.loaded.lock().unwrap() = Some(id);
        });
        if loaded.is_none() {
            return;
        }
        let _ = app.emit("sono://status", status(&st));
        if here.duration < SCAN_UP_TO {
            spawn_scan(&app, here.path);
        }
    });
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
            let mut beats = BeatFinder::default();
            let mut last = Instant::now();
            let mut idle_frames = 0u32;
            let mut saved: Option<(Option<String>, usize, usize, bool, Repeat, bool)> = None;
            let mut saved_at = Instant::now();
            // 30 Hz while there's motion to show (the interface eases between frames, so it still
            // animates at the screen's rate); a relaxed 10 Hz otherwise
            let mut nap = Duration::from_millis(100);
            let mut sent_position = f64::NAN;
            let mut sent_at = Instant::now();
            // the sound device going away (headphones unplugged, Bluetooth gone): playing, but
            // the position hasn't moved for a while and the device reported an error
            let mut still_since: Option<(f64, Instant)> = None;
            let mut reopened_at = Instant::now() - Duration::from_secs(60);
            let mut blender = crate::blend::Blender::default();
            loop {
                std::thread::sleep(nap);
                nap = Duration::from_millis(100);
                let st = app.state::<AppState>();
                let Some(engine) = st.engine_if_open() else { continue };
                let dt = last.elapsed().as_secs_f32();
                last = Instant::now();

                // remember the session: right away when the queue changes or playback pauses/resumes,
                // and every 15 s while playing
                let key = {
                    let q = st.queue.lock().unwrap();
                    (q.current().map(|i| i.id.clone()), q.items.len(), q.at, q.shuffle, q.repeat, engine.is_playing())
                };
                let due = engine.is_playing() && saved_at.elapsed() > Duration::from_secs(15);
                // (not before the restored song has loaded: that would save its place as 0:00)
                if (saved.as_ref() != Some(&key) || due) && key.0.is_some() && engine.has_track() {
                    save_session(&st);
                    saved = Some(key);
                    saved_at = Instant::now();
                }

                crate::sleep::tick(&app, &engine);
                blender.tick(&app, &engine);
                if engine.is_finished()
                    && !st.loading.load(Ordering::Relaxed)
                    && !st.advancing.load(Ordering::SeqCst)
                    && !crate::sleep::song_ended(&app, &engine)
                {
                    let next = st.queue.lock().unwrap().after_end();
                    let one = st.queue.lock().unwrap().repeat == Repeat::One;
                    match next {
                        Some(_) if one => {
                            engine.seek_to(0.0);
                            engine.play();
                        }
                        Some(i) => advance(&app, Some(i)),
                        None if crate::similar::carries_on(&st.queue.lock().unwrap()) => advance(&app, None),
                        None => {
                            engine.seek_to(0.0);
                            engine.pause();
                            let _ = app.emit("sono://status", status(&st));
                        }
                    }
                }

                let playing = engine.is_playing();
                if playing {
                    let pos = engine.position();
                    match still_since {
                        Some((p, since)) if p == pos => {
                            if since.elapsed() > Duration::from_millis(1500)
                                && reopened_at.elapsed() > Duration::from_secs(5)
                                && engine.error().is_some()
                            {
                                reopened_at = Instant::now();
                                still_since = None;
                                let (app, old) = (app.clone(), engine.clone());
                                std::thread::spawn(move || recover_audio(&app, old));
                            }
                        }
                        _ => still_since = Some((pos, Instant::now())),
                    }
                } else {
                    still_since = None;
                }
                // Max animations: one small message a beat, never one a frame
                if playing && st.beats.load(Ordering::Relaxed) {
                    nap = Duration::from_millis(33);
                    if let Some(hard) = beats.look(&engine.window(beat::WINDOW), engine.sample_rate, dt, engine.volume()) {
                        let _ = app.emit("sono://beat", hard);
                    }
                }

                // keep animating briefly after pausing so the bars can fall
                idle_frames = if playing { 0 } else { idle_frames.saturating_add(1) };
                let falling = idle_frames <= 45;
                let visuals = st.visuals.load(Ordering::Relaxed);
                let position = progress(&st, Some(&engine)).0;
                let q8 = |v: &[f32]| v.iter().map(|x| (x.clamp(0.0, 1.0) * 255.0) as u8).collect::<Vec<u8>>();

                if visuals == VISUALS_FULL && (playing || falling) {
                    nap = Duration::from_millis(33);
                    if mapper.as_ref().is_none_or(|m| m.sample_rate != engine.sample_rate) {
                        mapper = Some(BandMapper::new(4096, engine.sample_rate, 35.0, 16000.0, BANDS));
                    }
                    let target = if playing { mapper.as_mut().unwrap().magnitudes(&engine.window(4096), -70.0) } else { vec![0.0; BANDS] };
                    smoother.update(&target, dt);
                    let _ = app.emit("sono://frame", Frame { bands: q8(&smoother.values), peaks: q8(&smoother.peaks), position, playing });
                    sent_position = position;
                    sent_at = Instant::now();
                } else if visuals != VISUALS_OFF {
                    // nothing to animate: only tell the interface when the position moves (it's
                    // playing, or someone seeked), at most ~10 times a second
                    if playing {
                        nap = Duration::from_millis(33);
                    }
                    if position != sent_position && sent_at.elapsed() >= Duration::from_millis(95) {
                        let (bands, peaks) = if visuals == VISUALS_FULL { (q8(&smoother.values), q8(&smoother.peaks)) } else { (Vec::new(), Vec::new()) };
                        let _ = app.emit("sono://frame", Frame { bands, peaks, position, playing });
                        sent_position = position;
                        sent_at = Instant::now();
                    }
                }
            }
        })
        .expect("ticker thread");
}

#[cfg(test)]
mod tests {
    use super::*;

    fn queue(n: usize) -> Queue {
        let items = (0..n)
            .map(|i| QItem {
                id: i.to_string(),
                path: PathBuf::from(format!("{i}.mp3")),
                title: format!("song {i}"),
                artist: String::new(),
                album: String::new(),
                album_id: String::new(),
                duration: 60.0,
                url: None,
                art: None,
                song: None,
            })
            .collect();
        let mut q = Queue { items, ..Queue::default() };
        q.reorder();
        q
    }

    #[test]
    fn deleted_songs_leave_the_queue() {
        let gone = |n: &[usize]| n.iter().map(|i| PathBuf::from(format!("{i}.mp3"))).collect::<HashSet<_>>();
        let order = |q: &Queue| q.order.iter().map(|&i| q.items[i].id.clone()).collect::<Vec<_>>().join("");
        let mut q = queue(5);
        q.order = vec![4, 2, 0, 1, 3]; // shuffled
        q.at = 2;
        assert!(q.leave_files(&gone(&[2, 3])));
        assert_eq!((order(&q).as_str(), q.current().unwrap().id.as_str()), ("401", "0"), "the one playing plays on");
        assert!(q.leave_files(&gone(&[0])));
        assert_eq!(q.current().unwrap().id, "1", "it was deleted: on to the next");
        assert!(!q.leave_files(&gone(&[1])), "that was the last one");
        assert_eq!((order(&q).as_str(), q.at), ("4", 0));
        assert!(!q.leave_files(&gone(&[4])) && q.current().is_none());

        let mut q = queue(2);
        (q.at, q.repeat) = (1, Repeat::All);
        assert!(q.leave_files(&gone(&[1])), "round to the first");
        assert_eq!(q.current().unwrap().id, "0");
    }

    #[test]
    fn a_song_that_cant_be_reached_changes_nothing() {
        let st = AppState::new(std::env::temp_dir().join(format!("sono-back-{}", std::process::id())));
        let mut before = queue(3);
        before.at = 1;
        *st.loaded.lock().unwrap() = Some("1".into());
        // another song was picked from a search, and couldn't be had
        let other = QItem { id: "B".into(), title: "B".into(), ..queue(1).items.remove(0) };
        let picked = Queue { items: vec![other], order: vec![0], ..Queue::default() };
        *st.queue.lock().unwrap() = picked.clone();
        st.loading.store(true, Ordering::Relaxed);
        assert!(back_to(&st, Some(before.clone()), 0), "the song before is still in the player");
        let s = status(&st);
        assert_eq!((s.track.unwrap().id.as_str(), s.loading, s.up_next.len()), ("1", false, 1));
        // the same inside one queue
        st.queue.lock().unwrap().at = 2;
        assert!(back_to(&st, None, 1));
        assert_eq!(status(&st).track.unwrap().id, "1");
        // the one before hadn't opened yet: what's in the player is neither of them
        *st.loaded.lock().unwrap() = Some("older".into());
        *st.queue.lock().unwrap() = picked;
        assert!(!back_to(&st, Some(before), 0));
    }

    #[test]
    fn why_a_song_cant_play_is_said_by_name() {
        let item = |url: Option<&str>| QItem { title: "Hurt".into(), url: url.map(String::from), ..queue(1).items.remove(0) };
        assert_eq!(cant_play(&item(Some("https://x/1")), true, false), "Couldn't reach “Hurt” right now. Try again in a bit.");
        assert_eq!(cant_play(&item(Some("deezer-preview:1")), true, false), "Sono couldn't find “Hurt” anywhere it can play from.");
        assert!(cant_play(&item(Some("https://x/1")), true, true).contains("“Hurt” isn't saved"));
        assert!(cant_play(&item(None), false, false).contains("gone or damaged"));
    }

    #[test]
    fn a_picked_song_shows_while_it_is_looked_up() {
        let dir = std::env::temp_dir().join(format!("sono-coming-{}", std::process::id()));
        let st = AppState::new(dir);
        *st.queue.lock().unwrap() = queue(3);
        assert_eq!(status(&st).track.unwrap().id, "0");
        // "B" was picked, with "C" after it
        let song = |id: &str| QItem { id: id.into(), title: id.into(), duration: 200.0, ..queue(1).items.remove(0) };
        *st.coming.lock().unwrap() = Some(vec![song("B"), song("C")]);
        st.loading.store(true, Ordering::Relaxed);
        let s = status(&st);
        assert_eq!((s.track.unwrap().id.as_str(), s.position, s.duration, s.loading), ("B", 0.0, 200.0, true));
        assert_eq!(s.up_next.iter().map(|i| i.id.as_str()).collect::<Vec<_>>(), ["C"]);
        let n = now(&st);
        assert_eq!(n.track.unwrap().id, "B", "the phone's player shows it too");
        assert!(n.playing, "and doesn't blink to paused");
        // nothing could play for it: back to the song before
        settled(&st);
        let s = status(&st);
        assert_eq!((s.track.unwrap().id.as_str(), s.loading), ("0", false));
        assert_eq!(s.up_next.len(), 2);
    }

    #[test]
    fn a_file_plays_before_all_of_it_is_decoded() {
        // (needs somewhere to play to; machines that only build have none)
        let Ok(engine) = Engine::new(None) else { return };
        let dir = std::env::temp_dir().join(format!("sono-quick-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("long.wav");
        let secs = 240;
        let one: Vec<f32> = (0..44100 * 2).map(|i| (i as f32 * 0.03).sin() * 0.3).collect();
        sono_core::audio::write_wav(&file, &Audio::new(44100, 2, one.repeat(secs)), 16).unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        let quick = open_quick(&engine, &file, secs as f64, move || tx.send(()).unwrap()).unwrap();
        assert!((quick.duration() - secs as f64).abs() < 0.1);
        rx.recv_timeout(Duration::from_secs(60)).expect("the rest follows");
        assert!((quick.duration() - engine.prepare(&file).unwrap().duration()).abs() < 0.01, "all of it is there in the end");
        // not a song at all
        let bad = dir.join("bad.mp3");
        std::fs::write(&bad, b"nothing to hear").unwrap();
        assert!(open_quick(&engine, &bad, 10.0, || {}).is_err());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn previous_is_the_song_before() {
        let mut q = queue(3);
        q.at = 2;
        assert_eq!(q.prev_index(), Some(1));
        q.at = 0;
        assert_eq!(q.prev_index(), None);
        q.repeat = Repeat::All;
        assert_eq!(q.prev_index(), Some(2));
        q = queue(1);
        q.repeat = Repeat::All;
        assert_eq!(q.prev_index(), None);
        assert_eq!(Queue::default().prev_index(), None);
    }

    #[test]
    fn only_the_newest_pick_gets_to_play() {
        let starts = Starts::default();
        let first = starts.begin();
        assert_eq!(starts.if_current(first, || "first"), Some("first"));
        let second = starts.begin();
        // the first pick finished opening after the second was made: it mustn't load
        assert_eq!(starts.if_current(first, || "first"), None);
        assert_eq!(starts.if_current(second, || "second"), Some("second"));
        assert_eq!(starts.latest(), second);
    }

    #[test]
    fn an_older_pick_never_loads_over_a_newer_one() {
        // many picks racing, each "loading" its own song as soon as it's done opening: the
        // song left in the player must always be the last one picked
        for _ in 0..200 {
            let starts = Arc::new(Starts::default());
            let player = Arc::new(Mutex::new(0u64));
            let handles: Vec<_> = (0..8)
                .map(|_| {
                    let (starts, player) = (starts.clone(), player.clone());
                    std::thread::spawn(move || {
                        let me = starts.begin();
                        std::thread::yield_now();
                        starts.if_current(me, || *player.lock().unwrap() = me);
                    })
                })
                .collect();
            for h in handles {
                h.join().unwrap();
            }
            // whoever's ticket is newest got there (nobody overwrote it afterwards)
            assert_eq!(*player.lock().unwrap(), starts.latest());
        }
    }

    #[test]
    fn damaged_session_queues_are_repaired() {
        let mut q = queue(3);
        q.order = vec![0, 0, 9];
        q.at = 7;
        q.sanitize();
        assert_eq!(q.order, vec![0, 1, 2]);
        assert_eq!(q.at, 0);

        let mut q = queue(3);
        q.order = vec![2, 0, 1];
        q.at = 1;
        q.sanitize();
        assert_eq!(q.order, vec![2, 0, 1], "a good shuffled order is kept");
        assert_eq!(q.at, 1);
    }

    #[test]
    fn sessions_round_trip_through_json() {
        let mut q = queue(4);
        q.shuffle = true;
        q.repeat = Repeat::All;
        q.at = 2;
        let json = serde_json::json!({ "queue": &q, "position": 42.5 }).to_string();
        let back: Session = serde_json::from_str(&json).unwrap();
        assert_eq!(back.queue.items.len(), 4);
        assert_eq!(back.queue.at, 2);
        assert!(back.queue.shuffle);
        assert_eq!(back.queue.repeat, Repeat::All);
        assert_eq!(back.position, 42.5);
        // files from an older Sono with missing fields still load
        let old: Session = serde_json::from_str(r#"{"queue":{"items":[]},"position":0}"#).unwrap();
        assert!(old.queue.items.is_empty());
    }

    fn ids(q: &Queue) -> Vec<String> {
        q.order.iter().map(|&i| q.items[i].id.clone()).collect()
    }

    fn extra(names: &[&str]) -> Vec<QItem> {
        names
            .iter()
            .map(|n| QItem {
                id: n.to_string(),
                path: PathBuf::from(format!("{n}.mp3")),
                title: n.to_string(),
                artist: String::new(),
                album: String::new(),
                album_id: String::new(),
                duration: 1.0,
                url: None,
                art: None,
                song: None,
            })
            .collect()
    }

    #[test]
    fn play_next_and_add_to_queue() {
        let mut q = queue(3);
        q.at = 1;
        q.add(extra(&["a", "b"]), true);
        assert_eq!(ids(&q), ["0", "1", "a", "b", "2"]);
        q.add(extra(&["z"]), false);
        assert_eq!(ids(&q), ["0", "1", "a", "b", "2", "z"]);
        assert_eq!(q.current().unwrap().id, "1", "the playing song doesn't change");

        let mut empty = queue(0);
        empty.add(extra(&["x", "y"]), true);
        assert_eq!(ids(&empty), ["x", "y"]);
        assert_eq!(empty.at, 0);
    }

    #[test]
    fn a_song_that_cant_play_offline_makes_way_for_one_that_can() {
        let here = |ids: &[&str]| ids.iter().map(|s| s.to_string()).collect::<HashSet<_>>();
        let mut q = queue(5);
        q.at = 1;
        q.skip_to_one_of(&here(&["0", "3", "4"]));
        assert_eq!(q.current().unwrap().id, "3");
        assert_eq!(ids(&q), ["0", "1", "2", "3", "4"], "nothing leaves the queue");

        q.skip_to_one_of(&here(&["0"]));
        assert!(q.current().is_none(), "only songs further on count");
        assert!(q.items.is_empty() && q.at == 0);
        q.skip_to_one_of(&here(&[]));
        assert!(q.current().is_none());
    }

    #[test]
    fn removing_keeps_the_rest_straight() {
        let mut q = queue(5);
        q.at = 2;
        assert!(!q.remove(2), "can't remove the playing song");
        assert!(!q.remove(9));
        assert!(q.remove(3));
        assert_eq!(ids(&q), ["0", "1", "2", "4"]);
        assert!(q.remove(0));
        assert_eq!(ids(&q), ["1", "2", "4"]);
        assert_eq!(q.current().unwrap().id, "2");

        // works on a shuffled order too
        let mut q = queue(6);
        q.order = vec![4, 1, 5, 0, 3, 2];
        q.at = 1;
        assert!(q.remove(2));
        assert_eq!(ids(&q), ["4", "1", "0", "3", "2"]);
        let mut seen = q.order.clone();
        seen.sort();
        assert_eq!(seen, (0..5).collect::<Vec<_>>());
    }

    #[test]
    fn clearing_up_next_keeps_whats_played() {
        let mut q = queue(5);
        q.order = vec![3, 1, 4, 0, 2];
        q.at = 2;
        q.clear_upcoming();
        assert_eq!(ids(&q), ["3", "1", "4"]);
        assert_eq!(q.current().unwrap().id, "4");
        assert_eq!(q.next_index(), None);
    }

    #[test]
    fn many_songs_leave_or_move_up_together() {
        let pick = |v: &[(usize, &str)]| v.iter().map(|(p, id)| (*p, id.to_string())).collect::<Vec<_>>();
        let mut q = queue(6);
        q.at = 1;
        // (the playing song, one already played, and one that isn't there any more stay out of it)
        q.play_next(&pick(&[(5, "5"), (3, "3"), (1, "1"), (0, "0"), (4, "9")]));
        assert_eq!(ids(&q), ["0", "1", "3", "5", "2", "4"]);
        assert_eq!(q.current().unwrap().id, "1");
        q.remove_many(&pick(&[(2, "3"), (5, "4"), (1, "1"), (9, "9")]));
        assert_eq!(ids(&q), ["0", "1", "5", "2"]);
        assert_eq!(q.current().unwrap().id, "1");
    }

    #[test]
    fn empty_queue_goes_nowhere() {
        let mut q = queue(0);
        assert_eq!(q.current().map(|i| i.id.clone()), None);
        for r in [Repeat::Off, Repeat::All, Repeat::One] {
            q.repeat = r;
            assert_eq!(q.next_index(), None);
            assert_eq!(q.after_end(), None);
        }
    }

    #[test]
    fn next_walks_then_stops_or_wraps() {
        let mut q = queue(3);
        assert_eq!(q.next_index(), Some(1));
        q.at = 2;
        assert_eq!(q.next_index(), None, "repeat off stops at the end");
        q.repeat = Repeat::All;
        assert_eq!(q.next_index(), Some(0));
        q.repeat = Repeat::One;
        assert_eq!(q.next_index(), Some(0), "the Next button still moves on with repeat one");
    }

    #[test]
    fn track_end_respects_repeat() {
        let mut q = queue(3);
        q.at = 1;
        assert_eq!(q.after_end(), Some(2));
        q.repeat = Repeat::One;
        assert_eq!(q.after_end(), Some(1));
        q.at = 2;
        q.repeat = Repeat::Off;
        assert_eq!(q.after_end(), None);
        q.repeat = Repeat::All;
        assert_eq!(q.after_end(), Some(0));
    }

    #[test]
    fn shuffle_keeps_everything_and_the_current_song() {
        let mut q = queue(50);
        q.at = 17;
        let playing = q.current().unwrap().id.clone();
        q.shuffle = true;
        q.reorder();
        assert_eq!(q.at, 0, "the playing song moves to the front");
        assert_eq!(q.current().unwrap().id, playing);
        let mut seen = q.order.clone();
        seen.sort();
        assert_eq!(seen, (0..50).collect::<Vec<_>>(), "nothing lost or doubled");
        assert_ne!(q.order, (0..50).collect::<Vec<_>>(), "actually shuffled");

        q.shuffle = false;
        q.reorder();
        assert_eq!(q.order, (0..50).collect::<Vec<_>>());
        assert_eq!(q.current().unwrap().id, playing, "unshuffling keeps the song too");
    }
}

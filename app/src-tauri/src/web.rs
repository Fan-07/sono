//! The public library and playlists: searching free online music, playing it, saving it
//! for offline, and playlists that mix your own files with online songs.
//!
//! Online songs play from a cache: the first time one plays it's downloaded into the cache
//! folder, then it plays like any file. The next song in the queue is fetched ahead of time.
//! "Download" keeps a song for good, in Music/Sono, and adds it to the library.
//!
//! Playlists can be downloaded too, whole: every online song in them is kept in full in a
//! folder of Sono's own ("offline"), so the playlist plays with no internet, screen locked
//! or not. Songs whose artist only allows streaming are kept there as well, inside the app
//! only (like the libraries' own apps do), never as a file to take away. New songs added
//! to a downloaded playlist are fetched too, and removing the download frees the room.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use base64::Engine as _;
use serde::{Deserialize, Serialize};
use sono_core::genres::{self, Shelf};
use sono_core::library;
use sono_core::online::{self, Found, Keys, Sources, WebTrack};
use sono_core::search::{self, ArtistHit, Query, Taste};
use tauri::{AppHandle, Emitter, Manager, State};

use crate::commands::{Fail, blocking, fail};
use crate::state::{AppState, QItem, Status};

type Res<T> = Result<T, Fail>;

/// A song in a playlist: one of your files, an online song, or (for imported playlists)
/// a song that wasn't found on any free library yet.
#[derive(Clone, Debug, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct PItem {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub duration: f64,
    /// A file on this computer.
    pub local: Option<PathBuf>,
    /// An online song: a free full copy, or the catalog's 30-second preview.
    pub web: Option<WebTrack>,
    /// For imported songs: how sure Sono is that `web` (or `local`) is the song the
    /// playlist named, 0 to 1.
    pub sure: Option<f64>,
    /// The song wasn't found, but this other release of it (a different length) was: Sono asks
    /// whether to use it instead.
    pub maybe: Option<WebTrack>,
    /// "No" was the answer: it isn't asked again.
    pub declined: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Playlist {
    pub id: String,
    pub name: String,
    /// An emoji, shown when there's no picture.
    pub icon: String,
    /// A `data:` image.
    pub picture: Option<String>,
    /// Pictures it had before, the latest first, to go back to.
    pub pictures: Vec<String>,
    pub description: String,
    pub items: Vec<PItem>,
    /// Where it was imported from, if it was.
    pub source: Option<String>,
    /// Something to know about the import (like only the first 100 songs being shared).
    pub note: Option<String>,
    /// How many songs were left out because they were in there already.
    pub repeats: usize,
    pub created: u64,
    /// Downloaded: every online song in it is kept for offline (see the top of this file).
    pub offline: bool,
}

pub struct WebState {
    keys: Mutex<Keys>,
    keys_path: PathBuf,
    playlists: Mutex<Vec<Playlist>>,
    playlists_path: PathBuf,
    cache_dir: PathBuf,
    music_dir: PathBuf,
    /// Songs kept for offline by downloading a playlist (or "Save for offline" on a song).
    offline_dir: PathBuf,
    /// Songs saved for offline one at a time, by id: removing a playlist's download leaves them.
    kept: Mutex<Vec<String>>,
    kept_path: PathBuf,
    /// Songs deleted on purpose: a downloaded playlist that has one doesn't fetch it again,
    /// until it's asked for.
    let_go: Mutex<Vec<Gone>>,
    let_go_path: PathBuf,
    /// Playlists being downloaded right now, by id.
    jobs: Mutex<HashSet<String>>,
    /// Songs already on this device, whatever they were called where they came from: your
    /// library, and what's kept for offline. By `recording_key`. See `twin`.
    here: Mutex<HashMap<String, Vec<Here>>>,
    /// Songs being saved right now, by `recording_key` (see `Claim`).
    saving: Mutex<HashSet<String>>,
    saved_one: Condvar,
    /// Cover art fetched this session, by album id.
    art: Mutex<HashMap<String, String>>,
    /// Pictures that couldn't be had, by album id, and when: asked for again after a while.
    no_art: Mutex<HashMap<String, std::time::Instant>>,
    /// Where the art is for songs that searches turned up, by song id.
    seen_art: Mutex<HashMap<String, String>>,
    /// What those songs are (title, artist, album), to look for a picture when they have none.
    seen_names: Mutex<HashMap<String, (String, String, String)>>,
    /// The newest search asked for: older ones still running stop reporting.
    search_seq: AtomicU64,
    /// What recent searches found.
    search_cache: Mutex<search::Cache>,
    /// Full free copies found for catalog previews, by the preview's id (None: looked, and
    /// no library has it). The found ones are kept on disk.
    full_copies: Mutex<HashMap<String, Option<WebTrack>>>,
    full_copies_path: PathBuf,
    /// The songs of the genres picked, by genre. Kept on disk, and asked for again after a week.
    shelves: Mutex<HashMap<&'static str, Arc<Shelf>>>,
    /// When each genre was last asked for (or is being), so a failure isn't tried all the time.
    shelf_asked: Mutex<HashMap<&'static str, std::time::Instant>>,
    shelves_dir: PathBuf,
}

/// Online songs played recently stay in the cache up to this size.
const CACHE_LIMIT: u64 = if cfg!(any(target_os = "android", target_os = "ios")) {
    300 * 1024 * 1024 // phones have less room to spare
} else {
    1024 * 1024 * 1024
};

impl WebState {
    pub fn new(data_dir: &Path, music_dir: PathBuf) -> WebState {
        let keys_path = data_dir.join("sources.json");
        let playlists_path = data_dir.join("playlists.json");
        let read = |p: &Path| std::fs::read(p).ok();
        let keys: Keys = read(&keys_path).and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        sono_core::tidal::set_custom_url(keys.tidal_url.as_deref());
        let st = WebState {
            keys: Mutex::new(keys),
            keys_path,
            playlists: Mutex::new(read(&playlists_path).and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()),
            playlists_path,
            cache_dir: data_dir.join("stream-cache"),
            music_dir,
            offline_dir: data_dir.join("offline"),
            kept: Mutex::new(read(&data_dir.join("offline").join("kept.json")).and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()),
            kept_path: data_dir.join("offline").join("kept.json"),
            let_go: Mutex::new(read(&data_dir.join("offline").join("deleted.json")).and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()),
            let_go_path: data_dir.join("offline").join("deleted.json"),
            jobs: Mutex::new(HashSet::new()),
            here: Mutex::new(HashMap::new()),
            saving: Mutex::new(HashSet::new()),
            saved_one: Condvar::new(),
            art: Mutex::new(HashMap::new()),
            no_art: Mutex::new(HashMap::new()),
            seen_art: Mutex::new(HashMap::new()),
            seen_names: Mutex::new(HashMap::new()),
            search_seq: AtomicU64::new(0),
            search_cache: Mutex::new(search::Cache::default()),
            full_copies: Mutex::new(
                read(&data_dir.join("full-copies.json"))
                    .and_then(|b| serde_json::from_slice::<HashMap<String, WebTrack>>(&b).ok())
                    .unwrap_or_default()
                    .into_iter()
                    .map(|(k, v)| (k, Some(v)))
                    .collect(),
            ),
            full_copies_path: data_dir.join("full-copies.json"),
            shelves: Mutex::new(HashMap::new()),
            shelf_asked: Mutex::new(HashMap::new()),
            shelves_dir: data_dir.join("stream-cache").join("genres"),
        };
        let dir = st.cache_dir.clone();
        std::thread::spawn(move || trim_cache(&dir, CACHE_LIMIT));
        st
    }

    /// The full free copy found for a preview, if one was.
    fn full_copy(&self, t: &WebTrack) -> Option<WebTrack> {
        if !t.preview {
            return None;
        }
        self.full_copies.lock().unwrap().get(&t.id).cloned().flatten()
    }

    fn remember_full_copy(&self, preview_id: &str, full: Option<WebTrack>) {
        let mut all = self.full_copies.lock().unwrap();
        let found = full.is_some();
        all.insert(preview_id.to_string(), full);
        if found {
            let keep: HashMap<&String, &WebTrack> = all.iter().filter_map(|(k, v)| v.as_ref().map(|v| (k, v))).collect();
            if let Ok(bytes) = serde_json::to_vec(&keep) {
                let _ = write_atomic(&self.full_copies_path, &bytes);
            }
        }
    }

    pub fn playlists_snapshot(&self) -> Vec<Playlist> {
        self.playlists.lock().unwrap().clone()
    }

    pub fn keys_snapshot(&self) -> Keys {
        self.keys.lock().unwrap().clone()
    }

    /// Cancel any in-flight searches immediately (called when offline mode turns on).
    pub fn abort_online_work(&self) {
        self.search_seq.fetch_add(1_000_000, Ordering::SeqCst);
    }

    /// Add playlists from another device: new ones are added, ones already here (same
    /// id) gain the songs they're missing. Returns how many playlists were new.
    pub fn merge_playlists(&self, incoming: Vec<Playlist>, app: &AppHandle) -> Res<usize> {
        let lib: Vec<(String, String, PathBuf)> = {
            let st = app.state::<AppState>();
            let lib = st.library.lock().unwrap();
            lib.tracks.iter().map(|t| (online::norm(&t.title), online::norm(&sono_core::catalog::primary_artist(&t.artist)), t.path.clone())).collect()
        };
        let mut new = 0;
        {
            let mut all = self.playlists.lock().unwrap();
            for mut p in incoming {
                crate::transfer::reattach_local(&mut p.items, &lib);
                match all.iter_mut().find(|x| x.id == p.id) {
                    Some(here) => {
                        for it in p.items {
                            let key = search::same_song_key(&it.title, &it.artist);
                            if !here.items.iter().any(|h| search::same_song_key(&h.title, &h.artist) == key) {
                                here.items.push(it);
                            }
                        }
                    }
                    None => {
                        if p.id.is_empty() {
                            p.id = new_id();
                        }
                        all.push(p);
                        new += 1;
                    }
                }
            }
        }
        self.save_playlists()?;
        Ok(new)
    }

    /// Keys from another device fill in ones this one doesn't have.
    pub fn merge_keys(&self, other: Keys) -> Res<()> {
        let changed = {
            let mut k = self.keys.lock().unwrap();
            let fill = k.jamendo.as_deref().is_none_or(|j| j.trim().is_empty()) && other.jamendo.as_deref().is_some_and(|j| !j.trim().is_empty());
            if fill {
                k.jamendo = other.jamendo;
            }
            fill
        };
        if changed {
            let k = self.keys.lock().unwrap().clone();
            write_atomic(&self.keys_path, &serde_json::to_vec_pretty(&k).map_err(|e| fail(e.to_string()))?).map_err(|e| fail(e.to_string()))?;
        }
        Ok(())
    }

    fn save_playlists(&self) -> Res<()> {
        let json = serde_json::to_vec(&*self.playlists.lock().unwrap()).map_err(|e| fail(e.to_string()))?;
        write_atomic(&self.playlists_path, &json).map_err(|e| fail(format!("couldn't save playlists: {e}")))
    }
}

pub fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d)?;
    }
    library::write_replace(path, bytes)
}

/// Delete the oldest cached songs until the cache fits in `limit` bytes.
fn trim_cache(dir: &Path, limit: u64) {
    let mut files: Vec<(std::time::SystemTime, u64, PathBuf)> = walkdir(dir)
        .into_iter()
        .filter_map(|p| {
            let m = std::fs::metadata(&p).ok()?;
            Some((m.modified().ok()?, m.len(), p))
        })
        .collect();
    let mut total: u64 = files.iter().map(|f| f.1).sum();
    files.sort();
    for (_, len, p) in files {
        if total <= limit {
            break;
        }
        if std::fs::remove_file(&p).is_ok() {
            total -= len;
            if let Some(parent) = p.parent() {
                let _ = std::fs::remove_dir(parent);
            }
        }
    }
}

fn walkdir(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Ok(rd) = std::fs::read_dir(dir) {
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                out.extend(walkdir(&p));
            } else {
                out.push(p);
            }
        }
    }
    out
}

/// Where an online song lives in the cache: a folder per song, the file named after it so
/// any message that names the file reads well.
fn cache_path(st: &WebState, t: &WebTrack) -> PathBuf {
    st.cache_dir.join(library::id_of(&t.id)).join(online::file_name_for(t))
}

/// Where a downloaded copy of an online song is kept: Music/Sono/Artist/Album/Title, like a
/// tidy music collection (songs with no album go in "Singles").
fn saved_path(st: &WebState, t: &WebTrack) -> PathBuf {
    organized_path(&st.music_dir, t)
}

fn organized_path(music: &Path, t: &WebTrack) -> PathBuf {
    let name = online::file_name_for(t);
    let ext = Path::new(&name).extension().and_then(|e| e.to_str()).unwrap_or("mp3").to_string();
    let artist = sono_core::catalog::primary_artist(&t.artist);
    music
        .join(safe_name(&artist, "Unknown artist"))
        .join(safe_name(&t.album, "Singles"))
        .join(format!("{}.{ext}", safe_name(&t.title, "Untitled")))
}

/// A file or folder name made from a song's details: no characters any system refuses,
/// not too long, never empty.
fn safe_name(s: &str, empty: &str) -> String {
    let clean: String = s.chars().map(|c| if "/\\:*?\"<>|".contains(c) || c.is_control() { '_' } else { c }).take(100).collect();
    let clean = clean.trim().trim_matches('.').trim();
    if clean.is_empty() { empty.to_string() } else { clean.to_string() }
}

/// Where a song kept for offline lives: a folder per song, like the cache.
fn offline_path(st: &WebState, t: &WebTrack) -> PathBuf {
    st.offline_dir.join(library::id_of(&t.id)).join(online::file_name_for(t))
}

/// Your own copy of an online song, if there is one: downloaded to Music/Sono, kept for
/// offline, or the same song from somewhere else.
fn local_copy(st: &WebState, t: &WebTrack) -> Option<PathBuf> {
    // (downloads from before 1.4.11 sit loose in Music/Sono)
    [saved_path(st, t), st.music_dir.join(online::file_name_for(t)), offline_path(st, t)].into_iter().find(|p| p.is_file()).or_else(|| twin(st, t))
}

/// A song on this device.
#[derive(Clone, Debug, PartialEq)]
struct Here {
    artist: String,
    duration: f64,
    path: PathBuf,
}

/// A song that was deleted, whichever id or file it had.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
struct Gone {
    title: String,
    artist: String,
    duration: f64,
}

impl Gone {
    fn is(&self, title: &str, artist: &str, duration: f64) -> bool {
        use sono_core::catalog::{recording_key, same_recording};
        recording_key(&self.title) == recording_key(title) && same_recording((&self.artist, self.duration), (artist, duration))
    }
}

/// Whether this song was deleted on purpose (and hasn't been asked for since).
fn was_let_go(web: &WebState, t: &WebTrack) -> bool {
    web.let_go.lock().unwrap().iter().any(|g| g.is(&t.title, &t.artist, t.duration))
}

fn let_go(web: &WebState, songs: &[Gone]) {
    let mut all = web.let_go.lock().unwrap();
    for g in songs {
        if !all.iter().any(|x| x.is(&g.title, &g.artist, g.duration)) {
            all.push(g.clone());
        }
    }
    save_let_go(web, &all);
}

/// These are being downloaded by hand: they're wanted again.
fn want_again(web: &WebState, songs: &[WebTrack]) {
    let mut all = web.let_go.lock().unwrap();
    let n = all.len();
    all.retain(|g| !songs.iter().any(|t| g.is(&t.title, &t.artist, t.duration)));
    if all.len() != n {
        save_let_go(web, &all);
    }
}

fn save_let_go(web: &WebState, all: &[Gone]) {
    if let Some(dir) = web.let_go_path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Ok(json) = serde_json::to_vec(all) {
        let _ = write_atomic(&web.let_go_path, &json);
    }
}

/// The file of this same recording that's already on this device under another name: from
/// another album (a single and its album), another source, or your own music. Two playlists
/// with the same song share one file through this.
fn twin(web: &WebState, t: &WebTrack) -> Option<PathBuf> {
    let here = web.here.lock().unwrap();
    let same = here.get(&sono_core::catalog::recording_key(&t.title))?;
    same.iter().find(|h| sono_core::catalog::same_recording((&h.artist, h.duration), (&t.artist, t.duration)) && h.path.is_file()).map(|h| h.path.clone())
}

fn add_here(here: &mut HashMap<String, Vec<Here>>, title: &str, h: Here) {
    let key = sono_core::catalog::recording_key(title);
    let all = here.entry(key.clone()).or_default();
    if !key.is_empty() && !all.iter().any(|x| x.path == h.path) {
        all.push(h);
    }
}

/// Look again at which songs are on this device. For after the library has changed.
pub fn note_library(app: &AppHandle) {
    let (st, web) = (app.state::<AppState>(), app.state::<WebState>());
    // the songs kept inside Sono aren't in the library
    let songs: Vec<WebTrack> = web.playlists_snapshot().iter().flat_map(web_songs).collect();
    let kept: Vec<WebTrack> = songs.iter().map(|t| as_full(&web, t)).filter(|t| offline_path(&web, t).is_file()).collect();
    // (this lock first and the library's inside it: never the other way round)
    let mut here = web.here.lock().unwrap();
    for all in here.values_mut() {
        all.retain(|h| h.path.starts_with(&web.offline_dir));
    }
    for t in &kept {
        add_here(&mut here, &t.title, Here { artist: t.artist.clone(), duration: t.duration, path: offline_path(&web, t) });
    }
    for t in &st.library.lock().unwrap().tracks {
        add_here(&mut here, &t.title, Here { artist: t.artist.clone(), duration: t.duration, path: t.path.clone() });
    }
    here.retain(|_, all| !all.is_empty());
}

/// Held while a song is being saved. Anything else that wants to save the same song (another
/// playlist downloading at the same time) waits, and then finds it's there already.
struct Claim<'a>(&'a WebState, String);

impl<'a> Claim<'a> {
    fn on(web: &'a WebState, t: &WebTrack) -> Claim<'a> {
        let key = sono_core::catalog::recording_key(&t.title);
        let mut saving = web.saved_one.wait_while(web.saving.lock().unwrap(), |s| s.contains(&key)).unwrap();
        saving.insert(key.clone());
        Claim(web, key)
    }
}

impl Drop for Claim<'_> {
    fn drop(&mut self) {
        self.0.saving.lock().unwrap_or_else(|e| e.into_inner()).remove(&self.1);
        self.0.saved_one.notify_all();
    }
}

/// A queue entry for an online song. A song you downloaded plays from your copy, so it
/// plays offline from playlists and Discover too, not just from the library.
pub fn web_qitem(st: &WebState, t: &WebTrack) -> QItem {
    let (path, url) = match local_copy(st, t) {
        Some(p) => (p, None),
        None => (cache_path(st, t), Some(t.stream.clone())),
    };
    QItem {
        id: t.id.clone(),
        path,
        title: t.title.clone(),
        artist: t.artist.clone(),
        album: if t.album.is_empty() { source_name(&t.source).to_string() } else { t.album.clone() },
        album_id: format!("web:{}", t.id),
        // a preview is only its first 30 seconds
        duration: if t.preview { t.duration.min(30.0) } else { t.duration },
        url,
        art: t.art.clone(),
        song: Some(Box::new(t.clone())),
    }
}

/// Whether a library song (its title and artist through `online::norm`) is the song named
/// `title` by `artist` (normalised the same way).
fn same_song(lt: &str, la: &str, title: &str, artist: &str) -> bool {
    !title.is_empty() && lt == title && (artist.is_empty() || la == artist || la.contains(artist) || artist.contains(la))
}

/// Your own file of an online song, when it's one Sono can only preview: the library song
/// with its title and artist, about as long.
fn own_copy<'a>(tracks: &'a [library::Track], t: &WebTrack) -> Option<&'a library::Track> {
    if let Some(id) = &t.mine
        && let Some(lt) = tracks.iter().find(|lt| &lt.id == id)
    {
        return Some(lt);
    }
    if !(t.preview || t.stream.is_empty()) {
        return None;
    }
    let (title, artist) = (online::norm(&t.title), online::norm(&sono_core::catalog::primary_artist(&t.artist)));
    tracks.iter().find(|lt| {
        same_song(&online::norm(&lt.title), &online::norm(&lt.artist), &title, &artist)
            && (lt.duration <= 0.0 || t.duration <= 0.0 || (lt.duration - t.duration).abs() <= 15.0)
    })
}

/// Songs to show: previews that a full copy was found for since play that, and the ones
/// you have a file of are marked as yours.
fn upgraded(app: &AppHandle, mut tracks: Vec<WebTrack>) -> Vec<WebTrack> {
    let web = app.state::<WebState>();
    for t in tracks.iter_mut() {
        if let Some(full) = web.full_copy(t) {
            *t = full;
        }
        t.missing = no_free_copy(&web, t);
    }
    mark_mine(&app.state::<AppState>(), &mut tracks);
    tracks
}

/// Mark the preview songs you have a file of, so they show and play as yours.
fn mark_mine(st: &AppState, tracks: &mut [WebTrack]) {
    if !tracks.iter().any(|t| t.preview) {
        return;
    }
    let lib = st.library.lock().unwrap();
    for t in tracks.iter_mut().filter(|t| t.preview && t.mine.is_none()) {
        t.mine = own_copy(&lib.tracks, t).map(|lt| lt.id.clone());
    }
}

fn local_qitem(t: library::Track) -> QItem {
    QItem { id: t.id, path: t.path, title: t.title, artist: t.artist, album: t.album, album_id: t.album_id, duration: t.duration, url: None, art: None, song: None }
}

/// What an online song plays as: your own file when Sono would otherwise only have its
/// 30-second preview, or a full free copy found for it since, or the song itself.
fn play_item(st: &AppState, web: &WebState, t: &WebTrack) -> QItem {
    if t.preview || t.stream.is_empty() || t.mine.is_some() {
        let lib = st.library.lock().unwrap();
        if let Some(lt) = own_copy(&lib.tracks, t).filter(|lt| lt.path.is_file()) {
            return local_qitem(lt.clone());
        }
    }
    match web.full_copy(t) {
        Some(full) => web_qitem(web, &full),
        None => web_qitem(web, t),
    }
}

/// A song Sono picked by itself, as something that can play: your own file of it, or its full
/// copy (looked for now if need be). `None`: there isn't one.
pub(crate) fn ready_to_play(app: &AppHandle, t: &WebTrack) -> Option<QItem> {
    let (st, web) = (app.state::<AppState>(), app.state::<WebState>());
    let item = play_item(&st, &web, t);
    if item.url.is_none() || item.id != t.id {
        return Some(item);
    }
    let keys = web.keys.lock().unwrap().clone();
    full_version(&web, t, &keys).map(|full| web_qitem(&web, &full))
}

/// The same for one of your own songs.
pub(crate) fn own_song(t: library::Track) -> QItem {
    local_qitem(t)
}

/// Whether there's a copy of this song here. A song that began as a preview is saved as the
/// full copy found for it, under that copy's name.
fn plays_offline(web: &WebState, t: &WebTrack) -> bool {
    let t = as_full(web, t);
    local_copy(web, &t).is_some() || cache_path(web, &t).is_file()
}

/// Which of these online songs can play with no internet (downloaded, or still in the
/// cache from playing them), by id.
#[tauri::command]
pub fn web_offline_ready(web: State<'_, WebState>, tracks: Vec<WebTrack>) -> Vec<String> {
    tracks.into_iter().filter(|t| t.mine.is_some() || plays_offline(&web, t)).map(|t| t.id).collect()
}

fn source_name(s: &str) -> &str {
    match s {
        "tidal" => "TIDAL Lossless",
        "saavn" => "JioSaavn",
        "ytm" => "YouTube Music",
        "audius" => "Audius",
        "archive" => "Internet Archive",
        "jamendo" => "Jamendo",
        "openverse" => "Openverse",
        "ccmixter" => "ccMixter",
        "radio" => "Live radio",
        "youtube" => "YouTube",
        "deezer" | "itunes" | "musicbrainz" | "discogs" => "Catalog",
        other => other,
    }
}

/// Songs being fetched into the cache right now. The player and the fetch-ahead can want
/// the same song at once (press Next while it's being fetched ahead): the second waits for
/// the first instead of downloading it all over again beside it.
static FETCHING: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());
static FETCHED: std::sync::Condvar = std::sync::Condvar::new();

/// Before an online song plays: make sure it's in the cache. Called by the player.
pub fn fetch_if_needed(path: &Path, url: Option<&str>) -> Result<(), String> {
    fetch_once(path, url, online::download)
}

/// Same as `fetch_if_needed`, passing title/artist/duration so blocked YouTube Music
/// streams can fall back directly to JioSaavn's 320 kbps AAC copy.
pub fn fetch_with_meta(path: &Path, url: Option<&str>, title: Option<&str>, artist: Option<&str>, duration: f64) -> Result<(), String> {
    fetch_once(path, url, |u, p| online::download_with_meta(u, title, artist, duration, p))
}

fn fetch_once(path: &Path, url: Option<&str>, download: impl Fn(&str, &Path) -> Result<(), String>) -> Result<(), String> {
    match url {
        Some(url) if !path.exists() => {
            let mut busy = FETCHING.lock().unwrap_or_else(|e| e.into_inner());
            while busy.iter().any(|p| p == path) {
                busy = FETCHED.wait(busy).unwrap_or_else(|e| e.into_inner());
            }
            if path.exists() {
                return Ok(()); // it arrived while we waited
            }
            busy.push(path.to_path_buf());
            drop(busy);
            let r = download(url, path);
            FETCHING.lock().unwrap_or_else(|e| e.into_inner()).retain(|p| p != path);
            FETCHED.notify_all();
            r
        }
        _ => {
            // touch it, so the cache keeps songs that get played
            if url.is_some() {
                let _ = std::fs::File::options().append(true).open(path).and_then(|f| f.set_modified(std::time::SystemTime::now()));
            }
            Ok(())
        }
    }
}

/// Start an online song that isn't in the cache yet: it downloads and decodes at the
/// same time, and the song is handed to the player as soon as a second and a half of it
/// is in, the rest arriving while it plays (like any streaming app). The download is
/// kept in the cache as it goes, so the next play starts from the file. Skipping the
/// song stops its download.
pub fn stream(app: &AppHandle, engine: &sono_core::engine::Engine, path: &Path, url: &str, expected: f64) -> Result<sono_core::engine::Prepared, String> {
    let (prepared, mut feed) = engine.stream(expected);
    let (ready_tx, ready_rx) = std::sync::mpsc::channel::<Result<(), String>>();
    let (app, path, url) = (app.clone(), path.to_path_buf(), url.to_string());
    std::thread::spawn(move || {
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "song.mp3".into());
        let part = path.with_file_name(format!("stream-{}-{name}.part", std::process::id()));
        let whole = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(true));
        let result = (|| -> Result<(), String> {
            let (body, _) = online::open_stream(&url)?;
            if let Some(dir) = part.parent() {
                std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
            }
            let file = std::fs::File::create(&part).map_err(|e| format!("couldn't save the song ({e})"))?;
            let tee = Tee { from: body, to: Some(file), whole: whole.clone() };
            let ext = path.extension().and_then(|e| e.to_str()).map(str::to_string);
            let mut told = false;
            sono_core::audio::decode_source(Box::new(sono_core::audio::Forward::new(tee)), ext.as_deref(), &name, |rate, ch, samples| {
                if feed.push(rate, ch, samples).is_err() {
                    return false;
                }
                if !told && feed.buffered() >= 1.5 {
                    told = true;
                    let _ = ready_tx.send(Ok(()));
                }
                !feed.abandoned()
            })
            .map_err(|e| e.to_string())?;
            Ok(())
        })();
        let complete = result.is_ok() && whole.load(Ordering::Relaxed) && !feed.abandoned();
        if complete && !path.exists() {
            let _ = std::fs::rename(&part, &path);
        }
        let _ = std::fs::remove_file(&part);
        match result {
            Err(e) if feed.buffered() == 0.0 => {
                let _ = ready_tx.send(Err(if e.contains("reach") || e.contains("long") { e.clone() } else { "couldn't play that song".into() }));
                feed.fail(e);
            }
            // it played some and then the connection dropped: what's there plays out
            Err(e) => feed.fail(e),
            Ok(()) => {
                feed.finish();
                let _ = ready_tx.send(Ok(()));
                if complete {
                    crate::state::spawn_scan(&app, path);
                    // the time bar can show the real length now
                    let _ = app.emit("sono://status", crate::state::status(&app.state::<AppState>()));
                }
            }
        }
    });
    match ready_rx.recv_timeout(std::time::Duration::from_secs(45)) {
        Ok(Ok(())) => Ok(prepared),
        Ok(Err(e)) => Err(e),
        Err(_) => {
            prepared.abandon();
            Err("that song took too long to start".into())
        }
    }
}

/// Reads a download and keeps a copy of every byte in a file, noting whether the
/// download ended cleanly.
struct Tee {
    from: Box<dyn std::io::Read + Send>,
    to: Option<std::fs::File>,
    whole: std::sync::Arc<std::sync::atomic::AtomicBool>,
}

impl std::io::Read for Tee {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        match self.from.read(buf) {
            Ok(n) => {
                if let Some(f) = self.to.as_mut()
                    && std::io::Write::write_all(f, &buf[..n]).is_err()
                {
                    // the disk is full or similar: keep playing, just don't cache it
                    self.to = None;
                    self.whole.store(false, Ordering::Relaxed);
                }
                Ok(n)
            }
            Err(e) => {
                self.whole.store(false, Ordering::Relaxed);
                Err(e)
            }
        }
    }
}

/// Songs that turned out not to play just now, and when: a listing says a song exists, not
/// that it can be had. Their turn is skipped, instead of trying (and waiting) all over again.
static CANT: Mutex<Vec<(PathBuf, Instant)>> = Mutex::new(Vec::new());
/// How long that's believed.
const CANT_FOR: Duration = Duration::from_secs(10 * 60);

/// Note that a song couldn't play (`no`), or that it can after all.
pub(crate) fn note_cant(path: &Path, no: bool) {
    let mut cant = CANT.lock().unwrap_or_else(|e| e.into_inner());
    cant.retain(|(p, at)| p != path && at.elapsed() < CANT_FOR);
    if no {
        cant.push((path.to_path_buf(), Instant::now()));
    }
}

/// Whether a song is known not to play right now: it failed a moment ago, or it's online and
/// there's no internet.
pub(crate) fn cant_now(i: &QItem) -> bool {
    let failed = CANT.lock().unwrap_or_else(|e| e.into_inner()).iter().any(|(p, at)| *p == i.path && at.elapsed() < CANT_FOR);
    failed || (i.url.is_some() && !crate::connection::is_online() && !i.path.exists())
}

/// Songs fetched ahead in vain during one song (its id): ones you queued, and ones Sono chose.
/// Each costs data and battery, so after this many it's left at that until the song ends. (Few
/// for Sono's own: when those fail one after another, it isn't the songs.)
static IN_VAIN: Mutex<(String, u32, u32)> = Mutex::new((String::new(), 0, 0));
const ENOUGH: u32 = 30;
const ENOUGH_SIMILAR: u32 = 3;

/// Count one more in vain during song `now`, or none yet (`None`). Says whether that's enough.
fn in_vain(now: &str, similar: Option<bool>) -> bool {
    let mut vain = IN_VAIN.lock().unwrap_or_else(|e| e.into_inner());
    if vain.0 != now {
        *vain = (now.to_string(), 0, 0);
    }
    match similar {
        Some(true) => vain.2 += 1,
        Some(false) => vain.1 += 1,
        None => {}
    }
    vain.1 >= ENOUGH || vain.2 >= ENOUGH_SIMILAR
}

/// Fetch the next online song in the queue in the background, so it starts right away. One that
/// can't be had is found out now, while there's time, and not when it should be playing: a song
/// Sono chose makes way for another, one you queued is passed over when its turn comes, and
/// either way the one after it is fetched instead.
pub fn prefetch_next(app: &AppHandle) {
    // (no point trying while offline; it's fetched when it's played, if the internet's back)
    if !crate::connection::is_online() || to_fetch(app).is_none() {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        while let Some((now, item)) = to_fetch(&app) {
            if in_vain(&now, None) {
                return;
            }
            if fetch_with_meta(&item.path, item.url.as_deref(), Some(&item.title), Some(&item.artist), item.duration).is_ok() {
                note_cant(&item.path, false);
                return;
            }
            // (was it the connection? Then it says nothing about the song)
            if !crate::connection::check(&app) {
                return;
            }
            note_cant(&item.path, true);
            eprintln!("sono: {} can't be had, on to another", item.title);
            let st = app.state::<AppState>();
            let similar = st.queue.lock().unwrap().drop_similar_one(&item.id);
            if similar {
                let _ = app.emit("sono://status", crate::state::status(&st));
            }
            if in_vain(&now, Some(similar)) {
                return;
            }
            crate::similar::top_up(&app);
        }
    });
}

/// The song playing (its id), and the one after it if that still has to be fetched.
/// (Something long isn't fetched ahead: it plays as it comes, see `state::open_long`.)
fn to_fetch(app: &AppHandle) -> Option<(String, QItem)> {
    let st = app.state::<AppState>();
    let q = st.queue.lock().unwrap();
    let next = q.next_that(|i| !cant_now(i)).filter(|i| i.url.is_some() && !crate::state::is_long(i) && !i.path.exists())?;
    Some((q.current()?.id.clone(), next.clone()))
}

/// How long until a picture that couldn't be had is asked for again.
const ART_RETRY: std::time::Duration = std::time::Duration::from_secs(60);

/// Cover art for online songs (album ids starting "web:"), as a `data:` URL.
/// `None` means "not an online song": the caller looks in files instead.
///
/// Tried in turn: this session's pictures, the song's own picture (on disk, then online),
/// the one inside a song kept for offline, and last whatever the catalog has for that song
/// or its artist.
pub fn cover(app: &AppHandle, album_id: &str) -> Option<Option<String>> {
    let id = album_id.strip_prefix("web:")?;
    let web = app.state::<WebState>();
    if let Some(hit) = web.art.lock().unwrap().get(album_id) {
        return Some(Some(hit.clone()));
    }
    let got = |data: String| {
        web.no_art.lock().unwrap().remove(album_id);
        web.art.lock().unwrap().insert(album_id.to_string(), data.clone());
        Some(Some(data))
    };
    let url = art_url(app, &web, id);
    // found before, maybe in an earlier session: it's on disk, and shows offline too
    let found = found_art_path(&web, id);
    for p in url.as_ref().map(|u| art_path(&web, u)).iter().chain([&found]) {
        if let Some(data) = std::fs::read_to_string(p).ok().filter(|d| d.starts_with("data:image/")) {
            return got(data);
        }
    }
    // a song kept for offline has its cover inside it (the cache may have dropped the picture)
    if let Some(data) = kept_cover(&web, id) {
        return got(data);
    }
    if !crate::connection::is_online() {
        return Some(None); // tried again once we're back online
    }
    if let Some(u) = &url
        && let Some(data) = image_data_url(u)
    {
        let _ = write_atomic(&art_path(&web, u), data.as_bytes());
        return got(data);
    }
    // no picture, or its link is dead: see what the catalog has, but not over and over
    if web.no_art.lock().unwrap().get(album_id).is_some_and(|at| at.elapsed() < ART_RETRY) {
        return Some(None);
    }
    let (title, artist, album) = match id.strip_prefix("artist:") {
        Some(name) => (String::new(), web.seen_names.lock().unwrap().get(id).map_or_else(|| name.to_string(), |n| n.1.clone()), String::new()),
        // (a radio station isn't a song some catalog would know)
        None if id.starts_with("radio:") => Default::default(),
        None => song_names(app, &web, id).unwrap_or_default(),
    };
    if (!title.is_empty() || !artist.is_empty())
        && let Some(data) = sono_core::catalog::picture_for(&title, &artist, &album).and_then(|u| image_data_url(&u))
    {
        let _ = write_atomic(&found, data.as_bytes());
        return got(data);
    }
    let mut none = web.no_art.lock().unwrap();
    if none.len() > 5000 {
        none.clear();
    }
    none.insert(album_id.to_string(), std::time::Instant::now());
    Some(None)
}

/// Where an online song's picture is, from wherever Sono has met the song.
fn art_url(app: &AppHandle, web: &WebState, id: &str) -> Option<String> {
    let seen = web.seen_art.lock().unwrap().get(id).cloned();
    seen.or_else(|| {
        let st = app.state::<AppState>();
        let q = st.queue.lock().unwrap();
        q.items.iter().find(|i| i.id == id).and_then(|i| i.art.clone())
    })
    .or_else(|| app.try_state::<crate::history::History>().and_then(|h| h.art_of(id)))
    .or_else(|| {
        let pl = web.playlists.lock().unwrap();
        pl.iter().flat_map(|p| &p.items).filter_map(|i| i.web.as_ref()).find(|w| w.id == id).and_then(|w| w.art.clone())
    })
}

/// An online song's title, artist and album, from wherever Sono has met it.
fn song_names(app: &AppHandle, web: &WebState, id: &str) -> Option<(String, String, String)> {
    let seen = web.seen_names.lock().unwrap().get(id).cloned();
    seen.or_else(|| {
        let st = app.state::<AppState>();
        let q = st.queue.lock().unwrap();
        q.items.iter().find(|i| i.id == id).map(|i| (i.title.clone(), i.artist.clone(), i.album.clone()))
    })
    .or_else(|| {
        let pl = web.playlists.lock().unwrap();
        pl.iter().flat_map(|p| &p.items).filter_map(|i| i.web.as_ref()).find(|w| w.id == id).map(|w| (w.title.clone(), w.artist.clone(), w.album.clone()))
    })
}

/// Where a picture found for a song that came without one is kept, by the song's id.
fn found_art_path(web: &WebState, id: &str) -> PathBuf {
    art_path(web, &format!("found:{id}"))
}

/// The cover written into a song kept for offline, as a `data:` URL.
fn kept_cover(web: &WebState, id: &str) -> Option<String> {
    let dir = web.offline_dir.join(library::id_of(id));
    let file = std::fs::read_dir(dir).ok()?.flatten().map(|e| e.path()).find(|p| p.is_file() && p.extension().is_some_and(|e| e != "part"))?;
    let jpeg = library::cover_thumb(&file, 512)?;
    Some(format!("data:image/jpeg;base64,{}", base64::engine::general_purpose::STANDARD.encode(jpeg)))
}

/// Where a cover picture is kept: in the cache folder, so it's cleared out along with songs
/// nobody plays any more.
fn art_path(web: &WebState, url: &str) -> PathBuf {
    web.cache_dir.join("art").join(library::id_of(url))
}

/// Fetch a picture from the web and turn it into a `data:` URL (the window only shows
/// pictures from inside the app).
fn image_data_url(url: &str) -> Option<String> {
    if !url.starts_with("https://") && !url.starts_with("http://") {
        return None;
    }
    let bytes = online::get(url, &[]).ok()?;
    if bytes.len() > 8 * 1024 * 1024 {
        return None;
    }
    let mime = if bytes.starts_with(&[0x89, b'P', b'N', b'G']) {
        "image/png"
    } else if bytes.starts_with(b"RIFF") {
        "image/webp"
    } else if bytes.starts_with(&[0xff, 0xd8]) {
        "image/jpeg"
    } else {
        return None;
    };
    Some(format!("data:{mime};base64,{}", base64::engine::general_purpose::STANDARD.encode(bytes)))
}

// ---------------------------------------------------------------- search

/// A search that came back empty-handed because every library failed: if that's because
/// there's no internet, say so (the interface shows its offline look) instead of "nothing
/// found".
fn offline_check(app: &AppHandle, found: Found) -> Res<Found> {
    if found.tracks.is_empty() && !found.failed.is_empty() {
        if !crate::connection::check(app) {
            return Err(crate::connection::offline());
        }
    } else if !found.tracks.is_empty() {
        crate::connection::worked(app);
    }
    Ok(found)
}

fn remember_art(app: &AppHandle, found: Found) -> Found {
    remember_art_of(app, &found.tracks);
    found
}

#[tauri::command]
pub async fn web_search(app: AppHandle, query: String, sources: Option<Sources>) -> Res<Found> {
    blocking(move || {
        let keys = app.state::<WebState>().keys.lock().unwrap().clone();
        offline_check(&app, remember_art(&app, online::search(&query, &sources.unwrap_or_else(Sources::all), &keys)))
    })
    .await
}

/// One step of a search as you type: everything found so far, ranked and grouped.
#[derive(Clone, Serialize)]
pub struct SearchUpdate {
    /// Which search this is (the interface numbers them; only the newest counts).
    seq: u64,
    query: String,
    results: search::Results,
    /// Libraries still being asked.
    pending: Vec<String>,
    /// Libraries that couldn't be reached.
    failed: Vec<String>,
    /// Nothing more is coming for this search.
    done: bool,
    /// No library could be reached at all: you're probably offline. The results are your
    /// own songs and the online ones you've played that are still in the cache.
    offline: bool,
    /// Results from a similar earlier search, shown while this one's on its way.
    provisional: bool,
    /// Every song that was looked for has been: `missing` won't change any more.
    checked: bool,
}

/// Your own songs that match, best first, with their scores.
fn local_hits(app: &AppHandle, q: &Query, taste: &Taste) -> Vec<(String, f64)> {
    let st = app.state::<AppState>();
    let lib = st.library.lock().unwrap();
    let mut hits: Vec<(String, f64)> = lib
        .tracks
        .iter()
        .filter_map(|t| {
            let c =
                search::Candidate { id: &t.id, title: &t.title, artist: &t.artist, album: &t.album, genre: "", duration: t.duration, plays: None, local: true };
            let s = search::score(q, &c, 0.3, taste);
            (s.relevance.coverage >= search::MIN_COVERAGE).then(|| (t.id.clone(), s.score))
        })
        .collect();
    hits.sort_by(|a, b| b.1.total_cmp(&a.1));
    hits.truncate(50);
    hits
}

/// Search as you type. Answers arrive as `sono://search` events, one as soon as Sono has
/// anything (your own songs, or what a similar search found a moment ago), then one each
/// time a library answers, the last with `done` set. A newer search stops older ones.
/// `typing`: the last word may be half-typed. `genres`: the words of their taste; while a song or
/// artist isn't typed in full, the genres among them come first.
#[tauri::command]
pub async fn web_search_live(app: AppHandle, seq: u64, query: String, sources: Option<Sources>, typing: Option<bool>, genres: Option<Vec<String>>) -> Res<()> {
    blocking(move || {
        let web = app.state::<WebState>();
        web.search_seq.fetch_max(seq, Ordering::SeqCst);
        let current = || web.search_seq.load(Ordering::SeqCst) == seq;
        let q = Query { typing: typing.unwrap_or(false), ..Query::new(&query) };
        let sources = sources.unwrap_or_else(Sources::all);
        let keys = web.keys.lock().unwrap().clone();
        let scope = format!("{}{}", serde_json::to_string(&sources).unwrap_or_default(), keys.jamendo.is_some());
        let history = app.state::<crate::history::History>();
        let mut taste = history.taste();
        taste.library_artists = app.state::<AppState>().library.lock().unwrap().tracks.iter().map(|t| search::squash(&t.artist)).collect();
        taste.genres = shelves(&app, &genres.unwrap_or_default());
        let of_genres = genres::starting(&taste.genres, &q, 10);
        let local = local_hits(&app, &q, &taste);
        let st = app.state::<AppState>();
        // what this search shows now, so later answers don't shuffle it
        let on_screen: Mutex<Option<search::Results>> = Mutex::new(None);
        // returns the songs shown, best first
        let emit =
            |mut tracks: Vec<WebTrack>, artists: &[ArtistHit], pending: Vec<String>, failed: Vec<String>, done: bool, offline: bool, provisional: bool, checked: bool| {
                if !current() {
                    return Vec::new();
                }
                tracks.extend(history.played_web(offline));
                if !offline {
                    tracks.extend(of_genres.iter().cloned());
                }
                // previews a full free copy has turned up for since play that copy
                for t in tracks.iter_mut() {
                    if let Some(full) = web.full_copy(t) {
                        *t = WebTrack { firsts: t.firsts, ..full };
                    }
                    t.missing = no_free_copy(&web, t);
                }
                // the famous ones Sono knows by heart, so the right artist is there from the
                // first answer (offline, only what can play is shown)
                let mut artists = artists.to_vec();
                if !offline {
                    artists.extend(sono_core::known::like(&q));
                }
                let mut on_screen = on_screen.lock().unwrap();
                let mut results = search::results(&q, tracks, &artists, local.clone(), &taste);
                if let Some(before) = on_screen.as_ref() {
                    results = search::settle(&q, &taste, before, results);
                }
                if !provisional {
                    *on_screen = Some(results.clone());
                }
                mark_mine(&st, &mut results.tracks);
                if let Some(search::Top::Song(t)) = &mut results.top {
                    mark_mine(&st, std::slice::from_mut(t));
                }
                remember_art_of(&app, &results.tracks);
                remember_artist_art(&app, &results.artists);
                let shown = results.tracks.clone();
                let _ = app.emit("sono://search", SearchUpdate { seq, query: query.clone(), results, pending, failed, done, offline, provisional, checked });
                shown
            };
        if q.is_empty() {
            emit(Vec::new(), &[], Vec::new(), Vec::new(), true, false, false, true);
            return Ok(());
        }
        // look harder for full copies of the best previews, and show them as they turn up
        let look_for = |shown: &[WebTrack], show: &(dyn Fn(bool) + Sync)| {
            if q.typing {
                std::thread::sleep(std::time::Duration::from_millis(1200));
            }
            find_full_copies(&web, shown, &current, || show(false));
            show(true);
        };
        let cached = web.search_cache.lock().unwrap().get(&scope, &q);
        if let Some((tracks, artists)) = cached {
            // (that search may have been left before its songs were all looked for)
            let shown = emit(tracks.clone(), &artists, Vec::new(), Vec::new(), true, false, false, false);
            look_for(&shown, &|checked| {
                emit(tracks.clone(), &artists, Vec::new(), Vec::new(), true, false, false, checked);
            });
            return Ok(());
        }
        let near = web.search_cache.lock().unwrap().nearest(&scope, &q);
        let (mut near_tracks, near_artists) = near.unwrap_or_default();
        // (what came first for that search says nothing about this one)
        near_tracks.iter_mut().for_each(|t| t.firsts = 0);
        emit(near_tracks, &near_artists, vec!["…".into()], Vec::new(), false, false, true, false);
        let p = online::search_live(&query, &sources, &keys, |p| {
            if !current() {
                return false;
            }
            emit(p.tracks.clone(), &p.artists, p.pending.iter().map(|s| s.to_string()).collect(), p.failed.clone(), false, false, false, false);
            true
        });
        if !current() {
            return Ok(());
        }
        let offline = p.tracks.is_empty() && p.artists.is_empty() && !p.failed.is_empty() && p.pending.is_empty();
        if p.failed.is_empty() {
            web.search_cache.lock().unwrap().put(&scope, &q, p.tracks.clone(), p.artists.clone());
        }
        let tracks = if offline { Vec::new() } else { p.tracks };
        let shown = emit(tracks.clone(), &p.artists, Vec::new(), p.failed.clone(), true, offline, false, offline);
        if offline {
            return Ok(());
        }
        look_for(&shown, &|checked| {
            emit(tracks.clone(), &p.artists, Vec::new(), p.failed.clone(), true, false, false, checked);
        });
        Ok(())
    })
    .await
}

/// How many of a search's catalog entries to look for full copies of, best first.
const UPGRADE_TOP: usize = 60;

/// Look on the music sources for full copies of the catalog entries among `shown`, a
/// few at a time, calling `found` each time one finishes (found or marked missing). Stops
/// when `current` says a newer search has started or offline mode turns on.
fn find_full_copies(web: &WebState, shown: &[WebTrack], current: &(dyn Fn() -> bool + Sync), found: impl Fn() + Sync) {
    let todo: Vec<&WebTrack> = {
        let known = web.full_copies.lock().unwrap();
        shown.iter().filter(|t| t.preview && t.mine.is_none() && !known.contains_key(&t.id)).take(UPGRADE_TOP).collect()
    };
    if todo.is_empty() {
        return;
    }
    let keys = web.keys.lock().unwrap().clone();
    let next = AtomicUsize::new(0);
    std::thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(|| {
                while current() && !sono_core::net::blocked() {
                    let Some(t) = todo.get(next.fetch_add(1, Ordering::SeqCst)) else { break };
                    let want =
                        online::Wanted { title: t.title.clone(), artist: t.artist.clone(), album: t.album.clone(), duration: t.duration, isrc: t.isrc.clone() };
                    let full = online::find_free(&want, &keys).map(|(f, _)| sono_core::catalog::adopt(t, f));
                    web.remember_full_copy(&t.id, full);
                    if current() && !sono_core::net::blocked() {
                        found();
                    }
                }
            });
        }
    });
}

fn remember_art_of(app: &AppHandle, tracks: &[WebTrack]) {
    let web = app.state::<WebState>();
    let mut seen = web.seen_art.lock().unwrap();
    let mut names = web.seen_names.lock().unwrap();
    if names.len() > 20_000 {
        seen.clear();
        names.clear();
    }
    for t in tracks {
        names.insert(t.id.clone(), (t.title.clone(), t.artist.clone(), t.album.clone()));
        if let Some(a) = &t.art {
            seen.insert(t.id.clone(), a.clone());
        }
    }
}

/// Artist pictures go under "artist:<name>", so the cover command can show them.
/// Album covers, for when the interface asks for them by name (`albumArtId`).
fn remember_album_art(app: &AppHandle, albums: &[search::AlbumHit]) {
    let web = app.state::<WebState>();
    let mut seen = web.seen_art.lock().unwrap();
    let mut names = web.seen_names.lock().unwrap();
    // (a single named like its album: the album's cover is the one kept)
    let (singles, rest): (Vec<_>, Vec<_>) = albums.iter().partition(|a| a.kind.as_deref() == Some("single"));
    for a in singles.into_iter().chain(rest) {
        let key = format!("album:{}|{}", search::squash(&a.title), search::squash(&a.artist));
        if let Some(art) = &a.art {
            seen.insert(key.clone(), art.clone());
        }
        names.insert(key, (String::new(), a.artist.clone(), a.title.clone()));
    }
}

fn remember_artist_art(app: &AppHandle, artists: &[ArtistHit]) {
    let web = app.state::<WebState>();
    let mut seen = web.seen_art.lock().unwrap();
    let mut names = web.seen_names.lock().unwrap();
    for a in artists {
        let key = format!("artist:{}", search::squash(&a.name));
        // a famous artist's cover from one of their songs isn't their picture: the real
        // one gets looked up by name when there's none
        if let Some(art) = a.art.as_ref().filter(|_| !(a.verified && a.id.is_none())) {
            seen.insert(key.clone(), art.clone());
        }
        names.insert(key, (String::new(), a.name.clone(), String::new()));
    }
}

/// Artists to start from on the search page: the ones you play most, then the ones
/// everyone's playing just now.
#[tauri::command]
pub async fn web_top_artists(app: AppHandle) -> Res<Vec<ArtistHit>> {
    blocking(move || {
        let yours = app.state::<crate::history::History>().top_artists(6);
        let chart = if crate::connection::is_online() { sono_core::catalog::chart_artists(20).unwrap_or_default() } else { Vec::new() };
        let known = if chart.is_empty() { sono_core::known::top(20) } else { Vec::new() };
        let mut seen = HashSet::new();
        let yours = yours.into_iter().map(|name| ArtistHit { name, verified: true, ..Default::default() });
        let mut all: Vec<ArtistHit> = yours.chain(chart).chain(known).filter(|a| seen.insert(search::squash(&a.name))).collect();
        all.truncate(20);
        remember_artist_art(&app, &all);
        Ok(all)
    })
    .await
}

/// What Discover starts with, kept so it's there at once the next time.
#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
pub struct KeptHome {
    #[serde(flatten)]
    home: sono_core::home::Home,
    /// Who and what it was picked from, and when (seconds since 1970).
    from: String,
    at: u64,
    /// It's been a while, or you've been playing other things: time to ask again.
    #[serde(skip_deserializing)]
    old: bool,
}

/// Stations, new records and playlists picked from what you play and your taste. What was
/// kept from last time comes back right away; with `fresh` everything is asked for again.
#[tauri::command]
pub async fn web_home(app: AppHandle, taste: Vec<String>, fresh: bool) -> Res<KeptHome> {
    blocking(move || {
        use sono_core::home;
        let path = app.path().app_data_dir().map_err(|e| fail(e.to_string()))?.join("home.json");
        let yours = app.state::<crate::history::History>().favourites(12);
        let from = yours.iter().take(4).map(|s| s.artist.as_str()).chain(taste.iter().map(String::as_str)).collect::<Vec<_>>().join("|");
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let kept = if fresh {
            let home = home::home(&yours, &home::from_taste(&taste), home::today()).map_err(|e| crate::connection::explain(&app, e))?;
            let kept = KeptHome { home, from, at: now, old: false };
            if let Ok(json) = serde_json::to_vec(&kept) {
                let _ = write_atomic(&path, &json);
            }
            kept
        } else {
            let mut kept: KeptHome = std::fs::read(&path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
            kept.old = kept.from != from || now.abs_diff(kept.at) > 6 * 3600;
            kept
        };
        remember_home_art(&app, &kept.home);
        Ok(kept)
    })
    .await
}

/// A station and playlists for an artist a search found.
#[tauri::command]
pub async fn web_featuring(app: AppHandle, name: String, id: Option<String>) -> Res<sono_core::home::Home> {
    blocking(move || {
        let home = sono_core::home::featuring(&name, id.as_deref(), sono_core::home::today()).map_err(|e| crate::connection::explain(&app, e))?;
        remember_home_art(&app, &home);
        Ok(home)
    })
    .await
}

/// A station's songs: new ones every time.
#[tauri::command]
pub async fn web_station(app: AppHandle, song: Option<String>, artist: String, id: Option<String>) -> Res<Vec<WebTrack>> {
    blocking(move || {
        let songs = sono_core::home::station_songs(song.as_deref(), &artist, id.as_deref()).map_err(|e| crate::connection::explain(&app, e))?;
        remember_art_of(&app, &songs);
        Ok(upgraded(&app, songs))
    })
    .await
}

/// A "made for you" mix's songs: some you've played by these artists, and others that go with them.
#[tauri::command]
pub async fn web_blend(app: AppHandle, artists: Vec<ArtistHit>) -> Res<Vec<WebTrack>> {
    blocking(move || {
        let who = |a: &str| search::squash(&sono_core::catalog::primary_artist(a));
        let names: Vec<String> = artists.iter().map(|a| search::squash(&a.name)).collect();
        let mut yours = app.state::<crate::history::History>().played_web(false);
        yours.retain(|t| !t.id.starts_with("radio:") && t.source != "youtube" && names.contains(&who(&t.artist)));
        // (not the same few every time)
        if !yours.is_empty() {
            let turn = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as usize);
            let n = turn % yours.len();
            yours.rotate_left(n);
        }
        yours.truncate(12);
        let songs = sono_core::home::blend_songs(&artists, yours).map_err(|e| crate::connection::explain(&app, e))?;
        remember_art_of(&app, &songs);
        Ok(upgraded(&app, songs))
    })
    .await
}

/// The songs of a playlist on Discover.
#[tauri::command]
pub async fn web_mix(app: AppHandle, id: String) -> Res<Vec<WebTrack>> {
    blocking(move || {
        let songs = sono_core::home::mix_songs(&id).map_err(|e| crate::connection::explain(&app, e))?;
        remember_art_of(&app, &songs);
        Ok(upgraded(&app, songs))
    })
    .await
}

fn remember_home_art(app: &AppHandle, home: &sono_core::home::Home) {
    for b in &home.blends {
        remember_artist_art(app, &b.artists);
    }
    for s in &home.stations {
        remember_artist_art(app, std::slice::from_ref(&s.artist));
        remember_artist_art(app, &s.with);
    }
    remember_album_art(app, &home.releases.iter().map(|r| r.album.clone()).collect::<Vec<_>>());
    let web = app.state::<WebState>();
    let mut seen = web.seen_art.lock().unwrap();
    seen.extend(home.mixes.iter().filter_map(|m| Some((format!("mix:{}", m.id), m.art.clone()?))));
}

/// The catalog's id for an artist: the one given, or the one that goes by this name.
fn catalog_artist(name: &str, id: Option<&str>) -> Option<String> {
    match id {
        Some(i) if i.starts_with("deezer:") => Some(i.to_string()),
        Some(i) if i.starts_with("audius:") => None,
        _ => sono_core::catalog::artist_named(name)?.id,
    }
}

/// An artist's albums, EPs and singles, newest first. Empty for someone only a library knows.
#[tauri::command]
pub async fn web_artist_albums(app: AppHandle, name: String, id: Option<String>) -> Res<Vec<search::AlbumHit>> {
    blocking(move || {
        let Some(id) = catalog_artist(&name, id.as_deref()) else { return Ok(Vec::new()) };
        let albums = sono_core::catalog::artist_albums(&id, &name).map_err(|e| crate::connection::explain(&app, e))?;
        remember_album_art(&app, &albums);
        Ok(albums)
    })
    .await
}

/// All of an artist's songs: the ones shown already (`have`), then the rest of what's on their
/// records. Takes a few seconds; opening another artist stops it.
#[tauri::command]
pub async fn web_artist_songs(app: AppHandle, name: String, id: Option<String>, have: Vec<WebTrack>, albums: Vec<search::AlbumHit>) -> Res<Vec<WebTrack>> {
    static NEWEST: AtomicU64 = AtomicU64::new(0);
    let mine = NEWEST.fetch_add(1, Ordering::SeqCst) + 1;
    blocking(move || {
        let Some(id) = catalog_artist(&name, id.as_deref()) else { return Ok(have) };
        let go_on = || NEWEST.load(Ordering::SeqCst) == mine && !sono_core::net::blocked();
        let all = sono_core::catalog::artist_songs(&id, have, &albums, &go_on).map_err(|e| crate::connection::explain(&app, e))?;
        remember_art_of(&app, &all);
        Ok(upgraded(&app, all))
    })
    .await
}

/// An artist's page: their songs, most played first. Artists with a page on Audius list
/// everything there; others are searched for by name, keeping only their songs.
#[tauri::command]
pub async fn web_artist(app: AppHandle, name: String, id: Option<String>) -> Res<Vec<WebTrack>> {
    blocking(move || {
        if let Some(aid) = id.as_deref().and_then(|i| i.strip_prefix("audius:")) {
            let mut t = online::audius_artist_tracks(aid, 60).map_err(fail)?;
            remember_art_of(&app, &t);
            t.retain(|x| !x.title.is_empty());
            return Ok(t);
        }
        let keys = app.state::<WebState>().keys.lock().unwrap().clone();
        // a catalog artist: their real songs, most popular first, each playing a free full
        // copy where a library has one (found among their songs on the libraries)
        let top = match id.as_deref().filter(|i| i.starts_with("deezer:")) {
            Some(cid) => sono_core::catalog::artist_top(cid, 100).map_err(|e| crate::connection::explain(&app, e))?,
            // known by name only: look them up, or ask Sono's own index
            None => match sono_core::catalog::artist_named(&name) {
                Some(a) => {
                    remember_artist_art(&app, std::slice::from_ref(&a));
                    a.id.and_then(|cid| sono_core::catalog::artist_top(&cid, 100).ok()).unwrap_or_default()
                }
                None => id.as_deref().filter(|i| i.starts_with("musicbrainz:")).and_then(|i| sono_core::catalog::artist_top(i, 100).ok()).unwrap_or_default(),
            },
        };
        let p = online::search_live(&name, &Sources::all(), &keys, |_| true);
        let want = search::squash(&name);
        if !top.is_empty() {
            let free: Vec<WebTrack> =
                p.tracks.into_iter().filter(|t| !t.canonical && search::squash(&sono_core::catalog::primary_artist(&t.artist)) == want).collect();
            let mut all = top;
            all.extend(free);
            // the catalog's order (most popular first), then their other uploads by plays
            let (mut head, mut rest): (Vec<WebTrack>, Vec<WebTrack>) = search::one_copy_each(all).into_iter().partition(|x| x.canonical);
            rest.sort_by_key(|x| std::cmp::Reverse(x.plays.unwrap_or(0)));
            head.append(&mut rest);
            remember_art_of(&app, &head);
            return Ok(upgraded(&app, head));
        }
        let mut t: Vec<WebTrack> = p.tracks.into_iter().filter(|t| search::squash(&t.artist) == want).collect();
        t.extend(app.state::<crate::history::History>().played_web(false).into_iter().filter(|t| search::squash(&t.artist) == want));
        let mut seen = std::collections::HashSet::new();
        t.retain(|x| seen.insert(search::same_song_key(&x.title, &x.artist)));
        t.sort_by_key(|x| std::cmp::Reverse(x.plays.unwrap_or(0)));
        if t.is_empty() && !p.failed.is_empty() {
            return Err(fail("couldn't reach the music libraries"));
        }
        remember_art_of(&app, &t);
        Ok(upgraded(&app, t))
    })
    .await
}

/// An album's page: all of its songs, in the album's order. `tracks` are the ones the
/// search found. `quick`: only what Deezer has, right away.
#[tauri::command]
pub async fn web_album(app: AppHandle, title: String, artist: String, id: Option<String>, tracks: Vec<WebTrack>, quick: Option<bool>) -> Res<sono_core::catalog::AlbumSongs> {
    blocking(move || {
        let ask = if quick == Some(true) { sono_core::catalog::album_quick } else { sono_core::catalog::album_page };
        let mut all = ask(&title, &artist, id.as_deref(), &tracks).map_err(|e| crate::connection::explain(&app, e))?;
        remember_art_of(&app, &all.tracks);
        all.tracks = upgraded(&app, all.tracks);
        Ok(all)
    })
    .await
}

/// Albums for a search, asked for as albums: the ones made out of whichever songs a search
/// found can't say how many songs they have, and miss albums whose songs didn't come up.
#[tauri::command]
pub async fn web_albums(app: AppHandle, query: String) -> Res<Vec<search::AlbumHit>> {
    blocking(move || {
        let found = sono_core::catalog::albums(&query).map_err(|e| crate::connection::explain(&app, e))?;
        remember_album_art(&app, &found);
        Ok(found)
    })
    .await
}

/// What someone still typing probably means to search for.
/// `taste`: songs of the genres among these words come first. `genres_only`: nothing else is asked.
#[tauri::command]
pub async fn web_complete(app: AppHandle, input: String, taste: Option<Vec<String>>, genres_only: Option<bool>) -> Res<Vec<String>> {
    blocking(move || {
        let mut found = genres::suggestions(&shelves(&app, &taste.unwrap_or_default()), input.trim());
        if genres_only.unwrap_or(false) {
            return Ok(found);
        }
        match sono_core::ytm::suggestions(input.trim()) {
            Ok(more) => found.extend(more),
            Err(e) if found.is_empty() => return Err(fail(e)),
            Err(_) => {}
        }
        Ok(found)
    })
    .await
}

/// Get the songs of the genres among these words ready, before anything's typed.
#[tauri::command]
pub async fn web_genres_ready(app: AppHandle, taste: Vec<String>) -> Res<()> {
    blocking(move || {
        shelves(&app, &taste);
        Ok(())
    })
    .await
}

/// The songs of the genres among `words`, those that are here. The others are fetched meanwhile.
fn shelves(app: &AppHandle, words: &[String]) -> Vec<Arc<Shelf>> {
    const WEEK: std::time::Duration = std::time::Duration::from_secs(7 * 24 * 3600);
    let web = app.state::<WebState>();
    let mut names: Vec<&'static str> = words.iter().filter_map(|w| genres::known_as(w)).collect();
    names.sort_unstable();
    names.dedup();
    let mut stale = Vec::new();
    for name in &names {
        let mut asked = web.shelf_asked.lock().unwrap();
        if asked.get(name).is_some_and(|t| t.elapsed() < std::time::Duration::from_secs(600)) {
            continue;
        }
        let path = web.shelves_dir.join(format!("{name}.json"));
        let fresh = std::fs::metadata(&path).and_then(|m| m.modified()).is_ok_and(|t| t.elapsed().is_ok_and(|e| e < WEEK));
        if !web.shelves.lock().unwrap().contains_key(name)
            && let Some(shelf) = std::fs::read(&path).ok().and_then(|b| serde_json::from_slice::<Shelf>(&b).ok())
        {
            web.shelves.lock().unwrap().insert(name, Arc::new(shelf));
        }
        if !(fresh && web.shelves.lock().unwrap().contains_key(name)) && !sono_core::net::blocked() {
            asked.insert(name, std::time::Instant::now());
            stale.push(*name);
        }
    }
    if !stale.is_empty() {
        let app = app.clone();
        std::thread::spawn(move || {
            let web = app.state::<WebState>();
            for name in stale {
                let Ok(shelf) = genres::everything(name) else { continue };
                if let Ok(bytes) = serde_json::to_vec(&shelf) {
                    let _ = std::fs::create_dir_all(&web.shelves_dir);
                    let _ = write_atomic(&web.shelves_dir.join(format!("{name}.json")), &bytes);
                }
                web.shelves.lock().unwrap().insert(name, Arc::new(shelf));
            }
        });
    }
    let have = web.shelves.lock().unwrap();
    names.iter().filter_map(|n| have.get(n).cloned()).collect()
}

/// What a search finds besides songs, artists and albums. Kept out of the songs: nothing
/// here can go in the queue.
#[derive(Serialize, Default)]
pub struct Extras {
    pub playlists: Vec<sono_core::ytm::PlaylistHit>,
    /// Long videos (source "youtube", no `stream`), only for a search that wants something long.
    pub mixes: Vec<WebTrack>,
}

#[tauri::command]
pub async fn web_extras(app: AppHandle, query: String) -> Res<Extras> {
    blocking(move || {
        // one of them failing leaves the other
        let (playlists, mixes) = std::thread::scope(|s| {
            let lists = s.spawn(|| sono_core::ytm::search_playlists(&query, 20).unwrap_or_default());
            let mixes = if sono_core::ytm::wants_mix(&query) { sono_core::ytm::search_mixes(&query, 12).unwrap_or_default() } else { Vec::new() };
            (lists.join().unwrap_or_default(), mixes)
        });
        remember_art_of(&app, &mixes);
        let web = app.state::<WebState>();
        let mut seen = web.seen_art.lock().unwrap();
        for p in &playlists {
            if let Some(art) = &p.art {
                seen.insert(format!("ytlist:{}", p.id), art.clone());
            }
        }
        drop(seen);
        Ok(Extras { playlists, mixes })
    })
    .await
}

/// Things to leave on: free mixes that play in Sono itself, and radio stations.
#[derive(Serialize, Default)]
pub struct Lasting {
    pub mixes: Vec<WebTrack>,
    pub stations: Vec<WebTrack>,
}

/// Free long mixes and radio stations for a search (mixes only when it asks for something
/// long, or with `always`: a mood's page wants them either way). With no words: the stations
/// people listen to most.
#[tauri::command]
pub async fn web_lasting(app: AppHandle, query: String, always: bool) -> Res<Lasting> {
    blocking(move || {
        use sono_core::radio;
        if query.trim().is_empty() {
            let stations = radio::popular(24).map_err(fail)?;
            remember_art_of(&app, &stations);
            return Ok(Lasting { mixes: Vec::new(), stations });
        }
        // one of them failing leaves the other
        let l = std::thread::scope(|s| {
            let stations = s.spawn(|| radio::stations(&query, 12).unwrap_or_default());
            let mixes = if always || sono_core::ytm::wants_mix(&query) { radio::mixes(&query, 12).unwrap_or_default() } else { Vec::new() };
            Lasting { mixes, stations: stations.join().unwrap_or_default() }
        });
        remember_art_of(&app, &l.mixes);
        remember_art_of(&app, &l.stations);
        Ok(l)
    })
    .await
}

/// One song in a public playlist: only its name. Saving the playlist (`playlist_import`)
/// is what looks its songs up.
#[derive(Serialize)]
pub struct ListedSong {
    pub title: String,
    pub artist: String,
    pub duration: f64,
}

#[tauri::command]
pub async fn web_playlist(app: AppHandle, id: String) -> Res<Vec<ListedSong>> {
    blocking(move || {
        let (_, _, songs) = sono_core::ytm::playlist_names(&id).map_err(|e| crate::connection::explain(&app, e))?;
        Ok(songs.into_iter().map(|w| ListedSong { title: w.title, artist: w.artist, duration: w.duration }).collect())
    })
    .await
}

#[tauri::command]
pub async fn web_suggest(app: AppHandle, taste: Vec<String>, mix: Option<bool>) -> Res<Found> {
    blocking(move || {
        // "For you": other music goes in between, by who they play most
        let artists = mix.unwrap_or(false).then(|| app.state::<crate::history::History>().top_artists(8));
        let keys = app.state::<WebState>().keys.lock().unwrap().clone();
        offline_check(&app, remember_art(&app, online::suggest(&taste, &keys, artists.as_deref())))
    })
    .await
}

#[tauri::command]
pub fn web_keys_get(web: State<'_, WebState>) -> Keys {
    web.keys.lock().unwrap().clone()
}

#[tauri::command]
pub fn web_keys_set(web: State<'_, WebState>, keys: Keys) -> Res<()> {
    let json = serde_json::to_vec(&keys).map_err(|e| fail(e.to_string()))?;
    write_atomic(&web.keys_path, &json).map_err(|e| fail(format!("couldn't save: {e}")))?;
    sono_core::tidal::set_custom_url(keys.tidal_url.as_deref());
    *web.keys.lock().unwrap() = keys;
    Ok(())
}

/// Open a song's page (to see who made it and its license). Web pages only.
#[tauri::command]
pub fn web_open(url: String) -> Res<()> {
    if !url.starts_with("https://") {
        return Err(fail("Sono only opens web pages"));
    }
    sono_core::update::open_in_browser(&url).map_err(fail)
}

// ---------------------------------------------------------------- playing

#[tauri::command]
/// `whole`: the list was asked for (Play all), not one song in it: songs that can't play are
/// skipped.
pub async fn web_play(app: AppHandle, tracks: Vec<WebTrack>, start: usize, whole: Option<bool>) -> Res<Status> {
    let ticket = crate::state::hush(&app, |st| {
        let web = app.state::<WebState>();
        coming(st, tracks.iter().skip(start).map(|t| Some(play_item(st, &web, t))))
    });
    let items: Res<Vec<QItem>> = blocking({
        let app = app.clone();
        move || {
            let (st, web) = (app.state::<AppState>(), app.state::<WebState>());
            let keys = web.keys.lock().unwrap().clone();
            Ok(tracks
                .iter()
                .enumerate()
                .map(|(i, t)| {
                    if i == start && t.preview && t.mine.is_none() && crate::connection::check(&app)
                        && let Some(full) = full_version(&web, t, &keys)
                    {
                        return web_qitem(&web, &full);
                    }
                    play_item(&st, &web, t)
                })
                .collect())
        }
    })
    .await;
    play_looked_up(app, ticket, items.map(|items| (items, start)), whole.unwrap_or(false)).await
}

/// What to show while a picked song is looked up: the song, and what follows it (not when
/// shuffled: the order isn't known yet).
fn coming(st: &AppState, songs: impl Iterator<Item = Option<QItem>>) -> Vec<QItem> {
    let shuffled = st.queue.lock().unwrap().shuffle;
    songs.flatten().take(if shuffled { 1 } else { 31 }).collect()
}

/// Play what a look-up came back with, unless another song was picked while it ran.
async fn play_looked_up(app: AppHandle, ticket: u64, found: Res<(Vec<QItem>, usize)>, whole: bool) -> Res<Status> {
    let st = app.state::<AppState>();
    if !st.starts.is_current(ticket) {
        return Ok(crate::state::status(&st));
    }
    match found {
        Ok((items, first)) if !items.is_empty() => crate::commands::replace_queue(app.clone(), items, first, whole).await,
        other => {
            crate::state::unhush(&app, ticket);
            Err(other.err().unwrap_or_else(|| fail("none of these songs can play yet")))
        }
    }
}

/// "Play next" or "Add to queue" for online songs.
#[tauri::command]
pub async fn web_queue(app: AppHandle, tracks: Vec<WebTrack>, next: bool) -> Res<Status> {
    let items: Vec<QItem> = {
        let (st, web) = (app.state::<AppState>(), app.state::<WebState>());
        tracks.iter().map(|t| play_item(&st, &web, t)).collect()
    };
    crate::commands::add_to_queue(app, items, next).await
}

// ---------------------------------------------------------------- downloading

#[derive(Serialize)]
pub struct Saved {
    path: PathBuf,
    /// True when it was there already.
    existed: bool,
}

/// Keep a song for good: saved to Music/Sono with its name and cover written in, and added
/// to the library. Only for songs whose artist allows downloads.
#[tauri::command]
pub async fn web_download(app: AppHandle, track: WebTrack) -> Res<Saved> {
    blocking(move || {
        let web = app.state::<WebState>();
        want_again(&web, std::slice::from_ref(&track));
        let keys = web.keys.lock().unwrap().clone();
        // (here already, under another name or from before Sono was reinstalled: nothing to look up)
        if let Some(path) = twin(&web, &track).filter(|p| !p.starts_with(&web.offline_dir)) {
            return Ok(Saved { path, existed: true });
        }
        // a metadata-only catalog entry: download a full copy if a source has one
        let Some(full) = full_version(&web, &track, &keys) else {
            return Err(fail("no full copy of this song was found online"));
        };
        if !full.downloadable {
            return Err(fail("the artist only allows streaming this song, not downloading it"));
        }
        let _claim = Claim::on(&web, &full);
        // (a copy kept inside Sono for a playlist isn't in your library yet: that one's copied)
        let have = local_copy(&web, &full).filter(|p| !p.starts_with(&web.offline_dir));
        let existed = have.is_some();
        let to = match have {
            Some(p) => p,
            None => save_file(&web, &full).map_err(|e| crate::connection::explain(&app, e))?,
        };
        if to.starts_with(&web.music_dir) {
            add_to_library(&app, &web.music_dir, &to)?;
        }
        crate::lyrics::fetch_later(&app, vec![web_qitem(&web, &full)]);
        Ok(Saved { path: to, existed })
    })
    .await
}

/// The full song to download for `t`: itself, or for a 30-second preview the full free copy
/// a library has (looked for now if it hasn't been yet). `None`: no free library has it in
/// full, and Sono never takes songs from anywhere else.
fn full_version(web: &WebState, t: &WebTrack, keys: &Keys) -> Option<WebTrack> {
    if !t.preview && !t.stream.is_empty() {
        return Some(t.clone());
    }
    if let Some(known) = web.full_copies.lock().unwrap().get(&t.id) {
        return known.clone();
    }
    let want = online::Wanted { title: t.title.clone(), artist: t.artist.clone(), album: t.album.clone(), duration: t.duration, isrc: t.isrc.clone() };
    let full = online::find_free(&want, keys).map(|(f, _)| sono_core::catalog::adopt(t, f));
    web.remember_full_copy(&t.id, full.clone());
    full
}

/// Download a song to Music/Sono/Artist/Album with its name and cover written in. A song
/// that's in the cache from playing it is copied from there instead of fetched again.
fn save_file(web: &WebState, t: &WebTrack) -> Result<PathBuf, String> {
    save_file_with(web, t, |u, p| online::download_with_meta(u, Some(&t.title), Some(&t.artist), t.duration, p), |u| online::get(u, &[]).ok())
}

fn save_file_with(web: &WebState, t: &WebTrack, download: impl Fn(&str, &Path) -> Result<(), String>, art: impl Fn(&str) -> Option<Vec<u8>>) -> Result<PathBuf, String> {
    let to = saved_path(web, t);
    if to.is_file() {
        return Ok(to);
    }
    let dir = to.parent().ok_or("no folder for that song")?;
    std::fs::create_dir_all(dir).map_err(|e| format!("couldn't make the folder {} ({e})", dir.display()))?;
    let tmp = to.with_extension("part");
    let cached = cache_path(web, t);
    let kept = offline_path(web, t);
    let copied = [cached, kept].into_iter().chain(twin(web, t).filter(|p| p.extension() == to.extension())).any(|from| from.is_file() && std::fs::copy(from, &tmp).is_ok());
    if !copied
        && let Err(e) = download(&t.stream, &tmp)
    {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    online::tag_file(&tmp, t, t.art.as_deref().and_then(art));
    std::fs::rename(&tmp, &to).map_err(|e| format!("couldn't save the song ({e})"))?;
    Ok(to)
}

/// Sono was installed again, and the songs it downloaded last time are still in Music/Sono:
/// put them back in the library, so they show as downloaded and aren't fetched twice. Only
/// when there's no library yet: someone who took the folder out of theirs keeps it out.
pub fn find_old_downloads(app: &AppHandle) {
    let (st, web) = (app.state::<AppState>(), app.state::<WebState>());
    let _one = st.scanning.lock().unwrap_or_else(|e| e.into_inner());
    let Some(found) = old_downloads(&st.lib_path, &web.music_dir) else { return };
    {
        let mut lib = st.library.lock().unwrap();
        // (something was added while that was reading: leave it be)
        if !lib.tracks.is_empty() || !lib.folders.is_empty() {
            return;
        }
        if found.save(&st.lib_path).is_err() {
            return;
        }
        *lib = found;
    }
    note_library(app);
    let _ = app.emit("sono://library", ());
}

fn old_downloads(lib_path: &Path, music: &Path) -> Option<library::Library> {
    if lib_path.exists() || !music.is_dir() {
        return None;
    }
    let mut lib = library::Library::default();
    lib.add_folder(music.to_path_buf());
    lib.scan();
    (!lib.tracks.is_empty()).then_some(lib)
}

/// Songs saved before 1.4.23 were left without their artist and cover: write them in now.
/// Run once at start, in the background; it only touches Sono's own downloads that still
/// don't say who they're by.
pub fn repair_downloads(app: &AppHandle) {
    let (st, web) = (app.state::<AppState>(), app.state::<WebState>());
    let nameless = |t: &library::Track| t.artist == library::UNKNOWN_ARTIST;
    let known: Vec<WebTrack> = {
        let lists = web.playlists.lock().unwrap();
        let copies = web.full_copies.lock().unwrap();
        lists.iter().flat_map(|p| &p.items).filter_map(|i| i.web.clone()).chain(copies.values().flatten().cloned()).collect()
    };
    let art = |t: &WebTrack| t.art.as_deref().and_then(|u| online::get(u, &[]).ok());
    // kept inside Sono for a downloaded playlist
    for t in &known {
        let path = offline_path(&web, t);
        if path.is_file() && nameless(&library::read_track(&path)) {
            online::tag_file(&path, t, art(t));
            web.art.lock().unwrap().remove(&format!("web:{}", t.id));
        }
    }
    // saved to your music folder
    let todo: Vec<PathBuf> = {
        let lib = st.library.lock().unwrap();
        lib.tracks.iter().filter(|t| nameless(t) && t.path.starts_with(&web.music_dir)).map(|t| t.path.clone()).collect()
    };
    let mut fixed = Vec::new();
    for path in todo {
        let song = known.iter().find(|t| saved_path(&web, t) == path || web.music_dir.join(online::file_name_for(t)) == path).cloned();
        let Some(song) = song.or_else(|| named_by_folder(&web.music_dir, &path)) else { continue };
        let cover = art(&song);
        if cover.is_none() && song.art.is_some() {
            continue; // no internet, probably: another time, with its cover
        }
        online::tag_file(&path, &song, cover);
        let now = library::read_track(&path);
        if !nameless(&now) {
            fixed.push(now);
        }
    }
    if fixed.is_empty() {
        return;
    }
    {
        let _one = st.scanning.lock().unwrap_or_else(|e| e.into_inner());
        let mut lib = st.library.lock().unwrap();
        for t in &fixed {
            if let Some(old) = lib.tracks.iter_mut().find(|x| x.id == t.id) {
                *old = t.clone();
            }
        }
        let _ = lib.save(&st.lib_path);
    }
    note_library(app);
    st.covers.lock().unwrap().clear();
    let _ = rename_in_playlists(app, &fixed);
    let _ = app.emit("sono://library", ());
}

/// Who a download is by, going by where it was put: Music/Sono/Artist/Album/Title, or (older
/// ones) "Artist - Title" loose in Music/Sono.
fn named_by_folder(music: &Path, path: &Path) -> Option<WebTrack> {
    let parts: Vec<String> = path.strip_prefix(music).ok()?.with_extension("").iter().map(|p| p.to_string_lossy().into_owned()).collect();
    let (artist, album, title) = match parts.as_slice() {
        [artist, album, title] => (artist.clone(), if album == "Singles" { String::new() } else { album.clone() }, title.clone()),
        [name] => {
            let w = online::split_artist_title(name, "");
            (w.artist, String::new(), w.title)
        }
        _ => return None,
    };
    (!artist.is_empty() && artist != "Unknown artist").then(|| WebTrack { title, artist, album, ..Default::default() })
}

/// What became of one song asked to be downloaded.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Got {
    /// Saved to your music folder and library.
    Saved,
    /// The artist only allows streaming: kept inside Sono for offline instead.
    Kept,
    /// No free library has it in full.
    NoFreeCopy,
}

/// Download one song the way that fits it: a full free copy saved to your library, kept
/// inside Sono when its artist only allows streaming, or nothing when no free library has
/// it in full. Songs you already have count as done.
fn fetch_song(app: &AppHandle, web: &WebState, t: &WebTrack, keys: &Keys) -> Result<Got, String> {
    if t.mine.is_some() {
        return Ok(Got::Saved);
    }
    // (two playlists often share songs: only one of them fetches each)
    let _claim = Claim::on(web, t);
    if twin(web, t).is_some_and(|p| !p.starts_with(&web.offline_dir)) {
        return Ok(Got::Saved);
    }
    let Some(full) = full_version(web, t, keys) else { return Ok(Got::NoFreeCopy) };
    if full.downloadable {
        let path = save_file(web, &full)?;
        add_to_library(app, &web.music_dir, &path).map_err(|e| e.message)?;
        crate::lyrics::fetch_later(app, vec![web_qitem(web, &full)]);
        Ok(Got::Saved)
    } else {
        keep_song(web, &full)?;
        crate::lyrics::fetch_later(app, vec![web_qitem(web, &full)]);
        Ok(Got::Kept)
    }
}

/// Every song Sono downloaded: in your music folder, or kept inside Sono for a playlist.
pub fn downloaded_songs(app: &AppHandle) -> Vec<QItem> {
    let (st, web) = (app.state::<AppState>(), app.state::<WebState>());
    let mut all: Vec<QItem> = st.library.lock().unwrap().tracks.iter().filter(|t| t.path.starts_with(&web.music_dir)).cloned().map(local_qitem).collect();
    let lists: Vec<Playlist> = web.playlists_snapshot().into_iter().filter(|p| p.offline).collect();
    all.extend(lists.iter().flat_map(web_songs).map(|t| web_qitem(&web, &as_full(&web, &t))).filter(|q| q.path.starts_with(&web.offline_dir)));
    all
}

/// How a batch of downloads is going ("sono://downloads").
#[derive(Clone, Debug, Serialize, Default, PartialEq)]
pub struct Batch {
    pub job: String,
    pub total: usize,
    pub done: usize,
    /// Saved to your music folder.
    pub saved: usize,
    /// Kept inside Sono (the artist only allows streaming).
    pub kept: usize,
    /// No free library has them in full.
    pub none: usize,
    /// Couldn't be fetched just now (the connection, usually).
    pub failed: usize,
    pub running: bool,
}

/// Download many songs at once (a search's results, an album, an artist's songs) in the
/// background, a few at a time. "sono://downloads" events say how it's going; the last one
/// (running false) is the summary. Returns the batch's id.
#[tauri::command]
pub fn web_download_all(app: AppHandle, tracks: Vec<WebTrack>) -> Res<String> {
    if !crate::connection::check(&app) {
        return Err(crate::connection::offline());
    }
    let job = new_id();
    let mut seen = HashSet::new();
    let tracks: Vec<WebTrack> = tracks.into_iter().filter(|t| seen.insert(t.id.clone())).collect();
    let (app2, id) = (app.clone(), job.clone());
    std::thread::spawn(move || {
        let web = app2.state::<WebState>();
        want_again(&web, &tracks);
        let keys = web.keys.lock().unwrap().clone();
        let batch = Mutex::new(Batch { job: id, total: tracks.len(), running: true, ..Default::default() });
        let _ = app2.emit("sono://downloads", batch.lock().unwrap().clone());
        let next = AtomicUsize::new(0);
        std::thread::scope(|scope| {
            for _ in 0..3.min(tracks.len()) {
                scope.spawn(|| {
                    while let Some(t) = tracks.get(next.fetch_add(1, Ordering::SeqCst)) {
                        if sono_core::net::blocked() {
                            break;
                        }
                        let got = fetch_song(&app2, &web, t, &keys);
                        if got == Ok(Got::Kept) {
                            let full = web.full_copy(t).unwrap_or_else(|| t.clone());
                            let _ = remember_kept(&web, &full.id);
                        }
                        let mut b = batch.lock().unwrap();
                        b.done += 1;
                        match got {
                            Ok(Got::Saved) => b.saved += 1,
                            Ok(Got::Kept) => b.kept += 1,
                            Ok(Got::NoFreeCopy) => b.none += 1,
                            Err(_) => b.failed += 1,
                        }
                        let _ = app2.emit("sono://downloads", b.clone());
                    }
                });
            }
        });
        let mut b = batch.into_inner().unwrap();
        b.running = false;
        let _ = app2.emit("sono://downloads", b);
    });
    Ok(job)
}

/// Songs whose tags were edited show their new names in playlists too.
pub fn rename_in_playlists(app: &AppHandle, changed: &[library::Track]) -> Res<()> {
    let web = app.state::<WebState>();
    let mut any = false;
    {
        let mut all = web.playlists.lock().unwrap();
        for item in all.iter_mut().flat_map(|p| &mut p.items) {
            if let Some(t) = item.local.as_ref().and_then(|p| changed.iter().find(|t| &t.path == p)) {
                item.title = t.title.clone();
                item.artist = t.artist.clone();
                item.album = t.album.clone();
                any = true;
            }
        }
    }
    if any { web.save_playlists() } else { Ok(()) }
}

/// Put one new file into the library (and its folder into the library's folders), without
/// rescanning everything.
fn add_to_library(app: &AppHandle, folder: &Path, file: &Path) -> Res<()> {
    let st = app.state::<AppState>();
    let track = library::read_track(file);
    let (title, here) = (track.title.clone(), Here { artist: track.artist.clone(), duration: track.duration, path: track.path.clone() });
    let _one = st.scanning.lock().unwrap_or_else(|e| e.into_inner());
    let mut lib = st.library.lock().unwrap();
    if !lib.folders.iter().any(|f| folder.starts_with(f)) {
        lib.folders.push(folder.to_path_buf());
    }
    if !lib.tracks.iter().any(|t| t.id == track.id) {
        lib.tracks.push(track);
        lib.tracks.sort_by_cached_key(|t| (t.artist.to_lowercase(), t.album.to_lowercase(), t.disc, t.track_no, t.title.to_lowercase()));
    }
    lib.save(&st.lib_path).map_err(|e| fail(format!("couldn't save the library: {e}")))?;
    drop(lib);
    add_here(&mut app.state::<WebState>().here.lock().unwrap(), &title, here);
    st.covers.lock().unwrap().clear();
    Ok(())
}

// ---------------------------------------------------------------- cipher

/// Get an online song ready for the Cipher screen, so you can look inside it or hide a
/// message in it without downloading it to your library first. It goes into the same
/// cache songs play from (if it's been played, it's already there) and the path comes
/// back, ready to open like any file.
///
/// Looking inside works for every song. Hiding a message makes a new copy of the song,
/// so that's only for songs whose artist allows keeping a copy.
#[tauri::command]
pub async fn web_cipher_fetch(app: AppHandle, track: WebTrack, hide: bool) -> Res<PathBuf> {
    if hide && !track.downloadable {
        return Err(fail("the artist only allows streaming this song, so Sono can't make a copy of it with a message inside. You can still look inside it"));
    }
    blocking(move || {
        let path = cache_path(&app.state::<WebState>(), &track);
        fetch_for_cipher(&path, &track.stream, online::download).map_err(|e| if path.exists() { e } else { crate::connection::explain(&app, e.message) })?;
        Ok(path)
    })
    .await
}

/// Fetch into the cache under a name of its own, then move it into place: the player
/// may be fetching the same song right now, and the two mustn't write the same file.
fn fetch_for_cipher(path: &Path, url: &str, download: impl Fn(&str, &Path) -> Result<(), String>) -> Res<()> {
    if path.exists() {
        return fetch_if_needed(path, Some(url)).map_err(fail);
    }
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "song.mp3".into());
    let tmp = path.with_file_name(format!("cipher-{}-{name}", std::process::id()));
    download(url, &tmp).map_err(fail)?;
    if path.exists() {
        let _ = std::fs::remove_file(&tmp);
        Ok(())
    } else {
        std::fs::rename(&tmp, path).map_err(|e| fail(format!("couldn't save the song ({e})")))
    }
}

/// Where Hide should offer to save a track that came from the stream cache: your Music/Sono
/// folder, since the cache gets cleared out. `None` for every other track.
pub fn out_dir_for(app: &AppHandle, carrier: &Path) -> Option<PathBuf> {
    let web = app.state::<WebState>();
    if !carrier.starts_with(&web.cache_dir) {
        return None;
    }
    let _ = std::fs::create_dir_all(&web.music_dir);
    Some(web.music_dir.clone())
}

// ---------------------------------------------------------------- playlists

#[tauri::command]
pub fn playlists_get(st: State<'_, AppState>, web: State<'_, WebState>) -> Vec<Playlist> {
    if upgrade_playlists(&st, &web) {
        let _ = web.save_playlists();
    }
    web.playlists.lock().unwrap().clone()
}

/// One playlist's songs, for showing them as they're found: without every other playlist and
/// its pictures.
#[tauri::command]
pub fn playlist_songs(st: State<'_, AppState>, web: State<'_, WebState>, id: String) -> Option<Vec<PItem>> {
    if upgrade_playlists(&st, &web) {
        let _ = web.save_playlists();
    }
    web.playlists.lock().unwrap().iter().find(|p| p.id == id).map(|p| p.items.clone())
}

/// Playlist songs that were only previews (or not found) play your own file of the song
/// once it's in your library, or a full free copy a search has found for it since.
/// Returns whether anything changed.
fn upgrade_playlists(st: &AppState, web: &WebState) -> bool {
    let mut all = web.playlists.lock().unwrap();
    if !all.iter().any(|p| p.items.iter().any(lacking)) {
        return false;
    }
    let lib = st.library.lock().unwrap();
    let mut changed = false;
    for item in all.iter_mut().flat_map(|p| p.items.iter_mut()).filter(|i| lacking(i)) {
        let probe = item.web.clone().unwrap_or_else(|| WebTrack {
            title: item.title.clone(),
            artist: item.artist.clone(),
            duration: item.duration,
            ..Default::default()
        });
        if let Some(lt) = own_copy(&lib.tracks, &probe) {
            item.local = Some(lt.path.clone());
            item.sure = Some(1.0);
            changed = true;
        } else if let Some(full) = web.full_copy(&probe) {
            item.web = Some(full);
            changed = true;
        }
    }
    changed
}

fn now_secs() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

fn new_id() -> String {
    library::id_of(&format!("{:?}{}", std::time::SystemTime::now(), std::process::id()))
}

/// The pictures a playlist can go back to once `now` is its picture.
fn old_pictures(before: &Playlist, now: Option<&str>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for p in before.picture.iter().chain(&before.pictures) {
        if Some(p.as_str()) != now && !out.contains(p) {
            out.push(p.clone());
        }
    }
    out.truncate(4); // (they're all in playlists.json)
    out
}

/// Create a playlist (empty id) or replace one with the same id.
#[tauri::command]
pub fn playlist_save(web: State<'_, WebState>, mut playlist: Playlist) -> Res<Vec<Playlist>> {
    if playlist.name.trim().is_empty() {
        playlist.name = "New playlist".into();
    }
    if playlist.picture.as_ref().is_some_and(|p| !p.starts_with("data:image/")) {
        playlist.picture = None;
    }
    {
        let mut all = web.playlists.lock().unwrap();
        if playlist.id.is_empty() {
            playlist.id = new_id();
            playlist.created = now_secs();
            all.insert(0, playlist);
        } else if let Some(p) = all.iter_mut().find(|p| p.id == playlist.id) {
            // (only Download / Remove download change this)
            playlist.offline = p.offline;
            playlist.pictures = old_pictures(p, playlist.picture.as_deref());
            playlist.repeats = p.repeats;
            *p = playlist;
        } else {
            all.insert(0, playlist);
        }
    }
    web.save_playlists()?;
    Ok(web.playlists.lock().unwrap().clone())
}

#[tauri::command]
pub fn playlist_delete(web: State<'_, WebState>, id: String) -> Res<Vec<Playlist>> {
    let gone = web.playlists.lock().unwrap().iter().find(|p| p.id == id).cloned();
    web.playlists.lock().unwrap().retain(|p| p.id != id);
    web.save_playlists()?;
    if let Some(p) = gone.filter(|p| p.offline) {
        forget_unneeded(&web, &p);
    }
    Ok(web.playlists.lock().unwrap().clone())
}

/// Liked songs: a playlist with an id of its own (the same one as in liked.ts), made when the
/// first song is liked.
const LIKED: &str = "liked";

/// Put songs in Liked songs, or take them out.
#[tauri::command]
pub fn songs_like(app: AppHandle, web: State<'_, WebState>, songs: Vec<PItem>, on: bool) -> Res<Vec<Playlist>> {
    let liked: Vec<WebTrack> = songs.iter().filter_map(|s| s.web.clone()).collect();
    let download = {
        let mut all = web.playlists.lock().unwrap();
        like(&mut all, songs, on);
        on && all.iter().any(|p| p.id == LIKED && p.offline)
    };
    web.save_playlists()?;
    if download {
        want_again(&web, &liked);
        start_download(&app, LIKED);
    }
    Ok(web.playlists.lock().unwrap().clone())
}

/// Newly liked songs go on top, in the order they came; the ones in there already stay put.
fn like(all: &mut Vec<Playlist>, songs: Vec<PItem>, on: bool) {
    let same = |a: &PItem, b: &PItem| (a.local.is_some() && a.local == b.local) || (a.web.is_some() && a.web.as_ref().map(|w| &w.id) == b.web.as_ref().map(|w| &w.id));
    let at = all.iter().position(|p| p.id == LIKED);
    if !on {
        if let Some(i) = at {
            all[i].items.retain(|x| !songs.iter().any(|s| same(s, x) || (x.local.is_none() && x.web.is_none() && x.title == s.title && x.artist == s.artist)));
        }
        return;
    }
    let i = at.unwrap_or_else(|| {
        all.push(Playlist { id: LIKED.into(), name: "Liked songs".into(), icon: "❤️".into(), created: now_secs(), ..Default::default() });
        all.len() - 1
    });
    let mut items: Vec<PItem> = Vec::new();
    for s in songs {
        if !all[i].items.iter().chain(&items).any(|x| same(&s, x)) {
            items.push(s);
        }
    }
    items.append(&mut all[i].items);
    all[i].items = items;
}

/// Add songs to the end of a playlist. A downloaded playlist downloads them too.
#[tauri::command]
pub fn playlist_add(app: AppHandle, web: State<'_, WebState>, st: State<'_, AppState>, id: String, local_ids: Vec<String>, tracks: Vec<WebTrack>) -> Res<Vec<Playlist>> {
    let mut new: Vec<PItem> = {
        let lib = st.library.lock().unwrap();
        lib.tracks_by_ids(&local_ids)
            .into_iter()
            .map(|t| PItem {
                title: t.title.clone(),
                artist: t.artist.clone(),
                album: t.album.clone(),
                duration: t.duration,
                local: Some(t.path.clone()),
                ..Default::default()
            })
            .collect()
    };
    let added = tracks.clone();
    new.extend(tracks.into_iter().map(|t| PItem {
        title: t.title.clone(),
        artist: t.artist.clone(),
        album: t.album.clone(),
        duration: t.duration,
        web: Some(t),
        ..Default::default()
    }));
    {
        let mut all = web.playlists.lock().unwrap();
        let p = all.iter_mut().find(|p| p.id == id).ok_or_else(|| fail("that playlist is gone"))?;
        p.items.extend(new);
    }
    web.save_playlists()?;
    if web.playlists.lock().unwrap().iter().any(|p| p.id == id && p.offline) {
        want_again(&web, &added);
        start_download(&app, &id);
    }
    Ok(web.playlists.lock().unwrap().clone())
}

/// What a playlist entry plays as, if it can play at all.
fn playable(st: &AppState, web: &WebState, item: &PItem) -> Option<QItem> {
    if let Some(path) = &item.local {
        if !path.exists() {
            return None;
        }
        let lib = st.library.lock().unwrap();
        let t = lib.tracks.iter().find(|t| &t.path == path).cloned().unwrap_or_else(|| library::read_track(path));
        return Some(local_qitem(t));
    }
    let w = item.web.as_ref()?;
    let q = play_item(st, web, w);
    (q.url.is_none() || !w.stream.is_empty() || q.id != w.id).then_some(q)
}

/// Play a playlist from song `start` (its place in the playlist). Songs that can't play
/// (not found online, or a file that's gone) are left out.
#[tauri::command]
pub async fn playlist_play(app: AppHandle, id: String, start: usize, whole: Option<bool>) -> Res<Status> {
    let whole = whole.unwrap_or(false);
    let ticket = crate::state::hush(&app, |st| {
        let web = app.state::<WebState>();
        let items: Vec<PItem> = web.playlists.lock().unwrap().iter().find(|p| p.id == id).map(|p| p.items.iter().skip(start).take(40).cloned().collect()).unwrap_or_default();
        coming(st, items.iter().map(|i| playable(st, &web, i)))
    });
    let found = blocking({
        let app = app.clone();
        move || {
            let st = app.state::<AppState>();
            let web = app.state::<WebState>();
            let keys = web.keys.lock().unwrap().clone();
            let all = web.playlists.lock().unwrap().clone();
            let p = all.iter().find(|p| p.id == id).ok_or_else(|| fail("that playlist is gone"))?;
            let mut first = 0;
            let mut items = Vec::new();
            for (i, it) in p.items.iter().enumerate() {
                let q = if i == start && it.local.is_none() && crate::connection::check(&app)
                    && let Some(w) = it.web.as_ref().filter(|w| w.preview && w.mine.is_none())
                    && let Some(full) = full_version(&web, w, &keys)
                {
                    Some(web_qitem(&web, &full))
                } else {
                    playable(&st, &web, it)
                };
                if let Some(q) = q {
                    if i < start {
                        first += 1;
                    }
                    items.push(q);
                } else if i == start && !whole {
                    // (not the one after it: that's another song)
                    return Err(fail(format!("“{}” can't play: it wasn't found, or its file is gone", it.title)));
                }
            }
            Ok((items, first))
        }
    })
    .await;
    play_looked_up(app, ticket, found, whole).await
}

/// Line up some of a playlist's songs (by their places in it), in the playlist's order. Songs
/// that can't play are left out.
#[tauri::command]
pub async fn playlist_queue(app: AppHandle, id: String, places: Vec<usize>, next: bool) -> Res<Status> {
    let items: Vec<QItem> = {
        let (st, web) = (app.state::<AppState>(), app.state::<WebState>());
        let p = web.playlists_snapshot().into_iter().find(|p| p.id == id).ok_or_else(|| fail("that playlist is gone"))?;
        places.iter().filter_map(|&i| p.items.get(i)).filter_map(|i| playable(&st, &web, i)).collect()
    };
    if items.is_empty() {
        return Err(fail("none of those songs can play"));
    }
    crate::commands::add_to_queue(app, items, next).await
}

// ---------------------------------------------------------------- downloaded playlists

/// How far along a playlist's download is: `done` of its `total` online songs are kept,
/// `failed` couldn't be fetched this time (they're tried again next time).
#[derive(Clone, Debug, Serialize, Default, PartialEq)]
pub struct OfflineProgress {
    pub id: String,
    pub done: usize,
    pub total: usize,
    pub failed: usize,
    /// No free library has these in full (previews, and songs not found at all): they
    /// can't be downloaded.
    pub none: usize,
    /// Songs that were in your library to begin with (not counted in the numbers above).
    pub local: usize,
    /// Still fetching songs.
    pub running: bool,
}

/// The online songs of a playlist (each once), previews included.
fn web_songs(p: &Playlist) -> Vec<WebTrack> {
    let mut seen = HashSet::new();
    p.items.iter().filter(|i| i.local.is_none()).filter_map(|i| i.web.clone()).filter(|t| t.source != "radio" && seen.insert(t.id.clone())).collect()
}

/// The song that actually gets downloaded for `t`: the full copy found for a preview.
fn as_full(web: &WebState, t: &WebTrack) -> WebTrack {
    web.full_copy(t).unwrap_or_else(|| t.clone())
}

/// Whether there's nothing to download for this song: a preview no free library has in
/// full (once that's been looked into).
fn no_free_copy(web: &WebState, t: &WebTrack) -> bool {
    (t.preview || t.stream.is_empty()) && t.mine.is_none() && matches!(web.full_copies.lock().unwrap().get(&t.id), Some(None))
}

fn have_copy(web: &WebState, t: &WebTrack) -> bool {
    t.mine.is_some() || twin(web, t).is_some() || local_copy(web, &as_full(web, t)).is_some_and(|_| !as_full(web, t).preview)
}

fn progress_of(web: &WebState, id: &str, failed: usize) -> Option<OfflineProgress> {
    let p = web.playlists.lock().unwrap().iter().find(|p| p.id == id && p.offline).cloned()?;
    Some(count_songs(web, &p, failed))
}

fn count_songs(web: &WebState, p: &Playlist, failed: usize) -> OfflineProgress {
    let songs = web_songs(p);
    let not_found = p.items.iter().filter(|i| i.local.is_none() && i.web.is_none()).count();
    let local = p.items.iter().filter(|i| i.local.as_ref().is_some_and(|f| f.is_file())).count();
    let done = songs.iter().filter(|t| have_copy(web, t)).count();
    // (known by name only counts as not found, as on screen; a download still looks for it)
    let nowhere = |t: &WebTrack| no_free_copy(web, t) || (t.stream.is_empty() && web.full_copy(t).is_none());
    let none = not_found + songs.iter().filter(|t| !have_copy(web, t) && nowhere(t)).count();
    let running = web.jobs.lock().unwrap().contains(&p.id);
    OfflineProgress { id: p.id.clone(), done, total: songs.len() + not_found, failed, none, local, running }
}

/// Keep one online song in full for offline. Nothing to do if you already have a copy.
/// A song that's in the cache from playing it is copied from there instead of fetched again.
fn keep_song(web: &WebState, t: &WebTrack) -> Result<(), String> {
    keep_song_with(web, t, |u, p| online::download_with_meta(u, Some(&t.title), Some(&t.artist), t.duration, p), |u| online::get(u, &[]).ok())
}

fn keep_song_with(web: &WebState, t: &WebTrack, download: impl Fn(&str, &Path) -> Result<(), String>, art: impl Fn(&str) -> Option<Vec<u8>>) -> Result<(), String> {
    if local_copy(web, t).is_some() {
        return Ok(());
    }
    let to = offline_path(web, t);
    let dir = to.parent().ok_or("no folder for that song")?;
    std::fs::create_dir_all(dir).map_err(|e| format!("couldn't make room for the song ({e})"))?;
    let tmp = to.with_extension("part");
    let cached = cache_path(web, t);
    let copied = cached.is_file() && std::fs::copy(&cached, &tmp).is_ok();
    if !copied
        && let Err(e) = download(&t.stream, &tmp)
    {
        let _ = std::fs::remove_file(&tmp);
        let _ = std::fs::remove_dir(dir);
        return Err(e);
    }
    // its name and cover go inside, so the lock screen and the library show them offline
    let cover = t.art.as_deref().and_then(art);
    online::tag_file(&tmp, t, cover);
    std::fs::rename(&tmp, &to).map_err(|e| format!("couldn't save the song ({e})"))?;
    add_here(&mut web.here.lock().unwrap(), &t.title, Here { artist: t.artist.clone(), duration: t.duration, path: to });
    Ok(())
}

/// Whether a kept song is still wanted: by a downloaded playlist (one that has the same song
/// under another id counts too: it plays this copy), or saved on its own.
fn still_needed(web: &WebState, id: &str) -> bool {
    folder_needed(web, &web.offline_dir.join(library::id_of(id)))
}

/// The same for the folder a kept song sits in.
fn folder_needed(web: &WebState, dir: &Path) -> bool {
    let is = |id: &str| web.offline_dir.join(library::id_of(id)) == dir;
    if web.kept.lock().unwrap().iter().any(|k| is(k)) {
        return true;
    }
    let songs: Vec<WebTrack> = web.playlists.lock().unwrap().iter().filter(|p| p.offline).flat_map(web_songs).collect();
    songs.iter().any(|w| is(&w.id) || is(&as_full(web, w).id) || twin(web, w).is_some_and(|p| p.starts_with(dir)))
}

/// Delete the kept copies of a playlist's songs that nothing else wants any more. (Songs
/// saved to your music folder are yours now, and stay.)
fn forget_unneeded(web: &WebState, p: &Playlist) {
    for t in web_songs(p).iter().map(|t| as_full(web, t)) {
        // its own copy, or the one it shared with another playlist
        let own = web.offline_dir.join(library::id_of(&t.id));
        let shared = twin(web, &t).filter(|p| p.starts_with(&web.offline_dir)).and_then(|p| p.parent().map(Path::to_path_buf));
        for dir in [Some(own), shared].into_iter().flatten() {
            if !folder_needed(web, &dir) {
                let _ = std::fs::remove_dir_all(dir);
            }
        }
    }
}

/// Fetch every song of a downloaded playlist that isn't kept yet, in the background,
/// telling the interface how far along it is ("sono://offline"). Only one at a time per
/// playlist: asking again while it runs does nothing (songs added meanwhile are picked up
/// before it ends). With no internet it stops; it's asked again when the internet's back.
fn start_download(app: &AppHandle, id: &str) {
    let web = app.state::<WebState>();
    if !web.jobs.lock().unwrap().insert(id.to_string()) {
        return;
    }
    let (app, id) = (app.clone(), id.to_string());
    std::thread::spawn(move || {
        let web = app.state::<WebState>();
        let tell = |failed: usize| {
            if let Some(p) = progress_of(&web, &id, failed) {
                let _ = app.emit("sono://offline", p);
            }
        };
        let mut tried: HashSet<String> = HashSet::new();
        let failed = AtomicUsize::new(0);
        loop {
            let todo: Vec<WebTrack> = {
                let all = web.playlists.lock().unwrap();
                let Some(p) = all.iter().find(|p| p.id == id && p.offline) else { break };
                web_songs(p).into_iter().filter(|t| !tried.contains(&t.id) && !have_copy(&web, t) && !no_free_copy(&web, t) && !was_let_go(&web, t)).collect()
            };
            if todo.is_empty() {
                break;
            }
            if !crate::connection::check(&app) {
                break;
            }
            tell(failed.load(Ordering::SeqCst));
            tried.extend(todo.iter().map(|t| t.id.clone()));
            let keys = web.keys.lock().unwrap().clone();
            let next = AtomicUsize::new(0);
            std::thread::scope(|scope| {
                for _ in 0..3.min(todo.len()) {
                    scope.spawn(|| loop {
                        if sono_core::net::blocked() {
                            break;
                        }
                        let i = next.fetch_add(1, Ordering::SeqCst);
                        let Some(t) = todo.get(i) else { break };
                        // Remove download pressed meanwhile: stop
                        if !web.playlists.lock().unwrap().iter().any(|p| p.id == id && p.offline) {
                            break;
                        }
                        // free songs land in your music folder (Artist/Album), streaming-only
                        // ones inside Sono, previews only if a free library has them in full
                        match fetch_song(&app, &web, t, &keys) {
                            Ok(Got::Kept) => {
                                let full = as_full(&web, t);
                                if !still_needed(&web, &full.id) {
                                    let _ = std::fs::remove_dir_all(web.offline_dir.join(library::id_of(&full.id)));
                                }
                            }
                            Ok(_) => {}
                            Err(_) => {
                                failed.fetch_add(1, Ordering::SeqCst);
                            }
                        }
                        tell(failed.load(Ordering::SeqCst));
                    });
                }
            });
        }
        web.jobs.lock().unwrap().remove(&id);
        tell(failed.load(Ordering::SeqCst));
    });
}

/// Download a playlist: every online song in it is kept in full, so it plays with no
/// internet. Runs in the background; "sono://offline" events say how far along it is.
/// Calling it again for a downloaded playlist fetches whatever's still missing. `resume`: Sono
/// is carrying on by itself, so songs that were deleted stay deleted.
#[tauri::command]
pub fn playlist_download(app: AppHandle, web: State<'_, WebState>, id: String, resume: Option<bool>) -> Res<Vec<Playlist>> {
    let songs = {
        let mut all = web.playlists.lock().unwrap();
        let p = all.iter_mut().find(|p| p.id == id).ok_or_else(|| fail("that playlist is gone"))?;
        p.offline = true;
        web_songs(p)
    };
    if !resume.unwrap_or(false) {
        want_again(&web, &songs);
    }
    web.save_playlists()?;
    if !crate::connection::check(&app) {
        // it's marked, and fetched once the internet's back
        return Err(crate::connection::offline());
    }
    start_download(&app, &id);
    Ok(web.playlists.lock().unwrap().clone())
}

/// Remove a playlist's download: the songs only it wanted are deleted, freeing the room.
/// The playlist itself stays, and still plays online.
#[tauri::command]
pub fn playlist_undownload(web: State<'_, WebState>, id: String) -> Res<Vec<Playlist>> {
    let p = {
        let mut all = web.playlists.lock().unwrap();
        let p = all.iter_mut().find(|p| p.id == id).ok_or_else(|| fail("that playlist is gone"))?;
        p.offline = false;
        p.clone()
    };
    web.save_playlists()?;
    forget_unneeded(&web, &p);
    Ok(web.playlists.lock().unwrap().clone())
}

/// How far along every downloaded playlist is.
#[tauri::command]
pub fn playlists_offline(web: State<'_, WebState>) -> Vec<OfflineProgress> {
    let ids: Vec<String> = web.playlists.lock().unwrap().iter().filter(|p| p.offline).map(|p| p.id.clone()).collect();
    ids.iter().filter_map(|id| progress_of(&web, id, 0)).collect()
}

/// How many of a playlist's songs are on this device already, downloaded playlist or not.
#[tauri::command]
pub async fn playlist_count(app: AppHandle, id: String) -> Res<OfflineProgress> {
    blocking(move || {
        let web = app.state::<WebState>();
        let p = web.playlists_snapshot().into_iter().find(|p| p.id == id).ok_or_else(|| fail("that playlist is gone"))?;
        Ok(count_songs(&web, &p, 0))
    })
    .await
}

/// "Save for offline" on one song, for songs whose artist only allows streaming (songs you
/// can download are saved to your library with Download instead). Kept inside the app.
#[tauri::command]
pub async fn web_keep(app: AppHandle, track: WebTrack) -> Res<()> {
    blocking(move || {
        let web = app.state::<WebState>();
        want_again(&web, std::slice::from_ref(&track));
        let _claim = Claim::on(&web, &track);
        keep_song(&web, &track).map_err(|e| crate::connection::explain(&app, e))?;
        crate::lyrics::fetch_later(&app, vec![web_qitem(&web, &track)]);
        remember_kept(&web, &track.id)
    })
    .await
}

/// Note a song as saved for offline on its own (so removing a playlist's download keeps it).
fn remember_kept(web: &WebState, id: &str) -> Res<()> {
    let mut kept = web.kept.lock().unwrap();
    if !kept.iter().any(|k| k == id) {
        kept.push(id.to_string());
    }
    let json = serde_json::to_vec(&*kept).map_err(|e| fail(e.to_string()))?;
    write_atomic(&web.kept_path, &json).map_err(|e| fail(format!("couldn't save that ({e})")))
}

/// Undo "Save for offline" on one song (a downloaded playlist that has it keeps it).
#[tauri::command]
pub fn web_unkeep(web: State<'_, WebState>, id: String) -> Res<()> {
    let json = {
        let mut kept = web.kept.lock().unwrap();
        kept.retain(|k| k != &id);
        serde_json::to_vec(&*kept).map_err(|e| fail(e.to_string()))?
    };
    write_atomic(&web.kept_path, &json).map_err(|e| fail(format!("couldn't save that ({e})")))?;
    if !still_needed(&web, &id) {
        let _ = std::fs::remove_dir_all(web.offline_dir.join(library::id_of(&id)));
    }
    Ok(())
}

// ---------------------------------------------------------------- deleting songs

/// Files of an online song that Sono saved itself, so they can be deleted. Your own music
/// isn't among them, even when it's the same song.
fn own_copies(web: &WebState, own: &Path, t: &WebTrack) -> Vec<PathBuf> {
    let t = as_full(web, t);
    let mut all: Vec<PathBuf> = Vec::new();
    for p in [saved_path(web, &t), web.music_dir.join(online::file_name_for(&t)), offline_path(web, &t)].into_iter().chain(twin(web, &t)) {
        if !all.contains(&p) && p.is_file() && is_ours(web, own, &p) {
            all.push(p);
        }
    }
    all
}

fn is_ours(web: &WebState, own: &Path, p: &Path) -> bool {
    crate::phone::is_inside(p, own) || crate::phone::is_inside(p, &web.offline_dir)
}

/// The same for each of these songs, for the menu to know whether there's something to delete.
#[tauri::command]
pub async fn web_copies(app: AppHandle, tracks: Vec<WebTrack>) -> Res<Vec<Vec<PathBuf>>> {
    blocking(move || {
        let (web, own) = (app.state::<WebState>(), crate::phone::own_music(&app));
        Ok(tracks.iter().map(|t| own_copies(&web, &own, t)).collect())
    })
    .await
}

/// What's left after deleting songs.
#[derive(Serialize)]
pub struct AfterDelete {
    library: crate::commands::LibraryView,
    playlists: Vec<Playlist>,
    kept: Vec<String>,
    /// Files that couldn't be deleted, and why.
    failed: Vec<String>,
}

/// Delete songs Sono saved itself, by their files, for good. They leave the queue (the next one
/// plays on if one of them was playing) and the library; playlists keep them, and play them
/// online if they can. Refuses anything Sono didn't save: your other files are never touched.
#[tauri::command]
pub async fn songs_delete(app: AppHandle, paths: Vec<PathBuf>) -> Res<AfterDelete> {
    blocking(move || {
        let (st, web) = (app.state::<AppState>(), app.state::<WebState>());
        let own = crate::phone::own_music(&app);
        if paths.is_empty() || !paths.iter().all(|p| is_ours(&web, &own, p)) {
            return Err(fail("Sono only deletes songs it saved itself"));
        }
        let songs: Vec<Gone> = {
            let known = st.library.lock().unwrap().tracks.iter().filter(|t| paths.contains(&t.path)).cloned().collect::<Vec<_>>();
            let read = |p: &PathBuf| known.iter().find(|t| &t.path == p).cloned().unwrap_or_else(|| library::read_track(p));
            paths.iter().map(read).map(|t| Gone { title: t.title, artist: t.artist, duration: t.duration }).collect()
        };
        let files = with_kept_copies(&web, paths.clone(), &songs);
        // (first, so a playlist that's downloading now doesn't fetch them right back)
        let_go(&web, &songs);
        let play_on = crate::state::leave_files(&app, &files.iter().cloned().collect());
        let (gone, failed) = delete_files(&web, &own, files);
        if !failed.is_empty() {
            let here = |g: &Gone| paths.iter().zip(&songs).any(|(p, s)| s == g && !gone.contains(p));
            web.let_go.lock().unwrap().retain(|g| !here(g));
            save_let_go(&web, &web.let_go.lock().unwrap());
        }

        {
            let _one = st.scanning.lock().unwrap_or_else(|e| e.into_inner());
            let mut lib = st.library.lock().unwrap();
            lib.tracks.retain(|t| !gone.contains(&t.path));
            lib.save(&st.lib_path).map_err(|e| fail(format!("couldn't save the library: {e}")))?;
        }
        note_library(&app);
        st.covers.lock().unwrap().clear();
        let lost = leave_playlists(&mut web.playlists.lock().unwrap(), &gone);
        web.save_playlists()?;
        find_online(&app, lost);
        if let Some(at) = play_on {
            // (opening it can take a while when it's an online one)
            let app = app.clone();
            std::thread::spawn(move || crate::state::start(&app, at));
        }
        Ok(AfterDelete {
            library: crate::commands::view(&st),
            playlists: web.playlists_snapshot(),
            kept: web.kept.lock().unwrap().clone(),
            failed,
        })
    })
    .await
}

/// These files, and the copies of the same songs that are kept inside Sono for a playlist:
/// with one of those left, a deleted song would still be there.
fn with_kept_copies(web: &WebState, mut files: Vec<PathBuf>, songs: &[Gone]) -> Vec<PathBuf> {
    let here = web.here.lock().unwrap();
    for g in songs {
        let same = here.get(&sono_core::catalog::recording_key(&g.title)).into_iter().flatten();
        for h in same.filter(|h| h.path.starts_with(&web.offline_dir) && g.is(&g.title, &h.artist, h.duration) && h.path.is_file()) {
            if !files.contains(&h.path) {
                files.push(h.path.clone());
            }
        }
    }
    files
}

/// Delete them, and the folders that leaves empty. Returns the ones that are gone, and what
/// went wrong with the rest.
fn delete_files(web: &WebState, own: &Path, files: Vec<PathBuf>) -> (HashSet<PathBuf>, Vec<String>) {
    let (mut gone, mut failed) = (HashSet::new(), Vec::new());
    for p in files {
        match std::fs::remove_file(&p) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => {
                failed.push(e.to_string());
                continue;
            }
        }
        // (only ever removes a folder with nothing in it)
        let root = if p.starts_with(&web.offline_dir) { &web.offline_dir } else { own };
        for dir in p.ancestors().skip(1).take_while(|d| d.starts_with(root) && *d != root && *d != web.music_dir) {
            if std::fs::remove_dir(dir).is_err() {
                break;
            }
        }
        gone.insert(p);
    }
    let mut kept = web.kept.lock().unwrap();
    let n = kept.len();
    kept.retain(|k| !gone.iter().any(|p| p.parent() == Some(&web.offline_dir.join(library::id_of(k)))));
    if kept.len() != n
        && let Ok(json) = serde_json::to_vec(&*kept)
    {
        let _ = write_atomic(&web.kept_path, &json);
    }
    (gone, failed)
}

/// Playlists that had these files: the songs stay in them, as the online song if Sono knows one.
/// Returns the ones it has to look for.
fn leave_playlists(all: &mut [Playlist], gone: &HashSet<PathBuf>) -> Vec<online::Wanted> {
    let ids: HashSet<String> = gone.iter().map(|p| library::id_of(&p.to_string_lossy())).collect();
    let online: Vec<WebTrack> = all.iter().flat_map(|p| &p.items).filter_map(|i| i.web.clone()).filter(|w| !w.preview && !w.stream.is_empty()).collect();
    let mut lost: Vec<online::Wanted> = Vec::new();
    for i in all.iter_mut().flat_map(|p| &mut p.items) {
        if let Some(w) = &mut i.web
            && w.mine.as_ref().is_some_and(|m| ids.contains(m))
        {
            w.mine = None;
        }
        if !i.local.as_ref().is_some_and(|p| gone.contains(p)) {
            continue;
        }
        i.local = None;
        i.sure = None;
        if i.web.is_none() {
            let g = Gone { title: i.title.clone(), artist: i.artist.clone(), duration: i.duration };
            i.web = online.iter().find(|w| g.is(&w.title, &w.artist, w.duration)).cloned();
        }
        if lacking(i) && !lost.iter().any(|w| w.title == i.title && w.artist == i.artist) {
            lost.push(online::Wanted { title: i.title.clone(), artist: i.artist.clone(), album: i.album.clone(), duration: i.duration, isrc: None });
        }
    }
    lost
}

/// Look for songs whose file was deleted online, in the background, so playlists can still play
/// them. ("sono://playlists" says some were found.)
fn find_online(app: &AppHandle, lost: Vec<online::Wanted>) {
    if lost.is_empty() {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        if !crate::connection::check(&app) {
            return;
        }
        let (st, web) = (app.state::<AppState>(), app.state::<WebState>());
        let keys = web.keys_snapshot();
        let local: Vec<(String, String, PathBuf)> = {
            let lib = st.library.lock().unwrap();
            lib.tracks.iter().map(|t| (online::norm(&t.title), online::norm(&t.artist), t.path.clone())).collect()
        };
        for want in lost {
            if sono_core::net::blocked() {
                break;
            }
            let found = match_one(&want, &local, &keys);
            if found.local.is_none() && found.web.is_none() {
                continue;
            }
            web.playlists.lock().unwrap().iter_mut().for_each(|p| fill_in(&mut p.items, &want, &found));
            let _ = web.save_playlists();
            let _ = app.emit("sono://playlists", ());
        }
    });
}

/// What has been downloaded for offline listening, separated by song, album and playlist.
#[derive(Clone, Debug, Serialize, Default)]
pub struct DownloadsView {
    pub songs: Vec<String>,
    pub albums: Vec<String>,
    pub playlists: Vec<String>,
    pub music_dir: String,
}

/// Everything downloaded in Sono's offline folder (plus downloaded playlists), ready to
/// browse and control cleanly in Library → Downloads and in offline mode.
#[tauri::command]
pub fn web_downloads(st: State<'_, AppState>, web: State<'_, WebState>) -> DownloadsView {
    let dir = &web.music_dir;
    let lib = st.library.lock().unwrap();
    let song_set: HashSet<String> = lib.tracks.iter().filter(|t| t.path.starts_with(dir)).map(|t| t.id.clone()).collect();
    let mut songs: Vec<String> = lib.tracks.iter().filter(|t| song_set.contains(&t.id)).map(|t| t.id.clone()).collect();
    songs.sort();
    let albums: Vec<String> = lib.albums().into_iter().filter(|a| a.tracks.iter().any(|id| song_set.contains(id))).map(|a| a.id).collect();
    drop(lib);
    let playlists: Vec<String> = web
        .playlists
        .lock()
        .unwrap()
        .iter()
        .filter(|p| {
            p.offline
                || (!p.items.is_empty()
                    && p.items.iter().all(|i| i.local.as_ref().is_some_and(|path| path.starts_with(dir) && path.is_file())))
        })
        .map(|p| p.id.clone())
        .collect();
    DownloadsView { songs, albums, playlists, music_dir: dir.to_string_lossy().into_owned() }
}

/// Whether an online song is on this device for good: downloaded, kept for offline, or yours
/// already. (One that's only in the cache from playing it doesn't count.)
#[tauri::command]
pub fn web_have(web: State<'_, WebState>, track: WebTrack) -> bool {
    have_copy(&web, &track)
}

/// The same for a list of songs: the ids of the ones that are here.
#[tauri::command]
pub async fn web_have_these(app: AppHandle, tracks: Vec<WebTrack>) -> Res<Vec<String>> {
    blocking(move || {
        let (st, web) = (app.state::<AppState>(), app.state::<WebState>());
        // (a search from before a song of yours was deleted still says it's yours)
        let yours: HashSet<String> = st.library.lock().unwrap().tracks.iter().map(|t| t.id.clone()).collect();
        let now = |mut t: WebTrack| {
            t.mine = t.mine.filter(|m| yours.contains(m));
            t
        };
        Ok(tracks.into_iter().map(now).filter(|t| have_copy(&web, t)).map(|t| t.id).collect())
    })
    .await
}

/// The same for a song in the queue. (Your own files have no address to fetch from.)
pub(crate) fn here_for_good(web: &WebState, item: &QItem) -> bool {
    item.url.is_none() || item.song.as_ref().is_some_and(|t| have_copy(web, t))
}

/// The songs saved for offline one at a time, by id.
#[tauri::command]
pub fn web_kept(web: State<'_, WebState>) -> Vec<String> {
    web.kept.lock().unwrap().clone()
}

/// How a playlist's songs are being looked up ("sono://import"). The songs themselves are
/// already in the playlist, and turn playable one by one.
#[derive(Clone, Serialize)]
struct ImportProgress {
    /// The playlist.
    id: String,
    done: usize,
    total: usize,
    /// Songs that play: in full or as a preview.
    found: usize,
    /// Of those, the ones that play in full (yours, or free online).
    full: usize,
    running: bool,
}

/// Read a playlist from a Spotify / YouTube (Music) link or pasted text and save it right
/// away, every song by name. Each one is then looked up in the background (`look_up`).
/// Songs that aren't free anywhere are kept, greyed out, so you can see what's missing.
#[tauri::command]
pub async fn playlist_import(app: AppHandle, input: String) -> Res<Vec<Playlist>> {
    blocking(move || {
        let link = input.trim();
        let is_link = !link.contains('\n') && link.starts_with("http");
        let imported = online::read_playlist(link).map_err(|e| if is_link { crate::connection::explain(&app, e) } else { fail(e) })?;
        // every song is looked up online next: with no internet they'd all come back "not found"
        if !crate::connection::check(&app) {
            return Err(crate::connection::offline());
        }
        let named = |w: &online::Wanted| PItem { title: w.title.clone(), artist: w.artist.clone(), album: w.album.clone(), duration: w.duration, ..Default::default() };
        let (songs, repeats) = without_repeats(imported.songs);
        let playlist = Playlist {
            id: new_id(),
            name: imported.name,
            icon: "🎵".into(),
            picture: imported.picture.as_deref().and_then(image_data_url),
            items: songs.iter().map(named).collect(),
            repeats,
            source: is_link.then(|| link.to_string()),
            note: imported.note,
            created: now_secs(),
            ..Default::default()
        };
        let id = playlist.id.clone();
        let web = app.state::<WebState>();
        web.playlists.lock().unwrap().insert(0, playlist);
        web.save_playlists()?;
        look_up(&app, &id, songs, true);
        Ok(web.playlists.lock().unwrap().clone())
    })
    .await
}

/// What tells songs of a playlist apart.
struct Named {
    key: String,
    artist: String,
    duration: f64,
    /// What plays for it, when that's surely the song.
    plays: Option<String>,
}

impl Named {
    fn new(title: &str, artist: &str, duration: f64) -> Named {
        Named { key: sono_core::catalog::recording_key(title), artist: artist.to_string(), duration, plays: None }
    }

    fn of(i: &PItem) -> Named {
        let plays = match (&i.local, &i.web) {
            (Some(p), _) => Some(p.to_string_lossy().into_owned()),
            (None, Some(w)) => Some(w.id.clone()),
            _ => None,
        };
        let sure = i.sure.is_none_or(|s| s >= sono_core::catalog::SURE);
        Named { plays: plays.filter(|_| sure), ..Named::new(&i.title, &i.artist, i.duration) }
    }

    fn same(&self, o: &Named) -> bool {
        let named_alike = !self.key.is_empty()
            && self.key == o.key
            && (online::norm(&self.artist) == online::norm(&o.artist) && (self.duration <= 0.0 || o.duration <= 0.0 || (self.duration - o.duration).abs() <= 12.0)
                || sono_core::catalog::same_recording((&self.artist, self.duration), (&o.artist, o.duration)));
        named_alike || (self.plays.is_some() && self.plays == o.plays)
    }
}

/// An imported playlist's songs, each only once, and how many were left out.
fn without_repeats(songs: Vec<online::Wanted>) -> (Vec<online::Wanted>, usize) {
    let mut seen: Vec<Named> = Vec::new();
    let all = songs.len();
    let mut out = Vec::new();
    for s in songs {
        let n = Named::new(&s.title, &s.artist, s.duration);
        if !seen.iter().any(|o| o.same(&n)) {
            seen.push(n);
            out.push(s);
        }
    }
    let left_out = all - out.len();
    (out, left_out)
}

/// The same once they're looked up: two names can turn out to be one song. The first place in
/// the list stays, with whichever of the two plays in full.
fn drop_repeats(p: &mut Playlist) {
    let mut seen: Vec<Named> = Vec::new();
    let mut out: Vec<PItem> = Vec::new();
    for i in std::mem::take(&mut p.items) {
        let n = Named::of(&i);
        match seen.iter().position(|o| o.same(&n)) {
            Some(at) => {
                if lacking(&out[at]) && !lacking(&i) {
                    out[at] = i;
                    seen[at] = n;
                }
                p.repeats += 1;
            }
            None => {
                seen.push(n);
                out.push(i);
            }
        }
    }
    p.items = out;
}

/// The answer to "that song wasn't found, but this one was: add it instead?"
#[tauri::command]
pub fn playlist_answer(app: AppHandle, web: State<'_, WebState>, id: String, title: String, artist: String, yes: bool) -> Res<Vec<Playlist>> {
    let offline = {
        let mut all = web.playlists.lock().unwrap();
        let p = all.iter_mut().find(|p| p.id == id).ok_or_else(|| fail("that playlist is gone"))?;
        for i in p.items.iter_mut().filter(|i| i.maybe.is_some() && i.title == title && i.artist == artist) {
            answer(i, yes);
        }
        p.offline
    };
    web.save_playlists()?;
    if yes && offline {
        start_download(&app, &id);
    }
    Ok(web.playlists.lock().unwrap().clone())
}

fn answer(i: &mut PItem, yes: bool) {
    let Some(w) = i.maybe.take() else { return };
    if !yes {
        i.declined = true;
        return;
    }
    i.duration = w.duration;
    if i.album.is_empty() {
        i.album = w.album.clone();
    }
    i.sure = None; // (you said so yourself)
    i.web = Some(w);
}

/// Look again for the songs of a playlist that weren't found before.
#[tauri::command]
pub async fn playlist_rematch(app: AppHandle, id: String) -> Res<Vec<Playlist>> {
    blocking(move || {
        let web = app.state::<WebState>();
        let missing: Vec<online::Wanted> = {
            let all = web.playlists.lock().unwrap();
            let p = all.iter().find(|p| p.id == id).ok_or_else(|| fail("that playlist is gone"))?;
            p.items
                .iter()
                .filter(|i| lacking(i))
                .map(|i| online::Wanted {
                    title: i.title.clone(),
                    artist: i.artist.clone(),
                    album: i.album.clone(),
                    duration: i.duration,
                    isrc: i.web.as_ref().and_then(|w| w.isrc.clone()),
                })
                .collect()
        };
        if !missing.is_empty() && !crate::connection::check(&app) {
            return Err(crate::connection::offline());
        }
        look_up(&app, &id, missing, false);
        Ok(web.playlists.lock().unwrap().clone())
    })
    .await
}

/// A playlist entry that doesn't play in full yet.
fn lacking(i: &PItem) -> bool {
    i.local.is_none() && i.web.as_ref().is_none_or(|w| w.preview || w.stream.is_empty())
}

/// Put what was found for a song into the playlist, wherever in it that song is by now (you
/// may have moved or removed songs meanwhile). Never swaps in something worse.
fn fill_in(items: &mut [PItem], want: &online::Wanted, found: &PItem) {
    for slot in items.iter_mut().filter(|s| lacking(s) && s.title == want.title && s.artist == want.artist) {
        if found.local.is_some() {
            slot.local = found.local.clone();
            slot.web = None;
        } else if found.web.is_some() && (slot.web.is_none() || !lacking(found)) {
            slot.web = found.web.clone();
        } else {
            continue;
        }
        slot.sure = found.sure;
        if slot.duration <= 0.0 {
            slot.duration = found.web.as_ref().map_or(0.0, |w| w.duration);
        }
        if slot.album.is_empty() {
            slot.album = found.album.clone();
        }
        if !lacking(slot) {
            slot.maybe = None;
        }
    }
}

/// Find many songs in the background, a few at a time, filling them into their playlist as
/// they turn up and telling the interface how far along it is ("sono://import"; the last
/// one has `running` off).
/// For each song: your own copy if you have it; else the catalog's version (its proper
/// name, cover and ISRC, and a 30-second preview), and a free full copy of it from the
/// libraries when one matches closely enough, which then plays instead of the preview.
/// Songs nobody has stay in the playlist, greyed out, so nothing silently disappears.
/// `fresh`: the playlist was imported just now.
fn look_up(app: &AppHandle, id: &str, songs: Vec<online::Wanted>, fresh: bool) {
    let (app, id) = (app.clone(), id.to_string());
    std::thread::spawn(move || {
        let (st, web) = (app.state::<AppState>(), app.state::<WebState>());
        let keys = web.keys_snapshot();
        let local: Vec<(String, String, PathBuf)> = {
            let lib = st.library.lock().unwrap();
            lib.tracks.iter().map(|t| (online::norm(&t.title), online::norm(&t.artist), t.path.clone())).collect()
        };
        let so_far = Mutex::new(ImportProgress { id: id.clone(), done: 0, total: songs.len(), found: 0, full: 0, running: true });
        let _ = app.emit("sono://import", so_far.lock().unwrap().clone());
        let results: Mutex<Vec<(usize, PItem)>> = Mutex::new(Vec::new());
        // false: the playlist was deleted
        let put = |found: &[(usize, PItem)]| {
            let mut all = web.playlists.lock().unwrap();
            let Some(p) = all.iter_mut().find(|p| p.id == id) else { return false };
            for (i, item) in found {
                fill_in(&mut p.items, &songs[*i], item);
            }
            true
        };
        let find = |i: usize| (!sono_core::net::blocked()).then(|| match_one(&songs[i], &local, &keys));
        let tell = |i: usize, item: PItem, settled: bool| {
            let one = [(i, item)];
            if !put(&one) {
                return false;
            }
            let [(i, item)] = one;
            if settled {
                let mut p = so_far.lock().unwrap();
                p.done += 1;
                p.found += (item.local.is_some() || item.web.as_ref().is_some_and(|x| !x.stream.is_empty())) as usize;
                p.full += !lacking(&item) as usize;
                // (kept now and then, in case Sono is closed halfway)
                if p.done.is_multiple_of(25) {
                    let _ = web.save_playlists();
                }
                let _ = app.emit("sono://import", p.clone());
            }
            results.lock().unwrap().push((i, item));
            true
        };
        find_all(songs.len(), std::time::Duration::from_secs(3), find, tell);
        // once more for all of them: an edit made on screen meanwhile may have put back the
        // list as it was before some were found
        put(&results.into_inner().unwrap());
        if let Some(p) = web.playlists.lock().unwrap().iter_mut().find(|p| p.id == id && (fresh || p.source.is_some())) {
            drop_repeats(p);
        }
        let _ = web.save_playlists();
        suggest_others(&web, &id, &keys);
        let mut p = so_far.into_inner().unwrap();
        p.running = false;
        let _ = app.emit("sono://import", p);
    });
}

/// For the songs of a playlist that still don't play in full: is there another release of it,
/// longer or shorter, that does? It's kept with the song, for the interface to ask about.
fn suggest_others(web: &WebState, id: &str, keys: &Keys) {
    // (with what the catalog knows of it: its proper name and cover)
    let missing: Vec<(online::Wanted, Option<WebTrack>)> = {
        let all = web.playlists.lock().unwrap();
        let Some(p) = all.iter().find(|p| p.id == id) else { return };
        let ask = |i: &&PItem| lacking(i) && !i.declined && i.maybe.is_none() && i.duration > 0.0;
        let named = |i: &PItem| online::Wanted { title: i.title.clone(), artist: i.artist.clone(), album: i.album.clone(), duration: i.duration, isrc: None };
        p.items.iter().filter(ask).map(|i| (named(i), i.web.clone())).collect()
    };
    // a copy that plays, by name alone
    let by_name = |w: &online::Wanted, known: Option<&WebTrack>| {
        let (f, _) = online::find_free(&online::Wanted { duration: 0.0, ..w.clone() }, keys)?;
        let f = sono_core::catalog::near_misses(w, vec![f]).pop()?;
        Some(known.map_or(f.clone(), |k| sono_core::catalog::adopt(k, f)))
    };
    let next = AtomicUsize::new(0);
    std::thread::scope(|scope| {
        for _ in 0..missing.len().min(3) {
            scope.spawn(|| {
                while !sono_core::net::blocked()
                    && let Some((w, known)) = missing.get(next.fetch_add(1, Ordering::SeqCst))
                {
                    // (only ones that play: "yes" shouldn't add another song that doesn't)
                    let other = by_name(w, known.as_ref()).or_else(|| sono_core::catalog::other_lengths(w).iter().find_map(|t| full_version(web, t, keys)));
                    let Some(other) = other else { continue };
                    let mut all = web.playlists.lock().unwrap();
                    let Some(p) = all.iter_mut().find(|p| p.id == id) else { return };
                    for i in p.items.iter_mut().filter(|i| lacking(i) && !i.declined && i.title == w.title && i.artist == w.artist) {
                        i.maybe = Some(other.clone());
                    }
                }
            });
        }
    });
    let _ = web.save_playlists();
}

/// Run `find` for songs 0 to `n`, a few at a time, and hand each answer to `tell` (with true
/// once it's the final one). Songs it came back empty-handed for are looked for once more at the
/// end, slowly: asking for a whole playlist at once is more than some places answer, and a
/// question that got no answer looks just like a song nobody has. That's how songs went
/// missing from an import that a search found right after.
/// `find` says None, or `tell` false, to stop.
fn find_all(n: usize, rest: std::time::Duration, find: impl Fn(usize) -> Option<PItem> + Sync, tell: impl Fn(usize, PItem, bool) -> bool + Sync) {
    let again: Mutex<Vec<usize>> = Mutex::new(Vec::new());
    let stop = AtomicBool::new(false);
    let pass = |songs: &[usize], threads: usize, last: bool| {
        let next = AtomicUsize::new(0);
        std::thread::scope(|scope| {
            for _ in 0..threads.min(songs.len()) {
                scope.spawn(|| {
                    while !stop.load(Ordering::SeqCst)
                        && let Some(&i) = songs.get(next.fetch_add(1, Ordering::SeqCst))
                    {
                        let Some(item) = find(i) else {
                            stop.store(true, Ordering::SeqCst);
                            break;
                        };
                        let settled = last || !lacking(&item);
                        if !settled {
                            again.lock().unwrap().push(i);
                        }
                        if !tell(i, item, settled) {
                            stop.store(true, Ordering::SeqCst);
                        }
                    }
                });
            }
        });
    };
    pass(&(0..n).collect::<Vec<_>>(), 6, false);
    let mut left = std::mem::take(&mut *again.lock().unwrap());
    if !left.is_empty() && !stop.load(Ordering::SeqCst) {
        left.sort_unstable();
        std::thread::sleep(rest);
        pass(&left, 2, true);
    }
}

fn match_one(w: &online::Wanted, local: &[(String, String, PathBuf)], keys: &Keys) -> PItem {
    let item = PItem { title: w.title.clone(), artist: w.artist.clone(), album: w.album.clone(), duration: w.duration, ..Default::default() };
    let (nt, na) = (online::norm(&w.title), online::norm(&sono_core::catalog::primary_artist(&w.artist)));
    if let Some((_, _, path)) = local.iter().find(|(t, a, _)| same_song(t, a, &nt, &na)) {
        return PItem { local: Some(path.clone()), sure: Some(1.0), ..item };
    }
    let cat = sono_core::catalog::lookup(w);
    // (yours under its proper name, which the playlist may not have used)
    if let Some((c, cs)) = &cat {
        let (nt, na) = (online::norm(&c.title), online::norm(&sono_core::catalog::primary_artist(&c.artist)));
        if *cs >= sono_core::catalog::SURE
            && let Some((_, _, path)) = local.iter().find(|(t, a, _)| same_song(t, a, &nt, &na))
        {
            return PItem { local: Some(path.clone()), sure: Some(*cs), ..item };
        }
    }
    // look for a free copy under the catalog's spelling of the song: it's what uploads use
    let want = match &cat {
        Some((c, _)) => online::Wanted {
            title: c.title.clone(),
            artist: c.artist.clone(),
            album: c.album.clone(),
            duration: c.duration,
            isrc: c.isrc.clone().or(w.isrc.clone()),
        },
        None => w.clone(),
    };
    let free = online::find_free(&want, keys);
    match (cat, free) {
        (Some((c, cs)), Some((f, fs))) => PItem { album: c.album.clone(), web: Some(sono_core::catalog::adopt(&c, f)), sure: Some(cs.min(fs)), ..item },
        (None, Some((f, fs))) => PItem { web: Some(f), sure: Some(fs), ..item },
        (Some((c, cs)), None) => PItem { album: c.album.clone(), web: Some(c), sure: Some(cs), ..item },
        (None, None) => item,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn song(id: &str) -> WebTrack {
        WebTrack { id: id.into(), source: "audius".into(), title: format!("Song {id}"), artist: "Mira Vale".into(), stream: format!("https://x/{id}"), ..Default::default() }
    }

    fn offline_playlist(id: &str, songs: &[&str]) -> Playlist {
        let items = songs.iter().map(|s| PItem { title: s.to_string(), web: Some(song(s)), ..Default::default() }).collect();
        Playlist { id: id.into(), items, offline: true, ..Default::default() }
    }

    #[test]
    fn looking_ahead_in_vain_ends_until_the_next_song() {
        assert!(!in_vain("a", None));
        assert!(!in_vain("a", Some(true)) && !in_vain("a", Some(true)));
        assert!(!in_vain("a", Some(false)), "your own songs get more tries");
        assert!(in_vain("a", Some(true)) && in_vain("a", None));
        assert!(!in_vain("b", None), "another song, another go");
    }

    #[test]
    fn a_deleted_song_stays_deleted_until_its_asked_for() {
        let dir = std::env::temp_dir().join(format!("sono-delete-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (data, own) = (dir.join("data"), dir.join("Music").join("Sono"));
        let web = WebState::new(&data, own.clone());
        let put = |p: &Path| {
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, b"x").unwrap();
        };
        let (a, b) = (WebTrack { album: "Kites".into(), ..song("a") }, WebTrack { album: "Kites".into(), ..song("b") });
        let (file, other, kept) = (saved_path(&web, &a), saved_path(&web, &b), offline_path(&web, &a));
        for p in [&file, &other, &kept] {
            put(p);
        }
        remember_kept(&web, "a").unwrap();
        add_here(&mut web.here.lock().unwrap(), &a.title, Here { artist: a.artist.clone(), duration: 0.0, path: kept.clone() });

        // the same song in your own folder is never offered
        let yours = dir.join("Music").join("mine.mp3");
        put(&yours);
        let c = song("c");
        add_here(&mut web.here.lock().unwrap(), &c.title, Here { artist: c.artist.clone(), duration: 0.0, path: yours.clone() });
        assert!(have_copy(&web, &c));
        assert!(own_copies(&web, &own, &c).is_empty() && !is_ours(&web, &own, &yours));
        assert!(!is_ours(&web, &own, &own.join("..").join("mine.mp3")), "no way out of the folder");
        assert_eq!(own_copies(&web, &own, &a), [file.clone(), kept.clone()]);

        let gone = [Gone { title: a.title.clone(), artist: a.artist.clone(), duration: 200.0 }];
        let files = with_kept_copies(&web, vec![file.clone()], &gone);
        assert_eq!(files, [file.clone(), kept.clone()], "the copy a playlist kept goes too");
        let_go(&web, &gone);
        let (deleted, failed) = delete_files(&web, &own, files);
        assert!(failed.is_empty() && deleted.len() == 2 && !file.exists() && !kept.exists());
        assert!(other.is_file(), "the rest of the album stays");
        assert!(web.kept.lock().unwrap().is_empty() && !have_copy(&web, &a));
        delete_files(&web, &own, vec![other.clone()]);
        assert!(own.is_dir() && !other.parent().unwrap().parent().unwrap().exists(), "no empty folders left behind");

        // remembered after a restart, and forgotten once it's downloaded by hand
        let web = WebState::new(&data, own);
        assert!(was_let_go(&web, &a) && !was_let_go(&web, &b));
        want_again(&web, std::slice::from_ref(&a));
        assert!(!was_let_go(&web, &a));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn playlists_keep_a_deleted_song() {
        let file = PathBuf::from("/m/Sono/a.mp3");
        let mine = |title: &str, p: &str| PItem { title: title.into(), artist: "Mira Vale".into(), local: Some(p.into()), ..Default::default() };
        let mut streamed = offline_playlist("2", &["a"]);
        streamed.items[0].web.as_mut().unwrap().mine = Some(library::id_of("/m/Sono/a.mp3"));
        let mut all = vec![
            Playlist { id: "1".into(), items: vec![mine("Song a", "/m/Sono/a.mp3"), mine("Song z", "/m/Sono/z.mp3"), mine("Song b", "/m/b.mp3")], ..Default::default() },
            streamed,
        ];
        let lost = leave_playlists(&mut all, &HashSet::from([file, "/m/Sono/z.mp3".into()]));
        let now = &all[0].items;
        assert_eq!(now.len(), 3);
        assert_eq!(now[0].web.as_ref().map(|w| w.id.as_str()), Some("a"), "another playlist knew it online");
        assert!(now[0].local.is_none() && now[1].local.is_none() && now[1].web.is_none());
        assert!(now[2].local.is_some(), "not deleted");
        assert_eq!(lost.iter().map(|w| w.title.as_str()).collect::<Vec<_>>(), ["Song z"]);
        assert!(all[1].items[0].web.as_ref().unwrap().mine.is_none());
    }

    #[test]
    fn songs_downloaded_before_a_reinstall_come_back() {
        let dir = std::env::temp_dir().join(format!("sono-again-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (data, music) = (dir.join("data"), dir.join("Music").join("Sono"));
        let lib_path = data.join("library.json");
        std::fs::create_dir_all(&data).unwrap();
        assert!(old_downloads(&lib_path, &music).is_none(), "nothing was ever downloaded");

        // downloaded by the Sono that was deleted; this one has never heard of it
        let web = WebState::new(&data, music.clone());
        let t = WebTrack { duration: 1.0, downloadable: true, ..song("one") };
        assert!(!have_copy(&web, &t));
        let file = saved_path(&web, &t);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        sono_core::audio::write_wav(&file, &sono_core::audio::Audio::new(44100, 2, vec![0.1; 88200]), 16).unwrap();
        online::tag_file(&file, &t, None);

        let lib = old_downloads(&lib_path, &music).expect("it's found again");
        assert_eq!(lib.tracks.iter().map(|t| &t.path).collect::<Vec<_>>(), [&file]);
        assert!(have_copy(&web, &t), "and counts as downloaded");
        let again = save_file_with(&web, &t, |_, _| panic!("fetched a second time"), |_| None).unwrap();
        assert_eq!(again, file);

        // a library that's there already is left as it is, even without that folder
        lib.save(&lib_path).unwrap();
        assert!(old_downloads(&lib_path, &music).is_none());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_song_is_only_imported_once() {
        let w = |title: &str, artist: &str, duration: f64| online::Wanted { title: title.into(), artist: artist.into(), duration, ..Default::default() };
        let (kept, left_out) = without_repeats(vec![
            w("Hemorrhage (In My Hands)", "Fuel", 236.0),
            w("Shimmer", "Fuel", 214.0),
            w("Hemorrhage (In My Hands) - Remastered", "Fuel", 237.0),
            w("Shimmer (Live)", "Fuel", 214.0),
            w("Shimmer", "Another Band", 214.0),
            w("Intro", "", 0.0),
            w("Intro", "", 0.0),
        ]);
        assert_eq!(kept.iter().map(|w| (w.title.as_str(), w.artist.as_str())).collect::<Vec<_>>(), [
            ("Hemorrhage (In My Hands)", "Fuel"),
            ("Shimmer", "Fuel"),
            ("Shimmer (Live)", "Fuel"),
            ("Shimmer", "Another Band"),
            ("Intro", ""),
        ]);
        assert_eq!(left_out, 2);
    }

    #[test]
    fn two_names_for_one_song_become_one() {
        let item = |title: &str, web: Option<WebTrack>, sure: f64| PItem { title: title.into(), artist: "Fuel".into(), web, sure: Some(sure), ..Default::default() };
        let mut p = Playlist { repeats: 1, ..Default::default() };
        p.items = vec![
            item("Hemorrhage", Some(song("h")), 0.95),
            item("Shimmer", None, 0.0),
            item("Hemorrhage In My Hands", Some(song("h")), 0.9),
            // the same copy, but Sono isn't sure of it: that's not a repeat
            item("Something Else", Some(song("h")), 0.7),
            item("Shimmer", Some(song("s")), 0.9),
        ];
        drop_repeats(&mut p);
        assert_eq!(p.items.iter().map(|i| i.title.as_str()).collect::<Vec<_>>(), ["Hemorrhage", "Shimmer", "Something Else"]);
        assert!(!lacking(&p.items[1]), "the one that plays is the one that stays");
        assert_eq!(p.repeats, 3);
    }

    #[test]
    fn saying_yes_to_another_release_adds_it() {
        let ask = || PItem { title: "Indestructible".into(), artist: "Disturbed".into(), duration: 278.0, maybe: Some(WebTrack { duration: 300.0, ..song("i") }), ..Default::default() };
        let mut i = ask();
        answer(&mut i, true);
        assert!(!lacking(&i) && i.maybe.is_none());
        assert_eq!(i.duration, 300.0);
        let mut i = ask();
        answer(&mut i, false);
        assert!(lacking(&i) && i.maybe.is_none() && i.declined, "no: it stays missing and isn't asked again");
    }

    #[test]
    fn a_removed_picture_can_be_picked_again() {
        let mut p = Playlist { picture: Some("spotify".into()), ..Default::default() };
        let mut change = |to: Option<&str>| {
            p.pictures = old_pictures(&p, to);
            p.picture = to.map(String::from);
            p.pictures.clone()
        };
        assert_eq!(change(None), ["spotify"]);
        assert_eq!(change(Some("mine")), ["spotify"]);
        assert_eq!(change(Some("spotify")), ["mine"]);
        assert_eq!(change(Some("other")), ["spotify", "mine"]);
    }

    #[test]
    fn songs_missed_in_the_rush_are_looked_for_again() {
        let hit = |i: usize| PItem { web: Some(song(&i.to_string())), ..Default::default() };
        let asked = Mutex::new(HashMap::<usize, usize>::new());
        let settled = Mutex::new(Vec::new());
        // every third song gets no answer the first time, and song 4 doesn't exist
        let find = |i: usize| {
            let mut a = asked.lock().unwrap();
            let n = a.entry(i).or_default();
            *n += 1;
            Some(if i == 4 || (i.is_multiple_of(3) && *n == 1) { PItem::default() } else { hit(i) })
        };
        let tell = |i: usize, item: PItem, last: bool| {
            if last {
                settled.lock().unwrap().push((i, !lacking(&item)));
            }
            true
        };
        find_all(10, std::time::Duration::ZERO, find, tell);
        let mut got = settled.into_inner().unwrap();
        got.sort_unstable();
        assert_eq!(got, (0..10).map(|i| (i, i != 4)).collect::<Vec<_>>(), "each song counted once, all but one found");
        assert_eq!(asked.lock().unwrap()[&1], 1, "found songs aren't looked for twice");
        // (offline mode turned on, or the playlist deleted: it stops)
        let n = AtomicUsize::new(0);
        find_all(100, std::time::Duration::ZERO, |_| { n.fetch_add(1, Ordering::SeqCst); None }, |_, _, _| true);
        assert!(n.load(Ordering::SeqCst) <= 6);
    }

    #[test]
    fn the_same_song_is_never_downloaded_twice() {
        let dir = std::env::temp_dir().join(format!("sono-twin-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let web = WebState::new(&dir, dir.join("Music"));
        let named = |id: &str, title: &str, artist: &str, album: &str, duration: f64| WebTrack { id: id.into(), source: "audius".into(), title: title.into(), artist: artist.into(), album: album.into(), duration, stream: format!("https://x/{id}"), ..Default::default() };
        let calls = AtomicUsize::new(0);
        let get = |_: &str, to: &Path| {
            calls.fetch_add(1, Ordering::SeqCst);
            std::thread::sleep(std::time::Duration::from_millis(60)); // long enough for the others to run into it
            std::fs::write(to, b"music").map_err(|e| e.to_string())
        };
        let same = [
            named("a", "One Last Breath", "Creed", "Weathered", 238.0),
            named("b", "One Last Breath", "Creed", "Greatest Hits", 239.0),
            named("c", "One Last Breath (Remastered 2025)", "Creed", "The Best Of", 0.0),
        ];
        // three playlists downloading at the same moment, each with its own copy of the song
        std::thread::scope(|sc| {
            for t in &same {
                sc.spawn(|| {
                    let _claim = Claim::on(&web, t);
                    keep_song_with(&web, t, get, |_| None).unwrap();
                });
            }
        });
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        let copies: HashSet<_> = same.iter().map(|t| local_copy(&web, t).unwrap()).collect();
        assert_eq!(copies.len(), 1, "they all play from the one file");
        assert!(same.iter().all(|t| have_copy(&web, t)));
        // other recordings are other songs
        assert!(!have_copy(&web, &named("d", "One Last Breath (Live)", "Creed", "", 238.0)));
        assert!(!have_copy(&web, &named("e", "One Last Breath", "Astiyan", "", 238.0)));

        // removing one playlist's download leaves the copy another one plays
        let list = |id: &str, t: &WebTrack| Playlist { id: id.into(), offline: true, items: vec![PItem { web: Some(t.clone()), ..Default::default() }], ..Default::default() };
        *web.playlists.lock().unwrap() = vec![list("1", &same[0]), list("2", &same[1])];
        for (gone, left) in [(0, true), (1, false)] {
            web.playlists.lock().unwrap()[gone].offline = false;
            let p = web.playlists.lock().unwrap()[gone].clone();
            forget_unneeded(&web, &p);
            assert_eq!(have_copy(&web, &same[1]), left);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_playlist_counts_what_is_here_already() {
        let dir = std::env::temp_dir().join(format!("sono-count-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let web = WebState::new(&dir, dir.join("Music"));
        let yours = dir.join("yours.mp3");
        std::fs::write(&yours, b"music").unwrap();
        let mut p = offline_playlist("p", &["a", "b"]);
        p.offline = false;
        p.items.push(PItem { local: Some(yours), ..Default::default() });
        p.items.push(PItem { title: "nobody has it".into(), ..Default::default() });
        keep_song_with(&web, &song("a"), |_, to| std::fs::write(to, b"music").map_err(|e| e.to_string()), |_| None).unwrap();
        let c = count_songs(&web, &p, 0);
        assert_eq!((c.done, c.total, c.none, c.local), (1, 3, 1, 1));
        // known by name, but nobody has it: as good as not found
        p.items[3].web = Some(WebTrack { stream: String::new(), preview: true, ..song("c") });
        let c = count_songs(&web, &p, 0);
        assert_eq!((c.done, c.total, c.none, c.local), (1, 3, 1, 1));
        // looked for again: the missing one turned up, and still has to be downloaded
        p.items[3].web = Some(song("c"));
        let c = count_songs(&web, &p, 0);
        assert_eq!((c.done, c.total, c.none, c.local), (1, 3, 0, 1));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn kept_songs_play_from_the_kept_copy_and_are_fetched_once() {
        let dir = std::env::temp_dir().join(format!("sono-keep-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let web = WebState::new(&dir, dir.join("Music"));
        let calls = AtomicUsize::new(0);
        let fake = |_: &str, to: &Path| -> Result<(), String> {
            calls.fetch_add(1, Ordering::SeqCst);
            std::fs::write(to, b"the whole song").map_err(|e| e.to_string())
        };
        let t = song("a");
        assert!(web_qitem(&web, &t).url.is_some(), "streams before it's kept");
        keep_song_with(&web, &t, fake, |_| None).unwrap();
        keep_song_with(&web, &t, fake, |_| None).unwrap();
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        let q = web_qitem(&web, &t);
        assert!(q.url.is_none(), "plays with no internet");
        assert_eq!(std::fs::read(&q.path).unwrap(), b"the whole song");
        assert!(!q.path.with_extension("part").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_song_in_the_cache_is_copied_not_fetched_again() {
        let dir = std::env::temp_dir().join(format!("sono-keep-cache-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let web = WebState::new(&dir, dir.join("Music"));
        let t = song("b");
        let cached = cache_path(&web, &t);
        std::fs::create_dir_all(cached.parent().unwrap()).unwrap();
        std::fs::write(&cached, b"played before").unwrap();
        keep_song_with(&web, &t, |_, _| Err("no internet".into()), |_| None).unwrap();
        assert_eq!(std::fs::read(offline_path(&web, &t)).unwrap(), b"played before");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_failed_keep_leaves_nothing_behind() {
        let dir = std::env::temp_dir().join(format!("sono-keep-fail-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let web = WebState::new(&dir, dir.join("Music"));
        let t = song("c");
        let half = |_: &str, to: &Path| -> Result<(), String> {
            std::fs::write(to, b"half").unwrap();
            Err("the connection dropped".into())
        };
        assert!(keep_song_with(&web, &t, half, |_| None).is_err());
        assert!(!web.offline_dir.join(library::id_of("c")).exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn removing_a_download_keeps_songs_other_downloads_want() {
        let dir = std::env::temp_dir().join(format!("sono-keep-forget-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let web = WebState::new(&dir, dir.join("Music"));
        let ok = |_: &str, to: &Path| std::fs::write(to, b"x").map_err(|e| e.to_string());
        for id in ["a", "b", "c"] {
            keep_song_with(&web, &song(id), ok, |_| None).unwrap();
        }
        web.kept.lock().unwrap().push("c".into());
        let mut one = offline_playlist("one", &["a", "b", "c"]);
        *web.playlists.lock().unwrap() = vec![one.clone(), offline_playlist("two", &["b"])];
        one.offline = false;
        web.playlists.lock().unwrap()[0].offline = false;
        forget_unneeded(&web, &one);
        assert!(local_copy(&web, &song("a")).is_none(), "only this playlist wanted it");
        assert!(local_copy(&web, &song("b")).is_some(), "another downloaded playlist has it");
        assert!(local_copy(&web, &song("c")).is_some(), "saved on its own");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn progress_counts_each_online_song_once() {
        let dir = std::env::temp_dir().join(format!("sono-keep-progress-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let web = WebState::new(&dir, dir.join("Music"));
        let mut p = offline_playlist("p", &["a", "b", "a"]);
        p.items.push(PItem { title: "not found".into(), ..Default::default() });
        *web.playlists.lock().unwrap() = vec![p];
        keep_song_with(&web, &song("a"), |_, to| std::fs::write(to, b"x").map_err(|e| e.to_string()), |_| None).unwrap();
        let got = progress_of(&web, "p", 0).unwrap();
        // the song that wasn't found anywhere counts, as one with no free copy
        assert_eq!((got.done, got.total, got.none, got.running), (1, 3, 1, false));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn downloads_are_sorted_into_artist_and_album_folders() {
        let music = Path::new("/m");
        let mut t = song("a");
        t.title = "Night: Drive?".into();
        t.artist = "Kito feat. Someone".into();
        t.album = "Late".into();
        assert_eq!(organized_path(music, &t), Path::new("/m/Kito/Late/Night_ Drive_.mp3"));
        t.album = String::new();
        t.artist = "  ".into();
        assert_eq!(organized_path(music, &t), Path::new("/m/Unknown artist/Singles/Night_ Drive_.mp3"));
        t.title = "..".into();
        assert_eq!(organized_path(music, &t).file_name().unwrap(), "Untitled.mp3");
    }

    #[test]
    fn a_saved_file_goes_in_its_folder_with_no_leftovers() {
        let dir = std::env::temp_dir().join(format!("sono-save-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let web = WebState::new(&dir, dir.join("Music"));
        let mut t = song("s");
        t.album = "First".into();
        t.downloadable = true;
        let got = save_file_with(&web, &t, |_, to| std::fs::write(to, b"whole").map_err(|e| e.to_string()), |_| None).unwrap();
        assert_eq!(got, dir.join("Music/Mira Vale/First/Song s.mp3"));
        assert_eq!(std::fs::read(&got).unwrap(), b"whole");
        assert!(!got.with_extension("part").exists());
        assert_eq!(local_copy(&web, &t), Some(got.clone()), "plays from the saved file");
        // a second time: nothing fetched
        save_file_with(&web, &t, |_, _| panic!("fetched twice"), |_| None).unwrap();
        // a broken download leaves nothing
        let mut u = song("u");
        u.downloadable = true;
        assert!(save_file_with(&web, &u, |_, to| { std::fs::write(to, b"half").unwrap(); Err("dropped".into()) }, |_| None).is_err());
        assert!(local_copy(&web, &u).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_downloaded_full_copy_counts_for_the_preview_it_came_from() {
        let dir = std::env::temp_dir().join(format!("sono-ready-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let web = WebState::new(&dir, dir.join("Music"));
        let p = preview("Higher", "Creed", 316.0);
        let mut full = song("full");
        full.downloadable = true;
        web.remember_full_copy(&p.id, Some(full.clone()));
        assert!(!plays_offline(&web, &p));
        save_file_with(&web, &full, |_, to| std::fs::write(to, b"x").map_err(|e| e.to_string()), |_| None).unwrap();
        assert!(plays_offline(&web, &p));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn nameless_downloads_are_named_after_their_folders() {
        let music = Path::new("/m/Sono");
        let named = |p: &str| named_by_folder(music, &music.join(p)).map(|t| (t.artist, t.album, t.title));
        let want = |a: &str, b: &str, c: &str| Some((a.to_string(), b.to_string(), c.to_string()));
        assert_eq!(named("Creed/Human Clay/Higher.m4a"), want("Creed", "Human Clay", "Higher"));
        assert_eq!(named("Creed/Singles/Mr. Brightside.mp3"), want("Creed", "", "Mr. Brightside"));
        assert_eq!(named("Creed - Higher.mp3"), want("Creed", "", "Higher"));
        assert_eq!(named("Unknown artist/Singles/x.mp3"), None);
        assert_eq!(named("x.mp3"), None);
    }

    #[test]
    fn found_songs_fill_in_wherever_the_song_is_now() {
        let named = |t: &str| PItem { title: t.into(), artist: "Creed".into(), ..Default::default() };
        let want = |t: &str| online::Wanted { title: t.into(), artist: "Creed".into(), ..Default::default() };
        // moved about, one of them listed twice, one taken out
        let mut items = vec![named("Higher"), named("One"), named("Higher")];
        let sample = PItem { web: Some(preview("Higher", "Creed", 316.0)), sure: Some(0.9), ..named("Higher") };
        let whole = PItem { web: Some(song("full")), sure: Some(1.0), ..named("Higher") };
        fill_in(&mut items, &want("Higher"), &whole);
        fill_in(&mut items, &want("Gone"), &whole);
        assert!(!lacking(&items[0]) && !lacking(&items[2]) && lacking(&items[1]));
        // a preview never replaces the full song
        fill_in(&mut items, &want("Higher"), &sample);
        assert!(!lacking(&items[0]));
        // nothing found: still there by name
        fill_in(&mut items, &want("One"), &named("One"));
        assert_eq!(items[1].title, "One");
    }

    #[test]
    fn older_loose_downloads_still_count() {
        let dir = std::env::temp_dir().join(format!("sono-loose-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let web = WebState::new(&dir, dir.join("Music"));
        let t = song("old");
        std::fs::create_dir_all(dir.join("Music")).unwrap();
        std::fs::write(dir.join("Music").join(online::file_name_for(&t)), b"x").unwrap();
        assert!(web_qitem(&web, &t).url.is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_preview_downloads_its_full_free_copy_or_nothing() {
        let dir = std::env::temp_dir().join(format!("sono-preview-dl-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let web = WebState::new(&dir, dir.join("Music"));
        let keys = Keys::default();
        let p = preview("Buddy Holly", "Weezer", 159.0);
        // looked for before and not found: nothing to download, and no searching again
        web.remember_full_copy(&p.id, None);
        assert!(full_version(&web, &p, &keys).is_none());
        let mut prog = offline_playlist("pl", &[]);
        prog.items.push(PItem { title: p.title.clone(), web: Some(p.clone()), ..Default::default() });
        *web.playlists.lock().unwrap() = vec![prog];
        assert_eq!(progress_of(&web, "pl", 0).map(|g| (g.done, g.total, g.none)), Some((0, 1, 1)));
        // found: the full copy is what gets downloaded
        let full = WebTrack { id: "audius:full".into(), preview: false, stream: "https://x/full".into(), downloadable: true, ..p.clone() };
        web.remember_full_copy(&p.id, Some(full.clone()));
        assert_eq!(full_version(&web, &p, &keys).map(|t| t.id), Some("audius:full".into()));
        save_file_with(&web, &full, |_, to| std::fs::write(to, b"x").map_err(|e| e.to_string()), |_| None).unwrap();
        assert_eq!(progress_of(&web, "pl", 0).map(|g| (g.done, g.total, g.none)), Some((1, 1, 0)));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn cache_trims_oldest_first() {
        let dir = std::env::temp_dir().join(format!("sono-cache-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for (i, name) in ["a", "b", "c"].iter().enumerate() {
            let d = dir.join(name);
            std::fs::create_dir_all(&d).unwrap();
            let f = d.join("song.mp3");
            std::fs::write(&f, vec![0u8; 100]).unwrap();
            let t = std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1000 + i as u64);
            std::fs::File::options().append(true).open(&f).unwrap().set_modified(t).unwrap();
        }
        trim_cache(&dir, 150);
        assert!(!dir.join("a/song.mp3").exists());
        assert!(!dir.join("b/song.mp3").exists());
        assert!(dir.join("c/song.mp3").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn cipher_fetch_lands_in_place_and_reuses_the_cache() {
        let dir = std::env::temp_dir().join(format!("sono-cipher-fetch-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let song = dir.join("abc").join("Mira Vale - Relay.mp3");
        let calls = std::sync::atomic::AtomicUsize::new(0);
        let fake = |_: &str, to: &Path| -> Result<(), String> {
            calls.fetch_add(1, Ordering::SeqCst);
            assert_ne!(to, song.as_path(), "never writes straight to the cached name");
            std::fs::create_dir_all(to.parent().unwrap()).unwrap();
            std::fs::write(to, b"ID3 pretend song").map_err(|e| e.to_string())
        };
        fetch_for_cipher(&song, "https://example.org/s.mp3", fake).unwrap();
        assert_eq!(std::fs::read(&song).unwrap(), b"ID3 pretend song");
        fetch_for_cipher(&song, "https://example.org/s.mp3", fake).unwrap();
        assert_eq!(calls.load(Ordering::SeqCst), 1, "a song already in the cache isn't fetched again");
        assert_eq!(std::fs::read_dir(song.parent().unwrap()).unwrap().count(), 1, "no leftovers");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn cipher_fetch_failure_leaves_nothing_behind() {
        let dir = std::env::temp_dir().join(format!("sono-cipher-fail-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let song = dir.join("x").join("song.mp3");
        let r = fetch_for_cipher(&song, "https://example.org/s.mp3", |_, _| Err("couldn't download that song".into()));
        assert!(r.is_err());
        assert!(!song.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn one_song_is_only_fetched_once_at_a_time() {
        let dir = std::env::temp_dir().join(format!("sono-fetch-once-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let song = dir.join("s").join("song.mp3");
        let calls = AtomicUsize::new(0);
        let slow = |_: &str, to: &Path| -> Result<(), String> {
            calls.fetch_add(1, Ordering::SeqCst);
            std::thread::sleep(std::time::Duration::from_millis(150));
            std::fs::create_dir_all(to.parent().unwrap()).unwrap();
            std::fs::write(to, b"ID3").map_err(|e| e.to_string())
        };
        // the player and the fetch-ahead both want it at the same moment
        std::thread::scope(|sc| {
            for _ in 0..3 {
                sc.spawn(|| fetch_once(&song, Some("https://example.org/s.mp3"), slow).unwrap());
            }
        });
        assert_eq!(calls.load(Ordering::SeqCst), 1, "the others waited for the first download");
        assert!(song.exists());
        // a failed fetch lets the next one try again
        let other = dir.join("t").join("song.mp3");
        assert!(fetch_once(&other, Some("u"), |_, _| Err("no".into())).is_err());
        assert!(fetch_once(&other, Some("u"), slow).is_ok());
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn lib_song(id: &str, title: &str, artist: &str, duration: f64, path: PathBuf) -> library::Track {
        library::Track {
            id: id.into(),
            path,
            title: title.into(),
            artist: artist.into(),
            album: String::new(),
            album_id: String::new(),
            album_artist: String::new(),
            track_no: None,
            disc: None,
            year: None,
            duration,
        }
    }

    fn preview(title: &str, artist: &str, duration: f64) -> WebTrack {
        WebTrack {
            id: format!("deezer:{title}"),
            source: "deezer".into(),
            title: title.into(),
            artist: artist.into(),
            duration,
            stream: "deezer-preview:1".into(),
            preview: true,
            canonical: true,
            ..Default::default()
        }
    }

    #[test]
    fn a_preview_you_have_a_file_of_plays_your_file() {
        let dir = std::env::temp_dir().join(format!("sono-mine-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("buddy.mp3");
        std::fs::write(&file, b"x").unwrap();
        let tracks = vec![
            lib_song("other", "Buddy Holly", "Someone Else", 159.0, dir.join("other.mp3")),
            lib_song("mine", "Buddy Holly (Remastered 2004)", "Weezer", 160.0, file.clone()),
        ];
        let p = preview("Buddy Holly", "Weezer", 159.0);
        assert_eq!(own_copy(&tracks, &p).map(|t| t.id.as_str()), Some("mine"));
        // a live take of 7 minutes isn't the same song; a full online copy needs no file
        assert!(own_copy(&tracks, &preview("Buddy Holly", "Weezer", 420.0)).is_none());
        assert!(own_copy(&tracks, &WebTrack { preview: false, stream: "https://x".into(), ..p.clone() }).is_none());
        // features in the name don't matter
        assert!(own_copy(&tracks, &preview("Buddy Holly", "Weezer, Someone", 0.0)).is_some());

        let st = AppState::new(dir.join("data"));
        st.library.lock().unwrap().tracks = tracks;
        let web = WebState::new(&dir.join("data"), dir.join("Music"));
        let q = play_item(&st, &web, &p);
        assert_eq!((q.path.as_path(), q.url.as_deref()), (file.as_path(), None), "plays the file, in full");
        let mut shown = vec![p.clone(), preview("Say It Ain't So", "Weezer", 258.0)];
        mark_mine(&st, &mut shown);
        assert_eq!(shown[0].mine.as_deref(), Some("mine"));
        assert!(shown[1].mine.is_none());
        // the file's gone: back to the preview
        std::fs::remove_file(&file).unwrap();
        assert!(play_item(&st, &web, &shown[0]).url.is_some());
    }

    #[test]
    fn full_copies_found_later_replace_previews_and_are_remembered() {
        let dir = std::env::temp_dir().join(format!("sono-full-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let web = WebState::new(&dir, dir.join("Music"));
        let p = preview("Scarlet Begonias", "Grateful Dead", 255.0);
        let full = WebTrack { id: "archive:gd/a.mp3".into(), source: "archive".into(), stream: "https://archive/a.mp3".into(), ..song("x") };
        web.remember_full_copy(&p.id, Some(full.clone()));
        web.remember_full_copy("deezer:nobody-has-it", None);
        assert_eq!(play_item(&AppState::new(dir.join("data")), &web, &p).url.as_deref(), Some("https://archive/a.mp3"));
        let again = WebState::new(&dir, dir.join("Music"));
        assert_eq!(again.full_copy(&p).map(|t| t.id), Some(full.id.clone()), "kept across restarts");
        assert!(!again.full_copies.lock().unwrap().contains_key("deezer:nobody-has-it"), "misses are looked for again next time");

        // a playlist's preview gets the copy too, and a song nobody had plays your file once you have it
        let st = AppState::new(dir.join("data"));
        let file = dir.join("mine.mp3");
        std::fs::write(&file, b"x").unwrap();
        st.library.lock().unwrap().tracks = vec![lib_song("m", "Lost Song", "Nobody Famous", 200.0, file.clone())];
        *again.playlists.lock().unwrap() = vec![Playlist {
            id: "p".into(),
            items: vec![
                PItem { title: p.title.clone(), web: Some(p.clone()), ..Default::default() },
                PItem { title: "Lost Song".into(), artist: "Nobody Famous".into(), ..Default::default() },
            ],
            ..Default::default()
        }];
        assert!(upgrade_playlists(&st, &again));
        let all = again.playlists.lock().unwrap().clone();
        assert_eq!(all[0].items[0].web.as_ref().map(|w| w.id.as_str()), Some("archive:gd/a.mp3"));
        assert_eq!(all[0].items[1].local.as_deref(), Some(file.as_path()));
        assert!(!upgrade_playlists(&st, &again), "nothing left to do");
    }

    #[test]
    fn liking_songs() {
        let web = |id: &str| PItem { title: id.into(), web: Some(WebTrack { id: id.into(), ..Default::default() }), ..Default::default() };
        let file = |p: &str| PItem { title: p.into(), local: Some(p.into()), ..Default::default() };
        let mut all = vec![Playlist { id: "x".into(), ..Default::default() }];
        let titles = |all: &[Playlist]| all[1].items.iter().map(|i| i.title.clone()).collect::<Vec<_>>();
        like(&mut all, vec![web("a")], false);
        assert_eq!(all.len(), 1, "taking a song out makes no empty list");
        like(&mut all, vec![web("a"), web("a")], true);
        like(&mut all, vec![file("/b"), web("a"), file("/c")], true);
        assert_eq!((all.len(), all[1].id.as_str()), (2, LIKED));
        assert_eq!(titles(&all), ["/b", "/c", "a"]);
        like(&mut all, vec![file("/b"), web("a")], false);
        assert_eq!(titles(&all), ["/c"]);
        // a liked file from another device, by name only
        all[1].items.push(PItem { title: "Lost".into(), artist: "M".into(), ..Default::default() });
        like(&mut all, vec![PItem { title: "Lost".into(), artist: "M".into(), ..Default::default() }], false);
        assert_eq!(titles(&all), ["/c"]);
    }

    #[test]
    fn playlists_from_older_files_still_load() {
        let p: Vec<Playlist> = serde_json::from_str(r#"[{"id":"x","name":"Old","items":[{"title":"t"}]}]"#).unwrap();
        assert_eq!(p[0].items[0].title, "t");
        assert!(p[0].items[0].web.is_none());
    }
}

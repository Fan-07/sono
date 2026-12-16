//! The public library and playlists: searching free online music, playing it, saving it
//! for offline, and playlists that mix your own files with online songs.
//!
//! Online songs play from a cache: the first time one plays it's downloaded into the cache
//! folder, then it plays like any file. The next song in the queue is fetched ahead of time.
//! "Download" keeps a song for good, in Music/Sono, and adds it to the library.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

use base64::Engine as _;
use serde::{Deserialize, Serialize};
use sono_core::library;
use sono_core::online::{self, Found, Keys, Sources, WebTrack};
use tauri::{AppHandle, Emitter, Manager, State};

use crate::commands::{blocking, fail, Fail};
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
    /// An online song.
    pub web: Option<WebTrack>,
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
    pub description: String,
    pub items: Vec<PItem>,
    /// Where it was imported from, if it was.
    pub source: Option<String>,
    pub created: u64,
}

pub struct WebState {
    keys: Mutex<Keys>,
    keys_path: PathBuf,
    playlists: Mutex<Vec<Playlist>>,
    playlists_path: PathBuf,
    cache_dir: PathBuf,
    music_dir: PathBuf,
    /// Cover art fetched this session, by album id.
    art: Mutex<HashMap<String, Option<String>>>,
    /// Where the art is for songs that searches turned up, by song id.
    seen_art: Mutex<HashMap<String, String>>,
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
        let st = WebState {
            keys: Mutex::new(read(&keys_path).and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()),
            keys_path,
            playlists: Mutex::new(read(&playlists_path).and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()),
            playlists_path,
            cache_dir: data_dir.join("stream-cache"),
            music_dir,
            art: Mutex::new(HashMap::new()),
            seen_art: Mutex::new(HashMap::new()),
        };
        let dir = st.cache_dir.clone();
        std::thread::spawn(move || trim_cache(&dir, CACHE_LIMIT));
        st
    }

    fn save_playlists(&self) -> Res<()> {
        let json = serde_json::to_vec(&*self.playlists.lock().unwrap()).map_err(|e| fail(e.to_string()))?;
        write_atomic(&self.playlists_path, &json).map_err(|e| fail(format!("couldn't save playlists: {e}")))
    }
}

fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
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

/// Where a downloaded copy of an online song is kept (Music/Sono).
fn saved_path(st: &WebState, t: &WebTrack) -> PathBuf {
    st.music_dir.join(online::file_name_for(t))
}

/// A queue entry for an online song. A song you downloaded plays from your copy, so it
/// plays offline from playlists and Discover too, not just from the library.
pub fn web_qitem(st: &WebState, t: &WebTrack) -> QItem {
    let saved = saved_path(st, t);
    let (path, url) = if saved.is_file() { (saved, None) } else { (cache_path(st, t), Some(t.stream.clone())) };
    QItem {
        id: t.id.clone(),
        path,
        title: t.title.clone(),
        artist: t.artist.clone(),
        album: if t.album.is_empty() { source_name(&t.source).to_string() } else { t.album.clone() },
        album_id: format!("web:{}", t.id),
        duration: t.duration,
        url,
        art: t.art.clone(),
    }
}

/// Which of these online songs can play with no internet (downloaded, or still in the
/// cache from playing them), by id.
#[tauri::command]
pub fn web_offline_ready(web: State<'_, WebState>, tracks: Vec<WebTrack>) -> Vec<String> {
    tracks.into_iter().filter(|t| saved_path(&web, t).is_file() || cache_path(&web, t).is_file()).map(|t| t.id).collect()
}

fn source_name(s: &str) -> &str {
    match s {
        "audius" => "Audius",
        "archive" => "Internet Archive",
        "jamendo" => "Jamendo",
        "openverse" => "Openverse",
        "ccmixter" => "ccMixter",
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

/// Fetch the next online song in the queue in the background, so it starts right away.
pub fn prefetch_next(app: &AppHandle) {
    let st = app.state::<AppState>();
    let next = {
        let q = st.queue.lock().unwrap();
        q.next_index().and_then(|i| q.order.get(i)).and_then(|&i| q.items.get(i)).cloned()
    };
    // (no point trying while offline; it's fetched when it's played, if the internet's back)
    if let Some(item) = next.filter(|i| i.url.is_some() && !i.path.exists() && crate::connection::is_online()) {
        std::thread::spawn(move || {
            let _ = fetch_if_needed(&item.path, item.url.as_deref());
        });
    }
}

/// Cover art for online songs (album ids starting "web:"), as a `data:` URL.
/// `None` means "not an online song": the caller looks in files instead.
pub fn cover(app: &AppHandle, album_id: &str) -> Option<Option<String>> {
    let id = album_id.strip_prefix("web:")?;
    let web = app.state::<WebState>();
    if let Some(hit) = web.art.lock().unwrap().get(album_id) {
        return Some(hit.clone());
    }
    let url = web.seen_art.lock().unwrap().get(id).cloned().or_else(|| {
        let q = app.state::<AppState>();
        let q = q.queue.lock().unwrap();
        q.items.iter().find(|i| i.id == id).and_then(|i| i.art.clone())
    })
    .or_else(|| {
        let pl = web.playlists.lock().unwrap();
        pl.iter().flat_map(|p| &p.items).filter_map(|i| i.web.as_ref()).find(|w| w.id == id).and_then(|w| w.art.clone())
    });
    let Some(url) = url else {
        web.art.lock().unwrap().insert(album_id.to_string(), None);
        return Some(None);
    };
    // fetched before, maybe in an earlier session: it's on disk, and shows offline too
    let on_disk = art_path(&web, &url);
    if let Some(data) = std::fs::read_to_string(&on_disk).ok().filter(|d| d.starts_with("data:image/")) {
        web.art.lock().unwrap().insert(album_id.to_string(), Some(data.clone()));
        return Some(Some(data));
    }
    if !crate::connection::is_online() {
        return Some(None); // not remembered as missing: it's tried again once we're back online
    }
    let data = image_data_url(&url);
    match &data {
        Some(d) => {
            let _ = write_atomic(&on_disk, d.as_bytes());
        }
        // a picture that didn't come: only remember that if the internet is fine (the
        // picture's really not there), not when it was the connection
        None if !crate::connection::check(app) => return Some(None),
        None => {}
    }
    web.art.lock().unwrap().insert(album_id.to_string(), data.clone());
    Some(data)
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
    let web = app.state::<WebState>();
    let mut seen = web.seen_art.lock().unwrap();
    if seen.len() > 5000 {
        seen.clear();
    }
    for t in &found.tracks {
        if let Some(a) = &t.art {
            seen.insert(t.id.clone(), a.clone());
        }
    }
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

#[tauri::command]
pub async fn web_suggest(app: AppHandle, taste: Vec<String>) -> Res<Found> {
    blocking(move || {
        let keys = app.state::<WebState>().keys.lock().unwrap().clone();
        offline_check(&app, remember_art(&app, online::suggest(&taste, &keys)))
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
pub async fn web_play(app: AppHandle, tracks: Vec<WebTrack>, start: usize) -> Res<Status> {
    let items: Vec<QItem> = {
        let web = app.state::<WebState>();
        tracks.iter().map(|t| web_qitem(&web, t)).collect()
    };
    crate::commands::replace_queue(app, items, start).await
}

/// "Play next" or "Add to queue" for online songs.
#[tauri::command]
pub async fn web_queue(app: AppHandle, tracks: Vec<WebTrack>, next: bool) -> Res<Status> {
    let items: Vec<QItem> = {
        let web = app.state::<WebState>();
        tracks.iter().map(|t| web_qitem(&web, t)).collect()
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
    if !track.downloadable {
        return Err(fail("the artist only allows streaming this song, not downloading it"));
    }
    blocking(move || {
        let web = app.state::<WebState>();
        let to = saved_path(&web, &track);
        let existed = to.exists();
        if !existed {
            // already played it? then it's in the cache: no need to download it twice
            let cached = cache_path(&web, &track);
            if !(cached.exists() && std::fs::copy(&cached, &to).is_ok()) {
                online::download(&track.stream, &to).map_err(|e| crate::connection::explain(&app, e))?;
            }
            let art = track.art.as_deref().and_then(|u| online::get(u, &[]).ok());
            online::tag_file(&to, &track, art);
        }
        add_to_library(&app, &web.music_dir, &to)?;
        Ok(Saved { path: to, existed })
    })
    .await
}

/// Put one new file into the library (and its folder into the library's folders), without
/// rescanning everything.
fn add_to_library(app: &AppHandle, folder: &Path, file: &Path) -> Res<()> {
    let st = app.state::<AppState>();
    let track = library::read_track(file);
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
pub fn playlists_get(web: State<'_, WebState>) -> Vec<Playlist> {
    web.playlists.lock().unwrap().clone()
}

fn now_secs() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

fn new_id() -> String {
    library::id_of(&format!("{:?}{}", std::time::SystemTime::now(), std::process::id()))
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
    web.playlists.lock().unwrap().retain(|p| p.id != id);
    web.save_playlists()?;
    Ok(web.playlists.lock().unwrap().clone())
}

/// Add songs to the end of a playlist.
#[tauri::command]
pub fn playlist_add(web: State<'_, WebState>, st: State<'_, AppState>, id: String, local_ids: Vec<String>, tracks: Vec<WebTrack>) -> Res<Vec<Playlist>> {
    let mut new: Vec<PItem> = {
        let lib = st.library.lock().unwrap();
        lib.tracks_by_ids(&local_ids)
            .into_iter()
            .map(|t| PItem { title: t.title.clone(), artist: t.artist.clone(), album: t.album.clone(), duration: t.duration, local: Some(t.path.clone()), web: None })
            .collect()
    };
    new.extend(tracks.into_iter().map(|t| PItem { title: t.title.clone(), artist: t.artist.clone(), album: t.album.clone(), duration: t.duration, local: None, web: Some(t) }));
    {
        let mut all = web.playlists.lock().unwrap();
        let p = all.iter_mut().find(|p| p.id == id).ok_or_else(|| fail("that playlist is gone"))?;
        p.items.extend(new);
    }
    web.save_playlists()?;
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
        return Some(QItem {
            id: t.id,
            path: t.path,
            title: t.title,
            artist: t.artist,
            album: t.album,
            album_id: t.album_id,
            duration: t.duration,
            url: None,
            art: None,
        });
    }
    item.web.as_ref().map(|w| web_qitem(web, w))
}

/// Play a playlist from song `start` (its place in the playlist). Songs that can't play
/// (not found online, or a file that's gone) are left out.
#[tauri::command]
pub async fn playlist_play(app: AppHandle, id: String, start: usize) -> Res<Status> {
    let (items, first) = {
        let st = app.state::<AppState>();
        let web = app.state::<WebState>();
        let all = web.playlists.lock().unwrap();
        let p = all.iter().find(|p| p.id == id).ok_or_else(|| fail("that playlist is gone"))?;
        let mut first = 0;
        let mut items = Vec::new();
        for (i, it) in p.items.iter().enumerate() {
            if let Some(q) = playable(&st, &web, it) {
                if i < start {
                    first += 1;
                }
                items.push(q);
            }
        }
        (items, first)
    };
    if items.is_empty() {
        return Err(fail("none of these songs can play yet"));
    }
    let first = first.min(items.len() - 1);
    crate::commands::replace_queue(app, items, first).await
}

#[derive(Clone, Serialize)]
struct ImportProgress {
    done: usize,
    total: usize,
    found: usize,
}

/// Read a playlist from a Spotify / YouTube (Music) link or pasted text, find each song on
/// the free libraries, and save it as a new playlist. Songs that aren't free anywhere are
/// kept, greyed out, so you can see what's missing (and try again later).
#[tauri::command]
pub async fn playlist_import(app: AppHandle, input: String) -> Res<Vec<Playlist>> {
    blocking(move || {
        let link = input.trim().starts_with("http");
        let imported = online::read_playlist(&input).map_err(|e| if link { crate::connection::explain(&app, e) } else { fail(e) })?;
        // every song is looked up online next: with no internet they'd all come back "not found"
        if !crate::connection::check(&app) {
            return Err(crate::connection::offline());
        }
        let keys = app.state::<WebState>().keys.lock().unwrap().clone();
        let total = imported.songs.len();
        let _ = app.emit("sono://import", ImportProgress { done: 0, total, found: 0 });
        let items = match_all(&app, &imported.songs, &keys);
        let picture = imported.picture.as_deref().and_then(image_data_url);
        let link = input.trim();
        let playlist = Playlist {
            id: new_id(),
            name: imported.name,
            icon: "🎵".into(),
            picture,
            description: String::new(),
            items,
            source: (!link.contains('\n') && link.starts_with("http")).then(|| link.to_string()),
            created: now_secs(),
        };
        let web = app.state::<WebState>();
        web.playlists.lock().unwrap().insert(0, playlist);
        web.save_playlists()?;
        Ok(web.playlists.lock().unwrap().clone())
    })
    .await
}

/// Look again for the songs of a playlist that weren't found before.
#[tauri::command]
pub async fn playlist_rematch(app: AppHandle, id: String) -> Res<Vec<Playlist>> {
    blocking(move || {
        let web = app.state::<WebState>();
        let missing: Vec<(usize, online::Wanted)> = {
            let all = web.playlists.lock().unwrap();
            let p = all.iter().find(|p| p.id == id).ok_or_else(|| fail("that playlist is gone"))?;
            p.items
                .iter()
                .enumerate()
                .filter(|(_, i)| i.local.is_none() && i.web.is_none())
                .map(|(n, i)| (n, online::Wanted { title: i.title.clone(), artist: i.artist.clone(), duration: i.duration }))
                .collect()
        };
        if !missing.is_empty() && !crate::connection::check(&app) {
            return Err(crate::connection::offline());
        }
        let keys = web.keys.lock().unwrap().clone();
        let wanted: Vec<online::Wanted> = missing.iter().map(|(_, w)| w.clone()).collect();
        let _ = app.emit("sono://import", ImportProgress { done: 0, total: wanted.len(), found: 0 });
        let found = match_all(&app, &wanted, &keys);
        {
            let mut all = web.playlists.lock().unwrap();
            if let Some(p) = all.iter_mut().find(|p| p.id == id) {
                for ((n, _), item) in missing.iter().zip(found) {
                    if item.web.is_some()
                        && let Some(slot) = p.items.get_mut(*n)
                    {
                        slot.web = item.web;
                    }
                }
            }
        }
        web.save_playlists()?;
        Ok(web.playlists.lock().unwrap().clone())
    })
    .await
}

/// Find many songs at once, a few at a time, telling the interface how far along it is.
/// Songs already in your own library are used first.
fn match_all(app: &AppHandle, songs: &[online::Wanted], keys: &Keys) -> Vec<PItem> {
    let local: Vec<(String, String, PathBuf)> = {
        let st = app.state::<AppState>();
        let lib = st.library.lock().unwrap();
        lib.tracks.iter().map(|t| (online::norm(&t.title), online::norm(&t.artist), t.path.clone())).collect()
    };
    let done = AtomicUsize::new(0);
    let found = AtomicUsize::new(0);
    let total = songs.len();
    let next = AtomicUsize::new(0);
    let out: Mutex<Vec<Option<PItem>>> = Mutex::new(vec![None; total]);
    std::thread::scope(|scope| {
        for _ in 0..6.min(total.max(1)) {
            scope.spawn(|| loop {
                let i = next.fetch_add(1, Ordering::SeqCst);
                let Some(w) = songs.get(i) else { break };
                let (nt, na) = (online::norm(&w.title), online::norm(&w.artist));
                let mine = local.iter().find(|(t, a, _)| *t == nt && (na.is_empty() || *a == na || a.contains(&na) || na.contains(a.as_str()))).map(|l| l.2.clone());
                let web = if mine.is_some() { None } else { online::find_free(&w.title, &w.artist, keys) };
                let hit = mine.is_some() || web.is_some();
                out.lock().unwrap()[i] = Some(PItem { title: w.title.clone(), artist: w.artist.clone(), album: String::new(), duration: w.duration, local: mine, web });
                let d = done.fetch_add(1, Ordering::SeqCst) + 1;
                let f = found.fetch_add(hit as usize, Ordering::SeqCst) + hit as usize;
                let _ = app.emit("sono://import", ImportProgress { done: d, total, found: f });
            });
        }
    });
    out.into_inner().unwrap().into_iter().flatten().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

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

    #[test]
    fn playlists_from_older_files_still_load() {
        let p: Vec<Playlist> = serde_json::from_str(r#"[{"id":"x","name":"Old","items":[{"title":"t"}]}]"#).unwrap();
        assert_eq!(p[0].items[0].title, "t");
        assert!(p[0].items[0].web.is_none());
    }
}

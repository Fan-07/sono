//! Everything the interface can ask the backend to do.
//!
//! Slow work (decoding, scanning, hiding) runs on a blocking thread so the window never
//! stalls. Errors reach the interface as `{ code, message }`, so it can react to the kind
//! of failure (for example, ask for a passphrase) and still show plain words.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use base64::Engine as _;
use serde::{Deserialize, Serialize};
use sono_core::audio::{self, Audio};
use sono_core::dsp::spectrogram;
use sono_core::library::{self, Album, Track};
use sono_core::stego::{self, Found, HideOptions, Ink, Payload, Strength};
use sono_core::Error as CoreError;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::state::{self, AppState, Loaded, QItem, Repeat, Status};

#[derive(Debug, Serialize)]
pub struct Fail {
    code: &'static str,
    pub(crate) message: String,
}

impl From<CoreError> for Fail {
    fn from(e: CoreError) -> Fail {
        let code = match &e {
            CoreError::NotFound => "not_found",
            CoreError::NeedsPassphrase => "needs_passphrase",
            CoreError::WrongPassphrase => "wrong_passphrase",
            CoreError::Damaged => "damaged",
            CoreError::TooLarge { .. } => "too_large",
            CoreError::Unsupported(_) => "unsupported",
            CoreError::Device(_) => "device",
            _ => "error",
        };
        Fail { code, message: e.to_string() }
    }
}

pub(crate) fn fail(message: impl Into<String>) -> Fail {
    Fail { code: "error", message: message.into() }
}

impl Fail {
    pub(crate) fn new(code: &'static str, message: impl Into<String>) -> Fail {
        Fail { code, message: message.into() }
    }
}

type Res<T> = Result<T, Fail>;

pub(crate) async fn blocking<T: Send + 'static>(f: impl FnOnce() -> Res<T> + Send + 'static) -> Res<T> {
    tauri::async_runtime::spawn_blocking(f).await.map_err(|e| {
        // a crash: the details are for the log, not for whoever is listening to music
        eprintln!("sono: {e}");
        Fail::new("crash", "Something went wrong inside Sono. Try that again.")
    })?
}

fn file_name(p: &Path) -> String {
    p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| p.display().to_string())
}

// ---------------------------------------------------------------- library

#[derive(Serialize)]
pub struct LibraryView {
    folders: Vec<PathBuf>,
    albums: Vec<Album>,
    tracks: Vec<Track>,
    /// Albums that were merged and can be taken apart again.
    merges: Vec<MergeView>,
}

#[derive(Serialize)]
pub struct MergeView {
    id: String,
    /// The songs that joined another album.
    tracks: Vec<String>,
}

pub(crate) fn view(st: &AppState) -> LibraryView {
    let merges = st.merges.lock().unwrap().iter().map(|m| MergeView { id: m.id.clone(), tracks: m.songs.iter().map(|s| library::id_of(&s.path.to_string_lossy())).collect() }).collect();
    let lib = st.library.lock().unwrap();
    LibraryView { folders: lib.folders.clone(), albums: lib.albums(), tracks: lib.tracks.clone(), merges }
}

#[tauri::command]
pub fn library_get(st: State<'_, AppState>) -> LibraryView {
    view(&st)
}

/// Scanning happens on a copy of the library so playback and browsing keep working.
async fn rescan_with(app: AppHandle, change: impl FnOnce(&mut library::Library) + Send + 'static) -> Res<LibraryView> {
    blocking(move || {
        let st = app.state::<AppState>();
        // one at a time: two folders added quickly (or a download landing mid-scan) used to
        // have the slower scan put back a library without the other's songs
        let _one = st.scanning.lock().unwrap_or_else(|e| e.into_inner());
        let mut lib = st.library.lock().unwrap().clone();
        change(&mut lib);
        lib.scan();
        lib.save(&st.lib_path).map_err(|e| fail(format!("couldn't save the library: {e}")))?;
        *st.library.lock().unwrap() = lib;
        crate::web::note_library(&app);
        st.covers.lock().unwrap().clear();
        Ok(view(&st))
    })
    .await
}

#[tauri::command]
pub async fn library_add_folder(app: AppHandle, path: PathBuf) -> Res<LibraryView> {
    rescan_with(app, move |lib| lib.add_folder(path)).await
}

#[tauri::command]
pub async fn library_remove_folder(app: AppHandle, path: PathBuf) -> Res<LibraryView> {
    rescan_with(app, move |lib| lib.remove_folder(&path)).await
}

#[tauri::command]
pub async fn library_rescan(app: AppHandle) -> Res<LibraryView> {
    // (on Sono Offline, songs that came or went on the phone first)
    let _ = crate::phone_music::phone_music(app.clone(), false).await;
    rescan_with(app, |_| {}).await
}

#[derive(Serialize)]
pub struct Edited {
    library: LibraryView,
    done: usize,
    /// The songs that couldn't be changed: title and why.
    failed: Vec<(String, String)>,
    /// The merge this was, for [`library_unmerge`].
    merged: Option<String>,
}

/// Change the album, artist, year... of many songs at once, inside the files themselves.
/// The queue and your playlists pick the new names up too.
#[tauri::command]
pub async fn library_edit_tags(app: AppHandle, ids: Vec<String>, edit: library::TagEdit) -> Res<Edited> {
    let edit = edit.cleaned();
    if ids.is_empty() || edit.is_empty() {
        return Err(fail("nothing to change yet: fill in at least one box"));
    }
    let change = library::Change::edit(&edit);
    blocking(move || write_songs(&app, &ids, |w, p| w.edit(p, &change))).await
}

/// Call an artist something else on these songs. Guests on them keep their names.
#[tauri::command]
pub async fn library_rename_artist(app: AppHandle, ids: Vec<String>, from: String, to: String) -> Res<Edited> {
    if ids.is_empty() || to.trim().is_empty() {
        return Err(fail("type the new name first"));
    }
    let change = library::Change::artist(&from, &to);
    blocking(move || write_songs(&app, &ids, |w, p| w.edit(p, &change))).await
}

/// Make `from` (albums) part of the album `into`: their songs get its name, artist, year and
/// cover, in the files. What they said before is kept, for [`library_unmerge`].
#[tauri::command]
pub async fn library_merge_albums(app: AppHandle, from: Vec<String>, into: String) -> Res<Edited> {
    blocking(move || {
        let st = app.state::<AppState>();
        let lib = st.library.lock().unwrap().clone();
        let ids: Vec<String> = lib.tracks.iter().filter(|t| t.album_id != into && from.contains(&t.album_id)).map(|t| t.id.clone()).collect();
        let (edit, cover) = lib.album_details(&into).ok_or_else(|| fail("that album isn't there any more"))?;
        if ids.is_empty() {
            return Err(fail("pick another album to merge with this one"));
        }
        let mut merge = library::Merge { id: now_ms().to_string(), into: edit.album.clone().unwrap_or_default(), songs: vec![] };
        let kept = st.merges_dir.join(&merge.id);
        // everything that's about to be replaced is put away before the first song changes
        for t in lib.tracks_by_ids(&ids) {
            let (mut was, pictures) = library::before(&t.path);
            if cover.is_some() {
                was.pictures_changed = true;
                for (kind, bytes) in pictures {
                    let name = library::hash_of(&bytes);
                    if !kept.join(&name).exists() {
                        std::fs::create_dir_all(&kept)
                            .and_then(|_| library::write_replace(&kept.join(&name), &bytes))
                            .map_err(|e| fail(format!("couldn't keep the old covers for Undo, so nothing was changed: {e}")))?;
                    }
                    was.pictures.push((kind, name));
                }
            }
            merge.songs.push(was);
        }
        st.merges.lock().unwrap().push(merge.clone());
        let undone = |st: &AppState| {
            st.merges.lock().unwrap().retain(|m| m.id != merge.id);
            let _ = std::fs::remove_dir_all(&kept);
            let _ = save_merges(st);
        };
        if let Err(e) = save_merges(&st) {
            undone(&st);
            return Err(fail(format!("couldn't keep what's needed for Undo, so nothing was changed: {e}")));
        }
        // (one of each: the picture is read once, not for every song)
        let same = library::Change::into_album(edit.clone(), cover.clone());
        let keep_year = library::Change::into_album(library::TagEdit { year: None, ..edit.clone() }, cover);
        let year: std::collections::HashMap<&PathBuf, Option<u16>> = lib.tracks.iter().map(|t| (&t.path, t.year)).collect();
        let mut moved = std::collections::HashSet::new();
        let done = write_songs(&app, &ids, |w, p| {
            // (a song that already says this year may know the day too: that stays)
            w.edit(p, if year.get(&p.to_path_buf()).copied().flatten() == edit.year { &keep_year } else { &same })?;
            moved.insert(p.to_path_buf());
            Ok(())
        });
        match done {
            Ok(mut d) if d.done > 0 => {
                if let Some(m) = st.merges.lock().unwrap().iter_mut().find(|m| m.id == merge.id) {
                    m.songs.retain(|s| moved.contains(&s.path));
                }
                let _ = save_merges(&st);
                d.merged = Some(merge.id);
                d.library = view(&st);
                Ok(d)
            }
            other => {
                undone(&st);
                other
            }
        }
    })
    .await
}

/// Take a merge apart again: every song says what it said before.
#[tauri::command]
pub async fn library_unmerge(app: AppHandle, id: String) -> Res<Edited> {
    blocking(move || {
        let st = app.state::<AppState>();
        let merge = st.merges.lock().unwrap().iter().find(|m| m.id == id).cloned().ok_or_else(|| fail("that was undone already"))?;
        let kept = st.merges_dir.join(&id);
        let ids: Vec<String> = merge.songs.iter().map(|s| library::id_of(&s.path.to_string_lossy())).collect();
        let mut missing = vec![];
        let mut done = write_songs(&app, &ids, |w, p| {
            let was = merge.songs.iter().find(|s| s.path == p).ok_or("Sono doesn't know what it said before")?;
            let mut pictures = vec![];
            for (kind, name) in &was.pictures {
                pictures.push((*kind, std::fs::read(kept.join(name)).map_err(|_| "its old cover is gone")?));
            }
            let r = w.edit(p, &library::Change::back(was.clone(), pictures));
            if r.is_err() {
                missing.push(was.clone());
            }
            r
        })?;
        // songs it couldn't reach this time can still be tried again
        {
            let mut all = st.merges.lock().unwrap();
            if missing.is_empty() {
                all.retain(|m| m.id != id);
                let _ = std::fs::remove_dir_all(&kept);
            } else if let Some(m) = all.iter_mut().find(|m| m.id == id) {
                m.songs = missing;
            }
        }
        save_merges(&st).map_err(|e| fail(format!("couldn't save: {e}")))?;
        done.library = view(&st);
        Ok(done)
    })
    .await
}

fn save_merges(st: &AppState) -> std::io::Result<()> {
    let json = serde_json::to_vec(&*st.merges.lock().unwrap()).map_err(std::io::Error::other)?;
    std::fs::create_dir_all(&st.merges_dir)?;
    library::write_replace(&st.merges_dir.join("merges.json"), &json)
}

fn now_ms() -> u128 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis())
}

/// Write these songs' files with `write`, then bring the library, the queue, the playlists and
/// (on a phone) the phone's own music list up to date.
fn write_songs(app: &AppHandle, ids: &[String], mut write: impl FnMut(&crate::phone_music::Writer, &std::path::Path) -> Result<(), String>) -> Res<Edited> {
    let st = app.state::<AppState>();
    // the phone's own songs need an OK from the person first (Sono Offline)
    let phones_own = {
        let lib = st.library.lock().unwrap();
        let own: std::collections::HashSet<&PathBuf> = lib.files.iter().collect();
        lib.tracks_by_ids(ids).into_iter().map(|t| t.path.clone()).filter(|p| own.contains(p)).collect()
    };
    let writer = crate::phone_music::Writer::new(app, phones_own)?;
    let _one = st.scanning.lock().unwrap_or_else(|e| e.into_inner());
    // on a copy, so browsing and playing carry on while the files are written
    let mut lib = st.library.lock().unwrap().clone();
    let (done, failed) = lib.edit_tags_with(ids, |p| write(&writer, p));
    lib.save(&st.lib_path).map_err(|e| fail(format!("couldn't save the library: {e}")))?;
    let changed: Vec<Track> = lib.tracks_by_ids(ids).into_iter().cloned().collect();
    *st.library.lock().unwrap() = lib;
    crate::web::note_library(app);
    writer.done(changed.iter().map(|t| t.path.clone()).collect());
    st.covers.lock().unwrap().clear();
    {
        let mut q = st.queue.lock().unwrap();
        for item in &mut q.items {
            if let Some(t) = changed.iter().find(|t| t.path == item.path) {
                *item = qitem(t);
            }
        }
    }
    crate::web::rename_in_playlists(app, &changed)?;
    let _ = app.emit("sono://status", state::status(&st));
    Ok(Edited { library: view(&st), done, failed, merged: None })
}

/// Cover art for an album (or a single track) as a `data:` URL, or null when there is none.
#[tauri::command]
pub async fn cover(app: AppHandle, album_id: String) -> Res<Option<String>> {
    blocking(move || {
        if let Some(online) = crate::web::cover(&app, &album_id) {
            return Ok(online);
        }
        let st = app.state::<AppState>();
        if let Some(hit) = st.covers.lock().unwrap().get(&album_id) {
            return Ok(hit.clone());
        }
        let mut paths = st.library.lock().unwrap().cover_files(&album_id);
        if paths.is_empty() {
            let q = st.queue.lock().unwrap();
            paths.extend(q.items.iter().find(|t| t.album_id == album_id || t.id == album_id).map(|t| t.path.clone()));
        }
        let url = paths
            .iter()
            .find_map(|p| library::cover_thumb_kept(p, 512, &st.covers_dir))
            .map(|jpg| format!("data:image/jpeg;base64,{}", base64::engine::general_purpose::STANDARD.encode(jpg)));
        st.covers.lock().unwrap().insert(album_id, url.clone());
        Ok(url)
    })
    .await
}

// ---------------------------------------------------------------- playback

fn qitem(t: &Track) -> QItem {
    QItem {
        id: t.id.clone(),
        path: t.path.clone(),
        title: t.title.clone(),
        artist: t.artist.clone(),
        album: t.album.clone(),
        album_id: t.album_id.clone(),
        duration: t.duration,
        url: None,
        art: None,
        song: None,
    }
}

/// Play `items` from `first` instead of the queue. `or_next`: the whole list was asked for, so
/// a song in it that can't play is skipped. Otherwise it's that song or none.
pub(crate) async fn replace_queue(app: AppHandle, items: Vec<QItem>, first: usize, or_next: bool) -> Res<Status> {
    if items.is_empty() {
        return Err(fail("nothing to play"));
    }
    let before = {
        let st = app.state::<AppState>();
        let mut q = st.queue.lock().unwrap();
        let before = q.clone();
        q.items = items;
        q.similar.clear();
        q.order = (0..q.items.len()).collect();
        q.at = first.min(q.items.len() - 1);
        if q.shuffle {
            q.reorder();
        }
        before
    };
    blocking(move || {
        let at = app.state::<AppState>().queue.lock().unwrap().at;
        state::open_at(&app, at, or_next, Some(before)).map_err(fail)?;
        Ok(state::status(&app.state::<AppState>()))
    })
    .await
}

/// Play these library tracks, starting with `start`.
#[tauri::command]
pub async fn play_tracks(app: AppHandle, ids: Vec<String>, start: usize, whole: Option<bool>) -> Res<Status> {
    let items: Vec<QItem> = {
        let st = app.state::<AppState>();
        let lib = st.library.lock().unwrap();
        lib.tracks_by_ids(&ids).into_iter().map(qitem).collect()
    };
    replace_queue(app, items, start, whole.unwrap_or(false)).await
}

/// "Play next" (`next: true`) or "Add to queue". Starts playing if nothing was queued.
#[tauri::command]
pub async fn queue_add(app: AppHandle, ids: Vec<String>, next: bool) -> Res<Status> {
    let items: Vec<QItem> = {
        let st = app.state::<AppState>();
        let lib = st.library.lock().unwrap();
        lib.tracks_by_ids(&ids).into_iter().map(qitem).collect()
    };
    add_to_queue(app, items, next).await
}

pub(crate) async fn add_to_queue(app: AppHandle, items: Vec<QItem>, next: bool) -> Res<Status> {
    blocking(move || {
        let st = app.state::<AppState>();
        let was_empty = {
            let mut q = st.queue.lock().unwrap();
            let was_empty = q.items.is_empty();
            q.add(items, next);
            was_empty
        };
        if was_empty {
            state::start(&app, 0).map_err(fail)?;
        }
        let s = state::status(&st);
        let _ = app.emit("sono://status", s.clone());
        Ok(s)
    })
    .await
}

/// Take a song out of Up next (`index` is its place in the play order).
#[tauri::command]
pub fn queue_remove(app: AppHandle, st: State<'_, AppState>, index: usize) -> Res<Status> {
    st.queue.lock().unwrap().remove(index);
    let s = state::status(&st);
    let _ = app.emit("sono://status", s.clone());
    Ok(s)
}

/// Take several songs out of Up next. Each is its place in the play order and its id: a song
/// that has moved since (the music went on) is left alone.
#[tauri::command]
pub fn queue_remove_many(app: AppHandle, st: State<'_, AppState>, songs: Vec<(usize, String)>) -> Res<Status> {
    st.queue.lock().unwrap().remove_many(&songs);
    let s = state::status(&st);
    let _ = app.emit("sono://status", s.clone());
    Ok(s)
}

/// Move several songs of Up next to its top, in the order they're in.
#[tauri::command]
pub fn queue_play_next(app: AppHandle, st: State<'_, AppState>, songs: Vec<(usize, String)>) -> Res<Status> {
    st.queue.lock().unwrap().play_next(&songs);
    let s = state::status(&st);
    let _ = app.emit("sono://status", s.clone());
    Ok(s)
}

/// Empty Up next, keeping the song that's playing.
#[tauri::command]
pub fn queue_clear(app: AppHandle, st: State<'_, AppState>) -> Res<Status> {
    st.queue.lock().unwrap().clear_upcoming();
    let s = state::status(&st);
    let _ = app.emit("sono://status", s.clone());
    Ok(s)
}

/// Play files from anywhere on disk (opened or dropped), folders included.
#[tauri::command]
pub async fn play_files(app: AppHandle, paths: Vec<PathBuf>) -> Res<Status> {
    let paths = crate::phone::local_all(&app, paths).await?;
    let items = blocking(move || {
        let mut files = Vec::new();
        for p in paths {
            if p.is_dir() {
                let mut found: Vec<PathBuf> = walk(&p);
                found.sort();
                files.extend(found);
            } else if audio::is_audio_path(&p) {
                files.push(p);
            }
        }
        Ok(files.iter().map(|p| qitem(&library::read_track(p))).collect::<Vec<_>>())
    })
    .await?;
    if items.is_empty() {
        return Err(fail("none of those are audio files Sono can play"));
    }
    let whole = items.len() > 1;
    replace_queue(app, items, 0, whole).await
}

fn walk(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Ok(rd) = std::fs::read_dir(dir) {
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                out.extend(walk(&p));
            } else if audio::is_audio_path(&p) {
                out.push(p);
            }
        }
    }
    out
}

/// Jump to a position in the play order.
#[tauri::command]
pub async fn play_index(app: AppHandle, index: usize) -> Res<Status> {
    blocking(move || {
        state::pick(&app, index, None).map_err(fail)?;
        Ok(state::status(&app.state::<AppState>()))
    })
    .await
}

#[tauri::command]
pub fn toggle(app: AppHandle, st: State<'_, AppState>) -> Res<Status> {
    let e = st.engine().map_err(fail)?;
    if state::play_or_start(&app, &e) {
        e.toggle();
    }
    let s = state::status(&st);
    let _ = app.emit("sono://status", s.clone());
    Ok(s)
}

/// Quiet, whatever is playing or on its way: something else is about to be heard (a video).
#[tauri::command]
pub fn pause(app: AppHandle) -> Status {
    state::hold(&app);
    state::status(&app.state::<AppState>())
}

/// Skip to the next track (wrapping round unless repeat is off). Shared with the media keys.
pub fn go_next(app: &AppHandle) -> Result<(), String> {
    let st = app.state::<AppState>();
    // a picked song is still being looked up: the queue isn't its own yet, so there's no telling
    // what comes next
    if st.coming.lock().unwrap().is_some() {
        return Ok(());
    }
    let (to, n) = {
        let q = st.queue.lock().unwrap();
        (q.next_index(), q.items.len())
    };
    match to {
        Some(to) => state::go_on(app, to),
        None if n == 0 => Ok(()),
        // the last song: on to one that goes with it, if that can be found
        None if crate::similar::carries_on(&st.queue.lock().unwrap()) => {
            let ticket = state::hush(app, |_| Vec::new());
            if crate::similar::wait_for_one(app, ticket, false) && st.starts.is_current(ticket) {
                let at = st.queue.lock().unwrap().at + 1;
                return state::start(app, at);
            }
            state::unhush(app, ticket);
            if st.starts.is_current(ticket) { back_to_start(app, n) } else { Ok(()) }
        }
        None => back_to_start(app, n),
    }
}

/// Next on the last song, with nothing to go on to.
fn back_to_start(app: &AppHandle, n: usize) -> Result<(), String> {
    let st = app.state::<AppState>();
    match n {
        // the last song with repeat off: Next used to do nothing here, which felt broken.
        // Go back round to the top instead (or start a lone song over).
        1 => {
            let e = st.engine()?;
            e.seek_to(0.0);
            e.play();
            let _ = app.emit("sono://status", state::status(&st));
            Ok(())
        }
        _ => {
            let _ = app.emit("sono://toast", "Back to the start of the queue");
            state::start(app, 0)
        }
    }
}

/// Back to the previous song, wherever this one is. The first song has none before it, so it
/// starts over (or goes round to the last one, with repeat on). Shared with the media keys.
pub fn go_prev(app: &AppHandle) -> Result<(), String> {
    let st = app.state::<AppState>();
    if st.coming.lock().unwrap().is_some() {
        return Ok(());
    }
    let to = st.queue.lock().unwrap().prev_index();
    match to {
        Some(to) => state::start(app, to),
        None => {
            st.engine()?.seek_to(0.0);
            Ok(())
        }
    }
}

#[tauri::command]
pub async fn next(app: AppHandle) -> Res<Status> {
    blocking(move || {
        go_next(&app).map_err(fail)?;
        Ok(state::status(&app.state::<AppState>()))
    })
    .await
}

#[tauri::command]
pub async fn prev(app: AppHandle) -> Res<Status> {
    blocking(move || {
        go_prev(&app).map_err(fail)?;
        Ok(state::status(&app.state::<AppState>()))
    })
    .await
}

/// Say when the music has a beat ("sono://beat", with how hard it hits), or stop looking for them.
#[tauri::command]
pub fn set_beats(st: State<'_, AppState>, on: bool) {
    st.beats.store(on, std::sync::atomic::Ordering::Relaxed);
}

/// What the interface is showing: 2 = the visualizer, 1 = just a progress bar, 0 = hidden.
#[tauri::command]
pub fn set_visuals(st: State<'_, AppState>, mode: u8) {
    st.visuals.store(mode.min(state::VISUALS_FULL), std::sync::atomic::Ordering::Relaxed);
}

#[tauri::command]
pub fn seek(st: State<'_, AppState>, seconds: f64) -> Res<()> {
    st.engine().map_err(fail)?.seek_to(seconds);
    Ok(())
}

#[tauri::command]
pub fn set_volume(st: State<'_, AppState>, volume: f32) -> Res<()> {
    st.engine().map_err(fail)?.set_volume(volume);
    Ok(())
}

/// Play faster or slower: 1.0 is normal, from 0.1 to 10.
#[tauri::command]
pub fn set_speed(app: AppHandle, st: State<'_, AppState>, speed: f64) -> Res<Status> {
    st.engine().map_err(fail)?.set_speed(speed);
    let s = state::status(&st);
    let _ = app.emit("sono://status", s.clone());
    Ok(s)
}

#[tauri::command]
pub fn set_shuffle(app: AppHandle, st: State<'_, AppState>, on: bool) -> Status {
    {
        let mut q = st.queue.lock().unwrap();
        q.shuffle = on;
        // only what was picked gets mixed
        q.drop_similar();
        q.reorder();
    }
    crate::similar::top_up(&app);
    state::status(&st)
}

#[tauri::command]
pub fn set_repeat(app: AppHandle, st: State<'_, AppState>, repeat: Repeat) -> Status {
    st.queue.lock().unwrap().repeat = repeat;
    crate::similar::repeat_changed(&app);
    state::status(&st)
}

#[tauri::command]
pub fn status(st: State<'_, AppState>) -> Status {
    state::status(&st)
}

// ---------------------------------------------------------------- cipher: read

#[derive(Serialize)]
pub struct CipherInfo {
    path: PathBuf,
    name: String,
    duration: f64,
    sample_rate: u32,
    max_hz: f64,
    found: Vec<Found>,
}

/// Open a file for inspection: decode it and look for hidden messages.
#[tauri::command]
pub async fn cipher_open(app: AppHandle, path: PathBuf) -> Res<CipherInfo> {
    let path = crate::phone::local_one(&app, path).await?;
    blocking(move || {
        let a = audio::decode(&path)?;
        let mono = a.mono();
        let found = stego::scan_mono(&mono, a.sample_rate);
        let info = CipherInfo {
            name: file_name(&path),
            duration: a.duration(),
            sample_rate: a.sample_rate,
            max_hz: a.sample_rate as f64 / 2.0,
            found: found.clone(),
            path,
        };
        *app.state::<AppState>().cipher.lock().unwrap() =
            Some(Loaded { mono: Arc::new(mono), sample_rate: a.sample_rate, found });
        *app.state::<AppState>().revealed_file.lock().unwrap() = None;
        Ok(info)
    })
    .await
}

#[derive(Serialize)]
pub struct Graph {
    width: usize,
    height: usize,
    t0: f64,
    t1: f64,
    /// Row-major from the top (highest frequency) down; 0 = silence floor, 255 = loudest.
    levels: String,
}

pub const FLOOR_DB: f32 = -100.0;

/// The spectrogram of the open file between `t0` and `t1` seconds, already laid out as a
/// `width` x `height` picture on a linear or logarithmic frequency axis.
#[tauri::command]
pub async fn cipher_graph(app: AppHandle, t0: f64, t1: f64, width: usize, height: usize, log: bool) -> Res<Graph> {
    blocking(move || {
        let st = app.state::<AppState>();
        let (mono, sr) = {
            let c = st.cipher.lock().unwrap();
            let c = c.as_ref().ok_or_else(|| fail("no file is open"))?;
            (c.mono.clone(), c.sample_rate)
        };
        let width = width.clamp(16, 4096);
        let height = height.clamp(16, 2048);
        let dur = mono.len() as f64 / sr as f64;
        let (t0, t1) = (t0.clamp(0.0, dur), t1.clamp(0.0, dur));
        if t1 - t0 < 0.05 {
            return Err(fail("that range is too short to draw"));
        }
        // finer analysis when zoomed in, so detail appears instead of bigger blocks
        let n_fft = if (t1 - t0) < 4.0 { 1024 } else { 2048 };
        let sg = spectrogram(&mono, sr, t0, t1, n_fft, width);
        let max_hz = sg.max_hz();
        let bin_hz = max_hz / (sg.bins - 1).max(1) as f64;
        let lo_hz: f64 = 20.0;
        let mut levels = vec![0u8; width * height];
        for row in 0..height {
            // row 0 is the top of the picture: the highest frequency
            let f = 1.0 - (row as f64 + 0.5) / height as f64;
            let hz = if log { lo_hz * (max_hz / lo_hz).powf(f) } else { f * max_hz };
            let b = (hz / bin_hz).clamp(0.0, (sg.bins - 1) as f64);
            let (b0, frac) = (b.floor() as usize, (b - b.floor()) as f32);
            let b1 = (b0 + 1).min(sg.bins - 1);
            for x in 0..width {
                let c = ((x as f64 + 0.5) / width as f64 * sg.cols as f64) as usize;
                let c = c.min(sg.cols.saturating_sub(1));
                let db = sg.at(c, b0) * (1.0 - frac) + sg.at(c, b1) * frac;
                levels[row * width + x] = (((db - FLOOR_DB) / -FLOOR_DB).clamp(0.0, 1.0) * 255.0) as u8;
            }
        }
        Ok(Graph { width, height, t0, t1, levels: base64::engine::general_purpose::STANDARD.encode(levels) })
    })
    .await
}

#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum RevealView {
    Text { text: String, found: Found },
    File { name: String, size: usize, found: Found },
}

#[tauri::command]
pub async fn cipher_reveal(app: AppHandle, passphrase: Option<String>) -> Res<RevealView> {
    blocking(move || {
        let st = app.state::<AppState>();
        let (mono, sr, found) = {
            let c = st.cipher.lock().unwrap();
            let c = c.as_ref().ok_or_else(|| fail("no file is open"))?;
            (c.mono.clone(), c.sample_rate, c.found.clone())
        };
        let pass = passphrase.filter(|p| !p.is_empty());
        let r = stego::reveal_found(&mono, sr, &found, pass.as_deref())?;
        Ok(match r.payload {
            Payload::Text(text) => RevealView::Text { text, found: r.found },
            Payload::File { name, data } => {
                let size = data.len();
                *st.revealed_file.lock().unwrap() = Some((name.clone(), data));
                RevealView::File { name, size, found: r.found }
            }
        })
    })
    .await
}

#[tauri::command]
pub async fn cipher_save_revealed(app: AppHandle, path: PathBuf) -> Res<PathBuf> {
    blocking(move || {
        let st = app.state::<AppState>();
        let g = st.revealed_file.lock().unwrap();
        let (_, data) = g.as_ref().ok_or_else(|| fail("there's no revealed file to save"))?;
        crate::phone::save_to(&app, &path, |to| std::fs::write(to, data).map_err(|e| fail(format!("couldn't save {}: {e}", to.display()))))?;
        Ok(path)
    })
    .await
}

// ---------------------------------------------------------------- cipher: hide

#[derive(Serialize)]
pub struct CarrierInfo {
    path: PathBuf,
    name: String,
    duration: f64,
    sample_rate: u32,
    /// Bytes that fit with each band preset (high, mid, low), unencrypted.
    capacity: [usize; 3],
    /// What a locked message costs on top.
    lock_overhead: usize,
    suggested_out: PathBuf,
}

#[tauri::command]
pub async fn carrier_open(app: AppHandle, path: PathBuf) -> Res<CarrierInfo> {
    let path = crate::phone::local_one(&app, path).await?;
    blocking(move || {
        let a = audio::decode(&path)?;
        let cap = [0, 1, 2].map(|i| stego::capacity(&a, stego::modem::BAND_PRESETS_HZ[i]));
        let stem = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "track".into());
        // a song from the online library sits in the stream cache: offer Music/Sono instead
        let suggested_out = match crate::web::out_dir_for(&app, &path) {
            Some(dir) => dir.join(format!("{stem}.sono.wav")),
            None => path.with_file_name(format!("{stem}.sono.wav")),
        };
        let info = CarrierInfo {
            name: file_name(&path),
            duration: a.duration(),
            sample_rate: a.sample_rate,
            capacity: cap,
            lock_overhead: stego::crypto::OVERHEAD,
            suggested_out,
            path: path.clone(),
        };
        *app.state::<AppState>().carrier.lock().unwrap() = Some((path, Arc::new(a)));
        Ok(info)
    })
    .await
}

#[derive(Deserialize)]
pub struct HideRequest {
    message: Option<String>,
    file: Option<PathBuf>,
    passphrase: Option<String>,
    strength: Strength,
    /// 0 = high, 1 = mid, 2 = low
    band: usize,
    ink_text: Option<String>,
    ink_image: Option<PathBuf>,
    out: PathBuf,
}

#[derive(Serialize)]
pub struct HideResult {
    out: PathBuf,
    copies: usize,
    message_bytes: usize,
    capacity: usize,
}

#[tauri::command]
pub async fn hide(app: AppHandle, mut req: HideRequest) -> Res<HideResult> {
    // phones: picked files arrive as links
    if let Some(f) = req.file.take() {
        req.file = Some(crate::phone::local_one(&app, f).await?);
    }
    if let Some(f) = req.ink_image.take() {
        req.ink_image = Some(crate::phone::local_one(&app, f).await?);
    }
    blocking(move || {
        let st = app.state::<AppState>();
        let carrier: Arc<Audio> = st.carrier.lock().unwrap().as_ref().map(|(_, a)| a.clone()).ok_or_else(|| fail("choose a track to hide it in first"))?;
        let out = req.out.clone();
        let mut done = crate::phone::save_to(&app, &out, |to| hide_into(&carrier, HideRequest { out: to.to_path_buf(), ..req }))?;
        done.out = out;
        Ok(done)
    })
    .await
}

/// The work behind Hide: build the payload, hide it in `carrier`, write the WAV.
fn hide_into(carrier: &Audio, req: HideRequest) -> Res<HideResult> {
    let payload = match (&req.file, &req.message) {
        (Some(f), _) => {
            let data = std::fs::read(f).map_err(|e| fail(format!("couldn't read {}: {e}", f.display())))?;
            Payload::File { name: file_name(f), data }
        }
        (None, Some(m)) if !m.is_empty() => Payload::Text(m.clone()),
        _ => return Err(fail("write a message or choose a file to hide")),
    };
    let ink = match (&req.ink_image, req.ink_text.as_deref().map(str::trim)) {
        (Some(img), _) => Some(Ink::image(stego::ink::load_image(img, 48)?)),
        (None, Some(t)) if !t.is_empty() => Some(Ink::text(t)),
        _ => None,
    };
    let opts = HideOptions {
        passphrase: req.passphrase.filter(|p| !p.is_empty()),
        strength: req.strength,
        band_hz: stego::modem::BAND_PRESETS_HZ[req.band.min(2)],
        copies: None,
        ink,
    };
    let (out_audio, report) = stego::hide(carrier, &payload, &opts)?;
    audio::write_wav(&req.out, &out_audio, 16)?;
    Ok(HideResult { out: req.out, copies: report.copies.len(), message_bytes: report.message_bytes, capacity: report.capacity })
}

#[derive(Serialize)]
pub struct FileInfo {
    name: String,
    size: u64,
}

/// Name and size of a file the person picked to hide.
#[tauri::command]
pub async fn file_info(app: AppHandle, path: PathBuf) -> Res<FileInfo> {
    let path = crate::phone::local_one(&app, path).await?;
    let m = std::fs::metadata(&path).map_err(|e| fail(format!("couldn't read {}: {e}", path.display())))?;
    if !m.is_file() {
        return Err(fail(format!("{} isn't a file", path.display())));
    }
    Ok(FileInfo { name: file_name(&path), size: m.len() })
}

// ---------------------------------------------------------------- about

#[derive(Serialize)]
pub struct CliStatus {
    /// Where `sono` was found, if it's installed.
    path: Option<PathBuf>,
    version: &'static str,
}

/// Whether the terminal tool is installed (on PATH, or beside this app).
#[tauri::command]
pub fn cli_status() -> CliStatus {
    let exe = if cfg!(windows) { "sono.exe" } else { "sono" };
    let mut dirs: Vec<PathBuf> = std::env::var_os("PATH").map(|p| std::env::split_paths(&p).collect()).unwrap_or_default();
    if let Some(d) = std::env::current_exe().ok().and_then(|p| p.parent().map(Path::to_path_buf)) {
        dirs.push(d);
    }
    let path = dirs.into_iter().map(|d| d.join(exe)).find(|p| p.is_file());
    CliStatus { path, version: env!("CARGO_PKG_VERSION") }
}

/// Mac: frosts the desktop behind a see-through window (see `mac::blur`). Elsewhere there's no
/// such thing to switch on, so it does nothing and says so (false).
#[tauri::command]
pub fn window_blur(window: tauri::WebviewWindow, on: bool) -> bool {
    #[cfg(target_os = "macos")]
    {
        crate::mac::blur(&window, on);
        true
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (window, on);
        false
    }
}

// ---------------------------------------------------------------- updates

#[derive(Serialize)]
pub struct UpdateInfo {
    current: &'static str,
    latest: String,
    newer: bool,
    /// The release's page, with what's new.
    page: String,
    /// What to type in a terminal to update instead (Linux, macOS). None on Windows.
    command: Option<&'static str>,
}

/// Asks GitHub for the newest version. Runs off the main thread: it waits on the network.
#[tauri::command]
pub async fn update_check(app: AppHandle) -> Res<UpdateInfo> {
    use sono_core::update as up;
    let latest = blocking(move || match up::latest_version() {
        Ok(v) => {
            crate::connection::worked(&app);
            Ok(v)
        }
        Err(e) => Err(crate::connection::explain(&app, e)),
    })
    .await?;
    let newer = up::is_newer(&latest, up::CURRENT);
    // phones: only once the new Android app is attached to the release
    #[cfg(target_os = "android")]
    let newer = newer && {
        let v = latest.clone();
        blocking(move || Ok(up::android_apk_available(&v))).await?
    };
    Ok(UpdateInfo {
        current: up::CURRENT,
        newer,
        page: up::release_page(&latest),
        command: (cfg!(desktop) && !cfg!(windows)).then_some(up::UPDATE_COMMAND),
        latest,
    })
}

/// Installs `version`. Windows: downloads the installer and opens it. Linux and macOS: run the
/// installer script (on Linux it may ask for the password in a pop-up, for the system package);
/// Sono then needs a restart (`restart_app`) to run the new version.
#[tauri::command]
pub async fn update_install(app: AppHandle, version: String) -> Res<()> {
    // phones: the browser downloads the new app, then Android asks to install it
    #[cfg(mobile)]
    return crate::phone::open_url(&app, &sono_core::update::android_apk_url(&version));
    #[cfg(desktop)]
    let _ = app;
    #[allow(unreachable_code)]
    blocking(move || {
        if cfg!(windows) {
            sono_core::update::start_windows_installer(&version).map_err(fail)
        } else {
            sono_core::update::run_unix_update(&version).map_err(fail)
        }
    })
    .await
}

/// Closes Sono and opens it again, running the version that's installed now.
#[tauri::command]
pub fn restart_app(app: tauri::AppHandle) {
    state::save_session(&app.state::<state::AppState>());
    app.restart();
}

/// Opens one of Sono's own GitHub pages in the browser.
#[tauri::command]
pub fn open_github(app: AppHandle, url: String) -> Res<()> {
    if !url.starts_with(sono_core::update::REPO_URL) {
        return Err(fail("Sono only opens its own GitHub pages"));
    }
    #[cfg(mobile)]
    return crate::phone::open_url(&app, &url);
    #[cfg(desktop)]
    let _ = app;
    #[allow(unreachable_code)]
    sono_core::update::open_in_browser(&url).map_err(fail)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 20 s of a quiet chord with a little noise, like a real (if dull) song.
    fn carrier() -> Audio {
        let sr = 44_100u32;
        let mut seed = 1u32;
        let samples = (0..sr as usize * 20)
            .flat_map(|i| {
                let t = i as f32 / sr as f32;
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let noise = (seed >> 9) as f32 / (1u32 << 23) as f32 - 0.5;
                let v = 0.2 * (t * 220.0 * std::f32::consts::TAU).sin() + 0.1 * (t * 330.0 * std::f32::consts::TAU).sin() + 0.02 * noise;
                [v, v]
            })
            .collect();
        Audio { sample_rate: sr, channels: 2, samples }
    }

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("sono-app-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir.join(name)
    }

    fn read_back(path: &Path, pass: Option<&str>) -> Result<stego::Revealed, CoreError> {
        let a = audio::decode(path).unwrap();
        let mono = a.mono();
        let found = stego::scan_mono(&mono, a.sample_rate);
        stego::reveal_found(&mono, a.sample_rate, &found, pass)
    }

    #[test]
    fn hide_a_locked_text_the_way_the_interface_asks() {
        let out = scratch("locked.sono.wav");
        // exactly the shape Hide.svelte sends
        let req: HideRequest = serde_json::from_value(serde_json::json!({
            "message": "meet me where the river bends",
            "file": null,
            "passphrase": "tulip",
            "strength": "balanced",
            "band": 0,
            "ink_text": "hi",
            "ink_image": null,
            "out": out,
        }))
        .unwrap();
        let r = hide_into(&carrier(), req).unwrap_or_else(|e| panic!("{}", e.message));
        assert!(r.copies >= 1);
        assert!(out.is_file());

        match read_back(&out, Some("tulip")).unwrap().payload {
            Payload::Text(t) => assert_eq!(t, "meet me where the river bends"),
            other => panic!("expected text, got {other:?}"),
        }
        assert!(read_back(&out, Some("wrong")).is_err(), "a wrong passphrase must not open it");
        assert!(read_back(&out, None).is_err(), "no passphrase must not open it");
    }

    #[test]
    fn hide_a_file_on_the_mid_band() {
        let secret = scratch("plan.txt");
        std::fs::write(&secret, b"step 1: bring snacks").unwrap();
        let out = scratch("file.sono.wav");
        let req: HideRequest = serde_json::from_value(serde_json::json!({
            "message": null, "file": secret, "passphrase": null, "strength": "strong",
            "band": 1, "ink_text": null, "ink_image": null, "out": out,
        }))
        .unwrap();
        hide_into(&carrier(), req).unwrap_or_else(|e| panic!("{}", e.message));
        match read_back(&out, None).unwrap().payload {
            Payload::File { name, data } => {
                assert_eq!(name, "plan.txt");
                assert_eq!(data, b"step 1: bring snacks");
            }
            other => panic!("expected a file, got {other:?}"),
        }
    }

    #[test]
    fn hide_explains_whats_missing() {
        let req: HideRequest = serde_json::from_value(serde_json::json!({
            "message": "", "file": null, "passphrase": null, "strength": "subtle",
            "band": 0, "ink_text": null, "ink_image": null, "out": scratch("nothing.wav"),
        }))
        .unwrap();
        let e = hide_into(&carrier(), req).err().expect("an empty message should be refused");
        assert!(e.message.contains("write a message"), "{}", e.message);
    }
}

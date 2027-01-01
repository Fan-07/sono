//! Lyrics for the song playing: a `.lrc` file beside your song or words inside it first, else LRCLIB, kept
//! on disk so a song's lyrics are only asked for once (and show offline after that).

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, SystemTime};

use serde::{Deserialize, Serialize};
use sono_core::lyrics::{self, Lyrics};
use sono_core::translate::{self, Translated};
use tauri::{AppHandle, Manager};

use crate::commands::{blocking, Fail};
use crate::state::QItem;

type Res<T> = Result<T, Fail>;

/// Songs LRCLIB had nothing for are asked about again after this long (people keep adding).
const ASK_AGAIN: Duration = Duration::from_secs(7 * 24 * 3600);

/// Two copies of a song this close in length (seconds) share their lyrics.
const SAME_LENGTH: f64 = 3.0;

pub struct LyricsCache {
    dir: PathBuf,
    later: Mutex<Later>,
}

/// Downloaded songs whose lyrics are still to be fetched, one at a time.
#[derive(Default)]
struct Later {
    songs: VecDeque<QItem>,
    working: bool,
}

impl LyricsCache {
    pub fn new(data_dir: &Path) -> LyricsCache {
        LyricsCache { dir: data_dir.join("lyrics"), later: Mutex::default() }
    }
}

/// What was found for one version of a song. A song's file holds one for each length asked about.
#[derive(Clone, Serialize, Deserialize)]
struct Kept {
    lyrics: Option<Lyrics>,
    /// When it was looked up (seconds since 1970).
    at: u64,
    /// How long that version is (0: not known, or saved before 1.4.37, which didn't say).
    #[serde(default)]
    duration: f64,
    /// Looked up since 1.4.38. Before that, lines could be up to five seconds off.
    #[serde(default)]
    on_time: bool,
}

impl Kept {
    /// These are the lyrics of a copy this long (0: any will do).
    fn fits(&self, duration: f64) -> bool {
        duration <= 0.0 || (self.duration > 0.0 && (self.duration - duration).abs() <= SAME_LENGTH)
    }

    /// Timed lines that may be too far off to sing along to: worth asking about once more.
    fn doubtful(&self) -> bool {
        !self.on_time && self.lyrics.as_ref().is_some_and(|l| !l.synced.is_empty())
    }

    /// Nothing was found, long enough ago to ask again.
    fn stale(&self) -> bool {
        self.lyrics.is_none() && now().saturating_sub(self.at) >= ASK_AGAIN.as_secs()
    }
}

fn now() -> u64 {
    SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// A catalog preview plays 30 seconds from the middle of the song, so timed lines wouldn't
/// line up with it.
fn is_preview(t: &QItem) -> bool {
    t.id.starts_with("deezer:") || t.id.starts_with("itunes:")
}

fn length(t: &QItem) -> f64 {
    if is_preview(t) { 0.0 } else { t.duration }
}

/// A live, acoustic or sped-up version is a song of its own here: `norm` alone drops "(Live)".
fn key(t: &QItem) -> String {
    let artist = sono_core::catalog::primary_artist(&t.artist);
    let mut name = format!("{}\u{1f}{}", sono_core::online::norm(&artist), sono_core::online::norm(&t.title));
    for tag in sono_core::catalog::version_tags(&t.title) {
        name.push('\u{1f}');
        name.push_str(tag);
    }
    sono_core::library::id_of(&name)
}

fn read(path: &Path) -> Vec<Kept> {
    let Ok(bytes) = std::fs::read(path) else { return Vec::new() };
    // (before 1.4.37 a file held just the one)
    serde_json::from_slice(&bytes).or_else(|_| serde_json::from_slice(&bytes).map(|k| vec![k])).unwrap_or_default()
}

/// Look up a song's lyrics: a file beside it, what was found before, or LRCLIB.
fn find(dir: &Path, t: &QItem, ask: impl Fn(&str, &str, &str, f64) -> Result<Option<Lyrics>, String>) -> Result<Option<Lyrics>, String> {
    if t.url.is_none()
        && let Some(l) = lyrics::beside(&t.path).or_else(|| lyrics::inside(&t.path))
    {
        return Ok(Some(l));
    }
    let path = dir.join(format!("{}.json", key(t)));
    let mut kept = read(&path);
    let duration = length(t);
    // Without the internet, lyrics that don't say which version they're for beat none. They're
    // the words of this song; whether the lines are on time isn't known, so they aren't timed.
    let unsure = |kept: &[Kept]| {
        kept.iter().filter(|k| k.duration <= 0.0).find_map(|k| k.lyrics.clone()).map(|l| Lyrics { synced: Vec::new(), ..l })
    };
    let fits = kept.iter().find(|k| k.fits(duration) && (sono_core::net::blocked() || !(k.stale() || k.doubtful())));
    let found = match fits {
        Some(k) => k.lyrics.clone(),
        // offline on purpose: what's on this device is all there is, and that's no error
        None if sono_core::net::blocked() => unsure(&kept),
        None => match ask(&t.title, &t.artist, &t.album, duration) {
            Ok(l) => {
                kept.retain(|k| !k.fits(duration) && k.duration > 0.0);
                kept.push(Kept { lyrics: l.clone(), at: now(), duration, on_time: true });
                if let Ok(bytes) = serde_json::to_vec(&kept) {
                    let _ = crate::web::write_atomic(&path, &bytes);
                }
                l
            }
            Err(e) => Some(kept.iter().find(|k| k.fits(duration)).and_then(|k| k.lyrics.clone()).or_else(|| unsure(&kept)).ok_or(e)?),
        },
    };
    Ok(found.map(|mut l| {
        if is_preview(t) {
            l.synced.clear();
        }
        l
    }))
}

/// Whether this song has been looked up already, whatever came of it.
fn looked_up(dir: &Path, t: &QItem) -> bool {
    read(&dir.join(format!("{}.json", key(t)))).iter().any(|k| k.fits(length(t)) && !k.stale())
}

/// Fetch the lyrics of songs that were just downloaded, so they're there with no internet too.
/// One at a time in the background: the download itself doesn't wait for it.
pub fn fetch_later(app: &AppHandle, songs: Vec<QItem>) {
    if sono_core::net::blocked() {
        return;
    }
    let cache = app.state::<LyricsCache>();
    let mut later = cache.later.lock().unwrap_or_else(|e| e.into_inner());
    later.songs.extend(songs);
    if later.working || later.songs.is_empty() {
        return;
    }
    later.working = true;
    let app = app.clone();
    std::thread::spawn(move || {
        let cache = app.state::<LyricsCache>();
        let mut missed = 0;
        loop {
            let song = {
                let mut later = cache.later.lock().unwrap_or_else(|e| e.into_inner());
                // the internet's gone, or LRCLIB is: `catch_up` finds them again another time
                if missed >= 3 || sono_core::net::blocked() || !crate::connection::is_online() {
                    later.songs.clear();
                }
                let Some(song) = later.songs.pop_front() else {
                    later.working = false;
                    return;
                };
                song
            };
            if looked_up(&cache.dir, &song) {
                continue;
            }
            missed = if find(&cache.dir, &song, lyrics::lrclib).is_ok() { 0 } else { missed + 1 };
            std::thread::sleep(Duration::from_millis(250)); // LRCLIB is free and run by volunteers
        }
    });
}

/// The downloaded songs whose lyrics haven't been looked up yet: ones from before Sono did
/// that, or whose turn never came. Run when Sono starts and when the internet comes back.
pub fn catch_up(app: &AppHandle) {
    if sono_core::net::blocked() {
        return;
    }
    let dir = app.state::<LyricsCache>().dir.clone();
    let songs = crate::web::downloaded_songs(app).into_iter().filter(|t| !looked_up(&dir, t)).collect();
    fetch_later(app, songs);
}

/// The lyrics of a song, if anyone has them. Plain text always; timed lines when known.
#[tauri::command]
pub async fn lyrics_get(app: AppHandle, track: QItem) -> Res<Option<Lyrics>> {
    blocking(move || {
        let dir = app.state::<LyricsCache>().dir.clone();
        find(&dir, &track, lyrics::lrclib).map_err(|e| crate::connection::explain(&app, e))
    })
    .await
}

/// A song's words in another language, kept on this device: the same words are only asked about
/// once, and show with no internet after that.
fn translated(dir: &Path, lines: &[String], to: &str, ask: impl Fn(&[String], &str) -> Result<Translated, String>) -> Result<Translated, String> {
    let path = dir.join("translated").join(format!("{}.json", sono_core::library::id_of(&format!("{to}\u{1f}{}", lines.join("\n")))));
    if let Some(t) = std::fs::read(&path).ok().and_then(|b| serde_json::from_slice::<Translated>(&b).ok()).filter(|t| t.lines.len() == lines.len()) {
        return Ok(t);
    }
    let t = ask(lines, to)?;
    if let Ok(bytes) = serde_json::to_vec(&t) {
        let _ = crate::web::write_atomic(&path, &bytes);
    }
    Ok(t)
}

/// Lyrics, line by line, in the language `to`.
#[tauri::command]
pub async fn lyrics_translate(app: AppHandle, lines: Vec<String>, to: String) -> Res<Translated> {
    blocking(move || {
        let dir = app.state::<LyricsCache>().dir.clone();
        translated(&dir, &lines, &to, translate::lines).map_err(|e| crate::connection::explain(&app, e))
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn translations_are_kept_for_each_language() {
        let dir = std::env::temp_dir().join(format!("sono-translated-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let song = vec!["bonjour".to_string(), String::new()];
        let ask = |l: &[String], to: &str| Ok(Translated { from: "fr".into(), lines: l.iter().map(|x| format!("{to} {x}")).collect() });
        assert_eq!(translated(&dir, &song, "en", ask).unwrap().lines[0], "en bonjour");
        let gone = |_: &[String], _: &str| Err("no internet".to_string());
        assert_eq!(translated(&dir, &song, "en", gone).unwrap().lines[0], "en bonjour");
        assert!(translated(&dir, &song, "ne", gone).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn lines_saved_by_an_older_sono_are_checked_once_more() {
        let dir = std::env::temp_dir().join(format!("sono-doubt-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let t = song("audius:1", Some("https://x"), dir.join("cache.mp3"));
        let old = r#"[{"lyrics":{"plain":"old","synced":[{"at":1.0,"text":"old"}],"instrumental":false,"source":"LRCLIB"},"at":1,"duration":159.0}]"#;
        std::fs::write(dir.join(format!("{}.json", key(&t))), old).unwrap();
        // no answer: what's here is still better than nothing
        let l = find(&dir, &t, |_: &str, _: &str, _: &str, _: f64| Err("no answer".into())).unwrap().unwrap();
        assert_eq!((l.plain.as_str(), l.synced.len()), ("old", 1));
        let new = |_: &str, _: &str, _: &str, _: f64| Ok(Some(Lyrics { plain: "new".into(), synced: vec![lyrics::Line { at: 4.0, text: "new".into() }], ..Default::default() }));
        assert_eq!(find(&dir, &t, new).unwrap().unwrap().plain, "new");
        let l = find(&dir, &t, |_: &str, _: &str, _: &str, _: f64| Err("asked again".into())).unwrap().unwrap();
        assert_eq!(l.plain, "new");
        assert!(!read(&dir.join(format!("{}.json", key(&t))))[0].doubtful());
        let _ = std::fs::remove_dir_all(&dir);
    }
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn song(id: &str, url: Option<&str>, path: PathBuf) -> QItem {
        QItem {
            id: id.into(),
            path,
            title: "Buddy Holly".into(),
            artist: "Weezer".into(),
            album: String::new(),
            album_id: String::new(),
            duration: 159.0,
            url: url.map(Into::into),
            art: None,
            song: None,
        }
    }

    #[test]
    fn lyrics_are_asked_for_once_and_files_beside_songs_win() {
        let dir = std::env::temp_dir().join(format!("sono-lyr-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let calls = AtomicUsize::new(0);
        let asked = |_: &str, _: &str, _: &str, d: f64| {
            calls.fetch_add(1, Ordering::SeqCst);
            Ok(Some(Lyrics { plain: format!("lasts {d}"), synced: vec![lyrics::Line { at: 1.0, text: "oo".into() }], ..Default::default() }))
        };
        let web = song("audius:1", Some("https://x"), dir.join("cache.mp3"));
        assert_eq!(find(&dir, &web, asked).unwrap().unwrap().plain, "lasts 159");
        assert_eq!(find(&dir, &web, asked).unwrap().unwrap().plain, "lasts 159");
        assert_eq!(calls.load(Ordering::SeqCst), 1, "kept after the first time");

        // a preview: no timed lines (it's a clip from the middle)
        let pv = find(&dir, &song("deezer:1", Some("deezer-preview:1"), dir.join("p.mp3")), asked).unwrap().unwrap();
        assert!(pv.synced.is_empty() && !pv.plain.is_empty());

        // your own file with an .lrc beside it
        let file = dir.join("Buddy Holly.mp3");
        std::fs::write(dir.join("Buddy Holly.lrc"), "[00:02.00] from the file").unwrap();
        let mine = find(&dir, &song("lib1", None, file), |_: &str, _: &str, _: &str, _: f64| Err("not asked".into())).unwrap().unwrap();
        assert_eq!(mine.source, "file");

        // the live version isn't the studio one, and neither is one that's a lot longer
        for other in [QItem { title: "Buddy Holly (Live)".into(), ..song("x:1", Some("u"), "a".into()) }, QItem { duration: 190.0, ..song("x:2", Some("u"), "a".into()) }] {
            let before = calls.load(Ordering::SeqCst);
            assert!(!looked_up(&dir, &other));
            find(&dir, &other, asked).unwrap();
            assert_eq!(calls.load(Ordering::SeqCst), before + 1, "{}", other.title);
            assert!(looked_up(&dir, &other) && looked_up(&dir, &web), "each keeps its own");
        }
        // another copy that's about as long shares them
        let before = calls.load(Ordering::SeqCst);
        find(&dir, &QItem { duration: 160.5, ..song("x:3", Some("u"), "a".into()) }, asked).unwrap();
        assert_eq!(calls.load(Ordering::SeqCst), before);

        // saved by an older Sono, which didn't say for which version: looked up again, and until
        // that works its words are used without their times
        let old_dir = dir.join("old");
        std::fs::create_dir_all(&old_dir).unwrap();
        let old = r#"{"lyrics":{"plain":"old","synced":[{"at":1.0,"text":"old"}],"instrumental":false,"source":"LRCLIB"},"at":1}"#;
        std::fs::write(old_dir.join(format!("{}.json", key(&web))), old).unwrap();
        assert!(!looked_up(&old_dir, &web));
        let l = find(&old_dir, &web, |_: &str, _: &str, _: &str, _: f64| Err("no answer".into())).unwrap().unwrap();
        assert!(l.plain == "old" && l.synced.is_empty());
        assert_eq!(find(&old_dir, &web, asked).unwrap().unwrap().plain, "lasts 159");
        assert_eq!(read(&old_dir.join(format!("{}.json", key(&web)))).len(), 1, "the old one is replaced");

        // nothing found is remembered too, for a while
        let none_dir = dir.join("none");
        let misses = AtomicUsize::new(0);
        let nobody = |_: &str, _: &str, _: &str, _: f64| {
            misses.fetch_add(1, Ordering::SeqCst);
            Ok(None)
        };
        assert!(find(&none_dir, &web, nobody).unwrap().is_none());
        assert!(find(&none_dir, &web, nobody).unwrap().is_none());
        assert_eq!(misses.load(Ordering::SeqCst), 1);
    }
}

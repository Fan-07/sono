//! Lyrics for the song playing: a `.lrc` file beside your song or words inside it first, else LRCLIB, kept
//! on disk so a song's lyrics are only asked for once (and show offline after that).

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use serde::{Deserialize, Serialize};
use sono_core::lyrics::{self, Lyrics};
use tauri::{AppHandle, Manager};

use crate::commands::{blocking, Fail};
use crate::state::QItem;

type Res<T> = Result<T, Fail>;

/// Songs LRCLIB had nothing for are asked about again after this long (people keep adding).
const ASK_AGAIN: Duration = Duration::from_secs(7 * 24 * 3600);

pub struct LyricsCache {
    dir: PathBuf,
}

impl LyricsCache {
    pub fn new(data_dir: &Path) -> LyricsCache {
        LyricsCache { dir: data_dir.join("lyrics") }
    }
}

#[derive(Serialize, Deserialize)]
struct Kept {
    lyrics: Option<Lyrics>,
    /// When it was looked up (seconds since 1970).
    at: u64,
}

fn now() -> u64 {
    SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// A catalog preview plays 30 seconds from the middle of the song, so timed lines wouldn't
/// line up with it.
fn is_preview(t: &QItem) -> bool {
    t.id.starts_with("deezer:") || t.id.starts_with("itunes:")
}

fn key(t: &QItem) -> String {
    let artist = sono_core::catalog::primary_artist(&t.artist);
    sono_core::library::id_of(&format!("{}\u{1f}{}", sono_core::online::norm(&artist), sono_core::online::norm(&t.title)))
}

/// Look up a song's lyrics: a file beside it, what was found before, or LRCLIB.
fn find(dir: &Path, t: &QItem, ask: impl Fn(&str, &str, &str, f64) -> Result<Option<Lyrics>, String>) -> Result<Option<Lyrics>, String> {
    if t.url.is_none()
        && let Some(l) = lyrics::beside(&t.path).or_else(|| lyrics::inside(&t.path))
    {
        return Ok(Some(l));
    }
    let path = dir.join(format!("{}.json", key(t)));
    let kept: Option<Kept> = std::fs::read(&path).ok().and_then(|b| serde_json::from_slice(&b).ok());
    let found = match kept {
        // offline on purpose: what's on this device is all there is, and that's no error
        k if sono_core::net::blocked() => k.and_then(|k| k.lyrics),
        Some(k) if k.lyrics.is_some() || now().saturating_sub(k.at) < ASK_AGAIN.as_secs() => k.lyrics,
        _ => {
            let duration = if is_preview(t) { 0.0 } else { t.duration };
            let l = ask(&t.title, &t.artist, &t.album, duration)?;
            if let Ok(bytes) = serde_json::to_vec(&Kept { lyrics: l.clone(), at: now() }) {
                let _ = crate::web::write_atomic(&path, &bytes);
            }
            l
        }
    };
    Ok(found.map(|mut l| {
        if is_preview(t) {
            l.synced.clear();
        }
        l
    }))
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

#[cfg(test)]
mod tests {
    use super::*;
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

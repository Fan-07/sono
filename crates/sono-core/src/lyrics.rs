//! Song lyrics: from a `.lrc` file beside your song, or from LRCLIB (lrclib.net), a free,
//! open lyrics library anyone can add to. Lines come with the moment they're sung when
//! the lyrics are "synced", so the player can follow along.

use std::path::Path;
use std::time::Duration;

use serde_json::Value;

use crate::online::enc;
pub use crate::sources::{Line, Lyrics};

const UA: &str = concat!("Sono/", env!("CARGO_PKG_VERSION"), " (+https://github.com/Fan-07/sono)");
const LRCLIB: &str = "https://lrclib.net/api";

/// Read LRC text ("[01:02.50] a line"): the timed lines, in order. Lines without a time
/// (and tags like "[ar: …]") are left out.
pub fn parse_lrc(text: &str) -> Vec<Line> {
    let mut out = Vec::new();
    for raw in text.lines() {
        let mut rest = raw.trim();
        let mut times = Vec::new();
        // one line can carry several times ("[00:10.00][01:30.00] chorus")
        while let Some(inner) = rest.strip_prefix('[') {
            let Some(end) = inner.find(']') else { break };
            match stamp(&inner[..end]) {
                Some(at) => times.push(at),
                None => break, // a tag, not a time
            }
            rest = inner[end + 1..].trim_start();
        }
        for at in times {
            out.push(Line { at, text: rest.trim().to_string() });
        }
    }
    out.sort_by(|a, b| a.at.total_cmp(&b.at));
    out
}

/// "mm:ss.xx" (or "mm:ss") in seconds.
fn stamp(s: &str) -> Option<f64> {
    let (m, sec) = s.split_once(':')?;
    let m: f64 = m.trim().parse().ok()?;
    let sec: f64 = sec.trim().replace(':', ".").parse().ok()?;
    (m >= 0.0 && (0.0..60.0).contains(&sec)).then_some(m * 60.0 + sec)
}

/// Lyrics from LRCLIB's answer for one song.
fn from_lrclib(v: &Value) -> Option<Lyrics> {
    let plain = v["plainLyrics"].as_str().unwrap_or_default().trim().to_string();
    let synced = parse_lrc(v["syncedLyrics"].as_str().unwrap_or_default());
    let instrumental = v["instrumental"].as_bool().unwrap_or(false);
    if plain.is_empty() && synced.is_empty() && !instrumental {
        return None;
    }
    let plain = if plain.is_empty() { synced.iter().map(|l| l.text.as_str()).collect::<Vec<_>>().join("\n") } else { plain };
    Some(Lyrics { plain, synced, instrumental, source: "LRCLIB".into() })
}

/// A song's lyrics from LRCLIB, if it has them. `duration` (seconds, 0 if unknown) picks
/// the right version when a song has several; LRCLIB matches it within 2 seconds.
pub fn lrclib(title: &str, artist: &str, album: &str, duration: f64) -> Result<Option<Lyrics>, String> {
    let artist = crate::catalog::primary_artist(artist);
    if title.trim().is_empty() || artist.trim().is_empty() {
        return Ok(None);
    }
    let get = |url: &str| -> Result<Option<Value>, String> {
        match crate::net::get_within(url, &["Accept: application/json"], UA, Duration::from_secs(10)) {
            Ok(body) => Ok(serde_json::from_slice(&body).ok()),
            Err(e) if e.contains("(404)") => Ok(None),
            Err(e) => Err(e),
        }
    };
    // the exact song first
    if duration >= 1.0 {
        let mut url = format!("{LRCLIB}/get?track_name={}&artist_name={}&duration={}", enc(title), enc(&artist), duration.round() as u64);
        if !album.trim().is_empty() {
            url.push_str(&format!("&album_name={}", enc(album)));
        }
        if let Some(l) = get(&url)?.as_ref().and_then(from_lrclib) {
            return Ok(Some(l));
        }
    }
    // then a search, keeping only the same song by the same artist, nearest in length
    let found = get(&format!("{LRCLIB}/search?track_name={}&artist_name={}", enc(title), enc(&artist)))?;
    let want = crate::catalog::Want { title: title.into(), artist: artist.clone(), duration, ..Default::default() };
    let found = found.as_ref().and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default();
    Ok(pick(found, &want))
}

/// How far apart in length (seconds) two copies of a song can be with the lines still on time.
/// Further apart, it's another cut (a longer intro, often): the words are the same, but not when
/// they're sung.
pub const IN_TIME: f64 = 3.0;

/// The lyrics that fit the song asked for best, out of what a search found: surely the same
/// song, then timed ones that keep time with it, then the nearest in length.
fn pick(found: &[Value], want: &crate::catalog::Want) -> Option<Lyrics> {
    let mut fits: Vec<(f64, f64, Lyrics)> = found
        .iter()
        .filter_map(|v| {
            let got = crate::online::WebTrack {
                title: v["trackName"].as_str()?.into(),
                artist: v["artistName"].as_str()?.into(),
                duration: v["duration"].as_f64().unwrap_or(0.0),
                ..Default::default()
            };
            let sure = crate::catalog::confidence(want, &got);
            if sure < crate::online::FREE_SURE {
                return None;
            }
            let mut l = from_lrclib(v)?;
            let off = if want.duration > 0.0 && got.duration > 0.0 { (want.duration - got.duration).abs() } else { 0.0 };
            if off > IN_TIME {
                l.synced.clear();
            }
            Some((sure, off, l))
        })
        .collect();
    fits.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.2.synced.is_empty().cmp(&b.2.synced.is_empty())).then(a.1.total_cmp(&b.1)));
    fits.into_iter().next().map(|(_, _, l)| l)
}

/// Lyrics kept beside a song file: "Song.lrc" (synced) or "Song.txt" (plain).
pub fn beside(song: &Path) -> Option<Lyrics> {
    let lrc = std::fs::read_to_string(song.with_extension("lrc")).ok();
    if let Some(text) = lrc {
        let synced = parse_lrc(&text);
        let plain = if synced.is_empty() { text.trim().to_string() } else { synced.iter().map(|l| l.text.as_str()).collect::<Vec<_>>().join("\n") };
        if !plain.is_empty() {
            return Some(Lyrics { plain, synced, instrumental: false, source: "file".into() });
        }
    }
    let txt = std::fs::read_to_string(song.with_extension("txt")).ok()?;
    let plain = txt.trim().to_string();
    (!plain.is_empty()).then(|| Lyrics { plain, source: "file".into(), ..Default::default() })
}

/// Lyrics written inside the song file itself, by whoever tagged it. Timed ones count too.
pub fn inside(song: &Path) -> Option<Lyrics> {
    use lofty::prelude::*;
    let file = lofty::read_from_path(song).ok()?;
    let text = file
        .tags()
        .iter()
        .flat_map(|t| [lofty::tag::ItemKey::Lyrics, lofty::tag::ItemKey::UnsyncLyrics].map(|k| t.get_string(k)))
        .flatten()
        .find(|s| !s.trim().is_empty())?
        .trim()
        .to_string();
    let synced = parse_lrc(&text);
    let plain = if synced.is_empty() { text } else { synced.iter().map(|l| l.text.as_str()).collect::<Vec<_>>().join("\n") };
    Some(Lyrics { plain, synced, instrumental: false, source: "song".into() })
}

/// The line being sung at `t` seconds, by its place in `lines`.
pub fn line_at(lines: &[Line], t: f64) -> Option<usize> {
    lines.iter().rposition(|l| l.at <= t + 0.05)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn reads_lrc() {
        let l = parse_lrc("[ar: Weezer]\n[00:12.50] What's with these homies\n[00:10.00][01:30.00] Oo-ee-oo\nno time here\n[1:02] Buddy Holly\n[00:15.00]");
        let got: Vec<(f64, &str)> = l.iter().map(|l| (l.at, l.text.as_str())).collect();
        assert_eq!(got, [(10.0, "Oo-ee-oo"), (12.5, "What's with these homies"), (15.0, ""), (62.0, "Buddy Holly"), (90.0, "Oo-ee-oo")]);
        assert_eq!(line_at(&l, 0.0), None);
        assert_eq!(line_at(&l, 13.0), Some(1));
        assert_eq!(line_at(&l, 500.0), Some(4));
    }

    #[test]
    fn reads_lrclib_answers() {
        let l = from_lrclib(&json!({"id": 1, "trackName": "Buddy Holly", "artistName": "Weezer", "duration": 159.0, "instrumental": false,
            "plainLyrics": "Oo-ee-oo\nI look just like Buddy Holly", "syncedLyrics": "[00:01.00] Oo-ee-oo\n[00:03.20] I look just like Buddy Holly"}))
        .unwrap();
        assert_eq!(l.synced.len(), 2);
        assert_eq!(l.synced[1].at, 3.2);
        assert!(l.plain.starts_with("Oo-ee-oo"));
        assert_eq!(l.source, "LRCLIB");
        // only synced: plain is made from it; nothing at all: none
        assert_eq!(from_lrclib(&json!({"syncedLyrics": "[00:01.00] la"})).unwrap().plain, "la");
        assert!(from_lrclib(&json!({"plainLyrics": null, "syncedLyrics": null})).is_none());
        assert!(from_lrclib(&json!({"instrumental": true})).unwrap().instrumental);
    }

    #[test]
    fn timed_lines_only_from_a_version_as_long() {
        let hit = |secs: f64, timed: bool, words: &str| json!({"trackName": "Creep", "artistName": "Radiohead", "duration": secs,
            "plainLyrics": words, "syncedLyrics": if timed { format!("[00:19.00] {words}") } else { String::new() }});
        let want = crate::catalog::Want { title: "Creep".into(), artist: "Radiohead".into(), duration: 238.0, ..Default::default() };
        // another cut, 20 seconds longer: its words, without their times
        let l = pick(&[hit(258.0, true, "longer")], &want).unwrap();
        assert!(l.synced.is_empty() && l.plain == "longer");
        // one that keeps time wins, wherever it is in the list, and so does the nearest
        let l = pick(&[hit(258.0, true, "longer"), hit(239.0, false, "untimed"), hit(241.0, true, "near"), hit(238.0, true, "same")], &want).unwrap();
        assert_eq!((l.plain.as_str(), l.synced.len()), ("same", 1));
        // four seconds are enough for the words to be on before the singing is
        assert!(pick(&[hit(242.0, true, "late")], &want).unwrap().synced.is_empty());
        // far longer is somebody's live take
        assert!(pick(&[hit(300.0, true, "live")], &want).is_none());
        // no length to go by: as good as it gets
        assert_eq!(pick(&[hit(258.0, true, "longer")], &crate::catalog::Want { duration: 0.0, ..want }).unwrap().synced.len(), 1);
    }

    #[test]
    fn finds_lyrics_files_beside_songs() {
        let dir = std::env::temp_dir().join(format!("sono-lyrics-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let song = dir.join("Buddy Holly.flac");
        assert!(beside(&song).is_none());
        std::fs::write(dir.join("Buddy Holly.txt"), "plain words\n").unwrap();
        assert_eq!(beside(&song).unwrap().plain, "plain words");
        std::fs::write(dir.join("Buddy Holly.lrc"), "[00:01.00] timed words").unwrap();
        let l = beside(&song).unwrap();
        assert_eq!((l.synced.len(), l.plain.as_str(), l.source.as_str()), (1, "timed words", "file"));
    }
}

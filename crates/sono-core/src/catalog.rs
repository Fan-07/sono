//! The catalog: who's who in music. Real artists with how many fans they have, their real
//! songs with how popular each one is, albums, ISRC codes (the barcode every released
//! recording has), and a 30-second preview of each.
//!
//! This is the half of a music app that Spotify keeps apart from the audio: names,
//! popularity and how things relate, used to search, rank and match. The audio itself
//! still comes only from the free libraries in `online`. A song the catalog knows that
//! isn't free anywhere shows up anyway, marked as a preview, and plays its 30 seconds.
//!
//! Where it comes from, in order:
//! 1. **Sono's shared index** (a Supabase function, `SHARED`): it remembers every
//!    lookup any Sono makes, so popular searches answer from its database, and it can
//!    read whole Spotify playlists. Used when it's up.
//! 2. **Deezer's public API** directly: free, no key, a catalog as big as Spotify's,
//!    with fan counts, popularity ranks, ISRCs and previews.
//!
//! The shared index answers in Deezer's own shapes, so one set of readers handles both.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::online::{WebTrack, enc};
use crate::search::{ArtistHit, squash};

/// Sono's shared index (see the `supabase/` folder in the repository).
pub const SHARED: &str = "https://qqbisizzjvbghhagzxut.supabase.co/functions/v1/catalog";
const DEEZER: &str = "https://api.deezer.com";
const UA: &str = concat!(
    "Sono/",
    env!("CARGO_PKG_VERSION"),
    " (+https://github.com/Fan-07/sono)"
);

/// Previews are fetched fresh when they play: Deezer's preview links stop working after a
/// while, so songs carry this instead of the link itself.
pub const PREVIEW_PREFIX: &str = "deezer-preview:";

// ---------------------------------------------------------------- reading Deezer's shapes

fn s(v: &Value) -> String {
    match v {
        Value::String(s) => s.trim().to_string(),
        Value::Number(n) => n.to_string(),
        _ => String::new(),
    }
}

fn n(v: &Value) -> f64 {
    v.as_f64()
        .or_else(|| v.as_str().and_then(|s| s.parse().ok()))
        .unwrap_or(0.0)
}

/// A song from the catalog. It plays its preview until a free full copy is found.
pub fn track(v: &Value) -> Option<WebTrack> {
    let id = s(&v["id"]);
    let title = s(&v["title"]);
    if id.is_empty() || title.is_empty() || v["readable"] == Value::Bool(false) {
        return None;
    }
    // "contributors" (only on full track answers) names everyone; else the main artist
    let mut artist = v["contributors"]
        .as_array()
        .map(|c| {
            c.iter()
                .map(|a| s(&a["name"]))
                .filter(|a| !a.is_empty())
                .collect::<Vec<_>>()
                .join(", ")
        })
        .unwrap_or_default();
    if artist.is_empty() {
        artist = s(&v["artist"]["name"]);
    }
    let art = ["cover_xl", "cover_big", "cover_medium"]
        .iter()
        .map(|k| s(&v["album"][*k]))
        .find(|u| u.starts_with("http"));
    let has_preview = s(&v["preview"]).starts_with("http");
    Some(WebTrack {
        id: format!("deezer:{id}"),
        source: "deezer".into(),
        title,
        artist,
        album: s(&v["album"]["title"]),
        duration: n(&v["duration"]),
        art,
        stream: if has_preview {
            format!("{PREVIEW_PREFIX}{id}")
        } else {
            String::new()
        },
        downloadable: false,
        license: None,
        page: Some(s(&v["link"])).filter(|l| l.starts_with("http")),
        genre: None,
        plays: Some(n(&v["rank"]) as u64).filter(|r| *r > 0),
        isrc: Some(s(&v["isrc"])).filter(|i| !i.is_empty()),
        preview: true,
        canonical: true,
    })
}

/// An artist from the catalog, with their fan count.
pub fn artist(v: &Value) -> Option<ArtistHit> {
    let id = s(&v["id"]);
    let name = s(&v["name"]);
    if id.is_empty() || name.is_empty() {
        return None;
    }
    // Deezer's stand-in picture for artists without one is an empty grey square: skip it
    let art = ["picture_xl", "picture_big", "picture_medium"]
        .iter()
        .map(|k| s(&v[*k]))
        .find(|u| u.starts_with("http") && !u.contains("/artist//"));
    Some(ArtistHit {
        name,
        art,
        followers: Some(n(&v["nb_fan"]) as u64),
        id: Some(format!("deezer:{id}")),
        verified: true,
        ..Default::default()
    })
}

fn tracks_of(v: &Value) -> Vec<WebTrack> {
    v["data"]
        .as_array()
        .map(|a| a.iter().filter_map(track).collect())
        .unwrap_or_default()
}

fn artists_of(v: &Value) -> Vec<ArtistHit> {
    v["data"]
        .as_array()
        .map(|a| a.iter().filter_map(artist).collect())
        .unwrap_or_default()
}

// ---------------------------------------------------------------- asking

/// The shared index stops being asked for the rest of the session once it fails (so a
/// paused or missing index costs one slow request, not one per search).
static SHARED_DOWN: AtomicBool = AtomicBool::new(false);
/// When the shared index was last found down: it's tried again after a few minutes.
static SHARED_DOWN_AT: AtomicU64 = AtomicU64::new(0);

fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

fn shared_up() -> bool {
    if SHARED_DOWN.load(Ordering::Relaxed)
        && now_secs().saturating_sub(SHARED_DOWN_AT.load(Ordering::Relaxed)) < 300
    {
        return false;
    }
    true
}

/// Ask the shared index. `None` when it can't answer (and then Deezer is asked directly).
fn shared(path_and_query: &str) -> Option<Value> {
    if std::env::var_os("SONO_NO_SHARED_INDEX").is_some() || !shared_up() {
        return None;
    }
    match crate::net::get_within(
        &format!("{SHARED}{path_and_query}"),
        &["Accept: application/json"],
        UA,
        Duration::from_secs(6),
    ) {
        Ok(body) => match serde_json::from_slice::<Value>(&body) {
            Ok(v) if v.get("error").is_none() => {
                SHARED_DOWN.store(false, Ordering::Relaxed);
                Some(v)
            }
            _ => None,
        },
        Err(_) => {
            SHARED_DOWN.store(true, Ordering::Relaxed);
            SHARED_DOWN_AT.store(now_secs(), Ordering::Relaxed);
            None
        }
    }
}

/// Deezer allows about 50 requests every 5 seconds from one address: requests are spaced
/// out to stay under that, even with a big playlist being matched on several threads.
static LAST: Mutex<Option<Instant>> = Mutex::new(None);
const GAP: Duration = Duration::from_millis(110);

fn deezer(path_and_query: &str) -> Result<Value, String> {
    for attempt in 0..3 {
        {
            let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(t) = *last {
                let wait = GAP.saturating_sub(t.elapsed());
                if !wait.is_zero() {
                    std::thread::sleep(wait);
                }
            }
            *last = Some(Instant::now());
        }
        let body = crate::net::get_within(
            &format!("{DEEZER}{path_and_query}"),
            &["Accept: application/json"],
            UA,
            Duration::from_secs(10),
        )?;
        let v: Value = serde_json::from_slice(&body)
            .map_err(|_| "the catalog answered with something unexpected".to_string())?;
        // code 4: too many requests just now
        if v["error"]["code"].as_i64() == Some(4) && attempt < 2 {
            std::thread::sleep(Duration::from_millis(1200));
            continue;
        }
        if v.get("error").is_some() {
            return Err(format!(
                "the catalog said no ({})",
                s(&v["error"]["message"])
            ));
        }
        return Ok(v);
    }
    Err("the catalog is busy".into())
}

/// Ask the shared index, or Deezer when the index can't answer.
fn ask(shared_path: &str, deezer_path: &str) -> Result<Value, String> {
    match shared(shared_path) {
        Some(v) => Ok(v),
        None => deezer(deezer_path),
    }
}

// ---------------------------------------------------------------- what the app uses

/// What the catalog knows about a search.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Found {
    pub artists: Vec<ArtistHit>,
    pub tracks: Vec<WebTrack>,
}

/// Artists and songs for a search, the best-known first. When the search is an artist's
/// name, that artist's most popular songs are included too (like Spotify does).
pub fn search(query: &str) -> Result<Found, String> {
    let q = query.trim();
    if q.is_empty() {
        return Ok(Found::default());
    }
    if let Some(v) = shared(&format!("/search?q={}", enc(q))) {
        return Ok(Found {
            artists: artists_of(&v["artists"]),
            tracks: tracks_of(&v["tracks"]),
        });
    }
    let (artists, tracks) = std::thread::scope(|sc| {
        let a = sc.spawn(|| deezer(&format!("/search/artist?q={}&limit=6", enc(q))));
        let t = sc.spawn(|| deezer(&format!("/search/track?q={}&limit=30", enc(q))));
        (
            a.join().unwrap_or_else(|_| Err("crashed".into())),
            t.join().unwrap_or_else(|_| Err("crashed".into())),
        )
    });
    if artists.is_err() && tracks.is_err() {
        return Err(tracks.err().unwrap_or_default());
    }
    let artists = artists.map(|v| artists_of(&v)).unwrap_or_default();
    let mut tracks = tracks.map(|v| tracks_of(&v)).unwrap_or_default();
    // "weezer": add Weezer's own top songs, which a plain song search can miss
    if let Some(a) = artists.iter().find(|a| squash(&a.name) == squash(q))
        && let Some(id) = a.id.as_deref().and_then(|i| i.strip_prefix("deezer:"))
        && let Ok(top) = deezer(&format!("/artist/{id}/top?limit=15"))
    {
        let mut top = tracks_of(&top);
        let have: std::collections::HashSet<String> = top.iter().map(|t| t.id.clone()).collect();
        tracks.retain(|t| !have.contains(&t.id));
        top.extend(tracks);
        tracks = top;
    }
    Ok(Found { artists, tracks })
}

/// An artist's most popular songs.
pub fn artist_top(id: &str, limit: usize) -> Result<Vec<WebTrack>, String> {
    let id = id.strip_prefix("deezer:").unwrap_or(id);
    let v = ask(
        &format!("/artist?id={}&limit={limit}", enc(id)),
        &format!("/artist/{}/top?limit={limit}", enc(id)),
    )?;
    Ok(tracks_of(&v))
}

/// Turn a preview placeholder into a link that works right now. Anything else is returned
/// as it is.
pub fn resolve_stream(url: &str) -> Result<String, String> {
    let Some(id) = url.strip_prefix(PREVIEW_PREFIX) else {
        return Ok(url.to_string());
    };
    let v = deezer(&format!("/track/{}", enc(id)))?;
    let p = s(&v["preview"]);
    if p.starts_with("http") {
        Ok(p)
    } else {
        Err("this song has no preview".into())
    }
}

/// A whole Spotify playlist or album, read by the shared index (Spotify's embed page,
/// which Sono reads otherwise, only lists the first 100 songs). `None` when the index
/// can't read it.
pub fn spotify_list(kind: &str, id: &str) -> Option<(String, Option<String>, Vec<Want>)> {
    let v = shared(&format!("/spotify?kind={}&id={}", enc(kind), enc(id)))?;
    let songs: Vec<Want> = serde_json::from_value(v["songs"].clone()).ok()?;
    if songs.is_empty() {
        return None;
    }
    Some((
        s(&v["name"]),
        Some(s(&v["picture"])).filter(|p| p.starts_with("http")),
        songs,
    ))
}

/// A song asked for by name (from a playlist, say).
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Want {
    pub title: String,
    pub artist: String,
    pub album: String,
    /// Seconds, 0 when not known.
    pub duration: f64,
    pub isrc: Option<String>,
}

/// The catalog's version of a song asked for by name, if it has one that matches well
/// enough, with how sure the match is.
pub fn lookup(w: &Want) -> Option<(WebTrack, f64)> {
    // an ISRC names exactly one recording
    if let Some(isrc) = w.isrc.as_deref().map(str::trim).filter(|i| i.len() >= 10) {
        if let Ok(v) = ask(
            &format!("/isrc?code={}", enc(isrc)),
            &format!("/track/isrc:{}", enc(isrc)),
        ) && let Some(t) = track(&v)
        {
            return Some((t, 1.0));
        }
    }
    let title = crate::online::norm(&w.title);
    let first_artist = primary_artist(&w.artist);
    let mut candidates: Vec<WebTrack> = Vec::new();
    if !first_artist.is_empty() {
        let q = format!(
            "artist:\"{}\" track:\"{}\"",
            first_artist.replace('"', ""),
            title.replace('"', "")
        );
        if let Ok(v) = ask(
            &format!("/search?strict=1&q={}", enc(&q)),
            &format!("/search/track?q={}&limit=10", enc(&q)),
        ) {
            candidates.extend(tracks_of(v.get("tracks").unwrap_or(&v)));
        }
    }
    if candidates.is_empty() {
        let q = format!("{first_artist} {title}");
        if let Ok(v) = ask(
            &format!("/search?q={}", enc(q.trim())),
            &format!("/search/track?q={}&limit=10", enc(q.trim())),
        ) {
            candidates.extend(tracks_of(v.get("tracks").unwrap_or(&v)));
        }
    }
    let mut best: Option<(WebTrack, f64)> = None;
    for c in candidates {
        let sc = confidence(w, &c);
        if best
            .as_ref()
            .is_none_or(|(b, bs)| sc > *bs || (sc == *bs && c.plays > b.plays))
        {
            best = Some((c, sc));
        }
    }
    best.filter(|(_, sc)| *sc >= MAYBE)
}

// ---------------------------------------------------------------- matching

/// A match at least this sure is used without a second thought.
pub const SURE: f64 = 0.85;
/// A match at least this sure is used, but counted as "probably" in the import report.
pub const MAYBE: f64 = 0.7;

/// The first artist named: "Tyler, The Creator, Frank Ocean" is hard to split, so a
/// known comma name is kept whole.
pub fn primary_artist(artists: &str) -> String {
    let a = artists.trim();
    for keep in [
        "Tyler, The Creator",
        "Earth, Wind & Fire",
        "Crosby, Stills, Nash & Young",
        "Emerson, Lake & Palmer",
        "Peter, Paul and Mary",
    ] {
        if a.len() >= keep.len() && a[..keep.len()].eq_ignore_ascii_case(keep) {
            return keep.to_string();
        }
    }
    let lower = a.to_lowercase();
    let mut cut = a.len();
    for sep in [
        ",",
        " & ",
        " feat. ",
        " feat ",
        " ft. ",
        " ft ",
        " featuring ",
        " x ",
        " and ",
        ";",
        " / ",
    ] {
        if let Some(i) = lower.find(sep) {
            cut = cut.min(i);
        }
    }
    a[..cut].trim().to_string()
}

/// Every artist named, folded and squashed.
fn artist_set(artists: &str) -> Vec<String> {
    let mut out = vec![squash(&primary_artist(artists))];
    let lower = artists
        .to_lowercase()
        .replace(" featuring ", ",")
        .replace(" feat. ", ",")
        .replace(" feat ", ",")
        .replace(" ft. ", ",")
        .replace(" x ", ",");
    for part in lower.split([',', '&', ';', '/']) {
        let p = squash(part.trim());
        if !p.is_empty() && !out.contains(&p) {
            out.push(p);
        }
    }
    out.retain(|a| !a.is_empty());
    out
}

/// What kind of version a title says it is: a remix, a live recording, a cover… or the
/// original (empty). "Remastered", "Radio Edit" and "feat." don't make it a different
/// version.
pub fn version_tags(title: &str) -> Vec<&'static str> {
    let t = format!(" {} ", crate::search::fold(title));
    const TAGS: &[(&str, &str)] = &[
        (" remix", "remix"),
        (" rmx ", "remix"),
        (" flip ", "remix"),
        (" bootleg ", "remix"),
        (" rework ", "remix"),
        (" mashup ", "remix"),
        (" mash up ", "remix"),
        (" vip ", "remix"),
        (" live ", "live"),
        (" unplugged ", "live"),
        (" acoustic ", "acoustic"),
        (" cover ", "cover"),
        (" tribute ", "cover"),
        (" instrumental", "instrumental"),
        (" karaoke ", "karaoke"),
        (" a cappella ", "acapella"),
        (" acapella ", "acapella"),
        (" sped up ", "sped up"),
        (" speed up ", "sped up"),
        (" nightcore ", "sped up"),
        (" slowed ", "slowed"),
        (" reverb ", "slowed"),
        (" 8d ", "8d"),
        (" demo ", "demo"),
        (" extended ", "extended"),
        (" club mix ", "remix"),
        (" dub ", "remix"),
        (" orchestral ", "cover"),
        (" piano version ", "cover"),
        (" lofi ", "remix"),
        (" lo fi ", "remix"),
    ];
    let mut out: Vec<&'static str> = Vec::new();
    for (needle, tag) in TAGS {
        if t.contains(needle) && !out.contains(tag) {
            out.push(tag);
        }
    }
    // "Something (Someone Remix)" written as "Mix" alone: "Original Mix" is the original
    if t.contains(" mix ")
        && !t.contains(" original mix ")
        && !t.contains(" radio mix ")
        && out.is_empty()
    {
        out.push("remix");
    }
    out
}

/// How sure Sono is that `got` is the song asked for, 0 to 1. Uses the ISRC when both
/// have one, then title, artists, version (a live take isn't the studio song) and length.
pub fn confidence(w: &Want, got: &WebTrack) -> f64 {
    if let (Some(a), Some(b)) = (w.isrc.as_deref(), got.isrc.as_deref())
        && !a.is_empty()
        && a.eq_ignore_ascii_case(b)
    {
        return 1.0;
    }
    let (wt, gt) = (
        squash(&crate::online::norm(&w.title)),
        squash(&crate::online::norm(&got.title)),
    );
    let title = if wt.is_empty() || gt.is_empty() {
        0.0
    } else if wt == gt {
        1.0
    } else {
        let (a, b) = (
            crate::online::norm(&w.title),
            crate::online::norm(&got.title),
        );
        let aw: std::collections::HashSet<&str> = a.split(' ').collect();
        let bw: std::collections::HashSet<&str> = b.split(' ').collect();
        let common = aw.intersection(&bw).count() as f64;
        let words = common / aw.len().max(bw.len()).max(1) as f64;
        // a typo or two in a long title
        let typo = crate::search::typo_distance(&wt, &gt, 3);
        let near = if wt.len() >= 8 && typo <= 2 { 0.9 } else { 0.0 };
        words.max(near) * 0.95
    };
    let artist = if w.artist.trim().is_empty() {
        0.75 // nothing to check against: neither for nor against
    } else {
        let want = artist_set(&w.artist);
        let have = artist_set(&got.artist);
        if want.first() == have.first() {
            1.0
        } else if want.iter().any(|a| have.contains(a)) {
            0.8
        } else if want.first().zip(have.first()).is_some_and(|(a, b)| {
            a.len() >= 4 && b.len() >= 4 && (a.contains(b.as_str()) || b.contains(a.as_str()))
        }) {
            0.7
        } else {
            0.0
        }
    };
    let mut sc = title * 0.6 + artist * 0.4;
    // a remix isn't the original, and the other way round
    let (wv, gv) = (version_tags(&w.title), version_tags(&got.title));
    if wv != gv {
        sc -= if wv.is_empty() || gv.is_empty() {
            0.25
        } else {
            0.1
        };
    }
    if w.duration > 0.0 && got.duration > 0.0 {
        let off = (w.duration - got.duration).abs();
        sc += if off <= 3.0 {
            0.05
        } else if off <= 10.0 {
            0.0
        } else if off <= 30.0 {
            -0.1
        } else {
            -0.3
        };
    }
    sc.clamp(0.0, 1.0)
}

/// When a free library has a full copy of a catalog song, play that instead of the
/// preview: the free copy keeps its audio, the catalog lends its proper name, cover,
/// album, ISRC and popularity.
pub fn adopt(catalog: &WebTrack, free: WebTrack) -> WebTrack {
    WebTrack {
        title: catalog.title.clone(),
        artist: catalog.artist.clone(),
        album: if catalog.album.is_empty() {
            free.album.clone()
        } else {
            catalog.album.clone()
        },
        art: catalog.art.clone().or(free.art.clone()),
        plays: catalog.plays.max(free.plays),
        isrc: catalog.isrc.clone().or(free.isrc.clone()),
        duration: if free.duration > 0.0 {
            free.duration
        } else {
            catalog.duration
        },
        canonical: true,
        preview: false,
        ..free
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn deezer_track_json() -> Value {
        serde_json::json!({
            "id": 3135556, "readable": true, "title": "Buddy Holly", "title_short": "Buddy Holly",
            "link": "https://www.deezer.com/track/3135556", "duration": 159, "rank": 812345,
            "explicit_lyrics": false, "preview": "https://cdnt-preview.dzcdn.net/api/1/1/x.mp3?hdnea=exp=1",
            "artist": {"id": 1162, "name": "Weezer"},
            "album": {"id": 302127, "title": "Weezer (Blue Album)", "cover_xl": "https://e-cdns-images.dzcdn.net/images/cover/x/1000x1000.jpg"},
            "type": "track"
        })
    }

    #[test]
    fn reads_deezer_songs_and_artists() {
        let t = track(&deezer_track_json()).unwrap();
        assert_eq!(t.id, "deezer:3135556");
        assert_eq!(
            (t.title.as_str(), t.artist.as_str(), t.album.as_str()),
            ("Buddy Holly", "Weezer", "Weezer (Blue Album)")
        );
        assert_eq!(
            t.stream, "deezer-preview:3135556",
            "previews are fetched fresh when played"
        );
        assert!(t.preview && t.canonical && !t.downloadable);
        assert_eq!(t.plays, Some(812345));
        assert_eq!(t.duration, 159.0);
        let a = artist(&serde_json::json!({"id": 1162, "name": "Weezer", "nb_fan": 2512345, "picture_xl": "https://e-cdns-images.dzcdn.net/images/artist/abc/1000x1000.jpg"})).unwrap();
        assert_eq!(a.followers, Some(2512345));
        assert_eq!(a.id.as_deref(), Some("deezer:1162"));
        assert!(a.verified && a.art.is_some());
        let blank = artist(&serde_json::json!({"id": 1, "name": "Nobody", "nb_fan": 3, "picture_xl": "https://e-cdns-images.dzcdn.net/images/artist//1000x1000-000000-80-0-0.jpg"})).unwrap();
        assert!(
            blank.art.is_none(),
            "the grey stand-in picture isn't a picture"
        );
        let full = track(&serde_json::json!({"id": 1, "title": "911 / Mr. Lonely", "isrc": "USQX91700001", "contributors": [{"name": "Tyler, The Creator"}, {"name": "Frank Ocean"}], "artist": {"name": "Tyler, The Creator"}, "album": {}})).unwrap();
        assert_eq!(full.artist, "Tyler, The Creator, Frank Ocean");
        assert_eq!(full.isrc.as_deref(), Some("USQX91700001"));
        assert!(full.stream.is_empty(), "no preview, nothing to play");
    }

    #[test]
    fn primary_artists() {
        assert_eq!(
            primary_artist("Tyler, The Creator, Frank Ocean, Steve Lacy"),
            "Tyler, The Creator"
        );
        assert_eq!(
            primary_artist("Daniel Caesar, Pharrell Williams"),
            "Daniel Caesar"
        );
        assert_eq!(primary_artist("Jay-Z feat. Kanye West"), "Jay-Z");
        assert_eq!(primary_artist("Simon & Garfunkel"), "Simon");
        assert_eq!(primary_artist("Weezer"), "Weezer");
    }

    #[test]
    fn versions() {
        assert!(version_tags("Buddy Holly").is_empty());
        assert!(version_tags("Say It Ain't So - Remastered 2004").is_empty());
        assert!(version_tags("Redbone (Radio Edit)").is_empty());
        assert_eq!(
            version_tags("Flashing Lights (DROPWIZZ FLIP)"),
            vec!["remix"]
        );
        assert_eq!(version_tags("MAMA (Dujak Remix)"), vec!["remix"]);
        assert_eq!(version_tags("Nights - Live at Coachella"), vec!["live"]);
        assert_eq!(
            version_tags("Island in the Sun (Acoustic Cover)"),
            vec!["acoustic", "cover"]
        );
        assert_eq!(version_tags("Alright (sped up)"), vec!["sped up"]);
        assert_eq!(version_tags("Strobe (Club Mix)"), vec!["remix"]);
        assert!(version_tags("Strobe (Original Mix)").is_empty());
    }

    fn got(title: &str, artist: &str, duration: f64) -> WebTrack {
        WebTrack {
            id: format!("x:{title}"),
            title: title.into(),
            artist: artist.into(),
            duration,
            ..Default::default()
        }
    }

    fn want(title: &str, artist: &str, duration: f64) -> Want {
        Want {
            title: title.into(),
            artist: artist.into(),
            duration,
            ..Default::default()
        }
    }

    #[test]
    fn confident_matches() {
        let w = want(
            "911 / Mr. Lonely (feat. Frank Ocean & Steve Lacy)",
            "Tyler, The Creator, Frank Ocean, Steve Lacy",
            255.0,
        );
        assert!(confidence(&w, &got("911 / Mr. Lonely", "Tyler, The Creator", 255.0)) >= SURE);
        let w = want("Alright", "Kendrick Lamar", 219.0);
        assert!(confidence(&w, &got("Alright", "Kendrick Lamar", 219.0)) >= SURE);
        assert!(
            confidence(&w, &got("ALRIGHT!", "kendrick lamar", 222.0)) >= SURE,
            "case, punctuation, a few seconds"
        );
        assert!(
            confidence(&w, &got("Alright", "Some Uploader", 219.0)) < MAYBE,
            "same name, different artist"
        );
        assert!(
            confidence(&w, &got("Alright (Remix)", "Kendrick Lamar", 230.0)) < SURE,
            "a remix isn't the song"
        );
        assert!(
            confidence(&w, &got("Alright", "Kendrick Lamar", 420.0)) < SURE,
            "far too long: some other version"
        );
        assert!(confidence(&w, &got("Alright Now", "Free", 330.0)) < MAYBE);
        let isrc = Want {
            isrc: Some("USUM71502498".into()),
            ..want("x", "y", 0.0)
        };
        assert_eq!(
            confidence(
                &isrc,
                &WebTrack {
                    isrc: Some("usum71502498".into()),
                    ..got("Alright", "Kendrick Lamar", 0.0)
                }
            ),
            1.0
        );
        // a remix asked for finds the remix
        let w = want("Moonlight (Dujak Remix)", "Kali Uchis", 0.0);
        assert!(confidence(&w, &got("Moonlight (Dujak Remix)", "Kali Uchis", 0.0)) >= SURE);
        assert!(
            confidence(&w, &got("Moonlight", "Kali Uchis", 0.0))
                < confidence(&w, &got("Moonlight (Dujak Remix)", "Kali Uchis", 0.0))
        );
    }

    #[test]
    fn free_copies_take_the_catalogs_name() {
        let cat = track(&deezer_track_json()).unwrap();
        let free = WebTrack {
            id: "audius:1".into(),
            source: "audius".into(),
            stream: "https://audius/1".into(),
            title: "buddy holly".into(),
            artist: "weezer".into(),
            duration: 160.0,
            ..Default::default()
        };
        let t = adopt(&cat, free);
        assert_eq!(
            (t.id.as_str(), t.stream.as_str()),
            ("audius:1", "https://audius/1"),
            "plays the free copy"
        );
        assert_eq!(
            (t.title.as_str(), t.artist.as_str()),
            ("Buddy Holly", "Weezer")
        );
        assert!(t.canonical && !t.preview);
        assert_eq!(t.plays, Some(812345));
    }

    #[test]
    fn resolving_leaves_ordinary_links_alone() {
        assert_eq!(
            resolve_stream("https://x/y.mp3").unwrap(),
            "https://x/y.mp3"
        );
    }
}

//! The public library: free, legal music from online libraries, plus turning other apps'
//! playlists into lists of songs.
//!
//! Sources, all free to stream, and free to download where the artist allows it:
//! - **Audius**: artists upload their own music to stream for free. Downloads only where
//!   the artist switched them on.
//! - **Internet Archive**: Creative Commons and public-domain audio, and live concert
//!   recordings from bands that allow taping. Always downloadable.
//! - **Openverse**: WordPress's search over openly licensed audio from many sites (Jamendo,
//!   Wikimedia Commons, ccMixter, Free Music Archive mirrors and more). No key needed.
//! - **ccMixter**: Creative Commons songs and remixes. Always downloadable.
//! - **Jamendo**: Creative Commons music. Needs a free key from devportal.jamendo.com
//!   (Openverse already covers much of Jamendo without one).
//!
//! Spotify and YouTube playlists are only read as lists of song names; each song is then
//! looked up on the sources above. No audio ever comes from Spotify or YouTube.
//!
//! Everything here talks to the web through `net`: one pool of open connections, shared.

use std::collections::HashSet;
use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// A song from an online library.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct WebTrack {
    /// "audius:abc", "archive:item/file.mp3", "jamendo:123": unique across sources.
    pub id: String,
    /// "audius", "archive" or "jamendo".
    pub source: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    /// Seconds; 0 when the source doesn't say.
    pub duration: f64,
    /// Cover art.
    pub art: Option<String>,
    /// Where the audio is.
    pub stream: String,
    /// Whether the artist allows keeping a copy.
    pub downloadable: bool,
    /// The license, when the source says (a Creative Commons link, usually).
    pub license: Option<String>,
    /// The song's page on its source, to credit the artist.
    pub page: Option<String>,
    pub genre: Option<String>,
    /// How many times it's been played (or downloaded), where the source says: puts an
    /// artist's best-known songs first.
    pub plays: Option<u64>,
    /// The recording's ISRC, when known: the same code on every service.
    pub isrc: Option<String>,
    /// Only a 30-second preview plays (a catalog song no free library has in full).
    pub preview: bool,
    /// The released song itself (from the catalog, or a free copy matched to it), not an
    /// upload that only shares its name.
    pub canonical: bool,
    /// Your own copy of this song (a library song's id): it plays that file, in full,
    /// instead of the preview.
    pub mine: Option<String>,
    /// Honest audio quality/format label (e.g. "FLAC", "320 kbps", "129 kbps").
    pub quality: Option<String>,
    /// True once a full-copy lookup actually ran and found nothing (so UI can dim it honestly).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub missing: bool,
    /// How many places put this song first for the search that's running. What a place puts
    /// first can be right without sharing a word with the search: a line of the lyrics.
    #[serde(skip)]
    pub firsts: u8,
}

/// Keys and optional server addresses for sources that support them.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Keys {
    pub jamendo: Option<String>,
    pub tidal_url: Option<String>,
}

pub(crate) const UA: &str = concat!("Sono/", env!("CARGO_PKG_VERSION"), " (+https://github.com/Fan-07/sono)");
/// Audius answers at a main address and at its "discovery" nodes; the first that works is
/// used for the rest of the session.
const AUDIUS_HOSTS: &[&str] = &["https://api.audius.co/v1", "https://discoveryprovider.audius.co/v1", "https://discoveryprovider2.audius.co/v1"];
static AUDIUS_HOST: std::sync::Mutex<Option<&'static str>> = std::sync::Mutex::new(None);

/// Ask Audius, trying the next address if one is down.
fn audius_get(path_and_query: &str) -> Result<(Value, &'static str), String> {
    let known = *AUDIUS_HOST.lock().unwrap();
    let order: Vec<&'static str> = known.into_iter().chain(AUDIUS_HOSTS.iter().copied().filter(|h| Some(*h) != known)).collect();
    let mut last = String::from("couldn't reach Audius");
    for host in order {
        match get_json(&format!("{host}{path_and_query}")) {
            Ok(v) => {
                *AUDIUS_HOST.lock().unwrap() = Some(host);
                return Ok((v, host));
            }
            Err(e) => last = e,
        }
    }
    Err(last)
}
const APP_NAME: &str = "sono";

// ---------------------------------------------------------------- http

/// GET a page or API answer.
pub fn get(url: &str, headers: &[&str]) -> Result<Vec<u8>, String> {
    crate::net::get(url, headers, UA)
}

/// API answers come back in well under a second when a library is healthy: one that's
/// this slow is skipped, so it doesn't hold up a search.
const API_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(12);

fn get_json(url: &str) -> Result<Value, String> {
    let body = crate::net::get_within(url, &["Accept: application/json"], UA, API_TIMEOUT)?;
    serde_json::from_slice(&body).map_err(|_| "a music library answered with something unexpected".to_string())
}

/// Download `url` to `to`, through a temporary file so a half-finished download never
/// looks like a song.
pub fn download(url: &str, to: &Path) -> Result<(), String> {
    download_with_meta(url, None, None, 0.0, to)
}

/// Same as `download`, passing song metadata so blocked YouTube Music streams can fall back
/// to JioSaavn's direct 320 kbps AAC copy.
pub fn download_with_meta(url: &str, title: Option<&str>, artist: Option<&str>, duration: f64, to: &Path) -> Result<(), String> {
    if crate::net::blocked() {
        return Err(crate::net::BLOCKED_WHY.into());
    }
    if let Some(video_id) = url.strip_prefix(crate::ytm::STREAM_PREFIX) {
        return crate::ytm::fetch_to_with_meta(video_id, title, artist, duration, to);
    }
    if url.starts_with(crate::tidal::STREAM_PREFIX) {
        let resolved = crate::tidal::resolve_stream(url)?;
        if let Some(dir) = to.parent() {
            std::fs::create_dir_all(dir).map_err(|e| format!("couldn't make {} ({e})", dir.display()))?;
        }
        let tmp = to.with_extension("part");
        if crate::net::download(&resolved, &tmp, UA).is_err() {
            let _ = std::fs::remove_file(&tmp);
            return Err("couldn't download that lossless track".into());
        }
        return std::fs::rename(&tmp, to).map_err(|e| format!("couldn't save the song ({e})"));
    }
    let url = &crate::sources::resolve_url(url)?;
    if let Some(dir) = to.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("couldn't make {} ({e})", dir.display()))?;
    }
    let tmp = to.with_extension("part");
    if crate::net::download(url, &tmp, UA).is_err() {
        let _ = std::fs::remove_file(&tmp);
        return Err("couldn't download that song".into());
    }
    std::fs::rename(&tmp, to).map_err(|e| format!("couldn't save the song ({e})"))
}

/// Something long that's online, to be read a part at a time (see `long`).
pub fn open_long(url: &str) -> Result<crate::long::Source, String> {
    crate::long::web(url, UA)
}

/// Start fetching a song and read it as it arrives (see `net::open`).
pub fn open_stream(url: &str) -> Result<(Box<dyn std::io::Read + Send>, Option<u64>), String> {
    let url = &crate::sources::resolve_url(url)?;
    crate::net::open(url, UA)
}

/// Percent-encode for a URL query value or path segment.
pub fn enc(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 3);
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

fn s(v: &Value) -> String {
    match v {
        Value::String(s) => s.trim().to_string(),
        Value::Number(n) => n.to_string(),
        Value::Array(a) => a.first().map(s).unwrap_or_default(),
        _ => String::new(),
    }
}

fn f(v: &Value) -> f64 {
    match v {
        Value::Number(n) => n.as_f64().unwrap_or(0.0),
        Value::String(t) => clock_secs(t),
        _ => 0.0,
    }
}

/// "245.3", "4:05" or "1:02:03" -> seconds.
pub fn clock_secs(t: &str) -> f64 {
    let t = t.trim();
    if let Ok(x) = t.parse::<f64>() {
        return x;
    }
    t.split(':').try_fold(0.0, |acc, p| p.trim().parse::<f64>().ok().map(|x| acc * 60.0 + x)).unwrap_or(0.0)
}

// ---------------------------------------------------------------- audius

/// Text a website prepared for its pages ("Study &amp; Sleep"), as it was typed.
fn plain(t: &str) -> String {
    [("&lt;", "<"), ("&gt;", ">"), ("&quot;", "\""), ("&#39;", "'"), ("&#x27;", "'"), ("&amp;", "&")].iter().fold(t.to_string(), |t, (a, b)| t.replace(a, b))
}

pub fn audius_track(t: &Value, host: &str) -> Option<WebTrack> {
    let id = s(&t["id"]);
    if id.is_empty() || t["is_streamable"] == Value::Bool(false) || t["is_delete"] == Value::Bool(true) {
        return None;
    }
    // songs locked behind a purchase or a follow can't be played freely
    if !t["stream_conditions"].is_null() {
        return None;
    }
    let art = &t["artwork"];
    let art = [&art["480x480"], &art["1000x1000"], &art["150x150"]].iter().map(|v| s(v)).find(|u| u.starts_with("http"));
    let downloadable = t["downloadable"].as_bool().or(t["is_downloadable"].as_bool()).unwrap_or(false);
    let permalink = s(&t["permalink"]);
    Some(WebTrack {
        id: format!("audius:{id}"),
        source: "audius".into(),
        title: plain(&s(&t["title"])),
        artist: plain(&s(&t["user"]["name"])),
        album: String::new(),
        duration: f(&t["duration"]),
        art,
        stream: format!("{host}/tracks/{}/stream?app_name={APP_NAME}", enc(&id)),
        downloadable,
        license: None,
        page: (!permalink.is_empty()).then(|| format!("https://audius.co{permalink}")),
        genre: Some(s(&t["genre"])).filter(|g| !g.is_empty()),
        plays: t["play_count"].as_u64(),
        ..Default::default()
    })
}

fn audius_list(v: &Value, host: &str) -> Vec<WebTrack> {
    v["data"].as_array().map(|a| a.iter().filter_map(|t| audius_track(t, host)).collect()).unwrap_or_default()
}

pub fn audius_search(query: &str, limit: usize) -> Result<Vec<WebTrack>, String> {
    let (v, host) = audius_get(&format!("/tracks/search?query={}&limit={limit}&app_name={APP_NAME}", enc(query)))?;
    Ok(audius_list(&v, host))
}

/// The most played songs this week, optionally in one genre (Audius's own genre names).
pub fn audius_trending(genre: Option<&str>) -> Result<Vec<WebTrack>, String> {
    let g = genre.map(|g| format!("&genre={}", enc(g))).unwrap_or_default();
    let (v, host) = audius_get(&format!("/tracks/trending?time=week{g}&app_name={APP_NAME}"))?;
    Ok(audius_list(&v, host))
}

/// If the search is an artist's name: that artist's songs, most played first.
pub fn audius_artist(query: &str, limit: usize) -> Result<Vec<WebTrack>, String> {
    audius_artists(query, limit).map(|(_, t)| t)
}

/// Artist accounts whose name matches a search, as search results (picture, followers),
/// and the songs of the one that *is* the search, if any, most played first.
pub fn audius_artists(query: &str, limit: usize) -> Result<(Vec<crate::search::ArtistHit>, Vec<WebTrack>), String> {
    let (v, _) = audius_get(&format!("/users/search?query={}&limit=8&app_name={APP_NAME}", enc(query)))?;
    let users = v["data"].as_array().cloned().unwrap_or_default();
    let hits: Vec<crate::search::ArtistHit> = users.iter().filter_map(audius_profile).collect();
    let tracks = match pick_artist(query, &users) {
        Some(u) => audius_artist_tracks(&s(&u["id"]), limit).unwrap_or_default(),
        None => Vec::new(),
    };
    Ok((hits, tracks))
}

/// An Audius account as an artist result. Accounts with no songs aren't artists.
pub fn audius_profile(u: &Value) -> Option<crate::search::ArtistHit> {
    let id = s(&u["id"]);
    let name = s(&u["name"]);
    if id.is_empty() || name.is_empty() || u["track_count"].as_u64() == Some(0) || u["is_deactivated"] == Value::Bool(true) {
        return None;
    }
    let pic = &u["profile_picture"];
    let art = [&pic["480x480"], &pic["1000x1000"], &pic["150x150"]].iter().map(|v| s(v)).find(|u| u.starts_with("http"));
    Some(crate::search::ArtistHit { name, art, followers: u["follower_count"].as_u64(), id: Some(format!("audius:{id}")), ..Default::default() })
}

/// An Audius artist's songs, most played first.
pub fn audius_artist_tracks(user_id: &str, limit: usize) -> Result<Vec<WebTrack>, String> {
    let (v, host) = audius_get(&format!("/users/{}/tracks?limit={limit}&sort=plays&sort_method=plays&sort_direction=desc&app_name={APP_NAME}", enc(user_id)))?;
    let mut l = audius_list(&v, host);
    l.sort_by_key(|t| std::cmp::Reverse(t.plays.unwrap_or(0)));
    Ok(l)
}

/// The account that is the artist searched for: the name must match, and among matches the
/// one with the most followers wins (so the real artist beats fan pages).
pub fn pick_artist<'a>(query: &str, users: &'a [Value]) -> Option<&'a Value> {
    let q = norm(query);
    if q.is_empty() {
        return None;
    }
    users
        .iter()
        .filter(|u| {
            let name = norm(&s(&u["name"]));
            let handle = squash(&s(&u["handle"]));
            !name.is_empty() && (name == q || handle == squash(&q))
        })
        .max_by_key(|u| u["follower_count"].as_u64().unwrap_or(0))
}

/// Audius's genres, to tell a genre from any other word in someone's taste.
pub const AUDIUS_GENRES: &[&str] = &[
    "Electronic",
    "Rock",
    "Metal",
    "Alternative",
    "Hip-Hop/Rap",
    "Experimental",
    "Punk",
    "Folk",
    "Pop",
    "Ambient",
    "Soundtrack",
    "World",
    "Jazz",
    "Acoustic",
    "Funk",
    "R&B/Soul",
    "Devotional",
    "Classical",
    "Reggae",
    "Podcasts",
    "Country",
    "Spoken Word",
    "Comedy",
    "Blues",
    "Kids",
    "Audiobooks",
    "Latin",
    "Lo-Fi",
    "Hyperpop",
    "Dancehall",
    "Techno",
    "Trap",
    "House",
    "Tech House",
    "Deep House",
    "Disco",
    "Electro",
    "Jungle",
    "Progressive House",
    "Hardstyle",
    "Glitch Hop",
    "Trance",
    "Future Bass",
    "Future House",
    "Tropical House",
    "Downtempo",
    "Drum & Bass",
    "Dubstep",
    "Jersey Club",
    "Vaporwave",
    "Moombahton",
];

/// The Audius genre a word means, if it is one ("lofi" -> "Lo-Fi", "hip hop" -> "Hip-Hop/Rap").
pub fn audius_genre(word: &str) -> Option<&'static str> {
    let w = squash(word);
    if w.is_empty() {
        return None;
    }
    let alias = match w.as_str() {
        "hiphop" | "rap" => Some("Hip-Hop/Rap"),
        "rnb" | "soul" | "randb" => Some("R&B/Soul"),
        "dnb" | "drumandbass" | "drumnbass" => Some("Drum & Bass"),
        "edm" => Some("Electronic"),
        "chill" | "chillout" => Some("Downtempo"),
        "lofihiphop" | "lofibeats" => Some("Lo-Fi"),
        _ => None,
    };
    alias.or_else(|| {
        AUDIUS_GENRES.iter().copied().find(|g| {
            let gs = squash(g);
            gs == w || g.split('/').any(|part| squash(part) == w)
        })
    })
}

/// Lowercase letters and digits only: "Lo-Fi" -> "lofi".
fn squash(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

// ---------------------------------------------------------------- internet archive

/// Only audio that's clearly free to share: a license on file, or a live-music or netlabel
/// collection whose whole point is free sharing.
const ARCHIVE_FREE: &str = "mediatype:audio AND (licenseurl:*creativecommons* OR licenseurl:*publicdomain* OR collection:etree OR collection:netlabels)";

/// Items (albums, concerts) matching a search, best first.
pub fn archive_items(query: &str, rows: usize) -> Result<Vec<Value>, String> {
    let q = format!("({query}) AND {ARCHIVE_FREE}");
    let url = format!(
        "https://archive.org/advancedsearch.php?q={}&fl[]=identifier&fl[]=title&fl[]=creator&fl[]=licenseurl&fl[]=collection&sort[]=downloads+desc&rows={rows}&page=1&output=json",
        enc(&q)
    );
    let v = get_json(&url)?;
    Ok(v["response"]["docs"].as_array().cloned().unwrap_or_default())
}

/// Whether an archive item belongs to a collection ("etree": live concert recordings).
fn in_collection(item: &Value, meta: &Value, name: &str) -> bool {
    [&item["collection"], &meta["metadata"]["collection"]].iter().any(|c| match c {
        Value::String(x) => x.eq_ignore_ascii_case(name),
        Value::Array(a) => a.iter().any(|x| x.as_str().is_some_and(|x| x.eq_ignore_ascii_case(name))),
        _ => false,
    })
}

/// The playable songs inside one archive item, from its file list. Songs from a concert
/// recording are named "(Live)", so they're never mistaken for the studio song.
pub fn archive_tracks(item: &Value, meta: &Value) -> Vec<WebTrack> {
    let id = s(&item["identifier"]);
    let md = &meta["metadata"];
    let concert = in_collection(item, meta, "etree");
    let album = Some(s(&md["title"])).filter(|t| !t.is_empty()).unwrap_or_else(|| s(&item["title"]));
    let creator = Some(s(&md["creator"])).filter(|t| !t.is_empty()).unwrap_or_else(|| s(&item["creator"]));
    let license = Some(s(&md["licenseurl"])).filter(|l| !l.is_empty()).or_else(|| Some(s(&item["licenseurl"])).filter(|l| !l.is_empty()));
    let files = meta["files"].as_array().cloned().unwrap_or_default();
    let mut out: Vec<(u32, WebTrack)> = Vec::new();
    for file in &files {
        let name = s(&file["name"]);
        let format = s(&file["format"]).to_lowercase();
        // one copy of each song: the mp3 (the originals are often huge flac/wav files)
        if !(name.to_lowercase().ends_with(".mp3") && (format.contains("mp3") || format.is_empty())) {
            continue;
        }
        if format.contains("64kbps") || name.contains("_64kb") || file["source"] == "metadata" {
            continue;
        }
        let stem = name.rsplit('/').next().unwrap_or(&name).trim_end_matches(".mp3").replace('_', " ");
        let mut title = Some(s(&file["title"])).filter(|t| !t.is_empty()).unwrap_or(stem);
        if concert && !crate::catalog::version_tags(&title).contains(&"live") {
            title = format!("{title} (Live)");
        }
        let artist = Some(s(&file["creator"]))
            .filter(|t| !t.is_empty())
            .or_else(|| Some(s(&file["artist"])).filter(|t| !t.is_empty()))
            .unwrap_or_else(|| creator.clone());
        let path: Vec<String> = name.split('/').map(enc).collect();
        let track_no = s(&file["track"]).split('/').next().and_then(|n| n.trim().parse().ok()).unwrap_or(u32::MAX);
        out.push((
            track_no,
            WebTrack {
                id: format!("archive:{id}/{name}"),
                source: "archive".into(),
                title,
                artist,
                album: album.clone(),
                duration: f(&file["length"]),
                art: Some(format!("https://archive.org/services/img/{}", enc(&id))),
                stream: format!("https://archive.org/download/{}/{}", enc(&id), path.join("/")),
                downloadable: true,
                license: license.clone(),
                page: Some(format!("https://archive.org/details/{}", enc(&id))),
                genre: None,
                plays: None,
                ..Default::default()
            },
        ));
    }
    // VBR mp3s sometimes sit next to a second set at another bitrate: keep one per title
    let mut seen = HashSet::new();
    out.retain(|(_, t)| seen.insert(t.title.to_lowercase()));
    out.sort_by_key(|(n, _)| *n);
    out.into_iter().map(|(_, t)| t).collect()
}

fn archive_meta(id: &str) -> Result<Value, String> {
    get_json(&format!("https://archive.org/metadata/{}", enc(id)))
}

/// Songs from the Internet Archive. Items are albums or concerts, so this opens the best
/// few and lists their songs, those whose names match the search first.
pub fn archive_search(query: &str, items: usize, per_item: usize) -> Result<Vec<WebTrack>, String> {
    let words: Vec<String> = query.split_whitespace().map(|w| w.replace(['"', '(', ')', ':'], "")).filter(|w| !w.is_empty()).collect();
    if words.is_empty() {
        return Ok(Vec::new());
    }
    let q = words.iter().map(|w| format!("\"{w}\"")).collect::<Vec<_>>().join(" AND ");
    Ok(archive_open(&archive_items(&q, items)?, query, per_item))
}

/// Long recordings on the Internet Archive about these words: netlabel mixes, whole sets.
pub fn archive_long(words: &[String], items: usize) -> Result<Vec<WebTrack>, String> {
    let words: Vec<String> = words.iter().take(4).map(|w| format!("\"{}\"", w.replace('"', ""))).collect();
    // (any two of a longer search: hardly anything has them all)
    let q = if words.len() <= 2 {
        words.join(" AND ")
    } else {
        words.iter().enumerate().flat_map(|(i, a)| words[i + 1..].iter().map(move |b| format!("({a} AND {b})"))).collect::<Vec<_>>().join(" OR ")
    };
    let found = archive_items(&format!("({q}) AND NOT collection:(librivoxaudio OR audio_bookspoetry OR podcasts OR audio_religion)"), items)?;
    Ok(archive_open(&found, "", usize::MAX).into_iter().filter(|t| t.duration >= crate::long::LONG).collect())
}

/// One artist's albums and concerts on the Internet Archive, most downloaded first, with
/// all their songs, the ones named like `title` first.
pub fn archive_by_artist(artist: &str, title: &str, items: usize) -> Result<Vec<WebTrack>, String> {
    let name = artist.replace(['"', '(', ')', ':', '\\'], " ");
    let name = name.trim();
    if name.is_empty() {
        return Ok(Vec::new());
    }
    Ok(archive_open(&archive_items(&format!("creator:(\"{name}\")"), items)?, title, usize::MAX))
}

/// The songs of these archive items (each opened at the same time), `per_item` of each,
/// those whose names hold `key` first.
fn archive_open(found: &[Value], key: &str, per_item: usize) -> Vec<WebTrack> {
    let lists: Vec<Vec<WebTrack>> = std::thread::scope(|scope| {
        let jobs: Vec<_> =
            found.iter().map(|item| scope.spawn(move || archive_meta(&s(&item["identifier"])).map(|m| archive_tracks(item, &m)).unwrap_or_default())).collect();
        jobs.into_iter().map(|j| j.join().unwrap_or_default()).collect()
    });
    let key = norm(key);
    let mut out = Vec::new();
    for mut list in lists {
        list.sort_by_key(|t| if norm(&t.title).contains(&key) { 0 } else { 1 });
        out.extend(list.into_iter().take(per_item));
    }
    out
}

// ---------------------------------------------------------------- jamendo

pub fn jamendo_track(t: &Value) -> Option<WebTrack> {
    let id = s(&t["id"]);
    let audio = s(&t["audio"]);
    if id.is_empty() || audio.is_empty() {
        return None;
    }
    let genres = &t["musicinfo"]["tags"]["genres"];
    Some(WebTrack {
        id: format!("jamendo:{id}"),
        source: "jamendo".into(),
        title: s(&t["name"]),
        artist: s(&t["artist_name"]),
        album: s(&t["album_name"]),
        duration: f(&t["duration"]),
        art: Some(s(&t["album_image"])).filter(|u| u.starts_with("http")).or_else(|| Some(s(&t["image"])).filter(|u| u.starts_with("http"))),
        stream: audio,
        downloadable: t["audiodownload_allowed"].as_bool().unwrap_or(true),
        license: Some(s(&t["license_ccurl"])).filter(|l| !l.is_empty()),
        page: Some(s(&t["shareurl"])).filter(|l| !l.is_empty()),
        genre: Some(s(genres)).filter(|g| !g.is_empty()),
        plays: t["stats"]["listened_all"].as_u64().or(t["stats"]["listened"].as_u64()),
        ..Default::default()
    })
}

fn jamendo(key: &str, params: &str) -> Result<Vec<WebTrack>, String> {
    let v = get_json(&format!(
        "https://api.jamendo.com/v3.0/tracks/?client_id={}&format=json&audioformat=mp32&include=musicinfo+stats&imagesize=300{params}",
        enc(key)
    ))?;
    if v["headers"]["status"] == "failed" {
        return Err(format!("Jamendo said: {}", s(&v["headers"]["error_message"])));
    }
    Ok(v["results"].as_array().map(|a| a.iter().filter_map(jamendo_track).collect()).unwrap_or_default())
}

pub fn jamendo_search(key: &str, query: &str, limit: usize) -> Result<Vec<WebTrack>, String> {
    jamendo(key, &format!("&limit={limit}&search={}&order=relevance", enc(query)))
}

pub fn jamendo_tags(key: &str, tags: &[String], limit: usize) -> Result<Vec<WebTrack>, String> {
    let t = tags.iter().map(|t| enc(&t.to_lowercase())).collect::<Vec<_>>().join("+");
    jamendo(key, &format!("&limit={limit}&fuzzytags={t}&order=popularity_month"))
}

// ---------------------------------------------------------------- openverse

/// Openverse's sources that are music, not sound effects or speech.
pub fn openverse_track(t: &Value) -> Option<WebTrack> {
    let id = s(&t["id"]);
    let url = s(&t["url"]);
    if id.is_empty() || !url.starts_with("http") || t["mature"] == Value::Bool(true) {
        return None;
    }
    let license = s(&t["license"]).to_lowercase();
    let license_url = Some(s(&t["license_url"])).filter(|l| !l.is_empty());
    let source = s(&t["source"]);
    let art =
        [&t["thumbnail"], &t["audio_set"]["thumbnail"], &t["audio_set"]["url"]].iter().map(|v| s(v)).find(|u| u.starts_with("http") && !u.ends_with(".mp3"));
    Some(WebTrack {
        id: format!("openverse:{id}"),
        source: "openverse".into(),
        title: s(&t["title"]),
        artist: s(&t["creator"]),
        album: Some(s(&t["audio_set"]["title"])).filter(|a| !a.is_empty()).unwrap_or_default(),
        // Openverse gives milliseconds
        duration: t["duration"].as_f64().map_or(0.0, |ms| ms / 1000.0),
        art,
        stream: url,
        // every Openverse license allows sharing copies; "nd" only forbids changing them
        downloadable: !license.is_empty(),
        license: license_url,
        page: Some(s(&t["foreign_landing_url"])).filter(|l| l.starts_with("http")),
        genre: t["genres"].as_array().and_then(|g| g.first()).map(s).filter(|g| !g.is_empty()).or(Some(source).filter(|x| !x.is_empty())),
        plays: None,
        ..Default::default()
    })
}

pub fn openverse_search(query: &str, limit: usize) -> Result<Vec<WebTrack>, String> {
    // it allows few searches without an account: once it says no, it's left alone for an
    // hour rather than asked at every letter typed
    static REST_UNTIL: std::sync::Mutex<Option<std::time::Instant>> = std::sync::Mutex::new(None);
    if REST_UNTIL.lock().unwrap_or_else(|e| e.into_inner()).is_some_and(|t| t > std::time::Instant::now()) {
        return Ok(Vec::new());
    }
    // (more than 20 at a time is refused without an account)
    let limit = limit.min(20);
    let v = get_json(&format!("https://api.openverse.org/v1/audio/?q={}&category=music&page_size={limit}&mature=false", enc(query))).inspect_err(|e| {
        if e.contains("(429)") || e.contains("(401)") {
            *REST_UNTIL.lock().unwrap_or_else(|e| e.into_inner()) = Some(std::time::Instant::now() + std::time::Duration::from_secs(3600));
        }
    })?;
    Ok(v["results"].as_array().map(|a| a.iter().filter_map(openverse_track).collect()).unwrap_or_default())
}

// ---------------------------------------------------------------- ccmixter

pub fn ccmixter_track(u: &Value) -> Option<WebTrack> {
    let id = s(&u["upload_id"]);
    let files = u["files"].as_array()?;
    let mp3 = files.iter().find(|f| {
        let info = &f["file_format_info"];
        s(&info["mime_type"]) == "audio/mpeg" || s(&info["default-ext"]) == "mp3" || s(&f["file_name"]).to_lowercase().ends_with(".mp3")
    })?;
    let url = s(&mp3["download_url"]);
    if id.is_empty() || !url.starts_with("http") {
        return None;
    }
    let artist = Some(s(&u["user_real_name"])).filter(|a| !a.is_empty()).unwrap_or_else(|| s(&u["user_name"]));
    Some(WebTrack {
        id: format!("ccmixter:{id}"),
        source: "ccmixter".into(),
        title: s(&u["upload_name"]),
        artist,
        album: String::new(),
        duration: f(&mp3["file_format_info"]["ps"]),
        art: None,
        stream: url,
        downloadable: true,
        license: Some(s(&u["license_url"])).filter(|l| !l.is_empty()),
        page: Some(s(&u["file_page_url"])).filter(|l| l.starts_with("http")),
        genre: None,
        plays: u["upload_num_playlists"].as_u64(),
        ..Default::default()
    })
}

pub fn ccmixter_search(query: &str, limit: usize) -> Result<Vec<WebTrack>, String> {
    let v = get_json(&format!("https://ccmixter.org/api/query?f=json&search={}&search_type=all&sort=rank&limit={limit}", enc(query)))?;
    Ok(v.as_array().map(|a| a.iter().filter_map(ccmixter_track).collect()).unwrap_or_default())
}

// ---------------------------------------------------------------- search & suggestions

/// Which sources a search should ask. Any not mentioned are asked (so a source added in a
/// newer Sono is on even when the interface's saved choice predates it).
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct Sources {
    #[serde(default)]
    pub tidal: bool,
    #[serde(default = "yes")]
    pub saavn: bool,
    #[serde(default = "yes")]
    pub ytm: bool,
    #[serde(default = "yes")]
    pub audius: bool,
    #[serde(default = "yes")]
    pub archive: bool,
    #[serde(default = "yes")]
    pub jamendo: bool,
    #[serde(default = "yes")]
    pub openverse: bool,
    #[serde(default = "yes")]
    pub ccmixter: bool,
}

fn yes() -> bool {
    true
}

impl Default for Sources {
    fn default() -> Sources {
        Sources::all()
    }
}

impl Sources {
    pub fn all() -> Sources {
        Sources { tidal: false, saavn: true, ytm: true, audius: true, archive: true, jamendo: true, openverse: true, ccmixter: true }
    }
}

/// What a search found, and which sources couldn't be reached (so the interface can say so
/// instead of showing an empty list as if nothing exists).
#[derive(Clone, Debug, Default, Serialize)]
pub struct Found {
    pub tracks: Vec<WebTrack>,
    pub failed: Vec<String>,
}

/// What the libraries have sent back so far during a search.
#[derive(Clone, Debug, Default)]
pub struct Partial {
    /// Every song found so far, each library's best first, taking turns.
    pub tracks: Vec<WebTrack>,
    /// Artist accounts found so far.
    pub artists: Vec<crate::search::ArtistHit>,
    /// Libraries still being asked.
    pub pending: Vec<&'static str>,
    /// Libraries that couldn't be reached.
    pub failed: Vec<String>,
}

/// What one library sent back.
type Answer = (Vec<WebTrack>, Vec<crate::search::ArtistHit>);
type LiveJob<'a> = (&'static str, Box<dyn FnOnce() -> Result<Answer, String> + Send + 'a>);

fn search_jobs<'a>(query: &'a str, sources: &Sources, keys: &'a Keys) -> Vec<LiveJob<'a>> {
    let mut jobs: Vec<LiveJob> = Vec::new();
    // who's who: real artists, their real songs and how popular they are
    // (two of them side by side: Sono's own database, which asks several more places, and
    // Deezer itself. Whichever is first shows first, and one being down goes unnoticed)
    jobs.push(("Catalog", Box::new(move || crate::catalog::search(query).map(|f| (f.tracks, f.artists)))));
    jobs.push(("Catalog", Box::new(move || crate::catalog::search_shared(query).map(|f| (f.tracks, f.artists)))));
    if sources.tidal {
        let custom = keys.tidal_url.clone();
        jobs.push(("TIDAL Lossless", Box::new(move || crate::tidal::search_songs_with(query, 15, custom.as_deref()).map(|t| (t, Vec::new())))));
    }
    if sources.saavn {
        jobs.push(("JioSaavn", Box::new(move || crate::saavn::search_songs(query, 25).map(|t| (t, Vec::new())))));
    }
    if sources.ytm {
        jobs.push((
            "YouTube Music",
            Box::new(move || {
                let mut tracks = crate::ytm::search_songs(query, 30)?;
                if tracks.len() < 5
                    && let Ok(vids) = crate::ytm::search_videos(query, 10)
                {
                    let mut seen: HashSet<String> = tracks.iter().map(|t| t.id.clone()).collect();
                    tracks.extend(vids.into_iter().filter(|t| seen.insert(t.id.clone())));
                }
                Ok((tracks, Vec::new()))
            }),
        ));
    }
    if sources.audius {
        jobs.push(("Audius", Box::new(move || audius_search(query, 40).map(|t| (t, Vec::new())))));
        // artist accounts, and if the search is an artist's name, their most-played
        // songs (quietly: a miss here isn't worth a warning when the plain search works)
        jobs.push(("Audius", Box::new(move || Ok(audius_artists(query, 20).map(|(a, t)| (t, a)).unwrap_or_default()))));
    }
    if sources.openverse {
        jobs.push(("Openverse", Box::new(move || openverse_search(query, 30).map(|t| (t, Vec::new())))));
    }
    if sources.ccmixter {
        jobs.push(("ccMixter", Box::new(move || ccmixter_search(query, 20).map(|t| (t, Vec::new())))));
    }
    if sources.archive {
        jobs.push(("Internet Archive", Box::new(move || archive_search(query, 5, 6).map(|t| (t, Vec::new())))));
    }
    if sources.jamendo
        && let Some(k) = keys.jamendo.as_deref().filter(|k| !k.trim().is_empty())
    {
        jobs.push(("Jamendo", Box::new(move || jamendo_search(k.trim(), query, 30).map(|t| (t, Vec::new())))));
    }
    jobs
}

/// Ask every chosen library at once and report after each one answers, so the fastest
/// library's songs show right away instead of waiting for the slowest. `on_update` gets
/// everything found so far; the last call has nothing pending. Returning `false` from it
/// stops listening (the libraries still being asked are left to finish on their own).
pub fn search_live(query: &str, sources: &Sources, keys: &Keys, mut on_update: impl FnMut(&Partial) -> bool) -> Partial {
    let query = query.trim().to_string();
    let mut partial = Partial::default();
    if query.is_empty() {
        on_update(&partial);
        return partial;
    }
    let keys = keys.clone();
    let names: Vec<&'static str> = search_jobs(&query, sources, &keys).iter().map(|j| j.0).collect();
    partial.pending = names.clone();
    let (tx, rx) = std::sync::mpsc::channel::<(usize, &'static str, Result<Answer, String>)>();
    // each library on its own thread, owning its copy of the search, so a slow one can be
    // left behind without holding anything up
    for (i, name) in names.iter().enumerate() {
        let (tx, q, srcs, keys, name) = (tx.clone(), query.clone(), sources.clone(), keys.clone(), *name);
        std::thread::spawn(move || {
            let job = search_jobs(&q, &srcs, &keys).into_iter().nth(i).map(|j| j.1);
            let r = match job {
                Some(job) => job(),
                None => Err("gone".into()),
            };
            let _ = tx.send((i, name, r));
        });
    }
    drop(tx);
    let mut lists: Vec<Option<Vec<WebTrack>>> = vec![None; names.len()];
    for (i, name, r) in rx {
        if let Some(p) = partial.pending.iter().position(|n| *n == name) {
            partial.pending.remove(p);
        }
        match r {
            Ok((mut tracks, artists)) => {
                // (Sono's own database passes on Deezer's order, so it isn't a second opinion)
                if (i == 0 || name == "YouTube Music")
                    && let Some(t) = tracks.first_mut()
                {
                    t.firsts = 1;
                }
                lists[i] = Some(tracks);
                partial.artists.extend(artists);
            }
            Err(_) => {
                if !partial.failed.iter().any(|f| f == name) {
                    partial.failed.push(name.to_string());
                }
            }
        }
        partial.tracks = interleave(lists.iter().flatten().cloned().collect());
        if !on_update(&partial) {
            break;
        }
    }
    // a library that failed on one request but answered on another isn't "unreachable"
    partial.failed.retain(|f| !lists.iter().zip(&names).any(|(l, n)| l.is_some() && n == f));
    partial
}

/// Search every chosen library at once and wait for all of them, best matches first.
pub fn search(query: &str, sources: &Sources, keys: &Keys) -> Found {
    let p = search_live(query, sources, keys, |_| true);
    let q = crate::search::Query { typing: false, ..crate::search::Query::new(query) };
    let tracks = crate::search::rank_tracks(&q, p.tracks, &crate::search::Taste::default()).into_iter().map(|(t, _)| t).collect();
    Found { tracks, failed: p.failed }
}

/// A named lookup to run alongside others.
type Job<'a> = (&'static str, Box<dyn FnOnce() -> Result<Vec<WebTrack>, String> + Send + 'a>);

fn run_all(jobs: Vec<Job<'_>>) -> (Vec<Vec<WebTrack>>, Vec<String>) {
    let results: Vec<(&str, Result<Vec<WebTrack>, String>)> = std::thread::scope(|scope| {
        let handles: Vec<_> = jobs.into_iter().map(|(name, job)| (name, scope.spawn(job))).collect();
        handles.into_iter().map(|(name, h)| (name, h.join().unwrap_or_else(|_| Err("crashed".into())))).collect()
    });
    let mut lists = Vec::new();
    let mut failed = Vec::new();
    for (name, r) in results {
        match r {
            Ok(l) => lists.push(l),
            Err(_) => failed.push(name.to_string()),
        }
    }
    (lists, failed)
}

/// Take one from each list in turn, dropping repeats.
pub fn interleave(lists: Vec<Vec<WebTrack>>) -> Vec<WebTrack> {
    let mut iters: Vec<_> = lists.into_iter().map(|l| l.into_iter()).collect();
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    loop {
        let mut any = false;
        for it in &mut iters {
            if let Some(t) = it.next() {
                any = true;
                if seen.insert(t.id.clone()) && seen.insert(format!("{}\u{1}{}\u{1}{}", norm(&t.title), norm(&t.artist), t.preview)) {
                    out.push(t);
                }
            }
        }
        if !any {
            return out;
        }
    }
}

/// Best first. When the search is an artist's name, that artist's songs come first, most
/// played on top. After them, songs whose title and artist hold the most search words.
/// Stable, so each source's own order breaks ties.
pub fn rank(tracks: &mut [WebTrack], query: &str) {
    let q = norm(query);
    let words: Vec<&str> = q.split(' ').filter(|w| !w.is_empty()).collect();
    if words.is_empty() {
        return;
    }
    tracks.sort_by_cached_key(|t| {
        let artist = norm(&t.artist);
        if artist == q {
            return (0, std::cmp::Reverse(t.plays.unwrap_or(0)));
        }
        let hay = format!("{} {artist}", norm(&t.title));
        let hay: HashSet<&str> = hay.split(' ').collect();
        let hit = words.iter().filter(|w| hay.contains(*w)).count() as u64;
        (1, std::cmp::Reverse(hit * 100 / words.len() as u64))
    });
}

/// Songs picked for someone's taste: a few words like "lofi, jazz, Bonobo".
/// A genre's songs come from playlists about it and each source's genre lists, never from
/// searching for the word (see `genres`). With no taste, this week's most played.
/// `besides`: the artists somebody plays most, when other music should go in between.
pub fn suggest(taste: &[String], keys: &Keys, besides: Option<&[String]>) -> Found {
    let taste: Vec<String> = taste.iter().map(|t| t.trim().to_string()).filter(|t| !t.is_empty()).take(8).collect();
    let mut jobs: Vec<Job> = Vec::new();
    if taste.is_empty() {
        jobs.push(("JioSaavn", Box::new(crate::saavn::trending_songs)));
        jobs.push(("YouTube Music", Box::new(crate::ytm::home_songs)));
        jobs.push(("Audius", Box::new(|| audius_trending(None))));
    }
    for word in &taste {
        jobs.push(("Catalog", Box::new(move || match crate::genres::songs(word, 24) {
            Ok(found) if found.len() >= 5 => Ok(found),
            // uploads tagged with the genre by who made them (mostly unknown), or a plain search
            found => match audius_genre(word) {
                Some(g) => audius_trending(Some(g)),
                None => crate::saavn::search_songs(&format!("{word} hits"), 20).or_else(|_| crate::ytm::search_songs(&format!("{word} hits"), 20)),
            }
            .or(found),
        })));
    }
    if let Some(k) = keys.jamendo.as_deref().map(str::trim).filter(|k| !k.is_empty()) {
        let tags = taste.clone();
        if tags.is_empty() {
            jobs.push(("Jamendo", Box::new(move || jamendo(k, "&limit=30&order=popularity_week"))));
        } else {
            jobs.push(("Jamendo", Box::new(move || jamendo_tags(k, &tags, 6))));
        }
    }
    let extra = match besides {
        Some(artists) if !taste.is_empty() => std::thread::scope(|sc| {
            let e = sc.spawn(|| crate::genres::besides(artists, 20));
            let lists = run_all(jobs);
            (lists, e.join().unwrap_or_default())
        }),
        _ => (run_all(jobs), Vec::new()),
    };
    let ((lists, mut failed), extra) = extra;
    failed.sort();
    failed.dedup();
    let tracks = crate::search::one_copy_each(interleave(lists));
    Found { tracks: crate::genres::work_in(tracks, extra), failed }
}

// ---------------------------------------------------------------- matching

/// Lowercase words, without "(feat. …)", "[Official Video]", "- Remastered 2011" and the like.
pub fn norm(s: &str) -> String {
    let mut t = s.to_lowercase();
    // drop bracketed extras
    for (open, close) in [('(', ')'), ('[', ']'), ('{', '}')] {
        while let (Some(a), Some(b)) = (t.find(open), t.find(close)) {
            if b <= a {
                break;
            }
            t.replace_range(a..=b, " ");
        }
    }
    for cut in [" - remaster", " - live", " - radio edit", " - single version", " feat. ", " ft. ", " featuring "] {
        if let Some(i) = t.find(cut) {
            t.truncate(i);
        }
    }
    let t: String = t.chars().map(|c| if c.is_alphanumeric() { c } else { ' ' }).collect();
    t.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// How sure a free copy has to be to stand in for a song asked for: the same title, the
/// same artist's own upload (not a re-upload by someone else), the same version.
pub const FREE_SURE: f64 = 0.8;

/// The free copy that best matches the song asked for, if any is sure enough, with how
/// sure. Prefers ones that can be downloaded when two match equally well.
pub fn best_match(want: &Wanted, found: &[WebTrack]) -> Option<(WebTrack, f64)> {
    let mut best: Option<(f64, &WebTrack)> = None;
    for t in found.iter().filter(|t| !t.preview && !t.stream.is_empty()) {
        let sc = crate::catalog::confidence(want, t) + if t.downloadable { 0.001 } else { 0.0 };
        if best.is_none_or(|(b, _)| sc > b) {
            best = Some((sc, t));
        }
    }
    best.filter(|(sc, _)| *sc >= FREE_SURE).map(|(sc, t)| (t.clone(), sc.min(1.0)))
}

/// Look one song up on the free libraries: a full copy to play, or none. Asks each library
/// in turn (the quick ones first) and stops at the first sure match. When no library has
/// the studio song, a live recording of it (a concert on the Internet Archive, a live
/// session upload) will do: it comes back named "(Live)".
pub fn find_free(want: &Wanted, keys: &Keys) -> Option<(WebTrack, f64)> {
    if crate::sources::plain_query(want).is_empty() {
        return None;
    }
    let mut seen: Vec<WebTrack> = Vec::new();
    for source in crate::sources::free_sources(keys) {
        let found = source.find(want).unwrap_or_default();
        if let Some(hit) = best_match(want, &found) {
            return Some(hit);
        }
        seen.extend(found);
    }
    live_match(want, &seen)
}

/// A live recording of the song asked for, when it was asked for as the studio song: the
/// same title and artist, plus "live", any length (concerts run long).
pub fn live_match(want: &Wanted, found: &[WebTrack]) -> Option<(WebTrack, f64)> {
    let mut tags = crate::catalog::version_tags(&want.title);
    if tags.contains(&"live") {
        return None; // asked for a live take: the strict search already looked for one
    }
    tags.push("live");
    tags.sort_unstable();
    let as_live = Wanted { title: format!("{} (Live)", want.title), duration: 0.0, isrc: None, ..want.clone() };
    let live: Vec<WebTrack> = found
        .iter()
        .filter(|t| {
            let mut got = crate::catalog::version_tags(&t.title);
            got.sort_unstable();
            got == tags
        })
        .cloned()
        .collect();
    best_match(&as_live, &live)
}

// ---------------------------------------------------------------- playlist import

/// A song named in someone else's playlist: title, artists, and when known its album,
/// length and ISRC.
pub type Wanted = crate::catalog::Want;

/// A playlist read from a link or from pasted text, before its songs are looked up.
#[derive(Clone, Debug, Serialize, Default)]
pub struct Imported {
    pub name: String,
    pub picture: Option<String>,
    pub songs: Vec<Wanted>,
    /// Something to tell about how the list was read (like Spotify only sharing the first
    /// 100 songs of a link).
    pub note: Option<String>,
}

/// Read a playlist from a Spotify or YouTube (Music) link, or from text: one song per line
/// ("Artist - Title"), or a CSV export with "Track Name" and "Artist" columns.
pub fn read_playlist(input: &str) -> Result<Imported, String> {
    let input = input.trim();
    if input.is_empty() {
        return Err("paste a playlist link or a list of songs".into());
    }
    let one_line = !input.contains('\n');
    if one_line && (input.contains("spotify.com/") || input.starts_with("spotify:")) {
        return spotify(input);
    }
    if one_line && (input.contains("youtube.com/") || input.contains("youtu.be/")) {
        return youtube(input);
    }
    if one_line && input.starts_with("http") {
        return Err("Sono can read Spotify and YouTube / YouTube Music playlist links, or a pasted list of songs".into());
    }
    let songs = parse_text_list(input);
    if songs.is_empty() {
        return Err("couldn't find any songs in that text".into());
    }
    Ok(Imported { name: "Imported playlist".into(), picture: None, songs, note: None })
}

/// "Artist - Title" per line, or a CSV with a header row.
pub fn parse_text_list(text: &str) -> Vec<Wanted> {
    let lines: Vec<&str> = text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')).collect();
    let Some(first) = lines.first() else {
        return Vec::new();
    };
    let header = csv_row(first);
    let col = |names: &[&str]| header.iter().position(|h| names.iter().any(|n| h.trim().eq_ignore_ascii_case(n)));
    if let Some(ti) = col(&["Track Name", "Title", "Song", "Name", "Track"]) {
        let ai = col(&["Artist Name(s)", "Artist Name", "Artist", "Artists", "Album Artist Name(s)"]);
        let di = col(&["Duration (ms)", "Track Duration (ms)"]);
        let li = col(&["Album Name", "Album"]);
        let ii = col(&["ISRC", "Track ISRC"]);
        return lines[1..]
            .iter()
            .map(|l| csv_row(l))
            .filter_map(|r| {
                let title = r.get(ti)?.trim().to_string();
                // Exportify separates artists with commas: keep them all (the matcher knows
                // "Tyler, The Creator" is one name)
                let artist = ai.and_then(|i| r.get(i)).map(|a| a.replace(';', ",").trim().to_string()).unwrap_or_default();
                let album = li.and_then(|i| r.get(i)).map(|a| a.trim().to_string()).unwrap_or_default();
                let isrc = ii.and_then(|i| r.get(i)).map(|a| a.trim().to_string()).filter(|a| !a.is_empty());
                let duration = di.and_then(|i| r.get(i)).and_then(|d| d.trim().parse::<f64>().ok()).map_or(0.0, |ms| ms / 1000.0);
                (!title.is_empty()).then_some(Wanted { title, artist, duration, album, isrc })
            })
            .collect();
    }
    lines.iter().filter(|l| !l.starts_with("http")).map(|l| split_artist_title(l, "")).filter(|w| !w.title.is_empty()).collect()
}

fn csv_row(line: &str) -> Vec<String> {
    let mut out = vec![String::new()];
    let mut quoted = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => {
                chars.next();
                out.last_mut().unwrap().push('"');
            }
            '"' => quoted = !quoted,
            ',' | '\t' if !quoted => out.push(String::new()),
            _ => out.last_mut().unwrap().push(c),
        }
    }
    out
}

/// "Artist - Title" (or "Title by Artist") into its parts. Video-style extras like
/// "(Official Video)" are dropped. `fallback_artist` is used when the text names none.
pub fn split_artist_title(text: &str, fallback_artist: &str) -> Wanted {
    let clean = strip_video_words(text);
    for sep in [" - ", " – ", " — ", " | "] {
        if let Some((a, t)) = clean.split_once(sep)
            && !a.trim().is_empty()
            && !t.trim().is_empty()
        {
            return Wanted { title: t.trim().to_string(), artist: a.trim().to_string(), duration: 0.0, ..Default::default() };
        }
    }
    // (with an artist given, "Stand by Me" is a title)
    if fallback_artist.trim().is_empty()
        && let Some((t, a)) = clean.rsplit_once(" by ")
        && !t.trim().is_empty()
        && !a.trim().is_empty()
    {
        return Wanted { title: t.trim().to_string(), artist: a.trim().to_string(), duration: 0.0, ..Default::default() };
    }
    Wanted { title: clean.trim().to_string(), artist: fallback_artist.trim().to_string(), duration: 0.0, ..Default::default() }
}

pub(crate) fn strip_video_words(text: &str) -> String {
    let mut t = text.to_string();
    for (open, close) in [('(', ')'), ('[', ']')] {
        let mut from = 0;
        while let Some(a) = t[from..].find(open).map(|i| i + from) {
            let Some(b) = t[a..].find(close).map(|i| i + a) else {
                break;
            };
            let inside = t[a + 1..b].to_lowercase();
            let junk = ["official", "video", "audio", "lyric", "visualizer", "hd", "hq", "4k", "remaster", "mv", "m/v"].iter().any(|w| inside.contains(w));
            if junk {
                t.replace_range(a..=b, "");
            } else {
                from = b + 1;
            }
        }
    }
    t.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A title without what video uploads put around it: "yung kai - blue" by yung kai is "blue",
/// "Win You Over | Official Lyric Video" is "Win You Over".
pub fn tidy_title(title: &str, artist: &str) -> String {
    let clean = strip_video_words(title);
    let who = crate::search::squash(&crate::catalog::primary_artist(artist));
    let extra = |part: &str| {
        let p = crate::search::squash(part);
        let words = part.to_lowercase();
        let mut words = words.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).peekable();
        const VIDEO: [&str; 17] = ["official", "music", "lyric", "lyrics", "video", "audio", "visualizer", "visualiser", "hd", "hq", "4k", "with", "mv", "album", "single", "version", "full"];
        (!who.is_empty() && p == who) || (words.peek().is_some() && words.all(|w| VIDEO.contains(&w)))
    };
    let mut rest = clean.as_str();
    loop {
        let before = rest;
        for sep in [" - ", " – ", " — ", " | "] {
            if let Some((a, b)) = rest.split_once(sep)
                && !b.trim().is_empty()
                && !who.is_empty()
                && crate::search::squash(a) == who
            {
                rest = b;
            }
            if let Some((a, b)) = rest.rsplit_once(sep)
                && !a.trim().is_empty()
                && extra(b)
            {
                rest = a;
            }
        }
        if rest == before {
            break;
        }
    }
    let t = rest.trim();
    if t.is_empty() { title.trim().to_string() } else { t.to_string() }
}

/// The id in a Spotify link: (kind, id), like ("playlist", "37i9dQZF1DX…").
pub fn spotify_id(link: &str) -> Option<(String, String)> {
    let link = link.trim();
    if let Some(rest) = link.strip_prefix("spotify:") {
        let (kind, id) = rest.split_once(':')?;
        return Some((kind.to_string(), id.to_string()));
    }
    let after = link.split("spotify.com/").nth(1)?;
    let mut parts = after.split(['/', '?', '#']).filter(|p| !p.is_empty() && !p.starts_with("intl-") && *p != "embed");
    let kind = parts.next()?.to_string();
    let id = parts.next()?.to_string();
    matches!(kind.as_str(), "playlist" | "album" | "track").then_some((kind, id))
}

fn spotify(link: &str) -> Result<Imported, String> {
    let (kind, id) = spotify_id(link).ok_or("that doesn't look like a Spotify playlist or album link")?;
    let page = get(&format!("https://open.spotify.com/embed/{kind}/{}", enc(&id)), &["Accept-Language: en"]).ok().map(|p| String::from_utf8_lossy(&p).into_owned());
    let mut embed = page.as_deref().and_then(parse_spotify_embed);
    // the embed page stops at 100 songs: read the rest the way Spotify's own player does
    if kind == "playlist"
        && let Some(e) = embed.as_mut()
        && e.songs.len() >= SPOTIFY_EMBED_MAX
        && let Some(token) = page.as_deref().and_then(spotify_embed_token)
        && let Ok(all) = spotify_full_playlist(&id, &token)
        && all.len() > e.songs.len()
    {
        e.songs = all;
        return Ok(embed.unwrap());
    }
    // the embed page stops at 100 songs: ask the shared index for the whole list
    if embed.as_ref().is_none_or(|e| e.songs.len() >= SPOTIFY_EMBED_MAX)
        && let Some((name, picture, songs)) = crate::catalog::spotify_list(&kind, &id)
    {
        let fallback = embed.as_ref().map(|e| e.name.clone()).unwrap_or_else(|| "Spotify playlist".into());
        return Ok(Imported { name: if name.is_empty() { fallback } else { name }, picture: picture.or(embed.and_then(|e| e.picture)), songs, note: None });
    }
    let mut imported = embed.ok_or_else(|| "Spotify didn't share that playlist. Is it public?".to_string())?;
    if imported.songs.len() >= SPOTIFY_EMBED_MAX {
        imported.note = Some(spotify_cut_note());
    }
    Ok(imported)
}

// Reading a whole Spotify playlist. Spotify's embed page lists only 100 songs, but it
// carries the short-lived anonymous pass its own player uses; with it, the player's
// "fetchPlaylist" query lists every song, 100 at a time. This is what Riff and other
// free players do. It reads names only, never audio. It isn't a public API: if Spotify
// changes it, this fails quietly and the import keeps the first 100 songs.
const SPOTIFY_PATHFINDER: &str = "https://api-partner.spotify.com/pathfinder/v1/query";
/// Which saved query to run (Spotify's own player sends this same id).
const SPOTIFY_FETCH_PLAYLIST: &str = "8964e8eafb21aa992a7d951d256d83285c04be2105d209262901de70cb97584a";
const BROWSER_UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/120.0.0.0 Safari/537.36";

/// The anonymous pass in an embed page.
pub fn spotify_embed_token(html: &str) -> Option<String> {
    let start = html.find("id=\"__NEXT_DATA__\"")?;
    let json_start = start + html[start..].find('>')? + 1;
    let json_end = json_start + html[json_start..].find("</script>")?;
    let v: Value = serde_json::from_str(&html[json_start..json_end]).ok()?;
    let t = s(&v["props"]["pageProps"]["state"]["settings"]["session"]["accessToken"]);
    let t = if t.is_empty() { find_key(&v, "accessToken").map(s).unwrap_or_default() } else { t };
    (!t.is_empty()).then_some(t)
}

/// One page of the player's playlist query: its songs, and how many the playlist has.
pub fn parse_pathfinder_page(v: &Value) -> Option<(Vec<Wanted>, usize)> {
    let content = &v["data"]["playlistV2"]["content"];
    let items = content["items"].as_array()?;
    let total = content["totalCount"].as_u64().map_or(items.len(), |t| t as usize);
    let songs = items
        .iter()
        .filter_map(|it| {
            let t = if it["itemV2"]["data"].is_object() { &it["itemV2"]["data"] } else { &it["item"]["data"] };
            let title = s(&t["name"]);
            if title.is_empty() {
                return None;
            }
            // the song's own artists; the album's when the song doesn't say
            let names = |list: &Value| -> Vec<String> { list.as_array().map(|a| a.iter().map(|x| s(&x["profile"]["name"])).filter(|n| !n.is_empty()).collect()).unwrap_or_default() };
            let mut artists = names(&t["artists"]["items"]);
            if artists.is_empty() {
                artists = names(&t["albumOfTrack"]["artists"]["items"]);
            }
            let ms = [&t["trackDuration"]["totalMilliseconds"], &t["duration"]["totalMilliseconds"]].iter().map(|x| f(x)).find(|x| *x > 0.0).unwrap_or(0.0);
            Some(Wanted { title, artist: artists.join(", "), album: s(&t["albumOfTrack"]["name"]), duration: ms / 1000.0, isrc: None })
        })
        .collect();
    Some((songs, total))
}

fn spotify_full_playlist(id: &str, token: &str) -> Result<Vec<Wanted>, String> {
    let auth = format!("Authorization: Bearer {token}");
    let page = |offset: usize| -> Result<(Vec<Wanted>, usize), String> {
        let body = serde_json::json!({
            "variables": { "uri": format!("spotify:playlist:{id}"), "offset": offset, "limit": 100, "enableWatchFeedEntrypoint": true },
            "operationName": "fetchPlaylist",
            "extensions": { "persistedQuery": { "version": 1, "sha256Hash": SPOTIFY_FETCH_PLAYLIST } }
        });
        let answer = crate::net::post_json_with(
            SPOTIFY_PATHFINDER,
            body.to_string().as_bytes(),
            &[&auth, "Referer: https://open.spotify.com/", "Accept-Language: en"],
            BROWSER_UA,
            std::time::Duration::from_secs(15),
        )?;
        let v: Value = serde_json::from_slice(&answer).map_err(|_| "Spotify answered with something unexpected".to_string())?;
        parse_pathfinder_page(&v).ok_or_else(|| "Spotify didn't list the songs".to_string())
    };
    let (mut songs, total) = page(0)?;
    let mut guard = 0;
    while songs.len() < total && guard < 100 {
        guard += 1;
        let (more, _) = page(songs.len())?;
        if more.is_empty() {
            break;
        }
        songs.extend(more);
    }
    Ok(songs)
}

/// The most songs Spotify's embed page lists.
pub const SPOTIFY_EMBED_MAX: usize = 100;

/// What to say when only the first 100 songs of a Spotify link could be read.
pub fn spotify_cut_note() -> String {
    "Spotify only let Sono read the first 100 songs this time. To bring in all of them, export the playlist as a CSV at exportify.net and paste the file's contents here.".into()
}

/// Spotify's embed player page carries the track list as JSON.
pub fn parse_spotify_embed(html: &str) -> Option<Imported> {
    let start = html.find("id=\"__NEXT_DATA__\"")?;
    let json_start = start + html[start..].find('>')? + 1;
    let json_end = json_start + html[json_start..].find("</script>")?;
    let v: Value = serde_json::from_str(&html[json_start..json_end]).ok()?;
    let entity = find_key(&v, "trackList").map(|_| ()).and_then(|_| find_parent_of(&v, "trackList"))?;
    let list = entity["trackList"].as_array()?;
    let songs: Vec<Wanted> = list
        .iter()
        .map(|t| Wanted {
            title: s(&t["title"]),
            artist: s(&t["subtitle"]).replace('\u{a0}', " ").trim().to_string(),
            duration: f(&t["duration"]) / 1000.0,
            ..Default::default()
        })
        .filter(|w| !w.title.is_empty())
        .collect();
    if songs.is_empty() {
        return None;
    }
    let name = Some(s(&entity["name"]))
        .filter(|n| !n.is_empty())
        .or_else(|| Some(s(&entity["title"])).filter(|n| !n.is_empty()))
        .unwrap_or_else(|| "Spotify playlist".into());
    let picture = entity["coverArt"]["sources"].as_array().and_then(|a| a.iter().map(|x| s(&x["url"])).find(|u| u.starts_with("http")));
    Some(Imported { name, picture, songs, note: None })
}

fn find_key<'a>(v: &'a Value, key: &str) -> Option<&'a Value> {
    match v {
        Value::Object(m) => m.get(key).or_else(|| m.values().find_map(|x| find_key(x, key))),
        Value::Array(a) => a.iter().find_map(|x| find_key(x, key)),
        _ => None,
    }
}

fn find_parent_of<'a>(v: &'a Value, key: &str) -> Option<&'a Value> {
    match v {
        Value::Object(m) if m.contains_key(key) => Some(v),
        Value::Object(m) => m.values().find_map(|x| find_parent_of(x, key)),
        Value::Array(a) => a.iter().find_map(|x| find_parent_of(x, key)),
        _ => None,
    }
}

/// The `list=` id in a YouTube or YouTube Music link.
pub fn youtube_list_id(link: &str) -> Option<String> {
    let q = link.split_once("list=")?.1;
    let id: String = q.chars().take_while(|c| c.is_alphanumeric() || *c == '-' || *c == '_').collect();
    // "VL" + id is how YouTube Music's browse pages spell a playlist
    let id = id.strip_prefix("VL").map(str::to_string).unwrap_or(id);
    (!id.is_empty()).then_some(id)
}

fn youtube(link: &str) -> Result<Imported, String> {
    let id = youtube_list_id(link).ok_or("that YouTube link isn't a playlist (it needs a list=… part)")?;
    if let Ok((name, picture, songs)) = crate::ytm::playlist_names(&id)
        && !songs.is_empty()
    {
        return Ok(Imported { name, picture, songs, note: None });
    }
    let page = get(
        &format!("https://www.youtube.com/playlist?list={}&hl=en", enc(&id)),
        // skip the cookie consent page shown in some countries
        &["Accept-Language: en-US,en;q=0.9", "Cookie: SOCS=CAI; CONSENT=YES+1"],
    )?;
    parse_youtube_playlist(&String::from_utf8_lossy(&page)).ok_or_else(|| "YouTube didn't share that playlist. Is it public (or unlisted)?".to_string())
}

/// YouTube's playlist page carries its first ~100 videos as JSON (`ytInitialData`).
pub fn parse_youtube_playlist(html: &str) -> Option<Imported> {
    let at = html.find("ytInitialData")?;
    let start = at + html[at..].find('{')?;
    let v = json_prefix(&html[start..])?;
    let mut songs = Vec::new();
    collect_youtube(&v, &mut songs);
    if songs.is_empty() {
        return None;
    }
    let name = find_key(&v, "playlistMetadataRenderer").map(|m| s(&m["title"])).filter(|n| !n.is_empty()).unwrap_or_else(|| "YouTube playlist".into());
    let picture = find_key(&v, "playlistVideoRenderer")
        .and_then(|r| r["thumbnail"]["thumbnails"].as_array())
        .and_then(|a| a.last())
        .map(|t| s(&t["url"]))
        .filter(|u| u.starts_with("http"));
    Some(Imported { name, picture, songs, note: None })
}

fn collect_youtube(v: &Value, out: &mut Vec<Wanted>) {
    match v {
        Value::Object(m) => {
            if let Some(r) = m.get("playlistVideoRenderer") {
                let title = runs(&r["title"]);
                let channel = runs(&r["shortBylineText"]);
                // "Artist - Topic" channels are YouTube Music's auto-made artist channels
                let channel = channel.strip_suffix(" - Topic").unwrap_or(&channel).to_string();
                let channel = channel.strip_suffix("VEVO").unwrap_or(&channel).trim().to_string();
                if !title.is_empty() && title != "[Deleted video]" && title != "[Private video]" {
                    let mut w = split_artist_title(&title, &channel);
                    w.duration = s(&r["lengthSeconds"]).parse().unwrap_or(0.0);
                    out.push(w);
                }
                return;
            }
            for x in m.values() {
                collect_youtube(x, out);
            }
        }
        Value::Array(a) => a.iter().for_each(|x| collect_youtube(x, out)),
        _ => {}
    }
}

fn runs(v: &Value) -> String {
    if let Some(t) = v["simpleText"].as_str() {
        return t.to_string();
    }
    v["runs"].as_array().map(|r| r.iter().map(|x| s(&x["text"])).collect::<String>()).unwrap_or_default()
}

/// Parse the JSON object at the start of `text`, ignoring whatever follows it.
fn json_prefix(text: &str) -> Option<Value> {
    let mut de = serde_json::Deserializer::from_str(text).into_iter::<Value>();
    de.next()?.ok()
}

// ---------------------------------------------------------------- saving

/// A file name that's safe on every system: "Artist - Title.mp3".
pub fn file_name_for(t: &WebTrack) -> String {
    let base = if t.artist.trim().is_empty() { t.title.clone() } else { format!("{} - {}", t.artist.trim(), t.title.trim()) };
    let clean: String = base.chars().map(|c| if "/\\:*?\"<>|".contains(c) || c.is_control() { '_' } else { c }).collect();
    let clean = clean.trim().trim_matches('.').to_string();
    let clean: String = clean.chars().take(150).collect();
    // Apple's previews, JioSaavn, and YouTube Music streams are AAC in an MP4 box; everything else is MP3
    let ext = if t.source == "tidal" || t.stream.split('?').next().is_some_and(|u| u.ends_with(".flac")) {
        "flac"
    } else if t.source == "itunes" || t.source == "ytm" || t.source == "saavn" || t.stream.split('?').next().is_some_and(|u| u.ends_with(".m4a") || u.ends_with(".mp4")) {
        "m4a"
    } else {
        "mp3"
    };
    format!("{}.{ext}", if clean.is_empty() { "song" } else { &clean })
}

/// Write title, artist, album (and the cover, when given) into a downloaded file, so it
/// shows up properly in any music player. Best effort.
pub fn tag_file(path: &Path, t: &WebTrack, cover_jpeg: Option<Vec<u8>>) {
    use lofty::config::WriteOptions;
    use lofty::file::TaggedFileExt;
    use lofty::picture::{MimeType, Picture, PictureType};
    use lofty::probe::Probe;
    use lofty::tag::{Accessor, Tag, TagExt};
    // what kind of file it is comes from what's inside, not its name: a download is still
    // called "….part" at this point, and going by the name left every one of them untagged
    let Ok(mut on_disk) = std::fs::File::options().read(true).write(true).open(path) else {
        return;
    };
    let Some(mut file) = Probe::new(std::io::BufReader::new(&mut on_disk)).guess_file_type().ok().and_then(|p| p.read().ok()) else {
        return;
    };
    let kind = file.primary_tag_type();
    if file.primary_tag().is_none() {
        file.insert_tag(Tag::new(kind));
    }
    let Some(tag) = file.primary_tag_mut() else {
        return;
    };
    if tag.title().is_none_or(|x| x.trim().is_empty()) {
        tag.set_title(t.title.clone());
    }
    if tag.artist().is_none_or(|x| x.trim().is_empty()) && !t.artist.is_empty() {
        tag.set_artist(t.artist.clone());
    }
    if tag.album().is_none_or(|x| x.trim().is_empty()) {
        tag.set_album(if t.album.is_empty() { t.title.clone() } else { t.album.clone() });
    }
    if let Some(jpg) = cover_jpeg
        && tag.pictures().is_empty()
    {
        let mime = if jpg.starts_with(&[0x89, b'P']) { MimeType::Png } else { MimeType::Jpeg };
        tag.push_picture(Picture::unchecked(jpg).pic_type(PictureType::CoverFront).mime_type(mime).build());
    }
    let _ = std::io::Seek::rewind(&mut on_disk);
    let _ = tag.save_to(&mut on_disk, WriteOptions::default());
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn wt(title: &str, artist: &str, dl: bool) -> WebTrack {
        WebTrack { id: format!("x:{title}{artist}"), title: title.into(), artist: artist.into(), downloadable: dl, ..Default::default() }
    }

    #[test]
    fn titles_lose_what_videos_put_around_them() {
        for (title, artist, want) in [
            ("yung kai - blue", "yung kai", "blue"),
            ("What I've Done - Linkin Park", "Linkin Park", "What I've Done"),
            ("WIN YOU OVER | Official Lyric Video", "Olie Beckett", "WIN YOU OVER"),
            ("Boulevard of Broken Dreams - Single Album Version", "Green Day", "Boulevard of Broken Dreams"),
            ("Creed - One Last Breath (Official Video) - Lyrics", "Creed", "One Last Breath"),
            ("Behind Blue Eyes - Lyrics", "Limp Bizkit", "Behind Blue Eyes"),
            // nothing to lose
            ("Nights - Live at Coachella", "Frank Ocean", "Nights - Live at Coachella"),
            ("Weezer", "Weezer", "Weezer"),
            ("Video", "India Arie", "Video"),
            ("Redbone - Remix", "Childish Gambino", "Redbone - Remix"),
        ] {
            assert_eq!(tidy_title(title, artist), want);
        }
    }

    #[test]
    fn encodes_urls() {
        assert_eq!(enc("lo fi & chill/2"), "lo%20fi%20%26%20chill%2F2");
        assert_eq!(enc("ünï"), "%C3%BCn%C3%AF");
    }

    #[test]
    fn reads_clock_times() {
        assert_eq!(clock_secs("245.5"), 245.5);
        assert_eq!(clock_secs("4:05"), 245.0);
        assert_eq!(clock_secs("1:02:03"), 3723.0);
        assert_eq!(clock_secs("nope"), 0.0);
    }

    #[test]
    fn reads_audius_tracks() {
        let v = json!({"data": [
            {"id": "D7KyD", "title": "Night Drive", "user": {"name": "Kito"}, "duration": 201,
             "artwork": {"150x150": "https://a/150.jpg", "480x480": "https://a/480.jpg"}, "genre": "Lo-Fi",
             "is_streamable": true, "downloadable": true, "permalink": "/kito/night-drive"},
            {"id": "gone", "title": "Locked", "user": {"name": "x"}, "is_streamable": false},
            {"id": "paid", "title": "Paid", "user": {"name": "x"}, "stream_conditions": {"usdc_purchase": {}}}
        ]});
        let l = audius_list(&v, "https://api.audius.co/v1");
        assert_eq!(l.len(), 1);
        let t = &l[0];
        assert_eq!(t.id, "audius:D7KyD");
        assert_eq!(t.artist, "Kito");
        assert_eq!(t.art.as_deref(), Some("https://a/480.jpg"));
        assert!(t.downloadable);
        assert!(t.stream.ends_with("/tracks/D7KyD/stream?app_name=sono"));
        assert_eq!(t.page.as_deref(), Some("https://audius.co/kito/night-drive"));
    }

    #[test]
    fn reads_archive_items() {
        let item = json!({"identifier": "gd1977-05-08", "title": "Live at Barton Hall", "creator": "Grateful Dead"});
        let meta = json!({"metadata": {"title": "Live at Barton Hall", "creator": "Grateful Dead", "licenseurl": "https://creativecommons.org/licenses/by-nc-sa/3.0/"},
        "files": [
            {"name": "d1t02.mp3", "format": "VBR MP3", "title": "Scarlet Begonias", "track": "2", "length": "9:28"},
            {"name": "d1t01.mp3", "format": "VBR MP3", "title": "Minglewood Blues", "track": "1/20", "length": "312.4"},
            {"name": "d1t01_64kb.mp3", "format": "64Kbps MP3", "title": "Minglewood Blues"},
            {"name": "d1t01.flac", "format": "Flac", "title": "Minglewood Blues"},
            {"name": "sub dir/extra take.mp3", "format": "VBR MP3"}
        ]});
        let l = archive_tracks(&item, &meta);
        let titles: Vec<&str> = l.iter().map(|t| t.title.as_str()).collect();
        assert_eq!(titles, ["Minglewood Blues", "Scarlet Begonias", "extra take"]);
        assert_eq!(l[0].duration, 312.4);
        assert_eq!(l[1].duration, 568.0);
        assert_eq!(l[0].artist, "Grateful Dead");
        assert!(l[0].downloadable);
        assert_eq!(l[2].stream, "https://archive.org/download/gd1977-05-08/sub%20dir/extra%20take.mp3");
        assert!(l[0].license.as_deref().unwrap().contains("creativecommons"));
    }

    #[test]
    fn reads_jamendo_tracks() {
        let t = jamendo_track(&json!({"id": "1532771", "name": "Wanderer", "artist_name": "Ketsa", "album_name": "Sounds",
            "duration": 180, "audio": "https://prod-1.storage.jamendo.com/?trackid=1532771&format=mp32",
            "album_image": "https://usercontent.jamendo.com/a.jpg", "audiodownload_allowed": false,
            "license_ccurl": "http://creativecommons.org/licenses/by-nc-nd/3.0/", "shareurl": "https://www.jamendo.com/track/1532771",
            "musicinfo": {"tags": {"genres": ["electronic", "chillout"]}}}))
        .unwrap();
        assert_eq!(t.id, "jamendo:1532771");
        assert!(!t.downloadable);
        assert_eq!(t.genre.as_deref(), Some("electronic"));
    }

    #[test]
    fn the_artist_searched_for_comes_first_most_played_on_top() {
        let mut t = vec![
            WebTrack { plays: Some(10), ..wt("Kito Dreams", "Someone", false) },
            WebTrack { plays: Some(50), ..wt("Small One", "Kito", false) },
            wt("Random", "Nobody", false),
            WebTrack { plays: Some(900), ..wt("Big Hit", "KITO", false) },
        ];
        rank(&mut t, "kito");
        let titles: Vec<&str> = t.iter().map(|x| x.title.as_str()).collect();
        assert_eq!(titles, ["Big Hit", "Small One", "Kito Dreams", "Random"]);
    }

    #[test]
    fn reads_audius_artist_profiles() {
        let u = serde_json::json!({"id": "D8x", "name": "Kito", "follower_count": 4200, "track_count": 12,
            "profile_picture": {"150x150": "https://p/150.jpg", "480x480": "https://p/480.jpg"}});
        let a = audius_profile(&u).unwrap();
        assert_eq!((a.name.as_str(), a.followers, a.id.as_deref(), a.art.as_deref()), ("Kito", Some(4200), Some("audius:D8x"), Some("https://p/480.jpg")));
        assert!(audius_profile(&serde_json::json!({"id": "x", "name": "Listener", "track_count": 0})).is_none(), "listeners aren't artists");
    }

    #[test]
    fn picks_the_real_artist_account() {
        let users = vec![
            json!({"id": "fan", "name": "Kito Fans", "handle": "kitofans", "follower_count": 9999}),
            json!({"id": "copy", "name": "Kito", "handle": "kito_2", "follower_count": 12}),
            json!({"id": "real", "name": "Kito", "handle": "kito", "follower_count": 40000}),
        ];
        assert_eq!(pick_artist("kito", &users).map(|u| s(&u["id"])).as_deref(), Some("real"));
        assert!(pick_artist("lofi beats", &users).is_none());
    }

    #[test]
    fn reads_openverse_results() {
        let t = openverse_track(&json!({"id": "abc-123", "title": "Morning", "creator": "Lena", "url": "https://cdn.example/a.mp3",
            "duration": 183000, "thumbnail": "https://api.openverse.org/v1/audio/abc/thumb/", "license": "by-nc",
            "license_url": "https://creativecommons.org/licenses/by-nc/4.0/", "foreign_landing_url": "https://www.jamendo.com/track/1",
            "source": "jamendo", "genres": ["pop"], "audio_set": {"title": "Days"}}))
        .unwrap();
        assert_eq!(t.id, "openverse:abc-123");
        assert_eq!(t.duration, 183.0);
        assert_eq!(t.album, "Days");
        assert!(t.downloadable);
        assert_eq!(t.genre.as_deref(), Some("pop"));
        assert!(openverse_track(&json!({"id": "x", "url": "https://a/b.mp3", "mature": true})).is_none());
    }

    #[test]
    fn reads_ccmixter_uploads() {
        let t = ccmixter_track(&json!({"upload_id": 6123, "upload_name": "Chill Loop", "user_name": "djx", "user_real_name": "DJ X",
            "file_page_url": "https://ccmixter.org/files/djx/6123", "license_url": "http://creativecommons.org/licenses/by/3.0/",
            "files": [{"file_name": "stems.zip", "download_url": "https://ccmixter.org/content/djx/stems.zip", "file_format_info": {"mime_type": "application/zip"}},
                      {"file_name": "loop.mp3", "download_url": "https://ccmixter.org/content/djx/loop.mp3", "file_format_info": {"mime_type": "audio/mpeg", "ps": "3:05"}}]})).unwrap();
        assert_eq!(t.id, "ccmixter:6123");
        assert_eq!(t.artist, "DJ X");
        assert_eq!(t.duration, 185.0);
        assert!(t.stream.ends_with("loop.mp3"));
        assert!(ccmixter_track(&json!({"upload_id": 1, "files": []})).is_none());
    }

    #[test]
    fn sources_left_out_are_on() {
        let s: Sources = serde_json::from_str(r#"{"audius":false,"archive":true,"jamendo":true}"#).unwrap();
        assert!(!s.audius && s.openverse && s.ccmixter);
    }

    #[test]
    fn knows_genres_by_other_names() {
        assert_eq!(audius_genre("lofi"), Some("Lo-Fi"));
        assert_eq!(audius_genre("Hip hop"), Some("Hip-Hop/Rap"));
        assert_eq!(audius_genre("drum and bass"), Some("Drum & Bass"));
        assert_eq!(audius_genre("jazz"), Some("Jazz"));
        assert_eq!(audius_genre("soul"), Some("R&B/Soul"));
        assert_eq!(audius_genre("Bonobo"), None);
        assert_eq!(audius_genre(""), None);
    }

    #[test]
    fn interleaves_and_drops_repeats() {
        let a = vec![wt("one", "A", false), wt("two", "A", false), wt("three", "A", false)];
        let b = vec![wt("One", "a", false), wt("four", "B", false)];
        let l = interleave(vec![a, b]);
        let titles: Vec<&str> = l.iter().map(|t| t.title.as_str()).collect();
        assert_eq!(titles, ["one", "two", "four", "three"]);
    }

    #[test]
    fn normalizes_song_names() {
        assert_eq!(norm("Blinding Lights (feat. Someone) [Official Video]"), "blinding lights");
        assert_eq!(norm("Here Comes the Sun - Remastered 2009"), "here comes the sun");
        assert_eq!(norm("Song ft. Guest"), "song");
        assert_eq!(norm("  Ça   va?! "), "ça va");
    }

    #[test]
    fn matches_only_the_same_song() {
        let w = |t: &str, a: &str| Wanted { title: t.into(), artist: a.into(), ..Default::default() };
        let playable = |t: WebTrack| WebTrack { stream: "https://x".into(), ..t };
        let found = vec![
            playable(wt("Night Drive (Lo-Fi Remix)", "Someone Else", false)),
            playable(wt("Night Drive", "Kito", false)),
            playable(wt("Night Drive", "Kito", true)),
        ];
        let (m, sure) = best_match(&w("Night Drive", "Kito"), &found).unwrap();
        assert!(m.downloadable, "a downloadable copy wins a tie");
        assert!(sure >= FREE_SURE);
        assert!(best_match(&w("Night Drive", "Totally Different"), &[playable(wt("Some Other Song", "Kito", true))]).is_none());
        assert!(best_match(&w("Blinding Lights", "The Weeknd"), &[playable(wt("Blinding", "Nobody", true))]).is_none());
        assert!(
            best_match(&w("Alright", "Kendrick Lamar"), &[playable(wt("Kendrick Lamar - Alright", "some reuploader", true))]).is_none(),
            "someone else's re-upload isn't the song"
        );
        // no artist given: the title must match closely
        assert!(best_match(&w("Weightless", ""), &[playable(wt("Weightless", "Marconi Union", true))]).is_some());
        assert!(best_match(&w("Weightless Part 2", ""), &[playable(wt("Weightless", "Marconi Union", true))]).is_none());
        // previews never count as a free copy
        assert!(best_match(&w("Night Drive", "Kito"), &[WebTrack { preview: true, ..playable(wt("Night Drive", "Kito", false)) }]).is_none());
    }

    #[test]
    fn a_live_recording_stands_in_only_when_there_is_no_studio_copy() {
        let want = Wanted { title: "Scarlet Begonias".into(), artist: "Grateful Dead".into(), duration: 255.0, ..Default::default() };
        let live = WebTrack { stream: "https://archive/1".into(), duration: 568.0, ..wt("Scarlet Begonias (Live)", "Grateful Dead", true) };
        assert!(best_match(&want, std::slice::from_ref(&live)).is_none(), "a concert take isn't the studio song");
        let (m, sure) = live_match(&want, std::slice::from_ref(&live)).unwrap();
        assert_eq!(m.stream, "https://archive/1");
        assert!(sure >= FREE_SURE, "a long concert take still counts: {sure}");
        // the wrong song or someone else's band never does, nor a live remix
        let other = WebTrack { stream: "https://archive/2".into(), ..wt("Sugar Magnolia (Live)", "Grateful Dead", true) };
        let band = WebTrack { stream: "https://archive/3".into(), ..wt("Scarlet Begonias (Live)", "Some Cover Band", true) };
        let remix = WebTrack { stream: "https://archive/4".into(), ..wt("Scarlet Begonias (Live Remix)", "Grateful Dead", true) };
        assert!(live_match(&want, &[other, band, remix]).is_none());
        // asked for a remix: a live take of the original won't do
        assert!(live_match(&Wanted { title: "Scarlet Begonias (Remix)".into(), ..want.clone() }, std::slice::from_ref(&live)).is_none());
        // the catalog's name goes on it, still saying it's live
        let cat = WebTrack {
            id: "deezer:1".into(),
            title: "Scarlet Begonias".into(),
            artist: "Grateful Dead".into(),
            preview: true,
            canonical: true,
            ..Default::default()
        };
        let got = crate::catalog::adopt(&cat, m);
        assert_eq!(got.title, "Scarlet Begonias (Live)");
        assert!(!got.preview && !got.canonical);
    }

    #[test]
    fn concert_recordings_say_they_are_live() {
        let item = json!({"identifier": "gd1977", "collection": ["GratefulDead", "etree"]});
        let meta = json!({"metadata": {"creator": "Grateful Dead"}, "files": [
            {"name": "a.mp3", "format": "VBR MP3", "title": "Scarlet Begonias"},
            {"name": "b.mp3", "format": "VBR MP3", "title": "Fire on the Mountain (live)"}
        ]});
        let titles: Vec<String> = archive_tracks(&item, &meta).into_iter().map(|t| t.title).collect();
        assert_eq!(titles, ["Scarlet Begonias (Live)", "Fire on the Mountain (live)"]);
        let netlabel = json!({"identifier": "x", "collection": "netlabels"});
        assert_eq!(archive_tracks(&netlabel, &meta)[0].title, "Scarlet Begonias");
    }

    #[test]
    fn reads_pasted_lists() {
        let l = parse_text_list("Daft Punk - One More Time\n\nAround the World by Daft Punk\n# comment\nhttps://ignored\nJust A Title\n");
        assert_eq!(l.len(), 3);
        assert_eq!((l[0].artist.as_str(), l[0].title.as_str()), ("Daft Punk", "One More Time"));
        assert_eq!((l[1].artist.as_str(), l[1].title.as_str()), ("Daft Punk", "Around the World"));
        assert_eq!((l[2].artist.as_str(), l[2].title.as_str()), ("", "Just A Title"));
    }

    #[test]
    fn reads_csv_exports() {
        let csv = "\"Track URI\",\"Track Name\",\"Artist Name(s)\",\"Duration (ms)\"\n\"spotify:track:1\",\"Hello, World\",\"Ann, Bob\",\"201000\"\n";
        let l = parse_text_list(csv);
        assert_eq!(l, vec![Wanted { title: "Hello, World".into(), artist: "Ann, Bob".into(), duration: 201.0, ..Default::default() }]);
    }

    #[test]
    fn splits_video_titles() {
        let w = split_artist_title("Rick Astley - Never Gonna Give You Up (Official Music Video)", "");
        assert_eq!((w.artist.as_str(), w.title.as_str()), ("Rick Astley", "Never Gonna Give You Up"));
        let w = split_artist_title("Clair de Lune (Live)", "Debussy");
        assert_eq!((w.artist.as_str(), w.title.as_str()), ("Debussy", "Clair de Lune (Live)"));
    }

    #[test]
    fn finds_ids_in_links() {
        assert_eq!(spotify_id("https://open.spotify.com/playlist/37i9dQZF1DXcBWIGoYBM5M?si=abc"), Some(("playlist".into(), "37i9dQZF1DXcBWIGoYBM5M".into())));
        assert_eq!(spotify_id("https://open.spotify.com/intl-de/album/4aawyAB9vmqN3uQ7FjRGTy"), Some(("album".into(), "4aawyAB9vmqN3uQ7FjRGTy".into())));
        assert_eq!(spotify_id("spotify:playlist:abc"), Some(("playlist".into(), "abc".into())));
        assert_eq!(spotify_id("https://open.spotify.com/artist/xyz"), None);
        assert_eq!(youtube_list_id("https://music.youtube.com/playlist?list=PLabc-_1&si=x").as_deref(), Some("PLabc-_1"));
        assert_eq!(youtube_list_id("https://music.youtube.com/browse/VLPLxyz?list=VLPLxyz").as_deref(), Some("PLxyz"));
        assert_eq!(youtube_list_id("https://www.youtube.com/watch?v=abc"), None);
    }

    #[test]
    fn reads_whole_spotify_playlists() {
        let html = r#"<script id="__NEXT_DATA__" type="application/json">{"props":{"pageProps":{"state":{"settings":{"session":{"accessToken":"BQabc"}}}}}}</script>"#;
        assert_eq!(spotify_embed_token(html).as_deref(), Some("BQabc"));
        assert!(spotify_embed_token("<html></html>").is_none());
        let page = serde_json::json!({"data": {"playlistV2": {"content": {"totalCount": 542, "items": [
            {"itemV2": {"data": {"name": "911 / Mr. Lonely", "artists": {"items": [{"profile": {"name": "Tyler, The Creator"}}, {"profile": {"name": "Frank Ocean"}}]},
                "albumOfTrack": {"name": "Flower Boy", "artists": {"items": [{"profile": {"name": "Tyler, The Creator"}}]}}, "trackDuration": {"totalMilliseconds": 255000}}}},
            {"itemV2": {"data": {"name": "Alright", "albumOfTrack": {"name": "To Pimp A Butterfly", "artists": {"items": [{"profile": {"name": "Kendrick Lamar"}}]}}, "trackDuration": {"totalMilliseconds": 219000}}}},
            {"itemV2": {"data": {}}}
        ]}}}});
        let (songs, total) = parse_pathfinder_page(&page).unwrap();
        assert_eq!(total, 542);
        assert_eq!(songs.len(), 2);
        assert_eq!(songs[0], Wanted { title: "911 / Mr. Lonely".into(), artist: "Tyler, The Creator, Frank Ocean".into(), album: "Flower Boy".into(), duration: 255.0, isrc: None });
        assert_eq!(songs[1].artist, "Kendrick Lamar", "the album's artist when the song names none");
        assert!(parse_pathfinder_page(&serde_json::json!({"errors": []})).is_none());
    }

    #[test]
    fn reads_spotify_embed_pages() {
        let data = json!({"props": {"pageProps": {"state": {"data": {"entity": {
        "name": "Chill Hits", "coverArt": {"sources": [{"url": "https://i.scdn.co/image/abc"}]},
        "trackList": [
            {"title": "Sunflower", "subtitle": "Post Malone,\u{a0}Swae Lee", "duration": 158000},
            {"title": "Weightless", "subtitle": "Marconi Union", "duration": 480000}
        ]}}}}}});
        let html = format!("<html><script id=\"__NEXT_DATA__\" type=\"application/json\">{data}</script></html>");
        let p = parse_spotify_embed(&html).unwrap();
        assert_eq!(p.name, "Chill Hits");
        assert_eq!(p.picture.as_deref(), Some("https://i.scdn.co/image/abc"));
        assert_eq!(p.songs[0], Wanted { title: "Sunflower".into(), artist: "Post Malone, Swae Lee".into(), duration: 158.0, ..Default::default() });
        assert_eq!(p.songs.len(), 2);
        assert!(parse_spotify_embed("<html>nothing</html>").is_none());
    }

    #[test]
    fn reads_youtube_playlist_pages() {
        let data = json!({"metadata": {"playlistMetadataRenderer": {"title": "Road trip"}},
        "contents": {"x": [{"playlistVideoListRenderer": {"contents": [
            {"playlistVideoRenderer": {"title": {"runs": [{"text": "Queen - Bohemian Rhapsody (Official Video Remastered)"}]},
                "shortBylineText": {"runs": [{"text": "Queen Official"}]}, "lengthSeconds": "360",
                "thumbnail": {"thumbnails": [{"url": "https://i.ytimg.com/a.jpg"}]}}},
            {"playlistVideoRenderer": {"title": {"runs": [{"text": "Heat Waves"}]},
                "shortBylineText": {"runs": [{"text": "Glass Animals - Topic"}]}, "lengthSeconds": "239"}},
            {"playlistVideoRenderer": {"title": {"simpleText": "[Deleted video]"}}}
        ]}}]}});
        let html = format!("<script>var ytInitialData = {data};</script><script>more()</script>");
        let p = parse_youtube_playlist(&html).unwrap();
        assert_eq!(p.name, "Road trip");
        assert_eq!(p.songs.len(), 2);
        assert_eq!((p.songs[0].artist.as_str(), p.songs[0].title.as_str()), ("Queen", "Bohemian Rhapsody"));
        assert_eq!((p.songs[1].artist.as_str(), p.songs[1].title.as_str(), p.songs[1].duration), ("Glass Animals", "Heat Waves", 239.0));
    }

    #[test]
    fn rejects_other_links() {
        assert!(read_playlist("https://soundcloud.com/x/sets/y").is_err());
        assert!(read_playlist("   ").is_err());
        assert_eq!(read_playlist("A - B\nC - D").unwrap().songs.len(), 2);
    }

    #[test]
    fn a_download_is_tagged_before_it_has_its_real_name() {
        let dir = std::env::temp_dir().join(format!("sono-tag-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (real, part) = (dir.join("Song.wav"), dir.join("Song.part"));
        crate::audio::write_wav(&real, &crate::audio::Audio { samples: vec![0.0; 9600], channels: 2, sample_rate: 48000 }, 16).unwrap();
        std::fs::rename(&real, &part).unwrap();
        let t = WebTrack { album: "Human Clay".into(), ..wt("Higher", "Creed", true) };
        tag_file(&part, &t, Some(vec![0xff, 0xd8, 0xff, 0xe0]));
        std::fs::rename(&part, &real).unwrap();
        let got = crate::library::read_track(&real);
        assert_eq!((got.title.as_str(), got.artist.as_str(), got.album.as_str()), ("Higher", "Creed", "Human Clay"));
        assert!(crate::library::cover(&real).is_some());
        assert!(crate::audio::decode(&real).is_ok(), "still plays");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn safe_file_names() {
        assert_eq!(file_name_for(&wt("What? / Why", "AC/DC", true)), "AC_DC - What_ _ Why.mp3");
        assert_eq!(file_name_for(&wt("Solo", "", true)), "Solo.mp3");
        assert_eq!(file_name_for(&wt("...", "", true)), "song.mp3");
    }
}

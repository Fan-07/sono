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
//! 3. **Apple's iTunes Search API** as a backup, when Deezer can't answer or doesn't
//!    have a song: free, no key, with lasting 30-second previews (no popularity numbers).
//!    Other free players (Riff, for one) use the same pair.
//!
//! The shared index answers in Deezer's own shapes, so one set of readers handles both.

use std::collections::HashSet;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::online::{WebTrack, enc};
use crate::search::{AlbumHit, ArtistHit, Query, also_ask, meant, squash};

/// Sono's shared index (see the `supabase/` folder in the repository).
pub const SHARED: &str = "https://kjrheuckrmdpugruigon.supabase.co/functions/v1/catalog";
const DEEZER: &str = "https://api.deezer.com";
const UA: &str = concat!("Sono/", env!("CARGO_PKG_VERSION"), " (+https://github.com/Fan-07/sono)");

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
    v.as_f64().or_else(|| v.as_str().and_then(|s| s.parse().ok())).unwrap_or(0.0)
}

/// A song from the catalog. It plays its preview until a free full copy is found.
pub fn track(v: &Value) -> Option<WebTrack> {
    let id = s(&v["id"]);
    let title = s(&v["title"]);
    if id.is_empty() || title.is_empty() || v["readable"] == Value::Bool(false) {
        return None;
    }
    // "contributors" (only on full track answers) names everyone; else the main artist
    let mut artist =
        v["contributors"].as_array().map(|c| c.iter().map(|a| s(&a["name"])).filter(|a| !a.is_empty()).collect::<Vec<_>>().join(", ")).unwrap_or_default();
    if artist.is_empty() {
        artist = s(&v["artist"]["name"]);
    }
    let art = ["cover_xl", "cover_big", "cover_medium"].iter().map(|k| s(&v["album"][*k])).find(|u| u.starts_with("http"));
    // songs only Sono's own index has go by their MusicBrainz id
    let source = match v["src"].as_str() {
        Some(place @ ("itunes" | "discogs")) => place,
        _ if v["mbid"].is_string() => "musicbrainz",
        _ => "deezer",
    };
    Some(WebTrack {
        id: format!("{source}:{id}"),
        source: source.into(),
        title,
        artist,
        album: s(&v["album"]["title"]),
        duration: n(&v["duration"]),
        art,
        stream: String::new(),
        downloadable: false,
        license: None,
        page: Some(s(&v["link"])).filter(|l| l.starts_with("http")),
        genre: None,
        plays: Some(n(&v["rank"]) as u64).filter(|r| *r > 0),
        isrc: Some(s(&v["isrc"])).filter(|i| !i.is_empty()),
        preview: true,
        canonical: true,
        mine: None,
        quality: None,
        missing: false,
        firsts: 0,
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
    let art = ["picture_xl", "picture_big", "picture_medium"].iter().map(|k| s(&v[*k])).find(|u| u.starts_with("http") && !u.contains("/artist//"));
    if v["mbid"].is_string() {
        return Some(ArtistHit { name, art, listens: n(&v["listens"]) as u64, id: Some(format!("musicbrainz:{id}")), verified: true, ..Default::default() });
    }
    Some(ArtistHit { name, art, followers: Some(n(&v["nb_fan"]) as u64), id: Some(format!("deezer:{id}")), verified: true, ..Default::default() })
}

pub(crate) fn tracks_of(v: &Value) -> Vec<WebTrack> {
    v["data"].as_array().map(|a| a.iter().filter_map(track).collect()).unwrap_or_default()
}

fn artists_of(v: &Value) -> Vec<ArtistHit> {
    v["data"].as_array().map(|a| a.iter().filter_map(artist).collect()).unwrap_or_default()
}

// ---------------------------------------------------------------- asking

/// The shared index stops being asked for the rest of the session once it fails (so a
/// paused or missing index costs one slow request, not one per search).
static SHARED_DOWN: AtomicBool = AtomicBool::new(false);
/// When the shared index was last found down: it's tried again after a few minutes.
static SHARED_DOWN_AT: AtomicU64 = AtomicU64::new(0);

fn now_secs() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

fn shared_up() -> bool {
    // after a failure, try again in five minutes
    !SHARED_DOWN.load(Ordering::Relaxed) || now_secs().saturating_sub(SHARED_DOWN_AT.load(Ordering::Relaxed)) >= 300
}

/// Ask the shared index. `None` when it can't answer (and then Deezer is asked directly).
fn shared(path_and_query: &str) -> Option<Value> {
    shared_within(path_and_query, Duration::from_secs(6))
}

fn shared_within(path_and_query: &str, patience: Duration) -> Option<Value> {
    if std::env::var_os("SONO_NO_SHARED_INDEX").is_some() || !shared_up() {
        return None;
    }
    match crate::net::get_within(&format!("{SHARED}{path_and_query}"), &["Accept: application/json"], UA, patience) {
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

pub(crate) fn deezer(path_and_query: &str) -> Result<Value, String> {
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
        let body = crate::net::get_within(&format!("{DEEZER}{path_and_query}"), &["Accept: application/json"], UA, Duration::from_secs(10))?;
        let v: Value = serde_json::from_slice(&body).map_err(|_| "the catalog answered with something unexpected".to_string())?;
        // code 4: too many requests just now
        if v["error"]["code"].as_i64() == Some(4) && attempt < 2 {
            std::thread::sleep(Duration::from_millis(1200));
            continue;
        }
        if v.get("error").is_some() {
            return Err(format!("the catalog said no ({})", s(&v["error"]["message"])));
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

// ---------------------------------------------------------------- iTunes, the backup

const ITUNES: &str = "https://itunes.apple.com";

/// A song from Apple's catalog (metadata only; 30-second previews are never played).
pub fn itunes_track(v: &Value) -> Option<WebTrack> {
    let id = s(&v["trackId"]);
    let title = s(&v["trackName"]);
    if id.is_empty() || title.is_empty() || s(&v["kind"]).as_str() != "song" {
        return None;
    }
    Some(WebTrack {
        id: format!("itunes:{id}"),
        source: "itunes".into(),
        title,
        artist: s(&v["artistName"]),
        album: s(&v["collectionName"]),
        duration: n(&v["trackTimeMillis"]) / 1000.0,
        // the 100px cover, asked for at 600px
        art: Some(s(&v["artworkUrl100"]).replace("100x100bb", "600x600bb")).filter(|a| a.starts_with("http")),
        stream: String::new(),
        page: Some(s(&v["trackViewUrl"])).filter(|l| l.starts_with("http")),
        genre: Some(s(&v["primaryGenreName"])).filter(|g| !g.is_empty()),
        preview: true,
        canonical: true,
        ..Default::default()
    })
}

/// Apple asks for no more than about 20 requests a minute from one address.
static ITUNES_LAST: Mutex<Option<Instant>> = Mutex::new(None);
const ITUNES_GAP: Duration = Duration::from_millis(3000);

fn itunes_songs(term: &str, limit: usize) -> Result<Vec<WebTrack>, String> {
    Ok(itunes_list(&itunes(&format!("/search?term={}&entity=song&media=music&limit={limit}", enc(term)))?))
}

fn itunes_list(v: &Value) -> Vec<WebTrack> {
    v["results"].as_array().map(|a| a.iter().filter_map(itunes_track).collect()).unwrap_or_default()
}

fn itunes(path_and_query: &str) -> Result<Value, String> {
    {
        let mut last = ITUNES_LAST.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(t) = *last {
            let wait = ITUNES_GAP.saturating_sub(t.elapsed());
            if !wait.is_zero() {
                std::thread::sleep(wait);
            }
        }
        *last = Some(Instant::now());
    }
    let body = crate::net::get_within(&format!("{ITUNES}{path_and_query}"), &["Accept: application/json"], UA, Duration::from_secs(10))?;
    serde_json::from_slice(&body).map_err(|_| "the backup catalog answered with something unexpected".to_string())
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
    // a famous name with a typo in it, or without its "The", is asked for as it's really
    // spelled too, at the same time: what was typed may still be a song
    let typed = Query { typing: false, ..Query::new(q) };
    let known = crate::known::like(&typed);
    let guess = also_ask(&typed, &known, &[]);
    let (found, guessed) = std::thread::scope(|sc| {
        let g = guess.as_deref().map(|name| sc.spawn(move || ask_places(name)));
        (ask_places(q), g.and_then(|g| g.join().ok()))
    });
    let mut found = match (found, &guessed) {
        (Ok(f), _) => f,
        (Err(_), Some(Ok(_))) => Found::default(),
        (Err(e), _) => return Err(e),
    };
    // the answer may know better who it was
    let who: Vec<ArtistHit> = found.artists.iter().chain(&known).cloned().collect();
    let more = match also_ask(&typed, &who, &found.tracks) {
        Some(name) if guess.as_ref() != Some(&name) => ask_places(&name).ok(),
        Some(_) => guessed.and_then(Result::ok),
        None => None,
    };
    if let Some(m) = more {
        let mut artists = m.artists;
        artists.extend(std::mem::take(&mut found.artists).into_iter().filter(|a| a.id.is_none() || !artists.iter().any(|b| b.id == a.id)).collect::<Vec<_>>());
        let mut tracks = m.tracks;
        tracks.extend(std::mem::take(&mut found.tracks).into_iter().filter(|t| !tracks.iter().any(|u| u.id == t.id)).collect::<Vec<_>>());
        found = Found { artists, tracks };
    }
    Ok(found)
}

/// The same search in Sono's own database, which also asks Deezer, Apple and MusicBrainz
/// and puts their answers together.
pub fn search_shared(query: &str) -> Result<Found, String> {
    let q = query.trim();
    if q.is_empty() {
        return Ok(Found::default());
    }
    shared_within(&format!("/search?v=2&q={}", enc(q)), Duration::from_secs(10))
        .map(|v| Found { artists: artists_of(&v["artists"]), tracks: tracks_of(&v["tracks"]) })
        .ok_or_else(|| "the shared index can't be reached".into())
}

fn ask_places(q: &str) -> Result<Found, String> {
    first_with_songs(&[
        &|| search_deezer(q),
        &|| Ok(Found { artists: Vec::new(), tracks: itunes_songs(q, 25)? }),
    ])
}

/// Ask each place in turn until one has songs: the next is asked when one fails, takes too
/// long or finds none. Artists found on the way are kept.
fn first_with_songs(places: &[&dyn Fn() -> Result<Found, String>]) -> Result<Found, String> {
    let mut found = Found::default();
    let mut answered = false;
    let mut error = String::new();
    for ask in places {
        match ask() {
            Ok(f) => {
                answered = true;
                if found.artists.is_empty() {
                    found.artists = f.artists;
                }
                if !f.tracks.is_empty() {
                    found.tracks = f.tracks;
                    return Ok(found);
                }
            }
            Err(e) => error = e,
        }
    }
    if answered { Ok(found) } else { Err(error) }
}

fn search_deezer(q: &str) -> Result<Found, String> {
    let (artists, tracks) = std::thread::scope(|sc| {
        // who's who matters most: asked twice before giving up
        let who = format!("/search/artist?q={}&limit=6", enc(q));
        let a = sc.spawn(move || deezer(&who).or_else(|_| deezer(&who)));
        let t = sc.spawn(|| deezer(&format!("/search/track?q={}&limit=30", enc(q))));
        (a.join().unwrap_or_else(|_| Err("crashed".into())), t.join().unwrap_or_else(|_| Err("crashed".into())))
    });
    if let (Err(_), Err(e)) = (&artists, &tracks) {
        return Err(e.clone());
    }
    let artists = artists.map(|v| artists_of(&v)).unwrap_or_default();
    let mut tracks = tracks.map(|v| tracks_of(&v)).unwrap_or_default();
    // "weezer": add Weezer's own top songs, which a plain song search can miss
    if let Some((a, _)) = meant(&Query { typing: false, ..Query::new(q) }, &artists)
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

/// The catalog's artist with this name, the best known if there are several.
pub fn artist_named(name: &str) -> Option<ArtistHit> {
    let v = deezer(&format!("/search/artist?q={}&limit=10", enc(name))).ok()?;
    artists_of(&v).into_iter().filter(|a| squash(&a.name) == squash(name)).max_by_key(|a| a.followers)
}

/// The artists people are listening to most just now, with their pictures.
pub fn chart_artists(limit: usize) -> Result<Vec<ArtistHit>, String> {
    let v = deezer(&format!("/chart/0/artists?limit={limit}"))?;
    // charts leave out fan counts
    Ok(artists_of(&v).into_iter().map(|a| ArtistHit { followers: a.followers.filter(|f| *f > 0), ..a }).collect())
}

/// A picture for a song that came without one: its cover, or failing that its artist.
pub fn picture_for(title: &str, artist: &str, album: &str) -> Option<String> {
    if !title.trim().is_empty() {
        let want = Want { title: title.into(), artist: artist.into(), album: album.into(), ..Default::default() };
        // (not Apple: it allows so few requests that a page of songs would hold it up)
        if let Some(art) = lookup_deezer(&want).and_then(|(t, _)| t.art) {
            return Some(art);
        }
    }
    let who = primary_artist(artist);
    if who.is_empty() || squash(&who).starts_with("unknown") {
        return None;
    }
    artist_named(artist).or_else(|| artist_named(&who)).and_then(|a| a.art)
}

/// An artist's most popular songs.
pub fn artist_top(id: &str, limit: usize) -> Result<Vec<WebTrack>, String> {
    if let Some(mbid) = id.strip_prefix("musicbrainz:") {
        return shared(&format!("/artist?id={}&limit={limit}", enc(mbid))).map(|v| tracks_of(&v)).ok_or_else(|| "the catalog can't be reached".into());
    }
    let id = id.strip_prefix("deezer:").unwrap_or(id);
    let v = ask(&format!("/artist?id={}&limit={limit}", enc(id)), &format!("/artist/{}/top?limit={limit}", enc(id)))?;
    Ok(tracks_of(&v))
}

/// Every album, single and EP of an artist, newest first. One of each: the same record is
/// often listed several times over.
pub fn artist_albums(id: &str, name: &str) -> Result<Vec<AlbumHit>, String> {
    let id = id.strip_prefix("deezer:").ok_or("only Deezer lists an artist's albums")?;
    let mut all: Vec<Value> = Vec::new();
    loop {
        let v = deezer(&format!("/artist/{}/albums?limit=100&index={}", enc(id), all.len()))?;
        let page = v["data"].as_array().cloned().unwrap_or_default();
        let more = page.len() >= 100 && all.len() < 900;
        all.extend(page);
        if !more {
            return Ok(releases(&all, name));
        }
    }
}

fn releases(all: &[Value], name: &str) -> Vec<AlbumHit> {
    let mut all: Vec<&Value> = all.iter().collect();
    all.sort_by_key(|v| std::cmp::Reverse(s(&v["release_date"])));
    let mut seen = HashSet::new();
    all.into_iter()
        .filter_map(|v| {
            let mut full = v.clone();
            full["artist"] = serde_json::json!({ "name": name });
            let year = s(&v["release_date"]).get(..4).and_then(|y| y.parse().ok()).filter(|y| *y > 0);
            let hit = AlbumHit { year, kind: Some(s(&v["record_type"])).filter(|k| !k.is_empty()), ..album_hit(&full)? };
            seen.insert((squash(&hit.title), hit.kind.clone())).then_some(hit)
        })
        .collect()
}

/// How many of an artist's records are opened at most (Deezer allows about nine a second).
const MOST_RECORDS: usize = 160;

/// All of an artist's songs: `top` in its order, then what else is on their records, newest
/// first. Singles already in the list aren't opened. `go_on` is asked before each record.
pub fn artist_songs(id: &str, top: Vec<WebTrack>, records: &[AlbumHit], go_on: &(dyn Fn() -> bool + Sync)) -> Result<Vec<WebTrack>, String> {
    let by = id.strip_prefix("deezer:").ok_or("only Deezer lists an artist's albums")?;
    let single = |a: &AlbumHit| a.kind.as_deref() == Some("single");
    let mut out = top;
    let (singles, albums): (Vec<&AlbumHit>, Vec<&AlbumHit>) = records.iter().partition(|a| single(a));
    let mut room = MOST_RECORDS;
    let mut missed = false;
    for group in [albums, singles] {
        let have: HashSet<String> = out.iter().map(|t| title_key(&t.title)).collect();
        let open: Vec<&AlbumHit> = group.into_iter().filter(|a| !single(a) || !have.contains(&title_key(&a.title))).take(room).collect();
        room -= open.len();
        let next = std::sync::atomic::AtomicUsize::new(0);
        let found: Mutex<Vec<(usize, Vec<WebTrack>)>> = Mutex::new(Vec::new());
        let failed = AtomicBool::new(false);
        std::thread::scope(|sc| {
            for _ in 0..4 {
                sc.spawn(|| {
                    while go_on() {
                        let i = next.fetch_add(1, Ordering::SeqCst);
                        let Some(a) = open.get(i) else { break };
                        match songs_on(a, by) {
                            Ok(t) => found.lock().unwrap().push((i, t)),
                            Err(_) => failed.store(true, Ordering::Relaxed),
                        }
                    }
                });
            }
        });
        missed |= failed.into_inner();
        let mut found = found.into_inner().unwrap();
        found.sort_by_key(|(i, _)| *i);
        out.extend(found.into_iter().flat_map(|(_, t)| t));
    }
    if !go_on() {
        return Err("not needed any more".into());
    }
    let out = crate::search::one_copy_each(out);
    if out.is_empty() && missed { Err("the catalog can't be reached".into()) } else { Ok(out) }
}

/// A record's songs that are by this artist (soundtracks and compilations have others').
fn songs_on(a: &AlbumHit, artist: &str) -> Result<Vec<WebTrack>, String> {
    let id = a.id.as_deref().and_then(|i| i.strip_prefix("deezer:")).ok_or("no id")?;
    let mut songs = deezer(&format!("/album/{}/tracks?limit=500", enc(id)))?;
    if let Some(list) = songs["data"].as_array_mut() {
        // (a one-song single listed as theirs is theirs, though a composer may be named first)
        if list.len() > 1 {
            list.retain(|t| s(&t["artist"]["id"]) == artist);
        }
    }
    Ok(album_tracks(&serde_json::json!({ "title": a.title, "cover_xl": a.art }), &songs))
}

fn title_key(title: &str) -> String {
    squash(&crate::online::norm(title))
}

/// Albums for a search, the likeliest first, each with how many songs it has. Sono's
/// database asks Deezer, Apple, MusicBrainz and Discogs; without it Deezer is asked alone.
pub fn albums(query: &str) -> Result<Vec<AlbumHit>, String> {
    let q = query.trim();
    if q.is_empty() {
        return Ok(Vec::new());
    }
    if let Some(v) = shared_within(&format!("/albums?q={}", enc(q)), Duration::from_secs(12)) {
        let found = albums_of(&v);
        if !found.is_empty() {
            return Ok(found);
        }
    }
    Ok(albums_of(&deezer(&format!("/search/album?q={}&limit=25", enc(q)))?))
}

fn albums_of(v: &Value) -> Vec<AlbumHit> {
    v["data"].as_array().map(|a| a.iter().filter_map(album_hit).collect()).unwrap_or_default()
}

/// An album, as Sono's database or Deezer itself tells it.
pub(crate) fn album_hit(v: &Value) -> Option<AlbumHit> {
    let title = s(&v["title"]);
    let artist = v["artist"].as_str().map_or_else(|| s(&v["artist"]["name"]), str::to_string);
    if title.is_empty() || artist.is_empty() {
        return None;
    }
    let id = Some(s(&v["deezer"])).filter(|i| !i.is_empty()).or_else(|| v["artist"].is_object().then(|| s(&v["id"])).filter(|i| !i.is_empty()));
    Some(AlbumHit {
        title,
        artist,
        art: ["cover_xl", "cover_big", "cover"].iter().map(|k| s(&v[*k])).find(|u| u.starts_with("http")),
        count: v["count"].as_u64().or(v["nb_tracks"].as_u64()).map(|n| n as u32).filter(|n| *n > 0),
        year: v["year"].as_u64().map(|y| y as u32).filter(|y| *y > 0),
        id: id.map(|i| format!("deezer:{i}")),
        ..Default::default()
    })
}

/// An album's songs, and the places that listed them (their name and page).
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct AlbumSongs {
    pub tracks: Vec<WebTrack>,
    pub from: Vec<(String, Option<String>)>,
}

/// The same from Deezer alone, for showing something in well under a second while the
/// other places are still being asked.
pub fn album_quick(title: &str, artist: &str, id: Option<&str>, known: &[WebTrack]) -> Result<AlbumSongs, String> {
    let list = match id.and_then(|i| i.strip_prefix("deezer:")) {
        Some(id) => deezer_album(id)?,
        None => album_on_deezer(title, artist, known)?.unwrap_or_default(),
    };
    if list.is_empty() {
        return Err("Deezer doesn't list this album".into());
    }
    Ok(AlbumSongs { tracks: with_known(list, known), from: Vec::new() })
}

/// Every song of an album, from as many places as know it. Sono's database compares their
/// lists; without it, Deezer or else Apple is asked (see `album_songs`).
pub fn album_page(title: &str, artist: &str, id: Option<&str>, known: &[WebTrack]) -> Result<AlbumSongs, String> {
    if known.is_empty() || known.iter().any(|t| t.canonical) {
        let id = id.and_then(|i| i.strip_prefix("deezer:")).unwrap_or_default();
        let track = known.iter().find_map(|t| t.id.strip_prefix("deezer:")).unwrap_or_default();
        let ask = format!("/album?title={}&artist={}&deezer={}&track={}", enc(title), enc(&primary_artist(artist)), enc(id), enc(track));
        if let Some(v) = shared_within(&ask, Duration::from_secs(7)) {
            let list = tracks_of(&v);
            // (none of the songs already found on it: that's some other album)
            if !list.is_empty() && (known.is_empty() || shared_songs(&list, known) > 0) {
                let from = v["from"].as_array().map(|a| a.iter().map(|f| (s(&f["name"]), Some(s(&f["link"])).filter(|l| l.starts_with("https://")))).collect()).unwrap_or_default();
                return Ok(AlbumSongs { tracks: with_known(list, known), from });
            }
        }
        if !id.is_empty()
            && let Ok(list) = deezer_album(id)
            && !list.is_empty()
        {
            return Ok(AlbumSongs { tracks: with_known(list, known), from: Vec::new() });
        }
    }
    Ok(AlbumSongs { tracks: album_songs(title, artist, known)?, from: Vec::new() })
}

/// Every song of an album, in the album's own order. A search only brings back some of an
/// album's songs: `known` are those, used to find the album and to be sure it's the right
/// one. Their free full copies are kept.
pub fn album_songs(title: &str, artist: &str, known: &[WebTrack]) -> Result<Vec<WebTrack>, String> {
    // concerts and uploads aren't in the catalog: what was found is what there is
    if !known.is_empty() && !known.iter().any(|t| t.canonical) {
        return Ok(known.to_vec());
    }
    let full = match album_on_deezer(title, artist, known) {
        Ok(Some(full)) => full,
        no => match album_on_itunes(title, artist, known) {
            Ok(Some(full)) => full,
            Ok(None) => return Err("the catalog doesn't list this album".into()),
            Err(e) => return Err(no.err().unwrap_or(e)),
        },
    };
    Ok(with_known(full, known))
}

/// The album's list, with the copies already found put in their places.
fn with_known(full: Vec<WebTrack>, known: &[WebTrack]) -> Vec<WebTrack> {
    full.into_iter()
        .map(|t| {
            let key = crate::search::same_song_key(&t.title, &t.artist);
            let near = |k: &&WebTrack| k.duration <= 0.0 || t.duration <= 0.0 || (k.duration - t.duration).abs() <= 30.0;
            match known.iter().filter(|k| !k.preview && !k.stream.is_empty() && crate::search::same_song_key(&k.title, &k.artist) == key).find(near) {
                Some(k) => WebTrack { album: t.album.clone(), ..adopt(&t, k.clone()) },
                None => t,
            }
        })
        .collect()
}

/// How many of the songs already found are on this list.
fn shared_songs(list: &[WebTrack], known: &[WebTrack]) -> usize {
    let on: std::collections::HashSet<String> = list.iter().map(|t| squash(&crate::online::norm(&t.title))).collect();
    known.iter().filter(|k| on.contains(&squash(&crate::online::norm(&k.title)))).count()
}

/// Albums a search by name found, the likely ones first: the same name, then names that
/// only add something to it ("Weezer" is "Weezer (Blue Album)"), by the same artist.
fn likely_albums(found: Vec<(String, String, String)>, title: &str, artist: &str) -> Vec<(String, bool)> {
    let (want, who) = (squash(title), squash(&primary_artist(artist)));
    let mut out: Vec<(String, bool)> = found
        .into_iter()
        .filter(|(_, _, by)| squash(&primary_artist(by)) == who || squash(by) == squash(artist))
        .filter_map(|(id, name, _)| {
            let name = squash(&name);
            let same = name == want;
            (same || (!want.is_empty() && (name.starts_with(&want) || want.starts_with(&name)))).then_some((id, same))
        })
        .collect();
    out.sort_by_key(|(_, same)| !same);
    out.truncate(4);
    out
}

/// The likely album that has the most of the songs already found. One whose name isn't
/// quite the same has to have at least half of them.
fn best_album(likely: Vec<(String, bool)>, known: &[WebTrack], get: impl Fn(&str) -> Result<Vec<WebTrack>, String>) -> Result<Option<Vec<WebTrack>>, String> {
    let mut best: Option<(usize, Vec<WebTrack>)> = None;
    let mut error = None;
    for (id, same) in likely {
        let list = match get(&id) {
            Ok(l) if !l.is_empty() => l,
            Ok(_) => continue,
            Err(e) => {
                error = Some(e);
                continue;
            }
        };
        let n = shared_songs(&list, known);
        if n == known.len() && same {
            return Ok(Some(list));
        }
        let enough = if same { n > 0 || known.is_empty() } else { n > 0 && n * 2 >= known.len() };
        if enough && best.as_ref().is_none_or(|(b, _)| n > *b) {
            best = Some((n, list));
        }
    }
    match (best, error) {
        (Some((_, l)), _) => Ok(Some(l)),
        (None, Some(e)) => Err(e),
        (None, None) => Ok(None),
    }
}

fn album_on_deezer(title: &str, artist: &str, known: &[WebTrack]) -> Result<Option<Vec<WebTrack>>, String> {
    // a song found on Deezer knows exactly which album it's on
    if let Some(id) = known.iter().find_map(|t| t.id.strip_prefix("deezer:"))
        && let Ok(v) = deezer(&format!("/track/{}", enc(id)))
        && squash(&s(&v["album"]["title"])) == squash(title)
        && let Ok(list) = deezer_album(&s(&v["album"]["id"]))
        && !list.is_empty()
    {
        return Ok(Some(list));
    }
    // (plain words: `artist:"…" album:"…"` often finds nothing at all)
    let v = deezer(&format!("/search/album?q={}&limit=25", enc(&format!("{} {title}", primary_artist(artist)))))?;
    let found = v["data"].as_array().map(|a| a.iter().map(|x| (s(&x["id"]), s(&x["title"]), s(&x["artist"]["name"]))).collect()).unwrap_or_default();
    best_album(likely_albums(found, title, artist), known, deezer_album)
}

fn deezer_album(id: &str) -> Result<Vec<WebTrack>, String> {
    let about = deezer(&format!("/album/{}", enc(id)))?;
    let songs = deezer(&format!("/album/{}/tracks?limit=500", enc(id)))?;
    Ok(album_tracks(&about, &songs))
}

/// An album's songs. The list leaves out the album's own name and cover, which each song
/// needs; songs Deezer doesn't play in this country are on the album all the same.
fn album_tracks(about: &Value, songs: &Value) -> Vec<WebTrack> {
    songs["data"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|v| {
                    let mut v = v.clone();
                    v["album"] = about.clone();
                    v["readable"] = Value::Bool(true);
                    track(&v)
                })
                .collect()
        })
        .unwrap_or_default()
}

fn album_on_itunes(title: &str, artist: &str, known: &[WebTrack]) -> Result<Option<Vec<WebTrack>>, String> {
    let v = itunes(&format!("/search?term={}&entity=album&media=music&limit=15", enc(&format!("{} {title}", primary_artist(artist)))))?;
    let found = v["results"]
        .as_array()
        .map(|a| a.iter().map(|x| (s(&x["collectionId"]), s(&x["collectionName"]), s(&x["artistName"]))).collect())
        .unwrap_or_default();
    // (Apple allows few requests: only the two likeliest)
    let likely = likely_albums(found, title, artist).into_iter().take(2).collect();
    best_album(likely, known, |id| Ok(itunes_list(&itunes(&format!("/lookup?id={}&entity=song&limit=200", enc(id)))?)))
}

/// Catalog entries carry metadata only — 30-second preview links are disabled.
pub fn resolve_stream(url: &str) -> Result<String, String> {
    if url.starts_with(PREVIEW_PREFIX) {
        return Err("30-second previews are disabled; no full copy was found".into());
    }
    Ok(url.to_string())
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
    Some((s(&v["name"]), Some(s(&v["picture"])).filter(|p| p.starts_with("http")), songs))
}

// ---------------------------------------------------------------- taste transfer codes

/// Leave something with the shared index under a short code (like "K7QM-2XPA") that
/// another device can collect for a week. No account: whoever has the code can read it.
pub fn transfer_put(payload: &Value) -> Result<String, String> {
    let body = serde_json::to_vec(payload).map_err(|e| e.to_string())?;
    if body.len() > 4 * 1024 * 1024 {
        return Err("that's too much to send in one go".into());
    }
    let answer = crate::net::post_json(&format!("{SHARED}/transfer"), &body, UA, Duration::from_secs(30)).map_err(|_| unreachable_index())?;
    let v: Value = serde_json::from_slice(&answer).map_err(|_| unreachable_index())?;
    let code = s(&v["code"]);
    if !code.is_empty() {
        return Ok(code);
    }
    let e = s(&v["error"]);
    Err(if e.is_empty() { unreachable_index() } else { e })
}

/// Collect what was left under a code.
pub fn transfer_take(code: &str) -> Result<Value, String> {
    let code: String = code.chars().filter(|c| c.is_ascii_alphanumeric()).collect::<String>().to_uppercase();
    if code.len() < 6 {
        return Err("that code is too short".into());
    }
    let answer = crate::net::get_within(&format!("{SHARED}/transfer?code={}", enc(&code)), &["Accept: application/json"], UA, Duration::from_secs(30)).map_err(|e| {
        if e.contains("404") { "no transfer has that code (they last a week)".to_string() } else { unreachable_index() }
    })?;
    let v: Value = serde_json::from_slice(&answer).map_err(|_| unreachable_index())?;
    if v.get("error").is_some() {
        return Err(s(&v["error"]));
    }
    Ok(v["payload"].clone())
}

fn unreachable_index() -> String {
    "couldn't reach Sono's transfer service just now".into()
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
    let mut best: Option<(WebTrack, f64)> = None;
    for (i, r) in readings(w).iter().enumerate() {
        // (another way to read the name has to be clearly better than the plain one)
        let found = lookup_deezer(r).map(|(t, sc)| (t, if i == 0 { sc } else { sc - 0.02 }));
        if let Some((t, sc)) = found
            && sc >= MAYBE
            && best.as_ref().is_none_or(|(_, b)| sc > *b)
        {
            best = Some((t, sc));
        }
        if best.as_ref().is_some_and(|(_, sc)| *sc >= SURE) {
            break;
        }
    }
    best.or_else(|| {
        // not in Deezer (or Deezer can't be reached): ask Apple
        let r = readings(w).swap_remove(0);
        let q = format!("{} {}", primary_artist(&r.artist), crate::online::norm(&r.title));
        best_of(&r, itunes_songs(q.trim(), 10).unwrap_or_default())
    })
}

/// The same song by the same artist, but clearly longer or shorter than the one asked for:
/// another release of it, most likely ("Indestructible" by Disturbed is 4:38 on one album and 5
/// minutes on another). Not sure enough to use without asking. The closest in length first.
pub fn other_lengths(w: &Want) -> Vec<WebTrack> {
    if w.duration <= 0.0 {
        return Vec::new();
    }
    let r = readings(w).swap_remove(0);
    let q = format!("{} {}", primary_artist(&r.artist), crate::online::norm(&r.title));
    let found = ask_twice(&format!("/search?q={}", enc(q.trim())), &format!("/search/track?q={}&limit=25", enc(q.trim())));
    near_misses(&r, found.map(|v| tracks_of(v.get("tracks").unwrap_or(&v))).unwrap_or_default())
}

/// Which of `found` are the song asked for in every way but its length.
pub fn near_misses(w: &Want, found: Vec<WebTrack>) -> Vec<WebTrack> {
    let off = |t: &WebTrack| (t.duration - w.duration).abs();
    let key = recording_key(&w.title);
    let mut out: Vec<WebTrack> = found
        .into_iter()
        .filter(|t| t.duration > 0.0 && off(t) > 10.0 && off(t) <= 90.0)
        .filter(|t| !key.is_empty() && recording_key(&t.title) == key && version_tags(&t.title) == version_tags(&w.title))
        .filter(|t| same_recording((&w.artist, 0.0), (&t.artist, 0.0)))
        .collect();
    out.sort_by(|a, b| off(a).total_cmp(&off(b)));
    out.truncate(3);
    out
}

/// The ways a song's name can be meant, the likeliest first. Playlists hold whatever someone
/// typed: "Creed - One Last Breath" by some channel, or the song and the artist the other way
/// round.
fn readings(w: &Want) -> Vec<Want> {
    let artist = w.artist.trim();
    let artist = artist.strip_suffix(" - Topic").unwrap_or(artist);
    let artist = artist.strip_suffix("VEVO").unwrap_or(artist).trim();
    let plain = Want { title: crate::online::tidy_title(&w.title, artist), artist: artist.to_string(), ..w.clone() };
    let as_named = |title: &str, artist: &str| Want { title: title.trim().to_string(), artist: artist.trim().to_string(), ..w.clone() };
    let halves = [" - ", " – ", " — ", " | "].iter().find_map(|sep| plain.title.split_once(sep)).filter(|(a, b)| !a.trim().is_empty() && !b.trim().is_empty());
    let mut out = Vec::new();
    if let Some((a, b)) = halves {
        out.push(as_named(b, a));
        out.push(as_named(a, b));
    }
    if artist.is_empty() {
        out.push(plain);
    } else {
        out.insert(0, plain.clone());
        out.push(as_named(&plain.artist, &plain.title));
    }
    out
}

/// `ask`, once more after a moment if it didn't get through: a song whose question got lost
/// looks just like a song that doesn't exist.
fn ask_twice(shared_path: &str, deezer_path: &str) -> Result<Value, String> {
    ask(shared_path, deezer_path).or_else(|e| {
        if crate::net::blocked() || e.contains("said no") {
            return Err(e);
        }
        std::thread::sleep(Duration::from_millis(1500));
        ask(shared_path, deezer_path)
    })
}

fn lookup_deezer(w: &Want) -> Option<(WebTrack, f64)> {
    // an ISRC names exactly one recording
    if let Some(isrc) = w.isrc.as_deref().map(str::trim).filter(|i| i.len() >= 10)
        && let Ok(v) = ask(&format!("/isrc?code={}", enc(isrc)), &format!("/track/isrc:{}", enc(isrc)))
        && let Some(t) = track(&v)
    {
        return Some((t, 1.0));
    }
    let title = crate::online::norm(&w.title);
    let first_artist = primary_artist(&w.artist);
    let songs = |v: Value| tracks_of(v.get("tracks").unwrap_or(&v));
    let mut best = None;
    if !first_artist.is_empty() {
        let q = format!("artist:\"{}\" track:\"{}\"", first_artist.replace('"', ""), title.replace('"', ""));
        if let Ok(v) = ask_twice(&format!("/search?strict=1&q={}", enc(&q)), &format!("/search/track?q={}&limit=10", enc(&q))) {
            best = best_of(w, songs(v));
        }
    }
    // the same question the way a person types it finds some songs the exact one doesn't
    if best.as_ref().is_none_or(|(_, sc)| *sc < SURE) {
        let q = format!("{first_artist} {title}");
        if let Ok(v) = ask_twice(&format!("/search?q={}", enc(q.trim())), &format!("/search/track?q={}&limit=10", enc(q.trim())))
            && let Some(other) = best_of(w, songs(v))
            && best.as_ref().is_none_or(|(_, sc)| other.1 > *sc)
        {
            best = Some(other);
        }
    }
    best
}

fn best_of(w: &Want, candidates: Vec<WebTrack>) -> Option<(WebTrack, f64)> {
    let mut best: Option<(WebTrack, f64)> = None;
    for c in candidates {
        let sc = confidence(w, &c);
        if best.as_ref().is_none_or(|(b, bs)| sc > *bs || (sc == *bs && c.plays > b.plays)) {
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
    for keep in ["Tyler, The Creator", "Earth, Wind & Fire", "Crosby, Stills, Nash & Young", "Emerson, Lake & Palmer", "Peter, Paul and Mary"] {
        // `get`, not `[..]`: byte 18 of a stranger's name can be the middle of a letter
        if a.get(..keep.len()).is_some_and(|head| head.eq_ignore_ascii_case(keep)) {
            return keep.to_string();
        }
    }
    // only A-Z: lowercasing every letter can change how many bytes they take, and the
    // places found here are used to cut the original
    let lower = a.to_ascii_lowercase();
    let mut cut = a.len();
    for sep in [",", " & ", " feat. ", " feat ", " ft. ", " ft ", " featuring ", " x ", " and ", ";", " / "] {
        if let Some(i) = lower.find(sep) {
            cut = cut.min(i);
        }
    }
    a[..cut].trim().to_string()
}

/// Every artist named, folded and squashed.
pub(crate) fn artist_set(artists: &str) -> Vec<String> {
    let mut out = vec![squash(&primary_artist(artists))];
    let lower = artists.to_lowercase().replace(" featuring ", ",").replace(" feat. ", ",").replace(" feat ", ",").replace(" ft. ", ",").replace(" x ", ",");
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
    if t.contains(" mix ") && !t.contains(" original mix ") && !t.contains(" radio mix ") && out.is_empty() {
        out.push("remix");
    }
    out
}

/// A song as a key to find it by: its title without the extras that don't make it another
/// recording ("feat. X", "Remastered 2011", "Official Video", "Album Version"). What does,
/// stays: "(Live)", "(Part 2)", a remix.
pub fn recording_key(title: &str) -> String {
    const SAME: [&str; 15] = ["feat", "ft", "featuring", "with", "remaster", "remastered", "official", "video", "audio", "lyric", "lyrics", "explicit", "album version", "single version", "original mix"];
    let same = |part: &str| {
        let p = format!(" {} ", crate::search::fold(part));
        SAME.iter().any(|w| p.contains(&format!(" {w} "))) && version_tags(part).is_empty()
    };
    let mut t = title.to_string();
    for (open, close) in [('(', ')'), ('[', ']')] {
        let mut from = 0;
        while let Some(a) = t[from..].find(open).map(|i| i + from) {
            let Some(b) = t[a..].find(close).map(|i| i + a) else { break };
            if same(&t[a + 1..b]) {
                t.replace_range(a..=b, " ");
            } else {
                from = b + 1;
            }
        }
    }
    while let Some((head, extra)) = t.rsplit_once(" - ") {
        if head.trim().is_empty() || !same(extra) {
            break;
        }
        t = head.to_string();
    }
    let lower = t.to_ascii_lowercase();
    if let Some(i) = [" feat. ", " feat ", " ft. ", " ft ", " featuring "].iter().filter_map(|f| lower.find(f)).min() {
        t.truncate(i);
    }
    squash(&t)
}

/// Whether two songs with the same `recording_key` are the same recording: by the same
/// artist (one of them the other's main one: "A, B" and "B, A" are alike) and about as long.
pub fn same_recording(a: (&str, f64), b: (&str, f64)) -> bool {
    let (x, y) = (artist_set(a.0), artist_set(b.0));
    let by = x.first().is_some_and(|m| y.contains(m)) || y.first().is_some_and(|m| x.contains(m));
    by && (a.1 <= 0.0 || b.1 <= 0.0 || (a.1 - b.1).abs() <= 12.0)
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
    let (wt, gt) = (squash(&crate::online::norm(&w.title)), squash(&crate::online::norm(&got.title)));
    let title = if wt.is_empty() || gt.is_empty() {
        0.0
    } else if wt == gt {
        1.0
    } else {
        let (a, b) = (crate::online::norm(&w.title), crate::online::norm(&got.title));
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
        } else if want.first().zip(have.first()).is_some_and(|(a, b)| a.len() >= 4 && b.len() >= 4 && (a.contains(b.as_str()) || b.contains(a.as_str()))) {
            0.7
        } else {
            0.0
        }
    };
    let mut sc = title * 0.6 + artist * 0.4;
    // a remix isn't the original, and the other way round
    let (wv, gv) = (version_tags(&w.title), version_tags(&got.title));
    if wv != gv {
        sc -= if wv.is_empty() || gv.is_empty() { 0.25 } else { 0.1 };
    }
    if w.duration > 0.0 && got.duration > 0.0 {
        let off = (w.duration - got.duration).abs();
        let pct = if w.duration > 0.0 { off / w.duration } else { 1.0 };
        sc += if off <= 4.0 {
            0.05
        } else if off <= 20.0 || pct <= 0.15 {
            0.0
        } else if off <= 30.0 {
            -0.1
        } else {
            -0.3
        };
        // Composer-vs-singer fallback (from Armonia's TrackMatcher): when credits disagree,
        // accept only an exact title + matching version + runtime within 2s on a multi-word
        // title (or shared album), capped strictly below properly-credited matches.
        if artist == 0.0 && title == 1.0 && wv == gv && off <= 2.0 {
            let word_count = crate::online::norm(&w.title).split_whitespace().count();
            let same_album = !w.album.trim().is_empty() && !got.album.trim().is_empty() && squash(&w.album) == squash(&got.album);
            if word_count >= 2 || same_album {
                sc = sc.max(0.81);
            }
        }
    }
    sc.clamp(0.0, 1.0)
}

/// When a free library has a full copy of a catalog song, play that instead of the
/// preview: the free copy keeps its audio, the catalog lends its proper name, cover,
/// album, ISRC and popularity.
pub fn adopt(catalog: &WebTrack, free: WebTrack) -> WebTrack {
    // a live recording standing in for the studio song says so
    let live = version_tags(&free.title).contains(&"live") && !version_tags(&catalog.title).contains(&"live");
    WebTrack {
        title: if live { format!("{} (Live)", catalog.title) } else { catalog.title.clone() },
        artist: catalog.artist.clone(),
        album: if catalog.album.is_empty() { free.album.clone() } else { catalog.album.clone() },
        art: catalog.art.clone().or(free.art.clone()),
        plays: catalog.plays.max(free.plays),
        isrc: catalog.isrc.clone().or(free.isrc.clone()),
        duration: if free.duration > 0.0 { free.duration } else { catalog.duration },
        canonical: !live,
        preview: false,
        ..free
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_each_record_once_newest_first() {
        let r = |id: u64, title: &str, kind: &str, date: &str| serde_json::json!({ "id": id, "title": title, "record_type": kind, "release_date": date, "cover_xl": "https://x/c.jpg" });
        let all = [r(1, "Starboy", "album", "2016-11-25"), r(2, "After Hours (Deluxe)", "album", "2020-04-03"), r(3, "After Hours (Deluxe)", "album", "2022-03-21"), r(4, "Starboy", "single", "2016-09-22")];
        let got = releases(&all, "The Weeknd");
        assert_eq!(got.iter().map(|a| a.id.clone().unwrap()).collect::<Vec<_>>(), ["deezer:3", "deezer:1", "deezer:4"]);
        assert_eq!((got[1].artist.as_str(), got[1].year, got[1].kind.as_deref()), ("The Weeknd", Some(2016), Some("album")));
    }

    #[test]
    fn another_release_of_a_song_is_offered_not_used() {
        let want = Want { title: "Indestructible".into(), artist: "Disturbed".into(), duration: 278.0, ..Default::default() };
        let t = |title: &str, artist: &str, duration: f64| WebTrack { title: title.into(), artist: artist.into(), duration, ..Default::default() };
        let got = near_misses(&want, vec![
            t("Indestructible", "Disturbed", 340.0),
            t("Indestructible (Live)", "Disturbed", 300.0),
            t("Indestructible", "Robyn", 300.0),
            t("Indestructible", "Disturbed", 279.0), // (that one is the song itself)
            t("Indestructible", "Disturbed", 299.0),
            t("Indestructible", "Disturbed", 1200.0),
            t("Inside the Fire", "Disturbed", 300.0),
        ]);
        assert_eq!(got.iter().map(|t| t.duration).collect::<Vec<_>>(), [299.0, 340.0]);
    }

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
        assert_eq!((t.title.as_str(), t.artist.as_str(), t.album.as_str()), ("Buddy Holly", "Weezer", "Weezer (Blue Album)"));
        assert!(t.stream.is_empty(), "30-second preview URLs are disabled");
        assert!(t.preview && t.canonical && !t.downloadable);
        assert_eq!(t.plays, Some(812345));
        assert_eq!(t.duration, 159.0);
        let a = artist(&serde_json::json!({"id": 1162, "name": "Weezer", "nb_fan": 2512345, "picture_xl": "https://e-cdns-images.dzcdn.net/images/artist/abc/1000x1000.jpg"})).unwrap();
        assert_eq!(a.followers, Some(2512345));
        assert_eq!(a.id.as_deref(), Some("deezer:1162"));
        assert!(a.verified && a.art.is_some());
        let blank = artist(&serde_json::json!({"id": 1, "name": "Nobody", "nb_fan": 3, "picture_xl": "https://e-cdns-images.dzcdn.net/images/artist//1000x1000-000000-80-0-0.jpg"})).unwrap();
        assert!(blank.art.is_none(), "the grey stand-in picture isn't a picture");
        let full = track(&serde_json::json!({"id": 1, "title": "911 / Mr. Lonely", "isrc": "USQX91700001", "contributors": [{"name": "Tyler, The Creator"}, {"name": "Frank Ocean"}], "artist": {"name": "Tyler, The Creator"}, "album": {}})).unwrap();
        assert_eq!(full.artist, "Tyler, The Creator, Frank Ocean");
        assert_eq!(full.isrc.as_deref(), Some("USQX91700001"));
        assert!(full.stream.is_empty(), "no preview, nothing to play");
    }

    #[test]
    fn reads_itunes_songs() {
        let v = serde_json::json!({
            "wrapperType": "track", "kind": "song", "trackId": 1440857781, "trackName": "Across the Sea",
            "artistName": "hadashi", "collectionName": "Across the Sea - Single", "trackTimeMillis": 200560,
            "previewUrl": "https://audio-ssl.itunes.apple.com/x/preview.m4a",
            "artworkUrl100": "https://is1-ssl.mzstatic.com/image/thumb/x/100x100bb.jpg",
            "trackViewUrl": "https://music.apple.com/us/album/x", "primaryGenreName": "Pop"
        });
        let t = itunes_track(&v).unwrap();
        assert_eq!(t.id, "itunes:1440857781");
        assert_eq!((t.title.as_str(), t.artist.as_str()), ("Across the Sea", "hadashi"));
        assert!((t.duration - 200.56).abs() < 0.01);
        assert!(t.stream.is_empty(), "30-second preview URLs are disabled");
        assert!(t.preview && t.canonical && !t.downloadable);
        assert_eq!(t.art.as_deref(), Some("https://is1-ssl.mzstatic.com/image/thumb/x/600x600bb.jpg"));
        assert!(itunes_track(&serde_json::json!({"kind": "music-video", "trackId": 1, "trackName": "x"})).is_none());
    }

    #[test]
    fn search_moves_on_until_something_has_songs() {
        let song = |id: &str| Found { artists: Vec::new(), tracks: vec![WebTrack { id: id.into(), ..got("Runaway", "Kanye West", 547.0) }] };
        let ye = || ArtistHit { name: "Kanye West".into(), ..Default::default() };
        let fails = || Err::<Found, String>("down".into());
        let nothing = || Ok(Found::default());
        let id = |f: Result<Found, String>| f.unwrap().tracks[0].id.clone();
        // the first one with songs wins, and nobody after it is asked
        assert_eq!(id(first_with_songs(&[&|| Ok(song("a")), &|| panic!("asked for nothing")])), "a");
        // failing and finding nothing both move on
        assert_eq!(id(first_with_songs(&[&fails, &|| Ok(song("b"))])), "b");
        assert_eq!(id(first_with_songs(&[&nothing, &fails, &|| Ok(song("c"))])), "c");
        // an artist found on the way isn't lost
        let f = first_with_songs(&[&|| Ok(Found { artists: vec![ye()], tracks: Vec::new() }), &|| Ok(song("d"))]).unwrap();
        assert_eq!((f.artists[0].name.as_str(), f.tracks[0].id.as_str()), ("Kanye West", "d"));
        // nothing anywhere is an empty answer, everything down is an error
        assert!(first_with_songs(&[&fails, &nothing]).unwrap().tracks.is_empty());
        assert!(first_with_songs(&[&fails, &fails]).is_err());
    }

    #[test]
    fn primary_artists() {
        assert_eq!(primary_artist("Tyler, The Creator, Frank Ocean, Steve Lacy"), "Tyler, The Creator");
        assert_eq!(primary_artist("Daniel Caesar, Pharrell Williams"), "Daniel Caesar");
        assert_eq!(primary_artist("Jay-Z feat. Kanye West"), "Jay-Z");
        assert_eq!(primary_artist("Simon & Garfunkel"), "Simon");
        assert_eq!(primary_artist("Weezer"), "Weezer");
    }

    #[test]
    fn odd_letters_anywhere_in_a_name_are_fine() {
        assert_eq!(primary_artist("aaaaaaaaaaaaaaaaaɆ x b"), "aaaaaaaaaaaaaaaaaɆ");
        assert_eq!(primary_artist("İİİİ, Someone"), "İİİİ");
        // one slid along so it lands on every byte Sono might cut at
        for odd in ["Ɇ", "İ", "ẞ", "周", "🎧", "e\u{301}", "Ⱥ"] {
            for before in 0..40 {
                let name = format!("{}{odd}{odd}, Someone feat. {odd}", "a".repeat(before));
                assert_eq!(primary_artist(&name), format!("{}{odd}{odd}", "a".repeat(before)));
                version_tags(&name);
                confidence(&Want { title: name.clone(), artist: name.clone(), ..Default::default() }, &WebTrack { title: name.clone(), artist: name, ..Default::default() });
            }
        }
    }

    #[test]
    fn a_name_can_be_read_more_than_one_way() {
        let named = |title: &str, artist: &str| readings(&Want { title: title.into(), artist: artist.into(), ..Default::default() }).into_iter().map(|r| (r.artist, r.title)).collect::<Vec<_>>();
        let is = |a: &str, t: &str| (a.to_string(), t.to_string());
        assert_eq!(named("One Last Breath", "Creed")[0], is("Creed", "One Last Breath"));
        assert_eq!(named("One Last Breath", "CreedVEVO")[0], is("Creed", "One Last Breath"));
        assert_eq!(named("One Last Breath", "Creed - Topic")[0], is("Creed", "One Last Breath"));
        // no artist given: the title says who
        assert_eq!(named("Creed - One Last Breath (Official Video)", "")[0], is("Creed", "One Last Breath"));
        // somebody's channel, not the artist
        assert!(named("Creed - One Last Breath", "RockLyrics4U").contains(&is("Creed", "One Last Breath")));
        assert!(named("One Last Breath - Creed", "RockLyrics4U").contains(&is("Creed", "One Last Breath")));
        // the wrong way round
        assert!(named("Creed", "One Last Breath").contains(&is("Creed", "One Last Breath")));
        // the artist again in the title
        assert_eq!(named("What I've Done - Linkin Park", "Linkin Park")[0], is("Linkin Park", "What I've Done"));
    }

    #[test]
    fn one_recording_under_many_names() {
        for (a, b) in [
            ("One Last Breath", "One Last Breath (Remastered 2025)"),
            ("Levitating", "Levitating (feat. DaBaby)"),
            ("Levitating", "Levitating ft. DaBaby"),
            ("Take On Me", "Take on Me - 2015 Remaster"),
            ("Poker Face", "Poker Face [Official Music Video]"),
        ] {
            assert_eq!(recording_key(a), recording_key(b), "{a} / {b}");
        }
        for (a, b) in [
            ("Hysteria", "Hysteria (Live from Wembley)"),
            ("Another Brick in the Wall (Part 1)", "Another Brick in the Wall (Part 2)"),
            ("Cold Heart", "Cold Heart (PNAU Remix)"),
            ("Nights", "Nights - Live at Coachella"),
            ("Alright", "Alright (Official Sped Up Audio)"),
        ] {
            assert_ne!(recording_key(a), recording_key(b), "{a} / {b}");
        }
        assert!(same_recording(("The Kid LAROI, Justin Bieber", 141.0), ("Justin Bieber, The Kid LAROI", 142.0)));
        assert!(same_recording(("Creed", 0.0), ("Creed", 238.0)));
        assert!(!same_recording(("Creed", 238.0), ("Creed", 308.0)));
        assert!(!same_recording(("Creed", 238.0), ("Astiyan", 238.0)));
        assert!(!same_recording(("", 238.0), ("Creed", 238.0)), "nobody knows whose it is");
    }

    #[test]
    fn versions() {
        assert!(version_tags("Buddy Holly").is_empty());
        assert!(version_tags("Say It Ain't So - Remastered 2004").is_empty());
        assert!(version_tags("Redbone (Radio Edit)").is_empty());
        assert_eq!(version_tags("Flashing Lights (DROPWIZZ FLIP)"), vec!["remix"]);
        assert_eq!(version_tags("MAMA (Dujak Remix)"), vec!["remix"]);
        assert_eq!(version_tags("Nights - Live at Coachella"), vec!["live"]);
        assert_eq!(version_tags("Island in the Sun (Acoustic Cover)"), vec!["acoustic", "cover"]);
        assert_eq!(version_tags("Alright (sped up)"), vec!["sped up"]);
        assert_eq!(version_tags("Strobe (Club Mix)"), vec!["remix"]);
        assert!(version_tags("Strobe (Original Mix)").is_empty());
    }

    fn got(title: &str, artist: &str, duration: f64) -> WebTrack {
        WebTrack { id: format!("x:{title}"), title: title.into(), artist: artist.into(), duration, ..Default::default() }
    }

    fn want(title: &str, artist: &str, duration: f64) -> Want {
        Want { title: title.into(), artist: artist.into(), duration, ..Default::default() }
    }

    #[test]
    fn confident_matches() {
        let w = want("911 / Mr. Lonely (feat. Frank Ocean & Steve Lacy)", "Tyler, The Creator, Frank Ocean, Steve Lacy", 255.0);
        assert!(confidence(&w, &got("911 / Mr. Lonely", "Tyler, The Creator", 255.0)) >= SURE);
        let w = want("Alright", "Kendrick Lamar", 219.0);
        assert!(confidence(&w, &got("Alright", "Kendrick Lamar", 219.0)) >= SURE);
        assert!(confidence(&w, &got("ALRIGHT!", "kendrick lamar", 222.0)) >= SURE, "case, punctuation, a few seconds");
        assert!(confidence(&w, &got("Alright", "Some Uploader", 219.0)) < MAYBE, "same name, different artist");
        assert!(confidence(&w, &got("Alright (Remix)", "Kendrick Lamar", 230.0)) < SURE, "a remix isn't the song");
        assert!(confidence(&w, &got("Alright", "Kendrick Lamar", 420.0)) < SURE, "far too long: some other version");
        assert!(confidence(&w, &got("Alright Now", "Free", 330.0)) < MAYBE);
        let isrc = Want { isrc: Some("USUM71502498".into()), ..want("x", "y", 0.0) };
        assert_eq!(confidence(&isrc, &WebTrack { isrc: Some("usum71502498".into()), ..got("Alright", "Kendrick Lamar", 0.0) }), 1.0);
        // a remix asked for finds the remix
        let w = want("Moonlight (Dujak Remix)", "Kali Uchis", 0.0);
        assert!(confidence(&w, &got("Moonlight (Dujak Remix)", "Kali Uchis", 0.0)) >= SURE);
        assert!(confidence(&w, &got("Moonlight", "Kali Uchis", 0.0)) < confidence(&w, &got("Moonlight (Dujak Remix)", "Kali Uchis", 0.0)));
        // composer-vs-singer exact runtime override on multi-word title (strictly below proper credit)
        let ost = want("Paniyon Sa", "Atif Aslam", 233.0);
        let composer_sc = confidence(&ost, &got("Paniyon Sa", "Rochak Kohli", 233.0));
        let singer_sc = confidence(&ost, &got("Paniyon Sa", "Atif Aslam", 233.0));
        assert!(composer_sc >= crate::online::FREE_SURE && composer_sc < singer_sc);
        assert!(confidence(&ost, &got("Paniyon Sa", "Rochak Kohli", 245.0)) < MAYBE);
        assert!(confidence(&ost, &got("Paniyon Sa (Remix)", "Rochak Kohli", 233.0)) < MAYBE);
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
        assert_eq!((t.id.as_str(), t.stream.as_str()), ("audius:1", "https://audius/1"), "plays the free copy");
        assert_eq!((t.title.as_str(), t.artist.as_str()), ("Buddy Holly", "Weezer"));
        assert!(t.canonical && !t.preview);
        assert_eq!(t.plays, Some(812345));
    }

    #[test]
    fn resolving_leaves_ordinary_links_alone() {
        assert_eq!(resolve_stream("https://x/y.mp3").unwrap(), "https://x/y.mp3");
    }

    fn on_album(titles: &[&str]) -> Vec<WebTrack> {
        titles.iter().enumerate().map(|(i, t)| WebTrack { id: format!("deezer:{i}"), title: t.to_string(), artist: "Weezer".into(), duration: 180.0, preview: true, canonical: true, ..Default::default() }).collect()
    }

    #[test]
    fn an_album_has_all_its_songs_in_order() {
        let about = serde_json::json!({"id": 287798, "title": "Pinkerton", "cover_xl": "https://x/cover.jpg"});
        let songs = serde_json::json!({"data": [
            {"id": 1, "title": "Tired Of Sex", "duration": 181, "readable": false, "artist": {"name": "Weezer"}},
            {"id": 2, "title": "Getchoo", "duration": 172, "readable": true, "artist": {"name": "Weezer"}},
        ]});
        let list = album_tracks(&about, &songs);
        assert_eq!(list.iter().map(|t| t.title.as_str()).collect::<Vec<_>>(), ["Tired Of Sex", "Getchoo"], "also the one not played here");
        assert!(list.iter().all(|t| t.album == "Pinkerton" && t.art.as_deref() == Some("https://x/cover.jpg")));
    }

    #[test]
    fn a_free_copy_keeps_its_place_on_the_album() {
        let free = WebTrack { id: "audius:9".into(), stream: "https://a/9".into(), title: "el scorcho".into(), artist: "Weezer".into(), duration: 181.0, ..Default::default() };
        let list = with_known(on_album(&["Tired of Sex", "El Scorcho", "Butterfly"]), &[free]);
        assert_eq!(list.iter().map(|t| t.id.as_str()).collect::<Vec<_>>(), ["deezer:0", "audius:9", "deezer:2"]);
        assert_eq!(list[1].title, "El Scorcho");
    }

    #[test]
    fn the_right_album_is_the_one_with_the_songs() {
        let found = |v: &[(&str, &str, &str)]| v.iter().map(|(a, b, c)| (a.to_string(), b.to_string(), c.to_string())).collect::<Vec<_>>();
        let likely = likely_albums(
            found(&[("1", "Weezer (Green Album)", "Weezer"), ("2", "Weezer (Blue Album)", "Weezer"), ("3", "Weezer", "Molotov Cocktail Piano"), ("4", "Pinkerton", "Weezer")]),
            "Weezer",
            "Weezer",
        );
        assert_eq!(likely.iter().map(|l| l.0.as_str()).collect::<Vec<_>>(), ["1", "2"]);
        let get = |id: &str| Ok(if id == "1" { on_album(&["Hash Pipe", "Photograph"]) } else { on_album(&["My Name Is Jonas", "Buddy Holly", "Holiday"]) });
        let known = on_album(&["Buddy Holly", "Holiday"]);
        assert_eq!(best_album(likely.clone(), &known, get).unwrap().unwrap().len(), 3);
        // none of the songs are on it: not the album
        assert_eq!(best_album(likely, &on_album(&["Beverly Hills"]), get).unwrap(), None);
    }

    #[test]
    fn albums_come_with_their_song_counts() {
        let ours = serde_json::json!({"title": "Pinkerton", "artist": "Weezer", "count": 10, "year": 1996, "cover": "https://x/c.jpg", "deezer": 287798, "from": ["Deezer", "Discogs"]});
        let a = album_hit(&ours).unwrap();
        assert_eq!((a.count, a.year, a.id.as_deref(), a.art.as_deref()), (Some(10), Some(1996), Some("deezer:287798"), Some("https://x/c.jpg")));
        let deezers = serde_json::json!({"id": 287798, "title": "Pinkerton", "nb_tracks": 10, "cover": "https://api.deezer.com/album/287798/image", "cover_xl": "https://x/xl.jpg", "artist": {"name": "Weezer"}});
        let b = album_hit(&deezers).unwrap();
        assert_eq!((b.artist.as_str(), b.count, b.id.as_deref(), b.art.as_deref()), ("Weezer", Some(10), Some("deezer:287798"), Some("https://x/xl.jpg")));
        // only somewhere that doesn't count songs: no made-up number
        assert_eq!(album_hit(&serde_json::json!({"title": "X", "artist": "Y", "count": 0, "deezer": null})).map(|a| (a.count, a.id)), Some((None, None)));
    }

    #[test]
    fn songs_say_which_place_they_came_from() {
        let from = |v: serde_json::Value| track(&v).unwrap().id;
        assert_eq!(from(serde_json::json!({"id": 5, "title": "A", "src": "itunes", "artist": {"name": "B"}})), "itunes:5");
        assert_eq!(from(serde_json::json!({"id": "9-1", "title": "A", "src": "discogs", "artist": {"name": "B"}})), "discogs:9-1");
        assert_eq!(from(serde_json::json!({"id": 5, "title": "A", "artist": {"name": "B"}})), "deezer:5");
    }
}

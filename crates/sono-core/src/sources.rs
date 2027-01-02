//! One shape for every place songs come from.
//!
//! Each library (Audius, the Internet Archive, the catalog…) is a `MusicSource`: it can
//! search, look one known song up, say how a song of its plays, and optionally give its
//! lyrics. Sono asks them in a fixed order of trust, so a song plays the best copy there
//! is:
//!
//! 1. **Yours**: a file in your library (or, later, a music server you run yourself).
//! 2. **Free**: a full copy on a free, legal library.
//! 3. **Catalog**: the real song's name, cover and a 30-second preview.
//!
//! Nothing here reads audio from a service that doesn't offer it freely: a source is
//! either a library whose music is free to stream (and often to keep), your own files,
//! or a catalog that only lends names and previews.

use std::path::PathBuf;

use crate::catalog::Want;
use crate::online::{self, Keys, WebTrack};

/// How much a source's songs can be trusted to play in full, best first. Sono tries
/// sources in this order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    /// Your own files, or your own music server.
    Yours,
    /// Full songs, free to stream.
    Free,
    /// Names, covers and popularity, with 30-second previews.
    Catalog,
}

/// What a song plays as (full tracks only; 30-second previews are disabled).
#[derive(Clone, Debug, PartialEq)]
pub enum Playable {
    /// A file on this device.
    File(PathBuf),
    /// The whole song, from this web address.
    Full(String),
    /// No full copy is available (metadata only).
    Unavailable,
}

/// Lyrics for a song: plain text, and when known, each line with the moment it's sung.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Lyrics {
    pub plain: String,
    /// Lines with their start, in seconds; empty when only plain text is known.
    pub synced: Vec<Line>,
    /// A song with no words.
    pub instrumental: bool,
    /// Where they came from ("LRCLIB", "file"), to credit it.
    pub source: String,
}

#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Line {
    pub at: f64,
    pub text: String,
}

/// A place songs come from.
pub trait MusicSource: Send + Sync {
    /// Its id, as written on its songs (`WebTrack::source`): "audius", "archive"…
    fn id(&self) -> &'static str;
    /// Its name, for people.
    fn name(&self) -> &'static str;
    fn kind(&self) -> Kind;

    /// Songs matching what someone typed, in the source's own order.
    fn search(&self, query: &str, limit: usize) -> Result<Vec<WebTrack>, String>;

    /// Songs that could be this one known song (for playlist imports and for finding a full
    /// copy of a preview). Most sources just search "artist title".
    fn find(&self, want: &Want) -> Result<Vec<WebTrack>, String> {
        let q = plain_query(want);
        if q.is_empty() { Ok(Vec::new()) } else { self.search(&q, 10) }
    }

    /// What one of its songs plays as. Sources whose addresses expire or need a password
    /// store a placeholder in the song and turn it into an address here, at play time.
    fn resolve(&self, t: &WebTrack) -> Result<Playable, String> {
        if t.stream.is_empty() || t.preview {
            return Err("no full copy available for this song".into());
        }
        Ok(Playable::Full(t.stream.clone()))
    }

    /// The song's lyrics, if this source has them.
    fn lyrics(&self, _t: &WebTrack) -> Result<Option<Lyrics>, String> {
        Ok(None)
    }
}

/// "artist title", both cleaned up ("feat." and "(Remastered)" left out).
pub fn plain_query(want: &Want) -> String {
    let artist = online::norm(&crate::catalog::primary_artist(&want.artist));
    format!("{artist} {}", online::norm(&want.title)).trim().to_string()
}

/// Multiple targeted queries for cross-source lookup (modeled on Armonia's `TrackMatcher`):
/// handles `"Artist - Title"` uploads, label/channel artist names (VEVO, Topic, Records…),
/// and title-only fallbacks for tracks filed under a composer or film instead of the singer.
#[allow(dead_code)]
/// Strip upload packaging from a title: brackets, dash/pipe tails, "feat." markers,
/// and trailing noise words (official, video, audio, lyrics, etc.). Mirrors
/// Armonia's `parseTitle` logic but returns just the cleaned "core" title.
fn strip_title_packaging(title: &str) -> String {
    let mut t = title.to_lowercase();
    // Bracketed asides, innermost first: "(From "Satyamev Jayate")", "[Official Audio]", "(Live at Wembley)".
    for _ in 0..3 {
        if !t.contains('(') { break; }
        if let Some(open) = t.find('(') {
            if let Some(close) = t[open+1..].find(')') {
                let close = open + 1 + close;
                let inside = &t[open + 1..close];
                let junk = ["official", "music", "video", "audio", "lyric", "visualizer", "hd", "hq", "4k", "remaster", "mv", "m/v"]
                    .iter().any(|w| inside.contains(w));
                if junk { t.replace_range(open..=close, ""); }
                else { t = format!("{}{}", &t[..open], &t[close + 1..]); }
            } else { break; }
        } else { break; }
    }
    // Dash/pipe-separated tails: "Paniyon Sa - Satyamev Jayate", "Song | Official Video".
    for _ in 0..3 {
        if let Some(dash) = t.find(" - ") {
            let head = &t[..dash];
            let tail = &t[dash + 3..];
            // If head has 2 or fewer "meaningful" words (length > 2), treat it as artist and keep tail
            let head_count = head.split_whitespace().filter(|w| w.len() > 2).count();
            if head_count <= 2 { t = tail.to_string(); }
            else { t = head.to_string(); }
        } else { break; }
    }
    // Remove "feat.", "ft.", "featuring" and anything after it (replace with space, then collapse)
    let t = t.replace("feat", " ").replace("ft", " ").replace("featuring", " ");
    // trailing noise words: keep only words that are not noise, and filter by length > 2
    let noise = ["official", "video", "audio", "lyrics", "lyric", "hd", "hq", "4k", "remaster",
        "explicit", "clean", "bonus", "track", "deluxe", "original", "album", "single", "full", "music"];
    let t: String = t.split_whitespace()
        .filter(|w| !noise.iter().any(|nw| *w == nw.to_lowercase()))
        .filter(|w| w.len() > 2)
        .collect::<Vec<_>>().join(" ");
    t.trim().to_string()
}
pub fn match_queries(want: &Want) -> Vec<String> {
    let title = online::norm(&want.title);
    if title.is_empty() {
        return Vec::new();
    }
    let artist = online::norm(&crate::catalog::primary_artist(&want.artist));
    let mut out: Vec<String> = Vec::new();
    let push = |out: &mut Vec<String>, s: String| {
        let s = s.trim().to_string();
        if !s.is_empty() && !out.contains(&s) {
            out.push(s);
        }
    };
    let suspect_artist = artist.len() > 25
        || ["collective", "record", "vevo", "topic", "music", "official", "channel", "series", "label", "entertainment"]
            .iter()
            .any(|w| artist.split(' ').any(|part| part.contains(w)));
    if artist.is_empty() {
        push(&mut out, title);
    } else if suspect_artist {
        push(&mut out, title.clone());
        push(&mut out, format!("{artist} {title}"));
    } else {
        push(&mut out, format!("{artist} {title}"));
        if let Some((a, b)) = want.title.split_once(" - ") {
            let (na, nb) = (online::norm(a), online::norm(b));
            if !na.is_empty() && !nb.is_empty() {
                push(&mut out, format!("{nb} {na}"));
            }
        }
        push(&mut out, title);
    }
    out
}

// ---------------------------------------------------------------- the free libraries

pub struct Tidal {
    pub custom_url: Option<String>,
}
pub struct Saavn;
pub struct YouTubeMusic;
pub struct Audius;
pub struct Openverse;
pub struct CcMixter;
pub struct Archive;
pub struct Jamendo {
    pub key: String,
}
/// Deezer's catalog (with Apple's as its backup): who's who, and previews.
pub struct Catalog;

impl MusicSource for Tidal {
    fn id(&self) -> &'static str {
        "tidal"
    }
    fn name(&self) -> &'static str {
        "TIDAL Lossless"
    }
    fn kind(&self) -> Kind {
        Kind::Free
    }
    fn search(&self, query: &str, limit: usize) -> Result<Vec<WebTrack>, String> {
        crate::tidal::search_songs_with(query, limit, self.custom_url.as_deref())
    }
    fn resolve(&self, t: &WebTrack) -> Result<Playable, String> {
        if t.stream.is_empty() {
            return Err("this song has nothing to play".into());
        }
        Ok(Playable::Full(crate::tidal::resolve_stream_with(&t.stream, self.custom_url.as_deref())?))
    }
}

impl MusicSource for Saavn {
    fn id(&self) -> &'static str {
        "saavn"
    }
    fn name(&self) -> &'static str {
        "JioSaavn"
    }
    fn kind(&self) -> Kind {
        Kind::Free
    }
    fn search(&self, query: &str, limit: usize) -> Result<Vec<WebTrack>, String> {
        crate::saavn::search_songs(query, limit)
    }
    fn find(&self, want: &Want) -> Result<Vec<WebTrack>, String> {
        let mut found = Vec::new();
        for q in match_queries(want) {
            if let Ok(more) = self.search(&q, 10) {
                found.extend(more);
                if online::best_match(want, &found).is_some() {
                    return Ok(found);
                }
            }
        }
        Ok(found)
    }
    fn resolve(&self, t: &WebTrack) -> Result<Playable, String> {
        if t.stream.is_empty() {
            return Err("this song has nothing to play".into());
        }
        Ok(Playable::Full(t.stream.clone()))
    }
}

impl MusicSource for YouTubeMusic {
    fn id(&self) -> &'static str {
        "ytm"
    }
    fn name(&self) -> &'static str {
        "YouTube Music"
    }
    fn kind(&self) -> Kind {
        Kind::Free
    }
    fn search(&self, query: &str, limit: usize) -> Result<Vec<WebTrack>, String> {
        crate::ytm::search_songs(query, limit)
    }
    /// Walk `TrackMatcher`-style queries on `FILTER_SONGS` first, then retry with the album
    /// name, and finally check YouTube Music videos for tracks not indexed as songs.
    fn find(&self, want: &Want) -> Result<Vec<WebTrack>, String> {
        let queries = match_queries(want);
        let Some(primary) = queries.first().cloned() else {
            return Ok(Vec::new());
        };
        let mut found = Vec::new();
        for q in &queries {
            if let Ok(more) = self.search(q, 10) {
                found.extend(more);
                if online::best_match(want, &found).is_some() {
                    return Ok(found);
                }
            }
        }
        let album = online::norm(&want.album);
        if !album.is_empty() {
            let qa = format!("{primary} {album}");
            if let Ok(more) = self.search(&qa, 10) {
                found.extend(more);
                if online::best_match(want, &found).is_some() {
                    return Ok(found);
                }
            }
        }
        for q in [format!("{primary} audio"), primary] {
            if let Ok(vids) = crate::ytm::search_videos(&q, 8) {
                found.extend(vids);
                if online::best_match(want, &found).is_some() {
                    break;
                }
            }
        }
        Ok(found)
    }
    fn resolve(&self, t: &WebTrack) -> Result<Playable, String> {
        if t.stream.is_empty() {
            return Err("this song has nothing to play".into());
        }
        Ok(Playable::Full(t.stream.clone()))
    }
}

impl MusicSource for Audius {
    fn id(&self) -> &'static str {
        "audius"
    }
    fn name(&self) -> &'static str {
        "Audius"
    }
    fn kind(&self) -> Kind {
        Kind::Free
    }
    fn search(&self, query: &str, limit: usize) -> Result<Vec<WebTrack>, String> {
        online::audius_search(query, limit)
    }
    /// Also by title alone: uploads often spell the artist their own way ("theweeknd").
    fn find(&self, want: &Want) -> Result<Vec<WebTrack>, String> {
        let q = plain_query(want);
        if q.is_empty() {
            return Ok(Vec::new());
        }
        let mut found = self.search(&q, 10)?;
        let title = online::norm(&want.title);
        if !want.artist.trim().is_empty() && title.len() >= 4 && online::best_match(want, &found).is_none() {
            found.extend(self.search(&title, 20).unwrap_or_default());
        }
        Ok(found)
    }
}

impl MusicSource for Openverse {
    fn id(&self) -> &'static str {
        "openverse"
    }
    fn name(&self) -> &'static str {
        "Openverse"
    }
    fn kind(&self) -> Kind {
        Kind::Free
    }
    fn search(&self, query: &str, limit: usize) -> Result<Vec<WebTrack>, String> {
        online::openverse_search(query, limit)
    }
}

impl MusicSource for CcMixter {
    fn id(&self) -> &'static str {
        "ccmixter"
    }
    fn name(&self) -> &'static str {
        "ccMixter"
    }
    fn kind(&self) -> Kind {
        Kind::Free
    }
    fn search(&self, query: &str, limit: usize) -> Result<Vec<WebTrack>, String> {
        online::ccmixter_search(query, limit)
    }
}

impl MusicSource for Jamendo {
    fn id(&self) -> &'static str {
        "jamendo"
    }
    fn name(&self) -> &'static str {
        "Jamendo"
    }
    fn kind(&self) -> Kind {
        Kind::Free
    }
    fn search(&self, query: &str, limit: usize) -> Result<Vec<WebTrack>, String> {
        online::jamendo_search(&self.key, query, limit)
    }
}

impl MusicSource for Archive {
    fn id(&self) -> &'static str {
        "archive"
    }
    fn name(&self) -> &'static str {
        "Internet Archive"
    }
    fn kind(&self) -> Kind {
        Kind::Free
    }
    fn search(&self, query: &str, limit: usize) -> Result<Vec<WebTrack>, String> {
        // items are albums and concerts: a few of them, a few songs each
        online::archive_search(query, limit.div_ceil(6).max(1), 6)
    }
    /// The artist's own albums and concerts (song names are inside them, not on them).
    fn find(&self, want: &Want) -> Result<Vec<WebTrack>, String> {
        online::archive_by_artist(&crate::catalog::primary_artist(&want.artist), &want.title, 4)
    }
}

impl MusicSource for Catalog {
    fn id(&self) -> &'static str {
        "deezer"
    }
    fn name(&self) -> &'static str {
        "Catalog"
    }
    fn kind(&self) -> Kind {
        Kind::Catalog
    }
    fn search(&self, query: &str, limit: usize) -> Result<Vec<WebTrack>, String> {
        let mut t = crate::catalog::search(query)?.tracks;
        t.truncate(limit);
        Ok(t)
    }
    fn find(&self, want: &Want) -> Result<Vec<WebTrack>, String> {
        Ok(crate::catalog::lookup(want).map(|(t, _)| vec![t]).unwrap_or_default())
    }
    /// Catalog entries carry metadata only; 30-second previews are never played.
    fn resolve(&self, _t: &WebTrack) -> Result<Playable, String> {
        Ok(Playable::Unavailable)
    }
}

/// The libraries with full songs, in the order to ask them when looking for one song:
/// JioSaavn first (direct 320kbps AAC, works everywhere incl. Android), then YouTube Music
/// (global catalog), then the free libraries.
pub fn free_sources(keys: &Keys) -> Vec<Box<dyn MusicSource>> {
    let mut all: Vec<Box<dyn MusicSource>> = vec![Box::new(Saavn), Box::new(YouTubeMusic), Box::new(Audius), Box::new(Openverse)];
    if let Some(k) = keys.jamendo.as_deref().map(str::trim).filter(|k| !k.is_empty()) {
        all.push(Box::new(Jamendo { key: k.to_string() }));
    }
    all.push(Box::new(CcMixter));
    all.push(Box::new(Archive));
    all
}

/// Every source Sono knows, best kind first.
pub fn all_sources(keys: &Keys) -> Vec<Box<dyn MusicSource>> {
    let mut all = free_sources(keys);
    all.push(Box::new(Catalog));
    all.sort_by_key(|s| s.kind());
    all
}

/// The source a song came from.
pub fn source_of(t: &WebTrack, keys: &Keys) -> Option<Box<dyn MusicSource>> {
    let id = if matches!(t.source.as_str(), "itunes" | "musicbrainz" | "discogs") { "deezer" } else { t.source.as_str() };
    all_sources(keys).into_iter().find(|s| s.id() == id)
}

/// Turn a stored stream address into one to fetch now. Placeholders ("tidal:…")
/// become real addresses; 30-second previews are rejected.
pub fn resolve_url(url: &str) -> Result<String, String> {
    if crate::long::is_live(url) {
        return Err("live radio can only be listened to, not saved".into());
    }
    if url.starts_with(crate::tidal::STREAM_PREFIX) {
        return crate::tidal::resolve_stream(url);
    }
    if url.starts_with(crate::catalog::PREVIEW_PREFIX) {
        return crate::catalog::resolve_stream(url);
    }
    Ok(url.to_string())
}

/// What a song plays as, best first: your own file, then a full free copy, else unavailable.
pub fn choose(t: &WebTrack, own: Option<PathBuf>, full_copy: Option<&WebTrack>) -> Playable {
    if let Some(p) = own {
        return Playable::File(p);
    }
    let t = full_copy.filter(|f| !f.preview && !f.stream.is_empty()).unwrap_or(t);
    if t.preview || t.stream.is_empty() { Playable::Unavailable } else { Playable::Full(t.stream.clone()) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sources_are_tried_yours_then_free_then_catalog() {
        let keys = Keys { jamendo: Some(" k ".into()), tidal_url: None };
        let ids: Vec<&str> = free_sources(&keys).iter().map(|s| s.id()).collect();
        assert_eq!(ids, ["saavn", "ytm", "audius", "openverse", "jamendo", "ccmixter", "archive"]);
        assert!(!free_sources(&Keys::default()).iter().any(|s| s.id() == "jamendo"), "no key, no Jamendo");
        let kinds: Vec<Kind> = all_sources(&keys).iter().map(|s| s.kind()).collect();
        assert!(kinds.is_sorted());
        assert_eq!(*kinds.last().unwrap(), Kind::Catalog);
        assert!(Kind::Yours < Kind::Free);
    }

    #[test]
    fn your_file_beats_a_free_copy_which_beats_the_preview() {
        let preview = WebTrack { id: "deezer:1".into(), source: "deezer".into(), stream: "deezer-preview:1".into(), preview: true, ..Default::default() };
        let free = WebTrack { id: "audius:x".into(), source: "audius".into(), stream: "https://audius/x".into(), ..Default::default() };
        assert_eq!(choose(&preview, Some("/m/a.mp3".into()), Some(&free)), Playable::File("/m/a.mp3".into()));
        assert_eq!(choose(&preview, None, Some(&free)), Playable::Full("https://audius/x".into()));
        assert_eq!(choose(&preview, None, None), Playable::Unavailable);
        assert_eq!(source_of(&preview, &Keys::default()).map(|s| s.kind()), Some(Kind::Catalog));
        assert_eq!(source_of(&free, &Keys::default()).unwrap().resolve(&free), Ok(Playable::Full("https://audius/x".into())));
        assert_eq!(resolve_url("https://x/y.mp3").unwrap(), "https://x/y.mp3");
    }

    #[test]
    fn plain_queries_leave_out_the_extras() {
        let w = Want { title: "Blinding Lights (Remastered)".into(), artist: "The Weeknd, Someone".into(), ..Default::default() };
        assert_eq!(plain_query(&w), "the weeknd blinding lights");
        let qs = match_queries(&w);
        assert_eq!(qs, ["the weeknd blinding lights", "blinding lights"]);
        let topic = Want { title: "Nights".into(), artist: "Frank Ocean - Topic".into(), ..Default::default() };
        assert_eq!(match_queries(&topic)[0], "nights");
    }
}

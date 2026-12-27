//! Things to leave on: internet radio stations, and free mixes an hour or more long.
//!
//! Stations come from Radio Browser (radio-browser.info), a public list anyone can add to and
//! anyone may use, without a key. It asks two things of apps: say who's asking (Sono's user
//! agent does), and tell it when a station is played, which is how it knows what's popular
//! (`played`). Nothing about the listener is sent.
//!
//! The mixes are full uploads on Audius and the Internet Archive, by the people who made them.

use std::collections::HashSet;
use std::sync::Mutex;
use std::time::Duration;

use serde_json::Value;

use crate::long::{LIVE_PREFIX, LONG};
use crate::online::{self, WebTrack, enc, norm};

/// The list is on several servers that hold the same; the first that answers is kept to.
const SERVERS: &[&str] = &["https://de1.api.radio-browser.info", "https://fi1.api.radio-browser.info", "https://de2.api.radio-browser.info", "https://all.api.radio-browser.info"];
static SERVER: Mutex<Option<&'static str>> = Mutex::new(None);

fn ask(path: &str) -> Result<Value, String> {
    let known = *SERVER.lock().unwrap();
    let mut last = String::from("couldn't reach the radio list");
    for server in known.into_iter().chain(SERVERS.iter().copied().filter(|s| Some(*s) != known)) {
        let got = crate::net::get_within(&format!("{server}{path}"), &["Accept: application/json"], online::UA, Duration::from_secs(8));
        match got.and_then(|b| serde_json::from_slice(&b).map_err(|_| "the radio list answered with something unexpected".to_string())) {
            Ok(v) => {
                *SERVER.lock().unwrap() = Some(server);
                return Ok(v);
            }
            Err(e) => last = e,
        }
    }
    Err(last)
}

/// A station as something to play. None for one Sono can't: a video-style stream (HLS), a
/// format it doesn't know (what's listed as OGG is mostly Opus, which it can't read), or one that was down when it was last checked.
pub fn station(v: &Value) -> Option<WebTrack> {
    let text = |k: &str| v[k].as_str().unwrap_or_default().trim().to_string();
    let codec = text("codec").to_ascii_uppercase();
    if v["hls"].as_i64() == Some(1) || v["lastcheckok"].as_i64() == Some(0) || !matches!(codec.as_str(), "MP3" | "AAC" | "FLAC") {
        return None;
    }
    let bitrate = v["bitrate"].as_u64().unwrap_or(0);
    // (AAC this small keeps its high notes in a way Sono can't read: it would sound muffled)
    if codec == "AAC" && (1..=64).contains(&bitrate) {
        return None;
    }
    let id = text("stationuuid");
    let name = text("name").replace("__", " ").split_whitespace().collect::<Vec<_>>().join(" ");
    let name = name.trim_matches(|c: char| c.is_whitespace() || "-_#*<>|=~.,".contains(c)).to_string();
    let url = address(text("url"), text("url_resolved"));
    // (some list every kind of music there is as their name, to turn up in every search)
    let stuffed = name.chars().count() > 60 && name.matches([',', '|', '/']).count() >= 3;
    // (video-style streams aren't always marked as one)
    let video = url.split('?').next().is_some_and(|u| u.ends_with(".m3u8"));
    if id.is_empty() || name.is_empty() || stuffed || video || !(url.starts_with("https://") || url.starts_with("http://")) {
        return None;
    }
    let tags: Vec<String> = text("tags").split(',').map(|t| t.trim().to_string()).filter(|t| !t.is_empty() && t.chars().count() <= 24).collect();
    let mut about: Vec<String> = tags.iter().take(2).cloned().collect();
    let country = text("country");
    about.extend(Some(country.trim_start_matches("The ").replace("United States Of America", "United States").replace("Republic Of Korea", "South Korea")).filter(|c| !c.is_empty()));
    Some(WebTrack {
        id: format!("radio:{id}"),
        source: "radio".into(),
        title: name,
        artist: if about.is_empty() { "Live radio".into() } else { about.join(" · ") },
        album: "Live radio".into(),
        art: Some(text("favicon")).filter(|a| a.starts_with("http")),
        stream: format!("{LIVE_PREFIX}{url}"),
        page: Some(text("homepage")).filter(|p| p.starts_with("https://")),
        genre: tags.into_iter().next(),
        plays: v["clickcount"].as_u64(),
        quality: (bitrate > 0).then(|| format!("{bitrate} kbps")),
        ..Default::default()
    })
}

/// Where a station really plays. The list follows its links to the end (`resolved`), but some
/// stations end at an address that's only good for a while; those are asked anew each time.
/// A link to a playlist file isn't sound, so then the end it is.
fn address(url: String, resolved: String) -> String {
    let path = url.split('?').next().unwrap_or_default().to_ascii_lowercase();
    let playlist = [".pls", ".m3u", ".m3u8", ".asx", ".xspf"].iter().any(|e| path.ends_with(e));
    let passing = resolved.split_once('?').is_some_and(|(_, q)| q.len() > 40);
    if resolved.is_empty() || (passing && !playlist && url.starts_with("http")) { url } else { resolved }
}

/// Stations, each once: the same one is often listed at several qualities.
fn stations_in(lists: &[Value], limit: usize) -> Vec<WebTrack> {
    let mut seen = HashSet::new();
    lists
        .iter()
        .filter_map(Value::as_array)
        .flatten()
        .filter_map(station)
        .filter(|t| seen.insert(t.id.clone()) && seen.insert(format!("{}\u{1}", norm(&t.title))) && seen.insert(t.stream.clone()))
        .take(limit)
        .collect()
}

const PICK: &str = "hidebroken=true&order=clickcount&reverse=true";

/// The stations people listen to most right now.
pub fn popular(limit: usize) -> Result<Vec<WebTrack>, String> {
    let v = ask(&format!("/json/stations/search?{PICK}&limit={}", limit * 3))?;
    Ok(stations_in(&[v], limit))
}

/// Stations with these words in their name, then ones that play that kind of music.
pub fn stations(query: &str, limit: usize) -> Result<Vec<WebTrack>, String> {
    let words = station_words(query);
    if words.chars().count() < 2 {
        return Ok(Vec::new());
    }
    let ask_for = |by: &str, what: &str| ask(&format!("/json/stations/search?{by}={}&{PICK}&limit={}", enc(what), limit * 3));
    let (named, tagged) = std::thread::scope(|s| {
        let named = s.spawn(|| ask_for("name", &words));
        let tagged = ask_for("tag", genre_tag(&words));
        (named.join().unwrap_or_else(|_| Err("crashed".into())), tagged)
    });
    match (named, tagged) {
        (Err(e), Err(_)) => Err(e),
        (a, b) => {
            let l = stations_in(&[a.unwrap_or_default(), b.unwrap_or_default()], limit);
            match kind(query).filter(|_| l.is_empty()) {
                Some(kind) => Ok(stations_in(&[ask_for("tag", &kind)?], limit)),
                None => Ok(l),
            }
        }
    }
}

/// The kind of music a longer search names, when no station goes by all of it: "chill lofi
/// music for deep sleep" is after lofi. Only words that are surely that, or every song's name
/// would turn up stations.
fn kind(query: &str) -> Option<String> {
    const KINDS: &[&str] = &[
        "lofi", "jazz", "classical", "ambient", "techno", "house", "trance", "reggae", "blues", "metal", "bollywood", "chillout", "chillhop", "synthwave", "vaporwave", "piano", "sleep",
        "meditation", "relax", "study", "workout", "chill",
    ];
    let words = mix_words(query);
    KINDS.iter().find(|k| words.iter().any(|w| w == *k)).map(|k| k.to_string())
}

/// Tell the list a station is being played.
pub fn played(id: &str) {
    if let Some(id) = id.strip_prefix("radio:") {
        let _ = ask(&format!("/json/url/{}", enc(id)));
    }
}

/// A search without the words that only say "a radio station".
fn station_words(query: &str) -> String {
    let words: Vec<&str> = query.split_whitespace().collect();
    let kept: Vec<&str> = words.iter().copied().filter(|w| !matches!(w.to_lowercase().as_str(), "radio" | "station" | "stations" | "live" | "online" | "music" | "stream")).collect();
    if kept.is_empty() { String::new() } else { kept.join(" ") }
}

/// The list's own word for a kind of music.
fn genre_tag(words: &str) -> &str {
    match words.to_lowercase().as_str() {
        "lo-fi" | "lo fi" | "chill lofi" | "chill lo-fi" => "lofi",
        "hiphop" | "hip-hop" => "hip hop",
        _ => words,
    }
}

// ---------------------------------------------------------------- long mixes

/// What a search for something long is about: "3 hours of chill lofi music for deep sleep"
/// is about "chill lofi deep sleep".
pub fn mix_words(query: &str) -> Vec<String> {
    const FILLER: &[&str] = &[
        "hour", "hours", "hr", "hrs", "h", "minute", "minutes", "min", "mins", "long", "full", "of", "for", "to", "the", "a", "an", "and", "with", "in", "on", "my", "music", "songs",
        "song", "mix", "mixes", "best", "playlist", "non", "stop", "nonstop", "sounds",
    ];
    let mut seen = HashSet::new();
    norm(query)
        .replace("lo fi", "lofi")
        .split_whitespace()
        .filter(|w| !FILLER.contains(w) && !w.chars().all(|c| c.is_ascii_digit()) && seen.insert(w.to_string()))
        .map(str::to_string)
        .collect()
}

/// Whether a mix is about these words: most of them are in its name, its artist's or its kind.
fn about(t: &WebTrack, words: &[String]) -> usize {
    let hay = format!("{} {} {} {}", norm(&t.title), norm(&t.artist), norm(&t.album), norm(t.genre.as_deref().unwrap_or_default())).replace("lo fi", "lofi");
    let hay: HashSet<&str> = hay.split_whitespace().collect();
    words.iter().filter(|w| hay.contains(w.as_str())).count()
}

/// The ones that are long, are music, and are about what was asked for; best first.
pub fn pick_mixes(found: Vec<WebTrack>, words: &[String], limit: usize) -> Vec<WebTrack> {
    const TALK: &[&str] = &["Podcasts", "Audiobooks", "Spoken Word", "Comedy"];
    let need = words.len().div_ceil(2).max(1);
    let mut seen = HashSet::new();
    let mut l: Vec<(usize, WebTrack)> = found
        .into_iter()
        .filter(|t| t.duration >= LONG && !t.genre.as_deref().is_some_and(|g| TALK.contains(&g)))
        .filter_map(|t| Some((about(&t, words), t)).filter(|(n, _)| *n >= need))
        .filter(|(_, t)| seen.insert(format!("{}\u{1}{}", norm(&t.title), norm(&t.artist))))
        .collect();
    l.sort_by_key(|(n, t)| (std::cmp::Reverse(*n), std::cmp::Reverse(t.plays.unwrap_or(0))));
    l.into_iter().map(|(_, t)| t).take(limit).collect()
}

/// What to ask Audius for. It only finds what has every word, which few mixes have of a long
/// search, so that's asked for two words at a time.
fn mix_searches(words: &[String]) -> Vec<String> {
    if words.len() <= 2 {
        let q = words.join(" ");
        return vec![q.clone(), format!("{q} mix")];
    }
    let words = &words[..words.len().min(4)];
    words.iter().enumerate().flat_map(|(i, a)| words[i + 1..].iter().map(move |b| format!("{a} {b}"))).collect()
}

/// Free mixes of 15 minutes and up that go with these words.
pub fn mixes(query: &str, limit: usize) -> Result<Vec<WebTrack>, String> {
    let words = mix_words(query);
    if words.is_empty() {
        return Ok(Vec::new());
    }
    let asks = mix_searches(&words);
    let lists: Vec<Result<Vec<WebTrack>, String>> = std::thread::scope(|s| {
        let mut jobs: Vec<_> = asks.iter().map(|q| s.spawn(|| online::audius_search(q, 100))).collect();
        jobs.push(s.spawn(|| online::archive_long(&words, 8)));
        jobs.into_iter().map(|j| j.join().unwrap_or_else(|_| Err("crashed".into()))).collect()
    });
    if let Some(Err(e)) = lists.iter().all(Result::is_err).then(|| lists[0].clone()) {
        return Err(e);
    }
    Ok(pick_mixes(lists.into_iter().flatten().flatten().collect(), &words, limit))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn raw(id: &str, name: &str, codec: &str) -> Value {
        json!({ "stationuuid": id, "name": name, "codec": codec, "url": "http://a/x.pls", "url_resolved": format!("http://a/{id}"), "hls": 0, "lastcheckok": 1,
            "tags": "lofi,chill beats,sleep", "country": "Nepal", "bitrate": 128, "clickcount": 90, "favicon": "", "homepage": "http://a" })
    }

    #[test]
    fn reads_stations() {
        let t = station(&raw("1", "  Lofi \n Kathmandu ", "MP3")).unwrap();
        assert_eq!((t.id.as_str(), t.title.as_str(), t.artist.as_str()), ("radio:1", "Lofi Kathmandu", "lofi · chill beats · Nepal"));
        assert_eq!((t.stream.as_str(), t.duration, t.downloadable), ("radio:http://a/1", 0.0, false));
        assert_eq!((t.art, t.page, t.quality.as_deref()), (None, None, Some("128 kbps")));
        assert!(station(&raw("2", "x", "AAC+")).is_none(), "would sound muffled");
        assert!(station(&raw("2", "x", "OGG")).is_none(), "mostly Opus");
        assert!(station(&raw("2", "", "MP3")).is_none());
        for (k, v) in [("hls", 1), ("lastcheckok", 0)] {
            let mut r = raw("2", "x", "MP3");
            r[k] = json!(v);
            assert!(station(&r).is_none(), "{k}");
        }
    }

    #[test]
    fn tidies_what_people_typed_into_the_list() {
        let name = |n: &str| station(&raw("1", n, "MP3")).map(|t| t.title);
        assert_eq!(name("__WORKOUT__ by rautemusik (rm.fm)").as_deref(), Some("WORKOUT by rautemusik (rm.fm)"));
        assert_eq!(name(">> *TOP 100* << || Pop, Rock, Dance, House, Techno, Trance, Electro, Hip-Hop, Rap"), None);
        let at = |u: &str, r: &str| address(u.into(), r.into());
        let passing = format!("http://a/s?token={}", "x".repeat(50));
        assert_eq!(at("http://a/s", &passing), "http://a/s");
        assert_eq!(at("http://a/s.pls", &passing), passing);
        assert_eq!(at("http://a/s.pls", "http://a/s?id=1"), "http://a/s?id=1");
    }

    #[test]
    fn a_station_is_listed_once() {
        let l = stations_in(&[json!([raw("1", "Lofi FM", "MP3"), raw("2", "LOFI fm", "AAC")]), json!([raw("1", "Lofi FM", "MP3"), raw("3", "Jazz", "MP3")])], 9);
        assert_eq!(l.iter().map(|t| t.id.as_str()).collect::<Vec<_>>(), ["radio:1", "radio:3"]);
        assert!(stations_in(&[Value::Null], 9).is_empty());
    }

    #[test]
    fn radio_is_played_never_downloaded() {
        let t = station(&raw("1", "x", "MP3")).unwrap();
        assert!(crate::sources::resolve_url(&t.stream).is_err());
        let to = std::env::temp_dir().join(format!("sono-radio-{}.mp3", std::process::id()));
        assert!(online::download(&t.stream, &to).is_err() && !to.exists());
    }

    #[test]
    fn knows_what_a_search_is_about() {
        assert_eq!(mix_words("3 hours of chill lofi music for deep sleep"), ["chill", "lofi", "deep", "sleep"]);
        assert_eq!(mix_words("Lo-Fi mix"), ["lofi"]);
        assert!(mix_words("10 hours").is_empty());
        assert_eq!(mix_searches(&mix_words("lofi for sleep")), ["lofi sleep", "lofi sleep mix"]);
        assert_eq!(mix_searches(&mix_words("chill lofi for deep sleep")).len(), 6);
        assert_eq!(kind("3 hours of chill lofi music for deep sleep").as_deref(), Some("lofi"));
        assert_eq!(kind("one last breath"), None);
        assert_eq!(station_words("BBC Radio 1 live"), "BBC 1");
        assert_eq!(station_words("radio"), "");
    }

    #[test]
    fn mixes_are_long_and_about_it() {
        let t = |id: &str, title: &str, mins: f64, genre: &str, plays: u64| WebTrack {
            id: id.into(),
            title: title.into(),
            artist: id.into(),
            duration: mins * 60.0,
            genre: Some(genre.into()),
            plays: Some(plays),
            ..Default::default()
        };
        let found = vec![
            t("short", "Lofi sleep", 3.0, "Lo-Fi", 900),
            t("half", "Rainy tape", 60.0, "Lo-Fi", 50),
            t("both", "Sleep tape", 45.0, "Lo-Fi", 5),
            t("other", "Techno set", 90.0, "Techno", 9000),
            t("talk", "Lofi sleep stories", 60.0, "Podcasts", 9000),
        ];
        let words = mix_words("lofi for sleep");
        assert_eq!(pick_mixes(found, &words, 9).iter().map(|t| t.id.as_str()).collect::<Vec<_>>(), ["both", "half"]);
    }
}

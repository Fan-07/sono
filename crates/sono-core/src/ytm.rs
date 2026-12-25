//! YouTube Music via InnerTube, matching Convx's client architecture.
//!
//! - Catalog (search across songs, albums, artists, playlists, plus browse & home charts)
//!   talks to `https://music.youtube.com/youtubei/v1/{search,browse}` as `WEB_REMIX`.
//! - Playback stream resolution talks to `https://music.youtube.com/youtubei/v1/player`
//!   using Convx's fallback client chain (starting with `ANDROID_VR_1_43_32`, `IOS`,
//!   `VISIONOS`, etc.), validates track duration to reject short previews, and range-probes
//!   candidates before returning a direct audio URL.
//!
//! Uses the system `curl`, matching the rest of Sono (`update.rs` and `online.rs`).

use std::collections::HashSet;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::online::{clock_secs, norm, WebTrack};
use crate::update::curl;

/// Set for the session if unauthenticated InnerTube direct streams are bot-gated / 403-capped
/// and `yt-dlp` succeeded, so subsequent tracks start instantly without re-probing dead clients.
static PREFER_YTDLP: AtomicBool = AtomicBool::new(false);

fn ytdlp() -> Command {
    #[allow(unused_mut)]
    let mut c = Command::new("yt-dlp");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        c.creation_flags(CREATE_NO_WINDOW);
    }
    c
}

const API_BASE: &str = "https://music.youtube.com/youtubei/v1";
const ORIGIN: &str = "https://music.youtube.com";
const REFERER: &str = "https://music.youtube.com/";
const UA_WEB: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64; rv:140.0) Gecko/20100101 Firefox/140.0";

// Search filter params for music.youtube.com/youtubei/v1/search (WEB_REMIX).
const FILTER_SONGS: &str = "EgWKAQIIAWoKEAkQBRAKEAMQBA%3D%3D";
const FILTER_ALBUMS: &str = "EgWKAQIYAWoKEAkQBRAKEAMQBA%3D%3D";
const FILTER_ARTISTS: &str = "EgWKAQIgAWoKEAkQBRAKEAMQBA%3D%3D";
const FILTER_PLAYLISTS: &str = "EgeKAQQoAEABagoQAxAEEAkQChAF";

const MIN_DURATION_TOLERANCE_MS: i64 = 10_000;
const SHORT_TRACK_THRESHOLD_MS: i64 = 90_000;
const ALTERNATE_TRACK_MIN_GAIN_MS: i64 = 20_000;
const MAX_ALTERNATE_TRACKS: usize = 4;

#[derive(Clone, Copy)]
struct YtClient {
    name: &'static str,
    version: &'static str,
    id: &'static str,
    user_agent: &'static str,
    os_name: Option<&'static str>,
    os_version: Option<&'static str>,
    device_make: Option<&'static str>,
    device_model: Option<&'static str>,
    android_sdk: Option<&'static str>,
}

const WEB_REMIX: YtClient = YtClient {
    name: "WEB_REMIX",
    version: "1.20260213.01.00",
    id: "67",
    user_agent: UA_WEB,
    os_name: None,
    os_version: None,
    device_make: None,
    device_model: None,
    android_sdk: None,
};

/// Unauthenticated player clients in fallback order, taken directly from Convx's
/// `YouTubeClient.kt` and `InnertubeAudioStreamResolver.kt` / `YTPlayerUtils.kt`.
const PLAYER_CLIENTS: &[YtClient] = &[
    YtClient {
        name: "ANDROID_VR",
        version: "1.43.32",
        id: "28",
        user_agent: "com.google.android.apps.youtube.vr.oculus/1.43.32 (Linux; U; Android 12; en_US; Quest 3; Build/SQ3A.220605.009.A1; Cronet/107.0.5284.2)",
        os_name: Some("Android"),
        os_version: Some("12"),
        device_make: Some("Oculus"),
        device_model: Some("Quest 3"),
        android_sdk: Some("32"),
    },
    YtClient {
        name: "IOS",
        version: "21.03.1",
        id: "5",
        user_agent: "com.google.ios.youtube/21.03.1 (iPhone16,2; U; CPU iOS 18_2 like Mac OS X;)",
        os_name: None,
        os_version: Some("18.2.22C152"),
        device_make: None,
        device_model: None,
        android_sdk: None,
    },
    YtClient {
        name: "VISIONOS",
        version: "0.1",
        id: "101",
        user_agent: "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.0 Safari/605.1.15",
        os_name: Some("visionOS"),
        os_version: Some("1.3.21O771"),
        device_make: Some("Apple"),
        device_model: Some("RealityDevice14,1"),
        android_sdk: None,
    },
    YtClient {
        name: "ANDROID_VR",
        version: "1.61.48",
        id: "28",
        user_agent: "com.google.android.apps.youtube.vr.oculus/1.61.48 (Linux; U; Android 12L; eureka-user Build/SQ3A.220605.009.A1) gzip",
        os_name: Some("Android"),
        os_version: Some("12L"),
        device_make: Some("Oculus"),
        device_model: Some("Quest 3"),
        android_sdk: Some("32"),
    },
    YtClient {
        name: "ANDROID_VR",
        version: "1.65.10",
        id: "28",
        user_agent: "com.google.android.apps.youtube.vr.oculus/1.65.10 (Linux; U; Android 12L; eureka-user Build/SQ3A.220605.009.A1) gzip",
        os_name: Some("Android"),
        os_version: Some("12L"),
        device_make: Some("Oculus"),
        device_model: Some("Quest 3"),
        android_sdk: Some("32"),
    },
    YtClient {
        name: "IOS",
        version: "21.03.3",
        id: "5",
        user_agent: "com.google.ios.youtube/21.03.3 (iPad7,6; U; CPU iPadOS 17_7_10 like Mac OS X; en-US)",
        os_name: Some("iPadOS"),
        os_version: Some("17.7.10.21H450"),
        device_make: Some("Apple"),
        device_model: Some("iPad7,6"),
        android_sdk: None,
    },
    YtClient {
        name: "ANDROID",
        version: "21.03.38",
        id: "3",
        user_agent: "com.google.android.youtube/21.03.38 (Linux; U; Android 14) gzip",
        os_name: None,
        os_version: None,
        device_make: None,
        device_model: None,
        android_sdk: None,
    },
    WEB_REMIX,
];

/// An album, artist, or playlist card from the global catalog.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct CatalogItem {
    /// InnerTube browse id (`MPREb_...`, `UC...`, or `VL...`).
    pub id: String,
    /// `"album"`, `"artist"`, or `"playlist"`.
    pub kind: String,
    pub title: String,
    pub subtitle: String,
    pub art: Option<String>,
    pub year: Option<String>,
}

/// Global search results across songs, albums, artists, and playlists.
#[derive(Clone, Debug, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Catalog {
    pub query: String,
    pub songs: Vec<WebTrack>,
    pub albums: Vec<CatalogItem>,
    pub artists: Vec<CatalogItem>,
    pub playlists: Vec<CatalogItem>,
    pub failed: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct AlbumPage {
    pub id: String,
    pub title: String,
    pub artist: String,
    pub artist_id: Option<String>,
    pub year: Option<String>,
    pub art: Option<String>,
    pub tracks: Vec<WebTrack>,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct ArtistPage {
    pub id: String,
    pub name: String,
    pub art: Option<String>,
    pub songs: Vec<WebTrack>,
    pub albums: Vec<CatalogItem>,
    pub singles: Vec<CatalogItem>,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct PlaylistPage {
    pub id: String,
    pub title: String,
    pub author: String,
    pub art: Option<String>,
    pub tracks: Vec<WebTrack>,
}

/// A resolved, validated, playable audio stream from InnerTube.
#[derive(Clone, Debug)]
pub struct ResolvedStream {
    pub url: String,
    /// File extension matching the stream container (`"m4a"` or `"webm"`).
    pub ext: &'static str,
    pub user_agent: &'static str,
    pub duration: f64,
    pub content_length: Option<u64>,
}

// ---------------------------------------------------------------- http

fn client_context(c: YtClient) -> Value {
    let mut obj = serde_json::Map::new();
    obj.insert("clientName".into(), json!(c.name));
    obj.insert("clientVersion".into(), json!(c.version));
    obj.insert("gl".into(), json!("US"));
    obj.insert("hl".into(), json!("en-US"));
    if let Some(v) = c.os_name {
        obj.insert("osName".into(), json!(v));
    }
    if let Some(v) = c.os_version {
        obj.insert("osVersion".into(), json!(v));
    }
    if let Some(v) = c.device_make {
        obj.insert("deviceMake".into(), json!(v));
    }
    if let Some(v) = c.device_model {
        obj.insert("deviceModel".into(), json!(v));
    }
    if let Some(v) = c.android_sdk {
        obj.insert("androidSdkVersion".into(), json!(v));
    }
    json!({ "client": Value::Object(obj) })
}

fn post_json(endpoint: &str, client: YtClient, body: Value, max_time: &str) -> Result<Value, String> {
    let url = format!("{API_BASE}/{endpoint}?prettyPrint=false");
    let payload = serde_json::to_string(&body).map_err(|e| e.to_string())?;
    let out = curl()
        .args([
            "-fsSL",
            "--compressed",
            "--max-time",
            max_time,
            "-X",
            "POST",
            "-A",
            client.user_agent,
            "-H",
            "Content-Type: application/json",
            "-H",
            "Accept: application/json",
            "-H",
            "X-Goog-Api-Format-Version: 1",
            "-H",
            &format!("X-YouTube-Client-Name: {}", client.id),
            "-H",
            &format!("X-YouTube-Client-Version: {}", client.version),
            "-H",
            &format!("X-Origin: {ORIGIN}"),
            "-H",
            &format!("Referer: {REFERER}"),
            "--data-binary",
            &payload,
            &url,
        ])
        .output()
        .map_err(|e| format!("couldn't run curl ({e})"))?;
    if !out.status.success() {
        return Err(format!("couldn't reach YouTube Music ({endpoint})"));
    }
    serde_json::from_slice(&out.stdout).map_err(|_| "YouTube Music answered with something unexpected".into())
}

#[derive(PartialEq, Eq)]
enum ProbeResult {
    RangeReadable,
    Progressive,
    Refused,
}

/// Match Convx's `AudioStreamProbe.kt`: probe real media bytes past the initial 1 MB
/// authorization window so 1 MB-capped / 403-rejected URLs are caught immediately.
const PROBE_OFFSET: u64 = 1_572_864;
const PROBE_RANGE_BYTES: u64 = 65_536;

fn probe_stream(url: &str, user_agent: &str, content_length: Option<u64>) -> ProbeResult {
    let start = match content_length {
        Some(len) if len > 0 => PROBE_OFFSET.min(len.saturating_sub(16_384)),
        _ => PROBE_OFFSET,
    };
    let end = match content_length {
        Some(len) if len > 0 => (start + PROBE_RANGE_BYTES - 1).min(len - 1),
        _ => start + PROBE_RANGE_BYTES - 1,
    };
    let range = format!("bytes={start}-{end}");
    let out = curl()
        .args([
            "-sS",
            "--max-time",
            "8",
            "-o",
            if cfg!(windows) { "NUL" } else { "/dev/null" },
            "-w",
            "%{http_code}",
            "-H",
            &format!("Range: {range}"),
            "-A",
            user_agent,
            url,
        ])
        .output();
    let Ok(out) = out else { return ProbeResult::Refused };
    if !out.status.success() {
        return ProbeResult::Refused;
    }
    match String::from_utf8_lossy(&out.stdout).trim() {
        "206" => ProbeResult::RangeReadable,
        "200" => ProbeResult::Progressive,
        _ => ProbeResult::Refused,
    }
}

// ---------------------------------------------------------------- json helpers

fn runs_text(v: &Value) -> String {
    if let Some(t) = v["simpleText"].as_str() {
        return t.trim().to_string();
    }
    v["runs"]
        .as_array()
        .map(|arr| arr.iter().filter_map(|r| r["text"].as_str()).collect::<String>().trim().to_string())
        .unwrap_or_default()
}

fn find_all<'a>(v: &'a Value, key: &str, out: &mut Vec<&'a Value>) {
    match v {
        Value::Object(m) => {
            if let Some(found) = m.get(key) {
                out.push(found);
            }
            for x in m.values() {
                find_all(x, key, out);
            }
        }
        Value::Array(a) => {
            for x in a {
                find_all(x, key, out);
            }
        }
        _ => {}
    }
}

fn find_first<'a>(v: &'a Value, key: &str) -> Option<&'a Value> {
    match v {
        Value::Object(m) => m.get(key).or_else(|| m.values().find_map(|x| find_first(x, key))),
        Value::Array(a) => a.iter().find_map(|x| find_first(x, key)),
        _ => None,
    }
}

fn best_thumb(v: &Value) -> Option<String> {
    let arr = v["thumbnail"]["musicThumbnailRenderer"]["thumbnail"]["thumbnails"]
        .as_array()
        .or_else(|| v["thumbnailRenderer"]["musicThumbnailRenderer"]["thumbnail"]["thumbnails"].as_array())
        .or_else(|| v["thumbnails"].as_array())?;
    arr.last()
        .and_then(|t| t["url"].as_str())
        .filter(|u| u.starts_with("http"))
        .map(upgrade_thumb)
}

/// Ask Google's image CDN for crisp 544x544 artwork instead of tiny 120x120 list thumbnails.
pub fn upgrade_thumb(url: &str) -> String {
    if let Some((prefix, rest)) = url.rsplit_once("=w")
        && let Some((_, tail)) = rest.split_once("-h")
    {
        let suffix = tail.find('-').map(|i| &tail[i..]).unwrap_or("");
        return format!("{prefix}=w544-h544{suffix}");
    }
    url.to_string()
}

fn page_type(ep: &Value) -> Option<&str> {
    ep["browseEndpoint"]["browseEndpointContextSupportedConfigs"]["browseEndpointContextMusicConfig"]["pageType"].as_str()
}

fn flex_runs(item: &Value, index: usize) -> Option<&Vec<Value>> {
    item["flexColumns"].get(index)?["musicResponsiveListItemFlexColumnRenderer"]["text"]["runs"].as_array()
}

fn fixed_text(item: &Value) -> String {
    item["fixedColumns"]
        .as_array()
        .and_then(|cols| cols.first())
        .map(|c| runs_text(&c["musicResponsiveListItemFixedColumnRenderer"]["text"]))
        .unwrap_or_default()
}

fn is_separator(s: &str) -> bool {
    let t = s.trim();
    t.is_empty() || t == "•" || t == "·" || t == "-" || t == "&" || t == "," || t == "and"
}

fn is_clock(s: &str) -> bool {
    let t = s.trim();
    !t.is_empty() && t.contains(':') && t.chars().all(|c| c.is_ascii_digit() || c == ':')
}

fn is_year(s: &str) -> bool {
    let t = s.trim();
    t.len() == 4 && t.chars().all(|c| c.is_ascii_digit())
}

fn is_plays_or_views(s: &str) -> bool {
    let l = s.to_lowercase();
    l.ends_with(" plays") || l.ends_with(" views") || l.contains("monthly audience") || l.contains("subscribers")
}

/// Build a `WebTrack` from a `ytm` videoId and metadata.
fn make_track(
    video_id: &str,
    title: String,
    artist: String,
    album: String,
    duration: f64,
    art: Option<String>,
    album_id: Option<String>,
    artist_id: Option<String>,
) -> WebTrack {
    WebTrack {
        id: format!("ytm:{video_id}"),
        source: "ytm".into(),
        title,
        artist,
        album,
        duration,
        art,
        // Keep the stable `ytm:<videoId>` marker instead of an expiring googlevideo URL.
        stream: format!("ytm:{video_id}"),
        downloadable: true,
        license: None,
        page: Some(format!("https://music.youtube.com/watch?v={video_id}")),
        genre: None,
        album_id,
        artist_id,
    }
}

/// Parse a `musicResponsiveListItemRenderer` as a song.
fn parse_song_item(r: &Value, default_artist: &str, default_artist_id: Option<&str>, default_album: &str, default_album_id: Option<&str>, default_art: Option<&str>) -> Option<WebTrack> {
    let video_id = r["playlistItemData"]["videoId"]
        .as_str()
        .or_else(|| r["overlay"]["musicItemThumbnailOverlayRenderer"]["content"]["musicPlayButtonRenderer"]["playNavigationEndpoint"]["watchEndpoint"]["videoId"].as_str())
        .or_else(|| flex_runs(r, 0).and_then(|runs| runs.first()).and_then(|x| x["navigationEndpoint"]["watchEndpoint"]["videoId"].as_str()))?;
    if video_id.is_empty() {
        return None;
    }
    let title = flex_runs(r, 0).map(|runs| runs.iter().filter_map(|x| x["text"].as_str()).collect::<String>().trim().to_string()).unwrap_or_default();
    if title.is_empty() {
        return None;
    }

    let mut artists = Vec::new();
    let mut artist_id: Option<String> = default_artist_id.map(str::to_string);
    let mut album = default_album.to_string();
    let mut album_id: Option<String> = default_album_id.map(str::to_string);
    let mut duration = clock_secs(&fixed_text(r));

    for col_idx in 1..4 {
        let Some(runs) = flex_runs(r, col_idx) else { continue };
        for run in runs {
            let text = run["text"].as_str().unwrap_or("").trim();
            if is_separator(text) {
                continue;
            }
            let ep = &run["navigationEndpoint"];
            let pt = page_type(ep);
            if pt == Some("MUSIC_PAGE_TYPE_ARTIST") || pt == Some("MUSIC_PAGE_TYPE_USER_CHANNEL") {
                artists.push(text.to_string());
                if artist_id.is_none() {
                    artist_id = ep["browseEndpoint"]["browseId"].as_str().map(str::to_string);
                }
            } else if pt == Some("MUSIC_PAGE_TYPE_ALBUM") {
                if album.is_empty() {
                    album = text.to_string();
                }
                if album_id.is_none() {
                    album_id = ep["browseEndpoint"]["browseId"].as_str().map(str::to_string);
                }
            } else if is_clock(text) {
                if duration == 0.0 {
                    duration = clock_secs(text);
                }
            } else if is_plays_or_views(text) || matches!(text.to_lowercase().as_str(), "song" | "video" | "single" | "album" | "ep") {
                continue;
            } else if col_idx == 1 && artists.is_empty() {
                artists.push(text.to_string());
            } else if col_idx == 2 && album.is_empty() && !is_year(text) {
                album = text.to_string();
            }
        }
    }

    let artist = if artists.is_empty() { default_artist.to_string() } else { artists.join(", ") };
    let art = best_thumb(r).or_else(|| default_art.map(str::to_string));

    Some(make_track(video_id, title, artist, album, duration, art, album_id, artist_id))
}

fn parse_catalog_item_from_row(r: &Value, fallback_kind: &str) -> Option<CatalogItem> {
    let ep = &r["navigationEndpoint"];
    let id = ep["browseEndpoint"]["browseId"].as_str()?;
    if id.is_empty() {
        return None;
    }
    let kind = match page_type(ep) {
        Some("MUSIC_PAGE_TYPE_ALBUM") => "album",
        Some("MUSIC_PAGE_TYPE_ARTIST") | Some("MUSIC_PAGE_TYPE_USER_CHANNEL") => "artist",
        Some("MUSIC_PAGE_TYPE_PLAYLIST") => "playlist",
        _ => fallback_kind,
    };
    let title = flex_runs(r, 0)
        .map(|runs| runs.iter().filter_map(|x| x["text"].as_str()).collect::<String>().trim().to_string())
        .unwrap_or_default();
    if title.is_empty() {
        return None;
    }
    let parts: Vec<String> = flex_runs(r, 1)
        .map(|runs| {
            runs.iter()
                .filter_map(|x| x["text"].as_str())
                .map(str::trim)
                .filter(|t| !t.is_empty() && *t != "•" && *t != "·")
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
    let year = parts.iter().find(|p| is_year(p)).cloned();
    let subtitle = parts.join(" · ");
    Some(CatalogItem { id: id.to_string(), kind: kind.to_string(), title, subtitle, art: best_thumb(r), year })
}

fn parse_two_row_item(r: &Value) -> Option<CatalogItem> {
    let ep = &r["navigationEndpoint"];
    let id = ep["browseEndpoint"]["browseId"].as_str()?;
    if id.is_empty() {
        return None;
    }
    let kind = match page_type(ep) {
        Some("MUSIC_PAGE_TYPE_ALBUM") => "album",
        Some("MUSIC_PAGE_TYPE_ARTIST") | Some("MUSIC_PAGE_TYPE_USER_CHANNEL") => "artist",
        Some("MUSIC_PAGE_TYPE_PLAYLIST") => "playlist",
        _ => return None,
    };
    let title = runs_text(&r["title"]);
    if title.is_empty() {
        return None;
    }
    let parts: Vec<String> = r["subtitle"]["runs"]
        .as_array()
        .map(|runs| {
            runs.iter()
                .filter_map(|x| x["text"].as_str())
                .map(str::trim)
                .filter(|t| !t.is_empty() && *t != "•" && *t != "·")
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
    let year = parts.iter().find(|p| is_year(p)).cloned();
    Some(CatalogItem { id: id.to_string(), kind: kind.to_string(), title, subtitle: parts.join(" · "), art: best_thumb(r), year })
}

fn parse_two_row_song(r: &Value) -> Option<WebTrack> {
    let video_id = r["navigationEndpoint"]["watchEndpoint"]["videoId"].as_str()?;
    if video_id.is_empty() {
        return None;
    }
    let title = runs_text(&r["title"]);
    if title.is_empty() {
        return None;
    }
    let mut artists = Vec::new();
    let mut artist_id = None;
    let mut album = String::new();
    let mut album_id = None;
    if let Some(runs) = r["subtitle"]["runs"].as_array() {
        for run in runs {
            let text = run["text"].as_str().unwrap_or("").trim();
            if is_separator(text) || is_plays_or_views(text) {
                continue;
            }
            let ep = &run["navigationEndpoint"];
            match page_type(ep) {
                Some("MUSIC_PAGE_TYPE_ARTIST") | Some("MUSIC_PAGE_TYPE_USER_CHANNEL") => {
                    artists.push(text.to_string());
                    if artist_id.is_none() {
                        artist_id = ep["browseEndpoint"]["browseId"].as_str().map(str::to_string);
                    }
                }
                Some("MUSIC_PAGE_TYPE_ALBUM") => {
                    album = text.to_string();
                    album_id = ep["browseEndpoint"]["browseId"].as_str().map(str::to_string);
                }
                _ if artists.is_empty() && !matches!(text.to_lowercase().as_str(), "song" | "video") => {
                    artists.push(text.to_string());
                }
                _ => {}
            }
        }
    }
    Some(make_track(video_id, title, artists.join(", "), album, 0.0, best_thumb(r), album_id, artist_id))
}

// ---------------------------------------------------------------- catalog API

fn search_raw(query: &str, params: &str) -> Result<Value, String> {
    post_json(
        "search",
        WEB_REMIX,
        json!({
            "context": client_context(WEB_REMIX),
            "query": query,
            "params": params,
        }),
        "15",
    )
}

pub fn search_songs(query: &str, limit: usize) -> Result<Vec<WebTrack>, String> {
    let v = search_raw(query, FILTER_SONGS)?;
    let mut rows = Vec::new();
    find_all(&v, "musicResponsiveListItemRenderer", &mut rows);
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for r in rows {
        if let Some(t) = parse_song_item(r, "", None, "", None, None)
            && seen.insert(t.id.clone())
        {
            out.push(t);
            if out.len() >= limit {
                break;
            }
        }
    }
    Ok(out)
}

fn search_kind(query: &str, params: &str, fallback_kind: &str, limit: usize) -> Result<Vec<CatalogItem>, String> {
    let v = search_raw(query, params)?;
    let mut rows = Vec::new();
    find_all(&v, "musicResponsiveListItemRenderer", &mut rows);
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for r in rows {
        if let Some(it) = parse_catalog_item_from_row(r, fallback_kind)
            && it.kind == fallback_kind
            && seen.insert(it.id.clone())
        {
            out.push(it);
            if out.len() >= limit {
                break;
            }
        }
    }
    Ok(out)
}

pub fn search_albums(query: &str, limit: usize) -> Result<Vec<CatalogItem>, String> {
    search_kind(query, FILTER_ALBUMS, "album", limit)
}

pub fn search_artists(query: &str, limit: usize) -> Result<Vec<CatalogItem>, String> {
    search_kind(query, FILTER_ARTISTS, "artist", limit)
}

pub fn search_playlists(query: &str, limit: usize) -> Result<Vec<CatalogItem>, String> {
    search_kind(query, FILTER_PLAYLISTS, "playlist", limit)
}

/// Search songs, albums, artists, and playlists in parallel.
pub fn search_catalog(query: &str) -> Catalog {
    let q = query.trim();
    if q.is_empty() {
        return Catalog::default();
    }
    let (songs, albums, artists, playlists) = std::thread::scope(|s| {
        let j_songs = s.spawn(|| search_songs(q, 25));
        let j_albums = s.spawn(|| search_albums(q, 16));
        let j_artists = s.spawn(|| search_artists(q, 12));
        let j_playlists = s.spawn(|| search_playlists(q, 16));
        (
            j_songs.join().unwrap_or_else(|_| Err("crashed".into())),
            j_albums.join().unwrap_or_else(|_| Err("crashed".into())),
            j_artists.join().unwrap_or_else(|_| Err("crashed".into())),
            j_playlists.join().unwrap_or_else(|_| Err("crashed".into())),
        )
    });
    let mut failed = Vec::new();
    fn take_or<T>(r: Result<Vec<T>, String>, name: &str, failed: &mut Vec<String>) -> Vec<T> {
        match r {
            Ok(v) => v,
            Err(_) => {
                failed.push(name.to_string());
                Vec::new()
            }
        }
    }
    let songs = take_or(songs, "songs", &mut failed);
    let albums = take_or(albums, "albums", &mut failed);
    let artists = take_or(artists, "artists", &mut failed);
    let playlists = take_or(playlists, "playlists", &mut failed);
    Catalog { query: q.to_string(), songs, albums, artists, playlists, failed }
}

pub fn browse_album(browse_id: &str) -> Result<AlbumPage, String> {
    let v = post_json("browse", WEB_REMIX, json!({ "context": client_context(WEB_REMIX), "browseId": browse_id }), "15")?;
    let hdr = find_first(&v, "musicResponsiveHeaderRenderer").or_else(|| find_first(&v, "musicDetailHeaderRenderer"));
    let title = hdr.map(|h| runs_text(&h["title"])).unwrap_or_default();
    let art = hdr.and_then(best_thumb);
    let mut artist = String::new();
    let mut artist_id = None;
    let mut year = None;

    if let Some(h) = hdr {
        if let Some(runs) = h["straplineTextOne"]["runs"].as_array() {
            let names: Vec<String> = runs
                .iter()
                .filter_map(|r| {
                    let t = r["text"].as_str()?.trim();
                    if is_separator(t) {
                        return None;
                    }
                    if artist_id.is_none() && page_type(&r["navigationEndpoint"]) == Some("MUSIC_PAGE_TYPE_ARTIST") {
                        artist_id = r["navigationEndpoint"]["browseEndpoint"]["browseId"].as_str().map(str::to_string);
                    }
                    Some(t.to_string())
                })
                .collect();
            artist = names.join(", ");
        }
        if let Some(runs) = h["subtitle"]["runs"].as_array() {
            for r in runs {
                let t = r["text"].as_str().unwrap_or("").trim();
                if is_year(t) {
                    year = Some(t.to_string());
                } else if artist.is_empty() && page_type(&r["navigationEndpoint"]) == Some("MUSIC_PAGE_TYPE_ARTIST") {
                    artist = t.to_string();
                    artist_id = r["navigationEndpoint"]["browseEndpoint"]["browseId"].as_str().map(str::to_string);
                }
            }
        }
    }

    let mut rows = Vec::new();
    find_all(&v, "musicResponsiveListItemRenderer", &mut rows);
    let mut tracks = Vec::new();
    for r in rows {
        if let Some(t) = parse_song_item(r, &artist, artist_id.as_deref(), &title, Some(browse_id), art.as_deref()) {
            tracks.push(t);
        }
    }
    Ok(AlbumPage { id: browse_id.to_string(), title, artist, artist_id, year, art, tracks })
}

pub fn browse_artist(browse_id: &str) -> Result<ArtistPage, String> {
    let v = post_json("browse", WEB_REMIX, json!({ "context": client_context(WEB_REMIX), "browseId": browse_id }), "15")?;
    let hdr = find_first(&v, "musicImmersiveHeaderRenderer").or_else(|| find_first(&v, "musicVisualHeaderRenderer"));
    let name = hdr.map(|h| runs_text(&h["title"])).unwrap_or_default();
    let art = hdr.and_then(best_thumb);

    let mut shelves = Vec::new();
    find_all(&v, "musicShelfRenderer", &mut shelves);
    let mut songs = Vec::new();
    let mut seen_songs = HashSet::new();
    for sh in shelves {
        let Some(contents) = sh["contents"].as_array() else { continue };
        for c in contents {
            if let Some(r) = c.get("musicResponsiveListItemRenderer")
                && let Some(t) = parse_song_item(r, &name, Some(browse_id), "", None, None)
                && seen_songs.insert(t.id.clone())
            {
                songs.push(t);
            }
        }
    }

    let mut carousels = Vec::new();
    find_all(&v, "musicCarouselShelfRenderer", &mut carousels);
    let mut albums = Vec::new();
    let mut singles = Vec::new();
    for cs in carousels {
        let heading = runs_text(&cs["header"]["musicCarouselShelfBasicHeaderRenderer"]["title"]).to_lowercase();
        let Some(contents) = cs["contents"].as_array() else { continue };
        let parsed: Vec<CatalogItem> = contents
            .iter()
            .filter_map(|c| c.get("musicTwoRowItemRenderer").and_then(parse_two_row_item))
            .filter(|it| it.kind == "album")
            .collect();
        if heading.contains("album") {
            albums.extend(parsed);
        } else if heading.contains("single") || heading.contains("ep") {
            singles.extend(parsed);
        }
    }

    Ok(ArtistPage { id: browse_id.to_string(), name, art, songs, albums, singles })
}

pub fn browse_playlist(id_or_list: &str) -> Result<PlaylistPage, String> {
    let clean = id_or_list.strip_prefix("VL").unwrap_or(id_or_list);
    let browse_id = format!("VL{clean}");
    let v = post_json("browse", WEB_REMIX, json!({ "context": client_context(WEB_REMIX), "browseId": browse_id }), "15")?;
    let hdr = find_first(&v, "musicResponsiveHeaderRenderer").or_else(|| find_first(&v, "musicDetailHeaderRenderer"));
    let title = hdr.map(|h| runs_text(&h["title"])).unwrap_or_else(|| "Playlist".into());
    let art = hdr.and_then(best_thumb);
    let author = hdr
        .map(|h| {
            let s = runs_text(&h["straplineTextOne"]);
            if s.is_empty() { runs_text(&h["subtitle"]) } else { s }
        })
        .unwrap_or_default();

    let mut rows = Vec::new();
    find_all(&v, "musicResponsiveListItemRenderer", &mut rows);
    let mut tracks = Vec::new();
    let mut seen = HashSet::new();
    for r in rows {
        if let Some(t) = parse_song_item(r, "", None, "", None, None)
            && seen.insert(t.id.clone())
        {
            tracks.push(t);
        }
    }
    Ok(PlaylistPage { id: browse_id, title, author, art, tracks })
}

/// Home / popular picks when "For you" has no taste words (or falls back to a popular query).
pub fn home_songs() -> Result<Vec<WebTrack>, String> {
    if let Ok(v) = post_json("browse", WEB_REMIX, json!({ "context": client_context(WEB_REMIX), "browseId": "FEmusic_home" }), "15") {
        let mut out = Vec::new();
        let mut seen = HashSet::new();
        let mut two_rows = Vec::new();
        find_all(&v, "musicTwoRowItemRenderer", &mut two_rows);
        for r in two_rows {
            if let Some(t) = parse_two_row_song(r)
                && seen.insert(t.id.clone())
            {
                out.push(t);
            }
        }
        let mut list_rows = Vec::new();
        find_all(&v, "musicResponsiveListItemRenderer", &mut list_rows);
        for r in list_rows {
            if let Some(t) = parse_song_item(r, "", None, "", None, None)
                && seen.insert(t.id.clone())
            {
                out.push(t);
            }
        }
        if !out.is_empty() {
            return Ok(out.into_iter().take(40).collect());
        }
    }
    // If FEmusic_home only returns album/playlist carousels, surface popular tracks directly.
    search_songs("top hits 2026", 30)
}

// ---------------------------------------------------------------- stream resolution

fn duration_matches(actual_ms: i64, expected_ms: Option<i64>) -> bool {
    let Some(expected) = expected_ms.filter(|&d| d > 0) else { return true };
    let allowed_shortfall = (expected / 10).max(MIN_DURATION_TOLERANCE_MS);
    actual_ms >= expected - allowed_shortfall
}

fn format_duration_ms(fmt: &Value) -> Option<i64> {
    if let Some(ms) = fmt["approxDurationMs"].as_str().and_then(|s| s.parse::<i64>().ok()).filter(|&d| d > 0) {
        return Some(ms);
    }
    let len = fmt["contentLength"].as_str().and_then(|s| s.parse::<i64>().ok()).filter(|&l| l > 0)?;
    let bitrate = fmt["averageBitrate"].as_i64().or_else(|| fmt["bitrate"].as_i64()).filter(|&b| b > 0)?;
    Some(len * 8 * 1000 / bitrate)
}

struct Candidate {
    url: String,
    mime: String,
    bitrate: i64,
    duration_ms: Option<i64>,
    content_length: Option<u64>,
    ext: &'static str,
}

fn extract_audio_candidates(player: &Value) -> Vec<Candidate> {
    let data = &player["streamingData"];
    let mut out = Vec::new();
    for key in ["adaptiveFormats", "formats"] {
        let Some(arr) = data[key].as_array() else { continue };
        for f in arr {
            let mime = f["mimeType"].as_str().unwrap_or("");
            if !mime.starts_with("audio/") {
                continue;
            }
            // Sono decodes via Symphonia, which supports AAC/MP4, Vorbis, MP3, FLAC, ALAC — not Opus.
            if mime.to_lowercase().contains("opus") {
                continue;
            }
            let Some(url) = f["url"].as_str().filter(|u| u.starts_with("https://") || u.starts_with("http://")) else {
                continue;
            };
            let ext = if mime.starts_with("audio/mp4") { "m4a" } else if mime.starts_with("audio/webm") { "webm" } else { "m4a" };
            let bitrate = f["averageBitrate"].as_i64().or_else(|| f["bitrate"].as_i64()).unwrap_or(0);
            let content_length = f["contentLength"].as_str().and_then(|s| s.parse::<u64>().ok()).filter(|&n| n > 0);
            out.push(Candidate { url: url.to_string(), mime: mime.to_string(), bitrate, duration_ms: format_duration_ms(f), content_length, ext });
        }
    }
    // Same preference order as Convx: audio/mp4 first, then highest bitrate.
    out.sort_by(|a, b| {
        let a_mp4 = a.mime.starts_with("audio/mp4");
        let b_mp4 = b.mime.starts_with("audio/mp4");
        b_mp4.cmp(&a_mp4).then_with(|| b.bitrate.cmp(&a.bitrate))
    });
    out
}

fn resolve_direct(video_id: &str, expected_duration_ms: Option<i64>) -> Result<ResolvedStream, String> {
    let mut progressive_fallback: Option<ResolvedStream> = None;
    let mut saw_short_preview = false;
    let mut last_reason = String::new();

    for &client in PLAYER_CLIENTS {
        let body = json!({
            "context": client_context(client),
            "videoId": video_id,
        });
        let Ok(player) = post_json("player", client, body, "10") else {
            continue;
        };
        let status = player["playabilityStatus"]["status"].as_str().unwrap_or("");
        if status != "OK" {
            if let Some(reason) = player["playabilityStatus"]["reason"].as_str() {
                last_reason = reason.to_string();
            }
            continue;
        }
        let video_ms = player["videoDetails"]["lengthSeconds"].as_str().and_then(|s| s.parse::<i64>().ok()).map(|s| s * 1000);
        let expected = expected_duration_ms.or(video_ms);

        for c in extract_audio_candidates(&player) {
            if let Some(actual_ms) = c.duration_ms
                && !duration_matches(actual_ms, expected)
            {
                saw_short_preview = true;
                continue;
            }
            let stream = ResolvedStream {
                url: c.url,
                ext: c.ext,
                user_agent: client.user_agent,
                duration: c.duration_ms.or(video_ms).unwrap_or(0) as f64 / 1000.0,
                content_length: c.content_length,
            };
            match probe_stream(&stream.url, client.user_agent, stream.content_length) {
                ProbeResult::RangeReadable => return Ok(stream),
                ProbeResult::Progressive => {
                    if progressive_fallback.is_none() {
                        progressive_fallback = Some(stream);
                    }
                }
                ProbeResult::Refused => {}
            }
        }
    }

    if let Some(stream) = progressive_fallback {
        return Ok(stream);
    }
    if saw_short_preview {
        return Err("only a short preview was returned for that song".into());
    }
    if last_reason.is_empty() {
        Err("couldn't get a playable audio stream from YouTube Music".into())
    } else {
        Err(format!("YouTube Music couldn't play that song: {last_reason}"))
    }
}

/// Resolve a `ytm` videoId into a playable, duration-checked, range-probed audio URL.
/// If only a short clip is returned and `title`/`artist` are given, searches for a
/// matching full-length version (matching Convx's `InnertubeAudioStreamResolver`).
pub fn resolve_stream(video_id: &str, title: Option<&str>, artist: Option<&str>, expected_secs: Option<f64>) -> Result<ResolvedStream, String> {
    let expected_ms = expected_secs.filter(|&d| d > 0.0).map(|d| (d * 1000.0) as i64);
    let direct = resolve_direct(video_id, expected_ms);
    let need_alt = match &direct {
        Ok(s) => expected_ms.is_none() && s.duration > 0.0 && (s.duration * 1000.0) as i64 <= SHORT_TRACK_THRESHOLD_MS,
        Err(e) => e.contains("short preview"),
    };
    if !need_alt {
        return direct;
    }
    let (Some(t), Some(a)) = (title.map(str::trim).filter(|s| !s.is_empty()), artist.map(str::trim).filter(|s| !s.is_empty())) else {
        return direct;
    };
    let short_ms = direct.as_ref().ok().map(|s| (s.duration * 1000.0) as i64);
    let Ok(found) = search_songs(&format!("{t} {a}"), 15) else { return direct };
    let (nt, na) = (norm(t), norm(a));
    let mut alts: Vec<(String, i64)> = found
        .into_iter()
        .filter_map(|song| {
            let vid = song.id.strip_prefix("ytm:")?.to_string();
            let ms = (song.duration * 1000.0) as i64;
            if ms <= 0 {
                return None;
            }
            let st = norm(&song.title);
            let sa = norm(&song.artist);
            if st.is_empty() || !(st.contains(&nt) || nt.contains(&st)) {
                return None;
            }
            if !na.is_empty() && !sa.is_empty() && !(sa == na || sa.contains(&na) || na.contains(&sa)) {
                return None;
            }
            if let Some(exp) = expected_ms {
                if !duration_matches(ms, Some(exp)) {
                    return None;
                }
            } else if let Some(sm) = short_ms
                && ms <= sm + ALTERNATE_TRACK_MIN_GAIN_MS
            {
                return None;
            }
            Some((vid, ms))
        })
        .collect();
    alts.sort_by_key(|(_, ms)| expected_ms.map(|e| (ms - e).abs()).unwrap_or(*ms));
    for (vid, ms) in alts.into_iter().take(MAX_ALTERNATE_TRACKS) {
        if let Ok(stream) = resolve_direct(&vid, Some(ms)) {
            return Ok(stream);
        }
    }
    direct
}

/// Download a resolved YouTube Music stream using bounded 1 MB range requests, matching
/// Convx's `ChunkedDataSource` so `googlevideo.com` never rejects or throttles sustained GETs.
pub fn download_stream(stream: &ResolvedStream, to: &std::path::Path) -> Result<(), String> {
    use std::io::Write;
    const CHUNK_BYTES: u64 = 1024 * 1024;
    if let Some(dir) = to.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("couldn't make {} ({e})", dir.display()))?;
    }
    let tmp = to.with_extension("part");
    let mut file = std::fs::File::create(&tmp).map_err(|e| format!("couldn't create temp file ({e})"))?;
    let mut offset: u64 = 0;
    let mut total: Option<u64> = stream.content_length;

    let res = (|| -> Result<(), String> {
        loop {
            if let Some(t) = total
                && offset >= t
            {
                break;
            }
            let end = match total {
                Some(t) => (offset + CHUNK_BYTES).min(t).saturating_sub(1),
                None => offset + CHUNK_BYTES - 1,
            };
            let range = format!("bytes={offset}-{end}");
            let out = curl()
                .args([
                    "-sSL",
                    "--max-time",
                    "30",
                    "--retry",
                    "2",
                    "-i",
                    "-A",
                    stream.user_agent,
                    "-H",
                    &format!("Range: {range}"),
                    &stream.url,
                ])
                .output()
                .map_err(|e| format!("couldn't run curl ({e})"))?;
            if !out.status.success() {
                return Err("couldn't download that song".into());
            }
            // Skip any redirect header blocks (curl -iL emits one per hop).
            let mut rest = out.stdout.as_slice();
            let (headers, body) = loop {
                let Some(split) = rest.windows(4).position(|w| w == b"\r\n\r\n") else {
                    return Err("unexpected answer while downloading".into());
                };
                let hdr = &rest[..split];
                let after = &rest[split + 4..];
                if after.starts_with(b"HTTP/") {
                    rest = after;
                } else {
                    break (String::from_utf8_lossy(hdr), after);
                }
            };
            let status_code = headers
                .lines()
                .next()
                .and_then(|l| l.split_whitespace().nth(1))
                .and_then(|c| c.parse::<u16>().ok())
                .unwrap_or(0);
            if status_code == 416 {
                break;
            }
            if status_code != 206 && status_code != 200 {
                return Err(format!("couldn't download that song (HTTP {status_code})"));
            }
            if total.is_none() {
                for line in headers.lines() {
                    if let Some((k, v)) = line.split_once(':')
                        && k.trim().eq_ignore_ascii_case("content-range")
                        && let Some((_, t)) = v.rsplit_once('/')
                        && let Ok(n) = t.trim().parse::<u64>()
                    {
                        total = Some(n);
                    }
                }
            }
            if body.is_empty() {
                break;
            }
            file.write_all(body).map_err(|e| format!("couldn't save chunk ({e})"))?;
            offset += body.len() as u64;
            if status_code == 200 || (body.len() as u64) < (end - (offset - body.len() as u64) + 1) {
                break;
            }
        }
        file.flush().map_err(|e| format!("couldn't flush file ({e})"))?;
        Ok(())
    })();

    drop(file);
    if let Err(e) = res {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    if offset == 0 {
        let _ = std::fs::remove_file(&tmp);
        return Err("downloaded an empty file".into());
    }
    std::fs::rename(&tmp, to).map_err(|e| format!("couldn't save the song ({e})"))
}

/// Download a full track using `yt-dlp` (uses the same EJS challenge solver Convx bundles).
fn download_with_ytdlp(video_id: &str, to: &std::path::Path) -> Result<(), String> {
    if let Some(dir) = to.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("couldn't make {} ({e})", dir.display()))?;
    }
    let tmp = to.with_extension("ytm.part.m4a");
    let _ = std::fs::remove_file(&tmp);
    let url = format!("https://www.youtube.com/watch?v={video_id}");
    let out = ytdlp()
        .args([
            "-f",
            "140/bestaudio[ext=m4a]/bestaudio[acodec^=mp4a]",
            "--no-playlist",
            "--no-warnings",
            "--no-progress",
            "--force-overwrites",
            "-o",
        ])
        .arg(&tmp)
        .arg(&url)
        .output()
        .map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                "YouTube Music blocked the direct stream; install yt-dlp to play full tracks".to_string()
            } else {
                format!("couldn't run yt-dlp ({e})")
            }
        })?;
    if !out.status.success() || !tmp.exists() {
        let _ = std::fs::remove_file(&tmp);
        let err = String::from_utf8_lossy(&out.stderr);
        let msg = err.lines().last().unwrap_or("couldn't download that song");
        return Err(format!("YouTube Music couldn't fetch that song ({msg})"));
    }
    std::fs::rename(&tmp, to).map_err(|e| format!("couldn't save the song ({e})"))
}

/// Fetch a full-length playable YouTube Music track into `to`.
/// Tries direct InnerTube clients first (Convx's client chain, verified past 1.5 MB),
/// and falls back to `yt-dlp` (Convx's EJS solver) when direct streams are bot-gated or 403-capped.
pub fn fetch_to(
    video_id: &str,
    title: Option<&str>,
    artist: Option<&str>,
    expected_secs: Option<f64>,
    to: &std::path::Path,
) -> Result<(), String> {
    if PREFER_YTDLP.load(Ordering::Relaxed) {
        return download_with_ytdlp(video_id, to);
    }
    let direct_err = match resolve_stream(video_id, title, artist, expected_secs) {
        Ok(stream) => match download_stream(&stream, to) {
            Ok(()) => return Ok(()),
            Err(e) => e,
        },
        Err(e) => e,
    };
    match download_with_ytdlp(video_id, to) {
        Ok(()) => {
            PREFER_YTDLP.store(true, Ordering::Relaxed);
            Ok(())
        }
        Err(yt_err) => {
            if yt_err.contains("install yt-dlp") {
                Err(format!("{direct_err} (install yt-dlp to enable full playback fallback)"))
            } else {
                Err(yt_err)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn upgrades_google_thumbnails() {
        assert_eq!(
            upgrade_thumb("https://yt3.googleusercontent.com/abc=w120-h120-l90-rj"),
            "https://yt3.googleusercontent.com/abc=w544-h544-l90-rj"
        );
        assert_eq!(
            upgrade_thumb("https://example.com/cover.jpg"),
            "https://example.com/cover.jpg"
        );
    }

    #[test]
    fn parses_song_search_row() {
        let row = json!({
            "playlistItemData": { "videoId": "J7p4bzqLvCw" },
            "flexColumns": [
                { "musicResponsiveListItemFlexColumnRenderer": { "text": { "runs": [
                    { "text": "Blinding Lights", "navigationEndpoint": { "watchEndpoint": { "videoId": "J7p4bzqLvCw" } } }
                ] } } },
                { "musicResponsiveListItemFlexColumnRenderer": { "text": { "runs": [
                    { "text": "The Weeknd", "navigationEndpoint": { "browseEndpoint": {
                        "browseId": "UClYV6hHlupm_S_ObS1W-DYw",
                        "browseEndpointContextSupportedConfigs": { "browseEndpointContextMusicConfig": { "pageType": "MUSIC_PAGE_TYPE_ARTIST" } }
                    } } },
                    { "text": " • " },
                    { "text": "After Hours", "navigationEndpoint": { "browseEndpoint": {
                        "browseId": "MPREb_TH6Wut5eTMQ",
                        "browseEndpointContextSupportedConfigs": { "browseEndpointContextMusicConfig": { "pageType": "MUSIC_PAGE_TYPE_ALBUM" } }
                    } } },
                    { "text": " • " },
                    { "text": "3:22" }
                ] } } }
            ],
            "thumbnail": { "musicThumbnailRenderer": { "thumbnail": { "thumbnails": [
                { "url": "https://yt3.googleusercontent.com/xyz=w120-h120-l90-rj" }
            ] } } }
        });
        let t = parse_song_item(&row, "", None, "", None, None).unwrap();
        assert_eq!(t.id, "ytm:J7p4bzqLvCw");
        assert_eq!(t.source, "ytm");
        assert_eq!(t.stream, "ytm:J7p4bzqLvCw");
        assert_eq!(t.title, "Blinding Lights");
        assert_eq!(t.artist, "The Weeknd");
        assert_eq!(t.album, "After Hours");
        assert_eq!(t.duration, 202.0);
        assert_eq!(t.artist_id.as_deref(), Some("UClYV6hHlupm_S_ObS1W-DYw"));
        assert_eq!(t.album_id.as_deref(), Some("MPREb_TH6Wut5eTMQ"));
        assert_eq!(t.art.as_deref(), Some("https://yt3.googleusercontent.com/xyz=w544-h544-l90-rj"));
        assert!(t.downloadable);
    }

    #[test]
    fn picks_mp4_audio_and_highest_bitrate() {
        let player = json!({
            "streamingData": {
                "adaptiveFormats": [
                    { "mimeType": "video/mp4; codecs=\"avc1\"", "bitrate": 900000, "url": "https://v" },
                    { "mimeType": "audio/webm; codecs=\"opus\"", "bitrate": 160000, "url": "https://opus", "approxDurationMs": "201000" },
                    { "mimeType": "audio/mp4; codecs=\"mp4a.40.2\"", "bitrate": 128000, "url": "https://mp4-low", "approxDurationMs": "201000" },
                    { "mimeType": "audio/mp4; codecs=\"mp4a.40.2\"", "averageBitrate": 256000, "bitrate": 260000, "url": "https://mp4-hi", "approxDurationMs": "201000" },
                    { "mimeType": "audio/mp4; codecs=\"mp4a.40.2\"", "bitrate": 320000, "signatureCipher": "s=abc" }
                ]
            }
        });
        let c = extract_audio_candidates(&player);
        assert_eq!(c.len(), 2);
        assert_eq!(c[0].url, "https://mp4-hi");
        assert_eq!(c[0].ext, "m4a");
        assert_eq!(c[1].url, "https://mp4-low");
        assert_eq!(c[1].ext, "m4a");
    }

    #[test]
    fn rejects_short_preview_durations() {
        assert!(!duration_matches(30_000, Some(200_000)));
        assert!(duration_matches(195_000, Some(200_000)));
        assert!(duration_matches(201_573, Some(202_000)));
        assert!(duration_matches(30_000, None));
    }

    #[test]
    #[ignore = "hits live YouTube Music InnerTube endpoints"]
    fn live_catalog_resolve_and_decode() {
        let cat = search_catalog("Blinding Lights");
        assert!(!cat.songs.is_empty(), "expected songs, failed={:?}", cat.failed);
        assert!(!cat.albums.is_empty(), "expected albums, failed={:?}", cat.failed);
        assert!(!cat.artists.is_empty(), "expected artists, failed={:?}", cat.failed);
        assert!(!cat.playlists.is_empty(), "expected playlists, failed={:?}", cat.failed);

        let alb = browse_album(&cat.albums[0].id).expect("browse_album");
        assert!(!alb.tracks.is_empty(), "album tracks should not be empty");

        let art = browse_artist(&cat.artists[0].id).expect("browse_artist");
        assert!(!art.songs.is_empty(), "artist top songs should not be empty");

        let pl = browse_playlist(&cat.playlists[0].id).expect("browse_playlist");
        assert!(!pl.tracks.is_empty(), "playlist tracks should not be empty");

        let song = &cat.songs[0];
        let vid = song.id.strip_prefix("ytm:").expect("ytm id");
        let tmp = std::env::temp_dir().join(format!("sono-ytm-live-{}.m4a", std::process::id()));
        fetch_to(vid, Some(&song.title), Some(&song.artist), Some(song.duration), &tmp).expect("fetch_to");
        let audio = crate::audio::decode(&tmp).expect("symphonia decode");
        let _ = std::fs::remove_file(&tmp);
        assert!(audio.duration() > 120.0, "decoded full track, got {}s", audio.duration());
        println!(
            "OK: {} songs, {} albums, {} artists, {} playlists; album={} tracks, artist={} songs, playlist={} tracks; decoded {:.1}s ({} Hz)",
            cat.songs.len(), cat.albums.len(), cat.artists.len(), cat.playlists.len(),
            alb.tracks.len(), art.songs.len(), pl.tracks.len(),
            audio.duration(), audio.sample_rate
        );
    }
}

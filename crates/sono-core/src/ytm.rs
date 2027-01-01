//! YouTube Music via InnerTube, matching Convx's client architecture.
//!
//! - Catalog search and playlist/home browsing talk to
//!   `https://music.youtube.com/youtubei/v1/{search,browse}` as `WEB_REMIX`.
//! - Stream resolution talks to `https://music.youtube.com/youtubei/v1/player`
//!   using Convx's fallback client chain (`ANDROID_VR_1_43_32`, `IOS`, `VISIONOS`, etc.),
//!   rejects short previews, and probes real bytes past the first 1.5 MB (matching Convx's
//!   `AudioStreamProbe.kt`) so 1 MB-capped streams are caught immediately.
//! - Direct streams download in bounded 1 MB `Range` chunks (matching Convx's
//!   `ChunkedDataSource.kt`). On desktop, when YouTube bot-gates or 403-caps direct
//!   unauthenticated clients, falls back to `yt-dlp` (which uses the same EJS solver Convx
//!   bundles).
//!
//! All HTTP goes through `net` (`ureq` + `rustls`), so offline mode is always respected and
//! it builds on Linux, macOS, Windows, and Android.

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use crate::net;
use crate::online::{clock_secs, norm, WebTrack};

const API_BASE: &str = "https://music.youtube.com/youtubei/v1";
const ORIGIN: &str = "https://music.youtube.com";
const REFERER: &str = "https://music.youtube.com/";
const YT_ORIGIN: &str = "https://www.youtube.com";
const UA_WEB: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/141.0.0.0 Safari/537.36";

const FILTER_SONGS: &str = "EgWKAQIIAWoKEAkQBRAKEAMQBA%3D%3D";
const FILTER_VIDEOS: &str = "EgWKAQIQAWoKEAkQBRAKEAMQBA%3D%3D";
const FILTER_PLAYLISTS: &str = "EgWKAQIoAWoKEAkQBRAKEAMQBA%3D%3D";

const MIN_DURATION_TOLERANCE_MS: i64 = 10_000;
const SHORT_TRACK_THRESHOLD_MS: i64 = 90_000;
const ALTERNATE_TRACK_MIN_GAIN_MS: i64 = 20_000;
const MAX_ALTERNATE_TRACKS: usize = 4;

/// Probe past the initial 1 MB authorization window (matching Convx's `AudioStreamProbe.kt`).
const PROBE_OFFSET: u64 = 1_572_864;
const PROBE_RANGE_BYTES: u64 = 65_536;

/// Prefix stored in `WebTrack::stream` so expiring googlevideo URLs are never persisted.
pub const STREAM_PREFIX: &str = "ytm:";

/// Cached InnerTube session state (`visitorData` from music.youtube.com and `sts` from base.js),
/// matching Convx's `InnerTube.kt` + `PlayerJsFetcher.kt` + `BotDetectionMitigator`.
struct SessionCache {
    visitor_data: Option<String>,
    visitor_at: Option<Instant>,
    sts: Option<i64>,
    sts_at: Option<Instant>,
}

static SESSION: Mutex<SessionCache> = Mutex::new(SessionCache { visitor_data: None, visitor_at: None, sts: None, sts_at: None });

const VISITOR_TTL: Duration = Duration::from_secs(30 * 60);
const STS_TTL: Duration = Duration::from_secs(6 * 60 * 60);

fn fetch_between(haystack: &str, needle: &str, end_char: char) -> Option<String> {
    let start = haystack.find(needle)? + needle.len();
    let rest = &haystack[start..];
    let end = rest.find(end_char)?;
    let val = rest[..end].trim();
    (!val.is_empty()).then(|| val.to_string())
}

fn fetch_digits_after(haystack: &str, needle: &str) -> Option<i64> {
    let start = haystack.find(needle)? + needle.len();
    let rest = haystack[start..].trim_start();
    let rest = rest.strip_prefix(':').or_else(|| rest.strip_prefix('=')).unwrap_or(rest).trim_start();
    let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    digits.parse::<i64>().ok().filter(|&v| v > 10_000)
}

fn extract_player_hash(iframe_api: &str) -> Option<String> {
    let marker = "/player/";
    let mut search = iframe_api;
    while let Some(pos) = search.find(marker) {
        let after = &search[pos + marker.len()..];
        let after = after.strip_prefix('\\').unwrap_or(after);
        let hash: String = after.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-').collect();
        if hash.len() >= 6 && hash.len() <= 16 {
            return Some(hash);
        }
        search = after;
    }
    None
}

/// Extract a protobuf-in-base64 `visitorData` token (`Cg...`) from `sw.js_data` or HTML.
fn find_visitor_data(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut i = 0;
    while i + 42 < bytes.len() {
        if bytes[i] == b'C' && bytes[i + 1] == b'g' && (i == 0 || bytes[i - 1] == b'"') {
            let mut end = i + 2;
            while end < bytes.len() && (bytes[end].is_ascii_alphanumeric() || matches!(bytes[end], b'_' | b'%' | b'-')) {
                end += 1;
            }
            if end - i >= 42 {
                return Some(text[i..end].to_string());
            }
            i = end;
            continue;
        }
        i += 1;
    }
    None
}

fn get_visitor_data(force_refresh: bool) -> Option<String> {
    if net::blocked() {
        return None;
    }
    if !force_refresh {
        let c = SESSION.lock().unwrap();
        if let (Some(vd), Some(at)) = (&c.visitor_data, c.visitor_at)
            && at.elapsed() < VISITOR_TTL
        {
            return Some(vd.clone());
        }
    }
    // Fast path from Armonia's Innertube.kt: YouTube's tiny service-worker bootstrap.
    let vd = net::get_within("https://www.youtube.com/sw.js_data", &[], UA_WEB, Duration::from_secs(6))
        .ok()
        .and_then(|b| find_visitor_data(&String::from_utf8_lossy(&b)))
        .or_else(|| {
            let bytes = net::get_within(REFERER, &[], UA_WEB, Duration::from_secs(8)).ok()?;
            let html = String::from_utf8_lossy(&bytes);
            fetch_between(&html, "\"VISITOR_DATA\":\"", '"').or_else(|| fetch_between(&html, "\"visitorData\":\"", '"'))
        })?;
    let mut c = SESSION.lock().unwrap();
    c.visitor_data = Some(vd.clone());
    c.visitor_at = Some(Instant::now());
    Some(vd)
}

fn get_signature_timestamp() -> Option<i64> {
    if net::blocked() {
        return None;
    }
    {
        let c = SESSION.lock().unwrap();
        if let (Some(sts), Some(at)) = (c.sts, c.sts_at)
            && at.elapsed() < STS_TTL
        {
            return Some(sts);
        }
    }
    let iframe_bytes = net::get_within("https://www.youtube.com/iframe_api", &[], UA_WEB, Duration::from_secs(8)).ok()?;
    let iframe_text = String::from_utf8_lossy(&iframe_bytes);
    let hash = extract_player_hash(&iframe_text)?;
    let js_url = format!("https://www.youtube.com/s/player/{hash}/player_ias.vflset/en_GB/base.js");
    let js_bytes = net::get_within(&js_url, &[], UA_WEB, Duration::from_secs(12)).ok()?;
    let js_text = String::from_utf8_lossy(&js_bytes);
    let sts = fetch_digits_after(&js_text, "signatureTimestamp")
        .or_else(|| fetch_digits_after(&js_text, "sts"))?;
    let mut c = SESSION.lock().unwrap();
    c.sts = Some(sts);
    c.sts_at = Some(Instant::now());
    Some(sts)
}

static DIRECT_FAILS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
const MAX_CONSECUTIVE_DIRECT_FAILS: usize = 3;

#[cfg(not(any(target_os = "android", target_os = "ios")))]
static PREFER_YTDLP: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

const STAND_DOWN_TTL: Duration = Duration::from_secs(2 * 60);
const REFUSALS_BEFORE_STAND_DOWN: usize = 3;

/// Per-client adaptive state (modeled on Armonia's `StreamResolver.kt`): remembers the
/// last working client so future songs resolve in 1 round trip, and stands refused clients
/// down for 2 minutes so dead identities don't stall every song.
struct ClientHealth {
    preferred: Option<usize>,
    stand_down_until: HashMap<String, Instant>,
    refusals: HashMap<usize, HashSet<String>>,
}

static CLIENT_HEALTH: Mutex<Option<ClientHealth>> = Mutex::new(None);

fn with_health<R>(f: impl FnOnce(&mut ClientHealth) -> R) -> R {
    let mut guard = CLIENT_HEALTH.lock().unwrap_or_else(|e| e.into_inner());
    let h = guard.get_or_insert_with(|| ClientHealth { preferred: None, stand_down_until: HashMap::new(), refusals: HashMap::new() });
    f(h)
}

fn client_key(idx: usize) -> String {
    let c = PLAYER_CLIENTS[idx];
    format!("*|{}@{}", c.name, c.version)
}

fn track_client_key(video_id: &str, idx: usize) -> String {
    let c = PLAYER_CLIENTS[idx];
    format!("{video_id}|{}@{}", c.name, c.version)
}

fn client_order(video_id: &str) -> Vec<usize> {
    let now = Instant::now();
    with_health(|h| {
        h.stand_down_until.retain(|_, &mut until| until > now);
        let base: Vec<usize> = match h.preferred {
            Some(p) if p < PLAYER_CLIENTS.len() => std::iter::once(p).chain((0..PLAYER_CLIENTS.len()).filter(|&i| i != p)).collect(),
            _ => (0..PLAYER_CLIENTS.len()).collect(),
        };
        let active: Vec<usize> = base
            .iter()
            .copied()
            .filter(|&i| !h.stand_down_until.contains_key(&client_key(i)) && !h.stand_down_until.contains_key(&track_client_key(video_id, i)))
            .collect();
        if active.is_empty() {
            // Every client stood down — clear so a fresh direct pass can run.
            h.stand_down_until.clear();
            base
        } else {
            active
        }
    })
}

fn mark_client_served(idx: usize) {
    with_health(|h| {
        h.refusals.remove(&idx);
        h.preferred = Some(idx);
    });
}

fn mark_client_refused(video_id: &str, idx: usize, session_wide: bool) {
    let until = Instant::now() + STAND_DOWN_TTL;
    with_health(|h| {
        if session_wide {
            h.stand_down_until.insert(client_key(idx), until);
            if h.preferred == Some(idx) {
                h.preferred = None;
            }
            return;
        }
        h.stand_down_until.insert(track_client_key(video_id, idx), until);
        let set = h.refusals.entry(idx).or_default();
        set.insert(video_id.to_string());
        if set.len() >= REFUSALS_BEFORE_STAND_DOWN {
            h.refusals.remove(&idx);
            h.stand_down_until.insert(client_key(idx), until);
            if h.preferred == Some(idx) {
                h.preferred = None;
            }
        }
    });
}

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
    /// Sent only by browser-shaped clients on both the `player` call and media fetches.
    origin: Option<&'static str>,
    use_sts: bool,
    embedded: bool,
}

const WEB_REMIX: YtClient = YtClient {
    name: "WEB_REMIX",
    version: "1.20260707.12.00",
    id: "67",
    user_agent: UA_WEB,
    os_name: None,
    os_version: None,
    device_make: None,
    device_model: None,
    android_sdk: None,
    origin: Some(ORIGIN),
    use_sts: true,
    embedded: false,
};

/// Unauthenticated player clients in fallback order (combining Convx's `VISIONOS` lead
/// with Armonia's updated `PlayerClient.kt` identities). `VISIONOS` with `visitorData`
/// leads because it serves uncapped direct `itag=140` AAC MP4 across desktop and mobile.
/// Browser-shaped clients send matching `Origin`/`Referer` on both player and media requests;
/// native app clients send none.
const PLAYER_CLIENTS: &[YtClient] = &[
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
        origin: None,
        use_sts: false,
        embedded: false,
    },
    YtClient {
        name: "ANDROID_MUSIC",
        version: "8.39.42",
        id: "21",
        user_agent: "com.google.android.apps.youtube.music/8.39.42 (Linux; U; Android 15; en_US; Pixel 9 Pro; Build/AP4A.250205.002) gzip",
        os_name: Some("Android"),
        os_version: Some("15"),
        device_make: Some("Google"),
        device_model: Some("Pixel 9 Pro"),
        android_sdk: Some("35"),
        origin: None,
        use_sts: false,
        embedded: false,
    },
    YtClient {
        name: "TVHTML5",
        version: "7.20260707.07.00",
        id: "7",
        user_agent: "Mozilla/5.0(SMART-TV; Linux; Tizen 4.0.0.2) AppleWebkit/605.1.15 (KHTML, like Gecko) SamsungBrowser/9.2 TV Safari/605.1.15",
        os_name: None,
        os_version: None,
        device_make: None,
        device_model: None,
        android_sdk: None,
        origin: Some(YT_ORIGIN),
        use_sts: false,
        embedded: false,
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
        origin: None,
        use_sts: false,
        embedded: false,
    },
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
        origin: None,
        use_sts: false,
        embedded: false,
    },
    YtClient {
        name: "IOS",
        version: "21.29.1",
        id: "5",
        user_agent: "com.google.ios.youtube/21.29.1 (iPhone16,2; U; CPU iOS 18_5 like Mac OS X;)",
        os_name: Some("iPhone"),
        os_version: Some("18.5.22F70"),
        device_make: Some("Apple"),
        device_model: Some("iPhone16,2"),
        android_sdk: None,
        origin: None,
        use_sts: false,
        embedded: false,
    },
    YtClient {
        name: "IOS",
        version: "21.26.4",
        id: "5",
        user_agent: "com.google.ios.youtube/21.26.4 (iPhone16,2; U; CPU iOS 18_3_2 like Mac OS X;)",
        os_name: Some("iPhone"),
        os_version: Some("18.3.2.22D82"),
        device_make: Some("Apple"),
        device_model: Some("iPhone16,2"),
        android_sdk: None,
        origin: None,
        use_sts: false,
        embedded: false,
    },
    YtClient {
        name: "ANDROID",
        version: "21.26.364",
        id: "3",
        user_agent: "com.google.android.youtube/21.26.364 (Linux; U; Android 15; en_US; Pixel 9 Pro; Build/AP4A.250205.002; Cronet/132.0.6834.79) gzip",
        os_name: Some("Android"),
        os_version: Some("15"),
        device_make: Some("Google"),
        device_model: Some("Pixel 9 Pro"),
        android_sdk: Some("35"),
        origin: None,
        use_sts: true,
        embedded: false,
    },
    YtClient {
        name: "TVHTML5_SIMPLY_EMBEDDED_PLAYER",
        version: "2.0",
        id: "85",
        user_agent: "Mozilla/5.0 (PlayStation; PlayStation 4/12.02) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/15.4 Safari/605.1.15",
        os_name: None,
        os_version: None,
        device_make: None,
        device_model: None,
        android_sdk: None,
        origin: Some(YT_ORIGIN),
        use_sts: true,
        embedded: true,
    },
    WEB_REMIX,
];

/// A resolved, validated, playable audio stream from InnerTube.
#[derive(Clone, Debug)]
pub struct ResolvedStream {
    pub url: String,
    pub ext: &'static str,
    pub user_agent: &'static str,
    /// Origin header matching the minting client (sent only for browser-shaped clients).
    pub origin: Option<&'static str>,
    pub duration: f64,
    pub content_length: Option<u64>,
}

// ---------------------------------------------------------------- http

fn client_context_with(c: YtClient, visitor_data: Option<&str>, embed_video_id: Option<&str>) -> Value {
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
    if let Some(vd) = visitor_data {
        obj.insert("visitorData".into(), json!(vd));
    }
    let mut ctx = serde_json::Map::new();
    ctx.insert("client".into(), Value::Object(obj));
    if c.embedded
        && let Some(vid) = embed_video_id
    {
        ctx.insert("thirdParty".into(), json!({ "embedUrl": format!("https://www.youtube.com/watch?v={vid}") }));
    }
    Value::Object(ctx)
}

fn client_context(c: YtClient) -> Value {
    client_context_with(c, None, None)
}

fn post_json(endpoint: &str, client: YtClient, body: Value, timeout: Duration) -> Result<Value, String> {
    post_json_with_visitor(endpoint, client, body, None, timeout)
}

fn post_json_with_visitor(endpoint: &str, client: YtClient, body: Value, visitor_data: Option<&str>, timeout: Duration) -> Result<Value, String> {
    let url = format!("{API_BASE}/{endpoint}?prettyPrint=false");
    let payload = serde_json::to_vec(&body).map_err(|e| e.to_string())?;
    let client_name = format!("X-YouTube-Client-Name: {}", client.id);
    let client_ver = format!("X-YouTube-Client-Version: {}", client.version);
    let origin_hdr = client.origin.map(|o| format!("Origin: {o}"));
    let x_origin_hdr = client.origin.map(|o| format!("X-Origin: {o}"));
    let referer_hdr = client.origin.map(|o| format!("Referer: {o}/"));
    let visitor_hdr = visitor_data.map(|v| format!("X-Goog-Visitor-Id: {v}"));
    let mut headers = vec!["X-Goog-Api-Format-Version: 1", client_name.as_str(), client_ver.as_str()];
    if let Some(oh) = origin_hdr.as_deref() {
        headers.push(oh);
    }
    if let Some(xh) = x_origin_hdr.as_deref() {
        headers.push(xh);
    }
    if let Some(rh) = referer_hdr.as_deref() {
        headers.push(rh);
    }
    if let Some(vh) = visitor_hdr.as_deref() {
        headers.push(vh);
    }
    let bytes = net::post_json_with(&url, &payload, &headers, client.user_agent, timeout)?;
    serde_json::from_slice(&bytes).map_err(|_| "YouTube Music answered with something unexpected".into())
}

#[derive(PartialEq, Eq)]
enum ProbeResult {
    RangeReadable,
    Progressive,
    Refused,
}

fn origin_headers(origin: Option<&str>) -> (Option<String>, Option<String>) {
    match origin {
        Some(o) => (Some(format!("Origin: {o}")), Some(format!("Referer: {o}/"))),
        None => (None, None),
    }
}

fn probe_stream(url: &str, user_agent: &str, origin: Option<&str>, content_length: Option<u64>) -> ProbeResult {
    let start = match content_length {
        Some(len) if len > 0 => PROBE_OFFSET.min(len.saturating_sub(16_384)),
        _ => PROBE_OFFSET,
    };
    let end = match content_length {
        Some(len) if len > 0 => (start + PROBE_RANGE_BYTES - 1).min(len - 1),
        _ => start + PROBE_RANGE_BYTES - 1,
    };
    let (oh, rh) = origin_headers(origin);
    let mut hdrs = Vec::new();
    if let Some(o) = oh.as_deref() {
        hdrs.push(o);
    }
    if let Some(r) = rh.as_deref() {
        hdrs.push(r);
    }
    match net::get_range_with(url, start, end, &hdrs, user_agent, Duration::from_secs(8)) {
        Ok((206, _, _)) => ProbeResult::RangeReadable,
        Ok((200, _, _)) => ProbeResult::Progressive,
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
    arr.last().and_then(|t| t["url"].as_str()).filter(|u| u.starts_with("http")).map(upgrade_thumb)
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

fn parse_plays(s: &str) -> Option<u64> {
    let num = s.to_lowercase();
    let num = num.strip_suffix(" plays").or_else(|| num.strip_suffix(" views"))?.trim();
    let (digits, mult) = match num.chars().last()? {
        'b' => (&num[..num.len() - 1], 1_000_000_000.0),
        'm' => (&num[..num.len() - 1], 1_000_000.0),
        'k' => (&num[..num.len() - 1], 1_000.0),
        _ => (num, 1.0),
    };
    digits.replace(',', "").parse::<f64>().ok().map(|x| (x * mult) as u64)
}

fn make_track(video_id: &str, title: String, artist: String, album: String, duration: f64, art: Option<String>, plays: Option<u64>) -> WebTrack {
    WebTrack {
        id: format!("ytm:{video_id}"),
        source: "ytm".into(),
        title,
        artist,
        album,
        duration,
        art,
        // Stable marker resolved fresh on play so expiring googlevideo URLs aren't stored.
        stream: format!("{STREAM_PREFIX}{video_id}"),
        downloadable: true,
        license: None,
        page: Some(format!("https://music.youtube.com/watch?v={video_id}")),
        genre: None,
        plays,
        isrc: None,
        preview: false,
        canonical: false,
        mine: None,
        quality: None,
        missing: false,
        firsts: 0,
    }
}

fn parse_song_item(r: &Value, default_artist: &str, default_album: &str, default_art: Option<&str>) -> Option<WebTrack> {
    let video_id = r["playlistItemData"]["videoId"]
        .as_str()
        .or_else(|| r["overlay"]["musicItemThumbnailOverlayRenderer"]["content"]["musicPlayButtonRenderer"]["playNavigationEndpoint"]["watchEndpoint"]["videoId"].as_str())
        .or_else(|| flex_runs(r, 0).and_then(|runs| runs.first()).and_then(|x| x["navigationEndpoint"]["watchEndpoint"]["videoId"].as_str()))?;
    if video_id.is_empty() {
        return None;
    }
    let title = flex_runs(r, 0)
        .map(|runs| runs.iter().filter_map(|x| x["text"].as_str()).collect::<String>().trim().to_string())
        .unwrap_or_default();
    if title.is_empty() {
        return None;
    }

    let mut artists = Vec::new();
    let mut album = default_album.to_string();
    let mut duration = clock_secs(&fixed_text(r));
    let mut plays = None;

    for col_idx in 1..4 {
        let Some(runs) = flex_runs(r, col_idx) else { continue };
        for run in runs {
            let text = run["text"].as_str().unwrap_or("").trim();
            if is_separator(text) {
                continue;
            }
            let pt = page_type(&run["navigationEndpoint"]);
            if pt == Some("MUSIC_PAGE_TYPE_ARTIST") || pt == Some("MUSIC_PAGE_TYPE_USER_CHANNEL") {
                artists.push(text.to_string());
            } else if pt == Some("MUSIC_PAGE_TYPE_ALBUM") {
                if album.is_empty() {
                    album = text.to_string();
                }
            } else if is_clock(text) {
                if duration == 0.0 {
                    duration = clock_secs(text);
                }
            } else if is_plays_or_views(text) {
                if plays.is_none() {
                    plays = parse_plays(text);
                }
            } else if matches!(text.to_lowercase().as_str(), "song" | "video" | "single" | "album" | "ep") {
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
    Some(make_track(video_id, title, artist, album, duration, art, plays))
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
    let mut album = String::new();
    if let Some(runs) = r["subtitle"]["runs"].as_array() {
        for run in runs {
            let text = run["text"].as_str().unwrap_or("").trim();
            if is_separator(text) || is_plays_or_views(text) {
                continue;
            }
            match page_type(&run["navigationEndpoint"]) {
                Some("MUSIC_PAGE_TYPE_ARTIST") | Some("MUSIC_PAGE_TYPE_USER_CHANNEL") => artists.push(text.to_string()),
                Some("MUSIC_PAGE_TYPE_ALBUM") => album = text.to_string(),
                _ if artists.is_empty() && !matches!(text.to_lowercase().as_str(), "song" | "video") => artists.push(text.to_string()),
                _ => {}
            }
        }
    }
    Some(make_track(video_id, title, artists.join(", "), album, 0.0, best_thumb(r), None))
}

// ---------------------------------------------------------------- catalog API

fn search_with_filter(query: &str, filter: &str, limit: usize) -> Result<Vec<WebTrack>, String> {
    let v = post_json(
        "search",
        WEB_REMIX,
        json!({ "context": client_context(WEB_REMIX), "query": query, "params": filter }),
        Duration::from_secs(12),
    )?;
    let mut rows = Vec::new();
    find_all(&v, "musicResponsiveListItemRenderer", &mut rows);
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for r in rows {
        if let Some(t) = parse_song_item(r, "", "", None)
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

pub fn search_songs(query: &str, limit: usize) -> Result<Vec<WebTrack>, String> {
    search_with_filter(query, FILTER_SONGS, limit)
}

/// Split a video title like `"Drake - Too Good ft. Rihanna"` into `("Drake", "Too Good ft. Rihanna")`
/// so label/fan-channel uploads match cleanly when a track is missing from `FILTER_SONGS`.
fn split_video_title(title: &str) -> Option<(String, String)> {
    let (a, b) = title.split_once(" - ")?;
    let a = a.trim();
    let b = b.trim();
    if a.is_empty() || b.is_empty() || a.len() > 80 {
        return None;
    }
    Some((a.to_string(), b.to_string()))
}

/// Search YouTube Music videos (used as a fallback when a song is missing from `FILTER_SONGS`,
/// e.g. tracks only indexed as videos or audio uploads). Version tags and duration checks in
/// `catalog::confidence` still reject remixes, covers, slowed/sped-up edits, and karaoke.
pub fn search_videos(query: &str, limit: usize) -> Result<Vec<WebTrack>, String> {
    let mut tracks = search_with_filter(query, FILTER_VIDEOS, limit)?;
    for t in &mut tracks {
        if let Some((artist, clean_title)) = split_video_title(&t.title) {
            t.artist = artist;
            t.title = clean_title;
        }
    }
    Ok(tracks)
}

/// What someone typing `input` probably means to search for, likeliest first.
pub fn suggestions(input: &str) -> Result<Vec<String>, String> {
    let v = post_json(
        "music/get_search_suggestions",
        WEB_REMIX,
        json!({ "context": client_context(WEB_REMIX), "input": input }),
        Duration::from_secs(4),
    )?;
    Ok(suggested(&v))
}

fn suggested(v: &Value) -> Vec<String> {
    let mut rows = Vec::new();
    find_all(v, "searchSuggestionRenderer", &mut rows);
    let mut out: Vec<String> = Vec::new();
    for r in rows {
        let q = r["navigationEndpoint"]["searchEndpoint"]["query"].as_str().map(|s| s.trim().to_string()).unwrap_or_else(|| runs_text(&r["suggestion"]));
        if !q.is_empty() && !out.contains(&q) {
            out.push(q);
        }
    }
    out
}

/// A public playlist a search found: only its name and who made it, not its songs.
#[derive(Clone, Debug, serde::Serialize, PartialEq)]
pub struct PlaylistHit {
    pub id: String,
    pub title: String,
    pub by: String,
    pub art: Option<String>,
}

pub fn search_playlists(query: &str, limit: usize) -> Result<Vec<PlaylistHit>, String> {
    let v = post_json(
        "search",
        WEB_REMIX,
        json!({ "context": client_context(WEB_REMIX), "query": query, "params": FILTER_PLAYLISTS }),
        Duration::from_secs(12),
    )?;
    Ok(playlists_in(&v, limit))
}

fn playlists_in(v: &Value, limit: usize) -> Vec<PlaylistHit> {
    let mut rows = Vec::new();
    find_all(v, "musicResponsiveListItemRenderer", &mut rows);
    let mut seen = HashSet::new();
    rows.into_iter()
        .filter_map(|r| {
            let id = r["navigationEndpoint"]["browseEndpoint"]["browseId"].as_str()?.strip_prefix("VL")?.to_string();
            let title = flex_runs(r, 0)?.iter().filter_map(|x| x["text"].as_str()).collect::<String>().trim().to_string();
            // "someone • 294K views", sometimes with "Playlist •" in front
            let by = flex_runs(r, 1)
                .into_iter()
                .flatten()
                .filter_map(|x| x["text"].as_str().map(str::trim))
                .find(|t| !is_separator(t) && !is_plays_or_views(t) && !t.eq_ignore_ascii_case("playlist"))
                .unwrap_or_default()
                .to_string();
            (!title.is_empty() && seen.insert(id.clone())).then(|| PlaylistHit { id, title, by, art: best_thumb(r) })
        })
        .take(limit)
        .collect()
}

/// Whether a search is for something long to leave on ("3 hours of chill lofi", "rain
/// sounds for sleep"), rather than a song.
pub fn wants_mix(query: &str) -> bool {
    const LONG: &[&str] = &[
        "hour", "hours", "hr", "hrs", "minutes", "mins", "mix", "mixes", "mixtape", "megamix", "nonstop", "jukebox", "compilation", "sleep", "sleeping", "study", "studying", "relaxing",
        "meditation", "ambience", "ambient", "asmr", "noise", "lofi", "sounds", "set", "concert",
    ];
    let q = norm(query);
    q.split(' ').any(|w| LONG.contains(&w)) || q.contains("lo fi")
}

/// The shortest thing that counts as a long mix, in seconds.
const MIX_AT_LEAST: f64 = 15.0 * 60.0;

/// Long mixes for a search, as what they are: videos. They carry no audio address (`stream`
/// is empty): whoever shows them opens `page`, or plays the video itself.
pub fn search_mixes(query: &str, limit: usize) -> Result<Vec<WebTrack>, String> {
    Ok(search_with_filter(query, FILTER_VIDEOS, 40)?.into_iter().filter_map(as_mix).take(limit).collect())
}

fn as_mix(t: WebTrack) -> Option<WebTrack> {
    let id = t.id.strip_prefix("ytm:")?.to_string();
    if t.duration < MIX_AT_LEAST {
        return None;
    }
    Some(WebTrack {
        id: format!("youtube:{id}"),
        source: "youtube".into(),
        stream: String::new(),
        downloadable: false,
        page: Some(format!("https://www.youtube.com/watch?v={id}")),
        ..t
    })
}

/// Browse a YouTube / YouTube Music playlist via InnerTube. Returns `(name, picture, tracks)`.
pub fn browse_playlist(id_or_list: &str) -> Result<(String, Option<String>, Vec<WebTrack>), String> {
    let clean = id_or_list.strip_prefix("VL").unwrap_or(id_or_list);
    let browse_id = format!("VL{clean}");
    let v = post_json(
        "browse",
        WEB_REMIX,
        json!({ "context": client_context(WEB_REMIX), "browseId": browse_id }),
        Duration::from_secs(15),
    )?;
    let hdr = find_first(&v, "musicResponsiveHeaderRenderer").or_else(|| find_first(&v, "musicDetailHeaderRenderer"));
    let title = hdr.map(|h| runs_text(&h["title"])).filter(|s| !s.is_empty()).unwrap_or_else(|| "YouTube playlist".into());
    let art = hdr.and_then(best_thumb);
    let mut rows = Vec::new();
    find_all(&v, "musicResponsiveListItemRenderer", &mut rows);
    let mut seen = HashSet::new();
    let mut tracks = Vec::new();
    for r in rows {
        if let Some(t) = parse_song_item(r, "", "", None)
            && seen.insert(t.id.clone())
        {
            tracks.push(t);
        }
    }
    Ok((title, art, tracks))
}

/// The names in a YouTube / YouTube Music playlist, all of them (it's listed 100 at a time):
/// `(name, picture, songs)`. For bringing a playlist over; nothing here plays anything.
pub fn playlist_names(list_id: &str) -> Result<(String, Option<String>, Vec<crate::online::Wanted>), String> {
    let ask = |body: Value| post_json("browse", WEB_REMIX, body, Duration::from_secs(15));
    let mut page = ask(json!({ "context": client_context(WEB_REMIX), "browseId": format!("VL{list_id}") }))?;
    let (name, picture) = playlist_header(&page);
    let mut songs = Vec::new();
    let mut asked = HashSet::new();
    // (5,000 songs is the most a YouTube playlist holds)
    for _ in 0..60 {
        let (more, next) = playlist_page(&page);
        songs.extend(more);
        let Some(token) = next.filter(|t| asked.insert(t.clone())) else { break };
        // a later page that doesn't come: what's been read so far still counts
        let Ok(p) = ask(json!({ "context": client_context(WEB_REMIX), "continuation": token })) else { break };
        page = p;
    }
    Ok((name, picture, songs))
}

fn playlist_header(v: &Value) -> (String, Option<String>) {
    let hdr = find_first(v, "musicResponsiveHeaderRenderer").or_else(|| find_first(v, "musicDetailHeaderRenderer"));
    let name = hdr.map(|h| runs_text(&h["title"])).filter(|s| !s.is_empty()).unwrap_or_else(|| "YouTube playlist".into());
    (name, hdr.and_then(best_thumb))
}

/// One page of a playlist: its songs, and the token that asks for the next page.
fn playlist_page(v: &Value) -> (Vec<crate::online::Wanted>, Option<String>) {
    // (only the playlist itself: the page can suggest other songs below it)
    let list = find_first(v, "musicPlaylistShelfRenderer").unwrap_or(v);
    let mut rows = Vec::new();
    find_all(list, "musicResponsiveListItemRenderer", &mut rows);
    let songs = rows
        .into_iter()
        .filter_map(|r| {
            let t = parse_song_item(r, "", "", None)?;
            // a video someone uploaded: its title is whatever they typed, often "Artist - Song"
            let kind = find_first(r, "musicVideoType").and_then(Value::as_str).unwrap_or_default();
            let upload = kind == "MUSIC_VIDEO_TYPE_UGC";
            let mut w = if upload {
                crate::online::split_artist_title(&t.title, &t.artist)
            } else {
                crate::online::Wanted { title: crate::online::tidy_title(&t.title, &t.artist), artist: t.artist.clone(), ..Default::default() }
            };
            if w.title.is_empty() {
                w.title = t.title;
            }
            w.album = t.album;
            // a video runs longer than its song, often by a minute (an intro, credits): matching
            // by that length would turn the right song down
            w.duration = if kind.is_empty() || kind == "MUSIC_VIDEO_TYPE_ATV" { t.duration } else { 0.0 };
            Some(w)
        })
        .collect();
    let next = find_first(list, "continuationCommand").and_then(|c| c["token"].as_str()).filter(|t| !t.is_empty()).map(str::to_string);
    (songs, next)
}

/// Popular / home songs for Discover.
pub fn home_songs() -> Result<Vec<WebTrack>, String> {
    if let Ok(v) = post_json(
        "browse",
        WEB_REMIX,
        json!({ "context": client_context(WEB_REMIX), "browseId": "FEmusic_home" }),
        Duration::from_secs(12),
    ) {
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
            if let Some(t) = parse_song_item(r, "", "", None)
                && seen.insert(t.id.clone())
            {
                out.push(t);
            }
        }
        if !out.is_empty() {
            return Ok(out.into_iter().take(40).collect());
        }
    }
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
            if !mime.starts_with("audio/") || mime.to_lowercase().contains("opus") {
                continue;
            }
            let Some(url) = f["url"].as_str().filter(|u| u.starts_with("https://") || u.starts_with("http://")) else {
                continue;
            };
            let ext = "m4a";
            let bitrate = f["averageBitrate"].as_i64().or_else(|| f["bitrate"].as_i64()).unwrap_or(0);
            let content_length = f["contentLength"].as_str().and_then(|s| s.parse::<u64>().ok()).filter(|&n| n > 0);
            out.push(Candidate { url: url.to_string(), mime: mime.to_string(), bitrate, duration_ms: format_duration_ms(f), content_length, ext });
        }
    }
    out.sort_by(|a, b| {
        let a_mp4 = a.mime.starts_with("audio/mp4");
        let b_mp4 = b.mime.starts_with("audio/mp4");
        b_mp4.cmp(&a_mp4).then_with(|| b.bitrate.cmp(&a.bitrate))
    });
    out
}

fn looks_like_bot_check(reason: &str) -> bool {
    let l = reason.to_lowercase();
    !l.contains("confirm your age")
        && !l.contains("inappropriate")
        && (l.contains("not a bot") || l.contains("unusual traffic") || l.contains("please sign in") || l.contains("sign in to confirm"))
}

fn resolve_direct_once(video_id: &str, expected_duration_ms: Option<i64>, visitor_data: Option<&str>) -> (Result<ResolvedStream, String>, bool) {
    let mut progressive_fallback: Option<ResolvedStream> = None;
    let mut saw_short_preview = false;
    let mut saw_session_challenge = false;
    let mut sts: Option<i64> = None;
    let mut sts_fetched = false;
    let mut last_reason = String::new();

    for idx in client_order(video_id) {
        let client = PLAYER_CLIENTS[idx];
        if net::blocked() {
            return (Err(net::BLOCKED_WHY.into()), false);
        }
        let mut body = serde_json::Map::new();
        body.insert("context".into(), client_context_with(client, visitor_data, Some(video_id)));
        body.insert("videoId".into(), json!(video_id));
        if client.use_sts {
            if !sts_fetched {
                sts = get_signature_timestamp();
                sts_fetched = true;
            }
            if let Some(s) = sts {
                body.insert("playbackContext".into(), json!({ "contentPlaybackContext": { "signatureTimestamp": s } }));
            }
        }
        let Ok(player) = post_json_with_visitor("player", client, Value::Object(body), visitor_data, Duration::from_secs(8)) else {
            continue;
        };
        if player["playabilityStatus"]["status"].as_str() != Some("OK") {
            let status = player["playabilityStatus"]["status"].as_str().unwrap_or("");
            let reason = player["playabilityStatus"]["reason"].as_str().unwrap_or("");
            let is_bot = status == "LOGIN_REQUIRED" && looks_like_bot_check(reason);
            if status == "LOGIN_REQUIRED" {
                saw_session_challenge = true;
            }
            if !reason.is_empty() {
                last_reason = reason.to_string();
            }
            mark_client_refused(video_id, idx, is_bot);
            continue;
        }
        let video_ms = player["videoDetails"]["lengthSeconds"].as_str().and_then(|s| s.parse::<i64>().ok()).map(|s| s * 1000);
        let expected = expected_duration_ms.or(video_ms);

        let mut usable = false;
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
                origin: client.origin,
                duration: c.duration_ms.or(video_ms).unwrap_or(0) as f64 / 1000.0,
                content_length: c.content_length,
            };
            match probe_stream(&stream.url, client.user_agent, stream.origin, stream.content_length) {
                ProbeResult::RangeReadable => {
                    mark_client_served(idx);
                    return (Ok(stream), false);
                }
                ProbeResult::Progressive => {
                    usable = true;
                    if progressive_fallback.is_none() {
                        progressive_fallback = Some(stream);
                    }
                }
                ProbeResult::Refused => {}
            }
        }
        if !usable {
            mark_client_refused(video_id, idx, false);
        }
    }

    if let Some(stream) = progressive_fallback {
        return (Ok(stream), false);
    }
    if saw_short_preview {
        return (Err("only a short preview was returned for that song".into()), false);
    }
    let err = if last_reason.is_empty() {
        "couldn't get a playable audio stream from YouTube Music".into()
    } else {
        format!("YouTube Music couldn't play that song: {last_reason}")
    };
    (Err(err), saw_session_challenge)
}

fn resolve_direct(video_id: &str, expected_duration_ms: Option<i64>) -> Result<ResolvedStream, String> {
    let vd = get_visitor_data(false);
    let (first, session_challenge) = resolve_direct_once(video_id, expected_duration_ms, vd.as_deref());
    if first.is_ok() || !session_challenge || net::blocked() {
        return first;
    }
    // Rotate visitorData once and retry (matching Convx's BotDetectionMitigator).
    let fresh_vd = get_visitor_data(true);
    if fresh_vd.is_some() && fresh_vd != vd {
        let (retry, _) = resolve_direct_once(video_id, expected_duration_ms, fresh_vd.as_deref());
        if retry.is_ok() {
            return retry;
        }
    }
    first
}

/// Resolve a `ytm` videoId into a playable, duration-checked, 1.5 MB range-probed audio URL.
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

/// Download a resolved YouTube Music stream in bounded 1 MB range requests, matching
/// Convx's `ChunkedDataSource`.
pub fn download_stream(stream: &ResolvedStream, to: &Path) -> Result<(), String> {
    use std::io::Write;
    const CHUNK_BYTES: u64 = 1024 * 1024;
    if let Some(dir) = to.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("couldn't make {} ({e})", dir.display()))?;
    }
    let tmp = to.with_extension("part");
    let mut file = std::fs::File::create(&tmp).map_err(|e| format!("couldn't save the song ({e})"))?;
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
            let (oh, rh) = origin_headers(stream.origin);
            let mut hdrs = Vec::new();
            if let Some(o) = oh.as_deref() {
                hdrs.push(o);
            }
            if let Some(r) = rh.as_deref() {
                hdrs.push(r);
            }
            let (status, range_total, body) = net::get_range_with(&stream.url, offset, end, &hdrs, stream.user_agent, Duration::from_secs(30))?;
            if status == 416 {
                break;
            }
            if status != 206 && status != 200 {
                return Err(format!("couldn't download that song (HTTP {status})"));
            }
            if total.is_none() {
                total = range_total;
            }
            if body.is_empty() {
                break;
            }
            file.write_all(&body).map_err(|e| format!("couldn't save the song ({e})"))?;
            let got = body.len() as u64;
            let asked = end - offset + 1;
            offset += got;
            if status == 200 || got < asked {
                break;
            }
        }
        file.flush().map_err(|e| format!("couldn't save the song ({e})"))?;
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

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn download_with_ytdlp(video_id: &str, to: &Path) -> Result<(), String> {
    if net::blocked() {
        return Err(net::BLOCKED_WHY.into());
    }
    if let Some(dir) = to.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("couldn't make {} ({e})", dir.display()))?;
    }
    let tmp = to.with_extension("ytm.part.m4a");
    let _ = std::fs::remove_file(&tmp);
    let url = format!("https://www.youtube.com/watch?v={video_id}");
    #[allow(unused_mut)]
    let mut cmd = std::process::Command::new("yt-dlp");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = cmd
        .args(["-f", "140/bestaudio[ext=m4a]/bestaudio[acodec^=mp4a]", "--no-playlist", "--no-warnings", "--no-progress", "--force-overwrites", "-o"])
        .arg(&tmp)
        .arg(&url)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                "YouTube Music blocked the direct stream; install yt-dlp to play full tracks".to_string()
            } else {
                format!("couldn't run yt-dlp ({e})")
            }
        })?;
    let status = loop {
        if net::blocked() {
            let _ = child.kill();
            let _ = child.wait();
            let _ = std::fs::remove_file(&tmp);
            return Err(net::BLOCKED_WHY.into());
        }
        match child.try_wait().map_err(|e| format!("couldn't run yt-dlp ({e})"))? {
            Some(s) => break s,
            None => std::thread::sleep(Duration::from_millis(60)),
        }
    };
    let mut stderr = String::new();
    if let Some(mut e) = child.stderr.take() {
        let _ = std::io::Read::read_to_string(&mut e, &mut stderr);
    }
    if !status.success() || !tmp.exists() {
        let _ = std::fs::remove_file(&tmp);
        let msg = stderr.lines().last().unwrap_or("couldn't download that song");
        return Err(format!("YouTube Music couldn't fetch that song ({msg})"));
    }
    std::fs::rename(&tmp, to).map_err(|e| format!("couldn't save the song ({e})"))
}

/// Try JioSaavn first as a fast direct 320kbps AAC fallback (works on Android and desktop).
fn fetch_via_saavn(title: &str, artist: &str, duration: f64, to: &Path) -> Result<(), String> {
    if title.trim().is_empty() || net::blocked() {
        return Err("no title for fallback".into());
    }
    let want = crate::catalog::Want { title: title.into(), artist: artist.into(), duration, ..Default::default() };
    let q = crate::sources::plain_query(&want);
    if q.is_empty() {
        return Err("empty fallback query".into());
    }
    let found = crate::saavn::search_songs(&q, 10)?;
    let (hit, _) = crate::online::best_match(&want, &found).ok_or_else(|| "not on JioSaavn".to_string())?;
    if net::blocked() {
        return Err(net::BLOCKED_WHY.into());
    }
    let tmp = to.with_extension("saavn.part");
    if let Err(e) = net::download(&hit.stream, &tmp, UA_WEB) {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    std::fs::rename(&tmp, to).map_err(|e| format!("couldn't save the song ({e})"))
}

/// Fetch a full-length YouTube Music track into `to` (direct InnerTube clients first,
/// falling back to JioSaavn and `yt-dlp` on desktop when direct streams are bot-gated or 1 MB-capped).
pub fn fetch_to(video_id: &str, to: &Path) -> Result<(), String> {
    fetch_to_with_meta(video_id, None, None, 0.0, to)
}

/// Same as `fetch_to`, with optional title/artist/duration so a blocked InnerTube stream
/// can immediately fall back to a matching full 320kbps track on JioSaavn (even on Android).
pub fn fetch_to_with_meta(video_id: &str, title: Option<&str>, artist: Option<&str>, duration: f64, to: &Path) -> Result<(), String> {
    if net::blocked() {
        return Err(net::BLOCKED_WHY.into());
    }
    // Only skip direct InnerTube after repeated consecutive failures on this network.
    if DIRECT_FAILS.load(std::sync::atomic::Ordering::Relaxed) >= MAX_CONSECUTIVE_DIRECT_FAILS {
        if let Some(t) = title
            && fetch_via_saavn(t, artist.unwrap_or(""), duration, to).is_ok()
        {
            return Ok(());
        }
        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        return download_with_ytdlp(video_id, to);
        #[cfg(any(target_os = "android", target_os = "ios"))]
        return Err("couldn't get a playable full stream on this device".into());
    }
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    if PREFER_YTDLP.load(std::sync::atomic::Ordering::Relaxed) {
        if let Some(t) = title
            && fetch_via_saavn(t, artist.unwrap_or(""), duration, to).is_ok()
        {
            return Ok(());
        }
        return download_with_ytdlp(video_id, to);
    }
    let direct_err = match resolve_stream(video_id, title, artist, (duration > 0.0).then_some(duration)) {
        Ok(stream) => match download_stream(&stream, to) {
            Ok(()) => {
                DIRECT_FAILS.store(0, std::sync::atomic::Ordering::Relaxed);
                return Ok(());
            }
            Err(e) => e,
        },
        Err(e) => e,
    };
    if !net::blocked() {
        DIRECT_FAILS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }
    if let Some(t) = title
        && fetch_via_saavn(t, artist.unwrap_or(""), duration, to).is_ok()
    {
        return Ok(());
    }
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    match download_with_ytdlp(video_id, to) {
        Ok(()) => {
            PREFER_YTDLP.store(true, std::sync::atomic::Ordering::Relaxed);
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
    #[cfg(any(target_os = "android", target_os = "ios"))]
    Err(direct_err)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_playlist_pages() {
        let row = |title: &str, artist: &str, kind: &str| {
            json!({ "musicResponsiveListItemRenderer": {
                "playlistItemData": { "videoId": "abc" },
                "overlay": { "watchEndpointMusicConfig": { "musicVideoType": kind } },
                "flexColumns": [
                    { "musicResponsiveListItemFlexColumnRenderer": { "text": { "runs": [{ "text": title }] } } },
                    { "musicResponsiveListItemFlexColumnRenderer": { "text": { "runs": [{ "text": artist, "navigationEndpoint": { "browseEndpoint": { "browseEndpointContextSupportedConfigs": { "browseEndpointContextMusicConfig": { "pageType": "MUSIC_PAGE_TYPE_ARTIST" } } } } }] } } }
                ],
                "fixedColumns": [{ "musicResponsiveListItemFixedColumnRenderer": { "text": { "runs": [{ "text": "3:20" }] } } }]
            } })
        };
        let page = json!({ "contents": { "musicPlaylistShelfRenderer": { "contents": [
            row("Stand by Me", "Ben E. King", "MUSIC_VIDEO_TYPE_ATV"),
            row("Creed - Higher (Official Video)", "someone", "MUSIC_VIDEO_TYPE_UGC"),
            row("Stand by Me", "Ben E. King", "MUSIC_VIDEO_TYPE_ATV"),
            { "continuationItemRenderer": { "continuationEndpoint": { "continuationCommand": { "token": "next" } } } }
        ] }, "suggested": row("Not in it", "Nobody", "MUSIC_VIDEO_TYPE_ATV") } });
        let (songs, next) = playlist_page(&page);
        let names: Vec<_> = songs.iter().map(|w| (w.title.as_str(), w.artist.as_str(), w.duration)).collect();
        assert_eq!(names, [("Stand by Me", "Ben E. King", 200.0), ("Higher", "Creed", 0.0), ("Stand by Me", "Ben E. King", 200.0)]);
        assert_eq!(next.as_deref(), Some("next"));
    }

    #[test]
    fn reads_suggestions_playlists_and_mixes() {
        let v = json!({ "contents": [
            { "searchSuggestionRenderer": { "suggestion": { "runs": [{ "text": "blinding li" }, { "text": "ghts" }] }, "navigationEndpoint": { "searchEndpoint": { "query": "blinding lights" } } } },
            { "searchSuggestionRenderer": { "suggestion": { "runs": [{ "text": "blinding li" }, { "text": "ght" }] } } },
            { "searchSuggestionRenderer": { "suggestion": { "runs": [{ "text": "blinding light" }] } } }
        ] });
        assert_eq!(suggested(&v), ["blinding lights", "blinding light"]);

        let row = |id: &str, title: &str, by: &str| {
            json!({ "musicResponsiveListItemRenderer": {
                "navigationEndpoint": { "browseEndpoint": { "browseId": id } },
                "flexColumns": [
                    { "musicResponsiveListItemFlexColumnRenderer": { "text": { "runs": [{ "text": title }] } } },
                    { "musicResponsiveListItemFlexColumnRenderer": { "text": { "runs": [{ "text": by }, { "text": " • " }, { "text": "294K views" }] } } }
                ]
            } })
        };
        let v = json!([row("VLPLabc", "Lofi", "someone"), row("VLPLabc", "Lofi again", "someone"), row("UCchannel", "Not a playlist", "x")]);
        assert_eq!(playlists_in(&v, 10), [PlaylistHit { id: "PLabc".into(), title: "Lofi".into(), by: "someone".into(), art: None }]);

        let long = |secs| make_track("abc", "Rain".into(), "Someone".into(), String::new(), secs, None, None);
        assert!(as_mix(long(200.0)).is_none());
        let mix = as_mix(long(3.0 * 3600.0)).unwrap();
        assert_eq!((mix.id.as_str(), mix.stream.as_str(), mix.source.as_str()), ("youtube:abc", "", "youtube"));
        assert!(wants_mix("3 hours of chill lofi music for deep sleep") && wants_mix("Lo-Fi beats"));
        assert!(!wants_mix("blinding lights") && !wants_mix("setfire to the rain"));
    }

    #[test]
    fn upgrades_google_thumbnails() {
        assert_eq!(upgrade_thumb("https://yt3.googleusercontent.com/abc=w120-h120-l90-rj"), "https://yt3.googleusercontent.com/abc=w544-h544-l90-rj");
        assert_eq!(upgrade_thumb("https://example.com/cover.jpg"), "https://example.com/cover.jpg");
    }

    #[test]
    fn parses_song_row_and_plays() {
        let row = json!({
            "playlistItemData": { "videoId": "J7p4bzqLvCw" },
            "flexColumns": [
                { "musicResponsiveListItemFlexColumnRenderer": { "text": { "runs": [
                    { "text": "Blinding Lights", "navigationEndpoint": { "watchEndpoint": { "videoId": "J7p4bzqLvCw" } } }
                ] } } },
                { "musicResponsiveListItemFlexColumnRenderer": { "text": { "runs": [
                    { "text": "The Weeknd", "navigationEndpoint": { "browseEndpoint": {
                        "browseId": "UC123",
                        "browseEndpointContextSupportedConfigs": { "browseEndpointContextMusicConfig": { "pageType": "MUSIC_PAGE_TYPE_ARTIST" } }
                    } } },
                    { "text": " • " },
                    { "text": "After Hours", "navigationEndpoint": { "browseEndpoint": {
                        "browseId": "MPREb_123",
                        "browseEndpointContextSupportedConfigs": { "browseEndpointContextMusicConfig": { "pageType": "MUSIC_PAGE_TYPE_ALBUM" } }
                    } } },
                    { "text": " • " },
                    { "text": "3.7B plays" },
                    { "text": " • " },
                    { "text": "3:22" }
                ] } } }
            ],
            "thumbnail": { "musicThumbnailRenderer": { "thumbnail": { "thumbnails": [
                { "url": "https://yt3.googleusercontent.com/xyz=w120-h120-l90-rj" }
            ] } } }
        });
        let t = parse_song_item(&row, "", "", None).unwrap();
        assert_eq!(t.id, "ytm:J7p4bzqLvCw");
        assert_eq!(t.source, "ytm");
        assert_eq!(t.stream, "ytm:J7p4bzqLvCw");
        assert_eq!(t.title, "Blinding Lights");
        assert_eq!(t.artist, "The Weeknd");
        assert_eq!(t.album, "After Hours");
        assert_eq!(t.duration, 202.0);
        assert_eq!(t.plays, Some(3_700_000_000));
        assert!(!t.preview);
        assert!(t.downloadable);
    }

    #[test]
    fn picks_mp4_audio_and_skips_opus() {
        let player = json!({
            "streamingData": {
                "adaptiveFormats": [
                    { "mimeType": "video/mp4; codecs=\"avc1\"", "bitrate": 900000, "url": "https://v" },
                    { "mimeType": "audio/webm; codecs=\"opus\"", "bitrate": 160000, "url": "https://opus", "approxDurationMs": "201000" },
                    { "mimeType": "audio/mp4; codecs=\"mp4a.40.2\"", "bitrate": 128000, "url": "https://mp4-low", "approxDurationMs": "201000" },
                    { "mimeType": "audio/mp4; codecs=\"mp4a.40.2\"", "averageBitrate": 256000, "bitrate": 260000, "url": "https://mp4-hi", "approxDurationMs": "201000" }
                ]
            }
        });
        let c = extract_audio_candidates(&player);
        assert_eq!(c.len(), 2);
        assert_eq!(c[0].url, "https://mp4-hi");
        assert_eq!(c[0].ext, "m4a");
    }

    #[test]
    fn rejects_short_preview_durations() {
        assert!(!duration_matches(30_000, Some(200_000)));
        assert!(duration_matches(195_000, Some(200_000)));
        assert!(duration_matches(30_000, None));
    }

    #[test]
    fn splits_video_artist_and_title() {
        assert_eq!(split_video_title("Drake - Too Good ft. Rihanna"), Some(("Drake".into(), "Too Good ft. Rihanna".into())));
        assert_eq!(split_video_title("Just A Song Title"), None);
        assert_eq!(split_video_title(" - Empty Artist"), None);
    }

    #[test]
    fn extracts_visitor_data_from_sw_js_data() {
        let sample = ")]}'\n[[\"x\",\"CgtoQmtxaXY2X0lfZyiX_N7Z1234567890abcdefghijklmno\"]]";
        assert_eq!(find_visitor_data(sample).as_deref(), Some("CgtoQmtxaXY2X0lfZyiX_N7Z1234567890abcdefghijklmno"));
        assert_eq!(find_visitor_data("no token here"), None);
    }

    #[test]
    fn distinguishes_bot_check_from_age_gate() {
        assert!(looks_like_bot_check("Sign in to confirm you're not a bot"));
        assert!(looks_like_bot_check("Please sign in"));
        assert!(!looks_like_bot_check("Sign in to confirm your age"));
        assert!(!looks_like_bot_check("This video may be inappropriate for some users"));
    }

    #[test]
    fn prefers_last_working_client_and_stands_down_refused_ones() {
        // Use a dedicated test state check via the shared helper without leaking across tests.
        let vid = "test_vid_client_order";
        with_health(|h| {
            h.preferred = None;
            h.stand_down_until.clear();
            h.refusals.clear();
        });
        assert_eq!(client_order(vid)[0], 0);
        mark_client_served(3);
        assert_eq!(client_order(vid)[0], 3);
        mark_client_refused(vid, 3, true);
        assert!(!client_order(vid).contains(&3));
        with_health(|h| {
            h.preferred = None;
            h.stand_down_until.clear();
            h.refusals.clear();
        });
    }

    #[test]
    #[ignore]
    fn live_direct_visionos_downloads_and_decodes_full_track() {
        let stream = resolve_stream("4NRXx6U8ABQ", Some("Blinding Lights"), Some("The Weeknd"), Some(200.0)).expect("resolve direct stream");
        assert!(stream.url.starts_with("https://"), "got direct googlevideo URL");
        let tmp = std::env::temp_dir().join(format!("sono-ytm-live-{}.m4a", std::process::id()));
        download_stream(&stream, &tmp).expect("download full m4a via 1 MB chunks");
        let size = std::fs::metadata(&tmp).unwrap().len();
        assert!(size > 2_000_000, "expected full audio file, got {size} bytes");
        let pcm = crate::audio::decode(&tmp).expect("decode full m4a with symphonia");
        let secs = pcm.duration();
        let _ = std::fs::remove_file(&tmp);
        println!("DIRECT VISIONOS OK: {size} bytes, {secs:.1}s ({} Hz)", pcm.sample_rate);
        assert!(secs > 180.0, "expected full track, decoded {secs:.1}s");
    }
}

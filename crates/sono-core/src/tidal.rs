//! Lossless FLAC streaming from TIDAL via open `hifi-api` proxies, ported from Convx's
//! `TidalService.kt`.
//!
//! - Opt-in (off by default); any failure falls back cleanly to JioSaavn / YouTube Music.
//! - Discovers live instances from the uptime worker (cached 10 minutes), then tries
//!   Convx's bundled fallback instances, with an optional user-provided custom base URL.
//! - Searches `GET /search/?s={query}` and fetches `GET /track/?id={id}&quality=LOSSLESS`.
//! - Decodes base64 `"application/vnd.tidal.bts"` JSON manifests to direct FLAC URLs.
//!   Hi-res DASH/MPD XML manifests return `None` (matching Convx).
//!
//! All HTTP goes through `net` (`ureq` + `rustls`), so offline mode is always respected.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde_json::Value;

use crate::net;
use crate::online::{enc, norm, WebTrack};

/// Prefix stored in `WebTrack::stream` so expiring CDN URLs are never persisted.
pub const STREAM_PREFIX: &str = "tidal:";

const BUNDLED_INSTANCES: &[&str] = &[
    "https://api.monochrome.tf",
    "https://eu-central.monochrome.tf",
    "https://us-west.monochrome.tf",
    "https://monochrome-api.samidy.com",
];

const UPTIME_WORKERS: &[&str] = &[
    "https://tidal-uptime.props-76styles.workers.dev/",
    "https://tidal-uptime.jiffy-puffs-1j.workers.dev/",
];

const UA: &str = "Mozilla/5.0 (compatible; Sono/1.4)";
const TIMEOUT: Duration = Duration::from_secs(5);
const LIVE_TTL: Duration = Duration::from_secs(10 * 60);
const DOWN_COOLDOWN: Duration = Duration::from_secs(60);

struct InstanceCache {
    live: Vec<String>,
    fetched_at: Option<Instant>,
    down_until: Option<Instant>,
}

static CACHE: Mutex<InstanceCache> = Mutex::new(InstanceCache { live: Vec::new(), fetched_at: None, down_until: None });
static CUSTOM_URL: Mutex<Option<String>> = Mutex::new(None);

/// Set an optional custom `hifi-api` instance URL (tried first, ahead of public proxies).
pub fn set_custom_url(url: Option<&str>) {
    let clean = url.map(str::trim).map(|s| s.trim_end_matches('/')).filter(|s| s.starts_with("http://") || s.starts_with("https://")).map(str::to_string);
    *CUSTOM_URL.lock().unwrap() = clean;
}

pub fn custom_url() -> Option<String> {
    CUSTOM_URL.lock().unwrap().clone()
}

fn live_instances() -> Vec<String> {
    if net::blocked() {
        return Vec::new();
    }
    {
        let c = CACHE.lock().unwrap();
        if let Some(at) = c.fetched_at
            && at.elapsed() < LIVE_TTL
            && !c.live.is_empty()
        {
            return c.live.clone();
        }
        if let Some(until) = c.down_until
            && Instant::now() < until
        {
            return Vec::new();
        }
    }
    for worker in UPTIME_WORKERS {
        let Ok(bytes) = net::get_within(worker, &["Accept: application/json"], UA, TIMEOUT) else {
            continue;
        };
        let Ok(v) = serde_json::from_slice::<Value>(&bytes) else {
            continue;
        };
        let mut hosts = Vec::new();
        for key in ["api", "streaming"] {
            if let Some(arr) = v[key].as_array() {
                for item in arr {
                    if let Some(u) = item["url"].as_str().map(|s| s.trim_end_matches('/')).filter(|s| s.starts_with("http"))
                        && !hosts.iter().any(|h: &String| h == u)
                    {
                        hosts.push(u.to_string());
                    }
                }
            }
        }
        if !hosts.is_empty() {
            let mut c = CACHE.lock().unwrap();
            c.live = hosts.clone();
            c.fetched_at = Some(Instant::now());
            c.down_until = None;
            return hosts;
        }
    }
    let mut c = CACHE.lock().unwrap();
    c.down_until = Some(Instant::now() + DOWN_COOLDOWN);
    Vec::new()
}

fn ordered_instances(override_url: Option<&str>) -> Vec<String> {
    let mut out = Vec::new();
    let custom = override_url.map(|s| s.trim().trim_end_matches('/').to_string()).filter(|s| s.starts_with("http")).or_else(custom_url);
    if let Some(c) = custom {
        out.push(c);
    }
    for u in live_instances() {
        if !out.contains(&u) {
            out.push(u);
        }
    }
    for &u in BUNDLED_INSTANCES {
        if !out.iter().any(|x| x == u) {
            out.push(u.to_string());
        }
    }
    out
}

fn quality_rank(q: Option<&str>) -> u8 {
    match q.unwrap_or("").to_ascii_uppercase().as_str() {
        "HI_RES_LOSSLESS" | "HI_RES" => 3,
        "LOSSLESS" => 2,
        "HIGH" => 1,
        _ => 0,
    }
}

fn artist_names(v: &Value) -> String {
    if let Some(arr) = v["artists"].as_array() {
        let names: Vec<&str> = arr.iter().filter_map(|a| a["name"].as_str().map(str::trim).filter(|s| !s.is_empty())).collect();
        if !names.is_empty() {
            return names.join(", ");
        }
    }
    v["artist"]["name"].as_str().map(str::trim).unwrap_or("").to_string()
}

fn parse_track(v: &Value) -> Option<WebTrack> {
    let id = v["id"].as_i64().or_else(|| v["id"].as_str().and_then(|s| s.parse().ok())).filter(|&i| i > 0)?;
    let title = v["title"].as_str().map(str::trim).filter(|s| !s.is_empty())?.to_string();
    let duration = v["duration"].as_f64().or_else(|| v["duration"].as_str().and_then(|s| s.parse().ok())).unwrap_or(0.0);
    if duration > 0.0 && duration <= 35.0 {
        return None;
    }
    let artist = artist_names(v);
    let album = v["album"]["title"].as_str().map(str::trim).unwrap_or("").to_string();
    let art = v["album"]["cover"]
        .as_str()
        .filter(|s| !s.is_empty())
        .map(|uuid| format!("https://resources.tidal.com/images/{}/640x640.jpg", uuid.replace('-', "/")));
    let raw_q = v["audioQuality"].as_str();
    let quality = match raw_q.unwrap_or("").to_ascii_uppercase().as_str() {
        "HI_RES_LOSSLESS" | "HI_RES" | "LOSSLESS" => Some("FLAC".to_string()),
        "HIGH" => Some("320 kbps".to_string()),
        _ => None,
    };
    Some(WebTrack {
        id: format!("tidal:{id}"),
        source: "tidal".into(),
        title,
        artist,
        album,
        duration,
        art,
        stream: format!("{STREAM_PREFIX}{id}"),
        downloadable: true,
        license: None,
        page: Some(format!("https://tidal.com/browse/track/{id}")),
        genre: None,
        plays: None,
        isrc: v["isrc"].as_str().map(str::trim).filter(|s| !s.is_empty()).map(str::to_string),
        preview: false,
        canonical: true,
        mine: None,
        quality,
        missing: false,
        firsts: 0,
    })
}

/// Base64 `application/vnd.tidal.bts` JSON manifest → first direct FLAC URL.
/// Returns `None` for DASH/MPD XML manifests (matching Convx).
pub fn decode_manifest_url(manifest: &str, mime_type: Option<&str>) -> Option<String> {
    if manifest.trim().is_empty() {
        return None;
    }
    if mime_type.is_some_and(|m| m.to_ascii_lowercase().contains("dash")) {
        return None;
    }
    let decoded = base64_decode(manifest.trim())?;
    let text = String::from_utf8(decoded).ok()?;
    if text.trim_start().starts_with('<') {
        return None;
    }
    let v: Value = serde_json::from_str(&text).ok()?;
    v["urls"]
        .as_array()?
        .iter()
        .filter_map(Value::as_str)
        .map(str::trim)
        .find(|u| u.starts_with("https://") || u.starts_with("http://"))
        .map(str::to_string)
}

fn base64_decode(input: &str) -> Option<Vec<u8>> {
    fn val(b: u8) -> Option<u8> {
        match b {
            b'A'..=b'Z' => Some(b - b'A'),
            b'a'..=b'z' => Some(b - b'a' + 26),
            b'0'..=b'9' => Some(b - b'0' + 52),
            b'+' | b'-' => Some(62),
            b'/' | b'_' => Some(63),
            _ => None,
        }
    }
    let clean: Vec<u8> = input.bytes().filter(|b| !b.is_ascii_whitespace() && *b != b'=').collect();
    let mut out = Vec::with_capacity(clean.len() * 3 / 4);
    for chunk in clean.chunks(4) {
        if chunk.len() < 2 {
            return None;
        }
        let a = val(chunk[0])?;
        let b = val(chunk[1])?;
        out.push((a << 2) | (b >> 4));
        if chunk.len() >= 3 {
            let c = val(chunk[2])?;
            out.push((b << 4) | (c >> 2));
            if chunk.len() == 4 {
                let d = val(chunk[3])?;
                out.push((c << 6) | d);
            }
        }
    }
    Some(out)
}

/// Search TIDAL across live `hifi-api` proxies, ranked highest audio quality first.
pub fn search_songs(query: &str, limit: usize) -> Result<Vec<WebTrack>, String> {
    search_songs_with(query, limit, None)
}

pub fn search_songs_with(query: &str, limit: usize, override_url: Option<&str>) -> Result<Vec<WebTrack>, String> {
    let q = query.trim();
    if q.is_empty() {
        return Ok(Vec::new());
    }
    if net::blocked() {
        return Err(net::BLOCKED_WHY.into());
    }
    let mut last = String::from("no lossless TIDAL proxy reachable right now");
    for base in ordered_instances(override_url) {
        let url = format!("{base}/search/?s={}", enc(q));
        let bytes = match net::get_within(&url, &["Accept: application/json", "Accept-Encoding: identity"], UA, TIMEOUT) {
            Ok(b) => b,
            Err(e) => {
                last = e;
                continue;
            }
        };
        let Ok(v) = serde_json::from_slice::<Value>(&bytes) else {
            continue;
        };
        let items = v["data"]["items"]
            .as_array()
            .filter(|a| !a.is_empty())
            .or_else(|| v["data"]["tracks"]["items"].as_array());
        let Some(arr) = items else { continue };
        let mut ranked: Vec<(u8, WebTrack)> = arr
            .iter()
            .filter_map(|item| {
                let q = quality_rank(item["audioQuality"].as_str());
                parse_track(item).map(|t| (q, t))
            })
            .collect();
        if !ranked.is_empty() {
            ranked.sort_by_key(|a| std::cmp::Reverse(a.0));
            return Ok(ranked.into_iter().take(limit).map(|(_, t)| t).collect());
        }
    }
    Err(last)
}

/// Resolve a `tidal:<id>` marker into a direct lossless FLAC stream URL.
pub fn resolve_stream(id_or_marker: &str) -> Result<String, String> {
    resolve_stream_with(id_or_marker, None)
}

pub fn resolve_stream_with(id_or_marker: &str, override_url: Option<&str>) -> Result<String, String> {
    let track_id = id_or_marker.strip_prefix(STREAM_PREFIX).unwrap_or(id_or_marker).trim();
    if track_id.is_empty() || !track_id.bytes().all(|b| b.is_ascii_digit()) {
        return Err("invalid TIDAL track id".into());
    }
    if net::blocked() {
        return Err(net::BLOCKED_WHY.into());
    }
    let mut last = String::from("no lossless TIDAL proxy reachable right now");
    for base in ordered_instances(override_url) {
        let url = format!("{base}/track/?id={track_id}&quality=LOSSLESS");
        let bytes = match net::get_within(&url, &["Accept: application/json", "Accept-Encoding: identity"], UA, TIMEOUT) {
            Ok(b) => b,
            Err(e) => {
                last = e;
                continue;
            }
        };
        let Ok(v) = serde_json::from_slice::<Value>(&bytes) else {
            continue;
        };
        let data = &v["data"];
        let Some(manifest) = data["manifest"].as_str() else {
            continue;
        };
        if let Some(stream) = decode_manifest_url(manifest, data["manifestMimeType"].as_str()) {
            return Ok(stream);
        }
    }
    Err(last)
}

/// Match check matching Convx's `isMatchingTidalCandidate` (±10s tolerance).
pub fn is_matching_candidate(candidate: &WebTrack, title: &str, artist: &str, duration: f64) -> bool {
    let wt = norm(title);
    let ct = norm(&candidate.title);
    if wt.is_empty() || ct.is_empty() || !(ct.contains(&wt) || wt.contains(&ct)) {
        return false;
    }
    let wa = norm(artist);
    let ca = norm(&candidate.artist);
    if !wa.is_empty() && !ca.is_empty() && !(ca.contains(&wa) || wa.contains(&ca)) {
        return false;
    }
    if duration > 0.0 && candidate.duration > 0.0 {
        (candidate.duration - duration).abs() <= 10.0
    } else {
        ct == wt
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn decodes_bts_flac_manifest_and_rejects_dash() {
        // {"mimeType":"audio/flac","urls":["https://sp-ad-cf.audio.tidal.com/song.flac"]}
        let bts = "eyJtaW1lVHlwZSI6ImF1ZGlvL2ZsYWMiLCJ1cmxzIjpbImh0dHBzOi8vc3AtYWQtY2YuYXVkaW8udGlkYWwuY29tL3NvbmcuZmxhYyJdfQ==";
        assert_eq!(decode_manifest_url(bts, Some("application/vnd.tidal.bts")).as_deref(), Some("https://sp-ad-cf.audio.tidal.com/song.flac"));
        assert_eq!(decode_manifest_url(bts, Some("application/dash+xml")), None);
        // <MPD></MPD>
        assert_eq!(decode_manifest_url("PE1QRD48L01QRD4=", Some("application/vnd.tidal.bts")), None);
    }

    #[test]
    fn parses_tidal_track_and_rejects_short_clips() {
        let ok = json!({
            "id": 12345678,
            "title": "Blinding Lights",
            "duration": 200,
            "audioQuality": "LOSSLESS",
            "artists": [{ "name": "The Weeknd" }],
            "album": { "title": "After Hours", "cover": "11111111-2222-3333-4444-555555555555" },
            "isrc": "USUG11904206"
        });
        let t = parse_track(&ok).unwrap();
        assert_eq!(t.id, "tidal:12345678");
        assert_eq!(t.stream, "tidal:12345678");
        assert_eq!(t.source, "tidal");
        assert_eq!(t.quality.as_deref(), Some("FLAC"));
        assert!(!t.preview);
        assert!(t.downloadable);
        assert!(t.art.unwrap().contains("11111111/2222/3333/4444/555555555555"));

        let short = json!({ "id": 1, "title": "Snippet", "duration": 30 });
        assert!(parse_track(&short).is_none());
    }

    #[test]
    fn ranks_lossless_higher_and_matches_strictly() {
        assert!(quality_rank(Some("HI_RES_LOSSLESS")) > quality_rank(Some("LOSSLESS")));
        assert!(quality_rank(Some("LOSSLESS")) > quality_rank(Some("HIGH")));
        let c = WebTrack { title: "Blinding Lights".into(), artist: "The Weeknd".into(), duration: 200.0, ..Default::default() };
        assert!(is_matching_candidate(&c, "Blinding Lights", "The Weeknd", 202.0));
        assert!(!is_matching_candidate(&c, "Blinding Lights", "The Weeknd", 240.0));
    }
}
